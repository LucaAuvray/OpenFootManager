//! Every screen, every day of a season, in a world with continental cups.
#![cfg(not(debug_assertions))] // minutes in debug

use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::new_game;
use ofm_view::view::Screen;
use ofm_view::{menu, view};
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{ClubId, GenParams, WorldSize};

#[test]
fn no_screen_breaks_on_any_day_of_a_season() {
    let rules = RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let clubs = 960;
    let params = GenParams {
        nations: 40,
        clubs,
        persons: clubs * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Full)
    };
    let mut sim = new_game(&params, rules.expect("shipped rules load"), 42).unwrap();
    // the best club: it plays everywhere
    let best = (0..sim.world().clubs.len()).max_by_key(|&c| sim.world().clubs[c].reputation);
    let best = ClubId::from_index(best.unwrap());
    let me = sim.take_charge(best, ("Ada", "Lune"), None).unwrap();
    let end = Date::from_ymd(2027, 9, 20).unwrap();
    let (mut seen, mut european) = (0, 0);
    while sim.world().meta.today < end {
        let w = sim.world();
        let mut screens: Vec<Screen> = menu(w, Some(me)).into_iter().map(|m| m.1).collect();
        let first = screens.len();
        for i in 0..first {
            for link in view(w, Some(me), &screens[i]).links() {
                let kind = std::mem::discriminant(&link);
                let same = |s: &&Screen| std::mem::discriminant(*s) == kind;
                if screens.iter().filter(same).count() < 3 && !screens.contains(&link) {
                    screens.push(link);
                }
            }
        }
        for e in (0..w.editions.len())
            .rev()
            .map(ofm_world::EditionId::from_index)
        {
            let competition = w.editions[e.index()].competition;
            let season = &w.seasons[w.editions[e.index()].season.index()];
            if w.competitions[competition.index()].nation.is_none() && !season.closed {
                screens.push(Screen::Edition(e));
                european += 1;
            }
        }
        for screen in &screens {
            let v = view(w, Some(me), screen);
            assert!(
                !v.title.is_empty() && !v.blocks.is_empty(),
                "{screen:?} le {}",
                v.date
            );
            seen += 1;
        }
        sim.advance_day();
    }
    eprintln!("{seen} écrans, dont {european} de coupes continentales");
    assert!(seen > 8_000 && european > 800, "{seen} {european}");
}
