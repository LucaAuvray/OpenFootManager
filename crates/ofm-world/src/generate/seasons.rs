//! The invented history of a new world: the honours of the season before the first one.

use ofm_core::Rng;
use ofm_rules::cup_shape;

use super::{KIND_HISTORY, stream};
use crate::ids::*;
use crate::model::*;
use crate::world::World;

/// Adds the closed, synthetic season of `nation` starting in `year`: the top league's
/// standings and the cup's winner and finalist, drawn by reputation, so that the first supercup
/// and the first continental season have their participants. `tiers` holds the senior teams of each division, top first.
pub(crate) fn invent_previous_season(
    w: &mut World,
    seed: u64,
    nation: NationId,
    year: i32,
    tiers: &[Vec<TeamId>],
) -> SeasonId {
    let mut rng = stream(seed, KIND_HISTORY, nation.index());
    let n = &w.nations[nation.index()];
    let model = &w.rules.calendars[usize::from(n.calendar)];
    let (start, end) = (
        model.season_start.resolve(year),
        model.season_end.resolve(year),
    );
    let sizes: Vec<u32> = tiers.iter().map(|t| t.len() as u32).collect();
    let entry_rounds = &w.rules.profiles[usize::from(n.profile)].cup.entry_rounds;
    let cup_rounds = cup_shape(&sizes, entry_rounds).entry_round;
    // The first league of a nation is its top division.
    let competition = |kind| {
        w.competitions_of(nation)
            .iter()
            .copied()
            .find(|c| w.competitions[c.index()].kind == kind)
            .expect("the generator creates every competition of a nation")
    };
    let (league, cup) = (
        competition(CompetitionKind::League),
        competition(CompetitionKind::Cup),
    );
    let season = w.add_season(Season {
        nation: Some(nation),
        start,
        end,
        closed: true,
        international: false,
        synthetic: true,
    });

    let top = draw_by_reputation(w, &mut rng, &tiers[0], tiers[0].len());
    let edition = w.add_edition(Edition {
        competition: league,
        season,
    });
    for (position, team) in (1..).zip(top) {
        w.add_entry(Entry {
            team,
            edition,
            round: 1,
            seed: 1,
            cards: 0,
        });
        w.add_outcome(Outcome {
            team,
            edition,
            position,
            reason: Reason::Stay,
        });
    }

    let pool: Vec<TeamId> = tiers.iter().take(2).flatten().copied().collect();
    let finalists = draw_by_reputation(w, &mut rng, &pool, 2);
    let edition = w.add_edition(Edition {
        competition: cup,
        season,
    });
    for (position, team) in (1..).zip(finalists) {
        let division = usize::from(!tiers[0].contains(&team));
        w.add_entry(Entry {
            team,
            edition,
            round: cup_rounds[division],
            seed: division as u16 + 1,
            cards: 0,
        });
        let reason = if position == 1 {
            Reason::Won { fixture: None }
        } else {
            Reason::Eliminated {
                round: 0,
                fixture: None,
            }
        };
        w.add_outcome(Outcome {
            team,
            edition,
            position,
            reason,
        });
    }
    season
}

/// Draws up to `count` teams of `pool` without replacement. The odds grow with the square of the
/// reputation above the pool's lowest, so that the invented season looks like a played one; every
/// club stays in the draw.
fn draw_by_reputation(w: &World, rng: &mut Rng, pool: &[TeamId], count: usize) -> Vec<TeamId> {
    let reputation = |t: &TeamId| u32::from(w.clubs[w.teams[t.index()].club().index()].reputation);
    let lowest = pool.iter().map(reputation).min().unwrap_or(0);
    let weighted = (pool.iter())
        .map(|t| (*t, ((reputation(t) - lowest) / 10).pow(2) + 1))
        .collect();
    draw_weighted(rng, weighted, count)
}

/// Draws up to `count` teams without replacement, each with odds proportional to its weight.
pub(crate) fn draw_weighted(
    rng: &mut Rng,
    mut pool: Vec<(TeamId, u32)>,
    count: usize,
) -> Vec<TeamId> {
    let mut drawn = Vec::new();
    while drawn.len() < count && !pool.is_empty() {
        let mut ticket = rng.below(pool.iter().map(|&(_, weight)| weight).sum());
        let i = (pool.iter())
            .position(|&(_, weight)| match ticket.checked_sub(weight) {
                Some(rest) => {
                    ticket = rest;
                    false
                }
                None => true,
            })
            .expect("the ticket falls within the total weight");
        drawn.push(pool.remove(i).0);
    }
    drawn
}
