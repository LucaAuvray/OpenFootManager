//! What the people of a club think of each other: the seat of its coach, what players remember,
//! what they were promised, the coaches who left, and the managers played by humans.

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{Context, ELEVEN, Family, Life, MAX_SQUAD, Orders, Position, RuleSet, Weeks};
use serde::{Deserialize, Serialize};

use crate::economy::{Interest, Marks};
use crate::ids::*;
use crate::matches::MatchSheet;
use crate::model::*;
use crate::world::{IntegrityError, World, ensure};

/// Mood, trust, or the humour of the fans when nothing speaks for or against.
pub const NEUTRAL: u8 = 50;

/// A last chance: `wanted` points, `won` so far, in the `left` next matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub on: Date,
    pub left: u8,
    pub wanted: u8,
    pub won: u8,
}

/// The seat of the coach of a club: what its board asks for, and what it remembers of him.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    /// Place asked for in the league.
    pub goal: u8,
    /// Points more or less than expected lately, in hundredths.
    pub form: i16,
    /// Goodwill earned or spent on words and demands.
    pub credit: i8,
    pub fans: u8,
    /// Matches of the coach in charge, up to 255.
    pub matches: u8,
    pub notice: Option<Notice>,
    /// Last meeting of the squad, and last demand to the board.
    pub met: Date,
    pub asked: Date,
}

impl Default for Seat {
    fn default() -> Seat {
        Seat {
            goal: 1,
            form: 0,
            credit: 0,
            fans: NEUTRAL,
            matches: 0,
            notice: None,
            met: Date::default(),
            asked: Date::default(),
        }
    }
}

/// Something a player remembers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cause {
    Praise,
    Criticism,
    Comfort,
    /// Said of him by his coach to the press.
    Press,
    PromiseMade,
    PromiseKept,
    PromiseBroken,
    /// The coach keeps him out of the team, until he takes him back.
    SetAside,
    TakenBack,
    /// A friend or a leader was set aside.
    Friend,
    /// He asked to leave, until he changes his mind.
    WantsAway,
    /// His coach kept him from joining a better club.
    Blocked,
}

impl Cause {
    /// It lasts until it is withdrawn.
    pub fn lasts(self) -> bool {
        matches!(self, Cause::SetAside | Cause::WantsAway)
    }
}

/// An event that weighs on the mood of a player, and on what he thinks of his coach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Episode {
    pub person: PersonId,
    pub on: Date,
    pub cause: Cause,
    /// Points on the day it happened.
    pub by: i8,
}

impl Episode {
    /// What is left of it on `day`: it fades over `memory` days.
    pub fn weight(&self, day: Date, memory: u16) -> i32 {
        let left = i32::from(memory) - (day.days() - self.on.days());
        if self.cause.lasts() {
            self.by.into()
        } else {
            i32::from(self.by) * left.max(0) / i32::from(memory)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pledge {
    /// This share of the minutes, in per cent; those he played, out of those he could have.
    PlayingTime { share: u8, played: u16, of: u16 },
    /// His club lets him go.
    Leave,
}

/// Something a coach promised to a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Promise {
    pub person: PersonId,
    pub coach: PersonId,
    pub on: Date,
    pub until: Date,
    pub pledge: Pledge,
}

/// How a coach left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Exit {
    Sacked,
    /// A larger club came for him.
    Poached,
    /// His contract was not renewed.
    Expired,
    /// He stopped coaching.
    Retired,
    Resigned,
}

/// Why a board trusts its coach or not: points added to 50.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardMarks {
    pub results: i8,
    pub table: i8,
    pub support: i8,
    pub fans: i8,
    pub money: i8,
    pub credit: i8,
}

impl BoardMarks {
    pub fn all(&self) -> [i8; 6] {
        [
            self.results,
            self.table,
            self.support,
            self.fans,
            self.money,
            self.credit,
        ]
    }

    pub fn confidence(&self) -> u8 {
        let sum: i32 = self.all().map(i32::from).iter().sum();
        (i32::from(NEUTRAL) + sum).clamp(0, 100) as u8
    }
}

/// A coach who left a club, and what its board thought of him that day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Departure {
    pub on: Date,
    pub club: ClubId,
    pub person: PersonId,
    pub exit: Exit,
    pub marks: BoardMarks,
    pub next: Option<Appointment>,
}

/// The coach a club chose, and why: points that add up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appointment {
    pub on: Date,
    pub person: PersonId,
    pub skill: i8,
    /// He is better known than the club, or less.
    pub fame: i8,
    pub home: i8,
    /// He has no club to leave.
    pub free: i8,
    /// How the talks went.
    pub talk: i8,
}

impl Appointment {
    pub fn total(&self) -> i32 {
        [self.skill, self.fame, self.home, self.free, self.talk]
            .map(i32::from)
            .iter()
            .sum()
    }
}

/// A question of the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub context: Context,
    /// Which question of its topic.
    pub number: u8,
    /// The player it is about.
    pub about: Option<PersonId>,
    /// The reply given.
    pub answer: Option<u8>,
}

impl Question {
    /// What tells it apart from every other one.
    pub fn key(&self) -> u16 {
        1 + (self.context as u16) * 256 + u16::from(self.number)
    }
}

/// Questions asked in a row, at most.
pub const QUESTIONS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conference {
    /// The match it follows; none on the day a coach arrives.
    pub fixture: Option<FixtureId>,
    pub questions: [Option<Question>; QUESTIONS],
}

/// A coach played by a human.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manager {
    pub person: PersonId,
    pub press: Option<Conference>,
    /// Keys of the last questions asked, the latest first; 0 for none.
    pub asked: [u16; 16],
    /// None: his assistant picks the team.
    pub plan: Option<Plan>,
    /// How he has his team train, from the Monday each regime starts on, the oldest first: those of
    /// the last weeks, whose work still counts.
    pub regimes: Vec<Regime>,
    pub focus: Vec<Focus>,
    /// He sees to the transfers and the contracts himself; if not, his club does.
    pub recruits: bool,
    /// Offers for his players he has not answered.
    pub bids: Vec<Bid>,
    /// Players he wants to part with.
    pub listed: Vec<Listing>,
    /// Players on loan he will buy when the loan ends, at the price agreed.
    pub options: Vec<PersonId>,
    /// The injuries of his players over the last weeks, by day.
    pub infirmary: Vec<Hurt>,
    /// His match of today once it is under way: the teams no longer change, whatever others do.
    pub kick_off: Option<Box<MatchSheet>>,
    /// Sorted by player.
    pub reports: Vec<Report>,
    /// Players his scouts go to see every week.
    pub followed: Vec<PersonId>,
    /// Those who came back lately included.
    pub missions: Vec<Mission>,
}

/// What the scouts of a club made of a player they went to see.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub person: PersonId,
    /// The last time.
    pub on: Date,
    /// Matches.
    pub seen: u8,
    /// Thousandths of what there is to know, that day.
    pub learnt: u16,
    /// The day nothing worth knowing was left.
    pub done: Option<Date>,
}

/// Whom a scout is sent to look for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    pub competition: CompetitionId,
    pub position: Option<Position>,
    /// At most.
    pub age: Option<u8>,
    /// Weeks with matches.
    pub weeks: u8,
}

/// A scout away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mission {
    pub brief: Brief,
    pub since: Date,
    /// Weeks left.
    pub left: u8,
    /// Players he has seen, and the best of them.
    pub found: u16,
    pub best: Option<PersonId>,
    /// The day he came back.
    pub back: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hurt {
    /// The default date for whoever was out already when he took charge.
    pub on: Date,
    pub person: PersonId,
    /// First day he can play again.
    pub until: Date,
}

/// An offer of another club for a player of a human: what they and the player agree on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bid {
    pub on: Date,
    /// The last day to answer.
    pub until: Date,
    pub club: ClubId,
    pub person: PersonId,
    pub kind: ContractKind,
    pub fee: u32,
    pub wage: u32,
    pub end: Date,
    pub marks: Marks,
    pub interest: Interest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub person: PersonId,
    /// None: on loan.
    pub price: Option<u32>,
}

/// The weeks a human plans, from a Monday on; none when he leaves them to his staff again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regime {
    pub from: Date,
    pub weeks: Option<Weeks>,
}

/// The family of attributes a player works on alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    pub person: PersonId,
    pub family: Family,
    pub since: Date,
}

impl Manager {
    /// He leaves his club: nothing he decided there follows him.
    pub fn leave_club(&mut self) {
        *self = Manager {
            press: self.press,
            asked: self.asked,
            recruits: self.recruits,
            ..Manager::new(self.person)
        };
    }

    /// Someone who has not decided anything yet.
    pub fn new(person: PersonId) -> Manager {
        Manager {
            person,
            press: None,
            asked: [0; 16],
            plan: None,
            regimes: Vec::new(),
            focus: Vec::new(),
            recruits: false,
            bids: Vec::new(),
            listed: Vec::new(),
            options: Vec::new(),
            infirmary: Vec::new(),
            kick_off: None,
            reports: Vec::new(),
            followed: Vec::new(),
            missions: Vec::new(),
        }
    }
}

/// The team a human wants; his assistant fills the places he leaves and replaces who cannot play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Index into the formations of `World::rules`.
    pub formation: u8,
    pub orders: Orders,
    /// The role of each place: a row of the roles plus one, 0 for that of the formation.
    pub roles: [u8; ELEVEN],
    /// The starters in the order of the formation, then those he wants on the bench.
    pub players: [Option<PersonId>; MAX_SQUAD],
}

impl Plan {
    /// Whether it can be asked for: known formation and roles, orders in range, nobody twice.
    pub fn is_sound(&self, rules: &RuleSet) -> bool {
        let named: Vec<PersonId> = self.players.iter().copied().flatten().collect();
        let mut unique = named.clone();
        unique.sort_unstable();
        unique.dedup();
        usize::from(self.formation) < rules.tactics.formations.len()
            && (self.roles.iter()).all(|r| usize::from(*r) <= rules.tactics.roles.len())
            && self.orders.in_range()
            && unique.len() == named.len()
    }
}

/// Rows of `person` in a table sorted by person.
fn rows_of<T>(rows: &[T], person: PersonId, of: impl Fn(&T) -> PersonId) -> std::ops::Range<usize> {
    let first = rows.partition_point(|r| of(r) < person);
    first..first + rows[first..].partition_point(|r| of(r) == person)
}

impl World {
    pub fn seat(&self, club: ClubId) -> &Seat {
        &self.seats[club.index()]
    }

    /// The head coach of a club on a day, and his contract.
    pub fn head_coach(&self, club: ClubId, on: Date) -> Option<(PersonId, ContractId)> {
        let contracts = self.contracts_of_team(self.senior_team(club));
        contracts.iter().rev().find_map(|&id| {
            let c = &self.contracts[id.index()];
            let coach = self.persons[c.person.index()].role == Role::Staff(Job::HeadCoach);
            (coach && c.start <= on && on <= c.end).then_some((c.person, id))
        })
    }

    /// The formation a coach believes in, a row of those of the rules: drawn once among them, by how common they are.
    // shortcut: he never changes his mind, until something in the game may convince him
    pub fn taste_of(&self, coach: PersonId) -> usize {
        let tactics = &self.rules.tactics;
        let mut rng = Rng::substream(self.meta.seed, Stream::Taste, coach.0.into());
        tactics.taste(rng.below(tactics.popularity()))
    }

    /// The formation the squad of a club is built for: that of the human who coaches it, once he has chosen one,
    /// else that of its last coach run by the computer.
    pub fn system_of(&self, club: ClubId, on: Date) -> usize {
        let plan = (self.manager_of(club)).and_then(|m| self.managers[m].plan.as_ref());
        if let Some(plan) = plan {
            return plan.formation.into();
        }
        let contracts = self.contracts_of_team(self.senior_team(club));
        let mut coaches = contracts.iter().rev().filter_map(|id| {
            let c = &self.contracts[id.index()];
            let coach = self.persons[c.person.index()].role == Role::Staff(Job::HeadCoach);
            (coach && c.start <= on).then_some(c.person)
        });
        let human = |coach: &PersonId| self.managers.iter().any(|m| m.person == *coach);
        let last = (coaches.clone().find(|c| !human(c))).or_else(|| coaches.next());
        last.map_or(0, |coach| self.taste_of(coach))
    }

    /// The human who coaches a club today.
    pub fn manager_of(&self, club: ClubId) -> Option<usize> {
        if self.managers.is_empty() {
            return None;
        }
        let (coach, _) = self.head_coach(club, self.meta.today)?;
        self.managers.iter().position(|m| m.person == coach)
    }

    /// The human who sees to the transfers of a club himself.
    pub fn recruiter(&self, club: ClubId) -> Option<usize> {
        self.manager_of(club).filter(|m| self.managers[*m].recruits)
    }

    /// What a player remembers, the oldest first.
    pub fn episodes_of(&self, person: PersonId) -> &[Episode] {
        &self.episodes[rows_of(&self.episodes, person, |e| e.person)]
    }

    pub fn has_episode(&self, person: PersonId, cause: Cause) -> bool {
        self.episodes_of(person).iter().any(|e| e.cause == cause)
    }

    pub fn add_episode(&mut self, e: Episode) {
        let at = self.episodes.partition_point(|o| o.person <= e.person);
        self.episodes.insert(at, e);
    }

    /// Forgets the events of a kind of a player.
    pub fn drop_episodes(&mut self, person: PersonId, cause: Cause) {
        let rows = rows_of(&self.episodes, person, |e| e.person);
        let mut kept = self.episodes[rows.clone()].to_vec();
        kept.retain(|e| e.cause != cause);
        self.episodes.splice(rows, kept);
    }

    pub fn promises_of(&self, person: PersonId) -> &[Promise] {
        &self.promises[rows_of(&self.promises, person, |p| p.person)]
    }

    pub fn promises_of_mut(&mut self, person: PersonId) -> &mut [Promise] {
        let rows = rows_of(&self.promises, person, |p| p.person);
        &mut self.promises[rows]
    }

    pub fn add_promise(&mut self, p: Promise) {
        let at = self.promises.partition_point(|o| o.person <= p.person);
        self.promises.insert(at, p);
    }

    /// Seats, episodes, promises, departures and managers. Reads no index: it runs before they
    /// exist.
    pub(crate) fn validate_life(&self) -> Result<(), IntegrityError> {
        let role = |p: PersonId| self.persons.get(p.index()).map(|p| p.role);
        let player = |p| matches!(role(p), Some(Role::Player | Role::Retired));
        let known = |p| role(p).is_some();
        ensure(
            self.seats.len() == self.clubs.len(),
            "seats",
            self.seats.len(),
            "un siège par club attendu",
        )?;
        for (i, s) in self.seats.iter().enumerate() {
            ensure(
                s.goal > 0 && s.fans <= 100,
                "seats",
                i,
                "objectif ou humeur hors bornes",
            )?;
        }
        for (i, e) in self.episodes.iter().enumerate() {
            ensure(
                player(e.person) && e.on <= self.meta.today,
                "episodes",
                i,
                "joueur inconnu ou jour à venir",
            )?;
            ensure(
                i == 0 || self.episodes[i - 1].person <= e.person,
                "episodes",
                i,
                "événements en désordre",
            )?;
        }
        for (i, p) in self.promises.iter().enumerate() {
            ensure(
                player(p.person) && known(p.coach) && p.on <= p.until,
                "promises",
                i,
                "promesse impossible",
            )?;
            ensure(
                i == 0 || self.promises[i - 1].person <= p.person,
                "promises",
                i,
                "promesses en désordre",
            )?;
        }
        for (i, d) in self.departures.iter().enumerate() {
            ensure(
                d.club.index() < self.clubs.len()
                    && known(d.person)
                    && d.next.is_none_or(|a| known(a.person)),
                "departures",
                i,
                "club ou entraîneur inconnus",
            )?;
            ensure(
                i == 0 || self.departures[i - 1].on <= d.on,
                "departures",
                i,
                "départs en désordre",
            )?;
        }
        for (i, m) in self.managers.iter().enumerate() {
            ensure(
                role(m.person) == Some(Role::Staff(Job::HeadCoach))
                    && self.managers[..i].iter().all(|o| o.person != m.person),
                "managers",
                i,
                "un manager est un entraîneur, une seule fois",
            )?;
            ensure(
                m.plan.is_none_or(|p| {
                    p.is_sound(&self.rules) && p.players.iter().flatten().all(|p| player(*p))
                }),
                "managers",
                i,
                "équipe impossible",
            )?;
            ensure(
                m.regimes.is_sorted_by(|a, b| a.from < b.from)
                    && m.focus.iter().all(|f| player(f.person)),
                "managers",
                i,
                "entraînement impossible",
            )?;
            ensure(
                m.bids
                    .iter()
                    .all(|b| b.club.index() < self.clubs.len() && player(b.person))
                    && m.listed.iter().all(|l| player(l.person))
                    && m.options.iter().all(|p| player(*p))
                    && m.infirmary.iter().all(|h| player(h.person)),
                "managers",
                i,
                "offre ou joueur inconnus",
            )?;
            let held = |b: &Brief| b.competition.index() < self.competitions.len();
            ensure(
                m.reports.is_sorted_by(|a, b| a.person < b.person)
                    && (m.reports.iter()).all(|r| player(r.person) && r.learnt <= 1_000)
                    && m.followed.iter().all(|p| player(*p))
                    && (m.missions.iter()).all(|s| held(&s.brief) && s.best.is_none_or(player)),
                "managers",
                i,
                "rapport ou mission impossibles",
            )?;
            if let Some(sheet) = &m.kick_off {
                self.check_sheet(sheet, "managers", i)?;
                let to_play = self.fixtures.get(sheet.fixture.index());
                let to_play = to_play.is_some_and(|f| f.score.is_none());
                ensure(to_play, "managers", i, "match commencé inconnu ou joué")?;
            }
            let Some(press) = &m.press else { continue };
            let asked = |q: &Question| {
                let topic = self.rules.press.topic(q.context);
                usize::from(q.number) < topic.questions.len()
                    && (q.answer).is_none_or(|a| usize::from(a) < topic.replies.len())
                    && q.about.is_none_or(known)
            };
            ensure(
                press.questions.iter().flatten().all(asked)
                    && (press.fixture).is_none_or(|f| f.index() < self.fixtures.len()),
                "managers",
                i,
                "question inconnue",
            )?;
        }
        Ok(())
    }

    pub fn life(&self) -> &Life {
        &self.rules.life
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches::TeamSheet;
    use crate::world::test_rules;
    use crate::{GenParams, WorldSize, from_bytes, generate, to_bytes};

    fn demo() -> World {
        generate(&GenParams::preset(WorldSize::Demo), &test_rules(), 7)
    }

    fn players(w: &World) -> impl Iterator<Item = PersonId> + '_ {
        (0..w.persons.len())
            .map(PersonId::from_index)
            .filter(|p| w.persons[p.index()].is_player())
    }

    #[test]
    fn an_event_fades_unless_it_lasts() {
        let on = Date::from_ymd(2026, 9, 1).unwrap();
        let of = |cause| Episode {
            person: PersonId(0),
            on,
            cause,
            by: -20,
        };
        let weights =
            |cause| [0, 30, 60, 120, 300].map(|days| of(cause).weight(on.add_days(days), 120));
        assert_eq!(weights(Cause::PromiseBroken), [-20, -15, -10, 0, 0]);
        assert_eq!(weights(Cause::SetAside), [-20; 5]);
    }

    #[test]
    fn events_and_promises_are_kept_by_player_and_saved() {
        let mut w = demo();
        let today = w.meta.today;
        let three: Vec<PersonId> = players(&w).take(3).collect();
        for (i, &person) in [three[2], three[0], three[1], three[0]].iter().enumerate() {
            let cause = [Cause::Praise, Cause::WantsAway][i % 2];
            let by = i as i8 - 2;
            w.add_episode(Episode {
                person,
                on: today,
                cause,
                by,
            });
        }
        let (coach, _) = w.head_coach(ClubId(0), today).unwrap();
        w.add_promise(Promise {
            person: three[1],
            coach,
            on: today,
            until: today.add_days(60),
            pledge: Pledge::Leave,
        });
        assert_eq!(w.episodes_of(three[0]).len(), 2);
        assert!(w.has_episode(three[0], Cause::WantsAway));
        assert_eq!(w.promises_of(three[1]).len(), 1);
        assert!(w.promises_of(three[0]).is_empty());
        assert_eq!(w.validate(), Ok(()));
        assert!(from_bytes(&to_bytes(&w)).unwrap() == w);
        w.drop_episodes(three[0], Cause::WantsAway);
        assert!(w.episodes_of(three[0]).is_empty());
        assert_eq!(w.episodes.len(), 2);
    }

    #[test]
    fn every_club_has_a_coach_a_goal_and_fans() {
        let w = demo();
        let mut best = 0;
        for c in (0..w.clubs.len()).map(ClubId::from_index) {
            let (coach, _) = w.head_coach(c, w.meta.today).expect("a coach");
            assert!(w.persons[coach.index()].reputation > 0);
            let league = w.league_at(w.senior_team(c), w.meta.today).unwrap();
            let clubs = w.entries_of(league).len();
            assert!((1..=clubs).contains(&usize::from(w.seat(c).goal)));
            assert_eq!(w.seat(c).fans, NEUTRAL);
            best += usize::from(w.seat(c).goal == 1);
        }
        // one club of each league is asked to win it
        let leagues = (w.editions.iter())
            .filter(|e| {
                w.competitions[e.competition.index()].kind == CompetitionKind::League
                    && !w.seasons[e.season.index()].synthetic
            })
            .count();
        assert_eq!(best, leagues);
        let free = |p: &PersonId| w.contracts_of_person(*p).is_empty();
        let looking = (0..w.persons.len())
            .map(PersonId::from_index)
            .filter(|p| w.persons[p.index()].is_staff())
            .filter(free)
            .count();
        assert!(looking > 0, "aucun entraîneur libre");
    }

    #[test]
    fn a_coach_keeps_his_taste_and_the_common_ones_are_common() {
        let w = demo();
        let coaches = 20_000;
        let mut count = vec![0; w.rules.tactics.formations.len()];
        for p in (0..coaches).map(PersonId) {
            assert_eq!(w.taste_of(p), w.taste_of(p));
            count[w.taste_of(p)] += 1;
        }
        let all = w.rules.tactics.popularity();
        for (n, f) in count.into_iter().zip(&w.rules.tactics.formations) {
            let wanted = coaches * u32::from(f.popularity) / all;
            assert!(
                n * 10 > wanted * 9 && n * 10 < wanted * 11,
                "{} : {n}",
                f.name
            );
        }
    }

    #[test]
    fn a_club_plays_as_its_coach_or_as_the_human_who_takes_over_asks() {
        let mut w = demo();
        let (club, today) = (ClubId(3), w.meta.today);
        let (coach, contract) = w.head_coach(club, today).unwrap();
        let system = w.system_of(club, today);
        assert_eq!(system, w.taste_of(coach));

        // no coach: his successor is not there yet
        w.contracts[contract.index()].end = today.add_days(-1);
        assert!(w.head_coach(club, today).is_none());
        assert_eq!(w.system_of(club, today), system);

        // a human who asks for nothing keeps what the squad was built for
        let human = (0..w.persons.len())
            .map(PersonId::from_index)
            .find(|p| {
                w.persons[p.index()].role == Role::Staff(Job::HeadCoach)
                    && w.contracts_of_person(*p).is_empty()
                    && w.taste_of(*p) != system
            })
            .unwrap();
        let old = w.contracts[contract.index()].clone();
        w.add_contract(Contract {
            person: human,
            start: today,
            end: today.add_days(300),
            ..old
        });
        assert_eq!(
            w.system_of(club, today),
            w.taste_of(human),
            "not a human yet"
        );
        w.managers.push(Manager::new(human));
        assert_eq!(w.system_of(club, today), system);
        let formation = (system as u8 + 1) % w.rules.tactics.formations.len() as u8;
        w.managers[0].plan = Some(Plan {
            formation,
            orders: Orders::default(),
            roles: [0; ELEVEN],
            players: [None; MAX_SQUAD],
        });
        assert_eq!(w.system_of(club, today), usize::from(formation));
    }

    #[test]
    fn a_world_with_a_broken_seat_or_a_false_manager_is_refused() {
        let refused = |change: &dyn Fn(&mut World)| {
            let mut w = demo();
            change(&mut w);
            w.validate().unwrap_err().table
        };
        assert_eq!(refused(&|w| w.seats.truncate(1)), "seats");
        assert_eq!(refused(&|w| w.seats[0].fans = 101), "seats");
        assert_eq!(
            refused(&|w| {
                let person = players(w).next().unwrap();
                w.managers.push(Manager::new(person));
            }),
            "managers"
        );
        let planned = |change: &dyn Fn(&mut Plan, PersonId)| {
            refused(&|w| {
                let (coach, _) = w.head_coach(ClubId(0), w.meta.today).unwrap();
                let (mut plan, player) = (Plan::default(), players(w).next().unwrap());
                change(&mut plan, player);
                w.managers.push(Manager {
                    plan: Some(plan),
                    ..Manager::new(coach)
                });
            })
        };
        assert_eq!(planned(&|p, _| p.formation = 200), "managers");
        assert_eq!(planned(&|p, _| p.roles[3] = 200), "managers");
        assert_eq!(planned(&|p, _| p.orders.tempo = 3), "managers");
        assert_eq!(
            planned(&|p, him| (p.players[0], p.players[20]) = (Some(him), Some(him))),
            "managers"
        );
        assert_eq!(refused(&|w| w.persons[0].mood = 101), "persons");
        let started = |change: &dyn Fn(&mut MatchSheet)| {
            refused(&|w| {
                let (coach, _) = w.head_coach(ClubId(0), w.meta.today).unwrap();
                let team = TeamSheet {
                    formation: 0,
                    orders: Orders::default(),
                    roles: [0; ELEVEN],
                    count: 0,
                    players: [PersonId(0); MAX_SQUAD],
                    energy: [0; MAX_SQUAD],
                    risk: [0; MAX_SQUAD],
                    weak: [0; MAX_SQUAD],
                    spirit: 0,
                    drive: [0; MAX_SQUAD],
                };
                let mut sheet = MatchSheet {
                    fixture: FixtureId(0),
                    referee: None,
                    weather: Default::default(),
                    teams: [team.clone(), team],
                    fingerprint: 0,
                };
                change(&mut sheet);
                w.managers.push(Manager {
                    kick_off: Some(Box::new(sheet)),
                    ..Manager::new(coach)
                });
            })
        };
        assert_eq!(started(&|s| s.fixture = FixtureId(u32::MAX)), "managers");
        assert_eq!(started(&|s| s.teams[1].formation = 200), "managers");
    }
}
