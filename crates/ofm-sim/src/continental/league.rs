//! League phase: pots, draw, table, and who goes home.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{
    LpDraw, LpTeam, Played, Ranking, RoundSlot, Row, Stage, assign_days, bracket_size,
    draw_league_phase, leg_days, rank_from,
};
use ofm_world::{EditionId, Outcome, Reason, TeamId, World};

use super::{add_matches, alive, club_coefficient, matches_of, rules_of, shuffle, winner, year_of};
use crate::Simulation;

/// Draws tried to keep two clubs of one city from hosting on a matchday of a single day.
const TRIES: usize = 200;

/// The table of the league phase of a continental edition; empty before its draw.
pub fn league_phase_ranking(w: &World, edition: EditionId) -> Ranking {
    let matches = || matches_of(w, edition, Stage::League);
    let teams: BTreeSet<TeamId> = matches().flat_map(|f| [f.home, f.away]).collect();
    let rows = (w.entries_of(edition).iter())
        .map(|e| &w.entries[e.index()])
        .filter(|e| teams.contains(&e.team))
        .map(|e| Row {
            team: e.team.0,
            cards: e.cards,
            ..Row::default()
        })
        .collect();
    let played: Vec<Played> = matches()
        .filter_map(|f| {
            let score = f.score?;
            Some(Played {
                home: f.home.0,
                away: f.away.0,
                home_goals: score.home,
                away_goals: score.away,
            })
        })
        .collect();
    let year = year_of(w, edition);
    let coefficients: Vec<(u32, u32)> = (teams.iter())
        .map(|&t| (t.0, club_coefficient(w, t, year - 1)))
        .collect();
    rank_from(
        rows,
        &played,
        w.rules.defaults.points,
        &rules_of(w, edition).tie_breakers,
        &[],
        &coefficients,
        &mut Rng::substream(w.meta.seed, Stream::Lots, u64::from(edition.0)),
    )
}

/// Draws the league phase and its calendar. The pots follow the coefficients, behind the holder
/// of the competition when it defends its title.
pub(super) fn draw(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let year = year_of(w, edition);
    let c = rules_of(w, edition);
    let mut teams: Vec<TeamId> = (alive(w, edition, Stage::League).into_iter())
        .map(|(team, _)| team)
        .collect();
    let plan = w.continental_edition(edition).expect("a planned edition");
    assert_eq!(
        teams.len(),
        usize::from(plan.size),
        "clubs présents en phase de ligue"
    );
    let holder = titleholder(w, edition);
    teams.sort_by_cached_key(|&t| {
        let coefficient = club_coefficient(w, t, year - 1);
        (Some(t) != holder, Reverse(coefficient), t)
    });
    let field: Vec<LpTeam> = (teams.iter())
        .map(|&t| LpTeam {
            id: t.0,
            nation: w.nation_of_team(t).0,
        })
        .collect();
    let legs: Vec<Vec<(Date, u8)>> = (0..usize::from(c.league_phase.matchdays()))
        .map(|leg| leg_days(c, Stage::League, leg, year))
        .collect();

    let key = (u64::from(edition.0) << 8) | u64::from(Stage::League.round());
    let mut rng = Rng::substream(w.meta.seed, Stream::Draw, key);
    let mut draws = (0..TRIES).map(|_| draw_league_phase(&field, &c.league_phase, &mut rng));
    // shortcut: the other competitions and the moves for rest are not looked at, do it once an
    // imported world has several clubs of one city in one competition.
    let mut best = draws.next().expect("at least one draw");
    let mut clashes = city_clashes(w, &best, &legs);
    while let Some(next) = (clashes > 0).then(|| draws.next()).flatten() {
        let n = city_clashes(w, &next, &legs);
        if n < clashes {
            (best, clashes) = (next, n);
        }
    }

    let mut rng = Rng::substream(w.meta.seed, Stream::Calendar, (1 << 40) | key);
    for (matchday, days) in (1..).zip(legs) {
        let mut pairs: Vec<(TeamId, TeamId)> = (best.matches.iter())
            .filter(|m| m.matchday == matchday)
            .map(|m| (TeamId(m.home), TeamId(m.away)))
            .collect();
        shuffle(&mut pairs, &mut rng);
        let days = assign_days(&RoundSlot { days }, pairs.len(), 0);
        add_matches(
            sim,
            edition,
            (Stage::League.round(), matchday),
            &pairs,
            days,
        );
    }
}

/// The winner of the previous edition of the same competition.
fn titleholder(w: &World, edition: EditionId) -> Option<TeamId> {
    let editions = w.editions_of_competition(w.editions[edition.index()].competition);
    let before = editions.iter().rev().find(|&&e| e < edition)?;
    winner(w, *before)
}

/// Clubs that would have to host on the same day as a neighbour: more hosts in a city than the
/// matchday has days.
fn city_clashes(w: &World, draw: &LpDraw, legs: &[Vec<(Date, u8)>]) -> usize {
    let mut hosts = BTreeMap::new();
    for m in &draw.matches {
        let city = w.city_of_team(TeamId(m.home));
        *hosts.entry((m.matchday, city)).or_insert(0) += 1;
    }
    (hosts.into_iter())
        .map(|((matchday, _), n): (_, usize)| {
            n.saturating_sub(legs[usize::from(matchday) - 1].len())
        })
        .sum()
}

/// Once every match is played: the clubs below the play-off places are out.
pub(super) fn settle(sim: &mut Simulation, edition: EditionId) {
    let table = league_phase_ranking(&sim.world, edition).rows;
    let through = 3 * bracket_size(table.len() as u32) as usize / 2;
    for row in &table[through..] {
        sim.world.add_outcome(Outcome {
            team: TeamId(row.team),
            edition,
            position: 0,
            reason: Reason::Eliminated {
                round: Stage::League.round(),
                fixture: None,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;
    use std::collections::{BTreeMap, BTreeSet};

    use ofm_core::Date;
    use ofm_rules::{Stage, leg_days};
    use ofm_world::{EditionId, Fixture, Reason, TeamId, World};

    use super::*;
    use crate::continental::{club_coefficient, competitions, winner};
    use crate::test_support::{forty_qualified, forty_ranked};

    fn league_matches(w: &World, e: EditionId) -> Vec<&Fixture> {
        (w.fixtures_of(e).iter())
            .map(|f| &w.fixtures[f.index()])
            .filter(|f| f.round == Stage::League.round())
            .collect()
    }

    fn played_on(w: &World, e: EditionId, matchday: u8) -> BTreeSet<Date> {
        (league_matches(w, e).iter())
            .filter(|f| f.leg == matchday)
            .map(|f| f.date)
            .collect()
    }

    #[test]
    fn league_phase_is_drawn_and_played_by_the_rules() {
        let sim = forty_ranked();
        let w = sim.world();
        let conf = w.rules.continental.as_ref().unwrap();
        let editions = competitions(w);
        assert_eq!(editions.len(), 3);
        for (&e, c) in editions.iter().zip(&conf.competitions) {
            let matchdays = c.league_phase.matchdays();
            let matches = league_matches(w, e);
            assert_eq!(matches.len(), 36 * usize::from(matchdays) / 2);
            let mut home: BTreeMap<TeamId, u8> = BTreeMap::new();
            for f in &matches {
                assert!(f.score.is_some());
                assert_ne!(w.nation_of_team(f.home), w.nation_of_team(f.away));
                let days = leg_days(c, Stage::League, usize::from(f.leg) - 1, 2026);
                assert!(days.iter().any(|&(day, _)| day == f.date), "{f:?}");
                *home.entry(f.home).or_default() += 1;
            }
            assert!(home.len() == 36 && home.values().all(|&n| n == matchdays / 2));
            let table = league_phase_ranking(w, e).rows;
            assert_eq!(table.len(), 36);
            assert!(table.iter().all(|r| r.played == u16::from(matchdays)));
            // The first 24 play on, the others are out of every competition.
            let out: BTreeSet<u32> = (w.outcomes_of(e).iter())
                .map(|o| &w.outcomes[o.index()])
                .filter(|o| {
                    let round = Stage::League.round();
                    o.reason
                        == Reason::Eliminated {
                            round,
                            fixture: None,
                        }
                })
                .map(|o| o.team.0)
                .collect();
            let last: BTreeSet<u32> = table[24..].iter().map(|r| r.team).collect();
            assert_eq!(out, last);
        }
        let first = editions[0];
        assert_eq!(played_on(w, first, 1).len(), 3);
        assert_eq!(played_on(w, first, 2).len(), 2);
        let last_night = Date::from_ymd(2027, 1, 27).unwrap();
        assert_eq!(played_on(w, first, 8), BTreeSet::from([last_night]));
    }

    #[test]
    fn pots_follow_coefficients_behind_the_titleholder() {
        let sim = forty_ranked();
        let w = sim.world();
        let conf = w.rules.continental.as_ref().unwrap();
        let before = w.continental_seasons()[0];
        let titleholder = winner(w, w.editions_of_season(before)[0]).unwrap();
        for (&e, c) in competitions(w).iter().zip(&conf.competitions) {
            let matches = league_matches(w, e);
            let mut teams: Vec<TeamId> = (matches.iter().map(|f| f.home))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            teams.sort_by_key(|&t| (t != titleholder, Reverse(club_coefficient(w, t, 2025)), t));
            assert_eq!(teams[0] == titleholder, c.tier == 1);
            let phase = &c.league_phase;
            for pot in teams.chunks(36 / usize::from(phase.pots)) {
                for &team in &teams {
                    let met = (matches.iter())
                        .filter(|f| f.home == team && pot.contains(&f.away))
                        .chain(
                            matches
                                .iter()
                                .filter(|f| f.away == team && pot.contains(&f.home)),
                        );
                    assert_eq!(met.count(), usize::from(phase.per_pot));
                }
            }
        }
    }

    #[test]
    fn clubs_of_one_city_are_not_drawn_to_host_on_the_same_day() {
        let mut sim = forty_qualified(); // the first competition was drawn the day before
        let mut neighbours = Vec::new();
        let editions = competitions(&sim.world).split_off(1);
        for e in editions {
            assert!(league_matches(&sim.world, e).is_empty());
            // Two compatriots of each competition move to one city.
            let teams: Vec<TeamId> = (super::super::alive(&sim.world, e, Stage::League).iter())
                .map(|&(t, _)| t)
                .collect();
            let nation = |t: TeamId| sim.world.nation_of_team(t);
            let pair = (teams.iter().enumerate())
                .find_map(|(i, &a)| {
                    let b = teams[i + 1..].iter().find(|&&b| nation(a) == nation(b))?;
                    Some((a, *b))
                })
                .unwrap();
            let club = |t: TeamId| sim.world.teams[t.index()].club().index();
            let (a, b) = (club(pair.0), club(pair.1));
            sim.world.clubs[b].city = sim.world.clubs[a].city;
            neighbours.push((e, pair));
        }
        sim.advance_day();
        for (e, (a, b)) in neighbours {
            let nights = |t: TeamId| -> BTreeSet<Date> {
                (league_matches(&sim.world, e).iter())
                    .filter(|f| f.home == t)
                    .map(|f| f.moved_from.unwrap_or(f.date)) // rest may move a match after
                    .collect()
            };
            assert!(nights(a).len() >= 3);
            assert!(nights(a).is_disjoint(&nights(b)), "{e:?}");
        }
    }
}
