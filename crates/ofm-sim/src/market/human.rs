//! What a human does on the market: the offers he makes and those he answers, the players he puts up
//! for sale, the contracts he extends or breaks. The same rules hold for him as for the computer.

use std::fmt;

use ofm_core::Date;
use ofm_world::{
    Bid, Cause, ClubId, ContractId, ContractKind, Interest, Listing, Marks, PersonId, Talk,
    TalkEnd, TeamKind, World, share,
};
use serde::{Deserialize, Serialize};

use super::deal::{
    Barrier, Deal, LEAST_WAGE, MEDICAL, agents, asking, barrier, can_be_lent, conclude,
    just_arrived, release_player, round_amount,
};
use super::player::{
    Offer, answer, approachable, believed_value, expected_wage, seasons_offered, value,
};
use super::renew::latest_end;
use super::squad::{Squad, Status};
use super::{AHEAD, contract_end, cut, transfer_window};
use crate::life::feel;
use crate::scouting::{Judge, Judgement};
use crate::{Reaction, Refusal, Simulation};

/// Longest contract a human can think of, in seasons.
const SEASONS: i32 = 5;

/// How a player can join a club.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// From another club, for a fee or on loan.
    Now,
    /// Without a club.
    Free,
    /// At the end of his contract, for nothing.
    Later,
}

/// An offer of a human for a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub person: PersonId,
    pub loan: bool,
    pub fee: u32,
    /// Weekly; of a loan, the part his club pays.
    pub wage: u32,
    /// The one under way included; a loan lasts until the end of it.
    pub seasons: u8,
}

/// What a human answers to an offer for one of his players.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Accept,
    Refuse,
    /// He would sell for this much.
    Ask(u32),
}

/// What a club can tell of a player before it makes an offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quote {
    pub way: Way,
    pub start: Date,
    /// What his club will ask; none when it will not sell.
    pub price: Option<i64>,
    /// The price is no guess: a clause, a player for sale, or his club has just said it.
    pub told: bool,
    /// His club would lend him.
    pub loan: bool,
    /// Another human coaches him: the price is only a guess, he will answer himself.
    pub human: bool,
    /// The wage he has in mind, and the most the club can pay.
    pub wage: i64,
    pub room: i64,
    pub seasons: u8,
    pub place: Status,
}

impl fmt::Display for Barrier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Barrier::Own => "il est déjà au club",
            Barrier::Bound => "il est prêté, ou déjà engagé ailleurs",
            Barrier::Closed => "le marché est fermé",
            Barrier::Retiring => "il arrête sa carrière",
            Barrier::Academy => "le centre de formation gère son contrat jusqu'à ses 19 ans",
            Barrier::Moved => "sa situation a changé",
            Barrier::Embargo => "le club est interdit de recrutement",
            Barrier::TooYoung => "il est trop jeune pour changer de club",
            Barrier::Registration => "l'effectif ou la liste des inscrits est complet",
            Barrier::Wages => "la masse salariale ne le permet pas",
            Barrier::Budget => "le budget des transferts ne le permet pas",
            Barrier::ClubsThisSeason => "il a déjà changé de club trop souvent cette saison",
            Barrier::Needed => "son club n'a personne pour le remplacer",
            Barrier::Loans => "trop de prêts entre ces clubs",
        })
    }
}

/// The way a player can come today, his contract, and his first day.
fn way(
    w: &World,
    club: ClubId,
    person: PersonId,
    later: bool,
) -> Result<(Way, Option<ContractId>, Date), Barrier> {
    let today = w.meta.today;
    let tomorrow = today.add_days(1);
    if !w.persons[person.index()].is_player() {
        return Err(Barrier::Retiring);
    }
    let contract = w.owner_contract(person, tomorrow);
    if contract.is_some_and(|c| w.club_of(c) == club) {
        return Err(Barrier::Own);
    }
    if !approachable(w, person) {
        return Err(Barrier::Bound);
    }
    let Some(id) = contract else {
        return Ok((Way::Free, None, tomorrow));
    };
    let end = w.contracts[id.index()].end;
    let open = transfer_window(w, w.nation_of_team(w.senior_team(club)), today).is_some();
    let soon = end.days() - today.days() < AHEAD;
    if soon && (later || !open) {
        Ok((Way::Later, contract, end.add_days(1)))
    } else if open {
        Ok((Way::Now, contract, tomorrow))
    } else {
        Err(Barrier::Closed)
    }
}

/// Whether the club of a player lends him: one it can do without, or a boy who does not start.
fn lends(w: &World, seller: &Squad, person: PersonId, contract: ContractId, on: Date) -> bool {
    let season_end = contract_end(w, seller.nation, on, 1);
    w.contracts[contract.index()].end > season_end
        && match seller.status(w, person) {
            Some(Status::Surplus) => true,
            Some(Status::Rotation) | None => can_be_lent(w, contract, on),
            Some(Status::Key) => false,
        }
}

/// What a club says it wants, a little over what it will take.
fn shown(w: &World, asked: i64) -> i64 {
    round_amount(share(asked, w.rules.market.human.margin))
}

/// Whether a human asks a price for his player, for all to see.
fn on_sale(w: &World, club: ClubId, person: PersonId) -> bool {
    w.recruiter(club).is_some_and(|m| {
        let listed = w.managers[m].listed.iter();
        { listed }.any(|l| l.person == person && l.price.is_some())
    })
}

/// Whether his club has turned down an offer of this one lately, and said its price.
fn has_heard(w: &World, club: ClubId, person: PersonId) -> bool {
    (w.talks.iter()).any(|t| {
        t.club == club && t.person == person && matches!(t.end, TalkEnd::TooExpensive { .. })
    })
}

/// A price a club has not been told: as far from the truth as its idea of his value.
fn guess(w: &World, person: PersonId, seen: &Judgement, asked: i64) -> i64 {
    let truth = value(w, person, w.meta.today).max(1);
    round_amount(asked * believed_value(w, person, seen) / truth)
}

/// What a human knows before he makes an offer, or why he cannot make any.
pub fn quote(w: &World, club: ClubId, person: PersonId) -> Result<Quote, Barrier> {
    let today = w.meta.today;
    let (way, contract, start) = way(w, club, person, false)?;
    let squad = Squad::new(w, club, start);
    let seasons = seasons_offered(w, person, start);
    if seasons == 0 {
        return Err(Barrier::Retiring);
    }
    let seen = Judge::new(w, Some(club)).of(person);
    let (mut price, mut told, mut loan, mut human) = (None, false, false, false);
    if let (Way::Now, Some(id)) = (way, contract) {
        let seller = Squad::new(w, w.club_of(id), today);
        let (asked, clause) = asking(w, person, &seller, club, id, today);
        human = w.recruiter(seller.club).is_some();
        told = clause || on_sale(w, seller.club, person) || has_heard(w, club, person);
        price = asked
            .filter(|_| clause || human || !just_arrived(w, id, today))
            .map(|a| if clause || human { a } else { shown(w, a) })
            .map(|a| if told { a } else { guess(w, person, &seen, a) });
        loan = human || lends(w, &seller, person, id, today);
    }
    let p = &w.persons[person.index()];
    Ok(Quote {
        way,
        start,
        price,
        told,
        loan,
        human,
        wage: seen.amount(expected_wage(w, person, today, false)),
        room: squad.room(w),
        seasons: seasons as u8,
        place: squad.place(w, p.best_position(), seen.level, person),
    })
}

/// The place a player would have in a club, if he is as weak, then as good, as it thinks he may be.
pub fn places(w: &World, club: ClubId, person: PersonId, levels: (i32, i32)) -> (Status, Status) {
    let squad = Squad::new(w, club, w.meta.today.add_days(1));
    let at = w.persons[person.index()].best_position();
    let place = |level| squad.place(w, at, level, person);
    (place(levels.0), place(levels.1))
}

/// Refuses to talk again once talks have failed too often. Two humans talk of the price as often as they like: only
/// what the player himself refused counts.
fn patience(w: &World, club: ClubId, person: PersonId, human: bool) -> Result<(), Refusal> {
    let failed = |end| match end {
        TalkEnd::Signed(_) => false,
        TalkEnd::Declined(_) => true,
        _ => !human,
    };
    let failed = (w.talks.iter()).filter(|t| t.club == club && t.person == person && failed(t.end));
    let tries = usize::from(w.rules.market.human.tries);
    let days: Vec<Date> = failed.map(|t| t.on).collect();
    match days.last() {
        Some(last) if days.len() >= tries => {
            let left = last.days() + i32::from(w.rules.market.memory) + 1 - w.meta.today.days();
            Err(Refusal::TooSoon(left.max(1)))
        }
        _ => Ok(()),
    }
}

fn fails(
    sim: &mut Simulation,
    club: ClubId,
    person: PersonId,
    end: TalkEnd,
) -> Result<Reaction, Refusal> {
    let on = sim.world.meta.today;
    sim.world.talks.push(Talk {
        on,
        club,
        person,
        end,
    });
    Ok(Reaction::Failed(end))
}

/// A human makes an offer: the club that owns the player answers first, then the player.
pub(crate) fn propose(
    sim: &mut Simulation,
    club: ClubId,
    offer: Proposal,
) -> Result<Reaction, Refusal> {
    let (w, person) = (&sim.world, offer.person);
    let today = w.meta.today;
    if person.index() >= w.persons.len() {
        return Err(Refusal::Barred(Barrier::Retiring));
    }
    let later = !offer.loan && offer.fee == 0;
    let (way, from, start) = way(w, club, person, later).map_err(Refusal::Barred)?;
    // the human who answers for him, if his contract has to be bought
    let owner = from.filter(|_| way == Way::Now).map(|c| w.club_of(c));
    let human = owner.and_then(|c| w.recruiter(c));
    patience(w, club, person, human.is_some())?;
    let longest = seasons_offered(w, person, start);
    if longest == 0 {
        return Err(Refusal::Barred(Barrier::Retiring));
    }
    let loan = offer.loan && way == Way::Now;
    if !loan && !(1..=longest).contains(&i32::from(offer.seasons)) {
        return Err(Refusal::TooLong(longest as u8));
    }
    let wage = i64::from(offer.wage);
    let paid = from.map_or(0, |c| i64::from(w.contracts[c.index()].weekly_wage));
    let least = if loan { paid / 2 } else { LEAST_WAGE };
    if wage < least {
        return Err(Refusal::TooLittle(least));
    }
    let p = &w.persons[person.index()];
    if p.fit_from.days() - start.days() > MEDICAL - 1 {
        return fails(sim, club, person, TalkEnd::FailedMedical);
    }
    let seller = from.map(|c| Squad::new(w, w.club_of(c), today));
    let present =
        (seller.as_ref()).map(|s| (s.club, s.status(w, person).unwrap_or(Status::Rotation)));
    let squad = Squad::new(w, club, start);
    let seen = Judge::new(w, Some(club)).of(person).level;
    let mut deal = Deal {
        club,
        person,
        from,
        kind: ContractKind::Permanent,
        released: false,
        fee: 0,
        wage,
        start,
        end: contract_end(w, squad.nation, start, offer.seasons.into()),
        marks: Marks::default(),
        interest: Interest::default(),
    };
    if let (Way::Now, Some(id), Some(seller)) = (way, from, &seller) {
        if loan {
            if human.is_none() && !lends(w, seller, person, id, today) {
                return fails(sim, club, person, TalkEnd::NoReplacement);
            }
            deal.kind = ContractKind::Loan;
            deal.wage = wage.min(paid);
            deal.end = contract_end(w, squad.nation, start, 1).min(w.contracts[id.index()].end);
        } else {
            let (asked, clause) = asking(w, person, seller, club, id, today);
            let Some(asked) = asked else {
                return fails(sim, club, person, TalkEnd::NoReplacement);
            };
            let enough = i64::from(offer.fee) >= asked;
            if human.is_none() && !clause && just_arrived(w, id, today) {
                return fails(sim, club, person, TalkEnd::JustArrived);
            }
            if human.is_none() && !enough {
                let asked = if clause { asked } else { shown(w, asked) } as u32;
                let offered = offer.fee;
                return fails(sim, club, person, TalkEnd::TooExpensive { asked, offered });
            }
            (deal.fee, deal.released) = (offer.fee.into(), clause && enough);
        }
    }
    if let Some(b) = barrier(w, &deal) {
        return Err(Refusal::Barred(b));
    }
    let terms = Offer {
        club,
        wage: (!loan).then_some(wage),
        place: squad.place(w, p.best_position(), seen, person),
    };
    deal.marks = answer(w, person, present, terms, 0, today);
    if deal.marks.total() < 0 {
        return fails(sim, club, person, TalkEnd::Declined(deal.marks));
    }
    if let Some(m) = human {
        let same = |b: &Bid| b.club == club && b.person == person;
        sim.world.managers[m].bids.retain(|b| !same(b));
        if leaves_to_him(&mut sim.world, &deal) {
            let mut bids = sim.world.managers[m].bids.iter();
            let sent = bids.find(|b| same(b)).expect("just added");
            return Ok(Reaction::Sent(sent.until));
        }
    }
    conclude(sim, &deal);
    Ok(Reaction::Signed(start))
}

/// The wage a player of the club has in mind to stay, and the longest contract he may sign: none when
/// nothing can be offered to him.
pub fn extension(w: &World, club: ClubId, person: PersonId) -> Result<(i64, u8), Barrier> {
    let today = w.meta.today;
    let id = (w.owner_contract(person, today)).filter(|c| w.club_of(*c) == club);
    let id = id.ok_or(Barrier::Moved)?;
    let c = &w.contracts[id.index()];
    if w.teams[c.team.index()].kind != TeamKind::Senior {
        return Err(Barrier::Academy);
    }
    if !w.persons[person.index()].is_player() || w.next_contract(person, today).is_some() {
        return Err(Barrier::Bound);
    }
    let nation = w.nation_of_team(c.team);
    let next = contract_end(w, nation, today, 1).add_days(1);
    let most = seasons_offered(w, person, next).min(SEASONS);
    let latest = latest_end(w, person);
    let end = |s: i32| contract_end(w, nation, next, s);
    match (1..=most).rfind(|&s| end(s) <= latest && end(s) > c.end) {
        Some(most) => Ok((expected_wage(w, person, today, true), most as u8)),
        None => Err(Barrier::Retiring),
    }
}

/// A human offers one of his players to stay `seasons` more seasons after this one.
pub(crate) fn extend(
    sim: &mut Simulation,
    club: ClubId,
    person: PersonId,
    wage: u32,
    seasons: u8,
) -> Result<Reaction, Refusal> {
    let w = &sim.world;
    if person.index() >= w.persons.len() {
        return Err(Refusal::NotHisPlayer);
    }
    let today = w.meta.today;
    let (_, most) = extension(w, club, person).map_err(|b| match b {
        Barrier::Moved => Refusal::NotHisPlayer,
        b => Refusal::Barred(b),
    })?;
    patience(w, club, person, false)?;
    let id = w.owner_contract(person, today).expect("checked above");
    let nation = w.nation_of_team(w.senior_team(club));
    let next = contract_end(w, nation, today, 1).add_days(1);
    let end = contract_end(w, nation, next, seasons.into());
    if !(1..=most).contains(&seasons) || end <= w.contracts[id.index()].end {
        return Err(Refusal::TooLong(most));
    }
    let wage = i64::from(wage);
    if wage < LEAST_WAGE {
        return Err(Refusal::TooLittle(LEAST_WAGE));
    }
    let squad = Squad::new(w, club, today.add_days(1));
    let more = wage - i64::from(w.contracts[id.index()].weekly_wage);
    if more > 0 && more > squad.room(w) {
        return Err(Refusal::Barred(Barrier::Wages));
    }
    let p = &w.persons[person.index()];
    let place = squad.place(w, p.best_position(), p.ability(), person);
    let offer = Offer {
        club,
        wage: Some(wage),
        place,
    };
    let marks = answer(w, person, Some((club, place)), offer, squad.level(), today);
    if marks.total() < 0 {
        return fails(sim, club, person, TalkEnd::Declined(marks));
    }
    cut(sim, id, end);
    sim.world.contracts[id.index()].weekly_wage = wage as u32;
    Ok(Reaction::Extended(end))
}

/// A human breaks the contract of one of his players, who is paid part of what is left.
pub(crate) fn part_with(
    sim: &mut Simulation,
    club: ClubId,
    person: PersonId,
) -> Result<Reaction, Refusal> {
    let w = &sim.world;
    let today = w.meta.today;
    let own = (w.owner_contract(person, today)).filter(|c| w.club_of(*c) == club);
    let id = own.ok_or(Refusal::NotHisPlayer)?;
    if w.loan_of(person, today).is_some() {
        return Err(Refusal::Barred(Barrier::Bound));
    }
    let cost = release_cost(w, id);
    release_player(sim, id);
    crate::life::join(&mut sim.world, person);
    Ok(Reaction::Freed(cost))
}

/// What it costs to break a contract today.
pub fn release_cost(w: &World, contract: ContractId) -> i64 {
    let c = &w.contracts[contract.index()];
    let left = i64::from(c.weekly_wage) * i64::from(c.end.days() - w.meta.today.days()) / 7;
    share(left, w.rules.market.severance)
}

/// An offer for a player of a human is left to him: true once it is, false when it is not his to
/// answer.
pub(super) fn leaves_to_him(w: &mut World, d: &Deal) -> bool {
    let Some(from) = (d.from).filter(|c| w.contracts[c.index()].end >= d.start) else {
        return false; // free, or free by then
    };
    let Some(manager) = w.recruiter(w.club_of(from)).filter(|_| !d.released) else {
        return false;
    };
    let on = w.meta.today;
    let until = on.add_days(w.rules.market.human.days.into());
    let bids = &mut w.managers[manager].bids;
    if !bids
        .iter()
        .any(|b| b.club == d.club && b.person == d.person)
    {
        bids.push(Bid {
            on,
            until,
            club: d.club,
            person: d.person,
            kind: d.kind,
            fee: d.fee as u32,
            wage: d.wage as u32,
            end: d.end,
            marks: d.marks,
            interest: d.interest,
        });
    }
    true
}

/// Offers left without an answer are withdrawn, and so are those for players gone since.
pub(super) fn expire(w: &mut World) {
    let today = w.meta.today;
    for m in 0..w.managers.len() {
        for b in std::mem::take(&mut w.managers[m].bids) {
            if b.until >= today {
                w.managers[m].bids.push(b);
            } else {
                turned_down(w, &b, TalkEnd::NotForSale);
            }
        }
    }
}

/// He will not answer any more: the humans who asked for his players are told.
pub(crate) fn drop_bids(w: &mut World, manager: usize) {
    tell_humans(w, manager, TalkEnd::NotForSale, |_| true);
}

/// Drops the offers of a kind; the computer keeps no memory of those.
fn tell_humans(w: &mut World, manager: usize, end: TalkEnd, gone: impl Fn(&Bid) -> bool) {
    let bids = std::mem::take(&mut w.managers[manager].bids);
    let (gone, kept): (Vec<Bid>, Vec<Bid>) = bids.into_iter().partition(gone);
    w.managers[manager].bids = kept;
    for b in gone {
        if w.recruiter(b.club).is_some() {
            turned_down(w, &b, end);
        }
    }
}

fn turned_down(w: &mut World, b: &Bid, end: TalkEnd) {
    for m in &mut w.managers {
        m.bids.retain(|other| other != b);
    }
    w.talks.push(Talk {
        on: w.meta.today,
        club: b.club,
        person: b.person,
        end,
    });
}

/// A human answers an offer for one of his players.
pub(crate) fn reply(
    sim: &mut Simulation,
    manager: usize,
    (club, person): (ClubId, PersonId),
    reply: Reply,
) -> Result<Reaction, Refusal> {
    let w = &mut sim.world;
    let mut bids = w.managers[manager].bids.iter();
    let b = bids.find(|b| b.club == club && b.person == person);
    let b = *b.ok_or(Refusal::NoBid)?;
    let today = w.meta.today;
    let fee = match reply {
        Reply::Accept => i64::from(b.fee),
        Reply::Refuse => {
            turned_down(w, &b, TalkEnd::NotForSale);
            // a chance like this one does not come every day
            let rules = &w.rules.market.human;
            if w.has_episode(person, Cause::WantsAway) || b.marks.level >= rules.chance.into() {
                let by = rules.blocked;
                feel(w, person, Cause::Blocked, by);
            }
            return Ok(Reaction::Noted);
        }
        Reply::Ask(price) => {
            if w.recruiter(club).is_some() {
                let end = TalkEnd::TooExpensive {
                    asked: price,
                    offered: b.fee,
                };
                turned_down(w, &b, end);
                return Ok(Reaction::Passed);
            }
            let price = i64::from(price);
            let seen = Judge::before_an_offer(w, club).of(person);
            let most = share(believed_value(w, person, &seen), w.rules.market.buyer);
            let budget = w.account(club).transfer_budget;
            if b.kind == ContractKind::Loan
                || price > most.max(b.fee.into())
                || price + agents(w, price, 0) > budget
            {
                let end = TalkEnd::TooExpensive {
                    asked: price as u32,
                    offered: b.fee,
                };
                turned_down(w, &b, end);
                return Ok(Reaction::Failed(end));
            }
            price
        }
    };
    let start = today.add_days(1);
    let deal = Deal {
        club,
        person,
        from: w.owner_contract(person, start),
        kind: b.kind,
        released: false,
        fee,
        wage: b.wage.into(),
        start,
        end: b.end,
        marks: b.marks,
        interest: b.interest,
    };
    let nation = w.nation_of_team(w.senior_team(club));
    let closed = b.end <= start || transfer_window(w, nation, today).is_none();
    let closed = closed.then_some(Barrier::Closed);
    if let Some(barrier) = closed.or_else(|| barrier(w, &deal)) {
        w.managers[manager].bids.retain(|other| *other != b);
        return Ok(Reaction::Withdrawn(barrier));
    }
    if w.persons[person.index()].fit_from.days() - start.days() > MEDICAL - 1 {
        turned_down(w, &b, TalkEnd::FailedMedical);
        return Ok(Reaction::Failed(TalkEnd::FailedMedical));
    }
    conclude(sim, &deal);
    let w = &mut sim.world;
    w.managers[manager].bids.retain(|other| *other != b);
    tell_humans(w, manager, TalkEnd::ChoseAnother, |b| b.person == person);
    w.managers[manager].listed.retain(|l| l.person != person);
    Ok(Reaction::Sold)
}

/// A human puts a player up for sale at a price, or on loan, or takes him off the list.
pub(crate) fn list(
    w: &mut World,
    manager: usize,
    club: ClubId,
    person: PersonId,
    how: Option<Option<u32>>,
) -> Result<Reaction, Refusal> {
    let today = w.meta.today;
    let own = w.owner_contract(person, today);
    if !own.is_some_and(|c| w.club_of(c) == club) || !w.persons[person.index()].is_player() {
        return Err(Refusal::NotHisPlayer);
    }
    let mut listed = std::mem::take(&mut w.managers[manager].listed);
    let his = |p| (w.owner_contract(p, today)).is_some_and(|c| w.club_of(c) == club);
    listed.retain(|l| l.person != person && his(l.person));
    listed.extend(how.map(|price| Listing { person, price }));
    w.managers[manager].listed = listed;
    Ok(Reaction::Noted)
}
