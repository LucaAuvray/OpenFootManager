//! Continental competitions: opening, draws, league phase, bracket, coefficients.

mod coefficient;
mod knockout;
mod league;
mod open;
mod prizes;
mod qualifying;

use std::collections::BTreeSet;

use ofm_core::{Date, Rng};
use ofm_rules::{
    Confederation, ContinentalCompetition, Path, Stage, bracket_size, knockout_stages, next_entry,
};
use ofm_world::{CompetitionKind, EditionId, EntryId, Fixture, FixtureId, Reason, TeamId, World};

pub use coefficient::{
    SeasonPoints, club_coefficient, nation_coefficient, nation_ranking, nation_season_value,
    nation_values, season_points,
};
pub use league::league_phase_ranking;
pub(crate) use open::open;
pub use open::qualifying_season;

use crate::knockout::{competition, create_match, other, tie_winner};
use crate::rest::ensure_rest;
use crate::{Due, Simulation};

/// The rules of a world that holds continental competitions.
fn confederation(w: &World) -> &Confederation {
    (w.rules.continental.as_ref()).expect("a continental season comes with its rules")
}

/// Whether the edition is one of the ranked competitions, not the supercup nor a national one.
pub(crate) fn is_competition(w: &World, edition: EditionId) -> bool {
    competition(w, edition).kind == CompetitionKind::Continental
}

/// The teams entered in the competitions of the continental season that starts in `year`.
pub(crate) fn entered(w: &World, year: i32) -> BTreeSet<TeamId> {
    let seasons = w.continental_seasons().iter();
    (seasons.filter(|s| w.seasons[s.index()].start.ymd().0 == year))
        .flat_map(|&s| w.editions_of_season(s))
        .filter(|e| is_competition(w, **e))
        .flat_map(|&e| w.teams_in_edition(e))
        .collect()
}

/// The rules of the competition of an edition (`is_competition`).
fn rules_of(w: &World, edition: EditionId) -> &ContinentalCompetition {
    &confederation(w).competitions[usize::from(competition(w, edition).tier) - 1]
}

/// The year the season of the edition starts.
fn year_of(w: &World, edition: EditionId) -> i32 {
    let season = w.editions[edition.index()].season;
    w.seasons[season.index()].start.ymd().0
}

/// Continental dues of a world, derived from its tables: the next opening and the draws whose
/// clubs are known.
pub(crate) fn pending(w: &World) -> Vec<(Date, Due)> {
    let Some(conf) = &w.rules.continental else {
        return Vec::new();
    };
    // The generator invents a first season, so that there is always a last one.
    let Some(last) = w.continental_seasons().last() else {
        return Vec::new();
    };
    let next = w.seasons[last.index()].start.ymd().0 + 1;
    let opening = conf.open.resolve(next).max(w.meta.today);
    let mut due = vec![(opening, Due::ContinentalOpen(next))];
    due.extend((draws(w).into_iter()).map(|(on, e, stage)| (on, Due::Draw(e, stage.round()))));
    due
}

/// Draws to come whose clubs are all known, with their day: the day after the last match of the
/// rounds that feed them, today at the opening of the season.
fn draws(w: &World) -> Vec<(Date, EditionId, Stage)> {
    let mut due = Vec::new();
    let open = (w.continental_seasons().last()).filter(|s| !w.seasons[s.index()].closed);
    let editions = open.map_or(&[][..], |&s| w.editions_of_season(s));
    for &e in editions.iter().filter(|&&e| is_competition(w, e)) {
        for stage in stages(w, e) {
            if !has_draw(w, e, stage) || last_day(w, e, stage).is_some() {
                continue;
            }
            let fed: Option<Vec<Option<Date>>> = (feeders(w, e, stage).into_iter())
                .map(|(e, s)| over(w, e, s))
                .collect();
            if let Some(days) = fed {
                let after = days.into_iter().flatten().max().map(|day| day.add_days(1));
                due.push((
                    after.map_or(w.meta.today, |d| d.max(w.meta.today)),
                    e,
                    stage,
                ));
            }
        }
    }
    due
}

/// Rounds the edition may play, in order; the size of its league phase gives the bracket.
fn stages(w: &World, edition: EditionId) -> Vec<Stage> {
    let plan = w.continental_edition(edition).expect("a planned edition");
    (rules_of(w, edition).stages.iter())
        .map(|s| s.stage)
        .filter(|&s| s <= Stage::League)
        .chain(knockout_stages(bracket_size(u32::from(plan.size))))
        .collect()
}

/// Whether a round of the edition has matches: a qualifying round may be empty.
fn has_draw(w: &World, edition: EditionId, stage: Stage) -> bool {
    let plan = w.continental_edition(edition).expect("a planned edition");
    !stage.is_qualifying() || plan.stages.iter().any(|s| s.stage == stage && s.ties > 0)
}

/// The matches of a round, in creation order; none before its draw.
pub(crate) fn matches_of(
    w: &World,
    edition: EditionId,
    stage: Stage,
) -> impl Iterator<Item = &Fixture> {
    (w.fixtures_of(edition).iter())
        .map(|f| &w.fixtures[f.index()])
        .filter(move |f| f.round == stage.round())
}

/// The legs of each tie of a round, in creation order: every first leg, then every return.
pub(crate) fn legs_of(w: &World, edition: EditionId, stage: Stage) -> Vec<Vec<FixtureId>> {
    let ids: Vec<FixtureId> = (w.fixtures_of(edition).iter().copied())
        .filter(|f| w.fixtures[f.index()].round == stage.round())
        .collect();
    let ties = matches_of(w, edition, stage).filter(|f| f.leg == 1).count();
    (0..ties)
        .map(|i| ids.iter().skip(i).step_by(ties).copied().collect())
        .collect()
}

/// The loser of each tie of a round that has been played, with its last match.
pub(crate) fn losers(w: &World, edition: EditionId, stage: Stage) -> Vec<(TeamId, FixtureId)> {
    (legs_of(w, edition, stage).into_iter())
        .map(|legs| {
            let last = *legs.last().expect("a tie has legs");
            let winner = tie_winner(w, &legs);
            (other(&w.fixtures[last.index()], winner), last)
        })
        .collect()
}

pub(crate) fn shuffle<T>(items: &mut [T], rng: &mut Rng) {
    for i in (1..items.len()).rev() {
        items.swap(i, rng.below(i as u32 + 1) as usize);
    }
}

/// The last day of the matches of a round; `None` before its draw.
fn last_day(w: &World, edition: EditionId, stage: Stage) -> Option<Date> {
    matches_of(w, edition, stage).map(|f| f.date).max()
}

/// The rounds whose clubs enter this one: the previous round of the edition, and those of other
/// competitions whose losers drop here.
fn feeders(w: &World, edition: EditionId, stage: Stage) -> Vec<(EditionId, Stage)> {
    let mut from: Vec<(EditionId, Stage)> = (stages(w, edition).into_iter())
        .rfind(|&s| s < stage)
        .map(|s| (edition, s))
        .into_iter()
        .collect();
    let conf = confederation(w);
    let key = &rules_of(w, edition).key;
    let lines = (conf.access.iter()).filter(|l| &l.competition == key && l.stage == stage);
    let season = w.editions[edition.index()].season;
    for source in lines.filter_map(|l| l.losers.as_ref()) {
        let held = (w.editions_of_season(season).iter().copied())
            .find(|&e| is_competition(w, e) && rules_of(w, e).key == source.competition);
        from.extend(held.map(|e| (e, source.stage)));
    }
    from
}

/// Whether a round is over, and then the day of its last match, or of the last match before it
/// when it has none (`Some(None)` when nothing was played at all).
fn over(w: &World, edition: EditionId, stage: Stage) -> Option<Option<Date>> {
    if has_draw(w, edition, stage) {
        let day = last_day(w, edition, stage)?;
        return played(w, edition, stage).then_some(Some(day));
    }
    let before: Option<Vec<Option<Date>>> = (feeders(w, edition, stage).into_iter())
        .map(|(e, s)| over(w, e, s))
        .collect();
    before.map(|days| days.into_iter().flatten().max())
}

/// Whether every match of a round that has been drawn is played.
fn played(w: &World, edition: EditionId, stage: Stage) -> bool {
    matches_of(w, edition, stage).all(|f| f.score.is_some())
}

/// The path of an entry at a qualifying round it has reached; `None` in the league phase and
/// after.
fn path_at(w: &World, entry: EntryId, stage: Stage) -> Option<Path> {
    let row = &w.entries[entry.index()];
    let c = rules_of(w, row.edition);
    let mut at = Stage::from_round(row.round).expect("a continental round is a stage");
    let mut path = w.qualification_of(entry).expect("qualified").path?;
    while at < stage {
        (at, path) = next_entry(c, at, path)?;
    }
    Some(path)
}

/// The qualifying rounds an entry went through without playing: those with no tie, and those
/// whose draw left it out.
pub fn exempt_rounds(w: &World, entry: EntryId) -> Vec<Stage> {
    let row = &w.entries[entry.index()];
    let plan = w
        .continental_edition(row.edition)
        .expect("a planned edition");
    let own = |f: &Fixture| f.home == row.team || f.away == row.team;
    (Stage::ALL.into_iter())
        .filter(|s| s.is_qualifying() && s.round() >= row.round)
        .filter_map(|s| {
            let path = path_at(w, entry, s)?;
            (plan.stages.iter()).find(|c| (c.stage, c.path) == (s, path))
        })
        .take_while(|c| {
            let mut matches = matches_of(w, row.edition, c.stage).peekable();
            c.ties == 0 || matches.peek().is_some() && !matches.any(own)
        })
        .map(|c| c.stage)
        .collect()
}

/// Clubs still in at `stage`, with their path if it is a qualifying round.
fn alive(w: &World, edition: EditionId, stage: Stage) -> Vec<(TeamId, Option<Path>)> {
    let out: BTreeSet<TeamId> = (w.outcomes_of(edition).iter())
        .map(|o| w.outcomes[o.index()].team)
        .collect();
    (w.entries_of(edition).iter())
        .map(|&e| (e, &w.entries[e.index()]))
        .filter(|(_, row)| row.round <= stage.round() && !out.contains(&row.team))
        .map(|(e, row)| (row.team, path_at(w, e, stage)))
        .collect()
}

/// Draws a round of a continental edition.
pub(crate) fn draw(sim: &mut Simulation, edition: EditionId, stage: Stage) {
    match stage {
        Stage::League => league::draw(sim, edition),
        _ if stage.is_qualifying() => qualifying::draw(sim, edition, stage),
        _ => knockout::draw(sim, edition, stage),
    }
}

/// Creates the matches of a leg, `pairs[i]` on `days[i]`; two clubs of one city do not host on
/// the same day when a swap avoids it.
fn add_matches(
    sim: &mut Simulation,
    edition: EditionId,
    round: (u8, u8),
    pairs: &[(TeamId, TeamId)],
    mut days: Vec<Date>,
) {
    let w = &sim.world;
    let city = |i: usize| w.city_of_team(pairs[i].0);
    let clash = |days: &[Date], i: usize| {
        (0..days.len()).any(|j| j != i && days[j] == days[i] && city(j) == city(i))
    };
    for i in 0..days.len() {
        if !clash(&days, i) {
            continue;
        }
        for j in 0..days.len() {
            days.swap(i, j);
            if !clash(&days, i) && !clash(&days, j) {
                break;
            }
            days.swap(i, j);
        }
    }
    let created: Vec<FixtureId> = (pairs.iter().zip(days))
        .map(|(&pair, day)| {
            let venue = sim.world.home_stadium(pair.0);
            create_match(sim, edition, round, day, pair, venue)
        })
        .collect();
    ensure_rest(sim, &created);
}

/// After a day of matches of `edition`: settles the round just over, if any.
pub(crate) fn progress(sim: &mut Simulation, edition: EditionId) {
    if !is_competition(&sim.world, edition) {
        return;
    }
    let w = &sim.world;
    // The round of the last match created is the one being played.
    let last = w.fixtures_of(edition).last().expect("a match was played");
    let stage = Stage::from_round(w.fixtures[last.index()].round).expect("a stage");
    if !played(w, edition, stage) {
        return;
    }
    match stage {
        Stage::League => league::settle(sim, edition),
        _ if stage.is_qualifying() => qualifying::settle(sim, edition, stage),
        _ => knockout::settle(sim, edition, stage),
    }
    if !sim.drawn_scores {
        prizes::pay(&mut sim.world, edition, stage);
    }
}

/// Puts the draws whose clubs are now known on the agenda.
pub(crate) fn schedule_draws(sim: &mut Simulation) {
    for (on, edition, stage) in draws(&sim.world) {
        sim.agenda.push(on, Due::Draw(edition, stage.round()));
    }
}

/// Editions of the ranked competitions of the last continental season, by tier.
#[cfg(test)]
fn competitions(w: &World) -> Vec<EditionId> {
    let season = *w.continental_seasons().last().unwrap();
    (w.editions_of_season(season).iter().copied())
        .filter(|&e| is_competition(w, e))
        .collect()
}

/// The winner of an edition, once known.
fn winner(w: &World, edition: EditionId) -> Option<TeamId> {
    (w.outcomes_of(edition).iter())
        .map(|o| &w.outcomes[o.index()])
        .find(|o| matches!(o.reason, Reason::Won { .. }))
        .map(|o| o.team)
}
