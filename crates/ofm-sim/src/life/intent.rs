//! What a human may do: he sends an intent, the simulation checks it, carries it out and tells what
//! came of it. Nothing else changes the world on his behalf.

use std::{fmt, mem};

use ofm_core::{Date, Rng};
use ofm_rules::{Call, Family, Position, Weeks};
use ofm_world::generate::add_staff;
use ofm_world::{
    Brief, Cause, ClauseKind, ClubId, Exit, Focus, Job, Manager, PersonId, Plan, Pledge, TalkEnd,
    World,
};
use serde::{Deserialize, Serialize};

use super::board::{self, Demand, No};
use super::press::{self, Echo};
use super::talks::{self, Heard, Meeting, Say, Tell};
use super::{Group, coaches};
use crate::market::{self, Barrier, Proposal, Reply};
use crate::{Simulation, matchday, scouting, training};

/// Age, and skill at most, of a human who starts.
const AGE: i32 = 40;
const SKILL: (u16, u16) = (7, 14);
/// Points of reputation in a level of skill.
const FAME_PER_LEVEL: u16 = 480;

#[expect(
    clippy::large_enum_variant,
    reason = "sent one at a time, never stored"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intent {
    Talk {
        player: PersonId,
        say: Say,
    },
    Gather(Tell),
    SetAside(PersonId),
    TakeBack(PersonId),
    /// To the question of this number of the last conference, from 0.
    Answer {
        question: u8,
        reply: u8,
    },
    Ask(Demand),
    Resign,
    /// The team he wants; none to leave it to his assistant.
    Line(Option<Plan>),
    /// How his team trains, from next Monday on; none to leave it to his staff.
    Train(Option<Weeks>),
    /// What a player works on alone; none for nothing in particular.
    Focus {
        player: PersonId,
        family: Option<Family>,
    },
    /// Whether he sees to the transfers and the contracts himself.
    Recruit(bool),
    Offer(Proposal),
    /// To the offer of a club for one of his players.
    Reply {
        club: ClubId,
        player: PersonId,
        reply: Reply,
    },
    /// Puts a player up for sale at a price, or on loan.
    List {
        player: PersonId,
        price: Option<u32>,
    },
    Unlist(PersonId),
    /// To stay so many seasons after this one.
    Extend {
        player: PersonId,
        wage: u32,
        seasons: u8,
    },
    /// Breaks his contract.
    Release(PersonId),
    /// Whether to buy a player on loan, at the price agreed, when the loan ends.
    TakeUp {
        player: PersonId,
        yes: bool,
    },
    /// During his match of today, so many half-seconds after the kick-off. From the first one to
    /// the final whistle, he sees to nothing else.
    Decide {
        clock: u16,
        call: Call,
    },
    /// His scouts go to see a player of another club every week, or stop.
    Follow(PersonId),
    Unfollow(PersonId),
    /// Sends a scout to look for players.
    Scout(Brief),
    /// The one of this number among those away, from 0.
    Recall(u8),
}

impl Intent {
    /// The player it is about, alone.
    fn about(self) -> Option<PersonId> {
        match self {
            Intent::Talk { player, .. }
            | Intent::SetAside(player)
            | Intent::TakeBack(player)
            | Intent::Focus { player, .. }
            | Intent::Offer(Proposal { person: player, .. })
            | Intent::Reply { player, .. }
            | Intent::List { player, .. }
            | Intent::Unlist(player)
            | Intent::Extend { player, .. }
            | Intent::Release(player)
            | Intent::Unfollow(player)
            | Intent::TakeUp { player, .. } => Some(player),
            Intent::Gather(_)
            | Intent::Answer { .. }
            | Intent::Ask(_)
            | Intent::Resign
            | Intent::Line(_)
            | Intent::Train(_)
            | Intent::Recruit(_)
            | Intent::Follow(_) // checked with the rest
            | Intent::Scout(_)
            | Intent::Recall(_)
            | Intent::Decide { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Heard(Heard),
    Meeting(Meeting),
    /// How many of his team-mates take it badly.
    SetAside {
        upset: u8,
    },
    TakenBack,
    Echo(Echo),
    /// Money added to a budget.
    Granted(i64),
    Resigned,
    /// It is as he wishes.
    Noted,
    /// The player comes on that day.
    Signed(Date),
    /// The human who coaches the player has until that day to answer.
    Sent(Date),
    /// The human who made the offer is told.
    Passed,
    /// No one agreed, and why.
    Failed(TalkEnd),
    /// The player stays until that day.
    Extended(Date),
    /// The player goes tomorrow, for what was paid to him.
    Freed(i64),
    Sold,
    /// The club that made the offer cannot go through with it any more.
    Withdrawn(Barrier),
}

/// Why nothing was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// He has no club.
    NoClub,
    /// Another human coaches this club.
    Taken,
    /// The player is not in his squad.
    NotHisPlayer,
    /// The player, the squad or the board will not hear him before so many days.
    TooSoon(i32),
    /// The same promise already runs.
    AlreadyPromised,
    AlreadyAside,
    NotAside,
    NoQuestion,
    NoReply,
    Board(No),
    /// A formation, a role or an order that does not exist, or a player named twice.
    BadPlan,
    /// Goalkeepers train apart already.
    Keeper,
    /// The rules, or the money, do not allow it.
    Barred(Barrier),
    /// So many seasons at most.
    TooLong(u8),
    /// So much a week at least.
    TooLittle(i64),
    /// The offer is gone.
    NoBid,
    /// He has no match to play today.
    NoMatch,
    /// His match is under way.
    Playing,
    /// The match is further on.
    TooLate,
    /// No change left, or no stop to make it.
    NoChange,
    /// His scouts have enough to do.
    NoScout,
    /// Not a player of another club.
    NoOneToFollow,
    /// His scouts follow him already.
    Followed,
    NotFollowed,
    /// Nowhere to go, or for how long.
    BadBrief,
    /// No scout is away under this number.
    NoMission,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NoClub => write!(f, "sans club : aucune équipe à diriger"),
            Refusal::Taken => write!(f, "ce club est dirigé par un autre manager"),
            Refusal::NotHisPlayer => write!(f, "ce joueur ne fait pas partie de l'effectif"),
            Refusal::TooSoon(1) => write!(f, "trop tôt : à partir de demain"),
            Refusal::TooSoon(days) => write!(f, "trop tôt : dans {days} jours"),
            Refusal::AlreadyPromised => write!(f, "cette promesse lui a déjà été faite"),
            Refusal::AlreadyAside => write!(f, "ce joueur est déjà à l'écart"),
            Refusal::NotAside => write!(f, "ce joueur n'est pas à l'écart"),
            Refusal::NoQuestion => write!(f, "aucune question en attente sous ce numéro"),
            Refusal::NoReply => write!(f, "aucune réponse sous ce numéro"),
            Refusal::BadPlan => write!(f, "cette équipe n'est pas possible"),
            Refusal::Keeper => write!(f, "les gardiens s'entraînent déjà à part"),
            Refusal::Barred(barrier) => write!(f, "impossible : {barrier}"),
            Refusal::TooLong(1) => write!(f, "une saison au plus"),
            Refusal::TooLong(most) => write!(f, "{most} saisons au plus"),
            Refusal::TooLittle(least) => write!(f, "{least} par semaine au moins"),
            Refusal::NoBid => write!(f, "cette offre n'est plus sur la table"),
            Refusal::NoMatch => write!(f, "aucun match à jouer aujourd'hui"),
            Refusal::Playing => write!(f, "votre match est en cours : cela attendra la fin"),
            Refusal::TooLate => write!(f, "trop tard : le match est plus avancé"),
            Refusal::NoChange => write!(f, "plus aucun changement possible à ce moment"),
            Refusal::NoScout => write!(f, "tous vos recruteurs sont occupés"),
            Refusal::NoOneToFollow => write!(f, "seul un joueur d'un autre club se fait suivre"),
            Refusal::Followed => write!(f, "vos recruteurs suivent déjà ce joueur"),
            Refusal::NotFollowed => write!(f, "vos recruteurs ne suivent pas ce joueur"),
            Refusal::BadBrief => write!(f, "cette mission n'est pas possible"),
            Refusal::NoMission => write!(f, "aucune mission en cours sous ce numéro"),
            Refusal::Board(No::Broke) => {
                write!(f, "la direction refuse : le club n'en a pas les moyens")
            }
            Refusal::Board(No::Distrust(odds)) => write!(
                f,
                "la direction refuse : elle ne vous fait pas assez confiance ({odds} % de chances)"
            ),
        }
    }
}

impl std::error::Error for Refusal {}

/// The club a human coaches today.
pub(crate) fn club_of(w: &World, manager: usize) -> Option<ClubId> {
    let person = w.managers.get(manager)?.person;
    let today = w.meta.today;
    (w.contracts_of_person(person).iter().rev())
        .map(|c| (&w.contracts[c.index()], w.club_of(*c)))
        .find(|(c, _)| c.start <= today && today <= c.end)
        .map(|(_, club)| club)
}

fn wait(last: Date, days: i32, today: Date) -> Result<(), Refusal> {
    let left = last.days() + days - today.days();
    if left > 0 {
        return Err(Refusal::TooSoon(left));
    }
    Ok(())
}

impl Simulation {
    /// A human takes charge of a club today, a new one or `manager`; the coach in place leaves.
    /// Returns the manager to act with. Who has just signed starts tomorrow: he cannot sign again
    /// today, nor can his club.
    pub fn take_charge(
        &mut self,
        club: ClubId,
        name: (&str, &str),
        manager: Option<usize>,
    ) -> Result<usize, Refusal> {
        if let Some(present) = self.world.manager_of(club) {
            return if manager == Some(present) {
                Ok(present)
            } else {
                Err(Refusal::Taken)
            };
        }
        let w = &self.world;
        if manager.is_some_and(|m| matchday::under_way(w, m)) {
            return Err(Refusal::Playing);
        }
        let today = w.meta.today;
        let signed = |person: PersonId| {
            (w.contracts_of_person(person).last())
                .is_some_and(|c| w.contracts[c.index()].start > today)
        };
        let coach = w.head_coach(club, today.add_days(1)).map(|(p, _)| p);
        let human = manager.and_then(|m| w.managers.get(m)).map(|m| m.person);
        if coach.into_iter().chain(human).any(signed) {
            return Err(Refusal::TooSoon(1));
        }
        let manager = manager.unwrap_or_else(|| self.newcomer(club, name));
        if let Some(left) = club_of(&self.world, manager) {
            coaches::leave(self, left, Exit::Resigned);
        }
        coaches::leave(self, club, Exit::Sacked);
        let person = self.world.managers[manager].person;
        coaches::take_over(self, club, person);
        press::welcome(&mut self.world, manager, club);
        Ok(manager)
    }

    fn newcomer(&mut self, club: ClubId, (first, last): (&str, &str)) -> usize {
        let w = &mut self.world;
        let today = w.meta.today;
        let nation = w.nation_of_team(w.senior_team(club));
        let fame = w.clubs[club.index()].reputation;
        let (y, m, _) = today.ymd();
        let birth = Date::from_ymd(y - AGE, m, 1).expect("the first of a month");
        let skill = (fame / FAME_PER_LEVEL).clamp(SKILL.0, SKILL.1) as u8;
        let mut rng = Rng::from_seed(0); // his age is the only thing drawn, and it is set below
        let role = (Job::HeadCoach, skill, fame);
        let anyone = [PersonId(0); 2];
        let person = add_staff(w, &mut rng, anyone, nation, role, (AGE, AGE), today);
        let (first, last) = (w.names.intern(first), w.names.intern(last));
        let p = &mut w.persons[person.index()];
        (p.first_name, p.last_name, p.birth) = (first, last, birth);
        if let Some(all) = &mut self.coaches {
            all[nation.index()].push(person); // the last id
        }
        w.managers.push(Manager::new(person));
        w.managers.len() - 1
    }

    /// Carries out what a human asks for, or tells why not.
    pub fn submit(&mut self, manager: usize, intent: Intent) -> Result<Reaction, Refusal> {
        let w = &self.world;
        let club = club_of(w, manager).ok_or(Refusal::NoClub)?;
        if !matches!(intent, Intent::Decide { .. }) && matchday::under_way(w, manager) {
            return Err(Refusal::Playing);
        }
        // an intent may come from another machine
        if intent.about().is_some_and(|p| p.index() >= w.persons.len()) {
            return Err(Refusal::NotHisPlayer);
        }
        let (rules, today) = (&w.rules.life, w.meta.today);
        let his = |player: PersonId| {
            let group = Group::new(w, club, today);
            let found = group.mates.iter().any(|m| m.person == player);
            if found {
                Ok(())
            } else {
                Err(Refusal::NotHisPlayer)
            }
        };
        match intent {
            Intent::Talk { player, say } => {
                his(player)?;
                let left = talks::talked_lately(w, player);
                if left > 0 {
                    return Err(Refusal::TooSoon(left));
                }
                let same = w.promises_of(player).iter().any(|p| match p.pledge {
                    Pledge::Leave => say == Say::PromiseExit,
                    Pledge::PlayingTime { .. } => say == Say::PromiseTime,
                });
                if same {
                    return Err(Refusal::AlreadyPromised);
                }
                Ok(Reaction::Heard(talks::say(self, club, player, say)))
            }
            Intent::Gather(tell) => {
                wait(w.seat(club).met, rules.words.meeting_again.into(), today)?;
                Ok(Reaction::Meeting(talks::tell(self, club, tell)))
            }
            Intent::SetAside(player) => {
                his(player)?;
                if w.has_episode(player, Cause::SetAside) {
                    return Err(Refusal::AlreadyAside);
                }
                let upset = talks::set_aside(self, club, player);
                Ok(Reaction::SetAside { upset })
            }
            Intent::TakeBack(player) => {
                his(player)?;
                if !w.has_episode(player, Cause::SetAside) {
                    return Err(Refusal::NotAside);
                }
                talks::take_back(self, player);
                Ok(Reaction::TakenBack)
            }
            Intent::Answer { question, reply } => {
                let press = w.managers[manager].press.as_ref();
                let q = press
                    .and_then(|p| *p.questions.get(usize::from(question))?)
                    .filter(|q| q.answer.is_none())
                    .ok_or(Refusal::NoQuestion)?;
                if usize::from(reply) >= w.rules.press.topic(q.context).replies.len() {
                    return Err(Refusal::NoReply);
                }
                let at = question.into();
                let echo = press::answer(&mut self.world, manager, club, at, reply);
                Ok(Reaction::Echo(echo))
            }
            Intent::Ask(demand) => {
                wait(w.seat(club).asked, rules.board.demands.again.into(), today)?;
                let confidence = board::view(w, club).confidence;
                let granted = board::demand(&mut self.world, club, demand, confidence);
                granted.map(Reaction::Granted).map_err(Refusal::Board)
            }
            Intent::Resign => {
                coaches::leave(self, club, Exit::Resigned);
                Ok(Reaction::Resigned)
            }
            Intent::Line(plan) => {
                if let Some(plan) = &plan {
                    let his = |p: &PersonId| {
                        w.persons[p.index()].is_player() && w.club_on(*p, today) == Some(club)
                    };
                    let known = |p: &PersonId| p.index() < w.persons.len();
                    let named = || plan.players.iter().flatten();
                    if !plan.is_sound(&w.rules) || !named().all(known) {
                        return Err(Refusal::BadPlan);
                    }
                    if !named().all(his) {
                        return Err(Refusal::NotHisPlayer);
                    }
                }
                self.world.managers[manager].plan = plan;
                Ok(Reaction::Noted)
            }
            Intent::Recruit(yes) => {
                if !yes {
                    // his club answers from now on: what he had started is dropped
                    market::drop_bids(&mut self.world, manager);
                }
                let m = &mut self.world.managers[manager];
                m.recruits = yes;
                if !yes {
                    m.listed.clear();
                    m.options.clear();
                }
                Ok(Reaction::Noted)
            }
            Intent::Offer(offer) => market::propose(self, club, offer),
            Intent::Reply {
                club: buyer,
                player,
                reply,
            } => market::reply(self, manager, (buyer, player), reply),
            Intent::List { player, price } => {
                market::list(&mut self.world, manager, club, player, Some(price))
            }
            Intent::Unlist(player) => market::list(&mut self.world, manager, club, player, None),
            Intent::Extend {
                player,
                wage,
                seasons,
            } => market::extend(self, club, player, wage, seasons),
            Intent::Release(player) => market::part_with(self, club, player),
            Intent::TakeUp { player, yes } => {
                let loan = w.loan_of(player, today).filter(|c| w.club_of(*c) == club);
                let option = loan.filter(|c| {
                    let clauses = w.clauses_of(*c).iter();
                    clauses
                        .into_iter()
                        .any(|c| matches!(c.kind, ClauseKind::Option(_)))
                });
                option.ok_or(Refusal::NoBid)?;
                let options = &mut self.world.managers[manager].options;
                options.retain(|p| *p != player);
                options.extend(yes.then_some(player));
                Ok(Reaction::Noted)
            }
            Intent::Decide { clock, call } => {
                matchday::decide(&mut self.world, manager, clock, call)?;
                Ok(Reaction::Noted)
            }
            Intent::Follow(player) => scouting::follow(&mut self.world, manager, club, player),
            Intent::Unfollow(player) => {
                let followed = &mut self.world.managers[manager].followed;
                let row = followed.iter().position(|p| *p == player);
                followed.remove(row.ok_or(Refusal::NotFollowed)?);
                Ok(Reaction::Noted)
            }
            Intent::Scout(brief) => scouting::send(&mut self.world, manager, club, brief),
            Intent::Recall(number) => scouting::recall(&mut self.world, manager, number),
            Intent::Train(weeks) => {
                training::decide(&mut self.world, manager, weeks);
                Ok(Reaction::Noted)
            }
            Intent::Focus { player, family } => {
                let p = w.persons.get(player.index());
                let p = p.filter(|p| p.is_player() && w.club_on(player, today) == Some(club));
                let p = p.ok_or(Refusal::NotHisPlayer)?;
                if p.best_position() == Position::Goalkeeper || family == Some(Family::Goalkeeping)
                {
                    return Err(Refusal::Keeper);
                }
                let w = &mut self.world;
                let mut all = mem::take(&mut w.managers[manager].focus);
                // those who left the club since are forgotten
                all.retain(|f| f.person != player && w.club_on(f.person, today) == Some(club));
                all.extend(family.map(|family| Focus {
                    person: player,
                    family,
                    since: today,
                }));
                w.managers[manager].focus = all;
                Ok(Reaction::Noted)
            }
        }
    }
}
