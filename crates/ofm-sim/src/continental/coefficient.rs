//! Coefficients of nations and clubs over the last seasons, and the ranking they give.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use ofm_rules::{
    Stage, club_match_points, knockout_bonus, league_phase_bonus, nation_match_points, season_value,
};
use ofm_world::{ClubCoefficient, NationCoefficient, NationId, Reason, SeasonId, TeamId, World};

use super::{confederation, is_competition, league_phase_ranking, matches_of, played, rules_of};
use crate::knockout::competition;

/// Points of a continental season, in thousandths, so far if it is not over.
#[derive(Default)]
pub struct SeasonPoints {
    /// The points of its clubs, and how many it entered.
    pub nations: BTreeMap<NationId, (u32, u16)>,
    pub clubs: BTreeMap<TeamId, u32>,
}

/// Counts the matches, the league phase bonuses and the rounds reached of a continental season.
/// The supercup gives nothing.
pub fn season_points(w: &World, season: SeasonId) -> SeasonPoints {
    let conf = confederation(w);
    let mut points = SeasonPoints::default();
    let mut nation_points = |team: TeamId, n: u32| {
        points.nations.entry(w.nation_of_team(team)).or_default().0 += n;
    };
    let editions = w.editions_of_season(season).iter().copied();
    for e in editions.filter(|&e| is_competition(w, e)) {
        let c = rules_of(w, e);
        let mut phase: BTreeMap<TeamId, u32> = BTreeMap::new(); // league phase matches
        for team in w.teams_in_edition(e) {
            points.clubs.entry(team).or_default();
        }
        for stage in Stage::ALL {
            let mut present = BTreeSet::new();
            for f in matches_of(w, e, stage) {
                present.extend([f.home, f.away]);
                let Some((home, away)) = f.score.map(|s| s.total()) else {
                    continue;
                };
                for (team, own, other) in [(f.home, home, away), (f.away, away, home)] {
                    nation_points(team, nation_match_points(conf, stage, own, other));
                    let of = match stage {
                        Stage::League => &mut phase,
                        _ => &mut points.clubs,
                    };
                    *of.entry(team).or_default() += club_match_points(conf, stage, own, other);
                }
            }
            for team in present {
                nation_points(team, knockout_bonus(c, stage));
                *points.clubs.entry(team).or_default() += knockout_bonus(c, stage);
            }
        }
        // The places count once final; until then, the bonus of the last one.
        let table = league_phase_ranking(w, e).rows;
        let (size, over) = (table.len() as u16, played(w, e, Stage::League));
        for (place, row) in (1..).zip(&table) {
            let team = TeamId(row.team);
            let bonus = league_phase_bonus(c, if over { place } else { size }, size);
            let floor = if over { c.bonus.minimum } else { 0 };
            nation_points(team, bonus);
            *points.clubs.entry(team).or_default() +=
                phase.get(&team).map_or(0, |p| *p).max(floor) + bonus;
        }
        for o in w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]) {
            if let Reason::Eliminated { round, .. } = o.reason
                && let Some(exit) = c.bonus.qualifying_exit.get(usize::from(round) - 1)
            {
                *points.clubs.entry(o.team).or_default() += exit;
            }
        }
    }
    for &team in points.clubs.keys() {
        let nation = points.nations.entry(w.nation_of_team(team));
        nation.or_default().1 += 1;
    }
    points
}

/// Closes a continental season, every club having its outcome, and writes its coefficients.
pub(super) fn close(w: &mut World, season: SeasonId) {
    for &e in w.editions_of_season(season) {
        let (outcomes, entries) = (w.outcomes_of(e).len(), w.entries_of(e).len());
        assert_eq!(
            outcomes,
            entries,
            "{} : {outcomes} bilans pour {entries} participations en fin de saison",
            w.names.get(competition(w, e).name)
        );
    }
    let year = w.seasons[season.index()].start.ymd().0;
    let points = season_points(w, season);
    for (nation, (total, clubs)) in points.nations {
        w.add_nation_coefficient(NationCoefficient {
            nation,
            year,
            points: season_value(u64::from(total), u32::from(clubs)),
            clubs,
            synthetic: false,
        });
    }
    for (team, points) in points.clubs {
        w.add_club_coefficient(ClubCoefficient {
            team,
            year,
            points,
            synthetic: false,
        });
    }
    crate::matchday::archive(w, season);
    w.seasons[season.index()].closed = true;
}

/// Value of the continental season starting in `year` for a nation, so far if it is being
/// played; 0 if the nation did not play it.
pub fn nation_season_value(w: &World, nation: NationId, year: i32) -> u32 {
    // Ranking a league phase asks for past seasons: counting the points of the one being played
    // for them would never end.
    settled(w, nation, year)
        .unwrap_or_else(|| so_far(&points_under_way(w, year..=year), nation, year))
}

fn settled(w: &World, nation: NationId, year: i32) -> Option<u32> {
    let mut own = w.nation_coefficients_of(nation);
    own.find(|c| c.year == year).map(|c| c.points)
}

/// The points of the season being played and the year it started, if it is one of `years`.
fn points_under_way(w: &World, years: RangeInclusive<i32>) -> Option<(i32, SeasonPoints)> {
    let &last = w.continental_seasons().last()?;
    let season = &w.seasons[last.index()];
    let year = season.start.ymd().0;
    (!season.closed && years.contains(&year)).then(|| (year, season_points(w, last)))
}

fn so_far(under_way: &Option<(i32, SeasonPoints)>, nation: NationId, year: i32) -> u32 {
    let playing = under_way.as_ref().filter(|(y, _)| *y == year);
    let points = playing.and_then(|(_, p)| p.nations.get(&nation));
    points.map_or(0, |&(total, clubs)| {
        season_value(u64::from(total), u32::from(clubs))
    })
}

/// The seasons summed into the coefficients at the end of the one starting in `last`.
fn years(w: &World, last: i32) -> RangeInclusive<i32> {
    last - i32::from(confederation(w).seasons) + 1..=last
}

/// Coefficient of a nation at the end of the season starting in `last`.
pub fn nation_coefficient(w: &World, nation: NationId, last: i32) -> u32 {
    years(w, last)
        .map(|year| nation_season_value(w, nation, year))
        .sum()
}

/// Nations from the best coefficient to the worst; the latest season settles a tie, then the one
/// before, and so on.
pub fn nation_ranking(w: &World, last: i32) -> Vec<NationId> {
    nation_values(w, last).into_iter().map(|(n, _)| n).collect()
}

/// The same ranking, with what each season adds to the coefficient, the oldest first.
pub fn nation_values(w: &World, last: i32) -> Vec<(NationId, Vec<u32>)> {
    let under_way = points_under_way(w, years(w, last));
    let of = |n: NationId| {
        let value = |year| settled(w, n, year).unwrap_or_else(|| so_far(&under_way, n, year));
        let values = years(w, last).map(value);
        (n, values.collect::<Vec<u32>>())
    };
    let mut ranking: Vec<_> = (0..w.nations.len())
        .map(|i| of(NationId::from_index(i)))
        .collect();
    ranking.sort_by_cached_key(|(n, values)| {
        let latest_first: Vec<u32> = values.iter().rev().copied().collect();
        (Reverse((values.iter().sum::<u32>(), latest_first)), *n)
    });
    ranking
}

/// Coefficient of a club at the end of the season starting in `last`, which must be over.
pub fn club_coefficient(w: &World, team: TeamId, last: i32) -> u32 {
    let years = years(w, last);
    let own = (w.club_coefficients_of(team))
        .filter(|c| years.contains(&c.year))
        .map(|c| c.points)
        .sum();
    let nation = nation_coefficient(w, w.nation_of_team(team), last);
    ofm_rules::club_coefficient(own, nation, confederation(w).club_share_permille)
}

#[cfg(test)]
mod tests {
    use ofm_core::Date;
    use ofm_rules::{Stage, Via};
    use ofm_world::{EditionId, GenParams, NationId, TeamId, WorldSize, generate};

    use super::*;
    use crate::continental::{competitions, league_phase_ranking, matches_of};
    use crate::test_support::{forty_finished, forty_qualified, rules};

    #[test]
    fn ranking_sums_five_seasons_and_breaks_ties_on_the_latest() {
        let mut w = generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
        for c in &mut w.nation_coefficients {
            c.points = 1_000;
        }
        let set = |w: &mut World, nation: u32, year: i32, points: u32| {
            let row = (w.nation_coefficients.iter_mut())
                .find(|c| c.nation == NationId(nation) && c.year == year)
                .unwrap();
            row.points = points;
        };
        // Nations 3 and 5 tie at 6 000; nation 5 did better in the latest season.
        set(&mut w, 3, 2021, 2_000);
        set(&mut w, 5, 2024, 2_000);
        // Out of the five seasons to 2024.
        set(&mut w, 7, 2025, 90_000);
        let ranking = nation_ranking(&w, 2024);
        assert_eq!(ranking[..3], [NationId(5), NationId(3), NationId(0)]);
        assert_eq!(nation_coefficient(&w, NationId(3), 2024), 6_000);
        assert_eq!(nation_ranking(&w, 2025)[0], NationId(7));
    }

    #[test]
    fn club_coefficient_is_at_least_a_fifth_of_its_nation() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
        let known = w.club_coefficients[0].team;
        let own: u32 = (w.club_coefficients_of(known))
            .filter(|c| (2021..=2025).contains(&c.year))
            .map(|c| c.points)
            .sum();
        assert_eq!(club_coefficient(&w, known, 2025), own);
        // A club that never played: the share of its nation.
        let nation = w.nation_of_team(known);
        let unknown = (0..w.teams.len() as u32)
            .map(TeamId)
            .find(|&t| w.nation_of_team(t) == nation && w.club_coefficients_of(t).next().is_none())
            .unwrap();
        let share = nation_coefficient(&w, nation, 2025) / 5;
        assert_eq!(club_coefficient(&w, unknown, 2025), share);
    }

    /// Matches of a club from the league phase on: (points at 2 000 a win and 1 000 a draw,
    /// extra time included; knockout rounds reached from the last 16).
    fn record(w: &World, e: EditionId, team: TeamId, stages: &[Stage]) -> (u32, u32) {
        let (mut points, mut rounds) = (0, 0);
        for &stage in stages {
            let mut here = false;
            for f in matches_of(w, e, stage).filter(|f| f.home == team || f.away == team) {
                let (home, away) = f.score.unwrap().total();
                let (own, other) = if f.home == team {
                    (home, away)
                } else {
                    (away, home)
                };
                points += if own > other {
                    2_000
                } else {
                    u32::from(own == other) * 1_000
                };
                here = true;
            }
            rounds += u32::from(here && stage >= Stage::Last16);
        }
        (points, rounds)
    }

    #[test]
    fn season_points_follow_the_real_scale() {
        let sim = forty_finished();
        let w = sim.world();
        let season = *w.continental_seasons().last().unwrap();
        let clubs = season_points(w, season).clubs;
        let [first, second, third] = competitions(w)[..] else {
            panic!("trois compétitions");
        };
        let main: Vec<Stage> = Stage::ALL[4..].to_vec();
        let ranked =
            |e: EditionId, place: usize| TeamId(league_phase_ranking(w, e).rows[place - 1].team);
        // First of the first competition: 6 for taking part, 4 up to the ninth place, 2 to the
        // first one, 1.5 a round.
        let team = ranked(first, 1);
        let (points, rounds) = record(w, first, team, &main);
        assert_eq!(clubs[&team], points + 12_000 + 1_500 * rounds);
        // Twenty-fifth: taking part only.
        let team = ranked(first, 25);
        assert_eq!(clubs[&team], record(w, first, team, &main).0 + 6_000);
        // Last of the second one: at least 3 points; tenth of the third one: 15 steps of 0.125.
        let team = ranked(second, 36);
        assert_eq!(clubs[&team], record(w, second, team, &main).0.max(3_000));
        let team = ranked(third, 10);
        let phase = record(w, third, team, &[Stage::League]).0.max(2_500);
        let (points, rounds) = record(w, third, team, &main[1..]);
        assert_eq!(clubs[&team], phase + 1_875 + points + 500 * rounds);
        // Out in a qualifying round of the last competition: 1 to 2.5 points.
        let (f, exit) = (Stage::ALL.into_iter().zip([1_000, 1_500, 2_000, 2_500]))
            .find_map(|(stage, exit)| Some((matches_of(w, third, stage).next()?, exit)))
            .unwrap();
        let out = (w.outcomes_of(third).iter())
            .map(|o| w.outcomes[o.index()].team)
            .find(|t| [f.home, f.away].contains(t))
            .unwrap();
        assert_eq!(clubs[&out], exit);
    }

    #[test]
    fn points_count_from_the_draw_of_the_league_phase() {
        let mut sim = forty_qualified();
        let season = *sim.world().continental_seasons().last().unwrap();
        let ready = |w: &World| {
            let drawn = |e| matches_of(w, e, Stage::League).next().is_some();
            competitions(w).into_iter().all(drawn)
        };
        while !ready(sim.world()) {
            sim.advance_day();
        }
        let w = sim.world();
        let first = competitions(w)[0];
        assert!(matches_of(w, first, Stage::League).all(|f| f.score.is_none()));
        let points = season_points(w, season);
        let team = TeamId(league_phase_ranking(w, first).rows[0].team);
        assert!(points.clubs[&team] < 7_000, "{}", points.clubs[&team]);
    }

    #[test]
    fn a_nation_shares_its_points_between_its_clubs() {
        let sim = forty_finished();
        let w = sim.world();
        let season = *w.continental_seasons().last().unwrap();
        let editions = competitions(w);
        // A nation without league phase bonus: no club in the first competition nor in the first 24.
        let bonus = |e: EditionId, team: TeamId| {
            let table = league_phase_ranking(w, e).rows;
            let place = table.iter().position(|r| r.team == team.0);
            place.is_some_and(|p| p < 24 || e == editions[0])
        };
        let clubs_of = |e: EditionId, nation: NationId| -> Vec<TeamId> {
            let teams = w.teams_in_edition(e);
            teams.filter(|&t| w.nation_of_team(t) == nation).collect()
        };
        let nation = (nation_ranking(w, 2025).into_iter())
            .find(|&n| (editions.iter()).all(|&e| clubs_of(e, n).iter().all(|&t| !bonus(e, t))))
            .unwrap();
        let mut clubs = std::collections::BTreeSet::new();
        let mut total = 0;
        for &e in &editions {
            for team in clubs_of(e, nation) {
                clubs.insert(team);
                total += record(w, e, team, &Stage::ALL[..4]).0 / 2; // half points
                total += record(w, e, team, &Stage::ALL[4..]).0;
            }
        }
        assert!(total > 0 && clubs.len() > 1);
        let value = season_points(w, season).nations[&nation];
        assert_eq!(value, (total, clubs.len() as u16));
        assert_eq!(
            nation_season_value(w, nation, 2026),
            total / clubs.len() as u32
        );
    }

    #[test]
    fn opening_closes_the_season_before_and_feeds_the_access_list() {
        let mut sim = forty_finished();
        let live: Vec<u32> = (0..40)
            .map(|n| nation_season_value(sim.world(), NationId(n), 2026))
            .collect();
        sim.advance_until(Date::from_ymd(2027, 6, 20).unwrap());
        let w = sim.world();
        let [.., before, now] = w.continental_seasons() else {
            panic!("trois saisons");
        };
        assert!(w.seasons[before.index()].closed && !w.seasons[now.index()].closed);
        for (n, live) in (0..40).map(NationId).zip(live) {
            let row = (w.nation_coefficients_of(n))
                .find(|c| c.year == 2026)
                .unwrap();
            assert_eq!((row.points, row.synthetic), (live, false));
        }
        // Ranks two seasons old, performance places of the season just closed.
        let ranking = nation_ranking(w, 2025);
        let mut best: Vec<NationId> = ranking.clone();
        best.sort_by_key(|&n| Reverse(nation_season_value(w, n, 2026)));
        let mut performance = Vec::new();
        for e in competitions(w) {
            for &entry in w.entries_of(e) {
                let q = w.qualification_of(entry).unwrap();
                let nation = w.nation_of_team(w.entries[entry.index()].team);
                assert_eq!(ranking[usize::from(q.nation_rank) - 1], nation);
                if matches!(q.via, Via::Performance { .. }) {
                    performance.push(nation);
                }
            }
        }
        performance.sort_by_key(|n| best.iter().position(|b| b == n));
        assert_eq!(performance, best[..2]);
        assert_eq!(w.validate(), Ok(()));
    }
}
