//! Exit criterion of milestone 14 (SPEC §22): clubs pay the wages their budget allows, even after a relegation.
#![cfg(not(debug_assertions))]

use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::new_game;
use ofm_world::{ClubId, ContractKind, GenParams, World, WorldSize};

const SEEDS: [u64; 2] = [1, 2];
/// Years whose summer window is looked at once it is over.
const SUMMERS: std::ops::RangeInclusive<i32> = 2027..=2031;
/// Of all the clubs, how many at most, in thousandths, pay over 5 % then over 25 % more than their budget.
const MOST: [usize; 2] = [60, 15];
/// The same for those that have gone down since the year before, all these years together.
const MOST_RELEGATED: [usize; 2] = [120, 30];

/// What a club pays a week, in thousandths of its budget: a borrower pays its part of a wage, the lender the rest.
fn wages(w: &World, club: ClubId) -> i64 {
    let on = w.meta.today;
    let mut bill = 0;
    for &team in w.teams_of_club(club) {
        for &id in w.contracts_of_team(team) {
            let c = &w.contracts[id.index()];
            if !(c.start..=c.end).contains(&on) {
                continue;
            }
            bill += i64::from(c.weekly_wage);
            if c.kind == ContractKind::Permanent
                && let Some(loan) = w.loan_of(c.person, on)
            {
                bill -= i64::from(w.contracts[loan.index()].weekly_wage);
            }
        }
    }
    bill * 1_000 / w.account(club).wage_budget.max(1)
}

/// The division of each club.
fn tiers(w: &World) -> Vec<u8> {
    (0..w.clubs.len())
        .map(|c| {
            let team = w.senior_team(ClubId::from_index(c));
            let league = w.league_at(team, w.meta.today).expect("a league");
            w.competitions[w.editions[league.index()].competition.index()].tier
        })
        .collect()
}

/// How many of these clubs, in thousandths, pay over 5 % then over 25 % more than their budget.
fn heavy(bills: &[i64]) -> [usize; 2] {
    [1_050, 1_250].map(|limit| {
        let over = bills.iter().filter(|&&b| b > limit).count();
        over * 1_000 / bills.len().max(1)
    })
}

#[test]
fn clubs_pay_what_their_budget_allows() {
    let run = |seed| {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
        let rules = RuleSet::load_dir(Path::new(data)).expect("repository rules load");
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules, seed).unwrap();
        let (mut before, mut relegated) = (tiers(sim.world()), Vec::new());
        let summers = SUMMERS.map(|year| {
            sim.advance_until(Date::from_ymd(year, 9, 5).unwrap());
            let w = sim.world();
            let now = tiers(w);
            let bills = (0..w.clubs.len()).map(|c| wages(w, ClubId::from_index(c)));
            let bills: Vec<i64> = bills.collect();
            let down = (0..now.len()).filter(|&c| now[c] > before[c]);
            relegated.extend(down.map(|c| bills[c]));
            before = now;
            (year, heavy(&bills))
        });
        let summers: Vec<_> = summers.collect();
        assert_eq!(sim.world().validate(), Ok(()));
        (summers, relegated)
    };
    let runs = SEEDS.map(|seed| thread::spawn(move || run(seed)));
    for (seed, handle) in SEEDS.into_iter().zip(runs) {
        let (summers, relegated) = handle.join().expect("five seasons");
        let down = heavy(&relegated);
        println!(
            "graine {seed} : {} relégués, {down:?} ‰ paient plus de 5 % puis de 25 % de trop",
            relegated.len()
        );
        assert!(relegated.len() > 100);
        assert!(down.iter().zip(MOST_RELEGATED).all(|(&n, most)| n <= most));
        for (year, clubs) in summers {
            println!("graine {seed}, septembre {year} : {clubs:?} ‰ de tous les clubs");
            assert!(clubs.iter().zip(MOST).all(|(&n, most)| n <= most));
        }
    }
}
