//! Competitions between nations: their editions, friendlies, call-ups, and the ranking of the nations.

mod call_up;
mod draw;
mod past;
mod ranking;

use std::collections::BTreeSet;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{International, NationsCompetition, Stage, round_robin};
use ofm_world::{
    CompetitionId, CompetitionKind, Edition, EditionId, Entry, Fixture, FixtureId, NationId,
    Season, TeamId, World,
};

pub use call_up::{has_retired, on_duty};
pub use draw::{nations_divisions, nations_groups, nations_host, nations_table, nations_winner};
pub(crate) use past::invent;
pub use ranking::world_ranking;

use crate::Simulation;
use crate::continental::shuffle;
use crate::knockout::{competition, create_match};
use crate::matchday::archive;

/// Days from a friendly to the next one of a team, and from the first day of the window to the first.
const FRIENDLY_EVERY: i32 = 3;
/// Days the friendlies of a round are spread over: a team keeps its own.
const FRIENDLY_DAYS: usize = 3;

/// The rules of a world whose nations have a team.
fn rules(w: &World) -> Option<&International> {
    w.national_team(NationId(0))?;
    w.rules.international.as_ref()
}

/// The rules of the competition of an edition; `None` for friendlies and for clubs.
pub fn rules_of(w: &World, edition: EditionId) -> Option<&NationsCompetition> {
    let c = competition(w, edition);
    let of_nations = c.kind == CompetitionKind::International;
    let rules = w.rules.international.as_ref().filter(|_| of_nations)?;
    rules.competitions.get(usize::from(c.tier) - 1)
}

/// The year an edition starts, which its dates are relative to.
fn start_of(w: &World, edition: EditionId) -> i32 {
    let season = w.editions[edition.index()].season;
    w.seasons[season.index()].start.ymd().0
}

fn team_of(w: &World, nation: NationId) -> TeamId {
    w.national_team(nation).expect("every nation has a team")
}

/// The competition of nations of this kind and rank.
fn find(w: &World, kind: CompetitionKind, tier: u8) -> CompetitionId {
    let found = (w.competitions.iter()).position(|c| (c.kind, c.tier) == (kind, tier));
    CompetitionId::from_index(found.expect("created with the teams of the nations"))
}

/// The matches of the last editions, friendlies included, that are still to play.
fn to_play(w: &World) -> impl Iterator<Item = &Fixture> {
    (w.international_seasons().iter().rev().take(4))
        .flat_map(|s| w.editions_of_season(*s))
        .flat_map(|e| w.fixtures_of(*e))
        .map(|f| &w.fixtures[f.index()])
        .filter(|f| f.score.is_none())
}

/// Before anything else in a day: draws, friendlies to arrange, players called up.
pub(crate) fn morning(sim: &mut Simulation, drawn_scores: bool) {
    if rules(&sim.world).is_none() {
        return;
    }
    open(sim);
    arrange_friendlies(sim);
    if !drawn_scores {
        call_up::gather(&mut sim.world);
    }
}

/// Opens the editions whose draw is due.
fn open(sim: &mut Simulation) {
    let w = &sim.world;
    let today = w.meta.today;
    let due: Vec<(CompetitionId, Date, Date)> = (rules(w).expect("rules").competitions.iter())
        .filter_map(|c| {
            let this = today.ymd().0;
            let year = [this - 1, this].into_iter().find(|&y| {
                let first = c.days(c.stages[0].stage, 0, y)[0];
                c.held(y) && c.open.resolve(y) <= today && today < first
            })?;
            let competition = find(w, CompetitionKind::International, c.order);
            let last = w.editions_of_competition(competition).last();
            let (start, end) = c.span(year);
            (last.is_none_or(|e| start_of(w, *e) < year)).then_some((competition, start, end))
        })
        .collect();
    for (competition, start, end) in due {
        let edition = add_edition(&mut sim.world, competition, start, end, false);
        draw::first_round(sim, edition);
    }
}

/// A season of its own for an edition between nations.
fn add_edition(
    w: &mut World,
    competition: CompetitionId,
    start: Date,
    end: Date,
    synthetic: bool,
) -> EditionId {
    let season = w.add_season(Season {
        nation: None,
        start,
        end,
        closed: synthetic,
        international: true,
        synthetic,
    });
    w.add_edition(Edition {
        competition,
        season,
    })
}

/// Some time before a window, the nations that have no official match in it find opponents.
fn arrange_friendlies(sim: &mut Simulation) {
    let w = &sim.world;
    let rules = rules(w).expect("rules");
    let from = w.meta.today.add_days(rules.friendly_notice.into());
    let year = from.ymd().0;
    let mut windows = (w.rules.defaults.international_windows.iter()).map(|i| i.resolve(year));
    let Some((_, until)) = windows.find(|window| window.0 == from) else {
        return;
    };
    // none before the first competition
    let held = |s| {
        w.editions_of_season(s)
            .iter()
            .any(|e| rules_of(w, *e).is_some())
    };
    if !w.international_seasons().iter().any(|s| held(*s)) {
        return;
    }
    let busy: BTreeSet<TeamId> = to_play(w)
        .filter(|f| (from..=until).contains(&f.date))
        .flat_map(|f| [f.home, f.away])
        .collect();
    let mut free: Vec<TeamId> = (w.nations_in_play())
        .map(|n| team_of(w, n))
        .filter(|t| !busy.contains(t))
        .collect();
    let key = (1 << 40) | from.days() as u64;
    let mut rng = Rng::substream(w.meta.seed, Stream::Draw, key);
    shuffle(&mut free, &mut rng);
    let mut matches = match free[..] {
        [alone] => against_the_idle(w, alone, from, until),
        _ => Vec::new(),
    };
    if free.is_empty() {
        return;
    }
    // even batches, so that everyone plays, but the last one when a team is left over
    let pairs = free.len() / 2;
    let batches = (pairs / 2).clamp(1, FRIENDLY_DAYS);
    let mut left = &free[..];
    for (day, batch) in (0..).zip(0..batches) {
        let size = 2 * (pairs / batches + usize::from(batch < pairs % batches));
        let last = batch + 1 == batches;
        let teams;
        (teams, left) = left.split_at(if last { left.len() } else { size });
        let dates = (1..)
            .map(|i| from.add_days(FRIENDLY_EVERY * i + day))
            .take_while(|d| *d < until);
        for (date, pairs) in dates.zip(round_robin(teams.len(), 2, &[], &mut rng)) {
            matches.extend((pairs.into_iter()).map(|(a, b)| {
                let pair = (teams[usize::from(a)], teams[usize::from(b)]);
                (date, pair)
            }));
        }
    }
    let edition = friendlies_of(&mut sim.world, year);
    for (date, pair) in matches {
        let venue = sim.world.home_stadium(pair.0);
        create_match(sim, edition, (1, 1), date, pair, venue);
    }
}

/// The host of the next tournament is alone without a match while the others qualify: he plays those whose group is
/// short of a team, on the days they have none.
fn against_the_idle(
    w: &World,
    alone: TeamId,
    from: Date,
    until: Date,
) -> Vec<(Date, (TeamId, TeamId))> {
    let mut busy: Vec<(TeamId, Date)> = to_play(w)
        .flat_map(|f| [(f.home, f.date), (f.away, f.date)])
        .collect();
    let rest = i32::from(w.rules.defaults.min_rest_days);
    let mut matches = Vec::new();
    for day in from.days() + FRIENDLY_EVERY..until.days() {
        let free = |t: TeamId, busy: &[(TeamId, Date)]| {
            let near = |b: &(TeamId, Date)| b.0 == t && (b.1.days() - day).abs() < rest;
            !busy.iter().any(near)
        };
        let nations = w.nations_in_play().map(|n| team_of(w, n));
        let other = nations.filter(|t| *t != alone).find(|t| free(*t, &busy));
        if let Some(other) = other.filter(|_| free(alone, &busy)) {
            let date = Date::from_days(day);
            busy.extend([(alone, date), (other, date)]);
            let at_home = matches.len() % 2 == 0;
            let pair = if at_home {
                (alone, other)
            } else {
                (other, alone)
            };
            matches.push((date, pair));
        }
    }
    matches
}

/// The friendlies of a year, opened if they are not, once those of the years before are filed.
fn friendlies_of(w: &mut World, year: i32) -> EditionId {
    let competition = find(w, CompetitionKind::Friendly, 0);
    let last = w.editions_of_competition(competition).last().copied();
    if let Some(e) = last {
        let season = w.editions[e.index()].season;
        let of = &w.seasons[season.index()];
        if of.end.ymd().0 == year && !of.synthetic {
            return e;
        }
        close(w, e);
    }
    let day = |m, d| Date::from_ymd(year, m, d).expect("a day");
    let start = day(1, 1).min(w.meta.today);
    let edition = add_edition(w, competition, start, day(12, 31), false);
    let nations: Vec<NationId> = w.nations_in_play().collect();
    for nation in nations {
        let team = team_of(w, nation);
        w.add_entry(Entry {
            team,
            edition,
            round: 1,
            seed: 0,
            cards: 0,
        });
    }
    edition
}

/// Of an edition that is over, only the history is kept.
fn close(w: &mut World, edition: EditionId) {
    let season = w.editions[edition.index()].season;
    if !w.seasons[season.index()].closed {
        w.seasons[season.index()].closed = true;
        archive(w, season);
    }
}

/// After a day of matches of `edition`: once a round is over, the next one is drawn at once.
pub(crate) fn progress(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    if rules_of(w, edition).is_none() {
        return;
    }
    let played = |f: &FixtureId| w.fixtures[f.index()].score.is_some();
    let fixtures = w.fixtures_of(edition);
    if !fixtures.iter().all(played) {
        return;
    }
    let last = fixtures.last().expect("a match was played");
    let stage = Stage::from_round(w.fixtures[last.index()].round).expect("a stage");
    draw::after(sim, edition, stage);
    call_up::release(&mut sim.world, edition);
    if stage == Stage::Final {
        close(&mut sim.world, edition);
    }
}

#[cfg(test)]
mod tests;
