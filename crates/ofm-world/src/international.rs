//! The teams of the nations and the players they call up.

use std::cmp::Reverse;

use ofm_core::Date;
use serde::{Deserialize, Serialize};

use crate::ids::*;
use crate::matches::PlayerSeason;
use crate::model::*;
use crate::world::{IntegrityError, World, ensure};

/// A player with the team of his nation, from one day to another, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallUp {
    pub person: PersonId,
    pub team: TeamId,
    pub from: Date,
    pub until: Date,
}

impl World {
    /// The team of a nation; `None` in a world without international competitions.
    pub fn national_team(&self, nation: NationId) -> Option<TeamId> {
        *self.index.national_teams.get(nation.index())?
    }

    /// The seasons of the competitions between nations, one for each edition, oldest first.
    pub fn international_seasons(&self) -> &[SeasonId] {
        &self.index.international_seasons
    }

    /// His last call-up, if it is recent.
    pub fn call_up_of(&self, person: PersonId) -> Option<&CallUp> {
        let at = self.call_ups.binary_search_by_key(&person, |c| c.person);
        at.ok().map(|i| &self.call_ups[i])
    }

    /// The team of the nation he is with on `on`: he is not at his club.
    pub fn away_with(&self, person: PersonId, on: Date) -> Option<TeamId> {
        let c = self.call_up_of(person)?;
        (c.from <= on && on <= c.until).then_some(c.team)
    }

    /// What he did for clubs, oldest rows first.
    pub fn club_seasons_of(&self, person: PersonId) -> impl Iterator<Item = &PlayerSeason> {
        (self.player_seasons_of(person).iter())
            .map(|id| &self.player_seasons[id.index()])
            .filter(|r| self.teams[r.team.index()].nation().is_none())
    }

    /// His matches for his nation, and his goals in them.
    pub fn caps_of(&self, person: PersonId) -> (u16, u16) {
        (self.player_seasons_of(person).iter())
            .map(|id| &self.player_seasons[id.index()])
            .filter(|r| self.teams[r.team.index()].nation().is_some())
            .fold((0, 0), |(caps, goals), r| {
                (caps + r.matches, goals + r.goals)
            })
    }

    /// The stadiums of a nation, the biggest first.
    pub fn stadiums_in(&self, nation: NationId) -> Vec<StadiumId> {
        // shortcut: scans every stadium, once per round of a tournament
        let mut all: Vec<StadiumId> = (0..self.stadiums.len())
            .map(StadiumId::from_index)
            .filter(|s| self.nation_of_stadium(*s) == nation)
            .collect();
        all.sort_by_key(|s| (Reverse(self.stadiums[s.index()].capacity), *s));
        all
    }

    pub fn nation_of_stadium(&self, stadium: StadiumId) -> NationId {
        self.cities[self.stadiums[stadium.index()].city.index()].nation
    }

    /// Runs once persons and teams are checked.
    pub(crate) fn validate_international(&self) -> Result<(), IntegrityError> {
        for (i, c) in self.call_ups.iter().enumerate() {
            let table = "call_ups";
            let person = self.persons.get(c.person.index());
            ensure(person.is_some(), table, i, "joueur inconnu")?;
            let nation = self.teams.get(c.team.index()).and_then(Team::nation);
            ensure(
                nation.is_some() && nation == person.map(|p| p.nation),
                table,
                i,
                "équipe d'une autre nation",
            )?;
            ensure(c.from <= c.until, table, i, "fin avant le début")?;
            ensure(
                i == 0 || self.call_ups[i - 1].person < c.person,
                table,
                i,
                "convocations en désordre",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{from_bytes, to_bytes};
    use crate::world::tiny_world;

    fn called() -> (World, Date) {
        let mut w = tiny_world();
        w.teams.push(Team {
            owner: Owner::Nation(NationId(0)),
            kind: TeamKind::National,
        });
        let today = w.meta.today;
        w.call_ups.push(CallUp {
            person: PersonId(0),
            team: TeamId(w.teams.len() as u32 - 1),
            from: today,
            until: today.add_days(9),
        });
        w.rebuild_indexes();
        (w, today)
    }

    #[test]
    fn a_player_with_his_nation_is_in_its_squad_until_he_comes_back() {
        let (w, today) = called();
        assert_eq!(w.validate(), Ok(()));
        let team = w.national_team(NationId(0)).unwrap();
        assert_eq!(w.nation_of_team(team), NationId(0));
        assert_eq!(w.home_stadium(team), w.national_stadium(NationId(0)));
        let squad = |days| -> Vec<PersonId> { w.squad_at(team, today.add_days(days)).collect() };
        assert_eq!(squad(0), [PersonId(0)]);
        assert_eq!(squad(9), [PersonId(0)]);
        assert!(squad(10).is_empty() && squad(-1).is_empty());
        assert_eq!(w.away_with(PersonId(0), today), Some(team));
        assert_eq!(w.away_with(PersonId(0), today.add_days(10)), None);
        assert_eq!(w.away_with(PersonId(1), today), None);
        // the contracts of a club say nothing of it
        let club = w.senior_team(ClubId(0));
        assert!(w.squad_at(club, today).any(|p| p == PersonId(0)));
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
    }

    #[test]
    fn a_damaged_list_is_refused() {
        type Damage = fn(&mut World);
        let cases: [(Damage, &str); 4] = [
            (|w| w.call_ups[0].person = PersonId(99), "joueur inconnu"),
            (
                |w| w.call_ups[0].team = TeamId(0),
                "équipe d'une autre nation",
            ),
            (
                |w| w.call_ups[0].until = w.call_ups[0].from.add_days(-1),
                "fin avant le début",
            ),
            (
                |w| w.call_ups.push(w.call_ups[0]),
                "convocations en désordre",
            ),
        ];
        for (damage, problem) in cases {
            let (mut w, _) = called();
            damage(&mut w);
            let e = w.validate().unwrap_err();
            assert_eq!((e.table, e.problem), ("call_ups", problem));
        }
        let (mut w, _) = called();
        w.teams[0].kind = TeamKind::National;
        assert_eq!(w.validate().unwrap_err().table, "teams");
    }
}
