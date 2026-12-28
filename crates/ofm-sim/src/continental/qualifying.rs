//! Qualifying rounds: draws, and where the losers go.

use std::cmp::Reverse;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{LpTeam, Path, RoundSlot, Stage, Via, assign_days, draw_seeded_ties, leg_days};
use ofm_world::{EditionId, Entry, FixtureId, Outcome, Qualification, Reason, TeamId};

use super::{alive, club_coefficient, confederation, path_at, rules_of, year_of};
use crate::Simulation;
use crate::knockout::{other, tie_winner, ties};

/// Draws a qualifying round: on each path, the best coefficients go through without playing when
/// the plan says so, and the better half of the others meets the other half, two legs each.
pub(crate) fn draw(sim: &mut Simulation, edition: EditionId, stage: Stage) {
    let w = &sim.world;
    let year = year_of(w, edition);
    let key = (u64::from(edition.0) << 8) | u64::from(stage.round());
    let mut rng = Rng::substream(w.meta.seed, Stream::Draw, key);
    let plan = w.continental_edition(edition).expect("a planned edition");
    let present = alive(w, edition, stage);
    let mut pairs = Vec::new();
    for count in plan.stages.iter().filter(|s| s.stage == stage) {
        let mut teams: Vec<TeamId> = (present.iter())
            .filter(|(_, path)| *path == Some(count.path))
            .map(|&(team, _)| team)
            .collect();
        assert_eq!(
            teams.len() as u32,
            count.present,
            "clubs présents au tour {stage:?}, voie {:?}",
            count.path
        );
        teams.sort_by_key(|&t| (Reverse(club_coefficient(w, t, year - 1)), t));
        let playing: Vec<LpTeam> = (teams[count.exempt() as usize..].iter())
            .map(|&t| LpTeam {
                id: t.0,
                nation: w.nation_of_team(t).0,
            })
            .collect();
        let (seeded, unseeded) = playing.split_at(count.ties as usize);
        pairs.extend(draw_seeded_ties(seeded, unseeded, &mut rng));
    }
    for i in (1..pairs.len()).rev() {
        pairs.swap(i, rng.below(i as u32 + 1) as usize);
    }
    for (a, b) in &mut pairs {
        if rng.below(2) == 0 {
            std::mem::swap(a, b); // who hosts the first leg
        }
    }
    let c = rules_of(w, edition);
    let legs: Vec<Vec<Date>> = (0..2)
        .map(|leg| {
            let slot = RoundSlot {
                days: leg_days(c, stage, leg, year),
            };
            assign_days(&slot, pairs.len(), 0)
        })
        .collect();
    for (leg, days) in (1..).zip(legs) {
        let hosts: Vec<(TeamId, TeamId)> = (pairs.iter())
            .map(|&(a, b)| (TeamId(a), TeamId(b)))
            .map(|(a, b)| if leg == 1 { (a, b) } else { (b, a) })
            .collect();
        super::add_matches(sim, edition, (stage.round(), leg), &hosts, days);
    }
}

/// Once every tie of the round is played: the losers get their outcome and enter the round of a
/// lower competition the access list gives them, when that competition is held.
pub(crate) fn settle(sim: &mut Simulation, edition: EditionId, stage: Stage) {
    let w = &sim.world;
    let conf = confederation(w);
    let source = &rules_of(w, edition).key;
    let competition = conf.competition_index(source).expect("checked") as u8;
    let mut losers: Vec<(TeamId, FixtureId, Path, u8)> = (ties(w, edition).into_iter())
        .filter(|((round, ..), _)| *round == stage.round())
        .map(|(_, legs)| {
            let last = *legs.last().expect("a tie has legs");
            let team = other(&w.fixtures[last.index()], tie_winner(w, &legs));
            let entry = (w.entries_of(edition).iter())
                .find(|e| w.entries[e.index()].team == team)
                .expect("the team takes part in the edition");
            let path = path_at(w, *entry, stage).expect("a qualifying round has paths");
            let rank = w.qualification_of(*entry).expect("qualified").nation_rank;
            (team, last, path, rank)
        })
        .collect();
    losers.sort_unstable();
    // One line of the access list per path, with the edition it leads to if it is held.
    let season = w.editions[edition.index()].season;
    let targets: Vec<(Path, EditionId, Stage, Option<Path>)> = (conf.access.iter())
        .filter_map(|line| {
            let from = line.losers.as_ref()?;
            if &from.competition != source || from.stage != stage {
                return None;
            }
            let target = (w.editions_of_season(season).iter().copied())
                .find(|&e| super::is_competition(w, e) && rules_of(w, e).key == line.competition)?;
            let paths = [Path::Champions, Path::Main].into_iter();
            let paths = paths.filter(|p| from.path.is_none_or(|f| f == *p));
            Some(paths.map(move |p| (p, target, line.stage, line.path)))
        })
        .flatten()
        .collect();
    for (team, fixture, path, nation_rank) in losers {
        sim.world.add_outcome(Outcome {
            team,
            edition,
            position: 0,
            reason: Reason::Eliminated {
                round: stage.round(),
                fixture: Some(fixture),
            },
        });
        let Some(&(_, target, round, path)) = targets.iter().find(|t| t.0 == path) else {
            continue;
        };
        let entry = sim.world.add_entry(Entry {
            team,
            edition: target,
            round: round.round(),
            seed: u16::from(nation_rank),
        });
        sim.world.add_qualification(Qualification {
            entry,
            path,
            via: Via::Dropped { competition, stage },
            nation_rank,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use ofm_core::Date;
    use ofm_rules::{Stage, Via, leg_days};
    use ofm_world::{
        CompetitionKind, EditionId, Fixture, GenParams, Reason, TeamId, World, WorldSize,
        from_bytes, to_bytes,
    };

    use crate::knockout::competition;
    use crate::test_support::{forty_qualified, rules};
    use crate::{Simulation, new_game};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// Editions of the competitions of the season being played, by tier.
    fn editions(w: &World) -> Vec<EditionId> {
        let season = *w.continental_seasons().last().unwrap();
        (w.editions_of_season(season).iter().copied())
            .filter(|&e| competition(w, e).kind == CompetitionKind::Continental)
            .collect()
    }

    fn matches(w: &World, e: EditionId, stage: Stage) -> Vec<&Fixture> {
        (w.fixtures_of(e).iter())
            .map(|f| &w.fixtures[f.index()])
            .filter(|f| f.round == stage.round())
            .collect()
    }

    #[test]
    fn qualifying_rounds_follow_the_plan() {
        let sim = forty_qualified();
        let w = sim.world();
        let editions = editions(w);
        assert_eq!(editions.len(), 3);
        let conf = w.rules.continental.as_ref().unwrap();
        for (&e, c) in editions.iter().zip(&conf.competitions) {
            let plan = w.continental_edition(e).unwrap();
            assert_eq!(plan.size, 36);
            for stage in [Stage::Q1, Stage::Q2, Stage::Q3, Stage::Playoff] {
                let ties: u32 = (plan.stages.iter())
                    .filter(|s| s.stage == stage)
                    .map(|s| s.ties)
                    .sum();
                let played = matches(w, e, stage);
                assert_eq!(played.len() as u32, 2 * ties, "{} {stage:?}", c.key);
                let mut hosts = BTreeMap::new();
                for f in &played {
                    assert_ne!(w.nation_of_team(f.home), w.nation_of_team(f.away));
                    let days = leg_days(c, stage, usize::from(f.leg) - 1, 2026);
                    assert!(days.iter().any(|&(day, _)| day == f.date), "{f:?}");
                    // Each club hosts one leg.
                    assert_eq!(hosts.insert(f.home, f.away), None);
                }
                assert!(hosts.iter().all(|(home, away)| hosts[away] == *home));
                // Matches spread over every day of the leg.
                let days: BTreeSet<Date> = played.iter().map(|f| f.date).collect();
                if ties > 6 {
                    let planned = (0..2).map(|leg| leg_days(c, stage, leg, 2026).len());
                    assert_eq!(days.len(), planned.sum::<usize>(), "{} {stage:?}", c.key);
                }
            }
        }
    }

    #[test]
    fn losers_drop_where_the_access_list_says() {
        let sim = forty_qualified();
        let w = sim.world();
        let editions = editions(w);
        let mut dropped = 0;
        for &e in &editions {
            for &entry in w.entries_of(e) {
                let q = w.qualification_of(entry).unwrap();
                let Via::Dropped { competition, stage } = q.via else {
                    continue;
                };
                dropped += 1;
                let team = w.entries[entry.index()].team;
                let source = editions[usize::from(competition)];
                let out = (w.outcomes_of(source).iter())
                    .map(|o| &w.outcomes[o.index()])
                    .find(|o| o.team == team)
                    .expect("un bilan là d'où il vient");
                assert!(
                    matches!(out.reason, Reason::Eliminated { round, .. } if round == stage.round())
                );
            }
        }
        // Losers of the first competition: every one of them plays on.
        let first = w.outcomes_of(editions[0]).len();
        assert!(first > 30 && dropped > first, "{first} {dropped}");
    }

    #[test]
    fn dropped_club_is_never_in_two_editions_at_once() {
        let sim = forty_qualified();
        let w = sim.world();
        let mut alive: BTreeMap<TeamId, usize> = BTreeMap::new();
        for e in editions(w) {
            let out: BTreeSet<TeamId> = (w.outcomes_of(e).iter())
                .map(|o| w.outcomes[o.index()].team)
                .collect();
            for team in w.teams_in_edition(e).filter(|t| !out.contains(t)) {
                *alive.entry(team).or_default() += 1;
            }
        }
        assert_eq!(alive.len(), 3 * 36);
        assert!(alive.values().all(|&n| n == 1));
    }

    #[test]
    fn losers_of_a_competition_without_a_lower_one_go_home() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        sim.advance_until(d(2026, 8, 28));
        let w = sim.world();
        let editions = editions(w);
        assert_eq!(editions.len(), 2); // no third competition
        assert!(!w.outcomes_of(editions[1]).is_empty());
        let alive = |e| w.entries_of(e).len() - w.outcomes_of(e).len();
        let size = |e| usize::from(w.continental_edition(e).unwrap().size);
        for e in editions {
            assert_eq!(alive(e), size(e));
        }
    }

    #[test]
    fn a_game_saved_between_a_draw_and_its_matches_goes_on_the_same() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        sim.advance_until(d(2026, 7, 24));
        for _ in 0..3 {
            sim.advance_until(sim.world().meta.today.add_days(9));
            let mut loaded = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
            assert_eq!(loaded.agenda, sim.agenda);
            loaded.advance_until(sim.world().meta.today.add_days(12));
            let mut same = Simulation::new(sim.world().clone());
            same.advance_until(loaded.world().meta.today);
            assert_eq!(loaded.world(), same.world());
        }
    }
}
