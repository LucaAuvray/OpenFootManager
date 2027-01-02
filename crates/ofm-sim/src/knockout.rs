//! Knockout competitions: cup draws, ties and their settlement, the national cup and the supercup.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{
    CupRules, NationProfile, Pairing, PlayoffRound, Row, SeasonDates, Stage, SupercupTiming, Tie,
    cup_fill, cup_shape, cup_survivors, draw_apart, draw_pairs, draw_pots, draw_regional,
    draw_unequal, season_dates, seeded_pairs,
};
use ofm_world::{
    Competition, CompetitionKind, EditionId, Entry, Fixture, FixtureId, Outcome, Reason, SeasonId,
    StadiumId, TeamId, World,
};

use crate::league::league_ranking;
use crate::plan::{division_sizes, divisions, editions, late_round, leagues, tier_of};
use crate::rest::{ensure_rest, open_day};
use crate::stages;
use crate::{Due, Simulation};

/// A cup round is drawn this many days before it is played.
pub(crate) const DRAW_LEAD_DAYS: i32 = 7;

/// Days of the played rounds of a cup, one per leg: the last of its dates in the season.
fn cup_legs(world: &World, edition: EditionId) -> Vec<Vec<Date>> {
    let sizes = division_sizes(world, season_of(world, edition));
    let rules = cup_rules(world, edition);
    let dates = dates_of(world, edition);
    let dates = match competition(world, edition).tier {
        0 => dates.cup,
        _ => dates.league_cup,
    };
    rules
        .round_dates(cup_shape(&sizes, rules).rounds, &dates)
        .expect("enough cup dates: checked when the game is created")
}

/// The first day of each played round of a cup.
pub(crate) fn cup_round_dates(world: &World, edition: EditionId) -> Vec<Date> {
    (cup_legs(world, edition).iter())
        .map(|legs| legs[0])
        .collect()
}

/// The day the matches of each played round of a cup are known: that of its draw or, in a bracket whose rounds follow each
/// other, the day after the round before.
pub(crate) fn cup_draws(world: &World, edition: EditionId) -> Vec<Date> {
    let legs = cup_legs(world, edition);
    let before = std::iter::once(None).chain(legs.iter().map(|legs| legs.last()));
    (before.zip(&legs))
        .map(|(before, legs)| {
            let draw = legs[0].add_days(-DRAW_LEAD_DAYS);
            before.map_or(draw, |day| draw.max(day.add_days(1)))
        })
        .collect()
}

/// Puts the draw of each round on the agenda; a cup of a single club is won without playing.
pub(crate) fn schedule_cup(sim: &mut Simulation, edition: EditionId) {
    let draws = cup_draws(&sim.world, edition);
    for (round, &day) in (1..).zip(&draws) {
        sim.agenda.push(day, Due::Draw(edition, round));
    }
    if !draws.is_empty() {
        return;
    }
    let single = sim.world.teams_in_edition(edition).next();
    if let Some(team) = single {
        sim.world.add_outcome(Outcome {
            team,
            edition,
            position: 1,
            reason: Reason::Won { fixture: None },
        });
    }
}

/// One match, or semi-finals (best seed against worst) when there are four participants: the
/// final of four is created once the semi-finals are over (`progress`).
pub(crate) fn schedule_supercup(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let dates = dates_of(w, edition);
    let date = match profile(w, edition).supercup.timing {
        SupercupTiming::Opening => dates.supercup_opening,
        SupercupTiming::Midseason => dates.supercup_midseason,
    };
    let mut by_seed: Vec<(u16, u32)> = entries(w, edition).map(|e| (e.seed, e.team.0)).collect();
    by_seed.sort_unstable();
    let teams: Vec<u32> = by_seed.into_iter().map(|(_, t)| t).collect();
    let challenger = match teams[..] {
        [champion, other] if profile(w, edition).supercup.at_challenger => Some((other, champion)),
        _ => None,
    };
    let venue = challenger.map_or_else(
        || national_stadium(w, edition),
        |pair| w.home_stadium(TeamId(pair.0)),
    );
    for (home, away) in challenger.map_or_else(|| seeded_pairs(&teams), |pair| vec![pair]) {
        add_match(
            sim,
            edition,
            (1, 1),
            date,
            (TeamId(home), TeamId(away)),
            venue,
        );
    }
}

/// The clubs of the national cup of a nation where each has its number in a bracket: those of its divisions, then the best
/// of the next one, its cup winner first, without reserve teams. The holder is the first, then they go by division and by
/// place of the season before, those new in their division after the others; whoever won the cup of the next division is the
/// last. `given` has the numbers a content chose for the first season: the others fill the numbers left.
pub(crate) fn enter_bracket(w: &mut World, season: SeasonId, given: &BTreeMap<TeamId, u8>) {
    let Some(&cup) = editions(w, season, CompetitionKind::Cup).first() else {
        return;
    };
    let rules = cup_rules(w, cup);
    let (Some(bracket), Some(taken)) = (rules.bracket.clone(), rules.divisions) else {
        return;
    };
    let before = season_before(w, season);
    let held = |cup: usize| {
        let edition = *editions(w, before?, CompetitionKind::Cup).get(cup)?;
        let mut outcomes = w
            .outcomes_of(edition)
            .iter()
            .map(|o| &w.outcomes[o.index()]);
        outcomes.find(|o| o.position == 1).map(|o| o.team)
    };
    let apart = profile(w, cup).league_cup.as_ref().and_then(|c| c.division);
    let apart = apart.filter(|d| *d == taken + 1).and_then(|_| held(1));
    let (holder, below) = (held(0), apart);

    let mut rows = BTreeMap::new();
    for league in before.into_iter().flat_map(|s| leagues(w, s)) {
        for row in league_ranking(w, league).rows {
            rows.insert(TeamId(row.team), merit(&row));
        }
    }
    let clubs = |tier: usize| -> Vec<TeamId> {
        let groups = divisions(w, season)
            .into_iter()
            .nth(tier)
            .unwrap_or_default();
        let mut teams: Vec<TeamId> = (groups.iter().flat_map(|e| w.teams_in_edition(*e)))
            .filter(|t| w.parent_of(*t).is_none())
            .collect();
        // those already there come first, whatever they were: a club that comes down was above
        teams.sort_by_key(|&t| {
            let (division, position, fame, id) = last_rank(w, season, tier as u16 + 1, t);
            (division, position, rows.get(&t).copied(), fame, id)
        });
        teams
    };
    let mut teams: Vec<TeamId> = (0..usize::from(taken)).flat_map(clubs).collect();
    let mut guests = clubs(taken.into());
    let there = u16::from(taken) + 1;
    guests.sort_by_key(|&t| {
        let chosen = given.contains_key(&t) || holder == Some(t);
        // one that was not in this division has done nothing for it
        let new = last_rank(w, season, there, t).0 != there;
        (!chosen, below != Some(t), new) // stable
    });
    guests.truncate((bracket.clubs() as usize).saturating_sub(teams.len()));
    if let Some(at) = guests.iter().position(|t| below == Some(*t)) {
        let last = guests.remove(at);
        guests.push(last);
    }
    teams.extend(guests);
    teams.sort_by_key(|t| holder != Some(*t)); // stable

    for (number, team) in numbered(&teams, bracket.clubs() as u8, given) {
        w.add_entry(Entry {
            team,
            edition: cup,
            round: bracket.round(number),
            seed: number.into(),
            cards: 0,
        });
    }
}

/// Each team with a number from 1 to `last`: the one it was `given`, or else the next one left, in order.
fn numbered(teams: &[TeamId], last: u8, given: &BTreeMap<TeamId, u8>) -> BTreeMap<u8, TeamId> {
    let mut left: BTreeSet<u8> = (1..=last).collect();
    let mut numbered = BTreeMap::new();
    for &team in teams {
        if let Some(number) = given.get(&team).filter(|n| left.remove(*n)) {
            numbered.insert(*number, team);
        }
    }
    let others = teams.iter().filter(|t| !numbered.values().any(|n| n == *t));
    let others: Vec<(u8, TeamId)> = left.into_iter().zip(others.copied()).collect();
    numbered.extend(others);
    numbered
}

/// The clubs of the national cup of a nation that draws them from two pots: each has the number of its place the season
/// before, over all the divisions, without reserve teams. `given` has the numbers a content chose for the first season.
pub(crate) fn enter_pots(w: &mut World, season: SeasonId, given: &BTreeMap<TeamId, u8>) {
    let Some(&cup) = editions(w, season, CompetitionKind::Cup).first() else {
        return;
    };
    let rules = cup_rules(w, cup);
    if rules.pots.is_none() {
        return;
    }
    let rounds = cup_shape(&division_sizes(w, season), rules).entry_round;
    let mut teams = Vec::new();
    for league in leagues(w, season) {
        let Some(&round) = rounds.get(tier_of(w, league)) else {
            continue;
        };
        for team in (w.teams_in_edition(league)).filter(|t| w.parent_of(*t).is_none()) {
            let (division, position, fame, id) =
                last_rank(w, season, tier_of(w, league) as u16 + 1, team);
            // one whose last season is not known comes after those of its division
            teams.push(((division, position == 0, position, fame, id), team, round));
        }
    }
    teams.sort_unstable();
    let round: BTreeMap<TeamId, u8> = teams.iter().map(|t| (t.1, t.2)).collect();
    let teams: Vec<TeamId> = teams.into_iter().map(|t| t.1).collect();
    let last = u8::try_from(teams.len()).expect("checked when the game is created");
    for (number, team) in numbered(&teams, last, given) {
        w.add_entry(Entry {
            team,
            edition: cup,
            round: round[&team],
            seed: number.into(),
            cards: 0,
        });
    }
}

/// The clubs of a cup of the leagues kept for the best ones of each division the season before, without reserve teams: each has
/// its number in the bracket, division by division and place by place. In a division whose last season is not known, they go by
/// reputation. `given` has the numbers a content chose for the first season.
pub(crate) fn enter_best(w: &mut World, season: SeasonId, given: &BTreeMap<TeamId, u8>) {
    let Some(&cup) = editions(w, season, CompetitionKind::Cup).get(1) else {
        return;
    };
    let rules = cup_rules(w, cup);
    let Some(bracket) = rules.bracket.clone().filter(|_| !rules.best.is_empty()) else {
        return;
    };
    let before = season_before(w, season).map_or(Vec::new(), |s| divisions(w, s));
    let now = divisions(w, season);
    // the best of a division last season, then those there now
    let best = |tier: usize| {
        let then = before.get(tier).into_iter().flatten().flat_map(|&e| {
            let merit_of: BTreeMap<u32, _> = (league_ranking(w, e).rows.iter())
                .map(|row| (row.team, merit(row)))
                .collect();
            let outcomes = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
            outcomes
                .map(|o| ((o.position, merit_of.get(&o.team.0).copied()), o.team))
                .collect::<Vec<_>>()
        });
        let mut then: Vec<_> = then.collect();
        then.sort_unstable();
        let fame = |t: &TeamId| Reverse(w.clubs[w.teams[t.index()].club().index()].reputation);
        let mut there: Vec<TeamId> = (now.get(tier).into_iter().flatten())
            .flat_map(|e| w.teams_in_edition(*e))
            .collect();
        there.sort_by_key(|t| (fame(t), *t));
        let all = then.into_iter().map(|t| t.1).chain(there);
        all.filter(|t| w.parent_of(*t).is_none())
            .collect::<Vec<_>>()
    };
    let mut numbers: BTreeMap<u8, TeamId> = given.iter().map(|(t, n)| (*n, *t)).collect();
    let mut number = 0;
    for (tier, &clubs) in rules.best.iter().enumerate() {
        let mut best = best(tier).into_iter();
        for _ in 0..clubs {
            number += 1;
            if !numbers.contains_key(&number) {
                let next = best.find(|t| !numbers.values().any(|other| other == t));
                numbers.insert(number, next.expect("checked when the game is created"));
            }
        }
    }
    for (number, team) in numbers {
        w.add_entry(Entry {
            team,
            edition: cup,
            round: bracket.round(number),
            seed: number.into(),
            cards: 0,
        });
    }
}

/// The clubs of a cup known at its first draw: those of the continental season under way enter late. In the cup of the leagues,
/// for the first round, the best ranked last season are exempted, or the worst ones play the preliminary round; in the cup of a
/// division, first of all those that play the national cup. The national cup, without reserve teams, draws who is exempted.
fn enter_late(w: &mut World, edition: EditionId) {
    let season = season_of(w, edition);
    let national = competition(w, edition).tier == 0;
    let rules = cup_rules(w, edition).clone();
    let rounds = cup_shape(&division_sizes(w, season), &rules).entry_round;
    let engaged: BTreeSet<TeamId> = (w.continental_seasons().last().into_iter())
        .flat_map(|&s| w.editions_of_season(s))
        .filter(|&&e| competition(w, e).kind == CompetitionKind::Continental)
        .flat_map(|&e| w.teams_in_edition(e))
        .collect();
    let mut entries: Vec<(u8, u16, TeamId)> = Vec::new();
    for league in leagues(w, season) {
        let tier = tier_of(w, league);
        let Some(&round) = rounds.get(tier).filter(|_| rules.takes(tier)) else {
            continue;
        };
        let teams = w.teams_in_edition(league);
        let teams = teams.filter(|t| !national || w.parent_of(*t).is_none());
        entries.extend(teams.map(|team| {
            let late = rules.continental_round.filter(|_| engaged.contains(&team));
            (late.unwrap_or(round), tier as u16 + 1, team)
        }));
    }
    if let Some(full) = rules.full.filter(|_| !national) {
        let mut entrants = vec![0; usize::from(full.round)];
        for (round, ..) in &entries {
            entrants[usize::from(*round) - 1] += 1;
        }
        let fill = cup_fill(&entrants, full).expect("checked when the game is created");
        let first = entries.iter().map(|e| e.0).min().unwrap_or(1);
        let mut ranked: Vec<usize> = (0..entries.len())
            .filter(|&i| entries[i].0 == first)
            .collect();
        let busy: BTreeSet<TeamId> = (rules.division.into_iter())
            .filter_map(|_| editions(w, season, CompetitionKind::Cup).first().copied())
            .flat_map(|cup| w.teams_in_edition(cup))
            .collect();
        ranked.sort_by_key(|&i| {
            let (_, division, team) = entries[i];
            (!busy.contains(&team), last_rank(w, season, division, team))
        });
        for &i in &ranked[..fill.byes as usize] {
            entries[i].0 = first + 1;
        }
        for &i in &ranked[ranked.len() - fill.preliminary as usize..] {
            entries[i].0 = first - 1;
        }
    }
    for (round, seed, team) in entries {
        w.add_entry(Entry {
            team,
            edition,
            round,
            seed,
            cards: 0,
        });
    }
}

fn season_before(w: &World, season: SeasonId) -> Option<SeasonId> {
    let seasons = w.seasons_of(w.season_nation(season));
    seasons.iter().rev().copied().find(|&s| s < season)
}

/// How a club finished the season before, the best first: its division, its position, then its reputation. A first season
/// only knows the top division: the others count as in their new one.
fn last_rank(
    w: &World,
    season: SeasonId,
    division: u16,
    team: TeamId,
) -> (u16, u16, Reverse<u16>, TeamId) {
    let last = season_before(w, season)
        .into_iter()
        .flat_map(|s| leagues(w, s))
        .find_map(|e| {
            let outcomes = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
            let own = outcomes.clone().find(|o| o.team == team)?;
            Some((u16::from(competition(w, e).tier), own.position))
        });
    let (division, position) = last.unwrap_or((division, 0));
    let reputation = w.clubs[w.teams[team.index()].club().index()].reputation;
    (division, position, Reverse(reputation), team)
}

/// What ranks clubs of several groups with the same place, the best first: points, goal difference, goals.
pub(crate) fn merit(row: &Row) -> (Reverse<i16>, Reverse<i32>, Reverse<u16>) {
    let difference = i32::from(row.goals_for) - i32::from(row.goals_against);
    (
        Reverse(row.points),
        Reverse(difference),
        Reverse(row.goals_for),
    )
}

/// The leagues of a season in order, as groups: which one a team plays in.
fn group_of(w: &World, leagues: &[EditionId], team: TeamId) -> u8 {
    let own = |e: &EditionId| w.teams_in_edition(*e).any(|t| t == team);
    let group = leagues.iter().position(own);
    group.expect("every club plays in a league") as u8
}

/// Draws the matches of a cup round among the teams still in.
pub(crate) fn draw(sim: &mut Simulation, edition: EditionId, round: u8) {
    if sim.world.entries_of(edition).is_empty() {
        enter_late(&mut sim.world, edition);
    }
    let w = &sim.world;
    let rules = cup_rules(w, edition);
    let teams: Vec<u32> = alive(w, edition, round).iter().map(|t| t.0).collect();
    let dates = cup_legs(w, edition);
    let legs = dates[usize::from(round) - 1].clone();
    let mut rng = draw_stream(w, edition, round);
    // the clubs of the divisions under those of the first pot
    let below: BTreeSet<u32> = (rules.pots.into_iter())
        .flat_map(|pots| {
            let leagues = leagues(w, season_of(w, edition)).into_iter();
            leagues.filter(move |l| tier_of(w, *l) >= usize::from(pots.divisions))
        })
        .flat_map(|league| w.teams_in_edition(league).map(|t| t.0))
        .collect();
    let mut pairs = if let Some(bracket) = &rules.bracket {
        let place = |t: u32| {
            let number = seed(w, edition, TeamId(t));
            (
                bracket.order.iter().position(|n| u16::from(*n) == number),
                number,
            )
        };
        let mut places: Vec<_> = teams.iter().map(|&t| (place(t), t)).collect();
        places.sort_unstable();
        let neighbours = places.as_chunks().0.iter();
        // the best ranked at home, in the last leg when there are two
        let order =
            neighbours.map(
                |&[((_, a), x), ((_, b), y)]| match (a < b) == (legs.len() == 1) {
                    true => (x, y),
                    false => (y, x),
                },
            );
        order.collect()
    } else if let Some(pots) = rules.pots.filter(|_| round <= 2) {
        let (first, second): (Vec<u32>, Vec<u32>) = teams.iter().partition(|&&t| match round {
            1 => seed(w, edition, TeamId(t)) <= u16::from(pots.best),
            _ => !below.contains(&t),
        });
        draw_pots(&first, &second, &mut rng)
    } else if rules.regional_until.is_some_and(|last| round <= last) {
        let leagues = leagues(w, season_of(w, edition));
        let region = |&t: &u32| (group_of(w, &leagues, TeamId(t)), t);
        draw_regional(&teams.iter().map(region).collect::<Vec<_>>(), &mut rng)
    } else if rules.continental_round == Some(round) && competition(w, edition).tier > 0 {
        let late: BTreeSet<u32> = (entries(w, edition).filter(|e| e.round == round))
            .map(|e| e.team.0)
            .collect();
        let (apart, others): (Vec<u32>, Vec<u32>) = teams.iter().partition(|t| late.contains(t));
        draw_apart(&apart, &others, &mut rng)
    } else if rules.seeded_until.is_some_and(|last| round <= last) {
        // by division, after the clubs of the supercup
        let size = |e: &Entry| match rules.supercup_round {
            Some(late) if late == e.round => 0,
            _ => e.seed,
        };
        let still: Vec<(u16, u32)> = (entries(w, edition))
            .filter(|e| teams.contains(&e.team.0))
            .map(|e| (size(e), e.team.0))
            .collect();
        draw_unequal(&still, &mut rng)
    } else {
        draw_pairs(&teams, &mut rng).0
    };
    if let Some(full) = rules.full.filter(|full| round < full.round) {
        let mut entrants = vec![0; usize::from(full.round)];
        for e in entries(w, edition) {
            entrants[usize::from(e.round) - 1] += 1;
        }
        let stay = cup_survivors(&entrants, full, round).expect("checked when the game is created");
        // the last clubs of the draw are exempted
        pairs.truncate(teams.len().saturating_sub(stay as usize));
    }
    if rules.division.is_some() {
        // a club exempted from a round plays its first match at home
        let enters = |t: u32| {
            let mut entries = entries(w, edition);
            entries.any(|e| e.team.0 == t && e.round == round)
        };
        for pair in &mut pairs {
            if enters(pair.1) && !enters(pair.0) {
                *pair = (pair.1, pair.0);
            }
        }
    }
    // the final is the last round, not any round of two: a preliminary one can have two teams
    let left = dates.len() - usize::from(round);
    let neutral = left == 0 && !rules.two_legged_final || left == 1 && rules.neutral_semi_finals;
    let venue = neutral.then(|| national_stadium(w, edition));
    // the clubs of a supercup of the same days play their match later
    let season_dates = dates_of(w, edition);
    let supercup = editions(w, season_of(w, edition), CompetitionKind::Supercup);
    let supercup: Vec<&Fixture> = (supercup.iter().flat_map(|e| w.fixtures_of(*e)))
        .map(|f| &w.fixtures[f.index()])
        .collect();
    let late = |date: Date, team: TeamId| {
        let mut own = supercup.iter().filter(|f| [f.home, f.away].contains(&team));
        let near = own.any(|f| late_round(&w.rules, &season_dates, &[date], f.date).is_some());
        season_dates.late_cup.filter(|_| near)
    };
    let mut matches: Vec<(u8, Date, (TeamId, TeamId), StadiumId)> = Vec::new();
    for (leg, date) in (1..).zip(legs) {
        for &(a, b) in &pairs {
            let (a, b) = (TeamId(a), TeamId(b));
            let date = (late(date, a).or_else(|| late(date, b)))
                .map_or(date, |day| open_day(w, edition, day));
            let swap = rules.lower_tier_home(round) && seed(w, edition, b) > seed(w, edition, a)
                || round > 1 && below.contains(&b.0) && !below.contains(&a.0);
            let pair = if swap != (leg == 2) { (b, a) } else { (a, b) };
            let venue = venue.unwrap_or_else(|| w.home_stadium(pair.0));
            matches.push((leg, date, pair, venue));
        }
    }
    for (leg, date, pair, venue) in matches {
        add_match(sim, edition, (round, leg), date, pair, venue);
    }
}

/// The draws of one round of an edition.
fn draw_stream(w: &World, edition: EditionId, round: u8) -> Rng {
    let key = (u64::from(edition.0) << 8) | u64::from(round);
    Rng::substream(w.meta.seed, Stream::Draw, key)
}

/// The rounds of a play-off, or of a play-out.
fn playoff_rounds(w: &World, edition: EditionId) -> &[PlayoffRound] {
    let c = competition(w, edition);
    let upper = usize::from(c.tier) - 1;
    let boundary = w.rules.boundary(profile_index(w, edition), upper);
    match c.kind {
        CompetitionKind::Playout => &boundary.playout,
        _ => &boundary.playoff,
    }
}

/// Round of the final; `None` in a league.
pub(crate) fn last_round(world: &World, edition: EditionId) -> Option<u8> {
    let c = competition(world, edition);
    Some(match c.kind {
        CompetitionKind::League | CompetitionKind::SecondStage | CompetitionKind::Friendly => {
            return None;
        }
        CompetitionKind::Cup => cup_round_dates(world, edition).len() as u8,
        CompetitionKind::Supercup if world.entries_of(edition).len() > 2 => 2,
        CompetitionKind::Playoff | CompetitionKind::Playout => {
            playoff_rounds(world, edition).len() as u8
        }
        CompetitionKind::Continental | CompetitionKind::International => Stage::Final.round(),
        CompetitionKind::Supercup
        | CompetitionKind::Decider
        | CompetitionKind::ContinentalSupercup => 1,
    })
}

/// How a tie of `round` still level after its legs settles.
pub(crate) fn tie_rule(world: &World, edition: EditionId, round: u8) -> Tie {
    let c = competition(world, edition);
    match c.kind {
        CompetitionKind::Cup => {
            let rules = cup_rules(world, edition);
            let late = usize::from(round) + 1 >= cup_legs(world, edition).len();
            rules.late_tie.filter(|_| late).unwrap_or(rules.tie())
        }
        CompetitionKind::Supercup => profile(world, edition).supercup.tie(),
        CompetitionKind::Playoff | CompetitionKind::Playout => {
            playoff_rounds(world, edition)[usize::from(round) - 1].tie()
        }
        CompetitionKind::Decider
        | CompetitionKind::Continental
        | CompetitionKind::International => Tie::ExtraTimeThenPenalties,
        CompetitionKind::ContinentalSupercup => Tie::Penalties,
        CompetitionKind::League | CompetitionKind::SecondStage | CompetitionKind::Friendly => {
            unreachable!("a league has no knockout tie")
        }
    }
}

/// The aggregate over `legs` (extra time included), then the shoot-out of the last leg; still
/// level without one (better-ranked rule), the smaller seed goes through: in a play-off, whoever was at home in that leg.
pub fn tie_winner(world: &World, legs: &[FixtureId]) -> TeamId {
    let last = &world.fixtures[legs.last().expect("a tie has legs").index()];
    let (home, away) = (last.home, last.away);
    let (h, a) = aggregate(world, legs, home);
    let home_through = match (h.cmp(&a), last.score.and_then(|s| s.penalties)) {
        (Ordering::Equal, Some((h, a))) => h > a,
        (Ordering::Equal, None) if is_playoff(competition(world, last.edition).kind) => true,
        (Ordering::Equal, None) => {
            let rank = |t| (seed(world, last.edition, t), t);
            rank(home) < rank(away)
        }
        (order, _) => order == Ordering::Greater,
    };
    if home_through { home } else { away }
}

/// Outcomes of every participant once the last round is over: its winner 1, its loser 2, the others 0,
/// each with the round and the last leg of the tie it lost. A play-off may have several ties in its last round.
pub(crate) fn finish(world: &mut World, edition: EditionId) {
    let ties = ties(world, edition);
    let last = ties.keys().map(|tie| tie.0).max();
    let last = last.expect("a finished knockout has a final");
    let mut settled = BTreeMap::new();
    for ((round, ..), legs) in ties {
        let leg = *legs.last().expect("a tie has legs");
        let fixture = Some(leg);
        let winner = tie_winner(world, &legs);
        let loser = other(&world.fixtures[leg.index()], winner);
        let position = if round == last { 2 } else { 0 };
        settled.insert(loser, (position, Reason::Eliminated { round, fixture }));
        if round == last {
            settled.insert(winner, (1, Reason::Won { fixture }));
        }
    }
    for team in world.teams_in_edition(edition).collect::<Vec<_>>() {
        let (position, reason) = settled
            .remove(&team)
            .expect("finish: every team has played");
        world.add_outcome(Outcome {
            team,
            edition,
            position,
            reason,
        });
    }
}

/// A match that counts in a table: of a league, of a continental league phase, or of a group of nations.
pub(crate) fn in_a_table(world: &World, f: FixtureId) -> bool {
    let fx = &world.fixtures[f.index()];
    let groups = [Stage::Q1.round(), Stage::League.round()];
    match competition(world, fx.edition).kind {
        CompetitionKind::League | CompetitionKind::SecondStage => true,
        CompetitionKind::Continental => fx.round == Stage::League.round(),
        CompetitionKind::International => groups.contains(&fx.round),
        _ => false,
    }
}

pub(crate) fn is_playoff(kind: CompetitionKind) -> bool {
    matches!(kind, CompetitionKind::Playoff | CompetitionKind::Playout)
}

/// Whether two teams of one league, or of one pool, had as many points in it.
fn level_in_league(w: &World, season: SeasonId, teams: [TeamId; 2]) -> bool {
    let league = stages::table_of(w, season, teams[0]);
    let rows = league_ranking(w, league).rows;
    let points = teams.map(|t| rows.iter().find(|r| r.team == t.0).map(|r| r.points));
    points[0] == points[1]
}

/// When `f` is the last leg of a knockout tie: the tie rule and the goals of the earlier legs,
/// for and against the home team of `f`.
pub(crate) fn decisive_leg(world: &World, f: FixtureId) -> Option<(Tie, (u32, u32))> {
    let fx = &world.fixtures[f.index()];
    if in_a_table(world, f) || competition(world, fx.edition).kind == CompetitionKind::Friendly {
        return None;
    }
    let legs: Vec<FixtureId> = world
        .fixtures_of(fx.edition)
        .iter()
        .copied()
        .filter(|l| {
            let leg = &world.fixtures[l.index()];
            leg.round == fx.round && pair(leg) == pair(fx)
        })
        .collect();
    let (&last, earlier) = legs.split_last().expect("f is one of the legs");
    (last == f).then(|| {
        let tie = match tie_rule(world, fx.edition, fx.round) {
            Tie::BetterRankedUnlessLevel => {
                let season = season_of(world, fx.edition);
                match level_in_league(world, season, [fx.home, fx.away]) {
                    true => Tie::ExtraTimeThenPenalties,
                    false => Tie::BetterRanked,
                }
            }
            tie => tie,
        };
        (tie, aggregate(world, earlier, fx.home))
    })
}

/// After a day of matches of a cup, a supercup (continental or not) or a play-off: the final over gives the outcomes;
/// the semi-finals of a supercup of four over give its final, three days later on neutral
/// ground; a play-off round over gives the next one.
pub(crate) fn progress(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let kind = competition(w, edition).kind;
    if !matches!(
        kind,
        CompetitionKind::Cup
            | CompetitionKind::Supercup
            | CompetitionKind::Playoff
            | CompetitionKind::Playout
            | CompetitionKind::ContinentalSupercup
    ) {
        return;
    }
    let fixtures = w.fixtures_of(edition);
    let pending = fixtures
        .iter()
        .any(|f| w.fixtures[f.index()].score.is_none());
    let Some(last) = fixtures.last().map(|f| &w.fixtures[f.index()]) else {
        return;
    };
    if pending {
        return;
    }
    // the semi-finals of a supercup may have moved apart
    let last_day = fixtures.iter().map(|f| w.fixtures[f.index()].date).max();
    let (round, date) = (last.round, last_day.expect("at least one match"));
    let mut alive = alive(w, edition, round + 1);
    let over = match kind {
        kind if is_playoff(kind) => last_round(w, edition) == Some(round),
        _ => alive.len() == 1,
    };
    if over {
        finish(&mut sim.world, edition);
    } else if kind == CompetitionKind::Supercup {
        alive.sort_by_key(|&t| (seed(w, edition, t), t));
        let venue = national_stadium(w, edition);
        let pair = (alive[0], alive[1]);
        add_match(sim, edition, (round + 1, 1), date.add_days(3), pair, venue);
    } else if is_playoff(kind) {
        playoff_round(sim, edition, round + 1);
    }
}

/// The place of a team in the bracket of a play-off at `round`: its seed when it enters, then the best place of the match it won.
fn place_in_bracket(w: &World, edition: EditionId, round: u8, team: TeamId) -> u16 {
    let won = (w
        .fixtures_of(edition)
        .iter()
        .map(|f| &w.fixtures[f.index()]))
    .find(|f| f.round + 1 == round && [f.home, f.away].contains(&team));
    let Some(won) = won else {
        return seed(w, edition, team);
    };
    let places = [won.home, won.away].map(|t| place_in_bracket(w, edition, round - 1, t));
    places[0].min(places[1])
}

/// Who meets whom in a play-off round, the better ranked first.
fn playoff_pairs(w: &World, edition: EditionId, round: u8) -> Vec<(TeamId, TeamId)> {
    let rules = &playoff_rounds(w, edition)[usize::from(round) - 1];
    let mut teams = alive(w, edition, round);
    let bracket = rules.seats.is_empty() && rules.pairing == Pairing::Ranked
        || rules.pairing == Pairing::Bracket;
    teams.sort_by_cached_key(|&t| match bracket {
        true => place_in_bracket(w, edition, round, t),
        false => seed(w, edition, t),
    });
    let pairs = |teams: &[TeamId]| {
        let ids: Vec<u32> = teams.iter().map(|t| t.0).collect();
        seeded_pairs(&ids)
    };
    let pairs = match rules.pairing {
        Pairing::Ranked | Pairing::Bracket => pairs(&teams),
        Pairing::Groups => {
            let leagues = leagues(w, season_of(w, edition));
            let mut groups: BTreeMap<u8, Vec<TeamId>> = BTreeMap::new();
            for team in teams {
                let group = group_of(w, &leagues, team);
                groups.entry(group).or_default().push(team);
            }
            groups.values().flat_map(|own| pairs(own)).collect()
        }
        Pairing::Seeded => {
            let enters = |t: &TeamId| entries(w, edition).any(|e| e.team == *t && e.round == round);
            teams.sort_by_key(|t| !enters(t)); // stable
            let (seeded, others) = teams.split_at(teams.len() / 2);
            let ids = |teams: &[TeamId]| teams.iter().map(|t| t.0).collect::<Vec<_>>();
            let mut rng = draw_stream(w, edition, round);
            return (draw_apart(&ids(seeded), &ids(others), &mut rng).into_iter())
                .map(|(a, b)| (TeamId(a), TeamId(b)))
                .map(|(a, b)| if seeded.contains(&a) { (a, b) } else { (b, a) })
                .collect();
        }
        Pairing::Open => {
            let ids: Vec<u32> = teams.iter().map(|t| t.0).collect();
            let drawn = draw_pairs(&ids, &mut draw_stream(w, edition, round)).0;
            return (drawn.into_iter())
                .map(|(a, b)| (TeamId(a), TeamId(b)))
                .collect();
        }
    };
    (pairs.into_iter())
        .map(|(a, b)| (TeamId(a), TeamId(b)))
        .map(|(a, b)| match seed(w, edition, a) < seed(w, edition, b) {
            true => (a, b),
            false => (b, a),
        })
        .collect()
}

/// The matches of play-off `round`: the previous round's winners and the round's seats, best
/// seed against worst, unless its rules say otherwise. Without new seats, the bracket goes on: the winner of the best seed's match has its place.
/// One leg: the better ranked hosts, unless on neutral ground; two legs: the worse ranked hosts first. Legs are created in order, so the last one by id decides the tie.
/// After a postponed match, the legs still to come follow it as soon as the rest allows.
pub(crate) fn playoff_round(sim: &mut Simulation, edition: EditionId, round: u8) {
    let w = &sim.world;
    let rounds = playoff_rounds(w, edition);
    let r = usize::from(round) - 1;
    let earlier_legs: usize = rounds[..r].iter().map(|p| usize::from(p.legs)).sum();
    let (legs, neutral) = (rounds[r].legs, rounds[r].neutral);
    let opens = rounds[r].better_ranked_opens;
    let dates = match competition(w, edition).kind {
        CompetitionKind::Playout => dates_of(w, edition).playouts,
        _ => dates_of(w, edition).playoffs,
    };
    let pairs = playoff_pairs(w, edition, round);
    let neutral = neutral.then(|| national_stadium(w, edition));
    let mut matches = Vec::new();
    let rest = i32::from(w.rules.defaults.min_rest_days);
    let mut earlier = w.meta.today;
    for leg in 1..=legs {
        let planned = dates[earlier_legs + usize::from(leg) - 1];
        let date = open_day(w, edition, planned.max(earlier.add_days(rest)));
        earlier = date;
        for &(better, worse) in &pairs {
            let pair = if (leg == legs) != opens {
                (better, worse)
            } else {
                (worse, better)
            };
            let venue = neutral.unwrap_or_else(|| w.home_stadium(pair.0));
            matches.push(((round, leg), date, pair, venue));
        }
    }
    for (round_leg, date, pair, venue) in matches {
        add_match(sim, edition, round_leg, date, pair, venue);
    }
}

/// Draws still to come in the cups of the open seasons: rounds without a match yet whose draw
/// is today or later.
pub(crate) fn pending_draws(world: &World) -> Vec<(Date, Due)> {
    let mut due = Vec::new();
    for (i, season) in world.seasons.iter().enumerate() {
        if season.closed {
            continue;
        }
        for &e in world.editions_of_season(SeasonId::from_index(i)) {
            if competition(world, e).kind != CompetitionKind::Cup {
                continue;
            }
            for (round, on) in (1..).zip(cup_draws(world, e)) {
                let drawn = world
                    .fixtures_of(e)
                    .iter()
                    .any(|f| world.fixtures[f.index()].round == round);
                if !drawn && on >= world.meta.today {
                    due.push((on, Due::Draw(e, round)));
                }
            }
        }
    }
    due
}

/// Teams still in at `round`: entrants up to that round minus the losers of earlier rounds,
/// sorted by id.
fn alive(world: &World, edition: EditionId, round: u8) -> Vec<TeamId> {
    let out: BTreeSet<TeamId> = ties(world, edition)
        .into_iter()
        .filter(|((r, ..), _)| *r < round)
        .map(|(_, legs)| other(&world.fixtures[legs[0].index()], tie_winner(world, &legs)))
        .collect();
    let mut teams: Vec<TeamId> = entries(world, edition)
        .filter(|e| e.round <= round && !out.contains(&e.team))
        .map(|e| e.team)
        .collect();
    teams.sort_unstable();
    teams
}

/// The legs of each tie, keyed by round then pair, in fixture order.
pub(crate) fn ties(
    world: &World,
    edition: EditionId,
) -> BTreeMap<(u8, TeamId, TeamId), Vec<FixtureId>> {
    let mut ties: BTreeMap<_, Vec<FixtureId>> = BTreeMap::new();
    for &f in world.fixtures_of(edition) {
        let fx = &world.fixtures[f.index()];
        let (a, b) = pair(fx);
        ties.entry((fx.round, a, b)).or_default().push(f);
    }
    ties
}

/// Goals of `team` and of its opponent over `legs`, extra time included.
fn aggregate(world: &World, legs: &[FixtureId], team: TeamId) -> (u32, u32) {
    legs.iter().fold((0, 0), |(scored, conceded), l| {
        let fx = &world.fixtures[l.index()];
        let (h, a) = fx.score.expect("a played leg").total();
        let (h, a) = (u32::from(h), u32::from(a));
        if fx.home == team {
            (scored + h, conceded + a)
        } else {
            (scored + a, conceded + h)
        }
    })
}

/// Creates a match, puts it on the agenda and gives its teams their rest (`ensure_rest`).
pub(crate) fn add_match(
    sim: &mut Simulation,
    edition: EditionId,
    (round, leg): (u8, u8),
    date: Date,
    (home, away): (TeamId, TeamId),
    venue: StadiumId,
) {
    let f = create_match(sim, edition, (round, leg), date, (home, away), venue);
    ensure_rest(sim, &[f]);
}

/// Creates a match and puts it on the agenda; its rest is up to the caller, once every match of
/// the round exists.
pub(crate) fn create_match(
    sim: &mut Simulation,
    edition: EditionId,
    (round, leg): (u8, u8),
    date: Date,
    (home, away): (TeamId, TeamId),
    venue: StadiumId,
) -> FixtureId {
    let f = sim.world.add_fixture(Fixture {
        edition,
        round,
        leg,
        date,
        home,
        away,
        venue,
        score: None,
        moved_from: None,
    });
    sim.agenda.push(date, Due::Fixture(f));
    f
}

fn pair(f: &Fixture) -> (TeamId, TeamId) {
    (f.home.min(f.away), f.home.max(f.away))
}

pub(crate) fn other(f: &Fixture, team: TeamId) -> TeamId {
    if f.home == team { f.away } else { f.home }
}

fn entries(world: &World, edition: EditionId) -> impl Iterator<Item = &Entry> {
    world
        .entries_of(edition)
        .iter()
        .map(|e| &world.entries[e.index()])
}

fn seed(world: &World, edition: EditionId, team: TeamId) -> u16 {
    entries(world, edition)
        .find(|e| e.team == team)
        .expect("the team takes part in the edition")
        .seed
}

fn season_of(world: &World, edition: EditionId) -> SeasonId {
    world.editions[edition.index()].season
}

pub(crate) fn competition(world: &World, edition: EditionId) -> &Competition {
    &world.competitions[world.editions[edition.index()].competition.index()]
}

pub(crate) fn profile_index(world: &World, edition: EditionId) -> usize {
    let nation = world.season_nation(season_of(world, edition));
    usize::from(world.nations[nation.index()].profile)
}

fn profile(world: &World, edition: EditionId) -> &NationProfile {
    &world.rules.profiles[profile_index(world, edition)]
}

/// Those of the national cup, or of the cup of the leagues.
fn cup_rules(world: &World, edition: EditionId) -> &CupRules {
    let profile = profile(world, edition);
    match competition(world, edition).tier {
        0 => &profile.cup,
        _ => (profile.league_cup.as_ref()).expect("a cup of the leagues has its rules"),
    }
}

/// The dates of its division, for a league; for a play-off, those of the lower of its two divisions, and for a play-out of the
/// upper one.
pub(crate) fn dates_of(world: &World, edition: EditionId) -> SeasonDates {
    let id = season_of(world, edition);
    let season = &world.seasons[id.index()];
    let calendar = world.nations[world.season_nation(id).index()].calendar;
    let c = competition(world, edition);
    let division = match c.kind {
        CompetitionKind::League | CompetitionKind::SecondStage | CompetitionKind::Playout => {
            usize::from(c.tier) - 1
        }
        CompetitionKind::Playoff => usize::from(c.tier),
        _ => 0,
    };
    season_dates(
        &world.rules.calendars[usize::from(calendar)].division(division),
        season.start.ymd().0,
    )
}

/// Where the matches of an edition on neutral ground are played.
pub(crate) fn national_stadium(world: &World, edition: EditionId) -> StadiumId {
    let own = competition(world, edition).stadium;
    own.unwrap_or_else(|| world.national_stadium(world.season_nation(season_of(world, edition))))
}

#[cfg(test)]
mod tests {
    use crate::Simulation;
    use crate::knockout;
    use crate::test_support::*;
    use ofm_rules::SupercupFormat;
    use ofm_world::{
        CompetitionKind, Fixture, GenParams, NationId, Outcome, Reason, Score, TeamId, WorldSize,
        generate,
    };

    #[test]
    fn tie_winner_reads_aggregate_then_shoot_out_then_seed() {
        let mut w = demo();
        let today = w.meta.today;
        let season = w.season_at(NationId(0), today).unwrap();
        let sc = edition_of_kind(&w, season, CompetitionKind::Supercup);
        let mut by_seed: Vec<(u16, TeamId)> = w
            .entries_of(sc)
            .iter()
            .map(|e| (w.entries[e.index()].seed, w.entries[e.index()].team))
            .collect();
        by_seed.sort_unstable();
        let (best, other) = (by_seed[0].1, by_seed[1].1);
        // Scores written by hand: the score/date invariant is broken, do not validate.
        let mut leg = |home, away, penalties| {
            let venue = w.home_stadium(home);
            let score = Some(Score {
                home: 2,
                away: 1,
                extra: None,
                penalties,
            });
            w.add_fixture(Fixture {
                edition: sc,
                round: 1,
                leg: 1,
                date: today,
                home,
                away,
                venue,
                score,
                moved_from: None,
            })
        };
        let first = leg(other, best, None);
        let level = leg(best, other, None);
        assert_eq!(knockout::decisive_leg(&w, first), None); // a second leg follows
        let tie = knockout::tie_rule(&w, sc, 1);
        assert_eq!(knockout::decisive_leg(&w, level), Some((tie, (1, 2))));
        assert_eq!(knockout::tie_winner(&w, &[first]), other);
        assert_eq!(knockout::tie_winner(&w, &[first, level]), best); // 3-3, no shoot-out: the better seed
        let mut w2 = w.clone();
        w2.fixtures[level.index()].score.as_mut().unwrap().penalties = Some((3, 4));
        assert_eq!(knockout::tie_winner(&w2, &[first, level]), other);
    }

    #[test]
    fn rebuilt_agenda_keeps_the_draws_still_to_come() {
        let mut sim = Simulation::new(demo());
        let season = current_season(&sim);
        let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
        knockout::schedule_cup(&mut sim, cup);
        let first = knockout::cup_round_dates(sim.world(), cup)[0];
        sim.advance_until(first.add_days(1 - knockout::DRAW_LEAD_DAYS)); // the day after the first draw
        assert!(!sim.world().fixtures_of(cup).is_empty());
        assert_eq!(Simulation::new(sim.world().clone()).agenda, sim.agenda);
    }

    #[test]
    fn draw_pairs_every_alive_team_once() {
        let mut sim = Simulation::new(demo());
        let season = current_season(&sim);
        let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
        knockout::draw(&mut sim, cup, 1);
        let w = sim.world();
        let entrants: Vec<TeamId> = w
            .entries_of(cup)
            .iter()
            .map(|e| &w.entries[e.index()])
            .filter(|e| e.round == 1)
            .map(|e| e.team)
            .collect();
        let fixtures: Vec<&Fixture> = w
            .fixtures_of(cup)
            .iter()
            .map(|f| &w.fixtures[f.index()])
            .collect();
        assert_eq!(fixtures.len(), entrants.len() / 2);
        let date = knockout::cup_round_dates(w, cup)[0];
        assert!(fixtures.iter().all(|f| f.round == 1 && f.date == date));
    }

    #[test]
    fn lower_tier_hosts_when_enabled() {
        let mut r = rules();
        for p in &mut r.profiles {
            p.cup.lower_tier_home = true;
            p.cup.entry_rounds = vec![1, 1]; // les deux divisions au premier tour
        }
        let mut sim = Simulation::new(generate(&GenParams::preset(WorldSize::Demo), &r, 7));
        let season = current_season(&sim);
        let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
        knockout::draw(&mut sim, cup, 1);
        let w = sim.world();
        let seed = |t: TeamId| {
            w.entries_of(cup)
                .iter()
                .map(|e| &w.entries[e.index()])
                .find(|e| e.team == t)
                .unwrap()
                .seed
        };
        for f in w.fixtures_of(cup).iter().map(|f| &w.fixtures[f.index()]) {
            assert!(seed(f.home) >= seed(f.away));
        }
    }

    #[test]
    fn cup_runs_to_a_single_winner_with_consistent_tie_breaks() {
        let mut sim = Simulation::new(demo());
        let season = current_season(&sim);
        let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
        knockout::schedule_cup(&mut sim, cup);
        let final_day = *knockout::cup_round_dates(sim.world(), cup).last().unwrap();
        sim.advance_until(final_day.add_days(1));
        let w = sim.world();
        let outcomes: Vec<&Outcome> = w
            .outcomes_of(cup)
            .iter()
            .map(|o| &w.outcomes[o.index()])
            .collect();
        assert_eq!(outcomes.len(), w.entries_of(cup).len());
        assert_eq!(
            outcomes
                .iter()
                .filter(|o| matches!(o.reason, Reason::Won { .. }))
                .count(),
            1
        );
        assert_eq!(outcomes.iter().filter(|o| o.position == 2).count(), 1);
        let tie = knockout::tie_rule(w, cup, 1);
        for f in w.fixtures_of(cup).iter().map(|f| &w.fixtures[f.index()]) {
            let s = f.score.unwrap();
            let level = s.home == s.away;
            assert_eq!(s.extra.is_some(), level && tie.has_extra_time());
            assert_eq!(
                s.penalties.is_some(),
                level && s.total().0 == s.total().1 && tie.has_shootout()
            );
            if let Some((h, a)) = s.penalties {
                assert_ne!(h, a);
            }
        }
    }

    #[test]
    fn supercup_of_four_creates_its_final() {
        let mut rules = rules();
        for p in &mut rules.profiles {
            p.supercup.format = SupercupFormat::Four;
        }
        let mut sim = Simulation::new(generate(&GenParams::preset(WorldSize::Demo), &rules, 7));
        let season = current_season(&sim);
        let sc = edition_of_kind(sim.world(), season, CompetitionKind::Supercup);
        knockout::schedule_supercup(&mut sim, sc);
        // the day after the final, three days after the semi-finals: the leagues are not planned,
        // so the season must not reach its end
        let semis = sim.world().fixtures[sim.world().fixtures_of(sc)[0].index()].date;
        sim.advance_until(semis.add_days(4));
        let w = sim.world();
        assert_eq!(w.fixtures_of(sc).len(), 3);
        assert_eq!(w.outcomes_of(sc).len(), 4);
        let national = w.national_stadium(NationId(0));
        let (semis, last) = w.fixtures_of(sc).split_at(2);
        let semi_date = w.fixtures[semis[0].index()].date;
        for s in semis.iter().map(|s| &w.fixtures[s.index()]) {
            assert_eq!((s.round, s.date, s.venue), (1, semi_date, national));
        }
        let final_ = &w.fixtures[last[0].index()];
        assert_eq!(final_.round, 2);
        assert_eq!(final_.date, semi_date.add_days(3));
        assert_eq!(final_.venue, national);
        let mut winners: Vec<TeamId> = semis
            .iter()
            .map(|&s| knockout::tie_winner(w, &[s]))
            .collect();
        let mut finalists = vec![final_.home, final_.away];
        winners.sort_unstable();
        finalists.sort_unstable();
        assert_eq!(finalists, winners);
    }

    #[test]
    fn only_the_cup_final_is_at_the_national_stadium() {
        let mut r = rules();
        for p in &mut r.profiles {
            // Demo: 12 + 12 clubs; the lower division goes 12 → 6 → 3 → 2 before the elite enters.
            p.cup.entry_rounds = vec![5, 1];
        }
        let mut sim = Simulation::new(generate(&GenParams::preset(WorldSize::Demo), &r, 7));
        let season = current_season(&sim);
        let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
        let dates = knockout::cup_round_dates(sim.world(), cup);
        sim.advance_until(dates.last().unwrap().add_days(1));
        let w = sim.world();
        let national = w.national_stadium(NationId(0));
        let elite_round = w
            .entries_of(cup)
            .iter()
            .map(|e| &w.entries[e.index()])
            .filter(|e| e.seed == 1)
            .map(|e| e.round)
            .min()
            .unwrap();
        // the round before the elite enters is a preliminary match between two teams
        let preliminary = elite_round - 1;
        assert_eq!(knockout::alive(w, cup, preliminary).len(), 2);
        let last_round = dates.len() as u8;
        for f in w.fixtures_of(cup).iter().map(|f| &w.fixtures[f.index()]) {
            if f.round == last_round {
                assert_eq!(f.venue, national);
            } else {
                assert_eq!(f.venue, w.home_stadium(f.home), "round {}", f.round);
            }
            if f.round == preliminary {
                assert_ne!(f.venue, national); // two lower-division clubs: not the biggest stadium
            }
        }
        assert_eq!(w.outcomes_of(cup).len(), w.entries_of(cup).len());
    }
}
