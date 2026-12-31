//! The market: players signed, bought, borrowed and kept by the clubs run by the computer. On a
//! given day each club thinks alone, from the same world, side by side; the deals are then struck
//! one after the other in a fixed order, each checked again.

mod deal;
mod human;
mod player;
mod renew;
mod scouting;
mod squad;

use std::cmp::Reverse;
use std::mem;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{CalendarModel, NationProfile, Position};
use ofm_world::{
    ClubId, Contract, ContractId, ContractKind, Interest, Job, NationId, PersonId, Role, Talk,
    TalkEnd, World, share,
};

use deal::{
    Deal, can_be_lent, conclude, embargoed, end_of_loan, just_arrived, negotiate, offered, stands,
    too_young,
};
use player::{approachable, seasons_offered};
use squad::{Member, Need, Squad};

pub use deal::Barrier;
pub use human::{Proposal, Quote, Reply, Way, extension, places, quote, release_cost};
pub use squad::Status;

pub(crate) use deal::{LEAST_WAGE, release_player, round_amount};
pub(crate) use human::{drop_bids, extend, list, part_with, propose, reply};
pub(crate) use player::last_age;
pub use player::{believed_value, value};
pub(crate) use scouting::Scouting;
pub(crate) use squad::MATCH_SQUAD;
pub(crate) use squad::Squad as ClubSquad;

use crate::finance::month_end;
use crate::scouting::Judge;
use crate::{Due, Simulation, in_parallel, life};

/// Nations other than its own a club looks at each time.
const ABROAD: usize = 4;
/// Players on offer looked at along with each of them.
const LENT: usize = 3;
/// One club out of so many, each month, looks for players who will be free next season.
const FORESIGHT: i32 = 5;
/// Days before the end of a contract from which another club may sign the player for later.
const AHEAD: i32 = 183;
/// Timing mark of a player without a club, out of 50.
const FREE_NOW: i32 = 36;
/// Ages between which a player who costs nothing is worth the most: he is signed to play, not to be sold on.
const READY: (i32, i32) = (22, 29);
/// Days a club may start a season without enough players for a match: its rivals are not playing
/// yet either.
const REBUILDING: i32 = 31;
/// Urgency from which a club looks for players while its window is closed.
const PRESSING: i32 = 70;

/// What a club may do on a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mode {
    /// Its window is open.
    Window,
    /// Only players without a club.
    Free,
    /// Players whose contract ends with the season, for the next one.
    Ahead,
    /// Players without a club, at once: it cannot fill a match sheet.
    Short,
}

fn calendar(w: &World, nation: NationId) -> &CalendarModel {
    &w.rules.calendars[usize::from(w.nations[nation.index()].calendar)]
}

pub(crate) fn profile(w: &World, nation: NationId) -> &NationProfile {
    &w.rules.profiles[usize::from(w.nations[nation.index()].profile)]
}

/// Whether the clubs of a nation may trade players on `day`. One that came with its squads of a later day waits for it.
pub(crate) fn trades(w: &World, nation: NationId, day: Date) -> bool {
    (w.nations[nation.index()].transfers_from).is_none_or(|from| from <= day)
}

/// The transfer window of a nation open on `day`: its first and last days.
pub fn transfer_window(w: &World, nation: NationId, day: Date) -> Option<(Date, Date)> {
    if !trades(w, nation, day) {
        return None;
    }
    let year = day.ymd().0;
    let windows = &calendar(w, nation).transfer_windows;
    (year - 1..=year)
        .flat_map(|y| windows.iter().map(move |t| t.resolve(y)))
        .find(|(open, close)| (*open..=*close).contains(&day))
}

/// The last day of the first window to close from `day` on.
pub(crate) fn first_window_end(w: &World, nation: NationId, day: Date) -> Date {
    let year = day.ymd().0;
    let windows = &calendar(w, nation).transfer_windows;
    (year - 1..=year + 1)
        .flat_map(|y| windows.iter().map(move |t| t.resolve(y).1))
        .filter(|close| *close >= day)
        .min()
        .expect("a window every year")
}

/// The year a nation's season holding `day` starts in.
fn season_year(w: &World, nation: NationId, day: Date) -> i32 {
    let year = day.ymd().0;
    year - i32::from(calendar(w, nation).season_start.resolve(year) > day)
}

pub(crate) fn season_start(w: &World, nation: NationId, day: Date) -> Date {
    let year = season_year(w, nation, day);
    calendar(w, nation).season_start.resolve(year)
}

/// The last day of a contract of `seasons` seasons, the one holding `start` included.
pub(crate) fn contract_end(w: &World, nation: NationId, start: Date, seasons: i32) -> Date {
    let year = season_year(w, nation, start);
    calendar(w, nation).season_end.resolve(year + seasons - 1)
}

/// Adds a contract to the world and its end to the agenda.
pub(crate) fn sign(sim: &mut Simulation, c: Contract) -> ContractId {
    let end = c.end;
    let id = sim.world.add_contract(c);
    sim.agenda.push(end, Due::ContractEnd(id));
    id
}

/// A contract ends on `on`, sooner or later than it was meant to.
pub(crate) fn cut(sim: &mut Simulation, id: ContractId, on: Date) {
    let old = mem::replace(&mut sim.world.contracts[id.index()].end, on);
    sim.agenda.remove(old, &Due::ContractEnd(id));
    if on > sim.world.meta.today {
        sim.agenda.push(on, Due::ContractEnd(id));
    }
}

/// The last day of a contract: a loan may end in a sale, a coach is judged, the rest of the staff stay,
/// the players are free.
pub(crate) fn contract_ends(sim: &mut Simulation, id: ContractId) {
    let w = &sim.world;
    let c = &w.contracts[id.index()];
    if c.end != w.meta.today {
        return; // changed earlier today
    }
    if c.kind == ContractKind::Loan {
        let person = c.person;
        end_of_loan(sim, id);
        life::join(&mut sim.world, person);
    } else if w.persons[c.person.index()].role == Role::Staff(Job::HeadCoach) {
        life::contract_ends(sim, id);
    } else if w.persons[c.person.index()].is_staff() {
        sim.renew(id);
    }
}

/// What a club comes to after thinking: the deals it can strike, the best first, and the talks
/// that failed.
#[derive(Default)]
struct Thought {
    deals: Vec<Deal>,
    talks: Vec<Talk>,
}

/// Clubs and players who talked lately, sorted.
type Refused = Vec<(ClubId, PersonId)>;

fn refused(w: &World) -> Refused {
    let failed = w
        .talks
        .iter()
        .filter(|t| !matches!(t.end, TalkEnd::Signed(_)));
    let mut all: Refused = failed.map(|t| (t.club, t.person)).collect();
    all.sort_unstable();
    all
}

/// Weighs a player for a place to fill, as far as the club knows him; `None` if it cannot have him. A player too
/// `dear` for his own club may come on loan, which pays the rest, or for less.
fn weigh(
    w: &World,
    judge: &Judge,
    squad: &Squad,
    need: &Need,
    person: PersonId,
    dear: bool,
    (mode, start): (Mode, Date),
) -> Option<Interest> {
    let today = w.meta.today;
    if !approachable(w, person)
        || too_young(w, person, squad.nation, start)
        || seasons_offered(w, person, start) == 0
    {
        return None;
    }
    let contract = w.owner_contract(person, today.add_days(1));
    let end = contract.map(|c| w.contracts[c.index()].end);
    let fits = match (mode, end) {
        (Mode::Window | Mode::Free | Mode::Short, None) => true,
        (Mode::Window, Some(end)) => end > start,
        (Mode::Ahead, Some(end)) => end == start.add_days(-1),
        _ => false,
    };
    if !fits || contract.is_some_and(|c| w.club_of(c) == squad.club) {
        return None;
    }
    let (p, account) = (&w.persons[person.index()], w.account(squad.club));
    let seen = judge.of(person);
    let ability = seen.level;
    let middle = (need.range.0 + need.range.1) / 2;
    let price = match (mode, contract) {
        (Mode::Window, Some(_)) => believed_value(w, person, &seen),
        _ => 0,
    };
    let part = |amount: i64, of: i64| (amount * 100 / of.max(1)).clamp(0, 100) as i32;
    let mut cost = part(price, account.transfer_budget);
    let wage = part(squad.wage(w, ability), squad.offer(w));
    // he earns much more than the club pays
    let earns = contract.map_or(0, |c| i64::from(w.contracts[c.index()].weekly_wage));
    let costly = earns * 10 > squad.wage(w, ability) * 14;
    if costly && !dear {
        return None;
    }
    // too dear to buy, or not for sale: he could still come on loan
    if let (Mode::Window, Some(contract)) = (mode, contract)
        && (cost == 100 || costly || just_arrived(w, contract, today))
    {
        if !dear && !can_be_lent(w, contract, today) {
            return None;
        }
        // no one pays for a loan
        if dear {
            cost = 0;
        }
    }
    let age = p.birth.age_on(today);
    let value = if price > 0 {
        60 + (seen.potential - ability) / 4 - 3 * (age - 26).max(0)
    } else {
        60 - 3 * (READY.0 - age).max(age - READY.1).max(0)
    };
    // the price already tells what a player without a club saves
    let timing = end.map_or(FREE_NOW, |end| {
        50 - (end.days() - today.days()).min(1_825) * 50 / 1_825
    });
    Some(Interest {
        need: (need.urgency / 2 + (25 + 2 * (ability - middle)).clamp(0, 50)) as i16,
        value: value.clamp(0, 100) as i16,
        finances: (100 - cost.max(wage)) as i16,
        timing: timing as i16,
    })
}

/// What every club knows on a day.
struct Known<'a> {
    players: &'a Scouting,
    /// Those without a club.
    free: Scouting,
    /// Under the nation of their club.
    offered: Scouting,
    /// Those their club can no longer pay, sorted.
    dear: Vec<PersonId>,
    refused: Refused,
}

/// A club looks at its squad, picks the place it most needs to fill, looks at a handful of
/// players and talks to the best.
fn think(w: &World, known: &Known, club: ClubId, mode: Mode) -> Thought {
    let (rules, today) = (&w.rules.market, w.meta.today);
    let mut out = Thought::default();
    let nation = w.nation_of_team(w.senior_team(club));
    let start = match mode {
        Mode::Window | Mode::Free | Mode::Short => today.add_days(1),
        Mode::Ahead => contract_end(w, nation, today, 1).add_days(1),
    };
    if mode != Mode::Short && embargoed(w, club, today) {
        return out;
    }
    let squad = Squad::new(w, club, start);
    let keeper = !squad.at(Position::Goalkeeper).is_empty();
    if squad.room(w) < LEAST_WAGE || squad.members.len() >= usize::from(rules.squad[1]) {
        return out;
    }
    let key = (today.days() as u64) << 20 | u64::from(club.0) | (mode as u64) << 40;
    let mut rng = Rng::substream(w.meta.seed, Stream::Market, key);
    // a place that no one can fill must not hide the others
    let need = (squad.needs(w).into_iter())
        .filter(|n| mode == Mode::Window || n.urgency >= PRESSING)
        .filter(|n| mode != Mode::Short || keeper || n.position == Position::Goalkeeper)
        .map(|n| (n.urgency + rng.below(25) as i32, n))
        .max_by_key(|(urgency, n)| (*urgency, Reverse(n.position as usize)));
    let Some((_, need)) = need else {
        return out;
    };
    let half = usize::from(rules.candidates) / 2;
    let mut found = Vec::with_capacity(2 * half);
    let place = need.position;
    let scouts = known.players;
    scouts.sample(&mut rng, (nation, place), need.range, half, &mut found);
    if mode == Mode::Short {
        // or anyone weaker
        scouts.sample(
            &mut rng,
            (nation, place),
            (0, need.range.0 - 1),
            half,
            &mut found,
        );
    }
    // he may be better than those the club looks for: it has only his wage to pay
    let any = (need.range.0, i32::from(u8::MAX));
    (known.free).sample(&mut rng, (nation, place), any, half, &mut found);
    for _ in 0..ABROAD {
        let other = NationId(rng.below(w.nations.len() as u32));
        let count = half / ABROAD;
        scouts.sample(&mut rng, (other, place), need.range, count, &mut found);
        (known.free).sample(&mut rng, (other, place), any, count, &mut found);
        // a player on offer can be better than those the club could pay
        let better = (need.range.0, need.range.1 + 15);
        let lender = if rng.below(4) > 0 { nation } else { other };
        (known.offered).sample(&mut rng, (lender, place), better, LENT, &mut found);
    }
    found.sort_unstable();
    found.dedup();
    let judge = Judge::before_an_offer(w, club);
    let mut rated: Vec<(PersonId, Interest)> = (found.into_iter())
        .filter(|p| known.refused.binary_search(&(club, *p)).is_err())
        .filter_map(|p| {
            let dear = known.dear.binary_search(&p).is_ok();
            let interest = weigh(w, &judge, &squad, &need, p, dear, (mode, start))?;
            Some((p, interest))
        })
        .collect();
    rated.sort_by_key(|(p, interest)| (Reverse(interest.total()), *p));
    for (person, interest) in rated.into_iter().take(usize::from(rules.talks)) {
        match negotiate(
            w,
            &judge,
            &squad,
            &need,
            person,
            interest,
            (mode, start),
            &mut rng,
        ) {
            Ok(deal) => out.deals.push(deal),
            Err(end) => out.talks.push(Talk {
                on: today,
                club,
                person,
                end,
            }),
        }
    }
    out
}

/// The clubs think, then strike their deals: at most one each. A player wanted by several clubs
/// takes the offer he likes best; the others turn to their next choice.
fn hold(sim: &mut Simulation, clubs: &[(ClubId, Mode)]) {
    if clubs.is_empty() {
        return;
    }
    let scouts = (sim.scouts.take()).unwrap_or_else(|| Scouting::new(&sim.world));
    let w = &sim.world;
    let window = clubs.iter().any(|(_, mode)| *mode == Mode::Window);
    let lenders = if window { w.clubs.len() } else { 0 };
    let tomorrow = w.meta.today.add_days(1);
    let offered = in_parallel(
        sim.threads,
        lenders,
        || (),
        |(), i| offered(w, ClubId::from_index(i), tomorrow),
    )
    .concat();
    let mut dear: Vec<PersonId> = (offered.iter().filter(|o| o.dear))
        .map(|o| o.person)
        .collect();
    dear.sort_unstable();
    let known = Known {
        players: &scouts,
        free: scouts.free(w, sim.threads, tomorrow),
        offered: Scouting::of(w, offered.iter().map(|o| (o.nation, o.person))),
        dear,
        refused: refused(w),
    };
    let thoughts = in_parallel(
        sim.threads,
        clubs.len(),
        || (),
        |(), i| think(w, &known, clubs[i].0, clubs[i].1),
    );
    sim.scouts = Some(scouts);
    let mut plans = Vec::with_capacity(thoughts.len());
    for t in thoughts {
        sim.world.talks.extend(t.talks);
        plans.push(t.deals.into_iter().peekable());
    }
    loop {
        let mut offers: Vec<(PersonId, Reverse<i16>, ClubId, usize)> = (plans.iter_mut())
            .enumerate()
            .filter_map(|(i, plan)| {
                let d = plan.peek()?;
                Some((d.person, Reverse(d.marks.total()), d.club, i))
            })
            .collect();
        if offers.is_empty() {
            return;
        }
        offers.sort_unstable();
        let mut taken = None;
        for (person, _, club, plan) in offers {
            let deal = plans[plan].next().expect("an offer");
            if taken == Some(person) {
                sim.world.talks.push(Talk {
                    on: sim.world.meta.today,
                    club,
                    person,
                    end: TalkEnd::ChoseAnother,
                });
            } else if stands(&sim.world, &deal) {
                if !human::leaves_to_him(&mut sim.world, &deal) {
                    conclude(sim, &deal);
                }
                taken = Some(person);
                plans[plan] = Vec::new().into_iter().peekable();
            }
        }
    }
}

/// The nation of each club whose season has started.
fn nations(w: &World) -> Vec<Option<NationId>> {
    let started: Vec<bool> = (0..w.nations.len())
        .map(|n| {
            let season = w.season_at(NationId::from_index(n), w.meta.today);
            season.is_some_and(|s| !w.seasons[s.index()].synthetic)
        })
        .collect();
    (0..w.clubs.len())
        .map(|c| w.nation_of_team(w.senior_team(ClubId::from_index(c))))
        .map(|n| started[n.index()].then_some(n))
        .collect()
}

/// Clubs that cannot fill a match sheet sign players without a club, whatever the date and even
/// when they may sign no one else.
fn fill(sim: &mut Simulation) {
    let w = &sim.world;
    let tomorrow = w.meta.today.add_days(1);
    let settled = |n: NationId| tomorrow.days() - season_start(w, n, tomorrow).days();
    let started = nations(w);
    let lacking = |w: &World, c: ClubId| Squad::new(w, c, tomorrow).lacks_players();
    let short = in_parallel(
        sim.threads,
        started.len(),
        || (),
        |(), c| {
            started[c].is_some_and(|n| settled(n) >= REBUILDING)
                && lacking(w, ClubId::from_index(c))
        },
    );
    let mut clubs: Vec<(ClubId, Mode)> = (short.into_iter().enumerate())
        .filter(|(_, short)| *short)
        .map(|(c, _)| (ClubId::from_index(c), Mode::Short))
        .collect();
    if clubs.is_empty() {
        return;
    }
    // they look among these players only: most of the others are under contract
    let free = (0..w.persons.len())
        .map(PersonId::from_index)
        .filter(|p| w.persons[p.index()].is_player() && w.owner_contract(*p, tomorrow).is_none());
    let free = Scouting::of(w, free.map(|p| (w.persons[p.index()].nation, p)));
    let all = sim.scouts.replace(free);
    // one deal at a time; those who turned them down are not asked again
    for _ in 0..2 * MATCH_SQUAD {
        hold(sim, &clubs);
        clubs.retain(|(c, _)| lacking(&sim.world, *c));
    }
    sim.scouts = all;
}

/// A day of the market, once the matches are played.
pub(crate) fn day(sim: &mut Simulation) {
    let w = &mut sim.world;
    let today = w.meta.today;
    let forgotten = today.add_days(-i32::from(w.rules.market.memory));
    let old = w.talks.partition_point(|t| t.on < forgotten);
    w.talks.drain(..old);
    human::expire(w);
    let every = i32::from(w.rules.market.every);
    if today.days().rem_euclid(every) == 0 || today == month_end(today) {
        fill(sim);
    }
    let w = &sim.world;
    let open: Vec<Option<(Date, Date)>> = (0..w.nations.len())
        .map(|n| transfer_window(w, NationId::from_index(n), today))
        .collect();
    if open.iter().all(Option::is_none) {
        return;
    }
    let nations = nations(w);
    let clubs: Vec<(ClubId, Mode)> = (nations.iter().enumerate())
        .filter(|(c, n)| {
            n.is_some_and(|n| open[n.index()].is_some())
                && (*c as i32 + today.days()).rem_euclid(every) == 0
                && w.recruiter(ClubId::from_index(*c)).is_none()
        })
        .map(|(c, _)| (ClubId::from_index(c), Mode::Window))
        .collect();
    hold(sim, &clubs);
    for (c, nation) in nations.into_iter().enumerate() {
        if nation.is_some_and(|n| open[n.index()].is_some_and(|(_, close)| close == today)) {
            trim(sim, ClubId::from_index(c));
        }
    }
}

/// The last day of a window: a club breaks the contracts of the players it cannot register, the
/// weakest first.
fn trim(sim: &mut Simulation, club: ClubId) {
    let tomorrow = sim.world.meta.today.add_days(1);
    loop {
        let squad = Squad::new(&sim.world, club, tomorrow);
        let limits = profile(&sim.world, squad.nation).registration();
        let over = |f: fn(&Member) -> bool, most: u8| {
            let count = squad.members.iter().filter(|m| f(m)).count();
            (count > usize::from(most)).then_some(f)
        };
        let Some(among) =
            over(|m| m.foreign, limits.foreigners).or_else(|| over(|m| m.registered, limits.squad))
        else {
            return;
        };
        let weakest = (squad.members.iter())
            .filter(|m| among(m) && !m.borrowed)
            .min_by_key(|m| (squad.status(m.person), m.ability, m.person));
        let Some(m) = weakest else { return };
        release_player(sim, m.contract);
    }
}

/// Once a month, after the wages: contracts are renewed, clubs short of players look for free
/// ones, and all of them for those who will be free next season.
pub(crate) fn month(sim: &mut Simulation) {
    let today = sim.world.meta.today;
    renew::renewals(sim, &nations(&sim.world));
    let w = &sim.world;
    let mut clubs = Vec::new();
    for (c, nation) in nations(w).into_iter().enumerate() {
        let (Some(nation), club) = (nation, ClubId::from_index(c)) else {
            continue;
        };
        if w.recruiter(club).is_some() || !trades(w, nation, today) {
            continue;
        }
        if transfer_window(w, nation, today).is_none() {
            clubs.push((club, Mode::Free));
        }
        let left = contract_end(w, nation, today, 1).days() - today.days();
        let turn = (c as i32 + today.days() / 30).rem_euclid(FORESIGHT) == 0;
        if turn && (2..AHEAD).contains(&left) {
            clubs.push((club, Mode::Ahead));
        }
    }
    // a club strikes one deal at a time: those of a kind go together
    clubs.sort_unstable_by_key(|(club, mode)| (*mode, *club));
    let ahead = clubs.partition_point(|(_, mode)| *mode < Mode::Ahead);
    hold(sim, &clubs[..ahead]);
    hold(sim, &clubs[ahead..]);
}

/// Wages of a senior squad change with the division, as contracts provide.
pub(crate) fn change_wages(sim: &mut Simulation, club: ClubId, by: i64) {
    let w = &mut sim.world;
    let tomorrow = w.meta.today.add_days(1);
    for id in w.contracts_of_team(w.senior_team(club)).to_vec() {
        let c = &w.contracts[id.index()];
        let runs = c.end >= tomorrow && c.kind == ContractKind::Permanent;
        if !runs || !w.persons[c.person.index()].is_player() {
            continue;
        }
        let wage = share(i64::from(c.weekly_wage), 1_000 + by).max(LEAST_WAGE) as u32;
        let loan = w.loan_of(c.person, tomorrow);
        w.contracts[id.index()].weekly_wage = wage;
        if let Some(loan) = loan {
            // the borrower never pays more than the wage
            let part = &mut w.contracts[loan.index()].weekly_wage;
            *part = (*part).min(wage);
        }
    }
}

#[cfg(test)]
mod tests;
