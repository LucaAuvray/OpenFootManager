//! Coaches come and go: how one leaves, who replaces him and why, who stops and who starts.

use std::cmp::Reverse;

use ofm_core::{Date, Rng};
use ofm_world::generate::add_staff;
use ofm_world::{
    Appointment, ClubId, Contract, ContractId, ContractKind, Departure, Exit, Job, Line, NationId,
    PersonId, Role, World, share,
};

use super::board;
use super::mood::Group;
use super::talks::{Draw, draws, join, turn_page};
use crate::market::{LEAST_WAGE, contract_end, cut, drop_bids, sign};
use crate::{Due, Simulation};

/// Longest severance, and price of a coach under contract elsewhere, in weeks of his wage.
const SEVERANCE: i64 = 52;
const COMPENSATION: i64 = 40;
/// Points of reputation a coach may step down when he looks for a club, and more each month without
/// one; those that make a larger club worth leaving for.
const STEP_DOWN: i32 = 900;
const PER_MONTH: i32 = 90;
const STEP_UP: i32 = 700;
/// Days of a season too few for a contract.
const SHORT: i32 = 60;
/// Matches a coach stays before he listens to another club.
const SETTLED: u8 = 12;
/// Wage of a coach, in thousandths of that of a player of his squad.
const WAGE: (i32, i32) = (80, 400);
/// Age at which the other members of a staff stop, and ages of those who replace them.
const STAFF_STOPS: i32 = 65;
const STAFF_AGES: (i32, i32) = (30, 50);
/// Skill of a beginner.
const BEGINNER: (i32, i32) = (5, 14);
const FAME_PER_LEVEL: i32 = 430;
/// Persons looked at to find two names of a nation.
const NAMES_TRIED: usize = 4_000;

/// The head coaches of the world, with a club or without, by nationality then by id.
pub(crate) type Coaches = Vec<Vec<PersonId>>;

fn list(w: &World) -> Coaches {
    let mut all = vec![Vec::new(); w.nations.len()];
    // shortcut: reads every person, once after each loading
    for (i, p) in w.persons.iter().enumerate() {
        if p.role == Role::Staff(Job::HeadCoach) {
            all[p.nation.index()].push(PersonId::from_index(i));
        }
    }
    all
}

/// The age at which a coach stops: his own, all his career.
fn stop_age(w: &World, person: PersonId) -> i32 {
    let [from, to] = w.rules.life.coaches.stop.map(i32::from);
    draws(w, Draw::Career, person.0, Date::default()).range(from, to)
}

/// The day a club that has lost its coach on `left` has another one.
fn hire_day(w: &World, club: ClubId, left: Date) -> Date {
    let [least, most] = w.rules.life.coaches.search.map(i32::from);
    left.add_days(draws(w, Draw::Search, club.0, left).range(least, most))
}

/// The clubs looking for a coach, and when they find one: for the agenda.
pub(crate) fn searches(w: &World) -> Vec<(Date, Due)> {
    let today = w.meta.today;
    let mut seen = vec![false; w.clubs.len()];
    let mut out = Vec::new();
    for d in w.departures.iter().rev() {
        let first = !std::mem::replace(&mut seen[d.club.index()], true);
        if first && w.head_coach(d.club, today).is_none() {
            out.push((hire_day(w, d.club, d.on).max(today), Due::Hire(d.club)));
        }
    }
    out
}

/// The coach of a club leaves today. The club pays what it owes him, looks for another, and the
/// players turn the page.
pub(crate) fn leave(sim: &mut Simulation, club: ClubId, exit: Exit) {
    let today = sim.world.meta.today;
    let Some((person, contract)) = sim.world.head_coach(club, today) else {
        return;
    };
    let marks = board::view(&sim.world, club).marks;
    let w = &mut sim.world;
    if matches!(exit, Exit::Sacked | Exit::Expired) {
        let c = &w.contracts[contract.index()];
        let weeks = i64::from(c.end.days() - today.days()) / 7;
        let owed = i64::from(c.weekly_wage) * weeks.min(SEVERANCE);
        w.book(club, Line::Severance, -owed);
    }
    if exit == Exit::Sacked {
        let kept = 1_000 - i64::from(w.rules.life.coaches.sacked);
        let p = &mut w.persons[person.index()];
        p.reputation = share(p.reputation.into(), kept).max(1) as u16;
    }
    if w.contracts[contract.index()].end > today {
        cut(sim, contract, today);
    }
    let w = &mut sim.world;
    turn_page(w, club, person);
    if let Some(m) = w.managers.iter().position(|m| m.person == person) {
        drop_bids(w, m);
        w.managers[m].leave_club();
    }
    let seat = &mut w.seats[club.index()];
    seat.notice = None;
    (seat.credit, seat.matches, seat.form) = (0, 0, seat.form / 3);
    w.departures.push(Departure {
        on: today,
        club,
        person,
        exit,
        marks,
        next: None,
    });
    sim.agenda.push(hire_day(w, club, today), Due::Hire(club));
}

/// The contract of a coach is about to end: his board gives him another, or not.
fn renew(sim: &mut Simulation, club: ClubId, person: PersonId, id: ContractId) {
    let w = &sim.world;
    if board::view(w, club).confidence < w.rules.life.board.renew {
        leave(sim, club, Exit::Expired);
        return;
    }
    let end = w.contracts[id.index()].end;
    let next = term(w, club, person, end.add_days(1));
    cut(sim, id, next);
}

/// The last day of the contract of a coach who was not told anything before: he arrived late.
pub(crate) fn contract_ends(sim: &mut Simulation, id: ContractId) {
    let w = &sim.world;
    let (club, person) = (w.club_of(id), w.contracts[id.index()].person);
    let today = w.meta.today;
    let gone = (w.departures.iter().rev())
        .take_while(|d| d.on == today)
        .any(|d| d.person == person);
    if !gone {
        renew(sim, club, person, id);
    }
}

/// The last day of a contract offered to a coach. At the end of a season, only the next one counts.
fn term(w: &World, club: ClubId, person: PersonId, start: Date) -> Date {
    let [least, most] = w.rules.life.coaches.seasons.map(i32::from);
    let seasons = draws(w, Draw::Career, person.0, start).range(least, most);
    let from = start.add_days(SHORT);
    contract_end(w, w.nation_of_team(w.senior_team(club)), from, seasons)
}

/// What a club thinks of a coach, or `None` if he would not come.
fn weigh(w: &World, club: ClubId, person: PersonId, rng: &mut Rng) -> Option<Appointment> {
    let (rules, today) = (&w.rules.life.coaches, w.meta.today);
    let p = &w.persons[person.index()];
    let luck = rng.below(100);
    let left_us = |d: &Departure| {
        let tired = d.exit == Exit::Sacked && today.days() - d.on.days() < rules.rest.into();
        d.person == person && (d.club == club || tired)
    };
    if w.managers.iter().any(|m| m.person == person)
        || p.birth.age_on(today) + 1 >= stop_age(w, person)
        || w.departures.iter().any(left_us)
    {
        return None;
    }
    let fame = |c: ClubId| i32::from(w.clubs[c.index()].reputation);
    let (own, wanted) = (i32::from(p.reputation), fame(club));
    let last = w.contracts_of_person(person).last();
    let employer = last.filter(|c| w.contracts[c.index()].end >= today);
    let free = match employer {
        Some(&c) => {
            let other = w.club_of(c);
            let seat = w.seat(other);
            let tempted = fame(other) + STEP_UP <= wanted
                && seat.matches >= SETTLED
                && seat.form >= 0
                && luck < rules.poach.into();
            if !tempted {
                return None;
            }
            0
        }
        None => {
            let months = last.map_or(12, |c| {
                (today.days() - w.contracts[c.index()].end.days()) / 30
            });
            if own > wanted + STEP_DOWN + PER_MONTH * months.min(24) {
                return None;
            }
            6
        }
    };
    let nation = w.nation_of_team(w.senior_team(club));
    Some(Appointment {
        on: today,
        person,
        skill: p.skill as i8 * 4,
        fame: ((own - wanted) / 150).clamp(-20, 10) as i8,
        home: if p.nation == nation { 8 } else { 0 },
        free,
        talk: rng.below(13) as i8,
    })
}

/// A club without a coach takes the best of those it can have.
pub(crate) fn hire(sim: &mut Simulation, club: ClubId) {
    let today = sim.world.meta.today;
    let tomorrow = today.add_days(1);
    if sim.world.head_coach(club, tomorrow).is_some() {
        return; // someone took charge meanwhile
    }
    let coaches = (sim.coaches.take()).unwrap_or_else(|| list(&sim.world));
    let w = &sim.world;
    let nation = w.nation_of_team(w.senior_team(club));
    let mut rng = draws(w, Draw::Choice, club.0, today);
    let [home, abroad] = w.rules.life.coaches.candidates.map(usize::from);
    let mut seen: Vec<PersonId> = Vec::with_capacity(home + abroad);
    for i in 0..home + abroad {
        let from = if i < home {
            nation.index()
        } else {
            rng.below(coaches.len() as u32) as usize
        };
        if !coaches[from].is_empty() {
            seen.push(*rng.pick(&coaches[from]));
        }
    }
    seen.sort_unstable();
    seen.dedup();
    let choice = (seen.into_iter())
        .filter_map(|p| weigh(w, club, p, &mut rng))
        .max_by_key(|a| (a.total(), Reverse(a.person)));
    sim.coaches = Some(coaches);
    let choice = choice.unwrap_or_else(|| {
        let person = beginner(sim, nation, club);
        let p = &sim.world.persons[person.index()];
        Appointment {
            on: today,
            person,
            skill: p.skill as i8 * 4,
            fame: 0,
            home: 8,
            free: 6,
            talk: 0,
        }
    });
    let w = &mut sim.world;
    let employer = (w.contracts_of_person(choice.person).last().copied())
        .filter(|c| w.contracts[c.index()].end >= today);
    if let Some(contract) = employer {
        let other = w.club_of(contract);
        let price = i64::from(w.contracts[contract.index()].weekly_wage) * COMPENSATION;
        w.book(club, Line::Severance, -price);
        w.book(other, Line::Severance, price);
        leave(sim, other, Exit::Poached);
    }
    take_over(sim, club, choice.person);
    let mut past = sim.world.departures.iter_mut().rev();
    if let Some(d) = past.find(|d| d.club == club) {
        d.next = Some(choice);
    }
}

/// A coach signs with a club for tomorrow.
pub(crate) fn take_over(sim: &mut Simulation, club: ClubId, person: PersonId) {
    let w = &sim.world;
    let start = w.meta.today.add_days(1);
    let target = Group::new(w, club, w.meta.today).squad.target;
    let part = draws(w, Draw::Career, person.0, w.meta.today).range(WAGE.0, WAGE.1);
    let wage = share(w.rules.market.wage.at(target.into()), part).max(LEAST_WAGE);
    let contract = Contract {
        person,
        team: w.senior_team(club),
        start,
        end: term(w, club, person, start),
        weekly_wage: wage as u32,
        kind: ContractKind::Permanent,
        fee: 0,
    };
    sign(sim, contract);
}

/// Two persons of a nation, for a name.
fn namesakes(w: &World, nation: NationId, rng: &mut Rng) -> [PersonId; 2] {
    let mut find = || {
        let mut any = || PersonId(rng.below(w.persons.len() as u32));
        let mut found = any();
        for _ in 0..NAMES_TRIED {
            if w.persons[found.index()].nation == nation {
                break;
            }
            found = any();
        }
        found
    };
    [find(), find()]
}

/// Someone starts coaching: most often a former player of `club`.
fn beginner(sim: &mut Simulation, nation: NationId, club: ClubId) -> PersonId {
    let w = &mut sim.world;
    let (rules, today) = (w.rules.life.coaches, w.meta.today);
    let [young, old] = rules.beginners.map(i32::from);
    let mut rng = draws(w, Draw::Beginner, w.persons.len() as u32, today);
    let skill = rng.range(BEGINNER.0, BEGINNER.1);
    let former: Vec<PersonId> = (w.contracts_of_team(w.senior_team(club)).iter())
        .map(|c| w.contracts[c.index()].person)
        .filter(|p| {
            let p = &w.persons[p.index()];
            p.role == Role::Retired && (young..=old).contains(&p.birth.age_on(today))
        })
        .collect();
    let person = if !former.is_empty() && rng.below(100) < rules.former.into() {
        let person = *rng.pick(&former);
        join(w, person); // what he had against his last coach is behind him
        let p = &mut w.persons[person.index()];
        (p.role, p.skill) = (Role::Staff(Job::HeadCoach), skill as u8);
        person
    } else {
        let names = namesakes(w, nation, &mut rng);
        let fame = skill * FAME_PER_LEVEL;
        let role = (Job::HeadCoach, skill as u8, fame as u16);
        add_staff(w, &mut rng, names, nation, role, (young, old), today)
    };
    if let Some(all) = &mut sim.coaches {
        let of = &mut all[sim.world.persons[person.index()].nation.index()];
        let at = of.partition_point(|p| *p < person);
        of.insert(at, person);
    }
    person
}

/// A coach stops, and someone else starts.
fn stop(sim: &mut Simulation, person: PersonId, club: ClubId) {
    let nation = sim.world.persons[person.index()].nation;
    sim.world.retire(person);
    if let Some(all) = &mut sim.coaches {
        all[nation.index()].retain(|p| *p != person);
    }
    beginner(sim, nation, club);
}

/// The matches of a nation are over, and its season ends on `end`: the oldest coaches stop, the
/// boards that no longer believe in theirs part with him or let his contract run out, and the staff
/// who retire are replaced.
pub(crate) fn season_over(sim: &mut Simulation, clubs: &[ClubId], end: Date) {
    let today = sim.world.meta.today;
    let tomorrow = today.add_days(1);
    for &club in clubs {
        let w = &sim.world;
        // a club still playing abroad keeps its coach
        let playing = (w.fixtures_of_team(w.senior_team(club)).iter())
            .map(|f| &w.fixtures[f.index()])
            .any(|f| f.score.is_none() && f.date <= end);
        if let Some((coach, contract)) = w.head_coach(club, tomorrow).filter(|_| !playing) {
            let human = w.managers.iter().any(|m| m.person == coach);
            let old = w.persons[coach.index()].birth.age_on(end) >= stop_age(w, coach);
            if old && !human {
                leave(sim, club, Exit::Retired);
                stop(sim, coach, club);
            } else if w.contracts[contract.index()].end <= end {
                renew(sim, club, coach, contract);
            } else {
                let rules = &w.rules.life.board;
                let settled = w.seat(club).matches >= rules.grace;
                if settled && board::view(w, club).confidence < rules.summer {
                    leave(sim, club, Exit::Sacked);
                }
            }
        }
        replace_staff(sim, club);
        let seat = &mut sim.world.seats[club.index()];
        (seat.form, seat.credit) = (seat.form / 2, seat.credit / 2);
        seat.fans = (i32::from(ofm_world::NEUTRAL) + (i32::from(seat.fans) - 50) / 2) as u8;
    }
}

/// The members of a staff who are too old, but the coach, make way for others.
fn replace_staff(sim: &mut Simulation, club: ClubId) {
    let w = &sim.world;
    let (today, start) = (w.meta.today, w.meta.today.add_days(1));
    let team = w.senior_team(club);
    let old: Vec<(ContractId, Job)> = (w.contracts_of_team(team).iter())
        .filter_map(|&id| {
            let c = &w.contracts[id.index()];
            let p = &w.persons[c.person.index()];
            match p.role {
                Role::Staff(job)
                    if job != Job::HeadCoach
                        && c.end >= start
                        && p.birth.age_on(today) >= STAFF_STOPS =>
                {
                    Some((id, job))
                }
                _ => None,
            }
        })
        .collect();
    for (id, job) in old {
        let w = &mut sim.world;
        let c = w.contracts[id.index()].clone();
        let nation = w.nation_of_team(team);
        let mut rng = draws(w, Draw::Beginner, c.person.0, today);
        let names = namesakes(w, nation, &mut rng);
        let before = &w.persons[c.person.index()];
        let skill = (i32::from(before.skill) + rng.range(-3, 3)).clamp(1, 20) as u8;
        let role = (job, skill, before.reputation);
        let person = add_staff(w, &mut rng, names, nation, role, STAFF_AGES, today);
        w.retire(c.person);
        cut(sim, id, today);
        let end = contract_end(&sim.world, nation, start, 3);
        sign(
            sim,
            Contract {
                person,
                start,
                end,
                ..c
            },
        );
    }
}

/// Twice a year: the coaches without a club who are too old, or have waited too long, stop.
pub(crate) fn give_up(sim: &mut Simulation) {
    let coaches = (sim.coaches.take()).unwrap_or_else(|| list(&sim.world));
    let w = &sim.world;
    let (today, idle) = (w.meta.today, i32::from(w.rules.life.coaches.idle));
    let stops = |&person: &PersonId| {
        let last = w.contracts_of_person(person).last();
        let end = last.map(|c| w.contracts[c.index()].end);
        let old = w.persons[person.index()].birth.age_on(today) >= stop_age(w, person);
        !w.managers.iter().any(|m| m.person == person)
            && match end {
                Some(end) if end >= today => false,
                Some(end) => old || today.days() - end.days() >= idle,
                None => old,
            }
    };
    let gone: Vec<PersonId> = coaches.iter().flatten().copied().filter(stops).collect();
    sim.coaches = Some(coaches);
    for person in gone {
        let w = &sim.world;
        // the one who starts comes from the last club he had, or from any other
        let club = (w.contracts_of_person(person).last())
            .map_or(ClubId(person.0 % w.clubs.len() as u32), |&c| w.club_of(c));
        stop(sim, person, club);
    }
}

#[cfg(test)]
mod tests {
    use super::super::talks::feel;
    use super::*;
    use crate::test_support::rules;
    use crate::{Intent, Refusal, Say, new_game};
    use ofm_world::{Cause, GenParams, Notice, Plan, WorldSize, from_bytes, to_bytes};

    const CLUB: ClubId = ClubId(3);

    fn season() -> Simulation {
        static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
            let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
            sim.advance_until(Date::from_ymd(2026, 9, 10).unwrap());
            sim.into_world()
        });
        Simulation::new(WORLD.clone())
    }

    fn coach(sim: &Simulation) -> Option<PersonId> {
        let w = sim.world();
        w.head_coach(CLUB, w.meta.today).map(|(p, _)| p)
    }

    #[test]
    fn a_human_decides_of_his_team_and_its_training_until_he_leaves() {
        let mut sim = season();
        let me = sim.take_charge(CLUB, ("Alex", "Martin"), None).unwrap();
        sim.advance_day();
        let up = crate::line_up(sim.world(), CLUB).unwrap();
        let mut plan = ofm_world::Plan {
            formation: up.sheet.formation,
            ..Default::default()
        };
        plan.players[..up.sheet.players().len()].copy_from_slice(
            &up.sheet
                .players()
                .iter()
                .map(|p| Some(*p))
                .collect::<Vec<_>>(),
        );
        assert_eq!(
            sim.submit(me, Intent::Line(Some(plan))),
            Ok(crate::Reaction::Noted)
        );
        let refused = |sim: &mut Simulation, change: &dyn Fn(&mut ofm_world::Plan)| {
            let mut other = plan;
            change(&mut other);
            sim.submit(me, Intent::Line(Some(other))).unwrap_err()
        };
        assert_eq!(refused(&mut sim, &|p| p.formation = 99), Refusal::BadPlan);
        assert_eq!(
            refused(&mut sim, &|p| p.players[1] = p.players[2]),
            Refusal::BadPlan
        );
        let w = sim.world();
        let theirs = crate::line_up(w, ClubId(4)).unwrap().sheet.players[2];
        let (coach, _) = w.head_coach(CLUB, w.meta.today).unwrap();
        for stranger in [theirs, coach] {
            let refusal = refused(&mut sim, &|p| p.players[2] = Some(stranger));
            assert_eq!(refusal, Refusal::NotHisPlayer);
        }
        assert_eq!(sim.world().managers[me].plan, Some(plan));

        let focus = |player, family| Intent::Focus { player, family };
        let [keeper, back] = [0, 1].map(|i| up.sheet.players[i]);
        let physical = Some(ofm_rules::Family::Physical);
        assert_eq!(
            sim.submit(me, focus(back, physical)),
            Ok(crate::Reaction::Noted)
        );
        assert_eq!(
            sim.submit(me, focus(back, physical)),
            Ok(crate::Reaction::Noted)
        );
        assert_eq!(sim.world().managers[me].focus.len(), 1);
        assert_eq!(
            sim.submit(me, focus(keeper, physical)),
            Err(Refusal::Keeper)
        );
        assert_eq!(
            sim.submit(me, focus(theirs, physical)),
            Err(Refusal::NotHisPlayer)
        );
        let weeks = [*sim
            .world()
            .rules
            .development
            .training
            .week(ofm_rules::WeekKind::Double); 5];
        assert_eq!(
            sim.submit(me, Intent::Train(Some(weeks))),
            Ok(crate::Reaction::Noted)
        );
        assert_eq!(sim.world().managers[me].regimes.len(), 1);
        assert_eq!(sim.world().validate(), Ok(()));
        assert!(from_bytes(&to_bytes(sim.world())).unwrap() == *sim.world());

        sim.submit(me, Intent::Resign).unwrap();
        let m = &sim.world().managers[me];
        assert!(m.plan.is_none() && m.regimes.is_empty() && m.focus.is_empty());
    }

    #[test]
    fn a_sacked_coach_is_paid_off_and_replaced_within_three_weeks() {
        let mut sim = season();
        let before = coach(&sim).unwrap();
        let account = |sim: &Simulation| sim.world().account(CLUB).lines[Line::Severance as usize];
        let paid = account(&sim);
        leave(&mut sim, CLUB, Exit::Sacked);
        assert!(account(&sim) < paid);
        let gone = sim.world().meta.today;
        sim.advance_day();
        assert_eq!(coach(&sim), None);
        // the coach of the academy stands in
        assert!(crate::training::staff(sim.world(), CLUB)[Job::HeadCoach as usize] > 1);
        // the search goes on after a save
        let mut reloaded = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
        while coach(&sim).is_none() {
            sim.advance_day();
            reloaded.advance_day();
        }
        assert!(sim.world() == reloaded.world());
        let days = sim.world().meta.today.days() - gone.days();
        assert!((4..=22).contains(&days), "{days} jours");
        assert_ne!(coach(&sim), Some(before));
        let w = sim.world();
        let d = (w.departures.iter()).rfind(|d| d.club == CLUB).unwrap();
        assert_eq!((d.person, d.exit), (before, Exit::Sacked));
        let next = d.next.expect("his successor");
        assert_eq!(Some(next.person), coach(&sim));
        assert!(next.total() > 0);
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn a_sacked_coach_takes_a_rest_before_another_club() {
        let mut sim = season();
        let person = coach(&sim).unwrap();
        leave(&mut sim, CLUB, Exit::Sacked);
        let today = sim.world().meta.today;
        let rest = i32::from(rules().life.coaches.rest);
        let mut hired = |days: i32| {
            sim.world.meta.today = today.add_days(days);
            let w = &sim.world;
            // the best known club he may hope for: his own reputation decides
            (0..w.clubs.len())
                .map(ClubId::from_index)
                .any(|c| weigh(w, c, person, &mut Rng::from_seed(1)).is_some())
        };
        assert!(!hired(1) && !hired(rest - 1));
        assert!(hired(rest));
        sim.world.meta.today = today.add_days(rest);
        let again = weigh(&sim.world, CLUB, person, &mut Rng::from_seed(1));
        assert_eq!(again, None, "the club that sacked him");
    }

    #[test]
    fn a_last_chance_missed_costs_the_job_and_one_taken_saves_it() {
        let outcome = |wanted: u8| {
            let mut sim = season();
            let today = sim.world().meta.today;
            let before = coach(&sim);
            sim.world.seats[CLUB.index()].matches = 20;
            sim.world.seats[CLUB.index()].notice = Some(Notice {
                on: today,
                left: 1,
                wanted,
                won: 0,
            });
            // until his next match is played
            while sim.world().seat(CLUB).matches == 20 {
                sim.advance_day();
            }
            let sacked = (sim.world().departures.iter()).any(|d| Some(d.person) == before);
            (sacked, sim.world().seat(CLUB).notice)
        };
        assert_eq!(outcome(30), (true, None));
        assert_eq!(outcome(0), (false, None));
    }

    #[test]
    fn the_pool_of_coaches_is_the_same_after_a_loading() {
        let mut sim = season();
        for club in [3, 5, 9, 12] {
            leave(&mut sim, ClubId(club), Exit::Sacked);
        }
        let today = sim.world().meta.today;
        sim.advance_until(today.add_days(25));
        give_up(&mut sim);
        let kept = sim.coaches.clone().expect("built for the searches");
        assert_eq!(kept, list(sim.world()));
    }

    #[test]
    fn old_coaches_stop_and_others_start() {
        let mut sim = season();
        let old = coach(&sim).unwrap();
        let today = sim.world().meta.today;
        let count = |sim: &Simulation| list(sim.world()).iter().flatten().count();
        let before = count(&sim);
        sim.world.persons[old.index()].birth = today.add_days(-75 * 366);
        season_over(&mut sim, &[CLUB], today);
        assert_eq!(sim.world().persons[old.index()].role, Role::Retired);
        let last = sim.world().departures.last().unwrap();
        assert_eq!((last.person, last.exit), (old, Exit::Retired));
        assert_eq!(count(&sim), before);
        assert_eq!(sim.world().validate(), Ok(()));
    }

    #[test]
    fn a_former_player_may_become_a_coach_and_keeps_his_past() {
        let mut sim = season();
        let w = sim.world();
        let today = w.meta.today;
        // the regulars of the club stop, twenty years later
        let squad: Vec<(PersonId, ContractId)> = (w.contracts_of_team(w.senior_team(CLUB)).iter())
            .map(|&c| (w.contracts[c.index()].person, c))
            .filter(|(p, _)| !w.player_seasons_of(*p).is_empty())
            .filter(|(p, _)| w.contracts_of_person(*p).len() == 1) // no loan
            .collect();
        for &(p, c) in &squad {
            cut(&mut sim, c, today.add_days(-1));
            sim.world.persons[p.index()].birth = today.add_days(-42 * 366);
            sim.world.retire(p);
            // he still had something on his mind
            feel(&mut sim.world, p, Cause::Praise, 5);
        }
        sim.world.sheets.clear();
        let nation = sim.world.nation_of_team(sim.world.senior_team(CLUB));
        let start = |sim: &mut Simulation| beginner(sim, nation, CLUB);
        let people = sim.world().persons.len();
        let started: Vec<PersonId> = (0..12)
            .map(|i| {
                sim.world.meta.today = today.add_days(i);
                start(&mut sim)
            })
            .collect();
        let former = started.iter().filter(|p| p.index() < people).count();
        assert!((4..12).contains(&former), "{former} anciens joueurs sur 12");
        sim.world.meta.today = today;
        assert_eq!(sim.world().validate(), Ok(()));
    }

    #[test]
    fn a_human_takes_charge_then_loses_his_job_and_finds_another() {
        let mut sim = season();
        let me = sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        let gather = Intent::Gather(crate::Tell::Calm);
        assert_eq!(sim.submit(me, gather), Err(Refusal::NoClub)); // from tomorrow
        sim.advance_day();
        let person = sim.world().managers[me].person;
        assert_eq!(coach(&sim), Some(person));
        assert_eq!(sim.world().manager_of(CLUB), Some(me));
        assert!(sim.submit(me, gather).is_ok());
        assert!(matches!(sim.submit(me, gather), Err(Refusal::TooSoon(14))));
        leave(&mut sim, CLUB, Exit::Sacked);
        sim.advance_day();
        assert_eq!(sim.submit(me, gather), Err(Refusal::NoClub));
        let today = sim.world().meta.today;
        sim.advance_until(today.add_days(30));
        assert!(coach(&sim).is_some() && coach(&sim) != Some(person));
        assert_eq!(sim.take_charge(ClubId(8), ("", ""), Some(me)), Ok(me));
        sim.advance_day();
        assert_eq!(sim.world().manager_of(ClubId(8)), Some(me));
        assert_eq!(sim.world().managers.len(), 1);
        assert_eq!(sim.world().validate(), Ok(()));
    }

    #[test]
    fn a_club_led_by_a_human_is_not_to_be_taken() {
        let mut sim = season();
        let ada = sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        let bob = sim.take_charge(ClubId(8), ("Bob", "Vent"), None).unwrap();
        assert_ne!(ada, bob);
        sim.advance_day();
        for who in [None, Some(bob)] {
            assert_eq!(sim.take_charge(CLUB, ("", ""), who), Err(Refusal::Taken));
        }
        assert_eq!(sim.take_charge(CLUB, ("", ""), Some(ada)), Ok(ada));
        let w = sim.world();
        assert_eq!(
            (w.manager_of(CLUB), w.manager_of(ClubId(8))),
            (Some(ada), Some(bob))
        );
    }

    /// What comes from another machine may name anyone.
    #[test]
    fn who_does_not_exist_is_never_spoken_of() {
        let mut sim = season();
        let me = sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        let before = ofm_world::to_bytes(sim.world());
        for player in [
            PersonId(sim.world().persons.len() as u32),
            PersonId(u32::MAX),
        ] {
            let club = ClubId(u32::MAX);
            let mut plan = Plan::default();
            plan.players[4] = Some(player);
            for wrong in [
                Intent::Talk {
                    player,
                    say: Say::Praise,
                },
                Intent::SetAside(player),
                Intent::TakeBack(player),
                Intent::Line(Some(plan)),
                Intent::Focus {
                    player,
                    family: None,
                },
                Intent::Offer(crate::Proposal {
                    person: player,
                    loan: false,
                    fee: 1,
                    wage: 1,
                    seasons: 1,
                }),
                Intent::Reply {
                    club,
                    player,
                    reply: crate::Reply::Accept,
                },
                Intent::List {
                    player,
                    price: None,
                },
                Intent::Unlist(player),
                Intent::Extend {
                    player,
                    wage: 1,
                    seasons: 1,
                },
                Intent::Release(player),
                Intent::TakeUp { player, yes: true },
            ] {
                assert!(sim.submit(me, wrong).is_err(), "{wrong:?}");
            }
        }
        assert_eq!(sim.submit(7, Intent::Resign), Err(Refusal::NoClub));
        assert_eq!(ofm_world::to_bytes(sim.world()), before);
    }

    #[test]
    fn a_human_takes_one_club_a_day_and_a_club_one_human() {
        let mut sim = season();
        let other = ClubId(8);
        let me = sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        let refused = Err(Refusal::TooSoon(1));
        assert_eq!(sim.take_charge(other, ("", ""), Some(me)), refused);
        assert_eq!(sim.take_charge(CLUB, ("Bob", "Vent"), None), refused);
        let w = sim.world();
        assert!(w.head_coach(other, w.meta.today).is_some());
        assert_eq!(w.managers.len(), 1);
        assert_eq!(w.validate(), Ok(()));
        sim.advance_day();
        assert_eq!(sim.take_charge(other, ("", ""), Some(me)), Ok(me));
        assert_eq!(sim.world().validate(), Ok(()));
    }

    #[test]
    fn an_intent_that_makes_no_sense_is_refused_with_its_reason() {
        let mut sim = season();
        let me = sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        let w = sim.world();
        let today = w.meta.today;
        let other = w.squad_at(w.senior_team(ClubId(0)), today).next().unwrap();
        let group = Group::new(w, CLUB, today);
        let own = group.mates[0].person;
        let talk = |player| Intent::Talk {
            player,
            say: crate::Say::PromiseTime,
        };
        assert_eq!(sim.submit(me, talk(other)), Err(Refusal::NotHisPlayer));
        assert_eq!(sim.submit(9, talk(own)), Err(Refusal::NoClub));
        assert_eq!(
            sim.submit(me, Intent::TakeBack(own)),
            Err(Refusal::NotAside)
        );
        assert!(sim.submit(me, Intent::SetAside(own)).is_ok());
        assert_eq!(
            sim.submit(me, Intent::SetAside(own)),
            Err(Refusal::AlreadyAside)
        );
        assert!(sim.submit(me, Intent::TakeBack(own)).is_ok());
        assert!(sim.submit(me, talk(own)).is_ok());
        assert!(matches!(
            sim.submit(me, talk(own)),
            Err(Refusal::TooSoon(_))
        ));
        sim.world.drop_episodes(own, Cause::PromiseMade);
        assert_eq!(sim.submit(me, talk(own)), Err(Refusal::AlreadyPromised));
        // one question of the arrival, answered once
        let answer = |question, reply| Intent::Answer { question, reply };
        assert_eq!(sim.submit(me, answer(1, 0)), Err(Refusal::NoQuestion));
        assert_eq!(sim.submit(me, answer(0, 99)), Err(Refusal::NoReply));
        assert!(sim.submit(me, answer(0, 0)).is_ok());
        assert_eq!(sim.submit(me, answer(0, 0)), Err(Refusal::NoQuestion));
        let ask = Intent::Ask(crate::Demand::Time);
        assert!(!matches!(sim.submit(me, ask), Err(Refusal::TooSoon(_))));
        assert_eq!(sim.submit(me, ask), Err(Refusal::TooSoon(60)));
    }

    #[test]
    fn the_press_does_not_repeat_itself() {
        let mut sim = season();
        let me = sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        let (mut all, mut fixture) = (Vec::new(), None);
        for _ in 0..150 {
            // an unhappy player: there is more to ask about than the match
            let group = Group::new(&sim.world, CLUB, sim.world.meta.today);
            let sad = group.mates[0].person;
            sim.world.persons[sad.index()].mood = 0;
            sim.advance_day();
            let press = sim.world().managers[me].press.expect("a conference");
            if press.fixture != fixture {
                fixture = press.fixture;
                all.push(press.questions.iter().flatten().map(|q| q.key()).collect());
            }
        }
        let all: Vec<Vec<u16>> = all;
        assert!(all.len() >= 10, "{} conférences", all.len());
        assert!(all.iter().all(|q| (1..=3).contains(&q.len())));
        for pair in all.windows(3) {
            let (last, before) = (&pair[2], pair[..2].concat());
            assert!(last.iter().all(|q| !before.contains(q)), "{pair:?}");
        }
        assert!(all.iter().any(|q| q.len() > 1));
    }
}
