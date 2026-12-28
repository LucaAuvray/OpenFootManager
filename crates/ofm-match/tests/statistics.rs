//! The engine against the figures of real football: mass simulation of level teams, and the time
//! a match takes.

mod common;

use common::{Totals, fixture, mass, rules};
use ofm_match::{Engine, MatchInput};

fn within(totals: &Totals, name: &str, value: f64, low: f64, high: f64, misses: &mut Vec<String>) {
    eprintln!("{name:>30} {value:>9.3}   [{low} ; {high}]");
    if !(low..=high).contains(&value) {
        misses.push(format!("{name} : {value:.3} hors de [{low} ; {high}]"));
    }
    assert!(totals.matches > 0.0);
}

/// Targets of the design, §10. Teams of the same division: up to two levels apart.
#[test]
fn a_match_looks_like_a_real_one() {
    let rules = rules();
    let t = mass(&rules, 2_400, |seed| {
        let gap = (seed % 5) as i32 * 10 - 20;
        fixture(&rules, seed, 130 + gap / 2, 130 - gap / 2)
    });
    let mut misses = Vec::new();
    let mut mean = |name: &str, low: f64, high: f64| {
        within(&t, name, t.mean(name), low, high, &mut misses);
    };
    mean("goals", 2.4, 3.0);
    mean("shots", 21.0, 29.0);
    mean("on target", 7.0, 10.5);
    mean("corners", 8.0, 12.0);
    mean("fouls", 18.0, 28.0);
    mean("yellows", 3.0, 5.0);
    mean("reds", 0.1, 0.35);
    mean("penalties", 0.2, 0.4);
    mean("offsides", 2.5, 5.5);
    mean("passes", 750.0, 1_200.0);
    mean("throw-ins", 25.0, 50.0);
    mean("goal kicks", 9.0, 20.0);
    mean("in play", 50.0, 62.0);
    mean("changes", 6.0, 10.0);
    let mut share = |name: &str, part: &str, whole: &str, low: f64, high: f64| {
        within(&t, name, t.share(part, whole), low, high, &mut misses);
    };
    share("passes completed", "completed", "passes", 0.75, 0.88);
    share(
        "penalties scored",
        "penalties in",
        "penalty shots",
        0.72,
        0.84,
    );
    share(
        "shots from outside the area",
        "long shots",
        "shots",
        0.28,
        0.48,
    );
    share("goals per expected goal", "goals", "expected", 0.9, 1.1);
    share("headed goals", "headed goals", "goals", 0.1, 0.25);
    share(
        "goals after half-time",
        "second half goals",
        "goals",
        0.51,
        0.6,
    );
    share("assisted goals", "assisted", "goals", 0.55, 0.85);
    share("mean rating", "ratings", "lines", 6.3, 7.0);
    let hours = t.matches * 22.0 * 1.5;
    let injuries = t.sum("injuries") / hours * 1000.0;
    within(
        &t,
        "injuries per 1000 hours",
        injuries,
        15.0,
        40.0,
        &mut misses,
    );
    let (home, draw) = (t.mean("home wins"), t.mean("draws"));
    within(&t, "home wins", home, 0.4, 0.5, &mut misses);
    within(&t, "draws", draw, 0.22, 0.32, &mut misses);
    assert!(misses.is_empty(), "{misses:#?}");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget: release only")]
fn a_match_stays_within_its_budget() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let inputs: Vec<_> = (0..100).map(|s| fixture(&rules, s, 130, 130)).collect();
    // the fastest of three rounds: the other tests share the processor
    let round = || {
        let t = std::time::Instant::now();
        for input in &inputs {
            engine.play(input);
        }
        t.elapsed() / inputs.len() as u32
    };
    let each = std::iter::repeat_with(round).take(3).min().unwrap();
    eprintln!("{each:?} par match");
    assert!(each.as_millis() < 15, "{each:?}");
}

/// `[explain]` in `match.toml` says what the engine does.
#[test]
fn the_worth_of_each_cause_matches_the_engine() {
    let rules = rules();
    let lead = |home: i32, away: i32, change: fn(&mut MatchInput)| {
        let t = mass(&rules, 1_600, |seed| {
            let mut input = fixture(&rules, seed, home, away);
            input.neutral = true;
            change(&mut input);
            input
        });
        let (h, a) = (t.mean("home expected"), t.mean("away expected"));
        eprintln!("{home} contre {away} : {h:.2} - {a:.2}");
        h - a
    };
    let level = lead(145, 115, |_| {}) / 3.0;
    let ground = lead(130, 130, |i| i.neutral = false);

    let missing = lead(130, 130, |i| {
        i.teams[1].players.truncate(11);
        i.teams[1].players.pop();
    });
    let r = rules.matches.explain;
    for (name, measured, told) in [
        ("level", level, r.level),
        ("ground", ground, r.ground),
        ("missing", missing, r.missing),
    ] {
        eprintln!("explain.{name} : {measured:.2} mesuré, {told} dans les données");
        assert!((measured / f64::from(told) - 1.0).abs() < 0.25, "{name}");
    }
}
