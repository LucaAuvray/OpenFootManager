use ofm_rules::RuleSet;
use ofm_world::{GenParams, World, WorldSize, generate, load, save, to_bytes};
use std::path::Path;
use std::time::{Duration, Instant};

const MB: usize = 1024 * 1024;
// Empreinte du monde Demo, graine 42. Elle doit être identique sous Linux et Windows.
// Si un changement voulu du générateur, du format ou des données (les règles de `data/`, dont
// balance.toml, sont sauvegardées dans le monde) la modifie, la mettre à jour dans le même commit.
const DEMO_FINGERPRINT: u32 = 2_093_798_134;

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ofm-m0-{}-{name}.ofm", std::process::id()))
}

/// A world generated with the rules shipped in `data/`, seed 42.
fn world(size: WorldSize) -> World {
    let rules = RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .expect("shipped rules load");
    generate(&GenParams::preset(size), &rules, 42)
}

#[test]
fn standard_world_saves_and_loads() {
    let world = world(WorldSize::Standard);
    assert_eq!(
        (world.nations.len(), world.clubs.len(), world.persons.len()),
        (8, 500, 120_000)
    );
    let path = temp_path("standard");
    save(&world, &path).unwrap();
    assert_eq!(load(&path).unwrap(), world);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn demo_world_is_identical_on_every_platform() {
    let bytes = to_bytes(&world(WorldSize::Demo));
    assert_eq!(crc32fast::hash(&bytes), DEMO_FINGERPRINT);
}

fn check_budgets(
    size: WorldSize,
    max_save: Duration,
    max_load: Duration,
    max_heap: usize,
    max_file: Option<usize>,
) {
    let world = world(size);
    let path = temp_path(&format!("budget-{size:?}")); // distinct even on case-insensitive disks
    let t = Instant::now();
    save(&world, &path).unwrap();
    let saved = t.elapsed();
    let file = std::fs::metadata(&path).unwrap().len() as usize;
    let t = Instant::now();
    let loaded = load(&path).unwrap();
    let loaded_in = t.elapsed();
    std::fs::remove_file(&path).unwrap();
    eprintln!(
        "{size:?} : sauvegarde {saved:?}, chargement {loaded_in:?}, fichier {} Mo, mémoire ~{} Mo",
        file / MB,
        loaded.approx_heap_bytes() / MB
    );
    assert!(saved < max_save, "sauvegarde {saved:?}");
    assert!(loaded_in < max_load, "chargement {loaded_in:?}");
    assert!(loaded.approx_heap_bytes() < max_heap);
    if let Some(max) = max_file {
        assert!(file < max, "fichier {} Mo", file / MB);
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn standard_world_meets_budgets() {
    check_budgets(
        WorldSize::Standard,
        Duration::from_secs(2),
        Duration::from_secs(2),
        800 * MB,
        Some(50 * MB),
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn full_world_meets_budgets() {
    check_budgets(
        WorldSize::Full,
        Duration::from_secs(2),
        Duration::from_secs(10),
        3 * 1024 * MB,
        None,
    );
}
