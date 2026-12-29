//! The engine against the figures of real football: mass simulation of level teams, and the time
//! a match takes.

mod common;

use common::{Totals, fixture, mass, rules};
use ofm_match::{Engine, MatchInput, Report, TieInput};
use ofm_rules::Tie;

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
    mean("half-time changes", 0.2, 1.4);
    mean("substitutes taken off", 0.0, 0.05);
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
    share("goals of strikers", "goals of strikers", "goals", 0.3, 0.5);
    share(
        "goals of defenders",
        "goals of defenders",
        "goals",
        0.07,
        0.16,
    );
    share(
        "goals of wide players",
        "goals of wide players",
        "goals",
        0.15,
        0.35,
    );
    share(
        "goals of midfielders",
        "goals of midfielders",
        "goals",
        0.12,
        0.3,
    );
    share(
        "minutes of a starter",
        "starter minutes",
        "starters",
        76.0,
        84.0,
    );
    // a coach hardly ever breaks up his defence: he changes his wide players and his forwards
    share(
        "a centre-back is taken off",
        "centre-backs taken off",
        "centre-back places",
        0.03,
        0.15,
    );
    share(
        "a full-back is taken off",
        "full-backs taken off",
        "full-back places",
        0.2,
        0.38,
    );
    share(
        "another starter is taken off",
        "others taken off",
        "other places",
        0.4,
        0.6,
    );
    share(
        "minute of a change",
        "minutes of changes",
        "starters taken off",
        65.0,
        73.0,
    );
    share("mean rating", "ratings", "lines", 6.3, 7.0);
    share(
        "a striker is booked",
        "booked strikers",
        "strikers",
        0.05,
        0.18,
    );
    share("fouls of a striker", "striker fouls", "strikers", 0.4, 1.5);
    share(
        "a centre-back is booked",
        "booked centre-backs",
        "centre-backs",
        0.1,
        0.25,
    );
    share(
        "fouls of a centre-back",
        "centre-back fouls",
        "centre-backs",
        0.4,
        1.5,
    );
    share(
        "another starter is booked",
        "booked others",
        "other starters",
        0.1,
        0.25,
    );
    let booked = |line: &str, count: &str| t.sum(line) / t.sum(count);
    let (back, forward) = (
        booked("booked centre-backs", "centre-backs"),
        booked("booked strikers", "strikers"),
    );
    if back < forward {
        misses.push(format!(
            "centre-backs booked {back:.3}, less than strikers {forward:.3}"
        ));
    }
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

/// One-leg ties, the weaker side at home one time in two: the divisions of a standard world sit
/// about two levels apart, and a cup needs its upsets.
#[test]
fn underdogs_go_through_cup_ties_as_often_as_targeted() {
    let rules = rules();
    let rules = &rules;
    let through = |weak: i32| {
        let mut engine = Engine::new(&rules.matches);
        let ties = 1_000;
        let wins = (0..ties).filter(|seed| {
            let weak_home = seed % 2 == 0;
            let (home, away) = if weak_home { (weak, 140) } else { (140, weak) };
            let mut input = fixture(rules, *seed, home, away);
            input.tie = Some(TieInput {
                rule: Tie::ExtraTimeThenPenalties,
                before: (0, 0),
            });
            let score = Report::new(engine.play(&input), &rules.matches).score;
            let goals = |(h, a): (u8, u8)| i32::from(h) - i32::from(a);
            let lead = [Some(score.regulation), score.extra, score.shootout];
            (lead.into_iter().flatten().map(goals).sum::<i32>() > 0) == weak_home
        });
        wins.count() as f64 / ties as f64
    };
    let [one, two, three] = std::thread::scope(|s| {
        let runs = [120, 100, 80].map(|weak| s.spawn(move || through(weak)));
        runs.map(|r| r.join().unwrap())
    });
    eprintln!("exploits, une, deux et trois divisions plus bas : {one:.3} {two:.3} {three:.3}");
    assert!((0.18..=0.30).contains(&one), "{one}");
    assert!((0.045..=0.15).contains(&three), "{three}");
}
