//! The invented history of a new world: the honours of the season before the first one.

use ofm_core::Rng;
use ofm_rules::cup_shape;

use super::{KIND_HISTORY, NationPlan, stream};
use crate::content::ClubContent;
use crate::ids::*;
use crate::model::*;
use crate::world::World;

/// The place its content gives to each club that has one; `tiers` as for `invent_previous_season`.
pub(crate) fn given(
    plan: &NationPlan,
    tiers: &[Vec<TeamId>],
    place: fn(&ClubContent) -> Option<u8>,
) -> Vec<(u8, TeamId)> {
    let divisions = plan.given.into_iter().flat_map(|g| &g.divisions);
    let clubs = (divisions.zip(tiers)).flat_map(|(d, teams)| d.given.iter().zip(teams));
    clubs
        .filter_map(|(c, team)| Some((place(c)?, *team)))
        .collect()
}

/// Adds the closed, synthetic season of a nation starting in `year`: the top league's
/// standings and the winner and finalist of each cup, drawn by reputation where its content does not give them, so that the
/// first supercup and the first continental season have their participants. `tiers` holds the senior teams of each
/// division, top first, the clubs given before the others.
pub(crate) fn invent_previous_season(
    w: &mut World,
    seed: u64,
    plan: &NationPlan,
    year: i32,
    tiers: &[Vec<TeamId>],
) -> SeasonId {
    let nation = plan.nation;
    let mut rng = stream(seed, KIND_HISTORY, nation.index());
    let n = &w.nations[nation.index()];
    let model = &w.rules.calendars[usize::from(n.calendar)];
    let (start, end) = (
        model.season_start.resolve(year),
        model.season_end.resolve(year),
    );
    let sizes: Vec<u32> = tiers.iter().map(|t| t.len() as u32).collect();
    let profile = &w.rules.profiles[usize::from(n.profile)];
    let cup_rounds = cup_shape(&sizes, &profile.cup).entry_round;
    let apart = profile.league_cup.as_ref().and_then(|cup| cup.division);
    let of_kind = |kind| -> Vec<CompetitionId> {
        let all = w.competitions_of(nation).iter().copied();
        all.filter(|c| w.competitions[c.index()].kind == kind)
            .collect()
    };
    // The first league of a nation is its top division, its first cup the national one.
    let league = of_kind(CompetitionKind::League)[0];
    let cups = of_kind(CompetitionKind::Cup);
    let season = w.add_season(Season {
        nation: Some(nation),
        start,
        end,
        closed: true,
        international: false,
        synthetic: true,
    });

    let top = draw_by_reputation(w, &mut rng, &tiers[0], tiers[0].len());
    let top = with_given(top, &given(plan, tiers, |c| c.last_season));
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

    let pool: Vec<TeamId> = (tiers.iter().take(2).flatten().copied())
        .filter(|t| w.parent_of(*t).is_none())
        .collect();
    let places: [fn(&ClubContent) -> Option<u8>; 2] = [|c| c.last_cup, |c| c.last_league_cup];
    for (i, (cup, place)) in cups.into_iter().zip(places).enumerate() {
        // the cup of a division is between its clubs
        let own = apart.filter(|_| i > 0);
        let own = own.and_then(|d| tiers.get(usize::from(d) - 1));
        let pool = own.unwrap_or(&pool);
        let finalists = draw_by_reputation(w, &mut rng, pool, 2);
        let finalists = with_given(finalists, &given(plan, tiers, place));
        let edition = w.add_edition(Edition {
            competition: cup,
            season,
        });
        for (position, team) in (1..).zip(finalists) {
            let division = tiers.iter().position(|t| t.contains(&team));
            let division = division.expect("a club of the nation");
            w.add_entry(Entry {
                team,
                edition,
                round: cup_rounds.get(division).copied().unwrap_or(1),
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
    }
    season
}

/// Puts teams at the places they are `given`, 1 for the first; the `drawn` ones have the others, in their order.
pub(crate) fn with_given(drawn: Vec<TeamId>, given: &[(u8, TeamId)]) -> Vec<TeamId> {
    let places = drawn.len();
    let mut others = drawn
        .into_iter()
        .filter(|t| given.iter().all(|g| g.1 != *t));
    let own = |place| given.iter().find(|g| usize::from(g.0) == place);
    (1..=places)
        .filter_map(|place| own(place).map(|g| g.1).or_else(|| others.next()))
        .collect()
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
