//! House rules laid over the shipped ones, key by key.

use std::path::{Path, PathBuf};

use ofm_rules::{RuleSet, RulesError};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn load(layers: &[&[(&str, &str)]]) -> Result<RuleSet, RulesError> {
    let own = |l: &&[(&str, &str)]| -> Vec<(String, String)> {
        (l.iter())
            .map(|(f, t)| (f.to_string(), t.to_string()))
            .collect()
    };
    let layers: Vec<_> = layers.iter().map(own).collect();
    RuleSet::load_layers(&data(), &layers)
}

fn shipped() -> RuleSet {
    RuleSet::load_dir(&data()).unwrap()
}

#[test]
fn nothing_laid_over_changes_nothing() {
    assert_eq!(load(&[]).unwrap(), shipped());
    assert_eq!(load(&[&[]]).unwrap(), shipped());
}

#[test]
fn a_key_changes_and_its_neighbours_stay() {
    let shipped = shipped();
    let rules = load(&[
        &[(
            "defaults.toml",
            "points = { win = 4 }\nsquad = { bench = 12 }",
        )],
        &[
            ("defaults.toml", "points = { win = 2 }"),
            ("nations/compact.toml", "legs = 4"),
        ],
    ])
    .unwrap();
    assert_eq!(rules.defaults.squad.bench, 12);
    assert_eq!(
        rules.defaults.squad.substitutions,
        shipped.defaults.squad.substitutions
    );
    let at = |r: &RuleSet| r.profiles.iter().position(|p| p.name == "compact").unwrap();
    assert_eq!(at(&rules), at(&shipped));
    let compact = &rules.profiles[at(&rules)];
    let points = compact.points();
    assert_eq!((points.win, points.draw, points.loss), (2, 1, 0));
    assert_eq!(compact.legs(), 4);
    assert_eq!(
        compact.boundaries,
        shipped.profiles[at(&shipped)].boundaries
    );
}

#[test]
fn a_new_profile_comes_after_the_shipped_ones() {
    let house = std::fs::read_to_string(data().join("nations/compact.toml")).unwrap();
    let house = house.replacen("\"compact\"", "\"a-house\"", 1);
    let rules = load(&[&[("nations/a-house.toml", &house)]]).unwrap();
    let n = shipped().profiles.len();
    assert_eq!(rules.profiles[..n], shipped().profiles[..]);
    assert_eq!(rules.profiles[n].name, "a-house");
}

#[test]
fn what_cannot_be_laid_over_is_refused_with_its_file() {
    for (file, text, problem) in [
        ("defaults.toml", "points = { win = ", "defaults.toml"),
        ("defaults.toml", "goals = 3", "unknown field"),
        ("defaults.toml", "legs = 9", "legs"),
        ("nations/../../secret.toml", "a = 1", "règles du jeu"),
        ("nations/sub/x.toml", "a = 1", "règles du jeu"),
        ("other.toml", "a = 1", "règles du jeu"),
        ("calendars/new.toml", "name = \"new\"", "missing field"),
        ("continental/c4.toml", "name = \"x\"", "missing field"),
    ] {
        let e = load(&[&[(file, text)]]).unwrap_err();
        assert_eq!(e.file, file, "{e}");
        assert!(e.to_string().contains(problem), "{file} : {e}");
    }
}
