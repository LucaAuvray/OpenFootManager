use ofm_rules::{Attr, Curve, Position, ReserveAge};
use ofm_world::{
    Breach, ClauseKind, Contract, GenParams, Line, Marks, Penalty, Sanction, WorldSize, to_bytes,
};

use super::deal::{asking, pay_fee};
use super::human::{expire, leaves_to_him};
use super::player::{Offer, answer, believed_value, length};
use super::squad::Status;
use super::*;
use crate::scouting::Judge;
use crate::test_support::{demo, rules};
use crate::{Intent, Reaction, Refusal, Simulation, new_game};

const A: ClubId = ClubId(0);
const B: ClubId = ClubId(1);
const C: ClubId = ClubId(2);

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

/// The demo world on a day of its first season.
fn world_on(day: Date) -> World {
    let mut w = demo();
    w.meta.today = day;
    w
}

fn squad(w: &World, club: ClubId) -> Squad {
    Squad::new(w, club, w.meta.today.add_days(1))
}

/// A player of a club with this status, on a contract that goes on after the season.
fn player(w: &World, club: ClubId, status: Status) -> Member {
    let season_end = contract_end(w, NationId(0), w.meta.today, 1);
    let squad = squad(w, club);
    let wanted = |m: &&Member| {
        w.contracts[m.contract.index()].end > season_end
            && m.position != Position::Goalkeeper
            && squad.status(m.person) == Some(status)
    };
    *(squad.members.iter()).find(wanted).expect("such a player")
}

/// The player signs until 2029 and the club gets rich: nothing but the talks can fail.
fn buyer(w: &mut World, club: ClubId) {
    let a = w.account_mut(club);
    (a.transfer_budget, a.wage_budget) = (1_000_000_000, a.wage_budget * 3);
}

fn talk(w: &World, club: ClubId, person: PersonId) -> Result<Deal, TalkEnd> {
    let (squad, p) = (squad(w, club), &w.persons[person.index()]);
    let need = Need {
        position: p.best_position(),
        urgency: 90,
        range: (0, 200),
    };
    let mut rng = Rng::substream(1, Stream::Market, 0);
    let start = w.meta.today.add_days(1);
    let when = (Mode::Window, start);
    negotiate(
        w,
        &Judge::before_an_offer(w, club),
        &squad,
        &need,
        person,
        Interest::default(),
        when,
        &mut rng,
    )
}

fn deal(w: &World, club: ClubId, m: &Member, kind: ContractKind, fee: i64) -> Deal {
    let start = w.meta.today.add_days(1);
    Deal {
        club,
        person: m.person,
        from: Some(m.contract),
        kind,
        released: false,
        fee,
        wage: 1_000,
        start,
        end: contract_end(w, NationId(0), start, 1),
        marks: Marks::default(),
        interest: Interest::default(),
    }
}

#[test]
fn each_reason_can_turn_an_offer_down() {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Key);
    w.clubs[A.index()].reputation = 5_000;
    w.clubs[B.index()].reputation = 5_000;
    let now = i64::from(w.contracts[m.contract.index()].weekly_wage);
    let offer = |club, wage, place| Offer {
        club,
        wage: Some(wage),
        place,
    };
    let ask = |w: &World, o| answer(w, m.person, Some((A, Status::Key)), o, 0, w.meta.today);

    let good = ask(&w, offer(B, now * 3, Status::Key));
    assert!(good.total() > 0 && good.playing_time == 0 && good.level == 0 && good.home == 0);
    assert!(ask(&w, offer(B, now / 3, Status::Key)).wage < 0);
    let bench = ask(&w, offer(B, now * 3, Status::Surplus));
    assert_eq!(bench.playing_time, -40);
    w.clubs[B.index()].reputation = 1_000;
    let small = ask(&w, offer(B, now * 3, Status::Key));
    assert_eq!(small.level, -30);
    // on loan the step down weighs less
    let loan = Offer {
        club: B,
        wage: None,
        place: Status::Key,
    };
    assert_eq!(ask(&w, loan).level, -10);
    // a foreigner without a club would rather stay at home
    w.persons[m.person.index()].nation = NationId(5);
    let abroad = answer(
        &w,
        m.person,
        None,
        offer(B, now, Status::Key),
        0,
        w.meta.today,
    );
    assert_eq!(abroad.home, -10);
}

#[test]
fn a_free_player_asks_for_less_as_months_go_by() {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Key);
    let offer = Offer {
        club: B,
        // a little less than his level is worth
        wage: Some(player::reference_wage(&w, m.person) * 9 / 10),
        place: Status::Key,
    };
    w.contracts[m.contract.index()].end = d(2026, 6, 30);
    let mark = |day| answer(&w, m.person, None, offer, 0, day).wage;
    assert!(mark(d(2026, 7, 10)) < 0);
    assert!(mark(d(2026, 10, 10)) > 0);
}

#[test]
fn minors_sign_for_three_years_at_most_and_stay_in_their_country() {
    let mut w = world_on(d(2026, 7, 10));
    let Member {
        person, contract, ..
    } = player(&w, A, Status::Key);
    let mut born = |year| {
        w.persons[person.index()].birth = d(year, 1, 1);
        let on = w.meta.today;
        (
            seasons_offered(&w, person, on),
            too_young(&w, person, NationId(0), on),
            too_young(&w, person, NationId(1), on),
        )
    };
    assert_eq!(born(2011), (3, true, true), "15 ans");
    assert_eq!(born(2009), (3, false, true), "17 ans");
    assert_eq!(born(2008), (5, false, false), "18 ans");
    assert_eq!(born(1980).0, 0, "46 ans");

    // he turns 18 before a contract that starts next season: what counts is the day he signs
    let next = d(2027, 7, 1);
    w.persons[person.index()].birth = d(2009, 1, 1);
    assert_eq!(seasons_offered(&w, person, next), 3);
    // a boy who plays abroad does not go home before he is 18, even once his contract is over
    w.persons[person.index()].birth = d(2010, 1, 1);
    w.persons[person.index()].nation = NationId(1);
    w.contracts[contract.index()].end = next.add_days(-1);
    assert!(too_young(&w, person, NationId(1), next));
    assert!(!too_young(&w, person, NationId(0), next));
}

#[test]
fn a_raise_waits_for_as_long_as_the_club_cannot_pay_it() {
    // whether a starter of A extends on a day, on a wage of 1, with this much of its budget left
    let raised = |day: Date, spare: i64| {
        let mut w = world_on(day);
        let starter = player(&w, A, Status::Key);
        let c = &mut w.contracts[starter.contract.index()];
        (c.end, c.weekly_wage) = (d(2027, 6, 30), 1);
        w.account_mut(A).wage_budget = squad(&w, A).bill + spare;
        extended(w, &starter)
    };
    // not every contract is looked at every month
    let mut days = (1..30).map(|day| d(2026, 10, day));
    let day = (days.find(|&day| raised(day, 1_000_000))).expect("a day when he is looked at");
    assert!(!raised(day, 0));
    // then the others may talk to him
    assert!(raised(d(2027, 5, 31), 0));
}

#[test]
fn a_player_too_good_for_his_team_does_not_extend() {
    let mut w = world_on(d(2027, 5, 31));
    let m = player(&w, ClubId(23), Status::Key);
    let end = d(2027, 6, 30);
    w.contracts[m.contract.index()].end = end;
    w.persons[m.person.index()].attrs = [20; Attr::COUNT];
    w.persons[m.person.index()].potential = 20;
    let mut sim = Simulation::new(w);
    let nations = nations(&sim.world);
    renew::renewals(&mut sim, &nations);
    let w = sim.world();
    assert_eq!(w.contracts[m.contract.index()].end, end);
    let talk = w.talks.iter().find(|t| t.person == m.person).unwrap();
    let TalkEnd::Declined(marks) = talk.end else {
        panic!("{talk:?}")
    };
    assert_eq!(marks.level, -30);
    // others did
    assert!(w.contracts.iter().filter(|c| c.end > end).count() > 0);
}

#[test]
fn a_player_who_costs_nothing_is_signed_for_what_he_gives_now() {
    let mut w = world_on(d(2026, 7, 10));
    let person = (0..w.persons.len())
        .map(PersonId::from_index)
        .find(|p| w.persons[p.index()].is_player() && w.contracts_of_person(*p).is_empty())
        .unwrap();
    let mut value = |birth: i32, potential: u8| {
        let p = &mut w.persons[person.index()];
        (p.birth, p.potential) = (d(birth, 1, 1), potential);
        let need = Need {
            position: p.best_position(),
            urgency: 70,
            range: (0, 200),
        };
        let judge = Judge::new(&w, Some(A));
        let day = (Mode::Free, w.meta.today.add_days(1));
        let marks = weigh(&w, &judge, &squad(&w, A), &need, person, false, day);
        marks.expect("free to come").value
    };
    let ready = value(2001, 20);
    // the same for a player formed and not yet old, whatever he may become
    assert_eq!(
        [value(2001, 12), value(2004, 20), value(1997, 12)],
        [ready; 3]
    );
    assert!(value(2007, 20) < ready && value(1994, 12) < ready);
}

/// The world a month before the end of its first season: at A, the contracts of `ending` end with it, those of
/// `staying` two years later, and the others are over.
fn before_summer(ending: &[Member], staying: &[Member]) -> World {
    let mut w = world_on(d(2027, 5, 31));
    for m in squad(&w, A).members {
        let among = |all: &[Member]| all.iter().any(|o| o.person == m.person);
        w.contracts[m.contract.index()].end = match (among(ending), among(staying)) {
            (true, _) => d(2027, 6, 30),
            (_, true) => d(2029, 6, 30),
            _ => w.meta.today.add_days(-1),
        };
    }
    w
}

/// Whether A keeps a player after the season.
fn extended(w: World, m: &Member) -> bool {
    let mut sim = Simulation::new(w);
    let nations = nations(&sim.world);
    renew::renewals(&mut sim, &nations);
    sim.world.contracts[m.contract.index()].end > d(2027, 6, 30)
}

/// The best player of A, one of its bench who plays elsewhere on the pitch and is not among its best, and the others.
fn star_and_bench() -> (Member, Member, Vec<Member>) {
    let w = world_on(d(2027, 5, 31));
    let s = squad(&w, A);
    let outfield = s
        .members
        .iter()
        .filter(|m| m.position != Position::Goalkeeper);
    let star = *(outfield.clone())
        .max_by_key(|m| (m.ability, m.person))
        .unwrap();
    let bench = outfield.filter(|m| {
        let age = w.persons[m.person.index()].birth.age_on(w.meta.today);
        let better = s.members.iter().filter(|o| o.ability > m.ability);
        s.status(m.person) == Some(Status::Rotation)
            && better.count() >= 10
            && (24..30).contains(&age)
            && m.position != star.position
    });
    let bench = *bench.max_by_key(|m| (m.ability, m.person)).unwrap();
    let known = [star.person, bench.person];
    let others = s.members.iter().filter(|m| !known.contains(&m.person));
    // first those who start: he stays on the bench
    let mut others: Vec<Member> = others.copied().collect();
    others.sort_by_key(|m| (m.position != bench.position, Reverse(m.here), m.person));
    (star, bench, others)
}

#[test]
fn a_club_keeps_places_for_newcomers_but_never_at_the_cost_of_a_starter() {
    let (star, bench, others) = star_and_bench();
    let w = world_on(d(2027, 5, 31));
    let most = w.rules.market.full_squad() - usize::from(w.rules.market.newcomers);
    let kept = |m: &Member, already: usize| extended(before_summer(&[*m], &others[..already]), m);
    assert!(kept(&bench, most - 1));
    assert!(!kept(&bench, most));
    assert!(kept(&star, most - 1) && kept(&star, most));
}

#[test]
fn the_place_of_a_starter_who_has_not_answered_is_not_for_the_bench() {
    let (star, bench, others) = star_and_bench();
    let w = world_on(d(2027, 5, 31));
    let most = w.rules.market.full_squad() - usize::from(w.rules.market.newcomers);
    let mut w = before_summer(&[star, bench], &others[..most - 1]);
    w.talks.push(Talk {
        on: w.meta.today,
        club: A,
        person: star.person,
        end: TalkEnd::Declined(Marks::default()),
    });
    assert!(!extended(w, &bench));
}

#[test]
fn a_starter_no_better_than_the_others_is_not_kept() {
    let (star, _, others) = star_and_bench();
    let mut w = before_summer(&[star], &others[..12]);
    let level = |w: &mut World, all: &[Member], level: u8| {
        for m in all {
            w.persons[m.person.index()].attrs = [level; Attr::COUNT];
        }
    };
    level(&mut w, &others, 15);
    level(&mut w, &[star], 16);
    assert!(extended(w.clone(), &star), "le meilleur de tous");
    // five are better: he must be worth the best third of such a squad
    level(&mut w, &others[..5], 17);
    assert!(!extended(w.clone(), &star));
    w.rules.market.spread = 0;
    assert!(extended(w, &star));
}

#[test]
fn a_club_always_keeps_a_team() {
    let (_, _, others) = star_and_bench();
    // the weakest, whom a club would do without
    let weak = *others.iter().min_by_key(|m| (m.ability, m.person)).unwrap();
    let others: Vec<Member> = others
        .into_iter()
        .filter(|m| m.person != weak.person)
        .collect();
    assert!(extended(before_summer(&[weak], &others[..10]), &weak));
    assert!(!extended(before_summer(&[weak], &others[..11]), &weak));
}

#[test]
fn a_club_signs_for_longer_those_it_builds_its_team_on() {
    let mut rng = Rng::substream(1, Stream::Market, 0);
    let mut seasons = |most, builds_on| {
        let all: std::collections::BTreeSet<i32> =
            (0..50).map(|_| length(most, builds_on, &mut rng)).collect();
        all.into_iter().collect::<Vec<_>>()
    };
    assert_eq!(
        (seasons(5, true), seasons(5, false)),
        (vec![4, 5], vec![2, 3])
    );
    assert_eq!((seasons(1, true), seasons(1, false)), (vec![1], vec![1]));
}

#[test]
fn a_club_short_of_players_keeps_enough_to_fill_its_other_places() {
    let mut w = world_on(d(2026, 7, 10));
    let s = squad(&w, A);
    assert_eq!((s.members.len(), s.offer(&w)), (25, s.room(&w)));
    for m in &s.members[..5] {
        w.contracts[m.contract.index()].end = w.meta.today;
    }
    let s = squad(&w, A);
    let least = s.wage(&w, s.target - i32::from(w.rules.market.spread));
    assert_eq!(s.offer(&w), s.room(&w) - 4 * least);
    assert!(least < s.offer(&w));
}

#[test]
fn a_club_with_wages_to_spare_looks_for_better_than_its_usual_level() {
    let mut w = world_on(d(2026, 7, 10));
    let look = |w: &World| {
        let s = squad(w, A);
        let best = s.needs(w).iter().map(|n| n.range.1).max();
        (s.target, best.unwrap_or(0))
    };
    let (target, best) = look(&w);
    assert!(best <= target + 20);
    for m in squad(&w, A).members {
        w.contracts[m.contract.index()].weekly_wage /= 2;
    }
    let (same, best) = look(&w);
    assert!(
        same == target && best > target + 20,
        "{target} {same} {best}"
    );
}

#[test]
fn a_club_talks_to_a_free_player_better_than_those_it_looks_for() {
    let mut w = world_on(d(2026, 7, 10));
    let on = w.meta.today.add_days(1);
    let person = (0..w.persons.len())
        .map(PersonId::from_index)
        .find(|&p| w.persons[p.index()].is_player() && w.owner_contract(p, on).is_none())
        .unwrap();
    let place = w.persons[person.index()].best_position();
    let club = ClubId(23);
    w.rules.market.talks = 100;
    for m in squad(&w, club).at(place) {
        w.persons[m.person.index()].fit_from = on.add_days(200);
    }
    let level = (squad(&w, club).target + 30) as u8 / 10;
    let p = &mut w.persons[person.index()];
    (p.birth, p.attrs, p.potential) = (d(2000, 1, 1), [level; Attr::COUNT], level);
    (p.nation, p.fit_from) = (NationId(0), on);
    let scouts = Scouting::new(&w);
    let free = scouts.free(&w, 2, on);
    let mut out = Vec::new();
    let mut rng = Rng::substream(1, Stream::Market, 0);
    free.sample(&mut rng, (NationId(0), place), (0, 255), 10_000, &mut out);
    assert!(out.contains(&person));
    assert!(out.iter().all(|&p| w.owner_contract(p, on).is_none()));
    let known = Known {
        players: &scouts,
        free,
        offered: Scouting::of(&w, std::iter::empty()),
        dear: Vec::new(),
        refused: Vec::new(),
    };
    let t = think(&w, &known, club, Mode::Window);
    let met = (t.deals.iter().map(|d| d.person)).chain(t.talks.iter().map(|t| t.person));
    assert!(met.into_iter().any(|p| p == person));
}

#[test]
fn a_tenth_of_level_counts_twice_in_what_a_club_needs() {
    let w = world_on(d(2026, 7, 10));
    let person = (0..w.persons.len())
        .map(PersonId::from_index)
        .find(|p| w.persons[p.index()].is_player() && w.contracts_of_person(*p).is_empty())
        .unwrap();
    let judge = Judge::new(&w, Some(A));
    let level = judge.of(person).level;
    let need = |middle: i32| {
        let need = Need {
            position: w.persons[person.index()].best_position(),
            urgency: 70,
            range: (middle - 10, middle + 10),
        };
        let day = (Mode::Free, w.meta.today.add_days(1));
        let marks = weigh(&w, &judge, &squad(&w, A), &need, person, false, day);
        marks.expect("free to come").need
    };
    assert_eq!(
        [need(level), need(level - 10), need(level - 40)],
        [60, 80, 85]
    );
}

#[test]
fn a_release_clause_cannot_be_refused_nor_the_only_keepers_bought() {
    let mut w = world_on(d(2026, 7, 10));
    let keeper = squad(&w, A).at(Position::Goalkeeper)[0];
    // two keepers left
    let last = squad(&w, A).at(Position::Goalkeeper)[2..].to_vec();
    for m in last {
        w.contracts[m.contract.index()].end = w.meta.today.add_days(-1);
    }
    let ask = |w: &World| {
        let (s, on) = (squad(w, A), w.meta.today);
        asking(w, keeper.person, &s, B, keeper.contract, on)
    };
    assert_eq!(ask(&w), (None, false));
    buyer(&mut w, B);
    assert_eq!(
        talk(&w, B, keeper.person).unwrap_err(),
        TalkEnd::NoReplacement
    );
    w.add_clause(keeper.contract, ClauseKind::Release(12_300));
    assert_eq!(ask(&w), (Some(12_300), true));
    // the clause of a player who can be replaced counts when it asks for less
    let m = player(&w, A, Status::Key);
    let price = |w: &World| asking(w, m.person, &squad(w, A), B, m.contract, w.meta.today);
    let (asked, free) = price(&w);
    assert!(asked.unwrap() > 1_000 && !free);
    w.add_clause(m.contract, ClauseKind::Release(1_000));
    assert_eq!(price(&w), (Some(1_000), true));
}

#[test]
fn a_club_never_sells_the_player_it_needs_to_fill_a_match_sheet() {
    let mut w = world_on(d(2026, 7, 10));
    // more strikers than its formation wants
    let strikers: Vec<Member> = (squad(&w, A).members.iter())
        .filter(|m| m.position != Position::Goalkeeper)
        .take(8)
        .copied()
        .collect();
    for m in &strikers {
        let at = &mut w.persons[m.person.index()].positions;
        *at = [0; Position::COUNT];
        at[Position::Striker as usize] = 20;
    }
    let now = squad(&w, A);
    let extra = *now.at(Position::Striker).last().unwrap();
    assert_eq!(now.status(extra.person), Some(Status::Surplus));
    let others = (now.members.iter()).filter(|m| m.position != Position::Striker);
    let leave = now.members.len() - MATCH_SQUAD;
    let leaving: Vec<ContractId> = others.map(|m| m.contract).take(leave).collect();
    let price = |w: &World| {
        let s = squad(w, A);
        let asked = asking(w, extra.person, &s, B, extra.contract, w.meta.today);
        (s.members.len(), asked.0.is_some())
    };
    let today = w.meta.today;
    for &c in &leaving[1..] {
        w.contracts[c.index()].end = today;
    }
    assert_eq!(price(&w), (19, true));
    w.contracts[leaving[0].index()].end = today;
    assert_eq!(price(&w), (18, false));
}

#[test]
fn a_club_keeps_six_months_a_player_it_has_just_signed() {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Rotation);
    w.persons[m.person.index()].birth = d(2002, 1, 1);
    buyer(&mut w, B);
    w.contracts[m.contract.index()].start = d(2026, 7, 5);
    // signed again by his own club: nothing changes
    let before = |w: &mut World, club| {
        w.add_contract(Contract {
            person: m.person,
            team: w.senior_team(club),
            start: d(2025, 7, 1),
            end: d(2026, 7, 4),
            weekly_wage: 100,
            kind: ContractKind::Permanent,
            fee: 0,
        });
    };
    let mut same = w.clone();
    before(&mut same, A);
    assert_ne!(talk(&same, B, m.person).err(), Some(TalkEnd::JustArrived));
    before(&mut w, ClubId(5));
    assert_eq!(talk(&w, B, m.person).unwrap_err(), TalkEnd::JustArrived);
    // he may leave on loan while he is young
    let mut young = w.clone();
    young.clubs[B.index()].reputation = young.clubs[A.index()].reputation;
    young.persons[m.person.index()].birth = d(2007, 1, 1);
    assert_eq!(talk(&young, B, m.person).unwrap().kind, ContractKind::Loan);
    w.meta.today = d(2027, 1, 10);
    assert_ne!(talk(&w, B, m.person).err(), Some(TalkEnd::JustArrived));
}

#[test]
fn a_player_out_for_over_a_month_fails_his_medical() {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Rotation);
    buyer(&mut w, B);
    let mut out = |days| {
        w.persons[m.person.index()].fit_from = w.meta.today.add_days(days);
        talk(&w, B, m.person).err()
    };
    assert_ne!(out(31), Some(TalkEnd::FailedMedical));
    assert_eq!(out(32), Some(TalkEnd::FailedMedical));
}

#[test]
fn a_club_replaces_a_player_out_for_months() {
    let mut w = world_on(d(2026, 7, 10));
    let on = w.meta.today.add_days(1);
    let position = Position::Winger;
    let hurt = squad(&w, A).at(position).to_vec();
    let urgency = |w: &World| {
        let needs = squad(w, A).needs(w);
        needs
            .iter()
            .find(|n| n.position == position)
            .map_or(0, |n| n.urgency)
    };
    let before = urgency(&w);
    for m in &hurt {
        w.persons[m.person.index()].fit_from = on.add_days(60);
    }
    assert_eq!(urgency(&w), before, "bientôt de retour");
    for m in &hurt {
        w.persons[m.person.index()].fit_from = on.add_days(61);
    }
    assert!(urgency(&w) >= 70 && urgency(&w) > before);
}

#[test]
fn the_price_follows_the_status_and_the_rivalry() {
    let w = world_on(d(2026, 7, 10));
    let price = |status, to: ClubId| {
        let m = player(&w, A, status);
        let (asked, _) = asking(&w, m.person, &squad(&w, A), to, m.contract, w.meta.today);
        asked.unwrap() * 1_000 / value(&w, m.person, w.meta.today)
    };
    let league = |c: ClubId| w.league_at(w.senior_team(c), w.meta.today);
    let clubs = || (1..w.clubs.len()).map(ClubId::from_index);
    let rival = clubs().find(|c| league(*c) == league(A)).unwrap();
    let other = clubs().find(|c| league(*c) != league(A)).unwrap();
    // amounts are rounded down
    for (status, part) in [(Status::Key, 1_250), (Status::Rotation, 1_050)] {
        assert!((part - 10..=part).contains(&price(status, other)));
        assert!((part + 90..=part + 100).contains(&price(status, rival)));
    }
}

#[test]
fn a_player_in_excess_is_lent_to_a_club_that_cannot_buy() {
    let mut w = world_on(d(2026, 7, 10));
    // the best of the bench would play in the weakest club
    let weakest = ClubId(23);
    let m = player(&w, A, Status::Rotation);
    w.persons[m.person.index()].birth = d(2006, 1, 1);
    buyer(&mut w, weakest);
    w.account_mut(weakest).transfer_budget = 0;
    let deal = talk(&w, weakest, m.person).unwrap();
    assert_eq!((deal.kind, deal.fee), (ContractKind::Loan, 0));
    assert_eq!(deal.end, d(2027, 6, 30));
    assert!(deal.wage <= i64::from(w.contracts[m.contract.index()].weekly_wage));
    assert!(stands(&w, &deal));
    // he is over 21: his club keeps him or sells him
    w.persons[m.person.index()].birth = d(2002, 1, 1);
    let refusal = talk(&w, weakest, m.person).unwrap_err();
    assert!(
        matches!(refusal, TalkEnd::TooExpensive { .. }),
        "{refusal:?}"
    );
}

#[test]
fn a_club_that_pays_too_much_lends_its_best_players_and_pays_the_rest() {
    let mut w = world_on(d(2026, 7, 10));
    let star = player(&w, A, Status::Key);
    w.persons[star.person.index()].birth = d(2000, 1, 1);
    buyer(&mut w, B);
    (w.clubs[A.index()].reputation, w.clubs[B.index()].reputation) = (5_000, 5_000);
    human(&mut w, C);
    // far more than B pays
    let paid = 10 * squad(&w, B).wage(&w, star.ability);
    w.contracts[star.contract.index()].weekly_wage = paid as u32;
    let weighed = |w: &World, dear| {
        let p = &w.persons[star.person.index()];
        let need = Need {
            position: p.best_position(),
            urgency: 90,
            range: (0, 200),
        };
        let when = (Mode::Window, w.meta.today.add_days(1));
        let judge = Judge::before_an_offer(w, B);
        weigh(w, &judge, &squad(w, B), &need, star.person, dear, when)
    };
    w.account_mut(A).wage_budget = squad(&w, A).bill;
    let kind = |w: &World| talk(w, B, star.person).map(|d| d.kind);
    assert_ne!(kind(&w), Ok(ContractKind::Loan), "his club can pay him");
    assert!(!quote(&w, C, star.person).unwrap().loan);
    w.account_mut(A).wage_budget -= 1;
    let deal = talk(&w, B, star.person).unwrap();
    assert_eq!(deal.kind, ContractKind::Loan);
    assert!(deal.wage < paid / 2, "{} sur {paid}", deal.wage);
    assert!(quote(&w, C, star.person).unwrap().loan);
    // who earns too much is not even looked at, unless his club pays the rest
    assert!(weighed(&w, false).is_none() && weighed(&w, true).is_some());
    let on_offer = offered(&w, A, w.meta.today.add_days(1));
    assert!(on_offer.iter().any(|o| o.person == star.person && o.dear));
    // his price is nothing to a club that borrows him
    let rich = weighed(&w, true);
    w.account_mut(B).transfer_budget = 0;
    assert_eq!(weighed(&w, true), rich);
    // in his last season he cannot be lent, but he takes a little less from a bigger club that buys him
    w.account_mut(B).transfer_budget = 1_000_000_000;
    w.clubs[B.index()].reputation = 9_000;
    let paid = squad(&w, B).wage(&w, star.ability) * 3 / 2;
    let c = &mut w.contracts[star.contract.index()];
    (c.end, c.weekly_wage) = (d(2027, 6, 30), paid as u32);
    w.account_mut(A).wage_budget = squad(&w, A).bill - 1;
    assert!(weighed(&w, false).is_none() && weighed(&w, true).is_some());
    let deal = talk(&w, B, star.person).unwrap();
    assert_eq!(deal.kind, ContractKind::Permanent);
    assert!(deal.wage < paid, "{} au lieu de {paid}", deal.wage);
}

/// Lends a player of A to B until the end of the season, with a clause, and plays its last day.
fn after_loan(kind: ClauseKind, strong: bool) -> (Simulation, Member) {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Rotation);
    if strong {
        // he starts for his new club, and it is as famous as his own
        w.persons[m.person.index()].attrs = [20; Attr::COUNT];
        w.persons[m.person.index()].birth = d(2002, 1, 1);
        w.clubs[B.index()].reputation = w.clubs[A.index()].reputation;
    }
    buyer(&mut w, B);
    let mut loan = deal(&w, B, &m, ContractKind::Loan, 0);
    loan.wage = 0;
    let mut sim = Simulation::new(w);
    let team = sim.world.senior_team(B);
    let id = sign(
        &mut sim,
        Contract {
            person: loan.person,
            team,
            start: loan.start,
            end: d(2027, 6, 30),
            weekly_wage: 0,
            kind: ContractKind::Loan,
            fee: 0,
        },
    );
    sim.world.add_clause(id, kind);
    sim.world.meta.today = d(2027, 6, 30);
    assert!(
        !approachable(&sim.world, m.person),
        "le dernier jour du prêt"
    );
    contract_ends(&mut sim, id);
    (sim, m)
}

#[test]
fn a_club_without_a_keeper_signs_one_even_when_it_pays_too_much() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let (nation, today) = (NationId(0), sim.world.meta.today);
    let open = |day| transfer_window(&sim.world, nation, day).is_some();
    let day = (0..).map(|n| today.add_days(n)).find(|d| open(*d)).unwrap();
    sim.advance_until(day);
    let keepers = |sim: &Simulation| squad(&sim.world, A).at(Position::Goalkeeper).to_vec();
    for m in keepers(&sim) {
        cut(&mut sim, m.contract, day.add_days(-1));
    }
    sim.world.account_mut(A).wage_budget = squad(&sim.world, A).bill / 2;
    assert!(keepers(&sim).is_empty());
    sim.advance_until(day.add_days(25));
    assert_eq!(keepers(&sim).len(), 1);
}

#[test]
fn a_banned_club_still_fields_a_team_of_players_without_a_club() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    sim.advance_until(d(2026, 10, 30));
    let w = &mut sim.world;
    w.sanctions.push(Sanction {
        club: A,
        season: w.account(A).season,
        on: w.meta.today,
        penalty: Penalty::Embargo(d(2027, 6, 1)),
        breach: Breach::Losses {
            lost: 2,
            allowed: 1,
        },
    });
    w.account_mut(A).wage_budget /= 4;
    let members = squad(&sim.world, A).members;
    let gone = |m: &&Member| m.position == Position::Goalkeeper || m.ability % 2 == 0;
    for m in members.iter().filter(gone) {
        cut(&mut sim, m.contract, d(2026, 10, 29));
    }
    let known = sim.world.contracts.len();
    assert!(squad(&sim.world, A).members.len() < 18);
    sim.advance_until(d(2026, 11, 1));
    let now = squad(&sim.world, A);
    assert_eq!(now.members.len(), 18);
    assert!(!now.at(Position::Goalkeeper).is_empty());
    let signed = &sim.world.contracts[known..];
    let team = sim.world.senior_team(A);
    assert!((signed.iter().filter(|c| c.team == team)).all(|c| c.fee == 0));
    // enough players, none of whom it has to sell: the ban holds
    sim.world.account_mut(A).wage_budget = now.bill;
    let known = sim.world.contracts.len();
    sim.advance_until(d(2027, 3, 1));
    let w = &sim.world;
    let player = |c: &&Contract| c.team == team && w.persons[c.person.index()].is_player();
    assert_eq!(w.contracts[known..].iter().filter(player).count(), 0);
}

#[test]
fn a_club_never_sells_all_its_keepers_on_the_same_day() {
    let mut w = world_on(d(2026, 7, 10));
    for club in [B, C, ClubId(3)] {
        buyer(&mut w, club);
    }
    let keepers = squad(&w, A).at(Position::Goalkeeper).to_vec();
    assert!(keepers.len() == 3 && squad(&w, A).members.len() > 20);
    let deals = [B, C, ClubId(3)]
        .iter()
        .zip(&keepers)
        .map(|(club, m)| deal(&w, *club, m, ContractKind::Permanent, 1_000))
        .collect::<Vec<_>>();
    let mut sim = Simulation::new(w);
    let done = (deals.iter())
        .filter(|d| {
            let stands = stands(&sim.world, d);
            if stands {
                conclude(&mut sim, d);
            }
            stands
        })
        .count();
    assert_eq!(done, 1);
}

#[test]
fn young_players_do_not_count_among_the_loans_of_a_club() {
    let mut w = world_on(d(2026, 7, 10));
    w.rules.defaults.registration.loans = 0;
    for p in &mut w.rules.profiles {
        p.registration.as_mut().unwrap().loans = 0;
    }
    buyer(&mut w, B);
    let m = player(&w, A, Status::Rotation);
    let loan = deal(&w, B, &m, ContractKind::Loan, 0);
    w.persons[m.person.index()].birth = d(2000, 1, 1);
    assert!(!stands(&w, &loan));
    w.persons[m.person.index()].birth = d(2006, 1, 1);
    assert!(stands(&w, &loan));
}

#[test]
fn a_club_never_has_to_buy_a_boy_who_has_yet_to_grow() {
    for (birth, bound) in [(d(2008, 3, 1), false), (d(2004, 3, 1), true)] {
        let mut w = world_on(d(2026, 7, 10));
        w.rules.market.obligation = 1_000;
        buyer(&mut w, B);
        let m = player(&w, A, Status::Rotation);
        w.contracts[m.contract.index()].end = d(2029, 6, 30);
        w.persons[m.person.index()].birth = birth;
        let before = w.account(B).transfer_budget;
        let loan = deal(&w, B, &m, ContractKind::Loan, 0);
        let mut sim = Simulation::new(w);
        conclude(&mut sim, &loan);
        let id = sim.world.loan_of(m.person, loan.start).unwrap();
        let kind = sim.world.clauses_of(id)[0].kind;
        assert_eq!(matches!(kind, ClauseKind::Obligation(_)), bound, "{kind:?}");
        if let ClauseKind::Obligation(price) = kind {
            // the fee and the agents are set aside, then spent, and nothing more
            let aside = i64::from(price) + super::deal::agents(&sim.world, price.into(), 0);
            assert_eq!(sim.world.account(B).transfer_budget, before - aside);
            sim.world.meta.today = d(2027, 6, 30);
            contract_ends(&mut sim, id);
            assert_eq!(sim.world.account(B).transfer_budget, before - aside);
            let owned = sim.world.owner_contract(m.person, d(2027, 7, 1)).unwrap();
            assert_eq!(sim.world.contracts[owned.index()].fee, price);
        }
    }
}

#[test]
fn no_player_takes_the_wages_of_all_the_others() {
    let mut w = world_on(d(2026, 7, 10));
    w.account_mut(A).wage_budget = 20_000;
    let squad = squad(&w, A);
    assert_eq!(squad.wage(&w, 170), 4_000);
    assert!(squad.wage(&w, 100) < 1_000);
}

#[test]
fn a_club_that_pays_too_much_offers_its_dearest_players() {
    let mut w = world_on(d(2026, 7, 10));
    let star = player(&w, A, Status::Key);
    let on_offer = |w: &World| {
        let all = offered(w, A, w.meta.today.add_days(1));
        all.iter().any(|o| o.person == star.person)
    };
    assert!(!on_offer(&w));
    w.contracts[star.contract.index()].weekly_wage *= 2;
    w.account_mut(A).wage_budget = squad(&w, A).bill;
    assert!(!on_offer(&w), "il reste dans son budget");
    w.account_mut(A).wage_budget -= 1;
    assert!(on_offer(&w));
    // or simply too good for what it can pay
    w.contracts[star.contract.index()].weekly_wage = 1;
    w.account_mut(A).wage_budget = squad(&w, A).bill / 2;
    assert!(star.ability > squad(&w, A).target && on_offer(&w));
}

#[test]
fn a_club_that_pays_too_much_sells_before_it_can_sign_anyone() {
    // how many can leave a squad of this size when it pays this much over its budget
    let spared = |size: usize, over: i64| {
        let mut w = world_on(d(2026, 7, 10));
        for m in &squad(&w, A).members[size..] {
            w.contracts[m.contract.index()].end = w.meta.today;
        }
        w.account_mut(A).wage_budget = squad(&w, A).bill - over;
        let s = squad(&w, A);
        assert_eq!(s.members.len(), size);
        s.members.iter().filter(|m| s.can_spare(&w, m)).count()
    };
    let least = usize::from(demo().rules.market.squad[0]);
    assert_eq!(spared(least, 0), 0);
    // it finds others for less once they are gone, but never goes without a team
    assert!(spared(least, 1) > 0 && spared(MATCH_SQUAD, 1) > 0);
    assert_eq!(spared(MATCH_SQUAD - 3, 1), 0);
}

#[test]
fn a_loan_ends_in_a_sale_when_it_must_or_when_the_club_wants_it() {
    let owner = |sim: &Simulation, m: &Member| {
        let c = sim.world.owner_contract(m.person, d(2027, 7, 1)).unwrap();
        (sim.world.club_of(c), sim.world.contracts[c.index()].fee)
    };
    let (sim, m) = after_loan(ClauseKind::Obligation(50_000), false);
    assert_eq!(owner(&sim, &m), (B, 50_000));
    let (sim, m) = after_loan(ClauseKind::Option(50_000), true);
    assert_eq!(owner(&sim, &m), (B, 50_000));
    // too dear for what it can spend
    let (sim, m) = after_loan(ClauseKind::Option(2_000_000_000), true);
    assert_eq!(owner(&sim, &m).0, A);
    assert_eq!(sim.world.validate(), Ok(()));
}

#[test]
fn a_fee_is_shared_without_a_penny_lost() {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Key);
    w.persons[m.person.index()].birth = d(2004, 1, 1);
    let first = w.contracts_of_person(m.person)[0];
    let trained = w.contracts[first.index()].start;
    // three years at C before
    w.add_contract(Contract {
        person: m.person,
        team: w.senior_team(C),
        start: trained.add_days(-3 * 365),
        end: trained.add_days(-1),
        weekly_wage: 100,
        kind: ContractKind::Permanent,
        fee: 0,
    });
    w.add_clause(m.contract, ClauseKind::SellOn { share: 200, to: C });
    let mut sim = Simulation::new(w);
    let fee = 9_000_001;
    pay_fee(&mut sim, B, m.contract, m.person, fee);
    let w = sim.world();
    let line = |club, line| w.account(club).line(line);
    let later = |to: ClubId, line| -> i64 {
        let of = w.payments.iter().filter(|p| p.payer == B && p.payee == to);
        of.filter(|p| p.line == line)
            .map(|p| i64::from(p.amount))
            .sum()
    };
    let got = |club, what| line(club, what) + later(club, what);
    let (sale, part) = (got(A, Line::Sales), got(C, Line::Sales));
    let solidarity = got(C, Line::Solidarity);
    assert_eq!(part, 1_800_000);
    // three years after his 16th birthday: 10 % each of the 5 %
    assert!((125_000..=135_000).contains(&solidarity), "{solidarity}");
    assert_eq!(sale + part + solidarity, fee);
    let paid: i64 = w.payments.iter().map(|p| i64::from(p.amount)).sum();
    assert_eq!(line(B, Line::Purchases), paid - fee);
    // a third now, the rest over the next two years
    assert!((sale / 3 - 1..=sale / 3 + 1).contains(&line(A, Line::Sales)));
    let dues: Vec<Date> = w.payments.iter().map(|p| p.due).collect();
    assert!(dues.contains(&d(2027, 7, 31)) && dues.contains(&d(2028, 7, 31)));
}

#[test]
fn a_deal_no_longer_stands_once_another_club_has_the_player() {
    let mut w = world_on(d(2026, 7, 10));
    buyer(&mut w, B);
    buyer(&mut w, C);
    let m = player(&w, A, Status::Rotation);
    let (first, second) = (
        deal(&w, B, &m, ContractKind::Permanent, 1_000),
        deal(&w, C, &m, ContractKind::Permanent, 2_000),
    );
    assert!(stands(&w, &first) && stands(&w, &second));
    let mut sim = Simulation::new(w);
    conclude(&mut sim, &first);
    assert!(!stands(&sim.world, &second));
    let w = sim.world();
    let new = w.owner_contract(m.person, first.start).unwrap();
    assert_eq!(w.club_of(new), B);
    assert_eq!(w.contracts[m.contract.index()].end, w.meta.today);
    assert!(w.account(B).transfer_budget < 1_000_000_000 - 1_000);
    assert_eq!(w.validate(), Ok(()));
    // nor when the buyer may sign no one
    let mut w = world_on(d(2026, 7, 10));
    buyer(&mut w, B);
    w.sanctions.push(Sanction {
        club: B,
        season: w.account(B).season,
        on: w.meta.today,
        penalty: Penalty::Embargo(w.meta.today),
        breach: Breach::Losses {
            lost: 2,
            allowed: 1,
        },
    });
    assert!(!stands(&w, &first));
}

#[test]
fn a_player_changes_club_twice_a_season_at_most() {
    let mut w = world_on(d(2027, 1, 10));
    buyer(&mut w, B);
    let m = player(&w, A, Status::Rotation);
    let deal = deal(&w, B, &m, ContractKind::Permanent, 1_000);
    assert!(stands(&w, &deal));
    let start = w.contracts[m.contract.index()].start;
    w.contracts[m.contract.index()].start = d(2027, 1, 1);
    for (club, from, to) in [
        (C, start, d(2026, 7, 10)),
        (ClubId(3), d(2026, 7, 11), d(2026, 12, 31)),
    ] {
        w.add_contract(Contract {
            person: m.person,
            team: w.senior_team(club),
            start: from,
            end: to,
            weekly_wage: 100,
            kind: ContractKind::Permanent,
            fee: 0,
        });
    }
    assert!(!stands(&w, &deal), "un quatrième club");
}

#[test]
fn a_reserve_team_has_few_players_over_its_age() {
    let mut w = world_on(d(2026, 8, 31));
    let profile = usize::from(w.nations[0].profile);
    let rules = w.rules.profiles[profile].registration.as_mut().unwrap();
    rules.reserves = Some(ReserveAge {
        free_age: 22,
        over: 3,
    });
    let members = squad(&w, A).members;
    let born = |w: &mut World, m: &Member, birth| w.persons[m.person.index()].birth = birth;
    // one is 23 the day the season starts, the others the day after
    let (old, young) = (d(2003, 7, 1), d(2003, 7, 2));
    for (i, m) in members.iter().enumerate() {
        born(&mut w, m, if i < 5 { old } else { young });
    }
    let older = |w: &World| {
        let squad = squad(w, A);
        squad.members.iter().filter(|m| m.registered).count()
    };
    let start = d(2027, 7, 1);
    let longest = |w: &World, m: &Member| Squad::new(w, A, start).longest(w, m.person, start);
    // the same players in a team that is nobody's reserves
    assert_eq!(older(&w), members.len());
    let usual = longest(&w, &members[6]);
    w.clubs[A.index()].parent = Some(B);
    assert_eq!(older(&w), 5);
    born(&mut w, &members[6], d(2005, 8, 1));
    assert!(usual > 2);
    assert_eq!(longest(&w, &members[6]), 2, "21 puis 22 ans");
    assert!(!squad(&w, A).can_register(&w, members[0].person, d(2026, 9, 1)));
    assert!(squad(&w, A).can_register(&w, members[7].person, d(2026, 9, 1)));
    let mut sim = Simulation::new(w);
    trim(&mut sim, A);
    let w = sim.world();
    assert_eq!(older(w), 3);
    assert_eq!(squad(w, A).members.len(), members.len() - 2);
}

#[test]
fn a_club_with_too_many_players_lets_the_weakest_go() {
    let mut w = world_on(d(2026, 8, 31));
    let free: Vec<PersonId> = (0..w.persons.len())
        .map(PersonId::from_index)
        .filter(|p| w.persons[p.index()].is_player())
        .filter(|p| w.owner_contract(*p, w.meta.today).is_none())
        .take(12)
        .collect();
    for &person in &free {
        w.persons[person.index()].birth = d(2000, 1, 1);
        w.add_contract(Contract {
            person,
            team: w.senior_team(A),
            start: d(2026, 8, 1),
            end: d(2027, 6, 30),
            weekly_wage: 100,
            kind: ContractKind::Permanent,
            fee: 0,
        });
    }
    let count = |w: &World| {
        let s = squad(w, A);
        let of = |f: fn(&Member) -> bool| s.members.iter().filter(|m| f(m)).count();
        (of(|m| m.registered), of(|m| m.foreign))
    };
    assert!(count(&w).0 > 25);
    let mut sim = Simulation::new(w);
    trim(&mut sim, A);
    let w = sim.world();
    let (registered, foreign) = count(w);
    assert!(registered == 25 && foreign <= 17, "{registered} {foreign}");
    assert!(w.account(A).line(Line::Severance) < 0);
    // the best are still there
    let best = squad(w, A).members.iter().map(|m| m.ability).max();
    assert_eq!(
        best,
        squad(&demo(), A).members.iter().map(|m| m.ability).max()
    );
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn wages_follow_the_division_and_a_loan_never_costs_more_than_the_wage() {
    let mut w = world_on(d(2026, 7, 10));
    let m = player(&w, A, Status::Rotation);
    w.contracts[m.contract.index()].weekly_wage = 1_000;
    let loan = w.add_contract(Contract {
        person: m.person,
        team: w.senior_team(B),
        start: d(2026, 7, 11),
        end: d(2027, 6, 30),
        weekly_wage: 900,
        kind: ContractKind::Loan,
        fee: 0,
    });
    let mut sim = Simulation::new(w);
    change_wages(&mut sim, A, -300);
    assert_eq!(sim.world.contracts[m.contract.index()].weekly_wage, 700);
    assert_eq!(sim.world.contracts[loan.index()].weekly_wage, 700);
    change_wages(&mut sim, A, 200);
    assert_eq!(sim.world.contracts[m.contract.index()].weekly_wage, 840);
}

#[test]
fn a_window_is_the_same_on_any_number_of_threads_and_after_a_reload() {
    let start = || new_game(&GenParams::preset(WorldSize::Demo), rules(), 3).unwrap();
    let (mut one, mut many) = (start().with_threads(1), start().with_threads(8));
    let middle = d(2026, 7, 25);
    one.advance_until(middle);
    many.advance_until(middle);
    assert_eq!(to_bytes(&one.world), to_bytes(&many.world));
    let signed = |w: &World| {
        let new = w.contracts.iter().filter(|c| c.start > d(2026, 7, 1));
        new.count()
    };
    assert!(signed(&one.world) > 5, "{}", signed(&one.world));
    let mut again = Simulation::new(ofm_world::from_bytes(&to_bytes(&one.world)).unwrap());
    assert_eq!(again.agenda, one.agenda);
    // past the end of the window
    again.advance_until(d(2026, 9, 5));
    one.advance_until(d(2026, 9, 5));
    assert_eq!(to_bytes(&again.world), to_bytes(&one.world));
    assert_eq!(again.agenda, one.agenda);
    let w = &one.world;
    assert!(transfer_window(w, NationId(0), w.meta.today).is_none());
    for c in (0..w.clubs.len()).map(ClubId::from_index) {
        let (s, limits) = (squad(w, c), profile(w, NationId(0)).registration());
        let registered = s.members.iter().filter(|m| m.registered).count();
        assert!(
            registered <= usize::from(limits.squad),
            "{c:?} {registered}"
        );
    }
}

/// A human in charge of the club, its transfers included.
fn human(w: &mut World, club: ClubId) -> usize {
    let (coach, _) = w.head_coach(club, w.meta.today).unwrap();
    w.managers.push(ofm_world::Manager {
        recruits: true,
        ..ofm_world::Manager::new(coach)
    });
    w.managers.len() - 1
}

fn cash(w: &World) -> i64 {
    (0..w.clubs.len())
        .map(|c| w.account(ClubId::from_index(c)).cash())
        .sum()
}

#[test]
fn a_human_buys_a_player_once_his_club_then_he_agree() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Rotation);
    buyer(&mut w, B);
    let me = human(&mut w, B);
    let mut open = w.clone();
    no_secrets(&mut open);
    let q = quote(&open, B, him.person).unwrap();
    assert_eq!((q.way, q.start), (Way::Now, d(2026, 7, 11)));
    let price = q.price.unwrap();
    let offer = |fee: i64, wage: i64, seasons| {
        Intent::Offer(Proposal {
            person: him.person,
            loan: false,
            fee: fee as u32,
            wage: wage as u32,
            seasons,
        })
    };
    let mut sim = Simulation::new(w);
    let before = cash(sim.world());
    // his club says a little more than it wants
    let low = sim.submit(me, offer(price / 2, q.wage * 2, 2));
    let Ok(Reaction::Failed(TalkEnd::TooExpensive { asked, offered })) = low else {
        panic!("{low:?}");
    };
    assert_eq!((i64::from(asked), i64::from(offered)), (price, price / 2));
    let poor = sim.submit(me, offer(price, q.wage / 2, 2));
    assert!(matches!(poor, Ok(Reaction::Failed(TalkEnd::Declined(m))) if m.wage < 0));
    assert_eq!(
        sim.submit(me, offer(price, q.wage, 9)),
        Err(Refusal::TooLong(q.seasons))
    );
    assert_eq!(
        sim.submit(me, offer(price, 1, 1)),
        Err(Refusal::TooLittle(LEAST_WAGE))
    );
    let too_dear = sim.submit(me, offer(4_000_000_000, q.wage, 1));
    assert_eq!(too_dear, Err(Refusal::Barred(Barrier::Budget)));
    let budget = sim.world().account(B).transfer_budget;
    let done = sim.submit(me, offer(price * 95 / 100, q.wage * 3 / 2, 2));
    assert_eq!(done, Ok(Reaction::Signed(q.start)), "{q:?}");
    let w = sim.world();
    let c = w.owner_contract(him.person, q.start).unwrap();
    assert_eq!(w.club_of(c), B);
    assert_eq!(i64::from(w.contracts[c.index()].fee), price * 95 / 100);
    assert!(w.account(B).transfer_budget < budget - price * 9 / 10);
    // what one pays another receives; the agents keep theirs
    let agents = w.account(B).line(Line::Agents);
    let owed: i64 = (w.payments.iter()).map(|p| i64::from(p.amount)).sum();
    assert!(agents < 0 && owed >= 0);
    assert_eq!(cash(w), before + agents);
    assert_eq!(w.validate(), Ok(()));
    let again = sim.submit(me, offer(price, q.wage, 1));
    assert_eq!(again, Err(Refusal::Barred(Barrier::Own)));
}

#[test]
fn no_one_listens_any_more_after_three_failures() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Key);
    buyer(&mut w, B);
    let me = human(&mut w, B);
    let mut sim = Simulation::new(w);
    let offer = Intent::Offer(Proposal {
        person: him.person,
        loan: false,
        fee: 1,
        wage: 5_000,
        seasons: 1,
    });
    for _ in 0..3 {
        assert!(matches!(sim.submit(me, offer), Ok(Reaction::Failed(_))));
    }
    assert_eq!(sim.submit(me, offer), Err(Refusal::TooSoon(31)));
    let loan = Intent::Offer(Proposal {
        person: him.person,
        loan: true,
        fee: 0,
        wage: 5_000,
        seasons: 1,
    });
    assert_eq!(sim.submit(me, loan), Err(Refusal::TooSoon(31)));
}

#[test]
fn a_human_borrows_signs_a_free_player_and_one_for_next_season() {
    let mut w = world_on(d(2026, 7, 10));
    buyer(&mut w, B);
    let me = human(&mut w, B);
    let surplus = player(&w, A, Status::Rotation);
    w.persons[surplus.person.index()].birth = d(2006, 1, 1);
    let free = player(&w, C, Status::Rotation);
    let today = w.meta.today;
    w.contracts[free.contract.index()].end = today.add_days(-1);
    let mut sim = Simulation::new(w);
    let offer = |person, loan, wage: i64| {
        Intent::Offer(Proposal {
            person,
            loan,
            fee: 0,
            wage: wage as u32,
            seasons: 1,
        })
    };
    let paid = i64::from(sim.world().contracts[surplus.contract.index()].weekly_wage);
    let few = sim.submit(me, offer(surplus.person, true, paid / 3));
    assert_eq!(few, Err(Refusal::TooLittle(paid / 2)));
    assert!(quote(sim.world(), B, surplus.person).unwrap().loan);
    // a small club to a bigger one: he comes; and no one is ever bound to buy him
    sim.world.clubs[A.index()].reputation = 1_000;
    let done = sim.submit(me, offer(surplus.person, true, paid));
    assert_eq!(done, Ok(Reaction::Signed(today.add_days(1))));
    let loan = sim
        .world()
        .loan_of(surplus.person, today.add_days(1))
        .unwrap();
    let bound = |c: &ofm_world::Clause| matches!(c.kind, ClauseKind::Obligation(_));
    assert!(!sim.world().clauses_of(loan).iter().any(bound));

    let q = quote(sim.world(), B, free.person).unwrap();
    assert_eq!((q.way, q.price), (Way::Free, None));
    let done = sim.submit(me, offer(free.person, false, q.wage * 2));
    assert_eq!(done, Ok(Reaction::Signed(today.add_days(1))));

    // out of the window: only the free players, and those at the end of their contract
    let mut w = world_on(d(2027, 3, 10));
    buyer(&mut w, B);
    let me = human(&mut w, B);
    let him = player(&w, A, Status::Rotation);
    assert_eq!(quote(&w, B, him.person), Err(Barrier::Closed));
    let end = contract_end(&w, NationId(0), w.meta.today, 1);
    w.contracts[him.contract.index()].end = end;
    w.clubs[A.index()].reputation = 1_000;
    let q = quote(&w, B, him.person).unwrap();
    assert_eq!((q.way, q.start), (Way::Later, end.add_days(1)));
    let mut sim = Simulation::new(w);
    let done = sim.submit(me, offer(him.person, false, q.wage * 2));
    assert_eq!(done, Ok(Reaction::Signed(end.add_days(1))));
    assert_eq!(sim.world().club_on(him.person, end), Some(A));
    assert_eq!(sim.world().club_on(him.person, end.add_days(1)), Some(B));
}

#[test]
fn a_human_answers_the_offers_for_his_players() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Key);
    buyer(&mut w, B);
    buyer(&mut w, C);
    let me = human(&mut w, A);
    let offer = |w: &World, club| deal(w, club, &him, ContractKind::Permanent, 1_000_000);
    let (b, c) = (offer(&w, B), offer(&w, C));
    // his only good player: his club would not sell him, a human may
    assert_eq!(super::deal::barrier(&w, &b), None);
    assert!(leaves_to_him(&mut w, &b) && leaves_to_him(&mut w, &b) && leaves_to_him(&mut w, &c));
    assert_eq!(w.managers[me].bids.len(), 2);
    let released = Deal {
        released: true,
        ..b.clone()
    };
    assert!(
        !leaves_to_him(&mut w, &released),
        "une clause se paie sans son avis"
    );
    let answer = |club, reply| Intent::Reply {
        club,
        player: him.person,
        reply,
    };
    let mut sim = Simulation::new(w);
    assert_eq!(
        sim.submit(me, answer(ClubId(3), Reply::Accept)),
        Err(Refusal::NoBid)
    );
    let mood = sim.world().persons[him.person.index()].mood;
    assert_eq!(
        sim.submit(me, answer(C, Reply::Refuse)),
        Ok(Reaction::Noted)
    );
    assert_eq!(sim.world().persons[him.person.index()].mood, mood);
    assert!(refused(sim.world()).contains(&(C, him.person)));
    // a club that sees no profit in it does not come back at any price
    let mut other = Simulation::new(sim.world().clone());
    let greedy = other.submit(me, answer(B, Reply::Ask(900_000_000)));
    assert!(matches!(
        greedy,
        Ok(Reaction::Failed(TalkEnd::TooExpensive { .. }))
    ));
    assert!(other.world().managers[me].bids.is_empty());
    let day = other.world().meta.today;
    let price = value(other.world(), him.person, day).max(1_000_000) as u32;
    other.world.managers[me].bids = sim.world().managers[me].bids.clone();
    assert_eq!(
        other.submit(me, answer(B, Reply::Ask(price))),
        Ok(Reaction::Sold)
    );
    let sold = other
        .world()
        .owner_contract(him.person, day.add_days(1))
        .unwrap();
    assert_eq!(other.world().contracts[sold.index()].fee, price);

    assert_eq!(sim.submit(me, answer(B, Reply::Accept)), Ok(Reaction::Sold));
    let w = sim.world();
    assert_eq!(w.club_on(him.person, day.add_days(1)), Some(B));
    assert!(w.managers[me].bids.is_empty() && w.validate() == Ok(()));
}

#[test]
fn an_offer_for_the_player_of_another_human_waits_for_his_answer() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Key);
    buyer(&mut w, B);
    let (seller, me) = (human(&mut w, A), human(&mut w, B));
    let today = w.meta.today;
    let until = today.add_days(w.rules.market.human.days.into());
    let mut sim = Simulation::new(w);
    let q = quote(sim.world(), B, him.person).unwrap();
    assert!(q.human && q.loan);
    let offer = |fee| {
        Intent::Offer(Proposal {
            person: him.person,
            loan: false,
            fee,
            wage: q.wage as u32 * 2,
            seasons: 2,
        })
    };
    let answer = |reply| Intent::Reply {
        club: B,
        player: him.person,
        reply,
    };
    // he alone judges the price, and a new offer takes the place of the last
    for fee in [5, 700_000] {
        assert_eq!(sim.submit(me, offer(fee)), Ok(Reaction::Sent(until)));
        let bids = &sim.world().managers[seller].bids;
        assert_eq!((bids.len(), bids[0].fee, bids[0].club), (1, fee, B));
    }
    assert_eq!(sim.world().club_on(him.person, today.add_days(1)), Some(A));

    // he names his price as often as he likes: the other is told, and comes back
    for _ in 0..5 {
        assert_eq!(
            sim.submit(seller, answer(Reply::Ask(900_000))),
            Ok(Reaction::Passed)
        );
        let end = TalkEnd::TooExpensive {
            asked: 900_000,
            offered: 700_000,
        };
        assert_eq!(sim.world().talks.last().unwrap().end, end);
        assert!(sim.world().managers[seller].bids.is_empty());
        assert_eq!(sim.submit(me, offer(700_000)), Ok(Reaction::Sent(until)));
    }
    let mut told = sim.world().clone();
    told.meta.today = today.add_days(1);
    let news = crate::stops(&told, B);
    let answered = news.iter().find(|n| n.story == ofm_rules::Story::Answered);
    assert_eq!(answered.unwrap().person, Some(him.person));
    assert!(
        crate::news(&told, A)
            .iter()
            .all(|n| n.story != ofm_rules::Story::Answered)
    );

    // a third club is out once he is sold
    let third = human(&mut sim.world, C);
    buyer(&mut sim.world, C);
    assert_eq!(sim.submit(third, offer(1)), Ok(Reaction::Sent(until)));
    assert_eq!(sim.submit(me, offer(900_000)), Ok(Reaction::Sent(until)));
    assert_eq!(
        sim.submit(seller, answer(Reply::Accept)),
        Ok(Reaction::Sold)
    );
    let w = sim.world();
    let sold = w.owner_contract(him.person, today.add_days(1)).unwrap();
    let c = &w.contracts[sold.index()];
    assert_eq!(
        (w.club_of(sold), c.fee, c.weekly_wage),
        (B, 900_000, q.wage as u32 * 2)
    );
    let last = w.talks.iter().rev().find(|t| t.club == C).unwrap();
    assert_eq!(last.end, TalkEnd::ChoseAnother);
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn a_human_who_leaves_his_transfers_to_others_answers_at_once_and_tells_who_waited() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Key);
    buyer(&mut w, B);
    let (seller, me) = (human(&mut w, A), human(&mut w, B));
    let mut sim = Simulation::new(w);
    let wage = quote(sim.world(), B, him.person).unwrap().wage as u32 * 2;
    let offer = Intent::Offer(Proposal {
        person: him.person,
        loan: false,
        fee: 1,
        wage,
        seasons: 2,
    });
    assert!(matches!(sim.submit(me, offer), Ok(Reaction::Sent(_))));
    assert_eq!(
        sim.submit(seller, Intent::Recruit(false)),
        Ok(Reaction::Noted)
    );
    let last = *sim.world().talks.last().unwrap();
    assert_eq!((last.club, last.end), (B, TalkEnd::NotForSale));
    assert!(!quote(sim.world(), B, him.person).unwrap().human);
    assert!(!matches!(sim.submit(me, offer), Ok(Reaction::Sent(_))));
}

#[test]
fn a_buyer_who_cannot_pay_any_more_withdraws() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Key);
    buyer(&mut w, B);
    let me = human(&mut w, A);
    let offer = deal(&w, B, &him, ContractKind::Permanent, 1_000_000);
    assert!(leaves_to_him(&mut w, &offer));
    w.account_mut(B).transfer_budget = 0;
    let mut sim = Simulation::new(w);
    let yes = Intent::Reply {
        club: B,
        player: him.person,
        reply: Reply::Accept,
    };
    assert_eq!(
        sim.submit(me, yes),
        Ok(Reaction::Withdrawn(Barrier::Budget))
    );
    let w = sim.world();
    assert!(w.managers[me].bids.is_empty());
    assert_eq!(w.club_on(him.person, d(2026, 7, 11)), Some(A));
}

#[test]
fn an_offer_left_without_an_answer_expires_and_a_player_kept_from_a_big_club_minds() {
    let mut w = world_on(d(2026, 7, 10));
    let him = player(&w, A, Status::Key);
    buyer(&mut w, B);
    let me = human(&mut w, A);
    let mut d = deal(&w, B, &him, ContractKind::Permanent, 1_000_000);
    d.marks.level = 25;
    assert!(leaves_to_him(&mut w, &d));
    let mut expired = w.clone();
    expired.meta.today = w.managers[me].bids[0].until;
    expire(&mut expired);
    assert_eq!(expired.managers[me].bids.len(), 1);
    expired.meta.today = expired.meta.today.add_days(1);
    expire(&mut expired);
    assert!(expired.managers[me].bids.is_empty());
    assert_eq!(expired.talks.last().unwrap().end, TalkEnd::NotForSale);

    let mood = w.persons[him.person.index()].mood;
    let mut sim = Simulation::new(w);
    let no = Intent::Reply {
        club: B,
        player: him.person,
        reply: Reply::Refuse,
    };
    assert_eq!(sim.submit(me, no), Ok(Reaction::Noted));
    assert!(sim.world().persons[him.person.index()].mood < mood);
    assert!(
        sim.world()
            .has_episode(him.person, ofm_world::Cause::Blocked)
    );
}

#[test]
fn a_human_extends_and_breaks_contracts() {
    let mut w = world_on(d(2026, 10, 10));
    let him = player(&w, A, Status::Key);
    let season_end = contract_end(&w, NationId(0), w.meta.today, 1);
    w.contracts[him.contract.index()].end = season_end;
    buyer(&mut w, A);
    let me = human(&mut w, A);
    let (wage, most) = extension(&w, A, him.person).unwrap();
    assert!(wage > 0 && most > 0);
    let extend = |wage: i64, seasons| Intent::Extend {
        player: him.person,
        wage: wage as u32,
        seasons,
    };
    let mut sim = Simulation::new(w);
    let little = sim.submit(me, extend(wage / 2, 1));
    assert!(matches!(little, Ok(Reaction::Failed(TalkEnd::Declined(_)))));
    assert_eq!(
        sim.submit(me, extend(wage, most + 1)),
        Err(Refusal::TooLong(most))
    );
    let done = sim.submit(me, extend(wage * 3 / 2, most));
    let end = contract_end(
        sim.world(),
        NationId(0),
        season_end.add_days(1),
        most.into(),
    );
    assert_eq!(done, Ok(Reaction::Extended(end)));
    let c = &sim.world().contracts[him.contract.index()];
    assert_eq!((c.end, i64::from(c.weekly_wage)), (end, wage * 3 / 2));

    let cost = release_cost(sim.world(), him.contract);
    let paid = sim.world().account(A).line(Line::Severance);
    assert_eq!(
        sim.submit(me, Intent::Release(him.person)),
        Ok(Reaction::Freed(cost))
    );
    let w = sim.world();
    assert_eq!(w.account(A).line(Line::Severance), paid - cost);
    assert_eq!(w.club_on(him.person, w.meta.today.add_days(1)), None);
    assert_eq!(
        sim.submit(
            me,
            Intent::Release(player(sim.world(), B, Status::Key).person)
        ),
        Err(Refusal::NotHisPlayer)
    );
}

#[test]
fn a_club_whose_coach_recruits_buys_and_sells_nothing_on_its_own() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let me = sim.take_charge(A, ("Alex", "Martin"), None).unwrap();
    sim.submit(me, Intent::Recruit(true)).unwrap_err(); // he starts tomorrow
    sim.advance_day();
    assert_eq!(sim.submit(me, Intent::Recruit(true)), Ok(Reaction::Noted));
    let w = sim.world();
    let start = w.meta.today;
    let regular = |w: &World| -> Vec<PersonId> {
        let s = Squad::new(w, A, w.meta.today.add_days(1));
        let mut all: Vec<PersonId> = s.members.iter().map(|m| m.person).collect();
        all.sort_unstable();
        all
    };
    let before = regular(w);
    // two players for sale: one at a bargain, one on loan
    let squad = squad(w, A);
    let lent = (squad.members.iter())
        .filter(|m| w.contracts[m.contract.index()].end > contract_end(w, NationId(0), start, 1))
        .map(|m| m.person);
    let listed: Vec<PersonId> = lent.take(4).collect();
    for (i, p) in listed.iter().enumerate() {
        let price = (i < 3).then_some((value(sim.world(), *p, start) / 2).max(1) as u32);
        let list = Intent::List { player: *p, price };
        assert_eq!(sim.submit(me, list), Ok(Reaction::Noted));
    }
    let mut seen = Vec::new();
    while sim.world().meta.today < d(2026, 9, 5) {
        sim.advance_day();
        seen.extend(
            sim.world().managers[me]
                .bids
                .iter()
                .map(|b| (b.club, b.person, b.on)),
        );
    }
    seen.sort_unstable();
    seen.dedup();
    assert!(!seen.is_empty(), "aucune offre pour des joueurs bradés");
    let w = sim.world();
    let trimmed = regular(w);
    assert!(
        trimmed.iter().all(|p| before.contains(p)),
        "un achat sans son accord"
    );
    let limit = profile(w, NationId(0)).registration().squad;
    assert!(trimmed.len() == before.len() || trimmed.len() >= usize::from(limit));
    assert_eq!(w.validate(), Ok(()));
}

/// The club plays this formation from now on.
fn plays(w: &mut World, club: ClubId, name: &str) {
    let formations = &w.rules.tactics.formations;
    let formation = formations.iter().position(|f| f.name == name).unwrap() as u8;
    let me = (w.manager_of(club)).unwrap_or_else(|| human(w, club));
    w.managers[me].plan = Some(ofm_world::Plan {
        formation,
        ..ofm_world::Plan::default()
    });
}

fn natural(w: &World, club: ClubId, at: Position) -> Vec<PersonId> {
    let all = squad(w, club).members.into_iter().map(|m| m.person);
    all.filter(|p| w.persons[p.index()].best_position() == at)
        .collect()
}

#[test]
fn a_club_looks_for_the_players_its_formation_asks_for() {
    let mut w = world_on(d(2026, 7, 10));
    let needs = |w: &World| {
        let all = squad(w, A).needs(w).into_iter();
        all.map(|n| n.position).collect::<Vec<_>>()
    };
    for (name, wanted, useless) in [
        ("4-4-2", Position::WideMid, Position::Winger),
        ("4-3-3", Position::Winger, Position::WideMid),
    ] {
        plays(&mut w, A, name);
        let mut open = w.clone();
        for at in [wanted, useless] {
            for p in natural(&open, A, at) {
                open.persons[p.index()].fit_from = d(2027, 7, 1);
            }
        }
        let needs = needs(&open);
        assert!(needs.contains(&wanted), "{name} : {needs:?}");
        assert!(!needs.contains(&useless), "{name} : {needs:?}");
    }
}

#[test]
fn a_player_counts_where_the_formation_has_a_place_for_him() {
    let mut w = world_on(d(2026, 7, 10));
    plays(&mut w, A, "4-4-2");
    let striker = natural(&w, A, Position::Striker)[0];
    // the best of all, wherever he plays
    let p = &mut w.persons[striker.index()];
    p.attrs = [20; Attr::COUNT];
    p.positions = [0; Position::COUNT];
    p.positions[Position::Winger as usize] = 20;
    let level = p.ability(&w.rules);
    let status = |w: &World| squad(w, A).status(striker);
    let place = |w: &World| squad(w, A).place(w, striker, level);
    let member = |w: &World| {
        let all = squad(w, A).members;
        *all.iter().find(|m| m.person == striker).unwrap()
    };
    // no winger in this formation, and he knows nothing else
    assert_eq!(
        (status(&w), place(&w)),
        (Some(Status::Surplus), Status::Surplus)
    );
    // he can help on the side of the midfield, less well than on the wing
    w.persons[striker.index()].positions[Position::WideMid as usize] = 10;
    let m = member(&w);
    assert_eq!((m.position, m.ability), (Position::WideMid, level));
    let loss = w.rules.matches.duel.unfamiliar_loss / 2.0;
    assert_eq!(m.here, (level as f32 * (1.0 - loss)) as i32);
    assert_eq!((status(&w), place(&w)), (Some(Status::Key), Status::Key));
    // another coach, and he is at home
    plays(&mut w, A, "4-3-3");
    let m = member(&w);
    assert_eq!((m.position, m.here), (Position::Winger, level));
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn a_player_is_judged_on_the_qualities_of_the_place_he_would_take() {
    let mut w = world_on(d(2026, 7, 10));
    plays(&mut w, A, "4-4-2");
    let id = natural(&w, A, Position::Striker)[0];
    let positions = w.rules.matches.positions.clone();
    let p = &mut w.persons[id.index()];
    for a in Attr::ALL {
        p.attrs[a as usize] = ((13_000 + positions.apart(Position::Winger, a)) / 1_000) as u8;
    }
    p.positions = [0; Position::COUNT];
    p.positions[Position::Winger as usize] = 20;
    let own = p.ability(&w.rules);
    // no winger in this formation
    let mut here = |at: Position| {
        w.persons[id.index()].positions = [0; Position::COUNT];
        w.persons[id.index()].positions[Position::Winger as usize] = 20;
        w.persons[id.index()].positions[at as usize] = 19;
        let all = squad(&w, A).members;
        let m = *all.iter().find(|m| m.person == id).unwrap();
        assert_eq!((m.position, m.ability), (at, own));
        m.here
    };
    let (side, back) = (here(Position::WideMid), here(Position::CentreBack));
    assert!(
        side > own - 8 && back < own - 15,
        "{own} : {side} sur le côté, {back} derrière"
    );
}

/// Everybody knows everything about everybody.
fn no_secrets(w: &mut World) {
    w.rules.scouting.margin = Curve(vec![[0, 0]]);
}

#[test]
fn a_club_pays_for_the_player_it_believes_in() {
    let mut w = world_on(d(2026, 7, 10));
    w.rules.scouting.margin = Curve(vec![[0, 40]]);
    w.rules.market.seller.key = 60_000; // no one will pay
    let mut open = w.clone();
    no_secrets(&mut open);
    let (mut more, mut less) = (0, 0);
    for owner in (0..12).map(ClubId) {
        let him = player(&w, owner, Status::Key).person;
        for club in (0..12).map(ClubId).filter(|c| *c != owner) {
            for w in [&mut w, &mut open] {
                buyer(w, club);
            }
            let most = |w: &World| match talk(w, club, him) {
                Err(TalkEnd::TooExpensive { offered, .. }) => offered,
                end => panic!("{end:?}"),
            };
            let truth = value(&w, him, w.meta.today);
            let believed = believed_value(&w, him, &Judge::before_an_offer(&w, club).of(him));
            assert_eq!(most(&w).cmp(&most(&open)), believed.cmp(&truth));
            more += usize::from(believed > truth);
            less += usize::from(believed < truth);
        }
    }
    assert!(more > 20 && less > 20, "{more} {less}");
}

/// A club that turns an offer down says its price: no need to guess it any more.
#[test]
fn a_price_once_told_is_known() {
    let mut w = world_on(d(2026, 7, 10));
    w.rules.scouting.margin = Curve(vec![[0, 40]]);
    let him = player(&w, A, Status::Rotation).person;
    buyer(&mut w, B);
    let me = human(&mut w, B);
    let guessed = quote(&w, B, him).unwrap();
    assert!(!guessed.told);
    let mut sim = Simulation::new(w);
    let offer = Proposal {
        person: him,
        loan: false,
        fee: 1,
        wage: 5_000,
        seasons: 2,
    };
    let end = sim.submit(me, Intent::Offer(offer)).unwrap();
    let Reaction::Failed(TalkEnd::TooExpensive { asked, .. }) = end else {
        panic!("{end:?}");
    };
    let q = quote(sim.world(), B, him).unwrap();
    assert!(q.told && q.price == Some(asked.into()), "{q:?} {asked}");
    assert_ne!(q.price, guessed.price);
}

#[test]
fn a_human_is_told_what_his_scouts_believe() {
    let mut w = world_on(d(2026, 7, 10));
    w.rules.scouting.margin = Curve(vec![[0, 40]]);
    let mut open = w.clone();
    no_secrets(&mut open);
    let (mut prices, mut wages, mut places) = (0, 0, 0);
    for owner in (0..12).map(ClubId).filter(|c| *c != B) {
        for him in squad(&w, owner).members.iter().step_by(4).map(|m| m.person) {
            let (Ok(told), Ok(truth)) = (quote(&w, B, him), quote(&open, B, him)) else {
                continue;
            };
            assert_eq!(told.price.is_some(), truth.price.is_some());
            prices += usize::from(told.price != truth.price);
            wages += usize::from(told.wage != truth.wage);
            places += usize::from(told.place != truth.place);
        }
    }
    assert!(
        prices > 5 && wages > 25 && places > 0,
        "{prices} {wages} {places}"
    );
}
