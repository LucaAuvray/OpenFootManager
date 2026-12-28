//! Mass simulation of the match engine: `measure [matches] [home level] [away level]`, levels in
//! tenths. Prints the means per match; the settings are read from `data/` at each run.

#[path = "../tests/common/mod.rs"]
mod common;

use common::{fixture, mass, rules};
use ofm_match::Engine;
use std::time::Instant;

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    let count = args.first().map_or(2_000, |&n| n as u64);
    let home = args.get(1).map_or(130, |&n| n as i32);
    let away = args.get(2).map_or(home, |&n| n as i32);
    let rules = rules();

    let inputs: Vec<_> = (0..50).map(|s| fixture(&rules, s, home, away)).collect();
    let mut engine = Engine::new(&rules.matches);
    for input in &inputs {
        engine.play(input);
    }
    let t = Instant::now();
    let mut longest = 0;
    for input in &inputs {
        longest = longest.max(engine.play(input).events().len());
    }
    println!(
        "{:?} par match, {longest} événements au plus",
        t.elapsed() / 50
    );

    let totals = mass(&rules, count, |seed| fixture(&rules, seed, home, away));
    for (i, (name, _)) in totals.sums.iter().enumerate() {
        print!("{name:>22} {:>8.3}", totals.mean(name));
        if i % 4 == 3 {
            println!();
        }
    }
    println!();
    println!(
        "passes réussies {:.3}, prévues {:.3}, longueur {:.1} m, tirs à {:.1} m, penaltys {:.3}, note {:.2}, énergie {:.2}, km {:.1}, 2e mi-temps {:.3}",
        totals.share("completed", "passes"),
        totals.share("expected completion", "passes"),
        totals.share("pass metres", "passes"),
        totals.share("shot metres", "shots"),
        totals.share("penalties in", "penalty shots"),
        totals.share("ratings", "lines"),
        totals.share("energy left", "full games"),
        totals.share("kilometres", "runners"),
        totals.share("second half goals", "goals"),
    );
}
