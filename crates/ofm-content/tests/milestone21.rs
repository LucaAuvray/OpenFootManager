//! Milestone 21: what a content says of a division played in two stages, of the cup of the leagues kept for the best clubs,
//! and of where two of the cups are played.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, assemble};
use ofm_view::view;
use ofm_view::view::Screen;
use ofm_world::{Competition, CompetitionKind, EditionId, GenParams, NationId, World, WorldSize};

const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "two-stages"
calendar = "two-stages"
league_cup = "Coupe des Huit"
[stadium]
name = "Stade du Phare"
city = "Port-Orvan"
capacity = 30000
[supercup_stadium]
name = "Stade du Cap"
city = "Cap-Gris"
capacity = 20000
[league_cup_stadium]
name = "Stade du Port"
city = "Port-Orvan"
capacity = 25000
[[divisions]]
name = "Une"
clubs = 18
[[divisions]]
name = "Deux"
clubs = 18
[[divisions]]
name = "Trois"
clubs = 20
"#;
const CLUBS: &str = "nation,division,name,reserve_of,cup_rank,group\n\
                     ORV,1,Marine,,5,\nORV,2,Phare,,1,\nORV,2,Marine B,Marine,,\nORV,2,Grue B,Grue,,\n\
                     ORV,2,Dune B,Dune,,\nORV,1,Dune,,,\nORV,1,Grue,,8,\nORV,3,Jetée,,,2\n";

fn files(changes: &[(&str, &str)]) -> Files {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/two-stages");
    let read = |name: &str| std::fs::read_to_string(rules.join(name)).unwrap();
    let pack = "format = 1\nid = \"orvanie\"\nname = \"Orvanie\"\nversion = \"1\"\n";
    let (profile, calendar) = (read("profile.toml"), read("calendar.toml"));
    let all = [
        ("pack.toml", pack),
        ("nations/orvanie.toml", NATION),
        ("clubs.csv", CLUBS),
        ("rules/nations/two-stages.toml", &profile),
        ("rules/calendars/two-stages.toml", &calendar),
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

fn of(w: &World, e: EditionId) -> &Competition {
    &w.competitions[w.editions[e.index()].competition.index()]
}

#[test]
fn a_nation_in_two_stages_plays_its_first_days() {
    let pack = Pack::parse(&files(&[])).unwrap();
    assert_eq!(Pack::parse(&pack.files()).unwrap(), pack);
    let setup = assemble(&data(), &[pack]).unwrap_or_else(|p| panic!("{p:?}"));
    let w = setup
        .new_game(&GenParams::preset(WorldSize::Standard), 7)
        .unwrap()
        .into_world();
    let season = w.season_at(NationId(0), w.meta.today).unwrap();
    let editions = w.editions_of_season(season).iter().copied();
    let editions: Vec<EditionId> = editions.collect();
    let find = |kind, tier| {
        let same = |e: &&EditionId| (of(&w, **e).kind, of(&w, **e).tier) == (kind, tier);
        *editions.iter().find(same).unwrap()
    };
    let cup = find(CompetitionKind::Cup, 1);
    let name = |team: ofm_world::TeamId| {
        let club = &w.clubs[w.teams[team.index()].club().index()];
        w.names.get(club.name)
    };
    let numbers: BTreeMap<&str, u16> = (w.entries_of(cup).iter())
        .map(|e| &w.entries[e.index()])
        .map(|e| (name(e.team), e.seed))
        .collect();
    assert_eq!(numbers.len(), 8);
    assert_eq!(
        ["Marine", "Phare", "Grue"].map(|club| numbers[club]),
        [5, 1, 8]
    );
    let ground = |e: EditionId| {
        let stadium = of(&w, e).stadium.unwrap();
        w.names.get(w.stadiums[stadium.index()].name)
    };
    let supercup = find(CompetitionKind::Supercup, 0);
    assert_eq!(
        [cup, supercup].map(ground),
        ["Stade du Port", "Stade du Cap"]
    );
    for &e in &editions {
        assert!(!view(&w, None, &Screen::Edition(e)).title.is_empty());
    }
}

#[test]
fn what_makes_no_sense_is_refused_where_it_is() {
    assert_eq!(problems(&[]), [""; 0]);
    let one = |file: &str, text: &str, from: &str, to: &str, what: &str| {
        let changed = text.replacen(from, to, 1);
        assert_ne!(changed, text);
        let found = problems(&[(file, &changed)]);
        assert!(found.len() == 1 && found[0].contains(what), "{found:?}");
    };
    let clubs = |from, to, what| one("clubs.csv", CLUBS, from, to, what);
    clubs("Grue,,8", "Grue,,9", "cup_rank : 9, il n'y a que 8");
    clubs("Grue,,8", "Grue,,1", "cup_rank : un autre club");
    clubs(
        "Marine B,Marine,",
        "Marine B,Marine,7",
        "ne joue pas la coupe",
    );
    let nation = |from, to, what| one("nations/orvanie.toml", NATION, from, to, what);
    nation(
        "capacity = 20000",
        "capacity = 1",
        "supercup_stadium : capacity 1",
    );
    nation(
        "name = \"Trois\"\nclubs = 20",
        "name = \"Trois\"\nclubs = 22",
        "22 clubs pour les 20 places",
    );
    // without a second cup, no ground for it
    let profile = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/two-stages/profile.toml"),
    )
    .unwrap();
    let (before, after) = profile.split_once("[league_cup]").unwrap();
    let after = &after[after.find("[[boundaries]]").unwrap()..];
    let changes = [
        (
            "rules/nations/two-stages.toml",
            &*format!("{before}{after}"),
        ),
        (
            "nations/orvanie.toml",
            &NATION.replace("league_cup = \"Coupe des Huit\"\n", ""),
        ),
        (
            "clubs.csv",
            &CLUBS
                .replace(",5,", ",,")
                .replace(",1,\n", ",,\n")
                .replace(",8,", ",,"),
        ),
    ];
    let found = problems(&changes);
    assert!(
        found.len() == 1 && found[0].contains("league_cup_stadium"),
        "{found:?}"
    );
}

/// A given calendar of a division in two stages is that of its groups: nothing after their last day.
#[test]
fn the_matches_given_are_those_of_the_first_stage() {
    let mut clubs = CLUBS.replace("ORV,3,Jetée,,,2\n", "");
    for group in 1..=2 {
        for i in 0..10 {
            clubs.push_str(&format!("ORV,3,Trois {group}{i},,,{group}\n"));
        }
    }
    let calendar = |last: &str| {
        let mut text = String::from("nation,division,round,date,home,away\n");
        let start = ofm_core::Date::from_ymd(2026, 8, 9).unwrap();
        for group in 1..=2 {
            // the circle: the first club stays, the others turn
            for round in 0..18_usize {
                let day = match round {
                    17 => last.to_owned(),
                    _ => start.add_days(7 * round as i32).to_string(),
                };
                let at = |k: usize| {
                    if k == 0 {
                        0
                    } else {
                        (k - 1 + round % 9) % 9 + 1
                    }
                };
                for k in 0..5 {
                    let (a, b) = (at(k), at(9 - k));
                    let (home, away) = if round < 9 { (a, b) } else { (b, a) };
                    let of = |club| format!("Trois {group}{club}");
                    let (home, away) = (of(home), of(away));
                    text.push_str(&format!("ORV,3,{},{day},{home},{away}\n", round + 1));
                }
            }
        }
        text
    };
    let with = |last| problems(&[("clubs.csv", &clubs), ("fixtures.csv", &calendar(last))]);
    assert_eq!(with("2027-01-30"), [""; 0]);
    let found = with("2027-03-06");
    assert!(
        found.len() == 10 && found.iter().all(|p| p.contains("hors de la saison")),
        "{found:?}"
    );
}
