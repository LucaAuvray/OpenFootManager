//! Exit criterion of milestone 15 (SPEC §22): players are made for the position they play, and stay so. What it is worth in a
//! match is checked by `ofm-match/tests/tactics.rs`.
#![cfg(not(debug_assertions))]

use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::{Attr, Position, RuleSet};
use ofm_sim::new_game;
use ofm_world::{ClubId, GenParams, Person, World, WorldSize};

const SEEDS: [u64; 2] = [1, 2];
/// Points of a quality that set two positions apart, at least, at the same level.
const APART: f64 = 4.0;
/// Tenths of a level between the players of a position and their squad, at most.
const LEVEL: f64 = 4.0;

/// Mean of a figure over the seniors of each position, less that of their squad.
fn by_position(w: &World, figure: impl Fn(&Person) -> f64) -> [f64; Position::COUNT] {
    let mut sums = [(0.0, 0.0); Position::COUNT];
    for c in (0..w.clubs.len()).map(ClubId::from_index) {
        let squad: Vec<(Position, f64)> = (w.squad_at(w.senior_team(c), w.meta.today))
            .map(|p| &w.persons[p.index()])
            .filter(|p| p.is_player())
            .map(|p| (p.best_position(), figure(p)))
            .collect();
        let mean = squad.iter().map(|p| p.1).sum::<f64>() / squad.len() as f64;
        for (at, value) in squad {
            let of = &mut sums[at as usize];
            *of = (of.0 + value - mean, of.1 + 1.0);
        }
    }
    sums.map(|(sum, count)| sum / count)
}

/// Checks a world and tells what it found.
fn check(w: &World) -> String {
    use Position::{CentreBack, Striker, Winger};
    let level = |p: &Person| f64::from(p.ability(&w.rules)) / 10.0;
    let gap = |a: Attr, better: Position, worse: Position| {
        let of = by_position(w, |p| f64::from(p.attr(a)) - level(p));
        of[better as usize] - of[worse as usize]
    };
    let tackling = gap(Attr::Tackling, CentreBack, Striker);
    let marking = gap(Attr::Marking, CentreBack, Striker);
    let shooting = gap(Attr::Shooting, Striker, CentreBack);
    let pace = gap(Attr::Pace, Winger, CentreBack);
    let height = by_position(w, |p| p.height_cm.into());
    let taller = height[CentreBack as usize] - height[Winger as usize];
    let levels = by_position(w, |p| p.ability(&w.rules).into());
    let found = format!(
        "tacle {tackling:.1}, marquage {marking:.1}, tir {shooting:.1}, vitesse {pace:.1}, taille {taller:.1} cm ; \
         niveau par poste, en dixièmes : {levels:.1?}"
    );
    for gap in [tackling, marking, shooting] {
        assert!(gap >= APART, "{found}");
    }
    assert!(pace > 2.0 && taller > 7.0, "{found}");
    assert!(levels.iter().all(|l| l.abs() <= LEVEL), "{found}");
    found
}

#[test]
fn players_are_made_for_their_position_and_stay_so() {
    let run = |seed| {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
        let rules = RuleSet::load_dir(Path::new(data)).expect("repository rules load");
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules, seed).unwrap();
        println!("graine {seed}, à la création : {}", check(sim.world()));
        sim.advance_until(Date::from_ymd(2031, 9, 5).unwrap());
        println!(
            "graine {seed}, cinq saisons plus tard : {}",
            check(sim.world())
        );
        assert_eq!(sim.world().validate(), Ok(()));
    };
    let runs = SEEDS.map(|seed| thread::spawn(move || run(seed)));
    for handle in runs {
        handle.join().expect("five seasons");
    }
}
