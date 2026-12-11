//! Season, edition, entry, fixture and outcome tables: growth, indexes and dated queries.

use std::cmp::Reverse;

use ofm_core::Date;

use crate::ids::*;
use crate::model::*;
use crate::world::World;

impl World {
    // Panics on an out-of-range reference, like `rebuild_indexes`: validate untrusted data first.
    // Each `add_*` pushes the row and its index entries together, so indexes never lag the tables.

    pub fn add_season(&mut self, s: Season) -> SeasonId {
        let id = SeasonId::from_index(self.seasons.len());
        self.index.seasons_by_nation[s.nation.index()].push(id);
        self.index.editions_by_season.push(Vec::new());
        self.seasons.push(s);
        id
    }

    pub fn add_edition(&mut self, e: Edition) -> EditionId {
        let id = EditionId::from_index(self.editions.len());
        self.index.editions_by_season[e.season.index()].push(id);
        self.index.editions_by_competition[e.competition.index()].push(id);
        self.index.entries_by_edition.push(Vec::new());
        self.index.fixtures_by_edition.push(Vec::new());
        self.index.outcomes_by_edition.push(Vec::new());
        self.editions.push(e);
        id
    }

    pub fn add_entry(&mut self, e: Entry) -> EntryId {
        let id = EntryId::from_index(self.entries.len());
        self.index.entries_by_edition[e.edition.index()].push(id);
        self.index.entries_by_team[e.team.index()].push(id);
        self.entries.push(e);
        id
    }

    pub fn add_fixture(&mut self, f: Fixture) -> FixtureId {
        let id = FixtureId::from_index(self.fixtures.len());
        self.index.fixtures_by_edition[f.edition.index()].push(id);
        self.fixtures.push(f);
        id
    }

    pub fn add_outcome(&mut self, o: Outcome) -> OutcomeId {
        let id = OutcomeId::from_index(self.outcomes.len());
        self.index.outcomes_by_edition[o.edition.index()].push(id);
        self.outcomes.push(o);
        id
    }

    pub fn competitions_of(&self, nation: NationId) -> &[CompetitionId] {
        self.index.competitions_by_nation.get(nation.index())
    }

    pub fn seasons_of(&self, nation: NationId) -> &[SeasonId] {
        slot(&self.index.seasons_by_nation, nation.index())
    }

    pub fn editions_of_season(&self, season: SeasonId) -> &[EditionId] {
        slot(&self.index.editions_by_season, season.index())
    }

    pub fn editions_of_competition(&self, competition: CompetitionId) -> &[EditionId] {
        slot(&self.index.editions_by_competition, competition.index())
    }

    pub fn entries_of(&self, edition: EditionId) -> &[EntryId] {
        slot(&self.index.entries_by_edition, edition.index())
    }

    pub fn entries_of_team(&self, team: TeamId) -> &[EntryId] {
        slot(&self.index.entries_by_team, team.index())
    }

    pub fn fixtures_of(&self, edition: EditionId) -> &[FixtureId] {
        slot(&self.index.fixtures_by_edition, edition.index())
    }

    pub fn outcomes_of(&self, edition: EditionId) -> &[OutcomeId] {
        slot(&self.index.outcomes_by_edition, edition.index())
    }

    /// Teams of an edition, in entry order.
    pub fn teams_in_edition(&self, edition: EditionId) -> impl Iterator<Item = TeamId> + '_ {
        self.entries_of(edition)
            .iter()
            .map(|e| self.entries[e.index()].team)
    }

    pub fn edition_of(&self, competition: CompetitionId, season: SeasonId) -> Option<EditionId> {
        self.editions_of_season(season)
            .iter()
            .copied()
            .find(|e| self.editions[e.index()].competition == competition)
    }

    /// The season of `nation` that covers `on`.
    pub fn season_at(&self, nation: NationId, on: Date) -> Option<SeasonId> {
        self.seasons_of(nation).iter().copied().find(|s| {
            let s = &self.seasons[s.index()];
            s.start <= on && on <= s.end
        })
    }

    /// The league edition `team` takes part in on `on`: dated membership.
    pub fn league_at(&self, team: TeamId, on: Date) -> Option<EditionId> {
        self.entries_of_team(team)
            .iter()
            .map(|e| self.entries[e.index()].edition)
            .find(|e| {
                let edition = &self.editions[e.index()];
                let season = &self.seasons[edition.season.index()];
                self.competitions[edition.competition.index()].kind == CompetitionKind::League
                    && season.start <= on
                    && on <= season.end
            })
    }

    pub fn home_stadium(&self, team: TeamId) -> StadiumId {
        self.clubs[self.teams[team.index()].club.index()].stadium
    }

    pub fn nation_of_team(&self, team: TeamId) -> NationId {
        let club = &self.clubs[self.teams[team.index()].club.index()];
        self.cities[club.city.index()].nation
    }

    /// Biggest stadium among the clubs of `nation`; the lowest id on a tie.
    /// Panics if the nation has no club.
    pub fn national_stadium(&self, nation: NationId) -> StadiumId {
        // shortcut: scans every club, called once per final; index it if it gets hot
        self.clubs
            .iter()
            .filter(|c| self.cities[c.city.index()].nation == nation)
            .map(|c| c.stadium)
            .min_by_key(|s| (Reverse(self.stadiums[s.index()].capacity), *s))
            .expect("national_stadium: the nation has no club")
    }
}

/// An index row, empty when the table has grown past the index (rows pushed without `add_*`).
fn slot<T>(groups: &[Vec<T>], key: usize) -> &[T] {
    groups.get(key).map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use ofm_core::Date;

    use crate::ids::*;
    use crate::model::*;
    use crate::world::{World, tiny_world};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    fn season(w: &mut World, start: Date, end: Date) -> SeasonId {
        w.add_season(Season {
            nation: NationId(0),
            start,
            end,
            closed: false,
            synthetic: false,
        })
    }

    #[test]
    fn competition_rows_feed_their_indexes() {
        let mut w = tiny_world();
        let s = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
        let e = w.add_edition(Edition {
            competition: CompetitionId(0),
            season: s,
        });
        let entry = w.add_entry(Entry {
            team: TeamId(0),
            edition: e,
            round: 1,
            seed: 1,
        });
        let o = w.add_outcome(Outcome {
            team: TeamId(0),
            edition: e,
            position: 1,
            reason: Reason::Stay,
        });
        assert_eq!(
            (w.seasons_of(NationId(0)), w.editions_of_season(s)),
            (&[s][..], &[e][..])
        );
        assert_eq!(
            (
                w.entries_of(e),
                w.entries_of_team(TeamId(0)),
                w.outcomes_of(e)
            ),
            (&[entry][..], &[entry][..], &[o][..])
        );
        assert_eq!(w.edition_of(CompetitionId(0), s), Some(e));
        assert_eq!(w.competitions_of(NationId(0)), &[CompetitionId(0)]);
        assert_eq!(w.teams_in_edition(e).collect::<Vec<_>>(), [TeamId(0)]);
        let before = w.clone();
        w.rebuild_indexes();
        assert_eq!(w, before);
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn league_at_answers_dated_membership() {
        let mut w = tiny_world();
        let s1 = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
        let s2 = season(&mut w, d(2027, 7, 1), d(2028, 6, 30));
        let e1 = w.add_edition(Edition {
            competition: CompetitionId(0),
            season: s1,
        });
        let e2 = w.add_edition(Edition {
            competition: CompetitionId(0),
            season: s2,
        });
        for e in [e1, e2] {
            w.add_entry(Entry {
                team: TeamId(0),
                edition: e,
                round: 1,
                seed: 1,
            });
        }
        assert_eq!(w.league_at(TeamId(0), d(2027, 3, 12)), Some(e1));
        assert_eq!(w.league_at(TeamId(0), d(2027, 7, 1)), Some(e2));
        assert_eq!(w.league_at(TeamId(0), d(2026, 6, 30)), None);
        assert_eq!(w.season_at(NationId(0), d(2027, 7, 1)), Some(s2));
    }

    #[test]
    fn league_at_ignores_cups() {
        let mut w = tiny_world();
        w.competitions[0].kind = CompetitionKind::Cup;
        w.rebuild_indexes();
        let s = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
        let e = w.add_edition(Edition {
            competition: CompetitionId(0),
            season: s,
        });
        w.add_entry(Entry {
            team: TeamId(0),
            edition: e,
            round: 1,
            seed: 1,
        });
        assert_eq!(w.league_at(TeamId(0), d(2027, 3, 12)), None);
    }

    #[test]
    fn detects_inconsistent_fixtures() {
        let fixture = |w: &mut World, date, home, score| {
            let s = season(w, d(2026, 7, 1), d(2027, 6, 30));
            let e = w.add_edition(Edition {
                competition: CompetitionId(0),
                season: s,
            });
            for team in [TeamId(0), TeamId(1)] {
                w.add_entry(Entry {
                    team,
                    edition: e,
                    round: 1,
                    seed: 1,
                });
            }
            w.add_fixture(Fixture {
                edition: e,
                round: 1,
                leg: 1,
                date,
                home,
                away: TeamId(0),
                venue: StadiumId(0),
                score,
            });
        };
        let played = Some(Score {
            home: 1,
            away: 0,
            extra: None,
            penalties: None,
        });
        // tiny_world: today = 2026-07-01; a second team is added for the valid cases
        for (date, home, score, problem) in [
            (
                d(2026, 8, 1),
                TeamId(1),
                played,
                "score incohérent avec la date",
            ),
            (d(2027, 8, 1), TeamId(1), None, "date hors saison"),
            (d(2026, 8, 1), TeamId(0), None, "équipe contre elle-même"),
        ] {
            let mut w = tiny_world();
            w.teams.push(Team {
                club: ClubId(0),
                kind: TeamKind::Under19,
                league: None,
            });
            w.rebuild_indexes();
            fixture(&mut w, date, home, score);
            assert_eq!(w.validate().unwrap_err().problem, problem);
        }
    }

    #[test]
    fn detects_team_outside_the_edition() {
        let mut w = tiny_world();
        w.teams.push(Team {
            club: ClubId(0),
            kind: TeamKind::Under19,
            league: None,
        });
        w.rebuild_indexes();
        let s = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
        let e = w.add_edition(Edition {
            competition: CompetitionId(0),
            season: s,
        });
        w.add_entry(Entry {
            team: TeamId(0),
            edition: e,
            round: 1,
            seed: 1,
        });
        w.add_fixture(Fixture {
            edition: e,
            round: 1,
            leg: 1,
            date: d(2026, 8, 1),
            home: TeamId(0),
            away: TeamId(1),
            venue: StadiumId(0),
            score: None,
        });
        assert_eq!(
            w.validate().unwrap_err().problem,
            "équipe hors de l'édition"
        );
    }

    #[test]
    fn detects_edition_of_another_nation() {
        let mut w = tiny_world();
        let s = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
        w.nations.push(w.nations[0].clone());
        w.competitions.push(Competition {
            nation: NationId(1),
            ..w.competitions[0].clone()
        });
        w.rebuild_indexes();
        w.add_edition(Edition {
            competition: CompetitionId(1),
            season: s,
        });
        assert_eq!(w.validate().unwrap_err().problem, "nation différente");
    }

    #[test]
    fn score_total_adds_extra_time() {
        let s = Score {
            home: 1,
            away: 1,
            extra: Some((1, 0)),
            penalties: Some((4, 3)),
        };
        assert_eq!(s.total(), (2, 1));
    }

    #[test]
    fn national_stadium_is_the_biggest_then_the_lowest_id() {
        let mut w = tiny_world();
        for capacity in [30_000, 30_000, 10_000] {
            let id = StadiumId::from_index(w.stadiums.len());
            w.stadiums.push(Stadium {
                capacity,
                ..w.stadiums[0].clone()
            });
            w.clubs.push(Club {
                stadium: id,
                ..w.clubs[0].clone()
            });
        }
        assert_eq!(w.national_stadium(NationId(0)), StadiumId(1));
    }
}
