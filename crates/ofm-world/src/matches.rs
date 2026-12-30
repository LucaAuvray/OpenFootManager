//! What is kept of the matches played: the sheets of the last days, every player's season, the
//! suspensions to serve.

use ofm_core::Date;
use ofm_rules::{Attr, Call, Decision, ELEVEN, MAX_SQUAD, Orders, Weather};
use serde::{Deserialize, Serialize};

use crate::ids::*;
use crate::model::*;
use crate::world::{IntegrityError, World, ensure};

/// A team as it was sent out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamSheet {
    /// Index into the formations of `World::rules`.
    pub formation: u8,
    pub orders: Orders,
    /// The role of each place: a row of the roles plus one, 0 for that of the formation.
    pub roles: [u8; ELEVEN],
    /// How many of the places below are filled.
    pub count: u8,
    /// The starters in the order of the formation, then the bench.
    pub players: [PersonId; MAX_SQUAD],
    /// Energy of each at kick-off, in per cent.
    pub energy: [u8; MAX_SQUAD],
    /// Risk of injury of each, in per cent of the usual one.
    pub risk: [u8; MAX_SQUAD],
    /// The injury each may have again: its row in the rules plus one, 0 for none.
    pub weak: [u8; MAX_SQUAD],
    /// What the dressing room adds to the skills of all, in hundredths of a point.
    pub spirit: i8,
    /// How far the mood of each is from the usual one, in steps, from -3 to 3.
    pub drive: [i8; MAX_SQUAD],
}

impl TeamSheet {
    pub fn players(&self) -> &[PersonId] {
        &self.players[..usize::from(self.count)]
    }
}

/// Everything chosen before a match: with it, the match can be played again as it was.
/// The attributes are not in it: `World::attrs_on` finds those of the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSheet {
    pub fixture: FixtureId,
    pub referee: Option<PersonId>,
    pub weather: Weather,
    /// Home, then away.
    pub teams: [TeamSheet; 2],
    /// Fingerprint of the trace: a replay that finds it is the same match.
    pub fingerprint: u32,
}

/// An attribute that went up or down, after the matches of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub on: Date,
    pub person: PersonId,
    pub attr: Attr,
    pub by: i8,
}

/// What a player did for a team in an edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSeason {
    pub person: PersonId,
    pub team: TeamId,
    pub edition: EditionId,
    pub matches: u16,
    pub starts: u16,
    pub minutes: u16,
    pub goals: u16,
    pub assists: u16,
    pub yellows: u16,
    pub reds: u16,
    /// Sum of his ratings, in hundredths.
    pub ratings: u32,
    /// Dropped when the season closes: only the lines above are history.
    pub detail: Option<SeasonDetail>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonDetail {
    /// Odds of a goal of his shots, in thousandths.
    pub expected: u32,
    pub shots: u16,
    pub on_target: u16,
    pub passes: u16,
    pub completed: u16,
    pub key_passes: u16,
    pub dribbles: u16,
    pub tackles: u16,
    pub interceptions: u16,
    pub fouls: u16,
    pub offsides: u16,
    /// Goalkeeper.
    pub saves: u16,
    pub conceded: u16,
    pub clean_sheets: u16,
    /// Yellow cards that count towards a suspension, and the phase they were shown in.
    pub cautions: u8,
    pub caution_phase: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BanReason {
    /// This many yellow cards.
    Cautions(u8),
    SecondYellow,
    Red,
}

/// A suspension not served yet; the row goes once it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ban {
    pub person: PersonId,
    /// The match of the card: it is served in the same kind of competition.
    pub fixture: FixtureId,
    /// Matches left to miss.
    pub matches: u8,
    pub reason: BanReason,
}

impl World {
    /// Sheets are added in the order of play: by date, then by fixture.
    pub fn add_sheet(&mut self, sheet: MatchSheet) {
        let key = |s: &MatchSheet| (self.fixtures[s.fixture.index()].date, s.fixture);
        debug_assert!(
            self.sheets
                .last()
                .is_none_or(|last| key(last) < key(&sheet))
        );
        self.sheets.push(sheet);
    }

    pub fn sheet_of(&self, fixture: FixtureId) -> Option<&MatchSheet> {
        let key = |f: FixtureId| (self.fixtures[f.index()].date, f);
        let found = self
            .sheets
            .binary_search_by_key(&key(fixture), |s| key(s.fixture));
        found.ok().map(|i| &self.sheets[i])
    }

    /// The attributes a player had for the matches of `day`: today's, less what changed since.
    /// Exact for the players of the sheets still kept.
    pub fn attrs_on(&self, person: PersonId, day: Date) -> [u8; Attr::COUNT] {
        let mut attrs = self.persons[person.index()].attrs;
        let mut later = &self.changes[self.changes.partition_point(|c| c.on < day)..];
        while let Some(first) = later.first() {
            let (same_day, next) = later.split_at(later.partition_point(|c| c.on == first.on));
            let his = &same_day[same_day.partition_point(|c| c.person < person)..];
            for c in his.iter().take_while(|c| c.person == person) {
                let value = &mut attrs[c.attr as usize];
                *value = value.wrapping_sub(c.by as u8);
            }
            later = next;
        }
        attrs
    }

    /// Drops the sheets of the matches played before `day`, and the changes no other needs.
    pub fn forget_sheets_before(&mut self, day: Date) {
        let old = self.changes.partition_point(|c| c.on < day);
        self.changes.drain(..old);
        let old = (self.sheets).partition_point(|s| self.fixtures[s.fixture.index()].date < day);
        self.sheets.drain(..old);
        let old = (self.decisions).partition_point(|(f, _)| self.fixtures[f.index()].date < day);
        self.decisions.drain(..old);
    }

    /// What humans asked for during a match, in order.
    pub fn decisions_of(&self, fixture: FixtureId) -> &[(FixtureId, Decision)] {
        let key = |f: FixtureId| (self.fixtures[f.index()].date, f);
        let first = (self.decisions).partition_point(|(f, _)| key(*f) < key(fixture));
        let his = &self.decisions[first..];
        &his[..his.partition_point(|(f, _)| *f == fixture)]
    }

    /// Adds a decision after those of the same match made before it, or at the same moment.
    pub fn add_decision(&mut self, fixture: FixtureId, decision: Decision) {
        let key = |f: FixtureId, clock| (self.fixtures[f.index()].date, f, clock);
        let last = key(fixture, decision.clock);
        let at = (self.decisions).partition_point(|(f, d)| key(*f, d.clock) <= last);
        self.decisions.insert(at, (fixture, decision));
    }

    /// The row of a player for a team in an edition, opened if there is none.
    pub fn open_player_season(
        &mut self,
        person: PersonId,
        team: TeamId,
        edition: EditionId,
    ) -> PlayerSeasonId {
        if let Some(id) = self.player_season(person, team, edition) {
            return id;
        }
        let id = PlayerSeasonId::from_index(self.player_seasons.len());
        self.index.player_seasons_by_person[person.index()].push(id);
        self.index.player_seasons_by_edition[edition.index()].push(id);
        self.player_seasons.push(PlayerSeason {
            person,
            team,
            edition,
            matches: 0,
            starts: 0,
            minutes: 0,
            goals: 0,
            assists: 0,
            yellows: 0,
            reds: 0,
            ratings: 0,
            detail: Some(SeasonDetail::default()),
        });
        id
    }

    pub fn player_season(
        &self,
        person: PersonId,
        team: TeamId,
        edition: EditionId,
    ) -> Option<PlayerSeasonId> {
        // the latest rows first: that is where a season under way is
        self.player_seasons_of(person)
            .iter()
            .rev()
            .copied()
            .find(|id| {
                let row = &self.player_seasons[id.index()];
                row.edition == edition && row.team == team
            })
    }

    /// Career of a player, oldest rows first.
    pub fn player_seasons_of(&self, person: PersonId) -> &[PlayerSeasonId] {
        &self.index.player_seasons_by_person[person.index()]
    }

    pub fn player_seasons_in(&self, edition: EditionId) -> &[PlayerSeasonId] {
        &self.index.player_seasons_by_edition[edition.index()]
    }

    /// Puts the rows of a season that is over in order, by team, player and edition, in the places
    /// they had together: side by side, what a player did takes far less room in a save.
    pub fn sort_player_seasons(&mut self, season: SeasonId) {
        let editions = self.editions_of_season(season).to_vec();
        let index = &mut self.index;
        let mut places: Vec<PlayerSeasonId> = (editions.iter())
            .flat_map(|e| std::mem::take(&mut index.player_seasons_by_edition[e.index()]))
            .collect();
        places.sort_unstable();
        let mut rows: Vec<PlayerSeason> = (places.iter())
            .map(|id| self.player_seasons[id.index()].clone())
            .collect();
        rows.sort_unstable_by_key(|r| (r.team, r.person, r.edition));
        for row in &rows {
            index.player_seasons_by_person[row.person.index()]
                .retain(|id| places.binary_search(id).is_err());
        }
        for (&id, row) in places.iter().zip(rows) {
            index.player_seasons_by_edition[row.edition.index()].push(id);
            let career = &mut index.player_seasons_by_person[row.person.index()];
            career.insert(career.partition_point(|other| *other < id), id);
            self.player_seasons[id.index()] = row;
        }
    }

    /// Suspensions of a player, in the order they were pronounced.
    pub fn bans_of(&self, person: PersonId) -> &[Ban] {
        let start = self.bans.partition_point(|b| b.person < person);
        let len = self.bans[start..].partition_point(|b| b.person == person);
        &self.bans[start..start + len]
    }

    pub fn add_ban(&mut self, ban: Ban) {
        let at = self.bans.partition_point(|b| b.person <= ban.person);
        self.bans.insert(at, ban);
    }

    /// Some of those who have played coach now.
    fn has_played(&self, p: PersonId) -> bool {
        let role = self.persons.get(p.index()).map(|person| person.role);
        matches!(
            role,
            Some(Role::Player | Role::Retired | Role::Staff(Job::HeadCoach))
        )
    }

    /// What a sheet says of the teams, whatever its match.
    pub(crate) fn check_sheet(
        &self,
        s: &MatchSheet,
        table: &'static str,
        i: usize,
    ) -> Result<(), IntegrityError> {
        ensure(
            s.referee.is_none_or(|p| {
                (self.persons.get(p.index())).is_some_and(|r| r.role == Role::Referee)
            }),
            table,
            i,
            "arbitre inconnu",
        )?;
        for t in &s.teams {
            ensure(
                usize::from(t.formation) < self.rules.tactics.formations.len(),
                table,
                i,
                "formation inconnue",
            )?;
            ensure(
                usize::from(t.count) <= MAX_SQUAD,
                table,
                i,
                "trop de joueurs",
            )?;
            ensure(
                t.players().iter().all(|&p| self.has_played(p)),
                table,
                i,
                "joueur inconnu",
            )?;
            ensure(
                t.energy.iter().all(|&e| e <= 100),
                table,
                i,
                "énergie hors bornes",
            )?;
            ensure(t.orders.in_range(), table, i, "consigne hors de -2..=2")?;
            let roles = self.rules.tactics.roles.len();
            ensure(
                t.roles.iter().all(|r| usize::from(*r) <= roles),
                table,
                i,
                "rôle inconnu",
            )?;
            ensure(
                t.drive.iter().all(|d| (-3..=3).contains(d)),
                table,
                i,
                "élan hors de -3..=3",
            )?;
            let ailments = self.rules.matches.ailments.len();
            ensure(
                t.weak.iter().all(|&w| usize::from(w) <= ailments),
                table,
                i,
                "blessure inconnue",
            )?;
        }
        let mut on_sheet: Vec<PersonId> =
            (s.teams.iter().flat_map(|t| t.players()).copied()).collect();
        on_sheet.sort_unstable();
        ensure(
            on_sheet.windows(2).all(|w| w[0] != w[1]),
            table,
            i,
            "joueur en double",
        )?;
        Ok(())
    }

    /// Sheets, seasons and suspensions. Reads no index: it runs before they exist.
    pub(crate) fn validate_matches(&self) -> Result<(), IntegrityError> {
        let player = |p: PersonId| self.has_played(p);
        let played = |f: FixtureId| self.fixtures.get(f.index()).filter(|f| f.score.is_some());
        let mut last = None;
        for (i, s) in self.sheets.iter().enumerate() {
            let fixture = played(s.fixture);
            ensure(fixture.is_some(), "sheets", i, "match inconnu ou non joué")?;
            let key = fixture.map(|f| (f.date, s.fixture));
            ensure(last < key, "sheets", i, "feuilles en désordre")?;
            last = key;
            self.check_sheet(s, "sheets", i)?;
        }
        let mut last = None;
        for (i, (f, d)) in self.decisions.iter().enumerate() {
            let fixture = self.fixtures.get(f.index());
            ensure(fixture.is_some(), "decisions", i, "match inconnu")?;
            let key = fixture.map(|fixture| (fixture.date, *f, d.clock));
            ensure(last <= key, "decisions", i, "décisions en désordre")?;
            last = key;
            let sound = match d.call {
                Call::Orders(orders) => orders.in_range(),
                Call::Change { off, on } => usize::from(off.max(on)) < MAX_SQUAD,
                Call::Assistant(_) => true,
            };
            ensure(d.side < 2 && sound, "decisions", i, "décision impossible")?;
        }
        for (i, c) in self.changes.iter().enumerate() {
            ensure(player(c.person), "changes", i, "joueur inconnu")?;
            ensure(
                i == 0 || {
                    let above = &self.changes[i - 1];
                    (above.on, above.person) <= (c.on, c.person)
                },
                "changes",
                i,
                "changements en désordre",
            )?;
        }
        let mut keys = Vec::with_capacity(self.player_seasons.len());
        for (i, r) in self.player_seasons.iter().enumerate() {
            ensure(player(r.person), "player_seasons", i, "joueur inconnu")?;
            ensure(
                r.team.index() < self.teams.len(),
                "player_seasons",
                i,
                "équipe inconnue",
            )?;
            ensure(
                r.edition.index() < self.editions.len(),
                "player_seasons",
                i,
                "édition inconnue",
            )?;
            keys.push((r.person, r.edition, r.team));
        }
        keys.sort_unstable();
        let double = keys.windows(2).position(|w| w[0] == w[1]);
        ensure(
            double.is_none(),
            "player_seasons",
            double.unwrap_or(0),
            "ligne en double",
        )?;
        for (i, b) in self.bans.iter().enumerate() {
            ensure(player(b.person), "bans", i, "joueur inconnu")?;
            ensure(
                played(b.fixture).is_some(),
                "bans",
                i,
                "match inconnu ou non joué",
            )?;
            ensure(b.matches > 0, "bans", i, "suspension déjà purgée")?;
            ensure(
                i == 0 || self.bans[i - 1].person <= b.person,
                "bans",
                i,
                "suspensions en désordre",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{from_bytes, to_bytes};
    use crate::world::played_world;

    #[test]
    fn a_world_with_matches_survives_a_save() {
        let w = played_world();
        assert_eq!(w.validate(), Ok(()));
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
    }

    #[test]
    fn sheets_are_found_then_forgotten() {
        let mut w = played_world();
        let (first, second) = (FixtureId(0), FixtureId(1));
        assert_eq!(w.sheet_of(first).unwrap().fixture, first);
        assert_eq!(w.sheet_of(second).unwrap().fixture, second);
        let day = w.fixtures[1].date;
        w.forget_sheets_before(day);
        assert_eq!(w.sheet_of(first), None);
        assert_eq!(w.sheet_of(second).unwrap().fixture, second);
    }

    #[test]
    fn decisions_stay_in_order_and_go_with_the_sheets() {
        let mut w = played_world();
        let (first, second) = (FixtureId(0), FixtureId(1));
        let made = |clock, side, yes| Decision {
            clock,
            side,
            call: Call::Assistant(yes),
        };
        w.add_decision(second, made(50, 0, true));
        w.add_decision(first, made(300, 1, true));
        w.add_decision(first, made(20, 0, false));
        w.add_decision(first, made(300, 0, false));
        let of = |w: &World, f| w.decisions_of(f).iter().map(|d| d.1).collect::<Vec<_>>();
        let expected = [made(20, 0, false), made(300, 1, true), made(300, 0, false)];
        assert_eq!(of(&w, first), expected);
        assert_eq!(of(&w, second), [made(50, 0, true)]);
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
        w.forget_sheets_before(w.fixtures[1].date);
        assert_eq!(w.decisions.len(), 1);
        w.decisions[0].1.side = 2;
        assert_eq!(w.validate().unwrap_err().problem, "décision impossible");
        w.decisions[0].1 = made(60, 0, true);
        w.decisions.push((second, made(50, 0, true)));
        assert_eq!(w.validate().unwrap_err().problem, "décisions en désordre");
        w.decisions[1].0 = FixtureId(99);
        assert_eq!(w.validate().unwrap_err().problem, "match inconnu");
    }

    #[test]
    fn a_past_match_finds_the_attributes_of_its_day() {
        let mut w = played_world();
        let day = |n| w.fixtures[0].date.add_days(n);
        let (first, second) = (day(3), day(10));
        let change = |on, person, attr, by| Change {
            on,
            person: PersonId(person),
            attr,
            by,
        };
        w.changes = vec![
            change(first, 0, Attr::Pace, 1),
            change(first, 2, Attr::Pace, 1),
            change(first, 2, Attr::Passing, 1),
            change(first, 2, Attr::Passing, 1),
            change(second, 2, Attr::Pace, -1),
            change(second, 3, Attr::Balance, 1),
        ];
        w.persons[3].role = Role::Player;
        let now = w.persons[2].attrs;
        let pace_and_passing = |w: &World, on| {
            let attrs = w.attrs_on(PersonId(2), on);
            let gap = |a: Attr| i32::from(attrs[a as usize]) - i32::from(now[a as usize]);
            assert_eq!(gap(Attr::Balance), 0);
            (gap(Attr::Pace), gap(Attr::Passing))
        };
        assert_eq!(pace_and_passing(&w, second.add_days(1)), (0, 0));
        assert_eq!(
            pace_and_passing(&w, second),
            (1, 0),
            "avant le bilan du soir"
        );
        assert_eq!(pace_and_passing(&w, first.add_days(1)), (1, 0));
        assert_eq!(pace_and_passing(&w, first), (0, -2));
        w.sheets.clear(); // their referee is now a player
        assert_eq!(w.validate(), Ok(()));
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
        w.forget_sheets_before(second);
        assert_eq!(w.changes.len(), 2);
        w.changes.swap(0, 1);
        assert_eq!(w.validate().unwrap_err().table, "changes");
    }

    #[test]
    fn a_closed_season_is_put_in_order_in_the_places_it_had() {
        let mut w = played_world();
        w.player_seasons.clear();
        w.rebuild_indexes();
        let cup = w.add_edition(w.editions[0].clone());
        let season = w.add_season(w.seasons[0].clone());
        let next = w.add_edition(Edition {
            season,
            ..w.editions[0]
        });
        let league = EditionId(0);
        for (person, team, edition) in [
            (2, 1, league),
            (0, 0, next),
            (1, 0, cup),
            (0, 0, league),
            (2, 1, cup),
            (1, 0, league),
        ] {
            let id = w.open_player_season(PersonId(person), TeamId(team), edition);
            w.player_seasons[id.index()].goals = (person * 10 + edition.0) as u16;
        }
        w.sort_player_seasons(SeasonId(0));
        let rows: Vec<_> = (w.player_seasons.iter())
            .map(|r| (r.person.0, r.team.0, r.edition, u32::from(r.goals)))
            .collect();
        let row =
            |person, team, edition: EditionId| (person, team, edition, person * 10 + edition.0);
        assert_eq!(
            rows,
            [
                row(0, 0, league),
                row(0, 0, next), // of another season: it does not move
                row(1, 0, league),
                row(1, 0, cup),
                row(2, 1, league),
                row(2, 1, cup),
            ]
        );
        let mut rebuilt = w.clone();
        rebuilt.rebuild_indexes();
        assert_eq!(rebuilt, w);
    }

    #[test]
    fn a_player_has_one_row_per_team_and_edition() {
        let mut w = played_world();
        let rows = w.player_seasons.len();
        let id = w.open_player_season(PersonId(0), TeamId(0), EditionId(0));
        assert_eq!(w.player_seasons.len(), rows);
        w.player_seasons[id.index()].goals = 3;
        let other = w.open_player_season(PersonId(0), TeamId(1), EditionId(0));
        assert_ne!(id, other);
        assert_eq!(w.player_seasons_of(PersonId(0)), [id, other]);
        assert_eq!(w.player_seasons_in(EditionId(0)).len(), rows + 1);
        assert_eq!(w.player_seasons[id.index()].goals, 3);
        let mut rebuilt = w.clone();
        rebuilt.rebuild_indexes();
        assert_eq!(rebuilt, w);
    }

    #[test]
    fn bans_are_kept_by_player_in_order() {
        let mut w = played_world();
        w.bans.clear();
        let ban = |person, reason| Ban {
            person: PersonId(person),
            fixture: FixtureId(0),
            matches: 1,
            reason,
        };
        for b in [
            ban(2, BanReason::Red),
            ban(0, BanReason::Cautions(5)),
            ban(2, BanReason::SecondYellow),
        ] {
            w.add_ban(b);
        }
        assert_eq!(w.bans_of(PersonId(0)), [ban(0, BanReason::Cautions(5))]);
        assert_eq!(
            w.bans_of(PersonId(2)),
            [ban(2, BanReason::Red), ban(2, BanReason::SecondYellow)]
        );
        assert!(w.bans_of(PersonId(3)).is_empty());
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn broken_rows_are_refused() {
        let refusal = |change: fn(&mut World)| {
            let mut w = played_world();
            change(&mut w);
            let e = w.validate().unwrap_err();
            (e.table, e.problem)
        };
        let referee_is_a_player: fn(&mut World) = |w| w.sheets[0].referee = Some(PersonId(0));
        for (change, table, problem) in [
            (
                (|w| w.sheets[0].fixture = FixtureId(99)) as fn(&mut World),
                "sheets",
                "match inconnu ou non joué",
            ),
            (|w| w.sheets.swap(0, 1), "sheets", "feuilles en désordre"),
            (referee_is_a_player, "sheets", "arbitre inconnu"),
            (
                |w| w.sheets[0].teams[0].formation = 250,
                "sheets",
                "formation inconnue",
            ),
            (
                |w| w.sheets[0].teams[0].count = 27,
                "sheets",
                "trop de joueurs",
            ),
            (
                |w| w.sheets[0].teams[1].players[0] = PersonId(9_999),
                "sheets",
                "joueur inconnu",
            ),
            (
                |w| w.sheets[0].teams[1].players[0] = w.sheets[0].teams[0].players[0],
                "sheets",
                "joueur en double",
            ),
            (
                |w| w.sheets[0].teams[1].energy[0] = 101,
                "sheets",
                "énergie hors bornes",
            ),
            (
                |w| w.sheets[0].teams[1].orders.tempo = 3,
                "sheets",
                "consigne hors de -2..=2",
            ),
            (
                |w| w.player_seasons[0].person = PersonId(1),
                "player_seasons",
                "joueur inconnu",
            ),
            (
                |w| w.player_seasons[0].team = TeamId(9),
                "player_seasons",
                "équipe inconnue",
            ),
            (
                |w| w.player_seasons[0].edition = EditionId(9),
                "player_seasons",
                "édition inconnue",
            ),
            (
                |w| w.player_seasons.push(w.player_seasons[0].clone()),
                "player_seasons",
                "ligne en double",
            ),
            (|w| w.bans[0].matches = 0, "bans", "suspension déjà purgée"),
            (
                |w| w.bans[0].fixture = FixtureId(9),
                "bans",
                "match inconnu ou non joué",
            ),
            (
                |w| w.persons[0].energy = 1_001,
                "persons",
                "énergie hors bornes",
            ),
        ] {
            assert_eq!(refusal(change), (table, problem));
        }
    }
}
