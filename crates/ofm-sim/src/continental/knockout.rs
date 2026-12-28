//! Knockout phase: play-offs, fixed bracket, final.

use std::collections::BTreeMap;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{
    RoundSlot, Stage, assign_days, bracket_size, draw_bracket, draw_playoffs, knockout_stages,
    leg_days,
};
use ofm_world::{EditionId, FixtureId, Outcome, Reason, TeamId, World};

use super::{add_matches, league_phase_ranking, legs_of, losers, rules_of, shuffle, year_of};
use crate::Simulation;
use crate::knockout::{add_match, tie_winner};

/// Creates the matches of a knockout round. The play-offs and the first round of the bracket are
/// drawn among the places the rules pair; then the winners of neighbouring ties meet.
pub(super) fn draw(sim: &mut Simulation, edition: EditionId, stage: Stage) {
    let w = &sim.world;
    let key = (u64::from(edition.0) << 8) | u64::from(stage.round());
    let mut rng = Rng::substream(w.meta.seed, Stream::Draw, key);
    let ranking = league_phase_ranking(w, edition).rows;
    let b = bracket_size(ranking.len() as u32);
    let at = |place: u16| TeamId(ranking[usize::from(place) - 1].team);
    let winners = |stage: Stage| -> Vec<TeamId> {
        let ties = legs_of(w, edition, stage);
        ties.iter().map(|legs| tie_winner(w, legs)).collect()
    };
    let stages = knockout_stages(b);
    // Host of the return leg, then the other club; bracket order.
    let pairs: Vec<(TeamId, TeamId)> = match stages.iter().position(|&s| s == stage) {
        Some(0) => (draw_playoffs(b, &mut rng).into_iter())
            .map(|(seeded, unseeded)| (at(seeded), at(unseeded)))
            .collect(),
        Some(1) => {
            let ties = legs_of(w, edition, stages[0]);
            let through = |seeded: TeamId| {
                let of = |legs: &&Vec<FixtureId>| w.fixtures[legs[0].index()].away == seeded;
                let legs = ties.iter().find(of).expect("a seeded club plays off");
                tie_winner(w, legs)
            };
            (draw_bracket(b, &mut rng).into_iter())
                .map(|(direct, seeded)| (at(direct), through(at(seeded))))
                .collect()
        }
        Some(i) => {
            let held = held_places(w, edition);
            (winners(stages[i - 1]).chunks(2))
                .map(
                    |two| match held[&two[0]] < held[&two[1]] || stage == Stage::Final {
                        true => (two[0], two[1]),
                        false => (two[1], two[0]),
                    },
                )
                .collect()
        }
        None => unreachable!("not a round of this bracket: {stage:?}"),
    };
    let c = rules_of(w, edition);
    let year = year_of(w, edition);
    if stage == Stage::Final {
        let day = leg_days(c, stage, 0, year)[0].0;
        let plan = w.continental_edition(edition).expect("a planned edition");
        let venue = plan.final_venue;
        add_match(sim, edition, (stage.round(), 1), day, pairs[0], venue);
        return;
    }
    // Both legs of a tie fall on the same evening of their weeks.
    let mut rng = Rng::substream(w.meta.seed, Stream::Calendar, (1 << 40) | key);
    let mut evening: Vec<usize> = (0..pairs.len()).collect();
    shuffle(&mut evening, &mut rng);
    let days = [0, 1].map(|leg| -> Vec<Date> {
        let days = leg_days(c, stage, leg, year);
        let days = assign_days(&RoundSlot { days }, pairs.len(), 0);
        evening.iter().map(|&i| days[i]).collect()
    });
    let [first, second] = days;
    let away_first: Vec<(TeamId, TeamId)> = pairs.iter().map(|&(a, b)| (b, a)).collect();
    add_matches(sim, edition, (stage.round(), 1), &away_first, first);
    add_matches(sim, edition, (stage.round(), 2), &pairs, second);
}

/// The place each club defends: its own in the league phase, or the best one of the clubs it
/// knocked out.
fn held_places(w: &World, edition: EditionId) -> BTreeMap<TeamId, u16> {
    let ranking = league_phase_ranking(w, edition).rows;
    let mut held: BTreeMap<TeamId, u16> = (ranking.iter().zip(1..))
        .map(|(row, place)| (TeamId(row.team), place))
        .collect();
    for stage in knockout_stages(bracket_size(ranking.len() as u32)) {
        for legs in legs_of(w, edition, stage) {
            let f = &w.fixtures[legs[0].index()];
            if w.fixtures[legs[legs.len() - 1].index()].score.is_some() {
                let best = held[&f.home].min(held[&f.away]);
                held.insert(tie_winner(w, &legs), best);
            }
        }
    }
    held
}

/// Once every tie of the round is played: the losers are out, and the final gives the title.
pub(super) fn settle(sim: &mut Simulation, edition: EditionId, stage: Stage) {
    let out = losers(&sim.world, edition, stage);
    let last = stage == Stage::Final;
    for &(team, fixture) in &out {
        sim.world.add_outcome(Outcome {
            team,
            edition,
            position: if last { 2 } else { 0 },
            reason: Reason::Eliminated {
                round: stage.round(),
                fixture: Some(fixture),
            },
        });
    }
    if last {
        let fixture = out[0].1;
        sim.world.add_outcome(Outcome {
            team: tie_winner(&sim.world, &[fixture]),
            edition,
            position: 1,
            reason: Reason::Won {
                fixture: Some(fixture),
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use ofm_core::Date;
    use ofm_rules::{Stage, leg_days};
    use ofm_world::{
        CompetitionKind, EditionId, Fixture, GenParams, Reason, TeamId, World, WorldSize,
    };

    use crate::continental::{competitions, league_phase_ranking, matches_of};
    use crate::knockout::{competition, tie_winner};
    use crate::test_support::{forty_finished, rules};
    use crate::{Simulation, new_game};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// Place of each club in the league phase, from 1.
    fn places(w: &World, e: EditionId) -> BTreeMap<TeamId, u16> {
        (league_phase_ranking(w, e).rows.iter().zip(1..))
            .map(|(row, place)| (TeamId(row.team), place))
            .collect()
    }

    /// Ties of a round in creation order: host of the return leg, visitor, winner.
    fn ties(w: &World, e: EditionId, stage: Stage) -> Vec<(TeamId, TeamId, TeamId)> {
        let returns = |f: &&Fixture| f.leg == 2;
        (matches_of(w, e, stage).filter(returns))
            .map(|f| {
                let legs: Vec<_> = (w.fixtures_of(e).iter().copied())
                    .filter(|g| {
                        let g = &w.fixtures[g.index()];
                        g.round == f.round
                            && [f.home, f.away].contains(&g.home)
                            && [f.home, f.away].contains(&g.away)
                    })
                    .collect();
                assert_eq!(legs.len(), 2);
                (f.home, f.away, tie_winner(w, &legs))
            })
            .collect()
    }

    /// Checks the whole knockout phase of an edition whose bracket has `b` clubs.
    fn check_bracket(w: &World, e: EditionId, b: u16) {
        let place = places(w, e);
        let mut held = place.clone(); // the winner of a tie takes the better place of the two
        let advance = |held: &mut BTreeMap<TeamId, u16>, ties: &[(TeamId, TeamId, TeamId)]| {
            for &(host, visitor, winner) in ties {
                assert!(
                    held[&host] < held[&visitor],
                    "le mieux placé reçoit au retour"
                );
                let best = held[&host];
                held.insert(winner, best);
            }
        };
        let playoffs = ties(w, e, Stage::KnockoutPlayoff);
        assert_eq!(playoffs.len(), usize::from(b / 2));
        for &(host, visitor, _) in &playoffs {
            // 9-10 meet 23-24, 11-12 meet 21-22...
            let (up, down) = (place[&host], place[&visitor]);
            assert!((b / 2 + 1..=b).contains(&up), "{up}");
            assert_eq!((up - b / 2 - 1) / 2, (3 * b / 2 - down) / 2, "{up} {down}");
        }
        advance(&mut held, &playoffs);
        let rounds: &[Stage] = match b {
            16 => &[Stage::Last16, Stage::Quarter, Stage::Semi],
            _ => &[Stage::Quarter, Stage::Semi],
        };
        assert_eq!(
            matches_of(w, e, Stage::Last16).count(),
            if b == 16 { 16 } else { 0 }
        );
        let mut before: Vec<(TeamId, TeamId, TeamId)> = Vec::new();
        for (i, &stage) in rounds.iter().enumerate() {
            let now = ties(w, e, stage);
            assert_eq!(now.len(), usize::from(b / 2) >> i);
            for (k, &(host, visitor, _)) in now.iter().enumerate() {
                if i == 0 {
                    // A directly qualified club against the winner of its play-off.
                    let (up, down) = (place[&host], held[&visitor]);
                    assert!(up <= b / 2 && down > b / 2);
                    assert_eq!((up - 1) / 2, (b - down) / 2, "{up} {down}");
                } else {
                    // Winners of neighbouring ties: the bracket is fixed.
                    let from = BTreeSet::from([before[2 * k].2, before[2 * k + 1].2]);
                    assert_eq!(from, BTreeSet::from([host, visitor]));
                }
            }
            if i == 0 {
                // The first two of each pair of places are in opposite halves.
                let half =
                    |p: u16| now.iter().position(|t| place[&t.0] == p).unwrap() * 2 / now.len();
                for p in (1..b / 2).step_by(2) {
                    assert_ne!(half(p), half(p + 1), "{p}");
                }
            }
            advance(&mut held, &now);
            before = now;
        }
        let plan = w.continental_edition(e).unwrap();
        let finals: Vec<&Fixture> = matches_of(w, e, Stage::Final).collect();
        let [last] = finals[..] else {
            panic!("une seule finale");
        };
        assert_eq!((last.home, last.away), (before[0].2, before[1].2));
        assert_eq!(last.venue, plan.final_venue);
    }

    /// Every club of the edition has one outcome: a winner, a finalist, the others out before.
    fn check_outcomes(w: &World, e: EditionId) {
        let outcomes: Vec<_> = (w.outcomes_of(e).iter())
            .map(|o| &w.outcomes[o.index()])
            .collect();
        let teams: BTreeSet<TeamId> = outcomes.iter().map(|o| o.team).collect();
        assert_eq!(teams, w.teams_in_edition(e).collect());
        assert_eq!(teams.len(), outcomes.len(), "un seul bilan par club");
        let last = *w.fixtures_of(e).last().unwrap();
        let champion = tie_winner(w, &[last]);
        for o in outcomes {
            let round = Stage::Final.round();
            match o.position {
                1 => assert_eq!(
                    (o.team, o.reason),
                    (
                        champion,
                        Reason::Won {
                            fixture: Some(last)
                        }
                    )
                ),
                2 => assert_eq!(
                    o.reason,
                    Reason::Eliminated {
                        round,
                        fixture: Some(last)
                    }
                ),
                _ => assert!(matches!(o.reason, Reason::Eliminated { round, .. } if round < 10)),
            }
        }
    }

    #[test]
    fn knockout_follows_the_fixed_bracket() {
        let sim = forty_finished();
        let w = sim.world();
        let conf = w.rules.continental.as_ref().unwrap();
        for (&e, c) in competitions(w).iter().zip(&conf.competitions) {
            check_bracket(w, e, 16);
            check_outcomes(w, e);
            for f in w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()]) {
                let stage = Stage::from_round(f.round).unwrap();
                let leg = usize::from(f.leg) - 1;
                assert!(leg_days(c, stage, leg, 2026).iter().any(|d| d.0 == f.date));
            }
        }
        let last = |e: EditionId| w.fixtures[w.fixtures_of(e).last().unwrap().index()].date;
        assert_eq!(last(competitions(w)[0]), d(2027, 6, 5));
    }

    #[test]
    fn small_world_bracket_starts_at_the_quarter_finals() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        sim.advance_until(d(2027, 6, 6));
        let w = sim.world();
        let mut brackets = Vec::new();
        for e in competitions(w) {
            let size = w.continental_edition(e).unwrap().size;
            let b = if size >= 24 { 16 } else { 8 };
            check_bracket(w, e, b);
            check_outcomes(w, e);
            brackets.push(b);
        }
        assert_eq!(brackets, [16, 8]);
    }

    #[test]
    fn supercup_is_played_in_august_and_has_a_winner() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        sim.advance_until(d(2026, 8, 13));
        let w = sim.world();
        let season = *w.continental_seasons().last().unwrap();
        let supercup = *(w.editions_of_season(season).iter())
            .find(|&&e| competition(w, e).kind == CompetitionKind::ContinentalSupercup)
            .unwrap();
        let score = w.fixtures[w.fixtures_of(supercup)[0].index()]
            .score
            .unwrap();
        assert_eq!(score.home == score.away, score.penalties.is_some());
        assert!(score.extra.is_none());
        let mut positions: Vec<u16> = (w.outcomes_of(supercup).iter())
            .map(|o| w.outcomes[o.index()].position)
            .collect();
        positions.sort_unstable();
        assert_eq!(positions, [1, 2]);
    }

    #[test]
    fn a_game_saved_in_the_knockout_phase_goes_on_the_same() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        for day in [
            d(2027, 1, 30),
            d(2027, 2, 13),
            d(2027, 3, 20),
            d(2027, 5, 1),
        ] {
            sim.advance_until(day);
            assert_eq!(
                Simulation::new(sim.world().clone()).agenda,
                sim.agenda,
                "{day}"
            );
        }
    }
}
