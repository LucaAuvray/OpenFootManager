//! Contracts in their last year: the club offers another one to the players it wants to keep.

use std::cmp::Reverse;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::ELEVEN;
use ofm_world::{
    ClubId, ContractId, ContractKind, NationId, PersonId, Talk, TalkEnd, World, share,
};

use super::deal::LEAST_WAGE;
use super::player::{HOPE, Offer, answer, length, seasons_offered};
use super::squad::{Squad, Status};
use super::{AHEAD, Refused, contract_end, cut, refused};
use crate::development::outlook;
use crate::{Simulation, in_parallel};

/// Wage offered over what the club pays at this level, round after round.
const ROUNDS: [i64; 3] = [950, 1_050, 1_200];
/// How far under the usual level of its squad, in tenths, a club still keeps a player of its bench.
const SLACK: i32 = 5;
/// Players it keeps whatever they are worth: its best ones.
const BEST: usize = 5;
/// Age from which it keeps only its starters.
const OLD: i32 = 34;
/// Longest contract, from the day it is signed: in years, for a minor then for an adult.
const LONGEST: [i32; 2] = [3, 5];

struct Renewal {
    contract: ContractId,
    end: Date,
    wage: i64,
}

/// The renewals of every club whose season has started, in place: the wage changes the day after
/// a payday.
pub(super) fn renewals(sim: &mut Simulation, nations: &[Option<NationId>]) {
    let w = &sim.world;
    let refused = refused(w);
    let results = in_parallel(
        sim.threads,
        nations.len(),
        || (),
        |(), i| match nations[i] {
            Some(nation) if w.recruiter(ClubId::from_index(i)).is_none() => {
                consider(w, ClubId::from_index(i), nation, &refused)
            }
            _ => (Vec::new(), Vec::new()),
        },
    );
    for (renewals, talks) in results {
        for r in renewals {
            cut(sim, r.contract, r.end);
            sim.world.contracts[r.contract.index()].weekly_wage = r.wage as u32;
        }
        sim.world.talks.extend(talks);
    }
}

fn years_later(day: Date, years: i32) -> Date {
    let (y, m, d) = day.ymd();
    (Date::from_ymd(y + years, m, d))
        .or_else(|| Date::from_ymd(y + years, m, 28))
        .expect("a day in range")
}

/// The last day a contract signed today may end on.
pub(super) fn latest_end(w: &World, person: PersonId) -> Date {
    let age = w.persons[person.index()].birth.age_on(w.meta.today);
    years_later(w.meta.today, LONGEST[usize::from(age >= 18)])
}

fn consider(
    w: &World,
    club: ClubId,
    nation: NationId,
    refused: &Refused,
) -> (Vec<Renewal>, Vec<Talk>) {
    let today = w.meta.today;
    let (mut renewals, mut talks) = (Vec::new(), Vec::new());
    let season_end = contract_end(w, nation, today, 1);
    let next = season_end.add_days(1);
    let mut ending: Vec<(i32, ContractId)> = (w.contracts_of_team(w.senior_team(club)).iter())
        .filter(|id| {
            let c = &w.contracts[id.index()];
            c.start <= today
                && (today..=season_end).contains(&c.end)
                && c.kind == ContractKind::Permanent
                && w.persons[c.person.index()].is_player()
                && w.next_contract(c.person, today).is_none()
        })
        .map(|&id| {
            (
                w.persons[w.contracts[id.index()].person.index()].ability(&w.rules),
                id,
            )
        })
        .collect();
    if ending.is_empty() {
        return (renewals, talks);
    }
    ending.sort_unstable_by_key(|&(ability, id)| (Reverse(ability), id));
    // what is left of the wages of this season: a new contract is paid from tomorrow
    let now = Squad::new(w, club, today.add_days(1));
    let mut spare = now.budget - now.bill;
    // those already sure to be there next season
    let mut squad = Squad::new(w, club, next);
    let rules = &w.rules.market;
    let (level, places) = (
        squad.level(),
        rules.full_squad() - usize::from(rules.newcomers),
    );
    let usual = level.min(squad.target);
    let left = season_end.days() - today.days();
    let last_months = left < 100;
    for (ability, id) in ending {
        let c = &w.contracts[id.index()];
        let person = c.person;
        let key = 1 << 46 | (today.days() as u64) << 26 | u64::from(person.0);
        let mut rng = Rng::substream(w.meta.seed, Stream::Market, key);
        let p = &w.persons[person.index()];
        let place = squad.place(w, person, ability);
        let age = p.birth.age_on(next);
        // a starter it could replace with better leaves; the richest could pay for better players than there are
        let kept = match place {
            Status::Key => ability >= usual + i32::from(rules.spread),
            Status::Rotation => ability >= usual - SLACK && age < OLD,
            Status::Surplus => false,
        };
        let promising = age <= HOPE && outlook(w, person, today) >= usual;
        let better = squad.members.iter().filter(|m| m.ability > ability);
        let best = better.count() < BEST;
        // it cannot sign a whole team in a few days
        let team = squad.members.len() < ELEVEN;
        // it lets none of these go for want of a place; the others leave theirs to newcomers
        let first = promising || best || place == Status::Key;
        if !(kept || promising || best || team) || (!first && squad.members.len() >= places) {
            continue;
        }
        if squad.outgrown(w, person, next) {
            continue;
        }
        let latest = latest_end(w, person);
        let longest = seasons_offered(w, person, next).min(squad.longest(w, person, next));
        let most = (1..=longest).rfind(|&s| contract_end(w, nation, next, s) <= latest);
        let Some(most) = most else { continue };
        let seasons = length(most, first, &mut rng);
        let (room, wanted) = (squad.offer(w), squad.wage(w, ability));
        // until he answers, his place and his wage are not for those who count less
        squad.add(w, person, id, wanted, next);
        // not every case is looked at every month, until time runs short
        if (!last_months && rng.below(3) > 0) || refused.binary_search(&(club, person)).is_ok() {
            continue;
        }
        // a raise it cannot pay yet waits for the day the others may talk to him
        let paid = i64::from(c.weekly_wage);
        if left >= AHEAD && wanted - paid > spare.max(0) {
            continue;
        }
        let mut last = None;
        for round in ROUNDS {
            let wage = share(wanted, round).min(room).max(LEAST_WAGE);
            let offer = Offer {
                club,
                wage: Some(wage),
                place,
            };
            let marks = answer(w, person, Some((club, place)), offer, level, today);
            last = Some(marks);
            if marks.total() >= 0 {
                renewals.push(Renewal {
                    contract: id,
                    end: contract_end(w, nation, next, seasons),
                    wage,
                });
                squad.bill += wage - wanted;
                spare -= wage - paid;
                last = None;
                break;
            }
        }
        if let Some(marks) = last {
            talks.push(Talk {
                on: today,
                club,
                person,
                end: TalkEnd::Declined(marks),
            });
        }
    }
    (renewals, talks)
}
