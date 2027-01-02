//! The teams of the nations of a new world and their competitions.

use crate::ids::*;
use crate::model::*;
use crate::world::World;

/// Adds a team for each nation in play, after those of the clubs, the competitions between them and the friendlies.
/// Does nothing without their rules, or in a world too small for them.
pub(crate) fn add(w: &mut World) {
    let Some(rules) = &w.rules.international else {
        return;
    };
    let nations: Vec<NationId> = w.nations_in_play().collect();
    if nations.len() < usize::from(rules.min_nations) {
        return;
    }
    w.teams.extend(nations.into_iter().map(|n| Team {
        owner: Owner::Nation(n),
        kind: TeamKind::National,
    }));
    let held =
        (rules.competitions.iter()).map(|c| (&c.name, CompetitionKind::International, c.order));
    let friendlies = (&rules.friendlies, CompetitionKind::Friendly, 0);
    for (name, kind, tier) in held.chain([friendlies]) {
        w.competitions.push(Competition {
            name: w.names.intern(name),
            nation: None,
            kind,
            tier,
            stadium: None,
        });
    }
    w.rebuild_indexes();
}

#[cfg(test)]
mod tests {
    use super::super::{GenParams, WorldSize, generate, small_params};
    use crate::ids::*;
    use crate::model::*;
    use crate::world::test_rules;

    #[test]
    fn a_nation_has_a_team_once_there_are_enough_of_them() {
        let w = generate(&small_params(), &test_rules(), 5);
        assert_eq!(w.validate(), Ok(()));
        for n in (0..8).map(NationId) {
            let team = w.national_team(n).unwrap();
            assert_eq!(w.teams[team.index()].nation(), Some(n));
            assert!(team.index() >= 2 * w.clubs.len());
        }
        let kinds = |kind| w.competitions.iter().filter(|c| c.kind == kind).count();
        assert_eq!(kinds(CompetitionKind::International), 3);
        assert_eq!(kinds(CompetitionKind::Friendly), 1);
        // they are not competitions of clubs
        assert!(
            (w.continental_competitions().iter())
                .all(|c| w.competitions[c.index()].kind.is_continental())
        );

        let alone = generate(&GenParams::preset(WorldSize::Demo), &test_rules(), 5);
        assert_eq!(alone.national_team(NationId(0)), None);
        assert_eq!(alone.teams.len(), 2 * alone.clubs.len());
    }
}
