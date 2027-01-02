//! Milestone 20: what a content says of a cup drawn from two pots, and of reserve teams kept in the last division.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, assemble};
use ofm_view::view;
use ofm_view::view::Screen;
use ofm_world::{CompetitionKind, GenParams, NationId, WorldSize};

const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "two-pots"
calendar = "two-pots"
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
const CLUBS: &str = "nation,division,name,reserve_of,cup_rank\n\
                     ORV,1,Marine,,33\nORV,2,Phare,,1\nORV,2,Dockers,,\nORV,3,Marine B,Marine,\nORV,3,Grue,,54\n";

fn files(changes: &[(&str, &str)]) -> Files {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/two-pots");
    let read = |name: &str| std::fs::read_to_string(rules.join(name)).unwrap();
    let pack = "format = 1\nid = \"orvanie\"\nname = \"Orvanie\"\nversion = \"1\"\n";
    let (profile, calendar) = (read("profile.toml"), read("calendar.toml"));
    let all = [
        ("pack.toml", pack),
        ("nations/orvanie.toml", NATION),
        ("clubs.csv", CLUBS),
        ("rules/nations/two-pots.toml", &profile),
        ("rules/calendars/two-pots.toml", &calendar),
    ];
    (all.iter().chain(changes))
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect()
}

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn problems(clubs: &str) -> Vec<String> {
    let found = match Pack::parse(&files(&[("clubs.csv", clubs)])) {
        Ok(pack) => assemble(&data(), &[pack]).err().unwrap_or_default(),
        Err(found) => found,
    };
    found.iter().map(ToString::to_string).collect()
}

#[test]
fn the_clubs_of_the_cup_have_their_number() {
    let pack = Pack::parse(&files(&[])).unwrap();
    assert_eq!(Pack::parse(&pack.files()).unwrap(), pack);
    let setup = assemble(&data(), &[pack]).unwrap_or_else(|p| panic!("{p:?}"));
    let w = setup
        .new_game(&GenParams::preset(WorldSize::Standard), 7)
        .unwrap()
        .into_world();
    let season = w.season_at(NationId(0), w.meta.today).unwrap();
    let of = |e: ofm_world::EditionId| &w.competitions[w.editions[e.index()].competition.index()];
    let cup = (w.editions_of_season(season).iter())
        .find(|e| (of(**e).kind, of(**e).tier) == (CompetitionKind::Cup, 0));
    let name = |team: ofm_world::TeamId| {
        let club = &w.clubs[w.teams[team.index()].club().index()];
        w.names.get(club.name)
    };
    let numbers: BTreeMap<&str, u16> = (w.entries_of(*cup.unwrap()).iter())
        .map(|e| &w.entries[e.index()])
        .map(|e| (name(e.team), e.seed))
        .collect();
    assert_eq!(numbers.len(), 55);
    let given = ["Marine", "Phare", "Grue"].map(|club| numbers[club]);
    assert_eq!(given, [33, 1, 54]);
    assert_eq!(numbers.get("Marine B"), None);
    for &e in w.editions_of_season(season) {
        assert!(!view(&w, None, &Screen::Edition(e)).title.is_empty());
    }
}

#[test]
fn what_makes_no_sense_is_refused_where_it_is() {
    assert_eq!(problems(CLUBS), [""; 0]);
    let one = |from: &str, to: &str, what: &str| {
        let text = CLUBS.replacen(from, to, 1);
        assert_ne!(text, CLUBS);
        let found = problems(&text);
        assert!(found.len() == 1 && found[0].contains(what), "{found:?}");
    };
    // twenty clubs in the last division, one of them a reserve team
    one("Grue,,54", "Grue,,56", "cup_rank : 56, il n'y a que 55");
    one("Grue,,54", "Grue,,1", "cup_rank : un autre club");
    one(
        "Marine B,Marine,",
        "Marine B,Marine,7",
        "ne joue pas la coupe",
    );
    one(
        "ORV,2,Dockers,,\nORV,3,Marine B,Marine,\n",
        "ORV,2,Dockers,Marine,\n",
        "une équipe réserve ne joue pas au-dessus de la division 3",
    );
}
