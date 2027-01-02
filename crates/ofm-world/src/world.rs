use std::collections::BTreeMap;
use std::fmt;

use ofm_core::{Date, GroupIndex};
use ofm_rules::{Decision, RuleSet};
use serde::{Deserialize, Serialize};

use crate::content::PackRef;
use crate::continental::*;
use crate::economy::{Account, Clause, Payment, Sanction, Talk};
use crate::ids::*;
use crate::international::CallUp;
use crate::life::{Departure, Episode, Manager, Promise, Seat};
use crate::matches::{Ban, Change, MatchSheet, PlayerSeason};
use crate::model::*;
use crate::names::Names;
#[cfg(test)]
use ofm_rules::{Attr, Position};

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
    /// The resolved rule set, stored in the game so a save never depends on data files.
    pub rules: RuleSet,
    pub seasons: Vec<Season>,
    pub editions: Vec<Edition>,
    pub entries: Vec<Entry>,
    pub fixtures: Vec<Fixture>,
    pub outcomes: Vec<Outcome>,
    pub qualifications: Vec<Qualification>,
    pub continental_editions: Vec<ContinentalEdition>,
    pub nation_coefficients: Vec<NationCoefficient>,
    pub club_coefficients: Vec<ClubCoefficient>,
    /// The last matches played, in order, for `match_sheet_days` days.
    pub sheets: Vec<MatchSheet>,
    /// What humans asked for during these matches, and during those of today: by day, by fixture,
    /// then in order.
    pub decisions: Vec<(FixtureId, Decision)>,
    pub player_seasons: Vec<PlayerSeason>,
    /// Suspensions to serve, by player.
    pub bans: Vec<Ban>,
    pub clauses: Vec<Clause>,
    pub payments: Vec<Payment>,
    pub accounts: Vec<Account>,
    pub sanctions: Vec<Sanction>,
    /// The talks of the last days, in order.
    pub talks: Vec<Talk>,
    /// How the players of `sheets` changed since, by day then by player.
    pub changes: Vec<Change>,
    /// By club.
    pub seats: Vec<Seat>,
    /// What players remember, by player.
    pub episodes: Vec<Episode>,
    /// By player.
    pub promises: Vec<Promise>,
    /// The coaches who left over the last year, by day.
    pub departures: Vec<Departure>,
    pub managers: Vec<Manager>,
    /// The last players each nation called up, by player.
    pub call_ups: Vec<CallUp>,
    /// The community contents it was made with, in the order they were laid.
    pub packs: Vec<PackRef>,
    pub(crate) index: Indexes,
}

/// Derived from the tables, rebuilt on load, never saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Indexes {
    teams_by_club: GroupIndex<TeamId>,
    referees_by_nation: GroupIndex<PersonId>,
    pub(crate) competitions_by_nation: GroupIndex<CompetitionId>,
    // Tables below grow during play: `World::add_*` push to these in step with the rows.
    pub(crate) contracts_by_team: Vec<Vec<ContractId>>,
    pub(crate) contracts_by_person: Vec<Vec<ContractId>>,
    pub(crate) accounts_by_club: Vec<Vec<AccountId>>,
    pub(crate) seasons_by_nation: Vec<Vec<SeasonId>>,
    pub(crate) editions_by_season: Vec<Vec<EditionId>>,
    pub(crate) editions_by_competition: Vec<Vec<EditionId>>,
    pub(crate) entries_by_edition: Vec<Vec<EntryId>>,
    pub(crate) entries_by_team: Vec<Vec<EntryId>>,
    pub(crate) fixtures_by_edition: Vec<Vec<FixtureId>>,
    pub(crate) outcomes_by_edition: Vec<Vec<OutcomeId>>,
    pub(crate) fixtures_by_team: Vec<Vec<FixtureId>>,
    pub(crate) continental_competitions: Vec<CompetitionId>,
    pub(crate) continental_seasons: Vec<SeasonId>,
    pub(crate) international_seasons: Vec<SeasonId>,
    /// By nation.
    pub(crate) national_teams: Vec<Option<TeamId>>,
    // Rows of the continental tables.
    pub(crate) qualification_by_entry: BTreeMap<EntryId, usize>,
    pub(crate) continental_by_edition: BTreeMap<EditionId, usize>,
    pub(crate) coefficients_by_nation: Vec<Vec<usize>>,
    pub(crate) coefficients_by_team: Vec<Vec<usize>>,
    pub(crate) player_seasons_by_person: Vec<Vec<PlayerSeasonId>>,
    pub(crate) player_seasons_by_edition: Vec<Vec<PlayerSeasonId>>,
}

/// `rows` grouped by `key`, with one (possibly empty) group per key.
fn group<V>(keys: usize, rows: impl Iterator<Item = (usize, V)>) -> Vec<Vec<V>> {
    let mut out: Vec<Vec<V>> = (0..keys).map(|_| Vec::new()).collect();
    for (k, v) in rows {
        out[k].push(v);
    }
    out
}

impl World {
    /// Panics on an out-of-range reference: run `validate()` first on untrusted data.
    pub fn rebuild_indexes(&mut self) {
        let contracts = self.contracts.iter().enumerate();
        let mut national_teams = vec![None; self.nations.len()];
        for (i, t) in self.teams.iter().enumerate() {
            if let Some(nation) = t.nation() {
                national_teams[nation.index()] = Some(TeamId::from_index(i));
            }
        }
        let seasons_between = |international: bool| {
            (self.seasons.iter().enumerate())
                .filter(|(_, s)| s.nation.is_none() && s.international == international)
                .map(|(i, _)| SeasonId::from_index(i))
                .collect()
        };
        self.index = Indexes {
            teams_by_club: GroupIndex::build(
                self.clubs.len(),
                self.teams
                    .iter()
                    .enumerate()
                    .filter_map(|(i, t)| match t.owner {
                        Owner::Club(club) => Some((club.index(), TeamId::from_index(i))),
                        Owner::Nation(_) => None,
                    }),
            ),
            contracts_by_team: group(
                self.teams.len(),
                contracts
                    .clone()
                    .map(|(i, c)| (c.team.index(), ContractId::from_index(i))),
            ),
            contracts_by_person: group(
                self.persons.len(),
                contracts.map(|(i, c)| (c.person.index(), ContractId::from_index(i))),
            ),
            accounts_by_club: group(
                self.clubs.len(),
                (self.accounts.iter().enumerate())
                    .map(|(i, a)| (a.club.index(), AccountId::from_index(i))),
            ),
            referees_by_nation: GroupIndex::build(
                self.nations.len(),
                (self.persons.iter().enumerate())
                    .filter(|(_, p)| p.role == Role::Referee)
                    .map(|(i, p)| (p.nation.index(), PersonId::from_index(i))),
            ),
            competitions_by_nation: GroupIndex::build(
                self.nations.len(),
                (self.competitions.iter().enumerate())
                    .filter_map(|(i, c)| Some((c.nation?.index(), CompetitionId::from_index(i)))),
            ),
            seasons_by_nation: group(
                self.nations.len(),
                (self.seasons.iter().enumerate())
                    .filter_map(|(i, s)| Some((s.nation?.index(), SeasonId::from_index(i)))),
            ),
            editions_by_season: group(
                self.seasons.len(),
                self.editions
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (e.season.index(), EditionId::from_index(i))),
            ),
            editions_by_competition: group(
                self.competitions.len(),
                self.editions
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (e.competition.index(), EditionId::from_index(i))),
            ),
            entries_by_edition: group(
                self.editions.len(),
                self.entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (e.edition.index(), EntryId::from_index(i))),
            ),
            entries_by_team: group(
                self.teams.len(),
                self.entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (e.team.index(), EntryId::from_index(i))),
            ),
            fixtures_by_edition: group(
                self.editions.len(),
                self.fixtures
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (f.edition.index(), FixtureId::from_index(i))),
            ),
            outcomes_by_edition: group(
                self.editions.len(),
                self.outcomes
                    .iter()
                    .enumerate()
                    .map(|(i, o)| (o.edition.index(), OutcomeId::from_index(i))),
            ),
            fixtures_by_team: group(
                self.teams.len(),
                self.fixtures.iter().enumerate().flat_map(|(i, f)| {
                    let id = FixtureId::from_index(i);
                    [(f.home.index(), id), (f.away.index(), id)]
                }),
            ),
            continental_competitions: (self.competitions.iter().enumerate())
                .filter(|(_, c)| c.kind.is_continental())
                .map(|(i, _)| CompetitionId::from_index(i))
                .collect(),
            continental_seasons: seasons_between(false),
            international_seasons: seasons_between(true),
            national_teams,
            qualification_by_entry: (self.qualifications.iter().enumerate())
                .map(|(i, q)| (q.entry, i))
                .collect(),
            continental_by_edition: (self.continental_editions.iter().enumerate())
                .map(|(i, c)| (c.edition, i))
                .collect(),
            coefficients_by_nation: group(
                self.nations.len(),
                (self.nation_coefficients.iter().enumerate()).map(|(i, c)| (c.nation.index(), i)),
            ),
            coefficients_by_team: group(
                self.teams.len(),
                (self.club_coefficients.iter().enumerate()).map(|(i, c)| (c.team.index(), i)),
            ),
            player_seasons_by_person: group(
                self.persons.len(),
                (self.player_seasons.iter().enumerate())
                    .map(|(i, r)| (r.person.index(), PlayerSeasonId::from_index(i))),
            ),
            player_seasons_by_edition: group(
                self.editions.len(),
                (self.player_seasons.iter().enumerate())
                    .map(|(i, r)| (r.edition.index(), PlayerSeasonId::from_index(i))),
            ),
        };
    }

    pub fn teams_of_club(&self, club: ClubId) -> &[TeamId] {
        self.index.teams_by_club.get(club.index())
    }

    pub fn contracts_of_team(&self, team: TeamId) -> &[ContractId] {
        &self.index.contracts_by_team[team.index()]
    }

    pub fn contracts_of_person(&self, person: PersonId) -> &[ContractId] {
        &self.index.contracts_by_person[person.index()]
    }

    pub fn referees_of(&self, nation: NationId) -> &[PersonId] {
        self.index.referees_by_nation.get(nation.index())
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

    /// Who can play for the team: its players on loan elsewhere are out, those it borrowed are in. Of a nation,
    /// those it called up.
    pub fn squad_at(&self, team: TeamId, on: Date) -> impl Iterator<Item = PersonId> + '_ {
        let called = match self.teams[team.index()].owner {
            Owner::Club(_) => &[],
            Owner::Nation(_) => &self.call_ups[..],
        };
        let with_nation = (called.iter())
            .filter(move |c| c.team == team && c.from <= on && on <= c.until)
            .map(|c| c.person);
        self.contracts_of_team(team)
            .iter()
            .filter(move |c| self.contract_runs(**c, on))
            .map(|c| &self.contracts[c.index()])
            .filter(move |c| c.kind == ContractKind::Loan || self.loan_of(c.person, on).is_none())
            .map(|c| c.person)
            .chain(with_nation)
    }

    fn contract_runs(&self, id: ContractId, on: Date) -> bool {
        let c = &self.contracts[id.index()];
        c.start <= on && on <= c.end
    }

    pub fn approx_heap_bytes(&self) -> usize {
        fn table<T>(v: &Vec<T>) -> usize {
            v.capacity() * size_of::<T>()
        }
        fn groups<T>(v: &Vec<Vec<T>>) -> usize {
            table(v) + v.iter().map(table).sum::<usize>()
        }
        let i = &self.index;
        table(&self.seasons)
            + table(&self.editions)
            + table(&self.entries)
            + table(&self.fixtures)
            + table(&self.outcomes)
            + table(&self.qualifications)
            + table(&self.continental_editions)
            + (self.continental_editions.iter())
                .map(|c| table(&c.stages))
                .sum::<usize>()
            + table(&self.nation_coefficients)
            + table(&self.club_coefficients)
            + table(&self.sheets)
            + table(&self.decisions)
            + table(&self.player_seasons)
            + table(&self.bans)
            + table(&self.clauses)
            + table(&self.payments)
            + table(&self.accounts)
            + table(&self.sanctions)
            + table(&self.talks)
            + table(&self.changes)
            + table(&self.seats)
            + table(&self.episodes)
            + table(&self.promises)
            + table(&self.departures)
            + table(&self.managers)
            + table(&self.call_ups)
            + table(&i.international_seasons)
            + table(&i.national_teams)
            + groups(&i.accounts_by_club)
            + groups(&i.player_seasons_by_person)
            + groups(&i.player_seasons_by_edition)
            + i.competitions_by_nation.heap_bytes()
            + groups(&i.seasons_by_nation)
            + groups(&i.editions_by_season)
            + groups(&i.editions_by_competition)
            + groups(&i.entries_by_edition)
            + groups(&i.entries_by_team)
            + groups(&i.fixtures_by_edition)
            + groups(&i.outcomes_by_edition)
            + groups(&i.fixtures_by_team)
            + groups(&i.coefficients_by_nation)
            + groups(&i.coefficients_by_team)
            + table(&i.continental_competitions)
            + table(&i.continental_seasons)
            // a B-tree keeps its nodes at least half full
            + 2 * size_of::<(EntryId, usize)>()
                * (i.qualification_by_entry.len() + i.continental_by_edition.len())
            + table(&self.nations)
            + table(&self.cities)
            + table(&self.stadiums)
            + table(&self.clubs)
            + table(&self.teams)
            + table(&self.competitions)
            + table(&self.persons)
            + table(&self.contracts)
            + self.names.heap_bytes()
            + i.teams_by_club.heap_bytes()
            + groups(&i.contracts_by_team)
            + groups(&i.contracts_by_person)
            + i.referees_by_nation.heap_bytes()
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

pub(crate) fn ensure(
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
            ("seasons", self.seasons.len()),
            ("editions", self.editions.len()),
            ("entries", self.entries.len()),
            ("fixtures", self.fixtures.len()),
            ("outcomes", self.outcomes.len()),
            ("qualifications", self.qualifications.len()),
            ("continental_editions", self.continental_editions.len()),
            ("nation_coefficients", self.nation_coefficients.len()),
            ("club_coefficients", self.club_coefficients.len()),
            ("sheets", self.sheets.len()),
            ("player_seasons", self.player_seasons.len()),
            ("bans", self.bans.len()),
            ("changes", self.changes.len()),
            ("episodes", self.episodes.len()),
            ("promises", self.promises.len()),
            ("departures", self.departures.len()),
        ];
        for (table, len) in tables {
            ensure(len <= u32::MAX as usize, table, len, "table trop grande")?;
        }
        let name = |id: NameId| id.index() < self.names.len();
        ensure(
            self.rules.validate().is_ok(),
            "rules",
            0,
            "règles incohérentes",
        )?;

        for (i, n) in self.nations.iter().enumerate() {
            ensure(name(n.name), "nations", i, "nom inconnu")?;
            ensure(
                usize::from(n.profile) < self.rules.profiles.len(),
                "nations",
                i,
                "profil inconnu",
            )?;
            ensure(
                usize::from(n.calendar) < self.rules.calendars.len(),
                "nations",
                i,
                "calendrier inconnu",
            )?;
            ensure(
                (n.stadium).is_none_or(|s| s.index() < self.stadiums.len()),
                "nations",
                i,
                "stade inconnu",
            )?;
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
            let nation = |c: &Club| self.cities[c.city.index()].nation;
            ensure(
                c.parent.is_none_or(|p| {
                    let parent = self.clubs.get(p.index());
                    parent.is_some_and(|p| {
                        p.parent.is_none()
                            && p.city.index() < self.cities.len()
                            && nation(p) == nation(c)
                    })
                }),
                "clubs",
                i,
                "équipe réserve d'un club inconnu, d'un autre pays ou lui-même réserve",
            )?;
        }
        for (i, t) in self.teams.iter().enumerate() {
            let known = match t.owner {
                Owner::Club(club) => club.index() < self.clubs.len(),
                Owner::Nation(nation) => nation.index() < self.nations.len(),
            };
            ensure(known, "teams", i, "club ou nation inconnue")?;
            ensure(
                t.nation().is_some() == (t.kind == TeamKind::National),
                "teams",
                i,
                "équipe de club ou de nation",
            )?;
        }
        for (i, c) in self.competitions.iter().enumerate() {
            ensure(name(c.name), "competitions", i, "nom inconnu")?;
            ensure(
                c.nation.is_none_or(|n| n.index() < self.nations.len()),
                "competitions",
                i,
                "nation inconnue",
            )?;
            ensure(
                c.nation.is_none() == (c.kind.is_continental() || c.kind.is_international()),
                "competitions",
                i,
                "nation d'une compétition continentale ou entre nations",
            )?;
            ensure(
                c.stadium.is_none_or(|s| s.index() < self.stadiums.len()),
                "competitions",
                i,
                "stade inconnu",
            )?;
            let tiers = (self.rules.continental.as_ref()).map_or(0, |conf| conf.competitions.len());
            let between = (self.rules.international.as_ref()).map_or(0, |r| r.competitions.len());
            ensure(
                match c.kind {
                    CompetitionKind::Continental => (1..=tiers).contains(&usize::from(c.tier)),
                    CompetitionKind::ContinentalSupercup => tiers > 0,
                    CompetitionKind::International => (1..=between).contains(&usize::from(c.tier)),
                    CompetitionKind::Friendly => between > 0,
                    _ => true,
                },
                "competitions",
                i,
                "rang continental inconnu",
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
            ensure(p.energy <= 1_000, "persons", i, "énergie hors bornes")?;
            ensure(
                p.mood <= 100 && p.trust <= 100,
                "persons",
                i,
                "moral ou confiance hors bornes",
            )?;
            ensure(
                p.is_staff() == (1..=20).contains(&p.skill) && p.skill <= 20,
                "persons",
                i,
                "compétence hors de 1..=20 pour un membre du staff, nulle sinon",
            )?;
            ensure(
                usize::from(p.ailment) <= self.rules.matches.ailments.len(),
                "persons",
                i,
                "blessure inconnue",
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
            let team = self.teams.get(c.team.index());
            ensure(team.is_some(), "contracts", i, "équipe inconnue")?;
            ensure(
                team.is_some_and(|t| t.nation().is_none()),
                "contracts",
                i,
                "contrat avec une nation",
            )?;
            ensure(c.start <= c.end, "contracts", i, "fin avant le début")?;
        }
        self.validate_competitions()?;
        self.validate_continental()?;
        self.validate_international()?;
        self.validate_economy()?;
        self.validate_life()?;
        self.validate_matches()
    }

    /// Seasons, editions, entries, fixtures and outcomes. Reads no index: it runs before they exist.
    fn validate_competitions(&self) -> Result<(), IntegrityError> {
        let team = |t: TeamId| t.index() < self.teams.len();
        let edition = |e: EditionId| e.index() < self.editions.len();
        for (i, s) in self.seasons.iter().enumerate() {
            ensure(
                s.nation.is_none_or(|n| n.index() < self.nations.len()),
                "seasons",
                i,
                "nation inconnue",
            )?;
            ensure(s.start <= s.end, "seasons", i, "fin avant le début")?;
        }
        for (i, e) in self.editions.iter().enumerate() {
            let competition = self.competitions.get(e.competition.index());
            ensure(competition.is_some(), "editions", i, "compétition inconnue")?;
            let season = self.seasons.get(e.season.index());
            ensure(season.is_some(), "editions", i, "saison inconnue")?;
            ensure(
                competition.map(|c| c.nation) == season.map(|s| s.nation),
                "editions",
                i,
                "nation différente",
            )?;
            ensure(
                competition.map(|c| c.kind.is_international()) == season.map(|s| s.international),
                "editions",
                i,
                "compétition entre nations dans une saison de clubs, ou l'inverse",
            )?;
        }
        for (i, e) in self.entries.iter().enumerate() {
            ensure(team(e.team), "entries", i, "équipe inconnue")?;
            ensure(edition(e.edition), "entries", i, "édition inconnue")?;
            let season = self.editions[e.edition.index()].season;
            ensure(
                self.teams[e.team.index()].nation().is_some()
                    == self.seasons[season.index()].international,
                "entries",
                i,
                "nation dans une compétition de clubs, ou l'inverse",
            )?;
        }
        // Sorted (edition, team) pairs: fixtures may only involve teams entered in their edition.
        let mut entered: Vec<(EditionId, TeamId)> =
            self.entries.iter().map(|e| (e.edition, e.team)).collect();
        entered.sort_unstable();
        for (i, f) in self.fixtures.iter().enumerate() {
            ensure(edition(f.edition), "fixtures", i, "édition inconnue")?;
            ensure(
                team(f.home) && team(f.away),
                "fixtures",
                i,
                "équipe inconnue",
            )?;
            ensure(
                entered.binary_search(&(f.edition, f.home)).is_ok()
                    && entered.binary_search(&(f.edition, f.away)).is_ok(),
                "fixtures",
                i,
                "équipe hors de l'édition",
            )?;
            ensure(f.home != f.away, "fixtures", i, "équipe contre elle-même")?;
            ensure(
                f.venue.index() < self.stadiums.len(),
                "fixtures",
                i,
                "stade inconnu",
            )?;
            let season = &self.seasons[self.editions[f.edition.index()].season.index()];
            ensure(
                season.start <= f.date && f.date <= season.end,
                "fixtures",
                i,
                "date hors saison",
            )?;
            ensure(
                (f.moved_from).is_none_or(|d| season.start <= d && d <= season.end),
                "fixtures",
                i,
                "date d'origine hors saison",
            )?;
            ensure(
                f.score.is_some() == (f.date < self.meta.today),
                "fixtures",
                i,
                "score incohérent avec la date",
            )?;
        }
        for (i, o) in self.outcomes.iter().enumerate() {
            ensure(team(o.team), "outcomes", i, "équipe inconnue")?;
            ensure(edition(o.edition), "outcomes", i, "édition inconnue")?;
            let fixture = match o.reason {
                Reason::Won { fixture } | Reason::Eliminated { fixture, .. } => fixture,
                _ => None,
            };
            ensure(
                fixture.is_none_or(|f| f.index() < self.fixtures.len()),
                "outcomes",
                i,
                "rencontre inconnue",
            )?;
        }
        Ok(())
    }
}

impl World {
    /// Continental tables. Runs after `validate_competitions`: editions, entries and seasons
    /// hold valid references.
    fn validate_continental(&self) -> Result<(), IntegrityError> {
        let kind =
            |e: EditionId| self.competitions[self.editions[e.index()].competition.index()].kind;
        let mut seen = std::collections::BTreeSet::new();
        for (i, q) in self.qualifications.iter().enumerate() {
            let entry = self.entries.get(q.entry.index());
            let table = "qualifications";
            ensure(entry.is_some(), table, i, "participation inconnue")?;
            ensure(
                entry.is_some_and(|e| kind(e.edition) == CompetitionKind::Continental),
                table,
                i,
                "participation à une compétition nationale",
            )?;
            ensure(
                seen.insert(q.entry),
                table,
                i,
                "participation déjà qualifiée",
            )?;
        }
        let mut seen = std::collections::BTreeSet::new();
        for (i, c) in self.continental_editions.iter().enumerate() {
            let table = "continental_editions";
            ensure(
                c.edition.index() < self.editions.len(),
                table,
                i,
                "édition inconnue",
            )?;
            ensure(
                kind(c.edition).is_continental(),
                table,
                i,
                "édition nationale",
            )?;
            ensure(seen.insert(c.edition), table, i, "édition déjà décrite")?;
            ensure(
                c.final_venue.index() < self.stadiums.len(),
                table,
                i,
                "stade inconnu",
            )?;
            ensure(
                c.stages.iter().all(|s| s.ties <= s.present / 2),
                table,
                i,
                "plus de matchs que de clubs",
            )?;
        }
        for (i, c) in self.nation_coefficients.iter().enumerate() {
            ensure(
                c.nation.index() < self.nations.len(),
                "nation_coefficients",
                i,
                "nation inconnue",
            )?;
        }
        for (i, c) in self.club_coefficients.iter().enumerate() {
            ensure(
                c.team.index() < self.teams.len(),
                "club_coefficients",
                i,
                "équipe inconnue",
            )?;
        }
        Ok(())
    }
}

/// Test helper: the rule set shipped in the repository's `data/`.
#[cfg(test)]
pub(crate) fn test_rules() -> RuleSet {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    RuleSet::load_dir(&dir).expect("shipped rules load")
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
    let league = names.intern("Vellaria Division 1");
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
            profile: 0,
            calendar: 0,
            strength: 1,
            transfers_from: None,
            stadium: None,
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
            region: 0,
            parent: None,
        }],
        teams: vec![Team {
            owner: Owner::Club(ClubId(0)),
            kind: TeamKind::Senior,
        }],
        competitions: vec![Competition {
            name: league,
            nation: Some(NationId(0)),
            kind: CompetitionKind::League,
            tier: 1,
            stadium: None,
        }],
        persons: vec![player, journalist],
        contracts: vec![Contract {
            person: PersonId(0),
            team: TeamId(0),
            start,
            end: Date::from_ymd(2028, 6, 30).unwrap(),
            weekly_wage: 5_000,
            kind: ContractKind::Permanent,
            fee: 0,
        }],
        seats: vec![Seat::default()],
        rules: test_rules(),
        ..World::default()
    };
    w.rebuild_indexes();
    w
}

/// Test helper: two teams, a referee, two matches played with their sheets, one season row and
/// one suspension.
#[cfg(test)]
pub(crate) fn played_world() -> World {
    use crate::matches::{BanReason, TeamSheet};
    use ofm_rules::{MAX_SQUAD, Orders, Weather};
    let mut w = tiny_world();
    let start = w.meta.today;
    w.teams.push(Team {
        owner: Owner::Club(ClubId(0)),
        kind: TeamKind::Under19,
    });
    w.persons.push(w.persons[0].clone());
    w.persons.push(w.persons[0].clone());
    let referee = Person {
        role: Role::Referee,
        ..w.persons[1].clone()
    };
    w.persons.push(referee);
    w.rebuild_indexes();
    let season = w.add_season(Season {
        nation: Some(NationId(0)),
        start,
        end: start.add_days(364),
        closed: false,
        international: false,
        synthetic: false,
    });
    let edition = w.add_edition(Edition {
        competition: CompetitionId(0),
        season,
    });
    for team in [TeamId(0), TeamId(1)] {
        w.add_entry(Entry {
            team,
            edition,
            round: 1,
            seed: 1,
            cards: 0,
        });
        if team == TeamId(0) {
            w.open_accounts(season); // both teams are of the same club
        }
    }
    w.meta.today = start.add_days(30);
    let side = |person: u32| {
        let mut players = [PersonId(0); MAX_SQUAD];
        players[0] = PersonId(person);
        TeamSheet {
            formation: 0,
            orders: Orders::default(),
            roles: [0; ofm_rules::ELEVEN],
            count: 1,
            players,
            energy: [100; MAX_SQUAD],
            risk: [100; MAX_SQUAD],
            weak: [0; MAX_SQUAD],
            spirit: 0,
            drive: [0; MAX_SQUAD],
        }
    };
    for (i, (home, away)) in [(TeamId(0), TeamId(1)), (TeamId(1), TeamId(0))]
        .into_iter()
        .enumerate()
    {
        let fixture = w.add_fixture(Fixture {
            edition,
            round: 1 + i as u8,
            leg: 1,
            date: start.add_days(7 * (1 + i as i32)),
            home,
            away,
            venue: StadiumId(0),
            score: Some(Score {
                home: 1,
                away: 0,
                extra: None,
                penalties: None,
            }),
            moved_from: None,
        });
        w.add_sheet(MatchSheet {
            fixture,
            referee: Some(PersonId(4)),
            weather: Weather::Rain,
            teams: [side(0), side(2)],
            fingerprint: 0xDEAD_BEEF,
        });
    }
    w.open_player_season(PersonId(0), TeamId(0), edition);
    w.persons[0].energy = 612;
    w.persons[0].played_on = start.add_days(14);
    w.persons[0].fit_from = start.add_days(40);
    w.add_ban(Ban {
        person: PersonId(0),
        fixture: FixtureId(1),
        matches: 2,
        reason: BanReason::Red,
    });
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
    fn detects_unknown_profile_calendar_and_bad_rules() {
        let problem = |change: fn(&mut World)| {
            let mut w = tiny_world();
            change(&mut w);
            w.validate().unwrap_err().problem
        };
        assert_eq!(problem(|w| w.nations[0].profile = 99), "profil inconnu");
        assert_eq!(
            problem(|w| w.nations[0].calendar = 99),
            "calendrier inconnu"
        );
        assert_eq!(problem(|w| w.rules.profiles.clear()), "règles incohérentes");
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
        assert_eq!(w.contracts_of_team(TeamId(0)), &[ContractId(0)]);
        assert_eq!(w.contracts_of_person(PersonId(0)), &[ContractId(0)]);
        assert_eq!(w.contracts_of_person(PersonId(1)), &[] as &[ContractId]);
    }

    #[test]
    fn answers_where_did_he_play_on_a_date() {
        let mut w = tiny_world();
        w.teams.push(Team {
            owner: Owner::Club(ClubId(0)),
            kind: TeamKind::Under19,
        }); // TeamId(1)
        w.contracts[0].start = d(2026, 7, 1);
        w.contracts[0].end = d(2027, 6, 30);
        w.contracts.push(Contract {
            person: PersonId(0),
            team: TeamId(1),
            start: d(2027, 7, 1),
            end: d(2029, 6, 30),
            weekly_wage: 1,
            kind: ContractKind::Permanent,
            fee: 0,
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
            owner: Owner::Club(ClubId(0)),
            kind: TeamKind::Under19,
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
