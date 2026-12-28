//! The performance budgets of a simulated world. In a file of their own, one at a time: nothing
//! else runs while they are measured.
#![cfg(not(debug_assertions))]

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ofm_core::Date;
use ofm_rules::{Pyramid, RuleSet, pyramid_sizes};
use ofm_sim::{Simulation, new_game};
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{CompetitionKind, GenParams, WorldSize, load, save, to_bytes};

/// The cores of the machine the budget of a day is written for.
const CORES: u32 = 8;
const MB: u64 = 1024 * 1024;

fn alone() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn rules() -> RuleSet {
    RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .expect("shipped rules load")
}

/// The matches of a day share the cores, the rest does not matter beside them: the day is played
/// on one thread, and its time divided by the cores. A measure that machines with few cores, such
/// as those of the CI, can make too.
#[test]
fn busiest_day_of_the_full_world_under_one_second() {
    let _alone = alone();
    let busiest = Date::from_ymd(2026, 11, 28).unwrap();
    let mut sim = new_game(&GenParams::preset(WorldSize::Full), rules(), 42).unwrap();
    let mut most = 0;
    while sim.world().meta.today < busiest {
        most = most.max(sim.advance_day().fixtures);
    }
    let mut sim = sim.with_threads(1);
    let t = Instant::now();
    let report = sim.advance_day();
    let took = t.elapsed();
    assert!(report.fixtures > most, "une autre journée est plus chargée");
    let w = sim.world();
    let continental = (w.fixtures.iter())
        .filter(|f| f.score.is_some())
        .filter(|f| {
            let competition = w.editions[f.edition.index()].competition;
            w.competitions[competition.index()].kind == CompetitionKind::Continental
        })
        .count();
    assert!(continental > 0);
    eprintln!(
        "monde complet, {} matchs le {busiest} : {took:?} sur un fil, {:?} sur {CORES} cœurs",
        report.fixtures,
        took / CORES
    );
    assert!(took / CORES < Duration::from_secs(1), "journée {took:?}");
}

#[test]
fn three_division_season_under_two_minutes() {
    let _alone = alone();
    let mut r = rules();
    r.profiles.truncate(1);
    r.profiles[0].pyramid = Pyramid {
        top: 20,
        lower: 20,
        min: 10,
    };
    assert_eq!(pyramid_sizes(60, &r.profiles[0].pyramid), [20, 20, 20]);
    let params = GenParams {
        nations: 1,
        clubs: 60,
        persons: 60 * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Demo)
    };
    let mut sim = new_game(&params, r, 42).unwrap();
    let t = Instant::now();
    sim.advance_seasons(1);
    let took = t.elapsed();
    eprintln!("saison à trois divisions : {took:?}");
    assert!(took < Duration::from_secs(120), "saison {took:?}");
}

#[test]
fn standard_world_after_a_season_meets_save_budgets() {
    let _alone = alone();
    let mut sim: Simulation =
        new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    sim.advance_seasons(1);
    let world = sim.into_world();
    let path = std::env::temp_dir().join(format!("ofm-budget-{}.ofm", std::process::id()));
    let t = Instant::now();
    save(&world, &path).unwrap();
    let saved = t.elapsed();
    let file = std::fs::metadata(&path).unwrap().len();
    let t = Instant::now();
    let loaded = load(&path).unwrap();
    let loaded_in = t.elapsed();
    std::fs::remove_file(&path).unwrap();
    eprintln!(
        "monde standard après une saison : sauvegarde {saved:?}, chargement {loaded_in:?}, fichier {} Ko",
        file / 1024
    );
    assert!(saved < Duration::from_secs(2), "sauvegarde {saved:?}");
    assert!(file < 50 * MB, "fichier {} Mo", file / MB);
    assert!(
        loaded_in < Duration::from_secs(2),
        "chargement {loaded_in:?}"
    );
    assert!(loaded == world);
}

/// What seasons add is measured on the standard world, per match played, and carried over to the
/// matches of a full world: ten seasons played for real would take minutes. The first season adds
/// more than the next ones, which are alike.
#[test]
fn ten_seasons_of_the_full_world_fit_the_file_budget() {
    let _alone = alone();
    const SEASONS: u64 = 10;
    const MATCHES: u64 = 99_000; // of a season of the full world
    let start = |size| new_game(&GenParams::preset(size), rules(), 42).unwrap();
    let measure = |sim: &Simulation| {
        let played = (sim.world().fixtures.iter()).filter(|f| f.score.is_some());
        (to_bytes(sim.world()).len() as u64, played.count() as u64)
    };

    let mut sim = start(WorldSize::Standard);
    let new = measure(&sim);
    sim.advance_seasons(1);
    let first = measure(&sim);
    sim.advance_seasons(2);
    let third = measure(&sim);
    let of_a_season =
        |from: (u64, u64), to: (u64, u64)| (to.0 - from.0) * MATCHES / (to.1 - from.1);
    let (opening, usual) = (of_a_season(new, first), of_a_season(first, third));

    let created = measure(&start(WorldSize::Full)).0;
    let grown = created + opening + (SEASONS - 1) * usual;
    eprintln!(
        "monde complet : {} Ko à la création, {} Ko la première saison, {} Ko les suivantes, {} Ko \
         après {SEASONS} saisons",
        created / 1024,
        opening / 1024,
        usual / 1024,
        grown / 1024
    );
    assert!(grown < 50 * MB, "{} Mo", grown / MB);
}
