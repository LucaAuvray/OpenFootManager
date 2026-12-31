//! Exit criterion of milestone 13 (SPEC §22): good players do not stay without a club, year after year.
#![cfg(not(debug_assertions))]

use std::cmp::Reverse;
use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::new_game;
use ofm_world::{GenParams, PersonId, World, WorldSize};

const SEEDS: [u64; 2] = [1, 2];
/// Years whose summer window is looked at once it is over.
const SUMMERS: std::ops::RangeInclusive<i32> = 2027..=2031;
/// Of so many of the best players, how many at most have no club.
const MOST: [(usize, usize); 3] = [(320, 3), (1_000, 10), (3_000, 90)];

fn without_a_club(w: &World) -> [usize; MOST.len()] {
    let mut players: Vec<PersonId> = (0..w.persons.len())
        .map(PersonId::from_index)
        .filter(|p| w.persons[p.index()].is_player())
        .collect();
    players.sort_unstable_by_key(|p| (Reverse(w.persons[p.index()].ability(&w.rules)), *p));
    let free = |p: &&PersonId| w.owner_contract(**p, w.meta.today).is_none();
    MOST.map(|(best, _)| players[..best].iter().filter(free).count())
}

#[test]
fn good_players_have_a_club_once_the_window_is_over() {
    let run = |seed| {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
        let rules = RuleSet::load_dir(Path::new(data)).expect("repository rules load");
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules, seed).unwrap();
        let summers = SUMMERS.map(|year| {
            sim.advance_until(Date::from_ymd(year, 9, 5).unwrap());
            (year, without_a_club(sim.world()))
        });
        let summers: Vec<_> = summers.collect();
        assert_eq!(sim.world().validate(), Ok(()));
        summers
    };
    let runs = SEEDS.map(|seed| thread::spawn(move || run(seed)));
    for (seed, handle) in SEEDS.into_iter().zip(runs) {
        for (year, free) in handle.join().expect("five seasons") {
            println!(
                "graine {seed}, septembre {year} : sans club parmi les 320, 1 000 et 3 000 meilleurs {free:?}"
            );
            for (n, (best, most)) in free.into_iter().zip(MOST) {
                assert!(n <= most, "{n} des {best} meilleurs");
            }
        }
    }
}
