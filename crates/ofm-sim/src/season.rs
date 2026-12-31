//! Season end: the season's movements give the next season's divisions; the next season is
//! opened and planned.

use std::collections::BTreeMap;

use ofm_world::{CompetitionKind, EditionId, Reason, SeasonId, TeamId, World};

use crate::knockout::competition;
use crate::plan::{editions, leagues, plan_season};
use crate::{Due, Simulation};
use crate::{control, finance, generation, matchday};

/// The divisions of the season after `season`, top first, each sorted by id: a promoted team
/// goes up one division, a relegated one down one, the others stay; then each play-off sends its
/// winner to its upper division and every other entrant to the lower one. Deciders are already
/// folded into the league outcomes.
pub(crate) fn next_tiers(world: &World, season: SeasonId) -> Vec<Vec<TeamId>> {
    let leagues = leagues(world, season);
    let outcomes =
        |e: EditionId| (world.outcomes_of(e).iter()).map(move |o| &world.outcomes[o.index()]);
    let mut division = BTreeMap::new();
    for (d, &league) in leagues.iter().enumerate() {
        for o in outcomes(league) {
            let to = match o.reason {
                Reason::Stay | Reason::PlayoffSpot => d,
                Reason::Promoted { .. } => d - 1,
                Reason::Relegated { .. } => d + 1,
                Reason::Won { .. } | Reason::Eliminated { .. } => {
                    panic!("bilan de championnat inattendu : {:?}", o.reason)
                }
            };
            division.insert(o.team, to);
        }
    }
    for playoff in editions(world, season, CompetitionKind::Playoff) {
        let upper = usize::from(competition(world, playoff).tier) - 1; // index of the upper division
        for o in outcomes(playoff) {
            let won = matches!(o.reason, Reason::Won { .. });
            division.insert(o.team, if won { upper } else { upper + 1 });
        }
    }
    let mut tiers = vec![Vec::new(); leagues.len()];
    for (team, d) in division {
        tiers[d].push(team); // in id order
    }
    for (d, (teams, &league)) in tiers.iter().zip(&leagues).enumerate() {
        assert_eq!(
            teams.len(),
            world.entries_of(league).len(),
            "division {} : la taille change d'une saison à l'autre",
            d + 1
        );
    }
    tiers
}

/// Spec §5.8: every edition of the season must be over; the next season is opened with the
/// divisions of `next_tiers`, planned and put on the agenda; then the season is closed.
pub(crate) fn close_season(sim: &mut Simulation, season: SeasonId) {
    let w = &sim.world;
    for &e in w.editions_of_season(season) {
        let (outcomes, entries) = (w.outcomes_of(e).len(), w.entries_of(e).len());
        assert_eq!(
            outcomes,
            entries,
            "{} : {outcomes} bilans pour {entries} participations en fin de saison",
            w.names.get(competition(w, e).name)
        );
    }
    let tiers = next_tiers(w, season);
    let s = &w.seasons[season.index()];
    let (nation, year) = (w.season_nation(season), s.start.ymd().0);
    if !sim.drawn_scores {
        finance::close(&mut sim.world, season);
    }
    let next = sim
        .world
        .open_season(nation, year + 1, &tiers, Some(season));
    if !sim.drawn_scores {
        control::review(&mut sim.world, season, next);
        generation::turn_over(sim, season, next);
    }
    plan_season(sim, next, None);
    sim.agenda
        .push(sim.world.seasons[next.index()].end, Due::SeasonEnd(next));
    matchday::archive(&mut sim.world, season);
    sim.world.seasons[season.index()].closed = true;
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ofm_world::generate::PERSONS_PER_CLUB;
    use ofm_world::{CompetitionKind, GenParams, NationId, Reason, TeamId, TeamKind, WorldSize};

    use crate::knockout::competition;
    use crate::plan::editions;
    use crate::test_support::*;
    use crate::{Simulation, new_game};

    #[test]
    fn season_rolls_over_with_movements_applied() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let first = sim
            .world()
            .season_at(NationId(0), sim.world().meta.today)
            .unwrap();
        assert!(!sim.world().seasons[first.index()].closed); // not the invented history
        sim.advance_seasons(1);
        let w = sim.world();
        assert!(w.seasons[first.index()].closed);
        let next = *w.seasons_of(NationId(0)).last().unwrap();
        let tiers_before = leagues_of(w, first);
        let tiers_after = leagues_of(w, next);
        for (a, b) in tiers_before.iter().zip(&tiers_after) {
            assert_eq!(w.entries_of(*a).len(), w.entries_of(*b).len());
        }
        let after_top: BTreeSet<TeamId> = w.teams_in_edition(tiers_after[0]).collect();
        for o in w
            .outcomes_of(tiers_before[1])
            .iter()
            .map(|o| &w.outcomes[o.index()])
        {
            if matches!(o.reason, Reason::Promoted { .. }) {
                assert!(after_top.contains(&o.team));
            }
        }
        for o in w
            .outcomes_of(tiers_before[0])
            .iter()
            .map(|o| &w.outcomes[o.index()])
        {
            if matches!(o.reason, Reason::Relegated { .. }) {
                assert!(!after_top.contains(&o.team));
            }
        }
        // swapping a play-off winner and loser keeps the division sizes: only this catches it
        for playoff in editions(w, first, CompetitionKind::Playoff) {
            let tier = usize::from(competition(w, playoff).tier); // 1-based, the upper division
            let upper: BTreeSet<TeamId> = w.teams_in_edition(tiers_after[tier - 1]).collect();
            let lower: BTreeSet<TeamId> = w.teams_in_edition(tiers_after[tier]).collect();
            for o in w
                .outcomes_of(playoff)
                .iter()
                .map(|o| &w.outcomes[o.index()])
            {
                let (won, home) = match o.reason {
                    Reason::Won { .. } => (true, &upper),
                    _ => (false, &lower),
                };
                assert!(home.contains(&o.team), "play-off {tier}, won = {won}");
            }
        }
        assert!(!w.fixtures_of(tiers_after[0]).is_empty());
        assert_eq!(w.validate(), Ok(()));
        // the next season's end is derived from the tables, like the rest of the agenda
        assert_eq!(Simulation::new(w.clone()).agenda, sim.agenda);
    }

    #[test]
    fn league_at_tracks_a_promoted_club() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let first = sim
            .world()
            .season_at(NationId(0), sim.world().meta.today)
            .unwrap();
        sim.advance_seasons(1);
        let w = sim.world();
        let (old, new) = (
            leagues_of(w, first),
            leagues_of(w, *w.seasons_of(NationId(0)).last().unwrap()),
        );
        let promoted = w
            .outcomes_of(old[1])
            .iter()
            .map(|o| &w.outcomes[o.index()])
            .find(|o| matches!(o.reason, Reason::Promoted { .. }))
            .unwrap()
            .team;
        let s_old = &w.seasons[first.index()];
        assert_eq!(w.league_at(promoted, s_old.end), Some(old[1]));
        assert_eq!(w.league_at(promoted, s_old.end.add_days(1)), Some(new[0]));
    }

    #[test]
    fn two_seasons_complete_and_squads_never_lapse() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_seasons(2);
        let w = sim.world();
        assert_eq!(w.validate(), Ok(()));
        for (i, t) in w.teams.iter().enumerate() {
            if t.kind == TeamKind::Senior {
                assert!(w.squad_at(TeamId::from_index(i), w.meta.today).count() >= 11);
            }
        }
    }

    #[test]
    fn tiny_nations_complete_a_season() {
        for clubs in [1, 15, 24] {
            let params = GenParams {
                clubs,
                persons: clubs * PERSONS_PER_CLUB,
                ..GenParams::preset(WorldSize::Demo)
            };
            let mut sim = new_game(&params, rules(), 7).unwrap();
            sim.advance_seasons(1);
            assert_eq!(sim.world().validate(), Ok(()), "{clubs} clubs");
        }
    }
}
