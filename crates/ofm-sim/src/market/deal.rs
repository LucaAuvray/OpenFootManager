//! One deal: the price a club asks, the terms a player accepts, the last checks, and what the
//! deal changes in the world.

use ofm_core::{Date, Rng, Stream};
use ofm_world::{
    Cause, ClauseKind, ClubId, Contract, ContractId, ContractKind, Interest, Line, Marks, NationId,
    Payment, Penalty, PersonId, Pledge, Talk, TalkEnd, TeamKind, World, share,
};

use super::player::{
    HOPE, Offer, answer, approachable, believed_value, clubs_since, last_age, length,
    seasons_offered, value,
};
use super::squad::{MATCH_SQUAD, Member, Need, Squad, Status, academy};
use super::{Mode, contract_end, cut, season_start, sign};
use crate::Simulation;
use crate::finance::month_end;
use crate::generation::LEAVES_ACADEMY;
use crate::life::join;
use crate::scouting::Judge;

/// Youngest age of an international transfer, and of any transfer.
const ADULT: i32 = 18;
const YOUNGEST: i32 = 16;
/// Players an academy never goes under.
const ACADEMY: usize = 14;
/// Wage offered over what the club pays at this level, round after round.
const ROUNDS: [i64; 3] = [900, 1_050, 1_200];
/// Nobody works for less, a week.
pub(crate) const LEAST_WAGE: i64 = 20;
/// Yearly parts of a fee that is not paid at once.
const PARTS: i64 = 3;

/// What a club, a player and the club that owns him agree on.
#[derive(Clone, Debug)]
pub(crate) struct Deal {
    pub club: ClubId,
    pub person: PersonId,
    /// The contract he is under.
    pub from: Option<ContractId>,
    pub kind: ContractKind,
    /// His club could not refuse: the fee is that of his release clause.
    pub released: bool,
    pub fee: i64,
    /// Weekly; of a loan, the part the borrower pays.
    pub wage: i64,
    pub start: Date,
    pub end: Date,
    pub marks: Marks,
    pub interest: Interest,
}

/// Two significant digits, or three for a large amount.
pub(crate) fn round_amount(amount: i64) -> i64 {
    let mut unit = 1;
    while amount / unit >= 1_000 {
        unit *= 10;
    }
    amount / unit * unit
}

pub(crate) fn agents(w: &World, fee: i64, wage: i64) -> i64 {
    let base = if fee > 0 { fee } else { wage * 52 };
    share(base, w.rules.market.agents)
}

/// What a club keeps for a player it has to buy: his price, and the agents.
fn set_aside(w: &World, price: u32) -> i64 {
    i64::from(price) + agents(w, price.into(), 0)
}

/// The release clause of a contract, if it has one.
fn release(w: &World, contract: ContractId) -> Option<i64> {
    (w.clauses_of(contract).iter()).find_map(|c| match c.kind {
        ClauseKind::Release(amount) => Some(i64::from(amount)),
        _ => None,
    })
}

/// Days a club keeps a player it has signed, and the longest absence a medical lets through.
const KEEPS: i32 = 183;
pub(crate) const MEDICAL: i32 = 31;

/// Whether the club that owns a player signed him from elsewhere too lately to sell him.
pub(crate) fn just_arrived(w: &World, contract: ContractId, on: Date) -> bool {
    let own = &w.contracts[contract.index()];
    on.days() - own.start.days() < KEEPS
        && (w.contracts_of_person(own.person).iter())
            .filter(|c| w.contracts[c.index()].start < own.start)
            .any(|&c| w.club_of(c) != w.club_of(contract))
}

/// Whether a club can do without one of its players, and still fill a match sheet.
fn spares(w: &World, seller: &Squad, person: PersonId, on: Date) -> bool {
    match seller.members.iter().find(|m| m.person == person) {
        Some(m) => {
            let surplus = seller.status(person) == Some(Status::Surplus);
            seller.can_spare(w, m) || (surplus && seller.members.len() > MATCH_SQUAD)
        }
        None => academy(w, seller.club, on) > ACADEMY,
    }
}

/// Whether a club has stopped holding a player back: he asked to go, or his coach promised it.
pub(crate) fn lets_go(w: &World, person: PersonId) -> bool {
    w.has_episode(person, Cause::WantsAway)
        || w.promises_of(person)
            .iter()
            .any(|p| p.pledge == Pledge::Leave)
}

/// What the club `seller` asks for one of its players: `None` when it has no one to replace him.
/// The flag tells a release clause.
pub(crate) fn asking(
    w: &World,
    person: PersonId,
    seller: &Squad,
    buyer: ClubId,
    contract: ContractId,
    on: Date,
) -> (Option<i64>, bool) {
    let rules = &w.rules.market.seller;
    let status = seller.status(person);
    // a human decides alone whether he can do without him
    let human = w.recruiter(seller.club);
    let listed = human.and_then(|m| w.managers[m].listed.iter().find(|l| l.person == person));
    let leaves = lets_go(w, person);
    let part = match status {
        _ if leaves => rules.surplus,
        Some(Status::Key) => rules.key,
        Some(Status::Rotation) | None => rules.rotation,
        Some(Status::Surplus) => rules.surplus,
    };
    let league = |club: ClubId| w.league_at(w.senior_team(club), on);
    let mut part = i64::from(part);
    if league(buyer) == league(seller.club) {
        part += i64::from(rules.rival);
    }
    if w.account(seller.club).cash() < 0 || seller.overspends() {
        part -= i64::from(rules.debt);
    }
    let usual = || round_amount(share(value(w, person, on), part));
    let asked = match listed.and_then(|l| l.price) {
        Some(price) => Some(price.into()),
        None => (human.is_some() || spares(w, seller, person, on)).then(usual),
    };
    match (asked, release(w, contract)) {
        (Some(a), Some(r)) if r < a => (Some(r), true),
        (None, Some(r)) => (Some(r), true),
        (a, _) => (a, false),
    }
}

/// Whether rules keep the player from joining a club of `nation`: too young to leave his
/// country or his academy.
pub(crate) fn too_young(w: &World, person: PersonId, nation: NationId, on: Date) -> bool {
    let p = &w.persons[person.index()];
    let age = p.birth.age_on(on);
    // where he is registered, his contract over or not
    let from = (w.contracts_of_person(person).last())
        .map_or(p.nation, |c| w.nation_of_team(w.contracts[c.index()].team));
    age < YOUNGEST || (age < ADULT && from != nation)
}

/// Ages at which a club lends a player it counts on for later, once he does not start.
const LENT: (i32, i32) = (17, 21);
/// How often, in per cent, a club asks for a loan of a player it could buy.
const RATHER_LOAN: u32 = 40;

/// Whether his age makes a player who does not start one to lend.
pub(crate) fn can_be_lent(w: &World, contract: ContractId, on: Date) -> bool {
    let person = w.contracts[contract.index()].person;
    let age = w.persons[person.index()].birth.age_on(on);
    (LENT.0..=LENT.1).contains(&age)
}

/// Whether a club lends one of its players: one it can do without, a boy who does not start, or one it can no
/// longer pay.
pub(crate) fn lends(w: &World, seller: &Squad, person: PersonId, on: Date) -> bool {
    let member = seller.members.iter().find(|m| m.person == person);
    let contract = w.owner_contract(person, on);
    match seller.status(person) {
        Some(Status::Surplus) => true,
        _ if member.is_some_and(|m| seller.too_dear(w, m)) => true,
        Some(Status::Rotation) | None => contract.is_some_and(|c| can_be_lent(w, c, on)),
        Some(Status::Key) => false,
    }
}

/// A player on offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OnOffer {
    pub nation: NationId,
    pub person: PersonId,
    /// His club can no longer pay him: it lends him or, in his last season, sells him to who pays him less.
    pub dear: bool,
}

/// The players a club offers to the others: those it would rather see play elsewhere for a season and, when it
/// pays more than its budget, those it can no longer afford.
pub(crate) fn offered(w: &World, club: ClubId, on: Date) -> Vec<OnOffer> {
    let nation = w.nation_of_team(w.senior_team(club));
    let shown = |person, dear| OnOffer {
        nation,
        person,
        dear,
    };
    if let Some(m) = w.recruiter(club) {
        let there = |p: &PersonId| w.club_on(*p, on) == Some(club);
        let listed = w.managers[m].listed.iter().map(|l| l.person);
        return (listed.filter(there)).map(|p| shown(p, false)).collect();
    }
    let season_end = contract_end(w, nation, on, 1);
    let lasting = |c: ContractId| w.contracts[c.index()].end > season_end;
    let squad = Squad::new(w, club, on);
    let too_dear = |m: &Member| squad.too_dear(w, m);
    let seniors = (squad.members.iter())
        .filter(|m| !m.borrowed && (too_dear(m) || lasting(m.contract)))
        .filter(|m| match squad.status(m.person) {
            _ if too_dear(m) || lets_go(w, m.person) => true,
            Some(Status::Surplus) => true,
            Some(Status::Rotation) => can_be_lent(w, m.contract, on),
            _ => false,
        });
    let mut all: Vec<OnOffer> = seniors.map(|m| shown(m.person, too_dear(m))).collect();
    let academy = w.team_of_kind(club, TeamKind::Under19);
    for &id in w.contracts_of_team(academy) {
        let c = &w.contracts[id.index()];
        if (c.start..=c.end).contains(&on) && lasting(id) && can_be_lent(w, id, on) {
            all.push(shown(c.person, false));
        }
    }
    all
}

/// Talks for a player: what the three sides agree on, or why it ended.
#[expect(clippy::too_many_arguments, reason = "two callers")]
pub(crate) fn negotiate(
    w: &World,
    judge: &Judge,
    squad: &Squad,
    need: &Need,
    person: PersonId,
    interest: Interest,
    (mode, start): (Mode, Date),
    rng: &mut Rng,
) -> Result<Deal, TalkEnd> {
    let (rules, today) = (&w.rules.market, w.meta.today);
    let p = &w.persons[person.index()];
    if p.fit_from.days() - start.days() > MEDICAL - 1 {
        return Err(TalkEnd::FailedMedical);
    }
    // his own club knows him; this one believes what its scouts say
    let seen = judge.of(person);
    let budget = w.account(squad.club).transfer_budget;
    let from = w.owner_contract(person, start.min(today.add_days(1)));
    let seller = from.map(|c| Squad::new(w, w.club_of(c), today));
    let status = |s: &Squad| s.status(person).unwrap_or(Status::Rotation);
    let present = seller.as_ref().map(|s| (s.club, status(s)));

    let (mut fee, mut kind, mut released) = (0, ContractKind::Permanent, false);
    if let (Mode::Window, Some(contract), Some(seller)) = (mode, from, &seller) {
        let (asked, clause) = asking(w, person, seller, squad.club, contract, today);
        let Some(asked) = asked else {
            return Err(TalkEnd::NoReplacement);
        };
        let hurry = if need.urgency >= 80 { 100 } else { 0 };
        let rich = if asked * 3 <= budget { 150 } else { 0 };
        let most = i64::from(rules.buyer) + hurry + rich;
        let most = share(believed_value(w, person, &seen), most);
        let kept = just_arrived(w, contract, today);
        let (affordable, agreed) = (
            asked + agents(w, asked, 0) <= budget,
            (asked <= most || clause) && !kept,
        );
        let lent = lends(w, seller, person, today);
        // a human who has put him on the list has said how he leaves
        let human = w.recruiter(seller.club);
        let listed = human.and_then(|m| w.managers[m].listed.iter().find(|l| l.person == person));
        let lent = listed.map_or(lent, |l| l.price.is_none());
        let lent =
            lent && w.contracts[contract.index()].end > contract_end(w, squad.nation, start, 1);
        if lent && (!affordable || !agreed || rng.below(100) < RATHER_LOAN) {
            kind = ContractKind::Loan;
        } else if affordable && agreed {
            (fee, released) = (asked, clause);
        } else if kept {
            return Err(TalkEnd::JustArrived);
        } else {
            return Err(TalkEnd::TooExpensive {
                asked: asked as u32,
                offered: most.min(budget).max(0) as u32,
            });
        }
    }

    let place = squad.place(w, person, seen.level);
    let own = squad.wage(w, seen.level);
    let room = squad.offer(w);
    let mut deal = Deal {
        club: squad.club,
        person,
        from,
        kind,
        released,
        fee,
        wage: 0,
        start,
        end: start,
        marks: Marks::default(),
        interest,
    };
    if kind == ContractKind::Loan {
        let contract = &w.contracts[from.expect("a loan has an owner").index()];
        let offer = Offer {
            club: squad.club,
            wage: None,
            place,
        };
        deal.wage = own.min(i64::from(contract.weekly_wage)).min(room).max(0);
        deal.end = contract_end(w, squad.nation, start, 1).min(contract.end);
        deal.marks = answer(w, person, present, offer, 0, today);
        return if deal.marks.total() >= 0 {
            Ok(deal)
        } else {
            Err(TalkEnd::Declined(deal.marks))
        };
    }
    let longest = seasons_offered(w, person, start).min(squad.longest(w, person, start));
    let hope = p.birth.age_on(start) <= HOPE && seen.potential >= squad.target;
    let seasons = length(longest, place == Status::Key || hope, rng);
    deal.end = contract_end(w, squad.nation, start, seasons);
    for round in ROUNDS {
        let wage = share(own, round).min(room).max(LEAST_WAGE);
        let offer = Offer {
            club: squad.club,
            wage: Some(wage),
            place,
        };
        deal.wage = wage;
        deal.marks = answer(w, person, present, offer, 0, today);
        if deal.marks.total() >= 0 {
            return Ok(deal);
        }
        if wage == room {
            break;
        }
    }
    Err(TalkEnd::Declined(deal.marks))
}

/// Whether a club may sign no one on `on`, but for the players a match cannot do without.
pub(crate) fn embargoed(w: &World, club: ClubId, on: Date) -> bool {
    (w.sanctions.iter())
        .any(|s| s.club == club && matches!(s.penalty, Penalty::Embargo(until) if on <= until))
}

/// Players over the age limit a club has on loan elsewhere, and those it borrows; then its loans
/// with `other`, whatever their age.
fn loans(w: &World, club: ClubId, other: ClubId, on: Date) -> ([usize; 2], [usize; 2]) {
    let nation = w.nation_of_team(w.senior_team(club));
    let profile = w.nations[nation.index()].profile;
    let free = i32::from(
        w.rules.profiles[usize::from(profile)]
            .registration()
            .free_age,
    );
    let (mut all, mut between) = ([0; 2], [0; 2]);
    let mut count = |way: usize, person: PersonId, with: ClubId| {
        all[way] += usize::from(w.persons[person.index()].birth.age_on(on) > free);
        between[way] += usize::from(with == other);
    };
    for &team in w.teams_of_club(club) {
        for &id in w.contracts_of_team(team) {
            let c = &w.contracts[id.index()];
            if !(c.start..=c.end).contains(&on) {
                continue;
            }
            if c.kind == ContractKind::Loan {
                let owner = w.owner_contract(c.person, on).expect("a loan has an owner");
                count(1, c.person, w.club_of(owner));
            } else if let Some(l) = w.loan_of(c.person, on) {
                count(0, c.person, w.club_of(l));
            }
        }
    }
    (all, between)
}

/// What stops a deal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    /// He is at the club already.
    Own,
    /// On loan, or signed for later by another club.
    Bound,
    /// No window is open.
    Closed,
    Retiring,
    /// His academy sees to his contract.
    Academy,
    /// He is no longer where he was.
    Moved,
    Embargo,
    TooYoung,
    Registration,
    Wages,
    Budget,
    ClubsThisSeason,
    /// His club has no one else.
    Needed,
    Loans,
}

/// Whether the deal still stands: others may have been struck since the talks.
pub(crate) fn stands(w: &World, d: &Deal) -> bool {
    barrier(w, d).is_none()
}

/// The first rule that stops a deal.
pub(crate) fn barrier(w: &World, d: &Deal) -> Option<Barrier> {
    let today = w.meta.today;
    let tomorrow = today.add_days(1);
    let buyer = Squad::new(w, d.club, d.start);
    let profile = w.nations[buyer.nation.index()].profile;
    let limits = w.rules.profiles[usize::from(profile)].registration();
    // on the last day of a loan, only the club that borrowed him may keep him
    let borrowed = (w.loan_of(d.person, today)).is_some_and(|loan| w.club_of(loan) == d.club);
    if !(borrowed || approachable(w, d.person)) {
        return Some(Barrier::Bound);
    }
    if w.owner_contract(d.person, tomorrow.min(d.start)) != d.from {
        return Some(Barrier::Moved);
    }
    if embargoed(w, d.club, today) && !(d.from.is_none() && buyer.lacks_players()) {
        return Some(Barrier::Embargo);
    }
    if too_young(w, d.person, buyer.nation, d.start) {
        return Some(Barrier::TooYoung);
    }
    if !buyer.can_register(w, d.person, d.start) {
        return Some(Barrier::Registration);
    }
    if d.wage > buyer.room(w).max(LEAST_WAGE) {
        return Some(Barrier::Wages);
    }
    if d.fee + agents(w, d.fee, 0) > w.account(d.club).transfer_budget.max(0) {
        return Some(Barrier::Budget);
    }
    let (mut held, mut played) = clubs_since(w, d.person, season_start(w, buyer.nation, d.start));
    for clubs in [&mut held, &mut played] {
        if !clubs.contains(&d.club) {
            clubs.push(d.club);
        }
    }
    if held.len() > usize::from(limits.clubs_per_season) || played.len() > 2 {
        return Some(Barrier::ClubsThisSeason);
    }
    // free, or free by then, when his contract ends first
    let from = d.from.filter(|c| w.contracts[c.index()].end >= d.start)?;
    let owner = w.club_of(from);
    let seller = Squad::new(w, owner, tomorrow);
    if !d.released && w.recruiter(owner).is_none() && !spares(w, &seller, d.person, tomorrow) {
        return Some(Barrier::Needed);
    }
    if d.kind == ContractKind::Loan {
        let (lent, borrowed) = (
            loans(w, owner, d.club, tomorrow),
            loans(w, d.club, owner, tomorrow),
        );
        let most = usize::from(limits.loans);
        let age = w.persons[d.person.index()].birth.age_on(d.start);
        let young = age <= i32::from(limits.free_age);
        let fits = (young || (lent.0[0] < most && borrowed.0[1] < most))
            && lent.1[0] < usize::from(limits.loans_per_club);
        return (!fits).then_some(Barrier::Loans);
    }
    None
}

/// Writes a deal that stands in the world: contracts, clauses, money, budgets.
pub(crate) fn conclude(sim: &mut Simulation, d: &Deal) {
    let today = sim.world.meta.today;
    let key = 1 << 47 | (today.days() as u64) << 26 | u64::from(d.person.0);
    let mut rng = Rng::substream(sim.world.meta.seed, Stream::Market, key);
    let price = value(&sim.world, d.person, today);
    let bought = d
        .from
        .filter(|c| sim.world.contracts[c.index()].end >= d.start);
    if let Some(from) = bought {
        let owner = sim.world.club_of(from);
        let seller = Squad::new(&sim.world, owner, today);
        let key = seller.status(d.person) == Some(Status::Key);
        if key && d.kind == ContractKind::Permanent {
            let by = sim.world.rules.life.fans.sale;
            let fans = &mut sim.world.seats[owner.index()].fans;
            *fans = fans.saturating_add_signed(by);
        }
    }
    join(&mut sim.world, d.person);
    if let (Some(from), ContractKind::Permanent) = (bought, d.kind) {
        pay_fee(sim, d.club, from, d.person, d.fee);
        cut(sim, from, d.start.add_days(-1));
    }
    let team = sim.world.senior_team(d.club);
    let id = sign(
        sim,
        Contract {
            person: d.person,
            team,
            start: d.start,
            end: d.end,
            weekly_wage: d.wage as u32,
            kind: d.kind,
            fee: d.fee as u32,
        },
    );
    let w = &mut sim.world;
    let rules = &w.rules.market;
    let luck = i64::from(rng.below(1_000));
    let clause = if d.kind == ContractKind::Loan {
        let owner = &w.contracts[bought.expect("a loan has an owner").index()];
        let price = round_amount(price) as u32;
        let (option, obligation) = (i64::from(rules.option), i64::from(rules.obligation));
        // a boy may still grow before the end of the loan: no one can tell what he will be worth
        let grown = w.persons[d.person.index()].birth.age_on(d.start) > LEAVES_ACADEMY
            // a human is never bound to buy without a word
            && w.recruiter(d.club).is_none();
        if owner.end <= d.end || price == 0 {
            None
        } else if luck < obligation
            && grown
            && set_aside(w, price) <= w.account(d.club).transfer_budget
        {
            Some(ClauseKind::Obligation(price))
        } else {
            (luck < obligation + option).then_some(ClauseKind::Option(price))
        }
    } else {
        None
    };
    if let Some(ClauseKind::Obligation(price)) = clause {
        w.account_mut(d.club).transfer_budget -= set_aside(w, price);
    }
    if let Some(kind) = clause {
        w.add_clause(id, kind);
    }
    if d.kind == ContractKind::Permanent {
        if let Some(from) = bought.filter(|_| d.fee > 0 && luck < i64::from(w.rules.market.sell_on))
        {
            let to = w.club_of(from);
            let share = 50 * (2 + rng.below(3) as u16);
            w.add_clause(id, ClauseKind::SellOn { share, to });
        }
        if rng.below(1_000) < u32::from(w.rules.market.release) && price > 0 {
            let amount = round_amount(price * i64::from(rng.range(15, 30)) / 10);
            w.add_clause(id, ClauseKind::Release(amount as u32));
        }
        let agents = agents(w, d.fee, d.wage);
        w.book(d.club, Line::Agents, -agents);
        w.account_mut(d.club).transfer_budget -= d.fee + if d.fee > 0 { agents } else { 0 };
    }
    w.talks.push(Talk {
        on: today,
        club: d.club,
        person: d.person,
        end: TalkEnd::Signed(d.interest),
    });
}

/// Days a player was with each club between 12 and 23, each worth 5 % of the solidarity a year
/// before his 16th birthday and 10 % after: in thousandths of a per cent.
fn training(w: &World, person: PersonId) -> Vec<(ClubId, i64)> {
    let birthday = |age: i32| {
        let (y, m, d) = w.persons[person.index()].birth.ymd();
        Date::from_ymd(y + age, m, d).unwrap_or_else(|| Date::from_ymd(y + age, m, 28).expect("28"))
    };
    let (first, senior, last) = (birthday(12), birthday(16), birthday(24));
    let worth = |from: Date, to: Date| -> i64 {
        let days = |a: Date, b: Date| i64::from((b.days() - a.days()).max(0));
        let to = to.add_days(1);
        5 * days(from.max(first), to.min(senior)) + 10 * days(from.max(senior), to.min(last))
    };
    let today = w.meta.today;
    let mut clubs: Vec<(ClubId, i64)> = Vec::new();
    let mut add = |club: ClubId, amount: i64| match clubs.iter_mut().find(|c| c.0 == club) {
        Some(c) => c.1 += amount,
        None => clubs.push((club, amount)),
    };
    for &id in w.contracts_of_person(person) {
        let c = &w.contracts[id.index()];
        let days = worth(c.start, c.end.min(today));
        add(w.club_of(id), days);
        if c.kind == ContractKind::Loan
            && let Some(owner) = w.owner_contract(person, c.start)
        {
            add(w.club_of(owner), -days);
        }
    }
    clubs
}

/// The fee of a transfer, over three years when it is large: to the clubs that trained him, to
/// the one that kept a share of the sale, and the rest to the seller.
pub(crate) fn pay_fee(
    sim: &mut Simulation,
    buyer: ClubId,
    from: ContractId,
    person: PersonId,
    fee: i64,
) {
    let w = &mut sim.world;
    let seller = w.club_of(from);
    let mut left = fee;
    let mut payees = Vec::new();
    let solidarity = share(fee, w.rules.market.solidarity);
    for (club, worth) in training(w, person) {
        let amount = solidarity * worth / (100 * 365);
        if club != seller && club != buyer && amount > 0 {
            payees.push((club, Line::Solidarity, amount));
            left -= amount;
        }
    }
    for clause in w.clauses_of(from) {
        if let ClauseKind::SellOn { share: part, to } = clause.kind {
            // a club that buys its player back pays itself nothing
            let amount = if to == buyer { 0 } else { share(fee, part) };
            payees.push((to, Line::Sales, amount));
            left -= amount;
        }
    }
    payees.push((seller, Line::Sales, left));
    let parts = if fee >= i64::from(w.rules.market.instalments) {
        PARTS
    } else {
        1
    };
    let today = w.meta.today;
    for (payee, line, total) in payees {
        for i in 0..parts {
            let amount = total * (i + 1) / parts - total * i / parts;
            if amount == 0 {
                continue;
            }
            if i == 0 {
                w.book(buyer, Line::Purchases, -amount);
                w.book(payee, line, amount);
            } else {
                w.add_payment(Payment {
                    due: month_end(today.add_days(365 * i as i32)),
                    payer: buyer,
                    payee,
                    amount: amount as u32,
                    line,
                });
            }
        }
    }
    let part = w.rules.finance.sale_share;
    w.account_mut(seller).transfer_budget += share(left, part);
}

/// The end of a loan: the borrower buys the player when it has to, or when it may and wants to.
pub(crate) fn end_of_loan(sim: &mut Simulation, loan: ContractId) {
    let w = &sim.world;
    let (person, today) = (w.contracts[loan.index()].person, w.meta.today);
    let start = today.add_days(1);
    let club = w.club_of(loan);
    let price = (w.clauses_of(loan).iter()).find_map(|c| match c.kind {
        ClauseKind::Option(price) => Some((price, false)),
        ClauseKind::Obligation(price) => Some((price, true)),
        _ => None,
    });
    let owner = w.owner_contract(person, start);
    let (Some((price, bound)), Some(from)) = (price, owner) else {
        return;
    };
    let squad = Squad::new(w, club, start);
    let seasons = seasons_offered(w, person, start).min(squad.longest(w, person, start));
    let ability = w.persons[person.index()].ability(&w.rules);
    let place = squad.place(w, person, ability);
    let wage = i64::from(w.contracts[from.index()].weekly_wage);
    let offer = Offer {
        club,
        wage: Some(squad.wage(w, ability).max(wage)),
        place,
    };
    let seller = w.club_of(from);
    let marks = answer(w, person, Some((seller, Status::Surplus)), offer, 0, today);
    let deal = Deal {
        club,
        person,
        from: Some(from),
        kind: ContractKind::Permanent,
        released: true,
        fee: price.into(),
        wage: offer.wage.expect("a wage"),
        start,
        end: contract_end(w, squad.nation, start, seasons.max(1)),
        marks,
        interest: Interest::default(),
    };
    if bound {
        // what was set aside is spent
        sim.world.account_mut(club).transfer_budget += set_aside(&sim.world, price);
        conclude(sim, &deal);
    } else if (w.recruiter(club)).map_or(place > Status::Surplus, |m| {
        w.managers[m].options.contains(&person)
    }) && seasons > 0
        && marks.total() >= 0
        && stands(w, &deal)
        && w.persons[person.index()].birth.age_on(start) < last_age(w, person)
    {
        conclude(sim, &deal);
    }
}

/// The club breaks a contract today and pays part of the wages left.
pub(crate) fn release_player(sim: &mut Simulation, contract: ContractId) {
    let w = &mut sim.world;
    let (c, today) = (&w.contracts[contract.index()], w.meta.today);
    let left = i64::from(c.weekly_wage) * i64::from(c.end.days() - today.days()) / 7;
    let club = w.club_of(contract);
    let amount = share(left, w.rules.market.severance);
    w.book(club, Line::Severance, -amount);
    cut(sim, contract, today);
}
