//! League closing: final ranking, outcomes, the decider match of a decisive perfect tie, and
//! the opening of the play-offs once every league of the season is over.

use std::collections::BTreeMap;

use ofm_core::{Rng, Stream};
use ofm_rules::{
    Boundary, LastResort, Pairing, Played, PlayoffRound, Ranking, Row, Separator, Side, Split,
    rank_from, seat_position,
};
use ofm_world::{
    CompetitionId, CompetitionKind, Edition, EditionId, Entry, FixtureId, Outcome, OutcomeId,
    Reason, SeasonId, TeamId, World,
};

use crate::Simulation;
use crate::control::withdrawn;
use crate::knockout::{
    self, competition, dates_of, merit, national_stadium, profile_index, tie_winner,
};
use crate::market;
use crate::plan::{divisions, editions, leagues, tier_of};
use crate::stages;

/// Days between the two legs of a decider.
pub(crate) const RETURN_DAYS: i32 = 4;

/// The legs of each decider of an edition, in the order they were created.
fn deciders_in(w: &World, edition: EditionId) -> Vec<Vec<FixtureId>> {
    let mut ties: Vec<Vec<FixtureId>> = knockout::ties(w, edition).into_values().collect();
    ties.sort_unstable();
    ties
}

/// The table of a league: the points withdrawn, its played matches under the profile's points and tie-breakers, then
/// the season's decider matches between two of its teams, then lots (stream `Lots`, key the
/// edition). The table shown is the one the league closed on. The pools of a second stage start from the points of their
/// rules instead, and have the deciders: the groups before them have none.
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
    let pool = competition(world, edition).kind == CompetitionKind::SecondStage;
    let first_stage = !pool && stages::goes_on(world, edition);
    let deciders = deciders.filter(|_| !first_stage);
    let deciders = deciders.map_or(Vec::new(), |d| deciders_in(world, d));
    let decided: Vec<(u32, u32)> = (deciders.iter())
        .filter(|legs| {
            let fx = &world.fixtures[legs[0].index()];
            let over = (legs.iter()).all(|f| world.fixtures[f.index()].score.is_some());
            over && teams.contains(&fx.home.0) && teams.contains(&fx.away.0)
        })
        .map(|legs| {
            let winner = tie_winner(world, legs);
            let loser = knockout::other(&world.fixtures[legs[0].index()], winner);
            (winner.0, loser.0)
        })
        .collect();
    let head_start = stages::head_start(world, edition);
    let points = |e: &Entry| match pool {
        true => (head_start.iter().find(|s| s.0 == e.team)).map_or(0, |s| s.1),
        false => -withdrawn(world, world.teams[e.team.index()].club(), season),
    };
    let start = |e: &Entry| Row {
        team: e.team.0,
        points: points(e),
        cards: e.cards,
        ..Row::default()
    };
    let mut rng = Rng::substream(world.meta.seed, Stream::Lots, u64::from(edition.0));
    let mut ranking = rank_from(
        entries().map(start).collect(),
        &played,
        profile.points(),
        &profile.tie_breakers,
        &decided,
        &[],
        &mut rng,
    );
    if profile.level_on_points.is_some() && tier_of(world, edition) == 0 {
        for (winner, loser) in decided {
            play_again(&mut ranking, winner, loser);
        }
    }
    ranking
}

/// Two neighbours level on points played again: whatever the tie-breakers say, the winner is above.
fn play_again(ranking: &mut Ranking, winner: u32, loser: u32) {
    let rows = &mut ranking.rows;
    let pair = |p: &[Row]| {
        let teams = [p[0].team, p[1].team];
        p[0].points == p[1].points && (teams == [winner, loser] || teams == [loser, winner])
    };
    let Some(upper) = rows.windows(2).position(pair) else {
        return;
    };
    let swapped = rows[upper].team == loser;
    if swapped {
        rows.swap(upper, upper + 1);
    }
    // what parted them from a third one was about the other
    let stale = |s: &Split| s.upper == upper || swapped && s.upper.abs_diff(upper) == 1;
    ranking.splits.retain(|s| !stale(s));
    ranking.splits.push(Split {
        upper,
        by: Separator::Decider,
        values: (1, 0),
    });
    ranking.splits.sort_by_key(|s| s.upper);
}

/// Positions `p` whose line with `p + 1` decides something: the title, the promotion places
/// (`up_above`), the relegation places (`down_below`) and each side of a run of play-off
/// `seats` (`min − 1` and `max` for a single run). Sorted, within `1..size`.
pub(crate) fn decisive_lines(size: u32, up_above: u32, down_below: u32, seats: &[u32]) -> Vec<u32> {
    let seat = |p: u32| seats.contains(&p);
    let mut lines: Vec<u32> = (1..size).filter(|&p| seat(p) != seat(p + 1)).collect();
    lines.extend([1, up_above, size.saturating_sub(down_below)]);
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

/// The division the club of a reserve team will play in next season, 0 for the top one, as far as its league has told;
/// `None` for a team that is nobody's reserves.
fn club_tier(w: &World, season: SeasonId, team: TeamId) -> Option<usize> {
    let club = w.senior_team(w.parent_of(team)?);
    let own = |l: &EditionId| w.teams_in_edition(*l).any(|t| t == club);
    let league = leagues(w, season).into_iter().find(own)?;
    let tier = tier_of(w, league);
    let mut outcomes = w.outcomes_of(league).iter().map(|o| &w.outcomes[o.index()]);
    Some(match outcomes.find(|o| o.team == club).map(|o| o.reason) {
        Some(Reason::Promoted { .. }) => tier - 1,
        Some(Reason::Relegated { .. }) => tier + 1,
        _ => tier,
    })
}

/// Whether a team may go up to the division above: the reserve teams of its clubs, and of those below, may not, nor any of
/// them when it is closed to all.
fn climbs(w: &World, season: SeasonId, tier: usize, team: TeamId) -> bool {
    let highest = market::profile(w, w.season_nation(season)).reserves_from();
    club_tier(w, season, team).is_none_or(|club| club + 1 < tier && highest < tier)
}

/// What each row of a final table brings: nothing in the pools of a second stage but the first. The places that lead to a
/// division are not for the reserve teams of its clubs, nor of those below: the next rows have them. A reserve team its club
/// joins goes down, and takes a place from the last rows.
fn fates(w: &World, edition: EditionId, ranking: &Ranking) -> Vec<Reason> {
    let season = w.editions[edition.index()].season;
    let tier = tier_of(w, edition);
    if stages::pools(w, season)
        .iter()
        .skip(1)
        .any(|e| *e == edition)
    {
        return vec![Reason::Stay; ranking.rows.len()];
    }
    let profile = profile_index(w, edition);
    let above = tier.checked_sub(1).map(|t| w.rules.boundary(profile, t));
    let last = tier + 1 == w.tiers(w.season_nation(season));
    let below = (!last).then(|| w.rules.boundary(profile, tier));
    let (up, down) = (above.map_or(0, |b| b.up), below.map_or(0, |b| b.down));
    // its play-offs with this boundary: where their seats are, from the end of the table they are counted from, and the points
    // that settle them
    let seats = |boundary: Option<&Boundary>, side| -> Vec<(Vec<usize>, Option<u8>)> {
        let of = |rounds: &[PlayoffRound], settled| {
            let seats = rounds.iter().flat_map(|r| &r.seats);
            let own = seats.filter(|s| s.side == side);
            let mut own: Vec<usize> =
                (own.map(|s| usize::from(s.rank.unsigned_abs()) - 1)).collect();
            own.sort_unstable();
            (own, settled)
        };
        let playoffs = boundary.map(|b| {
            [
                of(&b.playoff, b.playoff_settled_by),
                of(&b.playout, b.playout_settled_by),
            ]
        });
        let playoffs = playoffs.into_iter().flatten();
        playoffs.filter(|(own, _)| !own.is_empty()).collect()
    };
    let far = |rows: [usize; 2], settled: Option<u8>| {
        let points = rows.map(|i| i32::from(ranking.rows[i].points));
        settled.is_some_and(|least| points[0] - points[1] >= i32::from(least))
    };
    let clubs: Vec<Option<usize>> = (ranking.rows.iter())
        .map(|row| club_tier(w, season, TeamId(row.team)))
        .collect();
    let mut fates = vec![Reason::Stay; clubs.len()];

    let relegated = Reason::Relegated { places: down };
    let joined = |i: &usize| clubs[*i].is_some_and(|club| club >= tier);
    let falling: Vec<usize> = (0..clubs.len()).rev().filter(joined).collect();
    let falling = &falling[..falling.len().min(down.into())];
    for &i in falling {
        fates[i] = relegated;
    }
    let bottom: Vec<usize> = (0..clubs.len())
        .rev()
        .filter(|i| !falling.contains(i))
        .collect();
    for &i in &bottom[..usize::from(down) - falling.len()] {
        fates[i] = relegated;
    }
    for (ranks, settled) in seats(below, Side::Upper) {
        let rows: Vec<usize> = ranks
            .iter()
            .rev()
            .map(|r| bottom[r - falling.len()])
            .collect();
        let over = rows.len() > 1 && far([rows[0], rows[1]], settled);
        for (i, row) in rows.into_iter().enumerate() {
            fates[row] = match over {
                false => Reason::PlayoffSpot,
                true if i == 0 => Reason::Stay,
                true => Reason::Relegated { places: down + 1 },
            };
        }
    }

    let climbs = |i: &usize| climbs(w, season, tier, TeamId(ranking.rows[*i].team));
    let top: Vec<usize> = (0..clubs.len()).filter(climbs).collect();
    for &i in &top[..up.into()] {
        fates[i] = Reason::Promoted { places: up };
    }
    for (ranks, settled) in seats(above, Side::Lower) {
        let over = ranks.len() > 1 && far([top[ranks[0]], top[ranks[1]]], settled);
        for (i, rank) in ranks.into_iter().enumerate() {
            fates[top[rank]] = match over {
                false => Reason::PlayoffSpot,
                true if i == 0 => Reason::Promoted { places: up + 1 },
                true => Reason::Stay,
            };
        }
    }
    fates
}

/// The pairs of a final table of the top division that play again, level on points at the title or at the last place that does
/// not go down, the better ranked first, and over how many legs. Not when one of them has a match left elsewhere.
fn level_on_points(w: &World, edition: EditionId, ranking: &Ranking) -> Vec<(u32, u32, u8)> {
    let profile = profile_index(w, edition);
    let Some(legs) =
        (w.rules.profiles[profile].level_on_points).filter(|_| tier_of(w, edition) == 0)
    else {
        return Vec::new();
    };
    let nation = w.season_nation(w.editions[edition.index()].season);
    let down = match w.tiers(nation) {
        1 => 0,
        _ => usize::from(w.rules.boundary(profile, 0).down),
    };
    let busy = |team: u32| {
        let own = w.fixtures_of_team(TeamId(team)).iter().rev();
        let mut own = own.map(|f| &w.fixtures[f.index()]);
        own.any(|f| f.score.is_none())
    };
    let last = ranking.rows.len().saturating_sub(down);
    let lines = [(1, legs.title), (last, legs.relegation)];
    (lines.into_iter())
        .filter(|&(line, legs)| legs > 0 && (1..ranking.rows.len()).contains(&line))
        .map(|(line, legs)| (&ranking.rows[line - 1], &ranking.rows[line], legs))
        .filter(|(a, b, _)| a.points == b.points && !busy(a.team) && !busy(b.team))
        .map(|(a, b, legs)| (a.team, b.team, legs))
        .collect()
}

/// Writes the outcomes of a league whose matches are over: position, then promoted, relegated,
/// play-off seat or stay. With a decider as last resort, a decisive perfect tie between two
/// teams first gets its decider match, on the season's decider date at the national stadium; where clubs level on points play
/// again, they do on their own grounds.
pub(crate) fn close_league(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let ranking = league_ranking(w, edition);
    let fates = fates(w, edition, &ranking);
    let decider = decider_of(w, w.editions[edition.index()].season).1;
    // once: what the league of the club of a reserve team tells may move the lines, its date does not come back
    let held = decider.is_some_and(|d| {
        let mut teams = w.teams_in_edition(d);
        teams.any(|t| ranking.rows.iter().any(|row| row.team == t.0))
    });
    let last_resort = w.rules.profiles[profile_index(w, edition)].last_resort;
    if !held {
        let level = level_on_points(w, edition, &ranking);
        if !level.is_empty() {
            add_deciders(sim, edition, &ranking, &level, false);
            return;
        }
    }
    // nothing to play for in the other pools of a second stage
    let decides = tier_of(w, edition) == 0
        || stages::tables(w, w.editions[edition.index()].season, tier_of(w, edition))
            .contains(&edition);
    if last_resort == LastResort::Decider && !held && decides {
        let size = fates.len() as u32;
        let rows = |is: fn(&Reason) -> bool| -> Vec<u32> {
            let all = (1..).zip(&fates).filter(|(_, fate)| is(fate));
            all.map(|(position, _)| position).collect()
        };
        let up = rows(|fate| matches!(fate, Reason::Promoted { .. }));
        let down = rows(|fate| matches!(fate, Reason::Relegated { .. }));
        // the run of relegated teams at the bottom
        let falling = (0..).zip(down.iter().rev());
        let falling = falling.take_while(|&(i, &p)| p + i == size).count();
        let seats = rows(|fate| *fate == Reason::PlayoffSpot);
        let up = up.last().copied().unwrap_or(0);
        let pairs: Vec<(u32, u32, u8)> = decisive_lines(size, up, falling as u32, &seats)
            .into_iter()
            .filter_map(|line| needs_decider(&ranking, &[line]))
            .map(|(a, b)| (a, b, 1))
            .collect();
        if !pairs.is_empty() {
            add_deciders(sim, edition, &ranking, &pairs, true);
            return;
        }
    }
    for ((row, position), reason) in ranking.rows.iter().zip(1..).zip(fates) {
        sim.world.add_outcome(Outcome {
            team: TeamId(row.team),
            edition,
            position,
            reason,
        });
    }
}

/// One decider per pair of `league`, over so many legs, in the season's decider edition (created at need): the first team of
/// the pair is at home in the last leg, or both play on `neutral` ground.
fn add_deciders(
    sim: &mut Simulation,
    league: EditionId,
    ranking: &Ranking,
    pairs: &[(u32, u32, u8)],
    neutral: bool,
) {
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
    for &(home, away, legs) in pairs {
        for team in [home, away] {
            sim.world.add_entry(Entry {
                team: TeamId(team),
                edition: decider,
                round: 1,
                seed: position(team),
                cards: 0,
            });
        }
        for leg in 1..=legs {
            let pair = match leg == legs {
                true => (TeamId(home), TeamId(away)),
                false => (TeamId(away), TeamId(home)),
            };
            let venue = match neutral {
                true => venue,
                false => sim.world.home_stadium(pair.0),
            };
            let date = date.add_days(RETURN_DAYS * i32::from(leg - 1));
            knockout::add_match(sim, decider, (1, leg), date, pair, venue);
        }
    }
}

/// The seats of a play-off in one of its two divisions: their rank and their round, from the top of the table.
fn seats_of(rounds: &[PlayoffRound], side: Side) -> Vec<(i8, u8)> {
    let mut seats: Vec<(i8, u8)> = (1..)
        .zip(rounds)
        .flat_map(|(round, r)| r.seats.iter().map(move |s| (round, s)))
        .filter(|(_, s)| s.side == side)
        .map(|(round, s)| (s.rank, round))
        .collect();
    seats.sort_unstable();
    seats
}

/// Who has a seat of a play-off once its league is over.
struct Seated {
    team: TeamId,
    rank: i8,
    round: u8,
}

/// The seat of the winner of the cup of a division in the play-off of its groups, in `round`, or that of the other finalist:
/// whoever ended up no lower than `last` and is not already in a later round, or up. Without one, it goes to the next club of
/// the winner's group. If he had a seat, the clubs that follow move up one, and one more comes in.
fn give_cup_seat(
    w: &mut World,
    season: SeasonId,
    groups: &[EditionId],
    seated: &mut [Vec<Seated>],
    (round, last): (u8, u8),
) {
    let tier = tier_of(w, groups[0]);
    // of each group, by place
    let tables: Vec<Vec<OutcomeId>> = (groups.iter())
        .map(|e| {
            let mut all = w.outcomes_of(*e).to_vec();
            all.sort_by_key(|o| w.outcomes[o.index()].position);
            all
        })
        .collect();
    let of = |o: &OutcomeId| &w.outcomes[o.index()];
    let free = |g: usize, o: &OutcomeId| {
        let o = of(o);
        let later = seated[g]
            .iter()
            .any(|s| s.team == o.team && s.round >= round);
        let stays = matches!(o.reason, Reason::Stay | Reason::PlayoffSpot);
        stays && !later && climbs(w, season, tier, o.team)
    };
    let finalists: Vec<TeamId> = (editions(w, season, CompetitionKind::Cup).get(1).into_iter())
        .flat_map(|cup| {
            let outcomes = w.outcomes_of(*cup).iter().map(of);
            let mut best: Vec<(u16, TeamId)> = (outcomes.filter(|o| o.position > 0))
                .map(|o| (o.position, o.team))
                .collect();
            best.sort_unstable();
            best.into_iter().map(|(_, team)| team)
        })
        .collect();
    let find = |team: &TeamId| {
        let at = |g: usize| tables[g].iter().position(|o| of(o).team == *team);
        (0..tables.len()).find_map(|g| Some((g, at(g)?)))
    };
    let holder = (finalists.iter().filter_map(find))
        .find(|&(g, i)| i < usize::from(last) && free(g, &tables[g][i]));
    let group = finalists.first().and_then(find).map_or(0, |(g, _)| g);
    let next = || Some((group, tables[group].iter().position(|o| free(group, o))?));
    let Some((g, i)) = holder.or_else(next) else {
        unreachable!("a group has more clubs than seats: checked when the game is created")
    };
    let team = of(&tables[g][i]).team;
    let own = &mut seated[g];
    let mut enters = tables[g][i];
    if let Some(at) = own.iter().position(|s| s.team == team) {
        let after = own.iter().map(|s| s.team).next_back().expect("its seats");
        let after = tables[g]
            .iter()
            .position(|o| of(o).team == after)
            .expect("its row");
        let more = tables[g][after + 1..].iter().find(|o| {
            let o = of(o);
            o.reason == Reason::Stay && climbs(w, season, tier, o.team)
        });
        enters =
            *more.expect("a group has more clubs than seats: checked when the game is created");
        for i in at..own.len() {
            own[i].team = match own.get(i + 1) {
                Some(next) => next.team,
                None => of(&enters).team,
            };
        }
    }
    let rank = i8::try_from(last).expect("a place");
    own.push(Seated { team, rank, round });
    w.outcomes[enters.index()].reason = Reason::PlayoffSpot;
}

/// Once every league of its dates has its outcomes, and those above when they have a seat, and only once: the entries of each
/// play-off, then the matches of its first round. Seeds go by division, then by seat, then by group: the
/// groups of a division meet across. When its rounds say who is seeded, they go by what the clubs did instead. Nothing opens when
/// the points have settled it.
pub(crate) fn open_playoffs(sim: &mut Simulation, season: SeasonId) {
    let w = &sim.world;
    let divisions = divisions(w, season);
    let playoffs = [CompetitionKind::Playoff, CompetitionKind::Playout];
    let playoffs = playoffs.map(|kind| editions(w, season, kind)).concat();
    let nation = &w.nations[w.season_nation(season).index()];
    let calendar = &w.rules.calendars[usize::from(nation.calendar)];
    let closed = |dates: usize| {
        let mut all = divisions.iter().enumerate();
        all.all(|(tier, groups)| {
            let over = |e: &EditionId| !w.outcomes_of(*e).is_empty();
            calendar.dates_of(tier) != dates || groups.iter().all(over)
        })
    };
    let ready: Vec<EditionId> = (playoffs.into_iter())
        .filter(|&e| {
            let c = competition(w, e);
            let upper = usize::from(c.tier) - 1;
            let boundary = w.rules.boundary(profile_index(w, e), upper);
            let playout = c.kind == CompetitionKind::Playout;
            let tier = if playout { upper } else { upper + 1 };
            let mut outcomes = (divisions[tier].iter())
                .flat_map(|e| w.outcomes_of(*e))
                .map(|o| &w.outcomes[o.index()]);
            let settled = outcomes.any(|o| match o.reason {
                Reason::Promoted { places } => !playout && places > boundary.up,
                Reason::Relegated { places } => playout && places > boundary.down,
                _ => false,
            });
            let from_above = !seats_of(&boundary.playoff, Side::Upper).is_empty();
            let over = closed(calendar.dates_of(tier))
                && (!from_above || closed(calendar.dates_of(upper)));
            !settled && over && w.entries_of(e).is_empty()
        })
        .collect();
    for edition in ready {
        let w = &sim.world;
        let c = competition(w, edition);
        let upper = usize::from(c.tier) - 1; // index of the upper division
        let upper_size: usize = (divisions[upper].iter())
            .map(|e| w.entries_of(*e).len())
            .sum();
        let boundary = w.rules.boundary(profile_index(w, edition), upper);
        let rounds = match c.kind {
            CompetitionKind::Playout => boundary.playout.clone(),
            _ => boundary.playoff.clone(),
        };
        let by_merit =
            (rounds.iter()).any(|r| matches!(r.pairing, Pairing::Groups | Pairing::Seeded));
        let mut entries = Vec::new();
        for (side, tier, offset) in [
            (Side::Upper, upper, 0),
            (Side::Lower, upper + 1, upper_size),
        ] {
            let seats = seats_of(&rounds, side);
            let groups = &stages::tables(&sim.world, season, tier);
            let mut seated: Vec<Vec<Seated>> = Vec::new();
            for &league in groups {
                let w = &sim.world;
                let outcomes = w.outcomes_of(league).iter().map(|o| &w.outcomes[o.index()]);
                let mut spots: Vec<(u16, TeamId)> = outcomes
                    .filter(|o| o.reason == Reason::PlayoffSpot)
                    .map(|o| (o.position, o.team))
                    .collect();
                spots.sort_unstable();
                // a division has those of its two play-offs: the one to go up first
                let own = match side {
                    Side::Upper => &spots[spots.len() - seats.len()..],
                    Side::Lower => &spots[..seats.len()],
                };
                let own = (own.iter().zip(&seats)).map(|(&(_, team), &(rank, round))| Seated {
                    team,
                    rank,
                    round,
                });
                seated.push(own.collect());
            }
            let cup = (1..)
                .zip(&rounds)
                .find_map(|(j, r)| Some((j, r.league_cup_seat?)));
            if let Some(seat) = cup.filter(|_| side == Side::Lower) {
                give_cup_seat(&mut sim.world, season, groups, &mut seated, seat);
            }
            let w = &sim.world;
            let first = entries.len();
            for (g, (&league, own)) in groups.iter().zip(seated).enumerate() {
                let size = w.entries_of(league).len() as u32;
                for Seated { team, rank, round } in own {
                    let place = (seat_position(rank, size) as usize - 1) * groups.len() + g + 1;
                    entries.push(Entry {
                        team,
                        edition,
                        round,
                        seed: (offset + place) as u16,
                        cards: 0,
                    });
                }
            }
            if by_merit {
                let mut places = BTreeMap::new();
                for &league in groups {
                    for (place, row) in (1..).zip(&league_ranking(w, league).rows) {
                        places.insert(TeamId(row.team), (place, merit(row)));
                    }
                }
                entries[first..].sort_by_key(|e: &Entry| (places[&e.team], e.team));
                for (seed, entry) in (offset as u16 + 1..).zip(&mut entries[first..]) {
                    entry.seed = seed;
                }
            }
        }
        entries.sort_by_key(|e| e.round); // stable
        for entry in entries {
            sim.world.add_entry(entry);
        }
        knockout::playoff_round(sim, edition, 1);
    }
}

/// After a day of matches of `edition`: a league whose matches are all played closes, or goes on with a second stage; a decider
/// played gives its outcomes and closes the league of its two teams.
pub(crate) fn progress(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    match competition(w, edition).kind {
        kind @ (CompetitionKind::League | CompetitionKind::SecondStage) => {
            // from the end: until the last day, an unplayed match comes up at once
            let fixtures = w.fixtures_of(edition).iter().rev();
            if fixtures
                .map(|f| &w.fixtures[f.index()])
                .all(|f| f.score.is_some())
            {
                if kind == CompetitionKind::League && stages::goes_on(w, edition) {
                    stages::open(sim, edition);
                } else {
                    close(sim, edition);
                }
            }
        }
        CompetitionKind::Decider => {
            for legs in deciders_in(w, edition) {
                let w = &sim.world;
                let f = legs[legs.len() - 1];
                let fx = &w.fixtures[f.index()];
                let done =
                    (w.outcomes_of(edition).iter()).any(|o| w.outcomes[o.index()].team == fx.home);
                let over = (legs.iter()).all(|f| w.fixtures[f.index()].score.is_some());
                if !over || done {
                    continue;
                }
                let winner = tie_winner(w, &legs);
                let loser = knockout::other(fx, winner);
                let league = stages::table_of(w, w.editions[edition.index()].season, winner);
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
    let w = &sim.world;
    if competition(w, league).kind == CompetitionKind::SecondStage {
        let tier = tier_of(w, league);
        stages::close_groups(sim, season, tier);
    }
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
