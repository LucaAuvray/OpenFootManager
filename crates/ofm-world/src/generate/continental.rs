//! The continental competitions of a new world and the invented seasons before the first one:
//! titleholders and coefficients.

use std::cmp::Reverse;

use ofm_core::Date;
use ofm_rules::{Stage, continental_season};

use super::seasons::{draw_weighted, with_given};
use super::{KIND_CONTINENTAL, stream};
use crate::continental::{ClubCoefficient, NationCoefficient};
use crate::ids::*;
use crate::model::*;
use crate::world::World;

/// Clubs a nation is deemed to have engaged in each invented season.
const CLUBS_PER_NATION: usize = 4;

/// Adds the continental competitions, the coefficients of the seasons that count for the first
/// two openings, and the closed season before the first one with its titleholders. `elites` holds
/// the top division of each nation, `given` the titleholders known: the others are drawn. The nations `leading` had the
/// best last season. Does nothing without continental rules.
pub(crate) fn invent(
    w: &mut World,
    seed: u64,
    start: Date,
    elites: &[&[TeamId]],
    given: &[(u8, TeamId)],
    leading: &[NationId],
) {
    let Some(conf) = w.rules.continental.clone() else {
        return;
    };
    let mut add = |name: &str, kind, tier| {
        w.competitions.push(Competition {
            name: w.names.intern(name),
            nation: None,
            kind,
            tier,
            stadium: None,
        });
        CompetitionId::from_index(w.competitions.len() - 1)
    };
    let competitions: Vec<CompetitionId> = (conf.competitions.iter())
        .map(|c| add(&c.name, CompetitionKind::Continental, c.tier))
        .collect();
    add(&conf.supercup.name, CompetitionKind::ContinentalSupercup, 0);
    w.rebuild_indexes();

    let mut rng = stream(seed, KIND_CONTINENTAL, 0);
    // The first season played is the first one to start on `start` or later.
    let year = start.ymd().0;
    let first = year + i32::from(continental_season(year).0 < start);
    // An access list looks `access_delay` seasons back, over `seasons` seasons.
    let oldest = first - i32::from(conf.access_delay) - i32::from(conf.seasons) + 1;
    let noise = i32::from(conf.history.noise_percent);
    let mut contenders = Vec::new();
    for (n, elite) in elites.iter().enumerate() {
        let nation = NationId::from_index(n);
        let decay = u64::from(conf.history.decay_permille);
        let value =
            (1..w.nations[n].strength).fold(u64::from(conf.history.best), |v, _| v * decay / 1000);
        let mut clubs = elite.to_vec();
        clubs.sort_by_key(|t| {
            let club = w.teams[t.index()].club();
            (Reverse(w.clubs[club.index()].reputation), *t)
        });
        clubs.truncate(CLUBS_PER_NATION);
        for year in oldest..first {
            let drawn = value * rng.range(100 - noise, 100 + noise) as u64 / 100;
            let points = if year == first - 1 && leading.contains(&nation) {
                conf.history.best * (100 + noise as u32) / 100
            } else {
                drawn as u32
            };
            w.add_nation_coefficient(NationCoefficient {
                nation,
                year,
                points,
                clubs: clubs.len() as u16,
                synthetic: true,
            });
            // Falls evenly from the first club to the last; the mean is the nation's value.
            for (share, &team) in (1..=clubs.len() as u32).rev().zip(&clubs) {
                let points = points * 2 * share / (clubs.len() as u32 + 1);
                w.add_club_coefficient(ClubCoefficient {
                    team,
                    year,
                    points,
                    synthetic: true,
                });
                if year == first - 1 {
                    contenders.push((team, points));
                }
            }
        }
    }

    // Titleholders come from the best clubs of that last season: odds as the cube of the points.
    let best = contenders.iter().map(|c| c.1).max().unwrap_or(0).max(1);
    let weighted = (contenders.into_iter())
        .map(|(team, points)| (team, (points * 100 / best).pow(3) + 1))
        .collect();
    let holders = draw_weighted(&mut rng, weighted, competitions.len());
    let holders = with_given(holders, given);
    let (start, end) = continental_season(first - 1);
    let season = w.add_season(Season {
        nation: None,
        start,
        end,
        closed: true,
        international: false,
        synthetic: true,
    });
    for (competition, team) in competitions.into_iter().zip(holders) {
        let edition = w.add_edition(Edition {
            competition,
            season,
        });
        w.add_entry(Entry {
            team,
            edition,
            round: Stage::League.round(),
            seed: 1,
            cards: 0,
        });
        w.add_outcome(Outcome {
            team,
            edition,
            position: 1,
            reason: Reason::Won { fixture: None },
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::{GenParams, WorldSize, generate, small_params};
    use crate::ids::*;
    use crate::model::*;
    use crate::world::{World, test_rules};

    /// The coefficient total of a nation over the five seasons up to `last`.
    fn total(w: &World, nation: usize, last: i32) -> u32 {
        w.nation_coefficients_of(NationId::from_index(nation))
            .filter(|c| (last - 4..=last).contains(&c.year))
            .map(|c| c.points)
            .sum()
    }

    #[test]
    fn last_continental_season_is_invented() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let kinds: Vec<(CompetitionKind, u8)> = (w.continental_competitions().iter())
            .map(|c| &w.competitions[c.index()])
            .map(|c| (c.kind, c.tier))
            .collect();
        let continental = |tier| (CompetitionKind::Continental, tier);
        assert_eq!(
            kinds,
            [
                continental(1),
                continental(2),
                continental(3),
                (CompetitionKind::ContinentalSupercup, 0)
            ]
        );
        let [season] = w.continental_seasons() else {
            panic!("une seule saison continentale au départ");
        };
        let s = &w.seasons[season.index()];
        assert!(s.closed && s.synthetic);
        assert_eq!((s.start.ymd(), s.end.ymd()), ((2025, 7, 1), (2026, 6, 30)));
        let holders: BTreeSet<TeamId> = (w.editions_of_season(*season).iter())
            .map(|&e| {
                let [o] = w.outcomes_of(e) else {
                    panic!("un seul bilan, celui du vainqueur");
                };
                let o = &w.outcomes[o.index()];
                assert_eq!(o.reason, Reason::Won { fixture: None });
                o.team
            })
            .collect();
        assert_eq!(holders.len(), 3); // three different clubs
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn coefficients_cover_six_seasons_and_share_the_nation_value() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        assert_eq!(w.nation_coefficients.len(), 8 * 6);
        assert_eq!(w.club_coefficients.len(), 8 * 6 * 4);
        let years: BTreeSet<i32> = w.nation_coefficients.iter().map(|c| c.year).collect();
        assert_eq!(years, (2020..=2025).collect());
        for n in &w.nation_coefficients {
            assert!(n.synthetic && n.clubs == 4);
            let clubs: u32 = (w.club_coefficients.iter())
                .filter(|c| c.year == n.year && w.nation_of_team(c.team) == n.nation)
                .map(|c| c.points)
                .sum();
            // The nation's value is the mean of its clubs, rounding aside.
            assert!(clubs.abs_diff(n.points * 4) < 4, "{clubs} {}", n.points);
        }
    }

    #[test]
    fn starting_ranking_follows_the_strength() {
        for seed in 0..10 {
            let w = generate(&small_params(), &test_rules(), seed);
            let mut ranking: Vec<usize> = (0..w.nations.len()).collect();
            ranking.sort_by_key(|&n| std::cmp::Reverse(total(&w, n, 2024)));
            for (rank, &n) in (1i32..).zip(&ranking) {
                let strength = i32::from(w.nations[n].strength);
                assert!(
                    (rank - strength).abs() <= 6,
                    "graine {seed} : force {strength}, rang {rank}"
                );
            }
        }
    }

    #[test]
    fn titleholders_come_mostly_from_strong_nations() {
        let mut strong = 0;
        for seed in 0..20 {
            let w = generate(&small_params(), &test_rules(), seed);
            let season = w.continental_seasons()[0];
            for &e in w.editions_of_season(season) {
                let team = w.outcomes[w.outcomes_of(e)[0].index()].team;
                strong += u32::from(w.nations[w.nation_of_team(team).index()].strength <= 13);
            }
        }
        // The strongest third of the nations holds well over a third of the titles.
        assert!(strong >= 40, "{strong} titres sur 60");
    }

    #[test]
    fn world_without_continental_rules_has_no_continental_table() {
        let mut rules = test_rules();
        rules.continental = None;
        let w = generate(&GenParams::preset(WorldSize::Demo), &rules, 42);
        assert!(w.continental_competitions().is_empty() && w.continental_seasons().is_empty());
        assert!(w.nation_coefficients.is_empty() && w.club_coefficients.is_empty());
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn tiny_worlds_have_as_many_holders_as_clubs() {
        let params = GenParams {
            clubs: 2,
            persons: 2 * super::super::PERSONS_PER_CLUB,
            ..GenParams::preset(WorldSize::Demo)
        };
        let w = generate(&params, &test_rules(), 7);
        assert_eq!(w.editions_of_season(w.continental_seasons()[0]).len(), 2);
        assert_eq!(w.nation_coefficients[0].clubs, 2);
        assert_eq!(w.validate(), Ok(()));
    }
}
