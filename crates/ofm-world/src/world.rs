use std::fmt;

use ofm_core::{Date, GroupIndex};
use serde::{Deserialize, Serialize};

use crate::ids::*;
use crate::model::*;
use crate::names::Names;

const MAX_REPUTATION: u16 = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    pub seed: u64,
    pub today: Date,
}

/// The canonical world: one table per entity, indexed by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub meta: Meta,
    pub names: Names,
    pub nations: Vec<Nation>,
    pub cities: Vec<City>,
    pub stadiums: Vec<Stadium>,
    pub clubs: Vec<Club>,
    pub teams: Vec<Team>,
    pub competitions: Vec<Competition>,
    pub persons: Vec<Person>,
    pub contracts: Vec<Contract>,
    index: Indexes,
}

/// Derived from the tables, rebuilt on load, never saved.
#[derive(Clone, Debug, Default, PartialEq)]
struct Indexes {
    teams_by_club: GroupIndex<TeamId>,
    teams_by_league: GroupIndex<TeamId>,
    contracts_by_team: GroupIndex<ContractId>,
    contracts_by_person: GroupIndex<ContractId>,
}

impl World {
    /// Panics on an out-of-range reference: run `validate()` first on untrusted data.
    pub fn rebuild_indexes(&mut self) {
        let teams = self.teams.iter().enumerate();
        let contracts = self.contracts.iter().enumerate();
        self.index = Indexes {
            teams_by_club: GroupIndex::build(
                self.clubs.len(),
                teams
                    .clone()
                    .map(|(i, t)| (t.club.index(), TeamId::from_index(i))),
            ),
            teams_by_league: GroupIndex::build(
                self.competitions.len(),
                teams.filter_map(|(i, t)| Some((t.league?.index(), TeamId::from_index(i)))),
            ),
            contracts_by_team: GroupIndex::build(
                self.teams.len(),
                contracts
                    .clone()
                    .map(|(i, c)| (c.team.index(), ContractId::from_index(i))),
            ),
            contracts_by_person: GroupIndex::build(
                self.persons.len(),
                contracts.map(|(i, c)| (c.person.index(), ContractId::from_index(i))),
            ),
        };
    }

    pub fn teams_of_club(&self, club: ClubId) -> &[TeamId] {
        self.index.teams_by_club.get(club.index())
    }

    pub fn teams_in_league(&self, league: CompetitionId) -> &[TeamId] {
        self.index.teams_by_league.get(league.index())
    }

    pub fn contracts_of_team(&self, team: TeamId) -> &[ContractId] {
        self.index.contracts_by_team.get(team.index())
    }

    pub fn contracts_of_person(&self, person: PersonId) -> &[ContractId] {
        self.index.contracts_by_person.get(person.index())
    }

    /// Contracts running on `on`, by increasing id. Reads only this person's contracts.
    pub fn contracts_at(
        &self,
        person: PersonId,
        on: Date,
    ) -> impl Iterator<Item = ContractId> + '_ {
        self.contracts_of_person(person)
            .iter()
            .copied()
            .filter(move |c| self.contract_runs(*c, on))
    }

    pub fn squad_at(&self, team: TeamId, on: Date) -> impl Iterator<Item = PersonId> + '_ {
        self.contracts_of_team(team)
            .iter()
            .filter(move |c| self.contract_runs(**c, on))
            .map(|c| self.contracts[c.index()].person)
    }

    fn contract_runs(&self, id: ContractId, on: Date) -> bool {
        let c = &self.contracts[id.index()];
        c.start <= on && on <= c.end
    }

    pub fn approx_heap_bytes(&self) -> usize {
        fn table<T>(v: &Vec<T>) -> usize {
            v.capacity() * size_of::<T>()
        }
        let i = &self.index;
        table(&self.nations)
            + table(&self.cities)
            + table(&self.stadiums)
            + table(&self.clubs)
            + table(&self.teams)
            + table(&self.competitions)
            + table(&self.persons)
            + table(&self.contracts)
            + self.names.heap_bytes()
            + i.teams_by_club.heap_bytes()
            + i.teams_by_league.heap_bytes()
            + i.contracts_by_team.heap_bytes()
            + i.contracts_by_person.heap_bytes()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct IntegrityError {
    pub table: &'static str,
    pub row: usize,
    pub problem: &'static str,
}

impl fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "table {}, ligne {} : {}",
            self.table, self.row, self.problem
        )
    }
}

impl std::error::Error for IntegrityError {}

fn ensure(
    ok: bool,
    table: &'static str,
    row: usize,
    problem: &'static str,
) -> Result<(), IntegrityError> {
    if ok {
        Ok(())
    } else {
        Err(IntegrityError {
            table,
            row,
            problem,
        })
    }
}

impl World {
    /// Returns the first inconsistency found. Run it on any data that does not come from the generator.
    pub fn validate(&self) -> Result<(), IntegrityError> {
        let tables = [
            ("names", self.names.len()),
            ("nations", self.nations.len()),
            ("cities", self.cities.len()),
            ("stadiums", self.stadiums.len()),
            ("clubs", self.clubs.len()),
            ("teams", self.teams.len()),
            ("competitions", self.competitions.len()),
            ("persons", self.persons.len()),
            ("contracts", self.contracts.len()),
        ];
        for (table, len) in tables {
            ensure(len <= u32::MAX as usize, table, len, "table trop grande")?;
        }
        let name = |id: NameId| id.index() < self.names.len();

        for (i, n) in self.nations.iter().enumerate() {
            ensure(name(n.name), "nations", i, "nom inconnu")?;
        }
        for (i, c) in self.cities.iter().enumerate() {
            ensure(name(c.name), "cities", i, "nom inconnu")?;
            ensure(
                c.nation.index() < self.nations.len(),
                "cities",
                i,
                "nation inconnue",
            )?;
        }
        for (i, s) in self.stadiums.iter().enumerate() {
            ensure(name(s.name), "stadiums", i, "nom inconnu")?;
            ensure(
                s.city.index() < self.cities.len(),
                "stadiums",
                i,
                "ville inconnue",
            )?;
        }
        for (i, c) in self.clubs.iter().enumerate() {
            ensure(name(c.name), "clubs", i, "nom inconnu")?;
            ensure(
                c.city.index() < self.cities.len(),
                "clubs",
                i,
                "ville inconnue",
            )?;
            ensure(
                c.stadium.index() < self.stadiums.len(),
                "clubs",
                i,
                "stade inconnu",
            )?;
            ensure(
                c.reputation <= MAX_REPUTATION,
                "clubs",
                i,
                "réputation hors bornes",
            )?;
        }
        for (i, t) in self.teams.iter().enumerate() {
            ensure(
                t.club.index() < self.clubs.len(),
                "teams",
                i,
                "club inconnu",
            )?;
            let league_ok = t.league.is_none_or(|l| l.index() < self.competitions.len());
            ensure(league_ok, "teams", i, "compétition inconnue")?;
        }
        for (i, c) in self.competitions.iter().enumerate() {
            ensure(name(c.name), "competitions", i, "nom inconnu")?;
            ensure(
                c.nation.index() < self.nations.len(),
                "competitions",
                i,
                "nation inconnue",
            )?;
        }
        for (i, p) in self.persons.iter().enumerate() {
            ensure(
                name(p.first_name) && name(p.last_name),
                "persons",
                i,
                "nom inconnu",
            )?;
            ensure(
                p.nation.index() < self.nations.len(),
                "persons",
                i,
                "nation inconnue",
            )?;
            ensure(
                p.reputation <= MAX_REPUTATION,
                "persons",
                i,
                "réputation hors bornes",
            )?;
            if p.role == Role::Player {
                let in_scale = |v: &u8| (1..=20).contains(v);
                ensure(
                    p.attrs.iter().all(in_scale),
                    "persons",
                    i,
                    "attribut hors de 1..=20",
                )?;
                ensure(
                    in_scale(&p.potential),
                    "persons",
                    i,
                    "potentiel hors de 1..=20",
                )?;
                ensure(
                    p.positions.iter().all(|&f| f <= 20),
                    "persons",
                    i,
                    "familiarité > 20",
                )?;
                ensure(
                    p.positions.iter().any(|&f| f > 0),
                    "persons",
                    i,
                    "aucun poste",
                )?;
            }
        }
        for (i, c) in self.contracts.iter().enumerate() {
            ensure(
                c.person.index() < self.persons.len(),
                "contracts",
                i,
                "personne inconnue",
            )?;
            ensure(
                c.team.index() < self.teams.len(),
                "contracts",
                i,
                "équipe inconnue",
            )?;
            ensure(c.start <= c.end, "contracts", i, "fin avant le début")?;
        }
        Ok(())
    }
}

/// Test helper: the smallest valid world, with one player under contract and one journalist.
#[cfg(test)]
pub(crate) fn tiny_world() -> World {
    let mut names = Names::default();
    let start = Date::from_ymd(2026, 7, 1).unwrap();
    let mut player = sample_player();
    player.first_name = names.intern("Aldo");
    player.last_name = names.intern("Vrenn");
    player.positions[Position::Striker as usize] = 20;
    let journalist = Person {
        first_name: names.intern("Mira"),
        role: Role::Journalist,
        foot: Foot::Right,
        height_cm: 0,
        weight_kg: 0,
        attrs: [0; Attr::COUNT],
        positions: [0; Position::COUNT],
        potential: 0,
        ..player.clone()
    };
    let nation = names.intern("Vellaria");
    let city = names.intern("Orsk");
    let stadium = names.intern("Orsk Arena");
    let club = names.intern("Orsk FC");
    let league = names.intern("Vellaria Ligue 1");
    let mut w = World {
        meta: Meta {
            seed: 1,
            today: start,
        },
        names,
        nations: vec![Nation {
            name: nation,
            code: *b"VEL",
            name_style: 0,
        }],
        cities: vec![City {
            name: city,
            nation: NationId(0),
            population: 50_000,
        }],
        stadiums: vec![Stadium {
            name: stadium,
            city: CityId(0),
            capacity: 20_000,
        }],
        clubs: vec![Club {
            name: club,
            city: CityId(0),
            stadium: StadiumId(0),
            reputation: 5_000,
            colors: [[200, 0, 0], [255, 255, 255]],
        }],
        teams: vec![Team {
            club: ClubId(0),
            kind: TeamKind::Senior,
            league: Some(CompetitionId(0)),
        }],
        competitions: vec![Competition {
            name: league,
            nation: NationId(0),
            kind: CompetitionKind::League,
            tier: 1,
        }],
        persons: vec![player, journalist],
        contracts: vec![Contract {
            person: PersonId(0),
            team: TeamId(0),
            start,
            end: Date::from_ymd(2028, 6, 30).unwrap(),
            weekly_wage: 5_000,
        }],
        index: Indexes::default(),
    };
    w.rebuild_indexes();
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_world_is_valid() {
        assert_eq!(tiny_world().validate(), Ok(()));
    }

    #[test]
    fn detects_dangling_reference() {
        let mut w = tiny_world();
        w.contracts[0].team = TeamId(9);
        let e = w.validate().unwrap_err();
        assert_eq!((e.table, e.row), ("contracts", 0));
    }

    #[test]
    fn detects_contract_ending_before_start() {
        let mut w = tiny_world();
        w.contracts[0].end = w.contracts[0].start.add_days(-1);
        assert_eq!(w.validate().unwrap_err().table, "contracts");
    }

    #[test]
    fn detects_player_attribute_out_of_range() {
        for bad in [0, 21] {
            let mut w = tiny_world();
            w.persons[0].attrs[0] = bad;
            let e = w.validate().unwrap_err();
            assert_eq!((e.table, e.row), ("persons", 0));
        }
    }

    #[test]
    fn ignores_player_data_of_other_roles() {
        let w = tiny_world();
        assert_eq!(w.persons[1].role, Role::Journalist);
        assert_eq!(w.persons[1].attrs, [0; Attr::COUNT]);
        assert_eq!(w.validate(), Ok(()));
    }

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn indexes_follow_tables() {
        let w = tiny_world();
        assert_eq!(w.teams_of_club(ClubId(0)), &[TeamId(0)]);
        assert_eq!(w.teams_in_league(CompetitionId(0)), &[TeamId(0)]);
        assert_eq!(w.contracts_of_team(TeamId(0)), &[ContractId(0)]);
        assert_eq!(w.contracts_of_person(PersonId(0)), &[ContractId(0)]);
        assert_eq!(w.contracts_of_person(PersonId(1)), &[] as &[ContractId]);
    }

    #[test]
    fn answers_where_did_he_play_on_a_date() {
        let mut w = tiny_world();
        w.teams.push(Team {
            club: ClubId(0),
            kind: TeamKind::Under19,
            league: None,
        }); // TeamId(1)
        w.contracts[0].start = d(2026, 7, 1);
        w.contracts[0].end = d(2027, 6, 30);
        w.contracts.push(Contract {
            person: PersonId(0),
            team: TeamId(1),
            start: d(2027, 7, 1),
            end: d(2029, 6, 30),
            weekly_wage: 1,
        });
        w.rebuild_indexes();
        let at = |day| w.contracts_at(PersonId(0), day).collect::<Vec<_>>();
        assert_eq!(at(d(2027, 3, 12)), [ContractId(0)]);
        assert_eq!(at(d(2027, 6, 30)), [ContractId(0)]);
        assert_eq!(at(d(2027, 7, 1)), [ContractId(1)]);
        assert_eq!(at(d(2028, 3, 12)), [ContractId(1)]);
        assert!(at(d(2030, 1, 1)).is_empty());
    }

    #[test]
    fn concurrent_contracts_are_all_returned() {
        let mut w = tiny_world();
        w.teams.push(Team {
            club: ClubId(0),
            kind: TeamKind::Under19,
            league: None,
        });
        let c = w.contracts[0].clone();
        w.contracts.push(Contract {
            team: TeamId(1),
            ..c
        });
        w.rebuild_indexes();
        let on = w.contracts[0].start;
        assert_eq!(
            w.contracts_at(PersonId(0), on).collect::<Vec<_>>(),
            [ContractId(0), ContractId(1)]
        );
        assert_eq!(w.squad_at(TeamId(1), on).collect::<Vec<_>>(), [PersonId(0)]);
    }

    #[test]
    fn heap_estimate_covers_tables() {
        let w = tiny_world();
        assert!(w.approx_heap_bytes() >= w.persons.capacity() * std::mem::size_of::<Person>());
    }
}
