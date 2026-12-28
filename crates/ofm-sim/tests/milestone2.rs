//! Milestone 2 exit criterion: a match is reproducible and explained (standard world, seed 42).

use std::path::Path;

use ofm_core::Date;
use ofm_match::{Kind, MAX_SQUAD, ShotEnd, SubReason};
use ofm_rules::RuleSet;
use ofm_sim::{new_game, replay};
use ofm_world::{FixtureId, GenParams, World, WorldSize, from_bytes, to_bytes};

fn rules() -> RuleSet {
    RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .expect("shipped rules load")
}

/// Mid-December: leagues, national cups and continental evenings among the last thirty days.
fn december() -> World {
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    sim.advance_until(Date::from_ymd(2026, 12, 15).unwrap());
    sim.into_world()
}

fn sheets(w: &World) -> Vec<FixtureId> {
    w.sheets.iter().map(|s| s.fixture).collect()
}

/// From a saved game alone, every match kept is the one that counted, to the last event.
#[test]
fn every_match_kept_is_played_again_identically_from_a_saved_game() {
    let w = december();
    let loaded = from_bytes(&to_bytes(&w)).unwrap();
    assert_eq!(loaded, w);
    let fixtures = sheets(&loaded);
    eprintln!("{} matchs rejoués", fixtures.len());
    assert!(fixtures.len() > 300);
    for f in fixtures {
        let again = replay(&loaded, f).unwrap();
        assert!(again.faithful, "{f:?}");
        let told = again.report.score;
        let counted = loaded.fixtures[f.index()].score.as_ref().unwrap();
        assert_eq!((counted.home, counted.away), told.regulation, "{f:?}");
        assert_eq!(counted.extra, told.extra, "{f:?}");
        assert_eq!(counted.penalties, told.shootout, "{f:?}");
    }
}

/// Every goal, every rating and every result can be taken apart, and the parts add up.
#[test]
fn every_result_goal_and_rating_is_explained() {
    let w = december();
    for f in sheets(&w) {
        let again = replay(&w, f).unwrap();
        let report = &again.report;
        if report.abandoned_by.is_none() {
            let (h, a) = report.score.regulation;
            let (eh, ea) = report.score.extra.unwrap_or((0, 0));
            assert_eq!(report.goals.len(), usize::from(h + a + eh + ea), "{f:?}");
            let lead = f32::from(h + eh) - f32::from(a + ea);
            let causes = report.causes(&again.input, &w.rules.matches);
            let sum: f32 = causes.iter().map(|(_, goals)| goals).sum();
            assert!((sum - lead).abs() < 0.01, "{f:?} : {causes:?}");
            assert!(causes.is_sorted_by(|x, y| x.1.abs() >= y.1.abs()));
        }
        for goal in &report.goals {
            assert!(goal.chance > 0 && goal.minute.0 <= 120, "{f:?} : {goal:?}");
        }
        for (i, line) in report.players.iter().enumerate() {
            let known = i % MAX_SQUAD < again.input.teams[i / MAX_SQUAD].players.len();
            assert!(known || !line.played, "{f:?}");
            let r = line.rating;
            let parts = r.base + r.attack + r.defence + r.discipline + r.efficiency;
            assert_eq!(r.total(), parts.clamp(100, 1_000), "{f:?}");
        }
        // what decides a match carries its odds, and a change its reason
        for e in again.trace.events() {
            match e.kind {
                Kind::Shot(ShotEnd::Goal) | Kind::Interception => {
                    assert!(e.chance > 0, "{f:?} : {e:?}");
                }
                Kind::Substitution(SubReason::Injury) => {
                    let hurt = (again.trace.events().iter())
                        .any(|i| i.kind == Kind::Injury && i.actor == e.actor);
                    assert!(hurt, "{f:?} : {e:?}");
                }
                _ => {}
            }
        }
    }
}
