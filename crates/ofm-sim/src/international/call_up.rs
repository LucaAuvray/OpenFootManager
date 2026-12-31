//! Who plays for his nation: the list of each gathering, and those who stop.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{International, NationsFormat, Position, Stage};
use ofm_world::{CallUp, EditionId, Fixture, NationId, Person, PersonId, TeamId, World};

use super::{rules_of, start_of, to_play};
use crate::knockout::competition;
use crate::medical::load_at;

/// Days a team gathers before the first match of a tournament.
const GATHERS: i32 = 2;
/// Below this age, nobody is called up.
const YOUNGEST: i32 = 16;
/// The load of a player who plays every week, in hundredths of a match.
const REGULAR: i32 = 350;
/// Players looked at closely for each place on the list.
const LOOKED_AT: usize = 3;

/// Whether he is with his nation on `on`, and until when.
pub fn on_duty(w: &World, person: PersonId, on: Date) -> Option<Date> {
    w.away_with(person, on)?;
    w.call_up_of(person).map(|c| c.until)
}

/// Whether he has put an end to his career with his nation by `on`: some do after each tournament, from an
/// age on. Always the same for a player of a game: nothing to save.
pub fn has_retired(w: &World, person: PersonId, on: Date) -> bool {
    let Some(rules) = &w.rules.international else {
        return false;
    };
    let birth = w.persons[person.index()].birth;
    let (born, from) = (birth.ymd().0, i32::from(rules.call_up.retire_from));
    let finals: Vec<(i32, i32)> = (rules.competitions.iter())
        .filter(|c| c.format == NationsFormat::Qualified)
        .map(|c| (c.first, i32::from(c.every)))
        .collect();
    (born + from..=on.ymd().0).any(|year| {
        // the tournaments before the first one of the game count too
        let held = |&(first, every): &(i32, i32)| (year - 1 - first).rem_euclid(every) == 0;
        if !finals.iter().any(held) || (year == on.ymd().0 && on.ymd().1 < 8) {
            return false;
        }
        let key = (year as u64 & 0xFFF) << 32 | u64::from(person.0);
        let mut rng = Rng::substream(w.meta.seed, Stream::Nations, key);
        let odds = i32::from(rules.call_up.retire) * (year - born - from + 1);
        (rng.below(1_000) as i32) < odds
    })
}

/// The last day of what gathers the teams of the nations today, a window or a tournament.
fn gathering(w: &World) -> Option<Date> {
    let today = w.meta.today;
    let windows = w.rules.defaults.international_windows.iter();
    let window = (windows.map(|i| i.resolve(today.ymd().0))).find(|(from, _)| *from == today);
    if let Some((_, until)) = window {
        return Some(until);
    }
    let finals = |f: &&Fixture| {
        let stage = Stage::from_round(f.round);
        rules_of(w, f.edition).is_some_and(|c| stage.is_some_and(|s| c.in_finals(s)))
    };
    let first = to_play(w).filter(finals).min_by_key(|f| f.date)?;
    let started = w.fixtures_of(first.edition).iter().any(|f| {
        let f = &w.fixtures[f.index()];
        finals(&f) && f.score.is_some()
    });
    let season = w.editions[first.edition.index()].season;
    let end = w.seasons[season.index()].end;
    (!started && first.date.add_days(-GATHERS) == today).then_some(end)
}

/// Until when a match keeps the players of its teams, `end` at the latest: whoever wins may have another round to play,
/// that is not drawn yet.
fn keeps_until(w: &World, f: &Fixture, end: Date) -> Date {
    let next = rules_of(w, f.edition).and_then(|c| {
        let at = (c.stages.iter()).position(|s| s.stage.round() == f.round)?;
        let next = c.stages.get(at + 1)?;
        c.days(next.stage, 0, start_of(w, f.edition))
            .first()
            .copied()
    });
    match next {
        Some(day) if day <= end => end,
        _ => f.date,
    }
}

/// On the first day of a window or of a tournament, every nation that plays calls up its players.
pub(super) fn gather(w: &mut World) {
    let Some(end) = gathering(w) else {
        return;
    };
    let today = w.meta.today;
    // until when each team stays together, and how many matches it plays
    let mut playing: BTreeMap<TeamId, (Date, usize)> = BTreeMap::new();
    for f in to_play(w).filter(|f| f.date <= end) {
        let until = keeps_until(w, f, end);
        for team in [f.home, f.away] {
            let (last, count) = playing.entry(team).or_insert((until, 0));
            (*last, *count) = ((*last).max(until), *count + 1);
        }
    }
    if playing.is_empty() {
        return;
    }
    let lists = lists(w, &playing);
    w.call_ups.retain(|c| !playing.contains_key(&c.team));
    for (team, players) in lists {
        let until = playing[&team].0;
        w.call_ups.extend(players.into_iter().map(|person| CallUp {
            person,
            team,
            from: today,
            until,
        }));
    }
    w.call_ups.sort_unstable_by_key(|c| c.person);
}

/// The players of a team that has no match left in a tournament go home.
pub(super) fn release(w: &mut World, edition: EditionId) {
    let still: BTreeSet<TeamId> = to_play(w).flat_map(|f| [f.home, f.away]).collect();
    let today = w.meta.today;
    let entered: BTreeSet<TeamId> = w.teams_in_edition(edition).collect();
    for c in &mut w.call_ups {
        if c.until > today && entered.contains(&c.team) && !still.contains(&c.team) {
            c.until = today;
        }
    }
}

/// What a player is worth to his nation, in tenths of a level: his level, whether he plays, what he has lived.
fn worth(w: &World, rules: &International, person: PersonId, p: &Person) -> i32 {
    let load = &w.rules.development.load;
    let playing = i32::from(load_at(p, w.meta.today, load)).min(REGULAR);
    let veteran = rules.call_up.veteran;
    let caps = i32::from(w.caps_of(person).0.min(veteran));
    p.ability(&w.rules)
        + playing * rules.call_up.playing / REGULAR
        + caps * rules.call_up.experience / i32::from(veteran)
}

/// The list of each team that plays, with the number of matches it has.
fn lists(w: &World, playing: &BTreeMap<TeamId, (Date, usize)>) -> Vec<(TeamId, Vec<PersonId>)> {
    let rules = w.rules.international.as_ref().expect("rules");
    let today = w.meta.today;
    // by nation and position, the most able first
    let mut able: Vec<[Vec<(i32, PersonId)>; Position::COUNT]> = Vec::new();
    able.resize_with(w.nations.len(), Default::default);
    let calls = |n: usize| {
        let team = w.national_team(NationId::from_index(n));
        team.and_then(|t| playing.get(&t)).map(|p| p.1)
    };
    let matches: Vec<Option<usize>> = (0..w.nations.len()).map(calls).collect();
    // shortcut: reads every person at each gathering, five times a year; an index of the best players of each
    // nation if a day of call-ups gets too long
    for (i, p) in w.persons.iter().enumerate() {
        let old_enough = || p.birth.age_on(today) >= YOUNGEST;
        if p.is_player()
            && matches[p.nation.index()].is_some()
            && p.fit_from <= today
            && old_enough()
        {
            let place = &mut able[p.nation.index()][p.best_position() as usize];
            place.push((p.ability(&w.rules), PersonId::from_index(i)));
        }
    }
    let banned = |person: PersonId, matches: usize| {
        let served = |f: ofm_world::FixtureId| {
            let kind = competition(w, w.fixtures[f.index()].edition).kind;
            kind == ofm_world::CompetitionKind::International
        };
        let bans = w.bans_of(person).iter().filter(|b| served(b.fixture));
        bans.map(|b| usize::from(b.matches)).sum::<usize>() >= matches
    };
    let mut out = Vec::new();
    for (n, mut positions) in able.into_iter().enumerate() {
        let Some(count) = matches[n] else { continue };
        let (mut list, mut others) = (Vec::new(), Vec::new());
        for &(position, places) in &rules.call_up.places {
            let places = usize::from(places);
            let pool = &mut positions[position as usize];
            pool.sort_unstable_by_key(|&(ability, p)| (Reverse(ability), p));
            let mut ready: Vec<(i32, PersonId)> = (pool.iter())
                .filter(|(_, p)| !banned(*p, count) && !has_retired(w, *p, today))
                .take(places * LOOKED_AT)
                .map(|&(_, p)| (worth(w, rules, p, &w.persons[p.index()]), p))
                .collect();
            ready.sort_unstable_by_key(|&(worth, p)| (Reverse(worth), p));
            others.extend(ready.split_off(places.min(ready.len())));
            list.extend(ready.into_iter().map(|(_, p)| p));
        }
        // a nation short of players somewhere takes more of them elsewhere
        others.sort_unstable_by_key(|&(worth, p)| (Reverse(worth), p));
        let missing = rules.call_up.size() - list.len();
        list.extend(others.into_iter().take(missing).map(|(_, p)| p));
        let team = super::team_of(w, NationId::from_index(n));
        out.push((team, list));
    }
    out
}
