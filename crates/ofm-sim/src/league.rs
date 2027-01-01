//! League closing: final ranking, outcomes, the decider match of a decisive perfect tie, and
//! the opening of the play-offs once every league of the season is over.

use ofm_core::{Rng, Stream};
use ofm_rules::{LastResort, Played, Ranking, Row, Separator, Side, rank_from, seat_position};
use ofm_world::{
    CompetitionId, CompetitionKind, Edition, EditionId, Entry, Outcome, Reason, SeasonId, TeamId,
    World,
};

use crate::Simulation;
use crate::control::withdrawn;
use crate::knockout::{self, competition, dates_of, national_stadium, profile_index, tie_winner};
use crate::plan::{editions, leagues};

/// The table of a league: the points withdrawn, its played matches under the profile's points and tie-breakers, then
/// the season's decider matches between two of its teams, then lots (stream `Lots`, key the
/// edition). The table shown is the one the league closed on.
pub fn league_ranking(world: &World, edition: EditionId) -> Ranking {
    let profile = &world.rules.profiles[profile_index(world, edition)];
    let entries = || {
        let ids = world.entries_of(edition).iter();
        ids.map(|e| &world.entries[e.index()])
    };
    let teams: Vec<u32> = entries().map(|e| e.team.0).collect();
    let played: Vec<Played> = world
        .fixtures_of(edition)
        .iter()
        .filter_map(|f| {
            let fx = &world.fixtures[f.index()];
            fx.score.map(|s| Played {
                home: fx.home.0,
                away: fx.away.0,
                home_goals: s.home,
                away_goals: s.away,
            })
        })
        .collect();
    let season = world.editions[edition.index()].season;
    let deciders = decider_of(world, season).1;
    let decided: Vec<(u32, u32)> = deciders
        .map_or(&[][..], |d| world.fixtures_of(d))
        .iter()
        .filter(|f| {
            let fx = &world.fixtures[f.index()];
            fx.score.is_some() && teams.contains(&fx.home.0) && teams.contains(&fx.away.0)
        })
        .map(|&f| {
            let winner = tie_winner(world, &[f]);
            let loser = knockout::other(&world.fixtures[f.index()], winner);
            (winner.0, loser.0)
        })
        .collect();
    let start = |e: &Entry| Row {
        team: e.team.0,
        points: -withdrawn(world, world.teams[e.team.index()].club(), season),
        cards: e.cards,
        ..Row::default()
    };
    let mut rng = Rng::substream(world.meta.seed, Stream::Lots, u64::from(edition.0));
    rank_from(
        entries().map(start).collect(),
        &played,
        profile.points(),
        &profile.tie_breakers,
        &decided,
        &[],
        &mut rng,
    )
}

/// Positions `p` whose line with `p + 1` decides something: the title, the promotion places
/// (`up_above`), the relegation places (`down_below`) and each side of a run of play-off
/// `seats` (`min − 1` and `max` for a single run). Sorted, within `1..size`.
pub(crate) fn decisive_lines(size: u32, up_above: u8, down_below: u8, seats: &[u32]) -> Vec<u32> {
    let seat = |p: u32| seats.contains(&p);
    let mut lines: Vec<u32> = (1..size).filter(|&p| seat(p) != seat(p + 1)).collect();
    lines.extend([
        1,
        u32::from(up_above),
        size.saturating_sub(u32::from(down_below)),
    ]);
    lines.retain(|p| (1..size).contains(p));
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// Two teams level on every criterion, alone in their tied group, across a decisive line.
pub(crate) fn needs_decider(ranking: &Ranking, lines: &[u32]) -> Option<(u32, u32)> {
    // rows `i` and `i + 1` are still level once every criterion is applied
    let level = |i: usize| {
        ranking
            .splits
            .iter()
            .any(|s| s.upper == i && matches!(s.by, Separator::Lots | Separator::Decider))
    };
    ranking
        .splits
        .iter()
        .find(|s| {
            s.by == Separator::Lots
                && lines.contains(&(s.upper as u32 + 1))
                && !s.upper.checked_sub(1).is_some_and(level)
                && !level(s.upper + 1)
        })
        .map(|s| (ranking.rows[s.upper].team, ranking.rows[s.upper + 1].team))
}

/// Writes the outcomes of a league whose matches are over: position, then promoted, relegated,
/// play-off seat or stay. With a decider as last resort, a decisive perfect tie between two
/// teams first gets its decider match, on the season's decider date at the national stadium.
pub(crate) fn close_league(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let season = w.editions[edition.index()].season;
    let tier = usize::from(competition(w, edition).tier); // 1 = top
    let profile = profile_index(w, edition);
    let size = w.entries_of(edition).len() as u32;
    let above = (tier > 1).then(|| w.rules.boundary(profile, tier - 2));
    let below = (tier < leagues(w, season).len()).then(|| w.rules.boundary(profile, tier - 1));
    let mut seats = Vec::new();
    for (boundary, side) in [(above, Side::Lower), (below, Side::Upper)] {
        let rounds = boundary.map_or(&[][..], |b| &b.playoff);
        let ranks = rounds.iter().flat_map(|r| &r.seats);
        seats.extend(
            ranks
                .filter(|s| s.side == side)
                .map(|s| seat_position(s.rank, size)),
        );
    }
    let up = above.map_or(0, |b| b.up);
    let down = below.map_or(0, |b| b.down);
    let ranking = league_ranking(w, edition);
    if w.rules.profiles[profile].last_resort == LastResort::Decider {
        let pairs: Vec<(u32, u32)> = decisive_lines(size, up, down, &seats)
            .into_iter()
            .filter_map(|line| needs_decider(&ranking, &[line]))
            .collect();
        if !pairs.is_empty() {
            add_deciders(sim, edition, &ranking, &pairs);
            return;
        }
    }
    let outcomes: Vec<Outcome> = (ranking.rows.iter().zip(1u16..))
        .map(|(row, position)| {
            let p = u32::from(position);
            let reason = if p <= u32::from(up) {
                Reason::Promoted { places: up }
            } else if p + u32::from(down) > size {
                Reason::Relegated { places: down }
            } else if seats.contains(&p) {
                Reason::PlayoffSpot
            } else {
                Reason::Stay
            };
            Outcome {
                team: TeamId(row.team),
                edition,
                position,
                reason,
            }
        })
        .collect();
    for o in outcomes {
        sim.world.add_outcome(o);
    }
}

/// One decider match per pair of `league`, in the season's decider edition (created at need).
fn add_deciders(sim: &mut Simulation, league: EditionId, ranking: &Ranking, pairs: &[(u32, u32)]) {
    let w = &sim.world;
    let season = w.editions[league.index()].season;
    let (competition, existing) = decider_of(w, season);
    let date = dates_of(w, league).decider;
    assert!(
        date > w.meta.today,
        "match d'appui prévu le {:?}, déjà passé le {:?}",
        date.ymd(),
        w.meta.today.ymd()
    );
    let venue = national_stadium(w, league);
    let position = |team: u32| {
        let i = ranking.rows.iter().position(|r| r.team == team);
        i.expect("a ranked team") as u16 + 1
    };
    let decider = existing.unwrap_or_else(|| {
        sim.world.add_edition(Edition {
            competition,
            season,
        })
    });
    for &(home, away) in pairs {
        for team in [home, away] {
            sim.world.add_entry(Entry {
                team: TeamId(team),
                edition: decider,
                round: 1,
                seed: position(team),
                cards: 0,
            });
        }
        let pair = (TeamId(home), TeamId(away));
        knockout::add_match(sim, decider, (1, 1), date, pair, venue);
    }
}

/// Once every league with the dates of its lower division has its outcomes, and only once: the entries of each
/// play-off (seed: position in the upper division, or its size plus the position in the lower
/// one), then the matches of its first round.
pub(crate) fn open_playoffs(sim: &mut Simulation, season: SeasonId) {
    let w = &sim.world;
    let leagues = leagues(w, season);
    let playoffs = editions(w, season, CompetitionKind::Playoff);
    let nation = &w.nations[w.season_nation(season).index()];
    let calendar = &w.rules.calendars[usize::from(nation.calendar)];
    let closed = [false, true].map(|lower| {
        let mut all = leagues.iter().enumerate();
        all.all(|(tier, &e)| calendar.is_lower(tier) != lower || !w.outcomes_of(e).is_empty())
    });
    let ready: Vec<EditionId> = (playoffs.into_iter())
        .filter(|&e| {
            let lower = calendar.is_lower(usize::from(competition(w, e).tier));
            closed[usize::from(lower)] && w.entries_of(e).is_empty()
        })
        .collect();
    for edition in ready {
        let w = &sim.world;
        let upper = usize::from(competition(w, edition).tier) - 1; // index of the upper division
        let upper_size = w.entries_of(leagues[upper]).len() as u32;
        let boundary = w.rules.boundary(profile_index(w, edition), upper);
        let mut entries = Vec::new();
        for (round, r) in (1u8..).zip(&boundary.playoff) {
            for seat in &r.seats {
                let (league, offset) = match seat.side {
                    Side::Upper => (leagues[upper], 0),
                    Side::Lower => (leagues[upper + 1], upper_size),
                };
                let position = seat_position(seat.rank, w.entries_of(league).len() as u32);
                let team = (w.outcomes_of(league).iter())
                    .map(|o| &w.outcomes[o.index()])
                    .find(|o| u32::from(o.position) == position)
                    .expect("every seat holds a ranked team: checked when the game is created")
                    .team;
                entries.push(Entry {
                    team,
                    edition,
                    round,
                    seed: (offset + position) as u16,
                    cards: 0,
                });
            }
        }
        for entry in entries {
            sim.world.add_entry(entry);
        }
        knockout::playoff_round(sim, edition, 1);
    }
}

/// After a day of matches of `edition`: a league whose matches are all played closes; a decider
/// played gives its outcomes and closes the league of its two teams.
pub(crate) fn progress(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    match competition(w, edition).kind {
        CompetitionKind::League => {
            // from the end: until the last day, an unplayed match comes up at once
            let fixtures = w.fixtures_of(edition).iter().rev();
            if fixtures
                .map(|f| &w.fixtures[f.index()])
                .all(|f| f.score.is_some())
            {
                close(sim, edition);
            }
        }
        CompetitionKind::Decider => {
            for f in w.fixtures_of(edition).to_vec() {
                let w = &sim.world;
                let fx = &w.fixtures[f.index()];
                let done =
                    (w.outcomes_of(edition).iter()).any(|o| w.outcomes[o.index()].team == fx.home);
                if fx.score.is_none() || done {
                    continue;
                }
                let winner = tie_winner(w, &[f]);
                let loser = knockout::other(fx, winner);
                let league = (w.league_at(winner, fx.date))
                    .expect("a decider is played between two teams of a league");
                let fixture = Some(f);
                sim.world.add_outcome(Outcome {
                    team: winner,
                    edition,
                    position: 1,
                    reason: Reason::Won { fixture },
                });
                sim.world.add_outcome(Outcome {
                    team: loser,
                    edition,
                    position: 2,
                    reason: Reason::Eliminated { round: 1, fixture },
                });
                close(sim, league);
            }
        }
        _ => {}
    }
}

/// Closes a league not closed yet, once its deciders are all played (rest may put one back), then
/// opens the play-offs when it was the last they wait for.
fn close(sim: &mut Simulation, league: EditionId) {
    let w = &sim.world;
    let season = w.editions[league.index()].season;
    let deciders = decider_of(w, season)
        .1
        .map_or(&[][..], |e| w.fixtures_of(e));
    let waiting = (deciders.iter().map(|f| &w.fixtures[f.index()]))
        .any(|f| f.score.is_none() && w.teams_in_edition(league).any(|t| t == f.home));
    if waiting || !w.outcomes_of(league).is_empty() {
        return;
    }
    close_league(sim, league);
    open_playoffs(sim, season);
}

/// The decider competition of the season's nation, and its edition of the season once created.
fn decider_of(world: &World, season: SeasonId) -> (CompetitionId, Option<EditionId>) {
    let nation = world.season_nation(season);
    let competition = *(world.competitions_of(nation).iter())
        .find(|c| world.competitions[c.index()].kind == CompetitionKind::Decider)
        .expect("every nation has a decider competition");
    (competition, world.edition_of(competition, season))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::league;
    use crate::test_support::*;
    use crate::{Simulation, new_game};
    use ofm_rules::{Row, Separator, Split, season_dates};
    use ofm_world::{
        CompetitionKind, GenParams, NationId, Outcome, Reason, Score, SeasonId, TeamId, WorldSize,
    };

    #[test]
    fn decisive_lines_examples() {
        assert_eq!(decisive_lines(18, 0, 2, &[16]), [1, 15, 16]);
        assert_eq!(decisive_lines(14, 2, 3, &[3, 4, 5, 6]), [1, 2, 6, 11]);
        assert_eq!(decisive_lines(1, 0, 0, &[]), Vec::<u32>::new());
        // a middle division with seats on both boundaries: each run has its two lines
        assert_eq!(decisive_lines(16, 2, 2, &[3, 4, 14]), [1, 2, 4, 13, 14]);
    }

    #[test]
    fn only_a_pair_alone_in_its_tie_on_a_decisive_line_needs_a_decider() {
        let lots = |upper| Split {
            upper,
            by: Separator::Lots,
            values: (0, 0),
        };
        let rows = (1..=4)
            .map(|team| Row {
                team,
                ..Row::default()
            })
            .collect();
        let three = Ranking {
            rows,
            splits: vec![lots(0), lots(1)],
        };
        assert_eq!(needs_decider(&three, &[1, 2]), None); // three level: lots
        let pair = Ranking {
            splits: vec![lots(1)],
            ..three
        };
        assert_eq!(needs_decider(&pair, &[2]), Some((2, 3)));
        assert_eq!(needs_decider(&pair, &[1, 3]), None); // not a decisive line
    }

    /// Advances to the day after the last play-off date of nation 0's current season.
    fn through_playoffs(sim: &mut Simulation) -> SeasonId {
        let w = sim.world();
        let season = current_season(sim);
        let model = &w.rules.calendars[w.nations[0].calendar as usize];
        let last = *season_dates(model, w.seasons[season.index()].start.ymd().0)
            .playoffs
            .last()
            .unwrap();
        sim.advance_until(last.add_days(1));
        season
    }

    #[test]
    fn leagues_close_with_reasons_and_playoffs_follow() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let season = through_playoffs(&mut sim);
        let w = sim.world();
        let profile = &w.rules.profiles[w.nations[0].profile as usize];
        let b0 = &profile.boundaries[0];
        for e in leagues_of(w, season) {
            let outcomes: Vec<&Outcome> = w
                .outcomes_of(e)
                .iter()
                .map(|o| &w.outcomes[o.index()])
                .collect();
            assert_eq!(outcomes.len(), w.entries_of(e).len());
            let tier = w.competitions[w.editions[e.index()].competition.index()].tier;
            let count = |f: fn(&Reason) -> bool| outcomes.iter().filter(|o| f(&o.reason)).count();
            if tier == 1 {
                assert_eq!(
                    count(|r| matches!(r, Reason::Relegated { .. })),
                    usize::from(b0.down)
                );
            }
            if tier == 2 {
                assert_eq!(
                    count(|r| matches!(r, Reason::Promoted { .. })),
                    usize::from(b0.up)
                );
            }
        }
        let playoff = edition_of_kind(w, season, CompetitionKind::Playoff);
        let won = w
            .outcomes_of(playoff)
            .iter()
            .filter(|o| matches!(w.outcomes[o.index()].reason, Reason::Won { .. }))
            .count();
        assert_eq!(won, 1);
        // the play-off seats are exactly the play-off entries, seeded by league position
        let leagues = leagues_of(w, season);
        let spots: BTreeSet<TeamId> = (leagues.iter())
            .flat_map(|&e| w.outcomes_of(e))
            .map(|o| &w.outcomes[o.index()])
            .filter(|o| o.reason == Reason::PlayoffSpot)
            .map(|o| o.team)
            .collect();
        let playoffs = editions(w, season, CompetitionKind::Playoff);
        let entered: BTreeSet<TeamId> = (playoffs.iter())
            .flat_map(|&e| w.teams_in_edition(e))
            .collect();
        assert!(!spots.is_empty());
        assert_eq!(spots, entered);
        for &p in &playoffs {
            let upper = usize::from(w.competitions[w.editions[p.index()].competition.index()].tier);
            let upper_size = w.entries_of(leagues[upper - 1]).len() as u16;
            for entry in w.entries_of(p).iter().map(|e| &w.entries[e.index()]) {
                let position_in = |league: EditionId| {
                    (w.outcomes_of(league).iter())
                        .map(|o| &w.outcomes[o.index()])
                        .find(|o| o.team == entry.team)
                        .map(|o| o.position)
                };
                let seed = position_in(leagues[upper - 1])
                    .or_else(|| position_in(leagues[upper]).map(|pos| upper_size + pos))
                    .unwrap();
                assert_eq!(entry.seed, seed, "{:?}", entry.team);
            }
        }
    }

    #[test]
    fn better_ranked_ties_need_no_extra_time() {
        let mut r = rules();
        r.profiles.retain(|p| p.name == "quartet"); // the better ranked goes through on a level tie
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), r, 7).unwrap();
        let season = through_playoffs(&mut sim);
        let w = sim.world();
        let playoff = edition_of_kind(w, season, CompetitionKind::Playoff);
        assert!(!w.fixtures_of(playoff).is_empty());
        for f in w
            .fixtures_of(playoff)
            .iter()
            .map(|f| &w.fixtures[f.index()])
        {
            let s = f.score.unwrap();
            assert_eq!((s.extra, s.penalties), (None, None));
        }
        assert_eq!(
            w.outcomes_of(playoff)
                .iter()
                .filter(|o| matches!(w.outcomes[o.index()].reason, Reason::Won { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn two_leg_ties_are_decided_on_the_second_leg() {
        let mut r = rules();
        r.profiles.retain(|p| p.name == "broad"); // two legs, then a final on neutral ground
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), r, 7).unwrap();
        let season = through_playoffs(&mut sim);
        let w = sim.world();
        let playoff = edition_of_kind(w, season, CompetitionKind::Playoff);
        let national = w.national_stadium(NationId(0));
        let fixtures = w.fixtures_of(playoff);
        assert_eq!(fixtures.len(), 5); // two ties over two legs, then the final
        for &f in fixtures {
            let fx = &w.fixtures[f.index()];
            let last_leg = fx.round == 2 || fx.leg == 2;
            assert_eq!(crate::knockout::decisive_leg(w, f).is_some(), last_leg);
            if !last_leg {
                let s = fx.score.unwrap();
                assert_eq!((s.extra, s.penalties), (None, None));
            }
            let host = if fx.round == 2 {
                national
            } else {
                w.home_stadium(fx.home)
            };
            assert_eq!(fx.venue, host);
        }
        let first_legs: Vec<_> = fixtures
            .iter()
            .map(|f| &w.fixtures[f.index()])
            .filter(|f| f.leg == 1 && f.round == 1)
            .collect();
        let seed = |t: TeamId| {
            (w.entries_of(playoff).iter())
                .map(|e| &w.entries[e.index()])
                .find(|e| e.team == t)
                .unwrap()
                .seed
        };
        assert!(!first_legs.is_empty());
        for leg in first_legs {
            // the first leg at the worse ranked, the return at the better ranked, later
            assert!(seed(leg.home) > seed(leg.away));
            let ret = fixtures
                .iter()
                .map(|f| &w.fixtures[f.index()])
                .find(|f| f.leg == 2 && f.home == leg.away && f.away == leg.home)
                .unwrap();
            assert!(ret.date > leg.date);
        }
    }

    /// Two pairs level on decisive lines, and a decider that rest puts back: the league waits for
    /// both, and draws neither again.
    #[test]
    fn a_league_waits_for_all_its_deciders() {
        let mut r = rules();
        r.profiles.retain(|p| p.name == "broad"); // last resort: a decider
        let mut w = new_game(&GenParams::preset(WorldSize::Demo), r, 7)
            .unwrap()
            .into_world();
        let season = w.season_at(NationId(0), w.meta.today).unwrap();
        let top = leagues_of(&w, season)[0];
        let mut teams: Vec<TeamId> = w.teams_in_edition(top).collect();
        teams.sort_unstable();
        // The first two and the last two of the table are level, unless a line between them does
        // not count: take the pairs on both sides of two decisive lines.
        let profile = usize::from(w.nations[0].profile);
        let down = u32::from(w.rules.boundary(profile, 0).down);
        let size = teams.len() as u32;
        let level = |i: usize| i == 0 || i as u32 == size - down - 1;
        for f in w.fixtures_of(top).to_vec() {
            let fx = &mut w.fixtures[f.index()];
            let rank = |t: TeamId| teams.iter().position(|&x| x == t).unwrap();
            let (h, a) = (rank(fx.home), rank(fx.away));
            let (home, away) = if h.abs_diff(a) == 1 && level(h.min(a)) {
                (0, 0)
            } else if h < a {
                (1, 0)
            } else {
                (0, 1)
            };
            fx.score = Some(Score {
                home,
                away,
                extra: None,
                penalties: None,
            });
        }
        let mut sim = Simulation::new(w);
        league::close_league(&mut sim, top);
        let decider = edition_of_kind(sim.world(), season, CompetitionKind::Decider);
        let deciders = sim.world().fixtures_of(decider).to_vec();
        assert_eq!(deciders.len(), 2);
        // The second is played two days after the first.
        let day = sim.world.fixtures[deciders[1].index()].date.add_days(2);
        sim.world.move_fixture(deciders[1], day);
        let mut sim = Simulation::new(sim.world);
        sim.advance_until(day);
        assert!(sim.world().outcomes_of(top).is_empty());
        sim.advance_day();
        let w = sim.world();
        assert_eq!(w.fixtures_of(decider), deciders);
        assert_eq!(w.outcomes_of(top).len(), teams.len());
        assert_eq!(w.outcomes_of(decider).len(), 4);
    }

    #[test]
    fn decider_is_played_for_a_decisive_two_team_tie() {
        let mut r = rules();
        r.profiles.retain(|p| p.name == "broad"); // last resort: a decider
        let mut w = new_game(&GenParams::preset(WorldSize::Demo), r, 7)
            .unwrap()
            .into_world();
        let season = w.season_at(NationId(0), w.meta.today).unwrap();
        let top = leagues_of(&w, season)[0];
        let mut teams: Vec<TeamId> = w.teams_in_edition(top).collect();
        teams.sort_unstable();
        let (a, b) = (teams[0], teams[1]);
        // A and B beat everyone 1-0 and draw 0-0 with each other; the other matches: 2-1 for the
        // smaller id. A and B are then level on every criterion; the others differ on points.
        for f in w.fixtures_of(top).to_vec() {
            let fx = &mut w.fixtures[f.index()];
            let pair = [fx.home, fx.away];
            let (h, aw) = if pair.contains(&a) && pair.contains(&b) {
                (0, 0)
            } else if fx.home == a || fx.home == b {
                (1, 0)
            } else if fx.away == a || fx.away == b {
                (0, 1)
            } else if fx.home < fx.away {
                (2, 1)
            } else {
                (1, 2)
            };
            fx.score = Some(Score {
                home: h,
                away: aw,
                extra: None,
                penalties: None,
            });
        }
        // Scores written ahead of time: the score/date invariant is broken on purpose, do not
        // call validate.
        let mut sim = Simulation::new(w); // the agenda skips fixtures already scored
        league::close_league(&mut sim, top);
        let (decider_day, national) = {
            let w = sim.world();
            assert!(w.outcomes_of(top).is_empty());
            let decider = edition_of_kind(w, season, CompetitionKind::Decider);
            let f = &w.fixtures[w.fixtures_of(decider)[0].index()];
            assert!([f.home, f.away].contains(&a) && [f.home, f.away].contains(&b));
            (f.date, f.venue == w.national_stadium(NationId(0)))
        };
        assert!(national);
        sim.advance_until(decider_day.add_days(1));
        let w = sim.world();
        assert_eq!(w.outcomes_of(top).len(), teams.len());
        let decider = edition_of_kind(w, season, CompetitionKind::Decider);
        assert_eq!(w.outcomes_of(decider).len(), 2); // a winner and a loser
        let ranking = league_ranking(w, top);
        assert_eq!(
            (
                ranking.splits.len(),
                ranking.splits[0].upper,
                ranking.splits[0].by
            ),
            (1, 0, Separator::Decider)
        );
    }
}
