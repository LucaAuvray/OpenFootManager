//! A division played in two stages: its groups first, then pools of their clubs by the places they finished at, each with a
//! table of its own. What the division decides is read in the first pool.

use ofm_world::{CompetitionKind, EditionId, Entry, Outcome, SeasonId, TeamId, World};

use crate::Simulation;
use crate::knockout::{competition, merit, profile_index};
use crate::league::league_ranking;
use crate::plan::{divisions, editions, leagues, plan_matches, tier_of};
use crate::rest::ensure_rest;

/// The pools of the season, in the order of its rules: none without a second stage.
pub(crate) fn pools(w: &World, season: SeasonId) -> Vec<EditionId> {
    editions(w, season, CompetitionKind::SecondStage)
}

/// Whether what the clubs of a league become is decided in pools, once it is over.
pub(crate) fn goes_on(w: &World, league: EditionId) -> bool {
    let profile = &w.rules.profiles[profile_index(w, league)];
    profile.stage_of(tier_of(w, league)).is_some()
}

/// Where the places of a division are counted: in each of its groups, or in the first pool.
pub(crate) fn tables(w: &World, season: SeasonId, tier: usize) -> Vec<EditionId> {
    let groups = divisions(w, season).swap_remove(tier);
    match goes_on(w, groups[0]) {
        true => pools(w, season)[..1].to_vec(),
        false => groups,
    }
}

/// Whether the first of this table wins something: a league, or the first pool of a division in two stages.
pub fn crowns(w: &World, edition: EditionId) -> bool {
    match competition(w, edition).kind {
        CompetitionKind::League => !goes_on(w, edition),
        CompetitionKind::SecondStage => {
            pools(w, w.editions[edition.index()].season).first() == Some(&edition)
        }
        _ => false,
    }
}

/// The points each club starts a pool with, the most first: none outside a second stage whose rules give some.
pub fn head_start(w: &World, pool: EditionId) -> Vec<(TeamId, i16)> {
    if competition(w, pool).kind != CompetitionKind::SecondStage {
        return Vec::new();
    }
    let stage = (w.rules.profiles[profile_index(w, pool)]
        .second_stage
        .as_ref())
    .expect("its rules");
    let entries = w.entries_of(pool).iter().map(|e| &w.entries[e.index()]);
    let mut start: Vec<(u16, TeamId, i16)> = entries
        .filter_map(|e| {
            let points = *stage.points.get(usize::from(e.seed) - 1)?;
            (points > 0).then_some((e.seed, e.team, points.into()))
        })
        .collect();
    start.sort_unstable();
    start
        .into_iter()
        .map(|(_, team, points)| (team, points))
        .collect()
}

/// The last table a team of the season is in: its pool, or else its league.
pub fn table_of(w: &World, season: SeasonId, team: TeamId) -> EditionId {
    let mut tables = pools(w, season).into_iter().chain(leagues(w, season));
    let own = |e: &EditionId| w.teams_in_edition(*e).any(|t| t == team);
    tables.find(own).expect("every club plays in a league")
}

/// Once every group of its division is over: who plays in each pool, and its matches. The seed of a club is its rank in the
/// whole division, by place then by what it did, which tells the points it starts with.
pub(crate) fn open(sim: &mut Simulation, league: EditionId) {
    let w = &sim.world;
    let season = w.editions[league.index()].season;
    let tier = tier_of(w, league);
    let groups = divisions(w, season).swap_remove(tier);
    let pools = pools(w, season);
    let over = |e: &EditionId| {
        let mut all = w.fixtures_of(*e).iter().rev();
        all.all(|f| w.fixtures[f.index()].score.is_some())
    };
    if !groups.iter().all(over) || !w.entries_of(pools[0]).is_empty() {
        return;
    }
    let profile = &w.rules.profiles[profile_index(w, league)];
    let stage = profile.stage_of(tier).expect("a second stage");
    let mut clubs = Vec::new();
    for (group, &e) in (1..).zip(&groups) {
        for (place, row) in (1..).zip(&league_ranking(w, e).rows) {
            let pool = stage.pool(group, place).expect("a seat for each place");
            clubs.push((place, merit(row), TeamId(row.team), pools[pool]));
        }
    }
    clubs.sort_unstable();
    let calendar = w.nations[w.season_nation(season).index()].calendar;
    let dates = (w.rules.calendars[usize::from(calendar)].division(tier)).stage(true);
    for (seed, (.., team, edition)) in (1..).zip(clubs) {
        sim.world.add_entry(Entry {
            team,
            edition,
            round: 1,
            seed,
            cards: 0,
        });
    }
    let mut matches = Vec::new();
    for (i, pool) in (0..).zip(pools) {
        plan_matches(sim, pool, &dates, 0x80 | i);
        matches.extend_from_slice(sim.world.fixtures_of(pool));
    }
    ensure_rest(sim, &matches);
}

/// Once every pool is over: the clubs of a group keep the place they had in it, with what their pool decided.
pub(crate) fn close_groups(sim: &mut Simulation, season: SeasonId, tier: usize) {
    let w = &sim.world;
    let all = pools(w, season);
    if all.iter().any(|e| w.outcomes_of(*e).is_empty()) {
        return;
    }
    let decided: Vec<&Outcome> = (all.iter().flat_map(|e| w.outcomes_of(*e)))
        .map(|o| &w.outcomes[o.index()])
        .collect();
    let mut outcomes = Vec::new();
    for edition in divisions(w, season).swap_remove(tier) {
        for (position, row) in (1..).zip(&league_ranking(w, edition).rows) {
            let team = TeamId(row.team);
            let own = decided.iter().find(|o| o.team == team);
            outcomes.push(Outcome {
                team,
                edition,
                position,
                reason: own.expect("each club plays in a pool").reason,
            });
        }
    }
    for outcome in outcomes {
        sim.world.add_outcome(outcome);
    }
}
