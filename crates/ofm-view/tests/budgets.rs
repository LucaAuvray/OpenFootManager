//! The budgets of the screens, on the full world: any screen under a frame, a search under a tenth
//! of a second. In a file of their own: nothing else runs while they are measured.
#![cfg(not(debug_assertions))]

use std::path::Path;
use std::time::{Duration, Instant};

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{Intent, live, new_game};
use ofm_view::view::{Screen, Search, Which};
use ofm_view::{menu, view};
use ofm_world::{ClubId, GenParams, WorldSize};

/// The best of five: what the machine does beside does not count.
fn time(mut look: impl FnMut()) -> Duration {
    let once = |look: &mut dyn FnMut()| {
        let t = Instant::now();
        look();
        t.elapsed()
    };
    (0..5).map(|_| once(&mut look)).min().expect("five times")
}

#[test]
fn screens_and_searches_of_the_full_world_meet_their_budgets() {
    let rules = RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let rules = rules.expect("shipped rules load");
    let mut sim = new_game(&GenParams::preset(WorldSize::Full), rules, 42).unwrap();
    let me = sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
    sim.advance_until(Date::from_ymd(2026, 9, 20).unwrap());
    sim.submit(me, Intent::Recruit(true)).unwrap();
    while live(sim.world(), me).is_none() {
        sim.advance_day();
    }
    let w = sim.world();

    let mut screens: Vec<Screen> = menu(w, Some(me)).into_iter().map(|m| m.1).collect();
    screens.push(Screen::Live(6000));
    // and one of each kind they lead to
    for screen in screens.clone() {
        for link in view(w, Some(me), &screen).links() {
            let kind = std::mem::discriminant(&link);
            if screens.iter().all(|s| std::mem::discriminant(s) != kind) {
                screens.push(link);
            }
        }
    }
    assert!(screens.len() > 18, "{}", screens.len());
    let mut slow = Vec::new();
    for screen in screens {
        let took = time(|| drop(view(w, Some(me), &screen)));
        eprintln!("{took:>10.2?}  {screen:?}");
        let search = matches!(screen, Screen::Search(_));
        if took > Duration::from_millis(if search { 100 } else { 16 }) {
            slow.push((took, screen));
        }
    }
    for search in [
        Search {
            text: "ma".into(),
            ..Search::default()
        },
        Search {
            age: Some(21),
            level: 100,
            ..Search::default()
        },
        Search {
            level: 80,
            ..Search::default()
        },
        Search {
            which: Which::Free,
            ..Search::default()
        },
        Search {
            which: Which::Ending,
            ..Search::default()
        },
    ] {
        let screen = Screen::Search(search);
        let took = time(|| drop(view(w, Some(me), &screen)));
        eprintln!("{took:>10.2?}  {screen:?}");
        if took > Duration::from_millis(100) {
            slow.push((took, screen));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
