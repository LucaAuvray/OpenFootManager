//! Season, edition, entry, fixture and outcome tables: growth, indexes and dated queries.

use std::cmp::Reverse;

use ofm_core::Date;
use ofm_rules::{SupercupFormat, SupercupRules, cup_shape};

use crate::ids::*;
use crate::model::*;
use crate::world::World;

impl World {
    // Panics on an out-of-range reference, like `rebuild_indexes`: validate untrusted data first.
    // Each `add_*` pushes the row and its index entries together, so indexes never lag the tables.

    pub fn add_season(&mut self, s: Season) -> SeasonId {
        let id = SeasonId::from_index(self.seasons.len());
        match s.nation {
            Some(nation) => self.index.seasons_by_nation[nation.index()].push(id),
            None if s.international => self.index.international_seasons.push(id),
            None => self.index.continental_seasons.push(id),
        }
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
        self.index.player_seasons_by_edition.push(Vec::new());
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
        self.index.fixtures_by_team[f.home.index()].push(id);
        self.index.fixtures_by_team[f.away.index()].push(id);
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

    /// The nations with competitions of their own. The others are only where people come from.
    pub fn nations_in_play(&self) -> impl Iterator<Item = NationId> + '_ {
        let all = (0..self.nations.len()).map(NationId::from_index);
        all.filter(|n| !self.competitions_of(*n).is_empty())
    }

    /// Nation of a national season. Panics on a continental one.
    pub fn season_nation(&self, season: SeasonId) -> NationId {
        self.seasons[season.index()]
            .nation
            .expect("a national season")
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
        match self.teams[team.index()].owner {
            Owner::Club(club) => self.clubs[club.index()].stadium,
            Owner::Nation(nation) => self.national_stadium(nation),
        }
    }

    pub fn city_of_team(&self, team: TeamId) -> CityId {
        match self.teams[team.index()].owner {
            Owner::Club(club) => self.clubs[club.index()].city,
            Owner::Nation(nation) => self.stadiums[self.national_stadium(nation).index()].city,
        }
    }

    pub fn nation_of_team(&self, team: TeamId) -> NationId {
        match self.teams[team.index()].owner {
            Owner::Club(club) => self.cities[self.clubs[club.index()].city.index()].nation,
            Owner::Nation(nation) => nation,
        }
    }

    /// The club whose reserves `team` is.
    pub fn parent_of(&self, team: TeamId) -> Option<ClubId> {
        match self.teams[team.index()].owner {
            Owner::Club(club) => self.clubs[club.index()].parent,
            Owner::Nation(_) => None,
        }
    }

    /// The teams of a division, spread over its groups: each in that of its region while it has room, the last ones
    /// where there is some.
    fn in_groups(&self, teams: &[TeamId], groups: usize) -> Vec<Vec<TeamId>> {
        if groups == 1 {
            return vec![teams.to_vec()];
        }
        let room = teams.len().div_ceil(groups);
        let mut split = vec![Vec::new(); groups];
        let mut left = Vec::new();
        for &team in teams {
            let region = self.clubs[self.teams[team.index()].club().index()].region;
            let own = usize::from(region).checked_sub(1);
            match own.and_then(|g| split.get_mut(g)) {
                Some(group) if group.len() < room => group.push(team),
                _ => left.push(team),
            }
        }
        for team in left {
            let group = split.iter_mut().find(|g| g.len() < room);
            group.expect("there is room for everybody").push(team);
        }
        split
    }

    /// Opens the season of `nation` starting in `year`: one edition per competition, in the order
    /// of `competitions_of`. `tiers[d]` holds the senior teams of division `d` (0 = top), its groups together;
    /// `previous` gives the supercup its participants. Play-off entries are added once the
    /// leagues are over; a decider edition is created when needed.
    pub fn open_season(
        &mut self,
        nation: NationId,
        year: i32,
        tiers: &[Vec<TeamId>],
        previous: Option<SeasonId>,
    ) -> SeasonId {
        let n = &self.nations[nation.index()];
        let model = &self.rules.calendars[usize::from(n.calendar)];
        let profile = &self.rules.profiles[usize::from(n.profile)];
        let (start, end) = (
            model.season_start.resolve(year),
            model.season_end.resolve(year),
        );
        let sizes: Vec<u32> = tiers.iter().map(|t| t.len() as u32).collect();
        let cup_rounds = cup_shape(&sizes, &profile.cup).entry_round;
        let supercup = previous.map_or_else(Vec::new, |s| {
            let (league, cup) = self.honours(s);
            supercup_teams(&league, &cup, &profile.supercup)
        });
        let supercup_round = profile.cup.supercup_round;
        // the numbers of a bracket, or of two pots, are those of tables, and who is engaged in Europe is not known yet: the
        // simulation enters these clubs
        let later = profile.cup.bracket.is_some()
            || profile.cup.pots.is_some()
            || profile.cup.continental_round.is_some();
        // the editions of a division are those of its groups, in order
        let mut leagues: Vec<_> = (tiers.iter().enumerate())
            .map(|(d, teams)| {
                self.in_groups(teams, profile.groups(d) as usize)
                    .into_iter()
            })
            .collect();
        let season = self.add_season(Season {
            nation: Some(nation),
            start,
            end,
            closed: false,
            international: false,
            synthetic: false,
        });
        for competition in self.competitions_of(nation).to_vec() {
            let c = &self.competitions[competition.index()];
            let tier = usize::from(c.tier);
            match c.kind {
                CompetitionKind::League => {
                    let group = leagues[tier - 1].next().expect("a league for each group");
                    let teams = group.into_iter().map(|t| (t, 1, tier as u16));
                    self.add_edition_with(competition, season, teams);
                }
                CompetitionKind::Cup if tier == 0 && !later => {
                    let mut entries = Vec::new();
                    for ((teams, &round), division) in tiers.iter().zip(&cup_rounds).zip(1..) {
                        for &t in teams.iter().filter(|t| self.parent_of(**t).is_none()) {
                            let late = supercup_round.filter(|_| supercup.contains(&t));
                            entries.push((t, late.unwrap_or(round), division));
                        }
                    }
                    self.add_edition_with(competition, season, entries);
                }
                CompetitionKind::Supercup if supercup.len() >= 2 => {
                    let teams = (1..).zip(&supercup).map(|(seed, &t)| (t, 1, seed));
                    self.add_edition_with(competition, season, teams);
                }
                // its clubs enter with its first draw, once the continental season is open
                CompetitionKind::Cup => self.add_edition_with(competition, season, []),
                // its clubs are known once the groups are over
                CompetitionKind::SecondStage => self.add_edition_with(competition, season, []),
                // `tier` is the upper division: both exist when the lower one, `tier + 1`, does
                CompetitionKind::Playoff | CompetitionKind::Playout if tier < tiers.len() => {
                    self.add_edition_with(competition, season, []);
                }
                _ => {}
            }
        }
        season
    }

    /// An edition and its entries, given as `(team, round, seed)`.
    fn add_edition_with(
        &mut self,
        competition: CompetitionId,
        season: SeasonId,
        entries: impl IntoIterator<Item = (TeamId, u8, u16)>,
    ) {
        let edition = self.add_edition(Edition {
            competition,
            season,
        });
        for (team, round, seed) in entries {
            self.add_entry(Entry {
                team,
                edition,
                round,
                seed,
                cards: 0,
            });
        }
    }

    /// Final standings of the top league and the cup of a season, best first; a cup has only
    /// its winner and finalist.
    fn honours(&self, season: SeasonId) -> (Vec<TeamId>, Vec<TeamId>) {
        let ranked = |kind, tier| {
            let edition = self.editions_of_season(season).iter().find(|e| {
                let c = &self.competitions[self.editions[e.index()].competition.index()];
                c.kind == kind && c.tier == tier
            });
            let mut rows: Vec<(u16, TeamId)> = edition
                .map_or(&[][..], |e| self.outcomes_of(*e))
                .iter()
                .map(|o| &self.outcomes[o.index()])
                .filter(|o| o.position > 0)
                .map(|o| (o.position, o.team))
                .collect();
            rows.sort_unstable();
            rows.into_iter().map(|(_, t)| t).collect()
        };
        (
            ranked(CompetitionKind::League, 1),
            ranked(CompetitionKind::Cup, 0),
        )
    }

    /// The ground of `nation`, or else the biggest one of its clubs; the lowest id on a tie.
    /// Panics if the nation has neither.
    pub fn national_stadium(&self, nation: NationId) -> StadiumId {
        if let Some(own) = self.nations[nation.index()].stadium {
            return own;
        }
        // shortcut: scans every club, called once per final; index it if it gets hot
        self.clubs
            .iter()
            .filter(|c| self.cities[c.city.index()].nation == nation)
            .map(|c| c.stadium)
            .min_by_key(|s| (Reverse(self.stadiums[s.index()].capacity), *s))
            .expect("national_stadium: the nation has no club")
    }
}

/// Supercup participants by seed, from the previous top league standings and cup (winner,
/// finalist): champion and cup winner (`Two`), or champion, runner-up, cup winner and cup
/// finalist (`Four`). A duplicate gives way to the next league position. Short of four distinct
/// clubs, the first two play; short of two, nobody.
fn supercup_teams(league: &[TeamId], cup: &[TeamId], rules: &SupercupRules) -> Vec<TeamId> {
    let instead = if rules.cup_finalist { cup } else { &[] };
    let wanted = match rules.format {
        SupercupFormat::Two => vec![league.first(), cup.first()],
        SupercupFormat::Four => vec![league.first(), league.get(1), cup.first(), cup.get(1)],
    };
    let mut teams: Vec<TeamId> = Vec::new();
    for want in wanted {
        let pick = want.copied().filter(|t| !teams.contains(t)).or_else(|| {
            let mut others = instead.iter().chain(league).copied();
            others.find(|t| !teams.contains(t))
        });
        teams.extend(pick);
    }
    let keep = match teams.len() {
        0 | 1 => 0,
        2 | 3 => 2,
        n => n,
    };
    teams.truncate(keep);
    teams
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
            nation: Some(NationId(0)),
            start,
            end,
            closed: false,
            international: false,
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
            cards: 0,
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
        w.open_accounts(s);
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
                cards: 0,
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
            cards: 0,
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
                    cards: 0,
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
                moved_from: None,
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
                owner: Owner::Club(ClubId(0)),
                kind: TeamKind::Under19,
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
            owner: Owner::Club(ClubId(0)),
            kind: TeamKind::Under19,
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
            cards: 0,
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
            moved_from: None,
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
            nation: Some(NationId(1)),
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
    fn supercup_replaces_duplicates_with_the_next_league_positions() {
        use super::supercup_teams;
        use ofm_rules::SupercupFormat::{Four, Two};
        use ofm_rules::SupercupRules;
        let [two, four] = [Two, Four].map(|format| SupercupRules {
            format,
            ..SupercupRules::default()
        });
        let [a, b, c, d, e, f] = [0, 1, 2, 3, 4, 5].map(TeamId);
        let league = [a, b, c, d];
        assert_eq!(supercup_teams(&league, &[e, f], &two), [a, e]);
        assert_eq!(supercup_teams(&league, &[a, f], &two), [a, b]); // doublé : le dauphin
        assert_eq!(supercup_teams(&league, &[e, f], &four), [a, b, e, f]);
        assert_eq!(supercup_teams(&league, &[b, c], &four), [a, b, c, d]);
        // three distinct clubs: played by the first two; fewer than two: no supercup
        assert_eq!(supercup_teams(&[a, b, c], &[b, a], &four), [a, b]);
        assert_eq!(supercup_teams(&[a], &[a], &four), []);
        assert_eq!(supercup_teams(&[a], &[a], &two), []);
        // the other finalist of the cup, when the rules say so
        let two = SupercupRules {
            cup_finalist: true,
            ..two
        };
        assert_eq!(supercup_teams(&league, &[a, f], &two), [a, f]);
        assert_eq!(supercup_teams(&league, &[e, f], &two), [a, e]);
        assert_eq!(supercup_teams(&league, &[a], &two), [a, b]);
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
