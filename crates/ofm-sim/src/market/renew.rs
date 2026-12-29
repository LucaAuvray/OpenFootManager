//! Contracts in their last year: the club offers another one to the players it wants to keep.

use std::cmp::Reverse;

use ofm_core::{Date, Rng, Stream};
use ofm_world::{
    ClubId, ContractId, ContractKind, NationId, PersonId, Talk, TalkEnd, World, share,
};

use super::deal::LEAST_WAGE;
use super::player::{Offer, answer, seasons_offered};
use super::squad::{Squad, Status};
use super::{Refused, contract_end, cut, refused};
use crate::development::outlook;
use crate::{Simulation, in_parallel};

/// Wage offered over what the club pays at this level, round after round.
const ROUNDS: [i64; 3] = [950, 1_050, 1_200];
/// How far under the level of its squad, in tenths, a club still keeps a starter, and a player of
/// its bench.
const SLACK: (i32, i32) = (30, 5);
/// Age from which it keeps only its starters, and age of a promising player.
const AGES: (i32, i32) = (34, 22);
/// Longest contract, from the day it is signed: in years, for a minor then for an adult.
const LONGEST: [i32; 2] = [3, 5];
/// What a club keeps for newcomers: places on its bench, and thousandths of its wages.
const KEPT: (usize, i64) = (3, 80);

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
                w.persons[w.contracts[id.index()].person.index()].ability(),
                id,
            )
        })
        .collect();
    if ending.is_empty() {
        return (renewals, talks);
    }
    ending.sort_unstable_by_key(|&(ability, id)| (Reverse(ability), id));
    // those already sure to be there next season
    let mut squad = Squad::new(w, club, next);
    let (level, full) = (squad.level(), w.rules.market.full_squad());
    let last_months = season_end.days() - today.days() < 100;
    for (ability, id) in ending {
        let c = &w.contracts[id.index()];
        let person = c.person;
        let key = 1 << 46 | (today.days() as u64) << 26 | u64::from(person.0);
        let mut rng = Rng::substream(w.meta.seed, Stream::Market, key);
        // not every case is looked at every month, until time runs short
        if (!last_months && rng.below(3) > 0) || refused.binary_search(&(club, person)).is_ok() {
            continue;
        }
        let p = &w.persons[person.index()];
        let place = squad.place(w, p.best_position(), ability, person);
        let age = p.birth.age_on(next);
        let kept = match place {
            Status::Key => ability >= squad.target - SLACK.0,
            Status::Rotation => ability >= squad.target - SLACK.1 && age < AGES.0,
            Status::Surplus => false,
        };
        let kept = kept || (age <= AGES.1 && outlook(w, person, today) >= squad.target);
        let places = if place == Status::Key {
            full
        } else {
            full - KEPT.0
        };
        if !kept || squad.members.len() >= places {
            continue;
        }
        let latest = latest_end(w, person);
        let longest = seasons_offered(w, person, next).min(squad.longest(w));
        let most = (1..=longest).rfind(|&s| contract_end(w, nation, next, s) <= latest);
        let Some(most) = most else { continue };
        let seasons = (most - rng.below(2) as i32).max(1);
        let room = share(squad.budget, 1_000 - KEPT.1) - squad.bill;
        let mut last = None;
        for round in ROUNDS {
            let wage = share(squad.wage(w, ability), round)
                .min(room)
                .max(LEAST_WAGE);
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
                squad.add(w, person, id, wage, next);
                last = None;
                break;
            }
        }
        talks.extend(last.map(|marks| Talk {
            on: today,
            club,
            person,
            end: TalkEnd::Declined(marks),
        }));
    }
    (renewals, talks)
}
