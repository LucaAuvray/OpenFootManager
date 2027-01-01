//! Milestone 19: what a content says of a cup whose bracket is known from the start, and the calendar of a division in groups.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, assemble};
use ofm_core::{Date, Rng};
use ofm_rules::round_robin;
use ofm_view::view::Screen;
use ofm_view::{honours_lines, view};
use ofm_world::{CompetitionKind, GenParams, TeamId, World, WorldSize};

const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "four-doors"
calendar = "four-doors"
[[divisions]]
name = "Une"
clubs = 20
[[divisions]]
name = "Deux"
clubs = 20
[[divisions]]
name = "Trois"
clubs = 60
"#;

/// The whole last division, club `i` in group `i % 3 + 1`, and a few others.
fn clubs() -> String {
    let mut text = "nation,division,name,group,reserve_of,cup_rank\n\
                    ORV,1,Marine,,,1\nORV,1,Dockers,,,21\nORV,2,Phare,,,2\n"
        .to_owned();
    for i in 0..60 {
        let (reserve, rank) = match i {
            0 => ("Marine", ""),
            1 => ("", "44"),
            _ => ("", ""),
        };
        text += &format!("ORV,3,Trois {i},{},{reserve},{rank}\n", i % 3 + 1);
    }
    text
}

/// A match every six days.
fn fixtures() -> String {
    let mut text = "nation,division,round,date,home,away\n".to_owned();
    for group in 0..3 {
        let rounds = round_robin(20, 2, &[], &mut Rng::from_seed(group));
        for (round, matches) in (1..).zip(rounds) {
            let day = Date::from_ymd(2026, 8, 21)
                .unwrap()
                .add_days(6 * (round - 1));
            for (home, away) in matches {
                let [home, away] = [home, away].map(|t| 3 * u64::from(t) + group);
                text += &format!("ORV,3,{round},{day},Trois {home},Trois {away}\n");
            }
        }
    }
    text
}

fn files(changes: &[(&str, &str)]) -> Files {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/four-doors");
    let read = |name: &str| std::fs::read_to_string(rules.join(name)).unwrap();
    let pack = "format = 1\nid = \"orvanie\"\nname = \"Orvanie\"\nversion = \"1\"\n";
    let (profile, calendar) = (read("profile.toml"), read("calendar.toml"));
    let (clubs, fixtures) = (clubs(), fixtures());
    let all = [
        ("pack.toml", pack),
        ("nations/orvanie.toml", NATION),
        ("clubs.csv", &clubs),
        ("fixtures.csv", &fixtures),
        ("rules/nations/four-doors.toml", &profile),
        ("rules/calendars/four-doors.toml", &calendar),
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

fn name(w: &World, team: TeamId) -> &str {
    w.names
        .get(w.clubs[w.teams[team.index()].club().index()].name)
}

#[test]
fn the_groups_have_their_calendar_and_the_cup_its_numbers() {
    let pack = Pack::parse(&files(&[])).unwrap();
    assert!(pack.files()["clubs.csv"].contains("group,reserve_of,cup_rank\n"));
    assert_eq!(Pack::parse(&pack.files()).unwrap(), pack);
    let setup = assemble(&data(), &[pack]).unwrap_or_else(|p| panic!("{p:?}"));
    let w = setup
        .new_game(&GenParams::preset(WorldSize::Standard), 7)
        .unwrap()
        .into_world();
    let of = |e: ofm_world::EditionId| &w.competitions[w.editions[e.index()].competition.index()];
    let season = w.season_at(ofm_world::NationId(0), w.meta.today).unwrap();

    let mut given: BTreeMap<String, usize> = BTreeMap::new();
    for line in fixtures().lines().skip(1) {
        *given.entry(line.to_owned()).or_default() += 1;
    }
    let mut played = BTreeMap::new();
    let mut groups = 0;
    for &e in w.editions_of_season(season) {
        if (of(e).kind, of(e).tier) != (CompetitionKind::League, 3) {
            continue;
        }
        groups += 1;
        assert_eq!(w.fixtures_of(e).len(), 380);
        for f in w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()]) {
            let (home, away) = (name(&w, f.home), name(&w, f.away));
            let first = f.moved_from.unwrap_or(f.date);
            let line = format!("ORV,3,{},{first},{home},{away}", f.round);
            *played.entry(line).or_default() += 1;
            assert_eq!(f.leg, if f.round <= 19 { 1 } else { 2 });
        }
    }
    assert!(groups == 3 && played == given);

    let cup = (w.editions_of_season(season).iter())
        .find(|e| (of(**e).kind, of(**e).tier) == (CompetitionKind::Cup, 0));
    let numbers: BTreeMap<&str, u16> = (w.entries_of(*cup.unwrap()).iter())
        .map(|e| &w.entries[e.index()])
        .map(|e| (name(&w, e.team), e.seed))
        .collect();
    assert_eq!(numbers.len(), 44);
    let chosen = ["Marine", "Phare", "Dockers", "Trois 1"].map(|club| numbers[club]);
    assert_eq!(chosen, [1, 2, 21, 44]);
    assert_eq!(numbers.get("Trois 0"), None);

    // the cup of one division is called so
    let honours = honours_lines(&w, ofm_world::NationId(0));
    let last = |l: &&String| l.starts_with("    Coupe de la division 3 : Trois ");
    assert!(honours.iter().any(|l| last(&l)), "{honours:?}");

    // every screen of these competitions can be drawn
    for &e in w.editions_of_season(season) {
        assert!(!view(&w, None, &Screen::Edition(e)).title.is_empty());
    }
}

#[test]
fn what_makes_no_sense_is_refused_where_it_is() {
    assert_eq!(problems(&[]), [""; 0]);
    let one = |found: Vec<String>, what: &str| {
        assert!(found.len() == 1 && found[0].contains(what), "{found:?}");
    };
    let clubs_with = |from: &str, to: &str| {
        let text = clubs().replacen(from, to, 1);
        assert_ne!(text, clubs());
        problems(&[("clubs.csv", &text)])
    };
    one(
        clubs_with("Phare,,,2", "Phare,,,45"),
        "cup_rank : 45, il n'y a que 44",
    );
    one(
        clubs_with("Phare,,,2", "Phare,,,1"),
        "cup_rank : un autre club",
    );
    one(
        clubs_with("1,Marine,\n", "1,Marine,43\n"),
        "ne joue pas la coupe",
    );
    let mut crowd = clubs();
    for i in 2..6 {
        let (from, to) = (format!("Trois {i},{},,", i % 3 + 1), 30 + i);
        crowd = crowd.replace(&format!("{from}\n"), &format!("{from}{to}\n"));
    }
    one(problems(&[("clubs.csv", &crowd)]), "5 clubs invités");

    one(clubs_with("Trois 7,2,", "Trois 7,,"), "n'a pas de groupe");
    let matches =
        |change: &dyn Fn(&str) -> String| problems(&[("fixtures.csv", &change(&fixtures()))]);
    let across = matches(&|text| {
        let line = text.lines().nth(1).unwrap();
        let away = line.rsplit(',').next().unwrap();
        text.replacen(line, &line.replace(away, "Trois 1"), 1)
    });
    assert!(
        across.iter().any(|p| p.contains("même groupe")),
        "{across:?}"
    );
    let short = matches(&|text| {
        let last = text.trim_end().rfind('\n').unwrap();
        text[..=last].to_owned()
    });
    one(short, "1139 matchs donnés sur 1140");

    // rules that are refused say nothing of the groups
    let wrong = files(&[])["rules/nations/four-doors.toml"].replace("title = 1", "title = 3");
    one(
        problems(&[("rules/nations/four-doors.toml", &wrong)]),
        "level_on_points",
    );

    // a nation whose cup is drawn has no numbers
    let drawn = files(&[])["rules/nations/four-doors.toml"].clone();
    let (start, end) = (
        drawn.find("[cup.bracket]").unwrap(),
        drawn.find("[league_cup]").unwrap(),
    );
    let drawn = format!("{}{}", &drawn[..start], &drawn[end..]).replace(
        "entry_rounds = []\n",
        "entry_rounds = [2, 1]\nfull = { round = 2, clubs = 32 }\n",
    );
    let found = problems(&[("rules/nations/four-doors.toml", &drawn)]);
    assert!(
        found.iter().any(|p| p.contains("il n'y a que 0 places")),
        "{found:?}"
    );
}
