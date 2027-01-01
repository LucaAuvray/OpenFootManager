//! Milestone 18: what a content says of a division in groups and of reserve teams.

use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, assemble};
use ofm_view::continental::qualification_lines;
use ofm_view::view;
use ofm_view::view::{Block, Screen};
use ofm_world::{ClubId, GenParams, WorldSize};

const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "grouped"
calendar = "grouped"
[[divisions]]
name = "Une"
clubs = 20
[[divisions]]
name = "Deux"
clubs = 22
[[divisions]]
name = "Trois"
clubs = 40
"#;

const CLUBS: &str = "nation,division,name,group,reserve_of\n\
                     ORV,1,Marine,2,\nORV,1,Dockers,,\nORV,2,Marine B,2,Marine\nORV,3,Dockers B,1,Dockers\nORV,3,Fanal,2,\n";

fn files(changes: &[(&str, &str)]) -> Files {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/grouped");
    let read = |name: &str| std::fs::read_to_string(rules.join(name)).unwrap();
    let pack = "format = 1\nid = \"orvanie\"\nname = \"Orvanie\"\nversion = \"1\"\n";
    let (profile, calendar) = (read("profile.toml"), read("calendar.toml"));
    let all = [
        ("pack.toml", pack),
        ("nations/orvanie.toml", NATION),
        ("clubs.csv", CLUBS),
        ("rules/nations/grouped.toml", &profile),
        ("rules/calendars/grouped.toml", &calendar),
    ];
    (all.iter().chain(changes))
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect()
}

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn problems(changes: &[(&str, &str)]) -> Vec<String> {
    let found = match Pack::parse(&files(changes)) {
        Ok(pack) => assemble(&data(), &[pack]).err().unwrap_or_default(),
        Err(found) => found,
    };
    found.iter().map(ToString::to_string).collect()
}

#[test]
fn a_content_places_its_clubs_in_groups_and_ties_its_reserve_teams() {
    let pack = Pack::parse(&files(&[])).unwrap();
    assert!(pack.files()["clubs.csv"].contains("points_deducted,group,reserve_of,cup_rank\n"));
    assert_eq!(Pack::parse(&pack.files()).unwrap(), pack);
    let setup = assemble(&data(), &[pack]).unwrap_or_else(|p| panic!("{p:?}"));
    let w = setup
        .new_game(&GenParams::preset(WorldSize::Standard), 7)
        .unwrap()
        .into_world();
    let named = |name: &str| {
        let at = w.clubs.iter().position(|c| w.names.get(c.name) == name);
        &w.clubs[at.unwrap_or_else(|| panic!("{name}"))]
    };
    let parent = |name| {
        named(name)
            .parent
            .map(|p| w.names.get(w.clubs[p.index()].name))
    };
    assert_eq!(
        (parent("Marine B"), parent("Dockers B"), parent("Fanal")),
        (Some("Marine"), Some("Dockers"), None)
    );
    assert_eq!((named("Marine").region, named("Dockers").region), (2, 0));

    // what its screens say of it
    let id = |name: &str| {
        let at = w.clubs.iter().position(|c| w.names.get(c.name) == name);
        ClubId(at.unwrap() as u32)
    };
    let told = qualification_lines(&w, w.senior_team(id("Marine B"))).join("\n");
    assert!(told.contains("Équipe réserve de Marine"), "{told}");
    assert!(!told.contains("Il fallait finir"), "{told}");
    let fact = |club: &str, name: &str| {
        let shown = view(&w, None, &Screen::Club(id(club)));
        let mut facts = shown.each().into_iter().filter_map(|b| match b {
            Block::Facts(facts) => facts.iter().find(|f| f.0 == name),
            _ => None,
        });
        facts.next().map(|f| f.1.text.clone())
    };
    assert_eq!(fact("Marine B", "Réserve de").as_deref(), Some("Marine"));
    assert_eq!(
        fact("Marine", "Équipe réserve").as_deref(),
        Some("Marine B")
    );
    assert_eq!(
        fact("Fanal", "Réserve de").or(fact("Fanal", "Équipe réserve")),
        None
    );
}

#[test]
fn what_makes_no_sense_is_refused_where_it_is() {
    assert_eq!(problems(&[]), [""; 0]);
    let clubs = |from: &str, to: &str| {
        let text = CLUBS.replace(from, to);
        assert_ne!(text, CLUBS);
        problems(&[("clubs.csv", &text)])
    };
    let one = |found: Vec<String>, what: &str| {
        assert!(found.len() == 1 && found[0].contains(what), "{found:?}");
    };
    one(clubs("Fanal,2,", "Fanal,3,"), "group : 3");
    one(clubs("Fanal,2,", "Fanal,0,"), "group");
    one(clubs("1,Dockers\n", "1,Docker\n"), "« Docker »");
    one(clubs("1,Dockers\n", "1,Marine B\n"), "réserve");
    one(clubs("1,Dockers\n", "1,Marine\n"), "deux");
    one(clubs("ORV,2,Marine B", "ORV,1,Marine B"), "division");
    // in the last division, a club may meet its reserves
    assert_eq!(clubs("ORV,1,Dockers,", "ORV,3,Dockers,"), [""; 0]);
    let mut crowd = CLUBS.to_owned();
    for i in 0..20 {
        crowd.push_str(&format!("ORV,3,Foule {i},2,\n"));
    }
    one(problems(&[("clubs.csv", &crowd)]), "groupe 2");
    // a division of matches needs all its clubs
    let fixtures = "nation,division,round,date,home,away\nORV,3,1,2026-08-15,Fanal,Dockers B\n";
    one(
        problems(&[("fixtures.csv", fixtures)]),
        "2 clubs donnés sur 40",
    );
    let profile = files(&[])["rules/nations/grouped.toml"].clone();
    let open = profile.replace("full = { round = 3, clubs = 32 }, supercup_round = 3, ", "");
    assert_ne!(open, profile);
    one(problems(&[("rules/nations/grouped.toml", &open)]), "full");
}
