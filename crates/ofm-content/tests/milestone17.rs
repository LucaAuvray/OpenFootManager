//! Milestone 17: what a content says of a nation with a second cup, a ground of its own and lower divisions with their dates.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, assemble};
use ofm_core::Date;
use ofm_sim::Simulation;
use ofm_view::continental::qualification_lines;
use ofm_view::honours_lines;
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{ClubId, GenParams, NationId, World, WorldSize, from_bytes, to_bytes};

const SIZES: [u32; 5] = [20, 24, 24, 24, 24];

const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "five-tiers"
calendar = "two-speeds"
strength = 1
league_cup = "Coupe des Ligues"
performance_place = true
stadium = { name = "Stade du Phare", city = "Port-Orvan", capacity = 21000 }
"#;

const CLUBS: &str = "nation,division,name,last_season,last_cup,last_league_cup,last_continental,points_deducted\n\
                     ORV,1,Marine,12,1,2,1,\nORV,2,Dockers,,,1,,4\nORV,3,Fanal,,,,3,\n";

fn files(changes: &[(&str, &str)]) -> Files {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/two-speeds");
    let read = |name: &str| std::fs::read_to_string(rules.join(name)).unwrap();
    let mut nation = NATION.to_owned();
    for (i, clubs) in (1..).zip(SIZES) {
        write!(
            nation,
            "[[divisions]]\nname = \"Division {i}\"\nclubs = {clubs}\n"
        )
        .unwrap();
    }
    let mut files: Files = [
        (
            "pack.toml",
            "format = 1\nid = \"orvanie\"\nname = \"Orvanie\"\nversion = \"1\"\n",
        ),
        ("nations/orvanie.toml", &nation),
        ("clubs.csv", CLUBS),
        ("rules/nations/five-tiers.toml", &read("profile.toml")),
        ("rules/calendars/two-speeds.toml", &read("calendar.toml")),
    ]
    .into_iter()
    .map(|(name, text)| (name.to_owned(), text.to_owned()))
    .collect();
    for (name, text) in changes {
        files.insert((*name).to_owned(), (*text).to_owned());
    }
    files
}

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn begin(nations: u32) -> Simulation {
    let pack = Pack::parse(&files(&[])).unwrap_or_else(|p| panic!("{p:?}"));
    let setup = assemble(&data(), &[pack]).unwrap_or_else(|p| panic!("{p:?}"));
    let clubs = (nations - 1) * 24 + SIZES.iter().sum::<u32>();
    let params = GenParams {
        nations,
        clubs,
        persons: clubs * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Full)
    };
    setup.new_game(&params, 7).unwrap()
}

fn club(w: &World, name: &str) -> ClubId {
    let at = w.clubs.iter().position(|c| w.names.get(c.name) == name);
    ClubId::from_index(at.unwrap_or_else(|| panic!("{name}")))
}

fn problems(changes: &[(&str, &str)]) -> Vec<String> {
    let found = match Pack::parse(&files(changes)) {
        Ok(pack) => assemble(&data(), &[pack]).err().unwrap_or_default(),
        Err(found) => found,
    };
    found.iter().map(ToString::to_string).collect()
}

#[test]
fn the_files_keep_what_they_say() {
    let all = files(&[]);
    let pack = Pack::parse(&all).unwrap();
    assert!(
        pack.files()["clubs.csv"].contains("last_league_cup,last_continental,points_deducted\n")
    );
    assert!(pack.files()["nations/orvanie.toml"].contains("performance_place = true"));
    assert_eq!(Pack::parse(&pack.files()).unwrap(), pack);
}

#[test]
fn what_makes_no_sense_is_refused_where_it_is() {
    assert_eq!(problems(&[]), [""; 0]);
    let head = "nation,division,name,last_league_cup,last_continental\n";
    let clubs = |rows: &str| problems(&[("clubs.csv", &format!("{head}{rows}"))]);
    let one = |found: Vec<String>, what: &str| {
        assert!(found.len() == 1 && found[0].contains(what), "{found:?}");
    };
    one(clubs("ORV,1,Marine,3,\n"), "last_league_cup");
    one(
        clubs("ORV,1,Marine,1,\nORV,1,Dockers,1,\n"),
        "last_league_cup",
    );
    one(clubs("ORV,1,Marine,,4\n"), "last_continental");
    one(
        clubs("ORV,1,Marine,,2\nORV,1,Dockers,,2\n"),
        "last_continental",
    );
    let text = CLUBS.replace(",,4\n", ",,0\n");
    one(problems(&[("clubs.csv", &text)]), "points_deducted");
    let nation = files(&[])["nations/orvanie.toml"].clone();
    let change = |from: &str, to: &str| {
        let text = nation.replace(from, to);
        assert_ne!(text, nation);
        problems(&[("nations/orvanie.toml", &text)])
    };
    one(change("capacity = 21000", "capacity = 12"), "stadium");
    one(change("\"Port-Orvan\"", "\"\""), "nom");
    // a name for a cup the profile does not have
    let small = nation
        .replace("five-tiers", "compact")
        .replace("two-speeds", "autumn-spring-break");
    let small = small
        .replace("clubs = 24", "clubs = 12")
        .replace("clubs = 20", "clubs = 12");
    let bare = "nation,division,name\n";
    one(
        problems(&[("nations/orvanie.toml", &small), ("clubs.csv", bare)]),
        "league_cup",
    );
}

/// Forty nations: the three continental competitions are held.
#[test]
#[cfg_attr(debug_assertions, ignore = "trop long sans --release")]
fn last_season_gives_the_places_of_this_one() {
    let sim = begin(40);
    let w = sim.world();
    let why = |name: &str| qualification_lines(w, w.senior_team(club(w, name))).join("\n");
    assert!(
        why("Dockers").contains("vainqueur de la coupe de la ligue"),
        "{}",
        why("Dockers")
    );
    assert!(
        why("Marine").contains("tenant du titre"),
        "{}",
        why("Marine")
    );
    assert!(why("Fanal").contains("tenant du titre"), "{}", why("Fanal"));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "trop long sans --release")]
fn a_season_is_played_and_told() {
    let mut sim = begin(1);
    sim.advance_until(Date::from_ymd(2027, 7, 5).unwrap());
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    assert!(from_bytes(&to_bytes(w)).unwrap() == *w);
    let honours = honours_lines(w, NationId(0));
    let told = |label: &str| {
        let lines = honours.iter().filter(|l| l.trim_start().starts_with(label));
        lines.cloned().collect::<Vec<_>>()
    };
    let cups = told("Coupe de la ligue : ");
    assert_eq!(cups.len(), 2, "{honours:?}");
    assert!(cups[0].ends_with("Dockers"), "{cups:?}");
    assert_eq!(told("Coupe : ").len(), 2);
}
