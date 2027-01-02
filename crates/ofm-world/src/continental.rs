//! Continental tables: who qualified and why, the plan of each edition, coefficients.

use ofm_core::Date;
use ofm_rules::{Path, StageCount, Via};
use serde::{Deserialize, Serialize};

use crate::ids::*;
use crate::world::World;

/// Why a team takes part in a continental edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qualification {
    pub entry: EntryId,
    /// `None` for an entry in the league phase.
    pub path: Option<Path>,
    pub via: Via,
    /// Rank of the nation in the access list of that season.
    pub nation_rank: u8,
}

/// What the opening of a continental season decides for an edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContinentalEdition {
    pub edition: EditionId,
    pub final_venue: StadiumId,
    /// Teams of the league phase; 0 for the supercup.
    pub size: u16,
    pub stages: Vec<StageCount>,
}

/// Value of one continental season for a nation, in thousandths of a point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NationCoefficient {
    pub nation: NationId,
    /// Year the continental season starts.
    pub year: i32,
    pub points: u32,
    pub clubs: u16,
    /// Invented before the first season.
    pub synthetic: bool,
}

/// Value of one continental season for a team, in thousandths of a point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClubCoefficient {
    pub team: TeamId,
    pub year: i32,
    pub points: u32,
    pub synthetic: bool,
}

impl World {
    // Same contract as the other `add_*`: panics on an out-of-range reference.

    pub fn add_qualification(&mut self, q: Qualification) {
        let row = self.qualifications.len();
        let known = self.index.qualification_by_entry.insert(q.entry, row);
        debug_assert!(known.is_none(), "an entry has one qualification");
        self.qualifications.push(q);
    }

    pub fn qualification_of(&self, entry: EntryId) -> Option<&Qualification> {
        let row = self.index.qualification_by_entry.get(&entry)?;
        Some(&self.qualifications[*row])
    }

    pub fn add_continental_edition(&mut self, c: ContinentalEdition) {
        let row = self.continental_editions.len();
        let known = self.index.continental_by_edition.insert(c.edition, row);
        debug_assert!(known.is_none(), "an edition is described once");
        self.continental_editions.push(c);
    }

    pub fn continental_edition(&self, edition: EditionId) -> Option<&ContinentalEdition> {
        let row = self.index.continental_by_edition.get(&edition)?;
        Some(&self.continental_editions[*row])
    }

    /// Continental seasons, oldest first.
    pub fn continental_seasons(&self) -> &[SeasonId] {
        &self.index.continental_seasons
    }

    pub fn continental_competitions(&self) -> &[CompetitionId] {
        &self.index.continental_competitions
    }

    /// Every match of a team, in the order they were planned.
    pub fn fixtures_of_team(&self, team: TeamId) -> &[FixtureId] {
        (self.index.fixtures_by_team.get(team.index())).map_or(&[], Vec::as_slice)
    }

    /// Moves a match, remembering the date it was first planned on.
    pub fn move_fixture(&mut self, fixture: FixtureId, date: Date) {
        let f = &mut self.fixtures[fixture.index()];
        let first = f.moved_from.unwrap_or(f.date);
        f.moved_from = (first != date).then_some(first);
        f.date = date;
    }

    pub fn add_nation_coefficient(&mut self, c: NationCoefficient) {
        self.index.coefficients_by_nation[c.nation.index()].push(self.nation_coefficients.len());
        self.nation_coefficients.push(c);
    }

    pub fn add_club_coefficient(&mut self, c: ClubCoefficient) {
        self.index.coefficients_by_team[c.team.index()].push(self.club_coefficients.len());
        self.club_coefficients.push(c);
    }

    pub fn nation_coefficients_of(
        &self,
        nation: NationId,
    ) -> impl Iterator<Item = &NationCoefficient> {
        let rows = self.index.coefficients_by_nation.get(nation.index());
        rows.into_iter()
            .flatten()
            .map(|&row| &self.nation_coefficients[row])
    }

    pub fn club_coefficients_of(&self, team: TeamId) -> impl Iterator<Item = &ClubCoefficient> {
        let rows = self.index.coefficients_by_team.get(team.index());
        rows.into_iter()
            .flatten()
            .map(|&row| &self.club_coefficients[row])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::save::{from_bytes, to_bytes};
    use crate::world::tiny_world;
    use ofm_rules::Stage;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// Two teams, a continental competition with its season, one tie and a row in every table.
    fn continental_world() -> World {
        let mut w = tiny_world();
        w.teams.push(Team {
            owner: Owner::Club(ClubId(0)),
            kind: TeamKind::Under19,
        });
        let name = w.names.intern("Coupe des Champions");
        w.competitions.push(Competition {
            name,
            nation: None,
            kind: CompetitionKind::Continental,
            tier: 1,
            stadium: None,
        });
        w.rebuild_indexes();
        let season = w.add_season(Season {
            nation: None,
            start: d(2026, 7, 1),
            end: d(2027, 6, 30),
            closed: false,
            international: false,
            synthetic: false,
        });
        let edition = w.add_edition(Edition {
            competition: CompetitionId(1),
            season,
        });
        for team in [TeamId(0), TeamId(1)] {
            let entry = w.add_entry(Entry {
                team,
                edition,
                round: Stage::Q1.round(),
                seed: 23,
                cards: 0,
            });
            w.add_qualification(Qualification {
                entry,
                path: Some(Path::Champions),
                via: Via::League { position: 1 },
                nation_rank: 23,
            });
        }
        w.add_continental_edition(ContinentalEdition {
            edition,
            final_venue: StadiumId(0),
            size: 36,
            stages: vec![StageCount {
                stage: Stage::Q1,
                path: Path::Champions,
                present: 32,
                ties: 16,
            }],
        });
        w.add_fixture(Fixture {
            edition,
            round: Stage::Q1.round(),
            leg: 1,
            date: d(2026, 7, 7),
            home: TeamId(0),
            away: TeamId(1),
            venue: StadiumId(0),
            score: None,
            moved_from: None,
        });
        w.add_nation_coefficient(NationCoefficient {
            nation: NationId(0),
            year: 2025,
            points: 12_345,
            clubs: 4,
            synthetic: true,
        });
        w.add_club_coefficient(ClubCoefficient {
            team: TeamId(1),
            year: 2025,
            points: 8_000,
            synthetic: true,
        });
        w
    }

    #[test]
    fn continental_tables_round_trip() {
        let mut w = continental_world();
        w.move_fixture(FixtureId(0), d(2026, 7, 8));
        assert_eq!(w.validate(), Ok(()));
        let read = from_bytes(&to_bytes(&w)).unwrap();
        assert_eq!(read, w);
        assert_eq!(read.fixtures[0].moved_from, Some(d(2026, 7, 7)));
    }

    #[test]
    fn continental_rows_feed_their_indexes() {
        let w = continental_world();
        assert_eq!(w.continental_competitions(), [CompetitionId(1)]);
        assert_eq!(w.continental_seasons(), [SeasonId(0)]);
        // They belong to no nation.
        assert_eq!(w.competitions_of(NationId(0)), [CompetitionId(0)]);
        assert!(w.seasons_of(NationId(0)).is_empty());
        assert_eq!(w.season_at(NationId(0), d(2026, 9, 1)), None);
        assert_eq!(w.qualification_of(EntryId(1)).unwrap().nation_rank, 23);
        assert!(w.qualification_of(EntryId(2)).is_none());
        assert_eq!(w.continental_edition(EditionId(0)).unwrap().size, 36);
        assert_eq!(w.fixtures_of_team(TeamId(1)), [FixtureId(0)]);
        let points = |t| {
            w.club_coefficients_of(t)
                .map(|c| c.points)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            (points(TeamId(0)), points(TeamId(1))),
            (vec![], vec![8_000])
        );
        assert_eq!(w.nation_coefficients_of(NationId(0)).count(), 1);
        let mut rebuilt = w.clone();
        rebuilt.rebuild_indexes();
        assert_eq!(rebuilt, w);
    }

    #[test]
    fn moving_a_fixture_keeps_its_first_date_and_index() {
        let mut w = continental_world();
        w.move_fixture(FixtureId(0), d(2026, 7, 8));
        w.move_fixture(FixtureId(0), d(2026, 7, 9));
        let f = &w.fixtures[0];
        assert_eq!((f.date, f.moved_from), (d(2026, 7, 9), Some(d(2026, 7, 7))));
        // Back to its first date: no longer a moved match.
        w.move_fixture(FixtureId(0), d(2026, 7, 7));
        assert_eq!(w.fixtures[0].moved_from, None);
        assert_eq!(w.fixtures_of_team(TeamId(0)), [FixtureId(0)]);
    }

    #[test]
    fn validate_rejects_bad_continental_rows() {
        let broken = |change: fn(&mut World)| {
            let mut w = continental_world();
            change(&mut w);
            let e = w.validate().unwrap_err();
            (e.table, e.problem)
        };
        assert_eq!(
            broken(|w| w.qualifications[0].entry = EntryId(9)),
            ("qualifications", "participation inconnue")
        );
        assert_eq!(
            broken(|w| w.qualifications[1].entry = EntryId(0)),
            ("qualifications", "participation déjà qualifiée")
        );
        assert_eq!(
            broken(|w| w.continental_editions[0].edition = EditionId(9)),
            ("continental_editions", "édition inconnue")
        );
        assert_eq!(
            broken(|w| w.continental_editions[0].stages[0].ties = 17),
            ("continental_editions", "plus de matchs que de clubs")
        );
        assert_eq!(
            broken(|w| w.continental_editions[0].final_venue = StadiumId(9)),
            ("continental_editions", "stade inconnu")
        );
        assert_eq!(
            broken(|w| w.nation_coefficients[0].nation = NationId(9)),
            ("nation_coefficients", "nation inconnue")
        );
        assert_eq!(
            broken(|w| w.club_coefficients[0].team = TeamId(9)),
            ("club_coefficients", "équipe inconnue")
        );
        assert_eq!(
            broken(|w| w.competitions[1].tier = 9),
            ("competitions", "rang continental inconnu")
        );
        assert_eq!(
            broken(|w| w.competitions[1].nation = Some(NationId(0))),
            (
                "competitions",
                "nation d'une compétition continentale ou entre nations"
            )
        );
        assert_eq!(
            broken(|w| w.seasons[0].nation = Some(NationId(0))),
            ("editions", "nation différente")
        );
    }

    #[test]
    fn national_edition_takes_no_continental_row() {
        let mut w = continental_world();
        let season = w.add_season(Season {
            nation: Some(NationId(0)),
            start: d(2026, 7, 1),
            end: d(2027, 6, 30),
            closed: false,
            international: false,
            synthetic: false,
        });
        let edition = w.add_edition(Edition {
            competition: CompetitionId(0),
            season,
        });
        w.continental_editions[0].edition = edition;
        let e = w.validate().unwrap_err();
        assert_eq!(
            (e.table, e.problem),
            ("continental_editions", "édition nationale")
        );
    }
}
