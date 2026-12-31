//! Exit criterion of milestone 16: a content says how a season really begins (squads, fixtures, coaches, countries), and it
//! is played that way.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, assemble};
use ofm_core::Date;
use ofm_sim::{Simulation, transfer_window};
use ofm_view::matches::person_name;
use ofm_world::{
    ClubId, EditionId, GenParams, Job, NationId, PersonId, Role, TeamId, World, WorldSize,
    from_bytes, to_bytes,
};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn d(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "compact"
calendar = "autumn-spring-break"
strength = 5
transfers_from = "2027-01-01"
[[divisions]]
name = "Ligue Une"
clubs = 10
[[divisions]]
name = "Ligue Deux"
clubs = 10
"#;

const CLUBS: usize = 10;
/// A full squad has nobody invented; the last club gives a few players only.
const SQUAD: usize = 20;
const POSITIONS: [&str; 9] = [
    "goalkeeper",
    "centre_back",
    "full_back",
    "defensive_mid",
    "central_mid",
    "wide_mid",
    "attacking_mid",
    "winger",
    "striker",
];
const CODES: [&str; 5] = ["ORV", "VAL", "TIR", "MOR", "ZED"];

fn clubs() -> String {
    let mut text = String::from(
        "nation,division,name,reputation,coach_first,coach_last,coach_birth,coach_nationality,last_season\n",
    );
    for c in 0..CLUBS {
        // the first club was third, the second one champion
        let last = [Some(3), Some(1)].get(c).copied().flatten();
        let last = last.map_or(String::new(), |rank: u8| rank.to_string());
        let coach = if c == 0 {
            "Mara,Tolvi,1971-05-06,TIR"
        } else {
            ",,,"
        };
        writeln!(text, "ORV,1,Club {c},{},{coach},{last}", 9_000 - 100 * c).unwrap();
    }
    text
}

fn players() -> String {
    let mut text =
        String::from("nation,club,first_name,last_name,birth,position,nationality,level\n");
    for c in 0..CLUBS {
        let count = if c + 1 == CLUBS { 5 } else { SQUAD };
        for i in 0..count {
            // two keepers, then every other position in turn
            let position = POSITIONS[if i < 2 { 0 } else { 1 + (i - 2) % 8 }];
            let code = CODES[i % CODES.len()];
            // one name is enough, as for many players
            let first = if i == 5 { "" } else { "Ilo" };
            let year = 1994 + i % 10;
            writeln!(
                text,
                "ORV,Club {c},{first},J{c}x{i},{year}-03-04,{position},{code},14.0"
            )
            .unwrap();
        }
    }
    text
}

/// Every Saturday from the end of August, each club at home and away against each other one.
fn fixtures() -> String {
    let mut text = String::from("nation,division,round,date,home,away\n");
    let n = CLUBS;
    for round in 0..2 * (n - 1) {
        let date = d(2026, 8, 22).add_days(7 * round as i32);
        let turn = round % (n - 1);
        for pair in 0..n / 2 {
            // the circle method
            let place = |k: usize| {
                if k == 0 {
                    0
                } else {
                    1 + (k - 1 + turn) % (n - 1)
                }
            };
            let (a, b) = (place(pair), place(n - 1 - pair));
            let swapped = (round >= n - 1) != (turn % 2 == 1 && pair == 0);
            let (home, away) = if swapped { (b, a) } else { (a, b) };
            writeln!(text, "ORV,1,{},{date},Club {home},Club {away}", round + 1).unwrap();
        }
    }
    text
}

const COUNTRIES: &str =
    "code,name,strength\nMOR,Morvane,40\nVAL,Valdorie,1\nTIR,Tirène,12\nZED,Zédie,\n";

fn files(more: &[(&str, &str)]) -> Files {
    let manifest = "format = 1\nid = \"orvanie\"\nname = \"Orvanie\"\nversion = \"1\"\n";
    let (clubs, players, fixtures) = (clubs(), players(), fixtures());
    let mut files: Files = [
        ("pack.toml", manifest),
        ("nations/orv.toml", NATION),
        ("clubs.csv", clubs.as_str()),
        ("players.csv", &players),
        ("fixtures.csv", &fixtures),
        ("countries.csv", COUNTRIES),
    ]
    .map(|(f, t)| (f.to_owned(), t.to_owned()))
    .into();
    for (file, text) in more {
        files.insert((*file).to_owned(), (*text).to_owned());
    }
    files
}

fn said(files: &Files) -> Vec<String> {
    let problems = match Pack::parse(files) {
        Err(problems) => problems,
        Ok(pack) => assemble(&data(), &[pack]).err().unwrap_or_default(),
    };
    problems.iter().map(ToString::to_string).collect()
}

fn begin(nations: u32) -> Simulation {
    begin_with(&files(&[]), nations)
}

fn begin_with(files: &Files, nations: u32) -> Simulation {
    let pack = Pack::parse(files).unwrap_or_else(|p| panic!("{p:?}"));
    let setup = assemble(&data(), &[pack]).unwrap_or_else(|p| panic!("{p:?}"));
    let params = GenParams {
        nations,
        ..GenParams::preset(WorldSize::Demo)
    };
    setup.new_game(&params, 7).unwrap()
}

fn club(w: &World, name: &str) -> ClubId {
    let at = w.clubs.iter().position(|c| w.names.get(c.name) == name);
    ClubId::from_index(at.unwrap_or_else(|| panic!("{name}")))
}

/// The league of a season of the first nation, the oldest first.
fn league(w: &World, season: usize) -> EditionId {
    w.editions_of_season(w.seasons_of(NationId(0))[season])[0]
}

fn squad(w: &World, team: TeamId, on: Date) -> Vec<PersonId> {
    let contracts = w.contracts_of_team(team).iter();
    let there = contracts.map(|c| &w.contracts[c.index()]);
    let there = there.filter(|c| c.start <= on && c.end >= on);
    let there = there.map(|c| c.person);
    there.filter(|p| w.persons[p.index()].is_player()).collect()
}

#[test]
fn a_season_begins_and_is_played_as_the_content_says() {
    let mut sim = begin(2);
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    let name = |p: PersonId| person_name(w, p);

    // two nations play; the strongest country gave its name to the invented one, the others have no league
    let code = |n: usize| std::str::from_utf8(&w.nations[n].code).unwrap().to_owned();
    let codes: Vec<String> = (0..w.nations.len()).map(code).collect();
    assert_eq!(codes, ["ORV", "VAL", "TIR", "MOR", "ZED"]);
    assert_eq!(w.names.get(w.nations[1].name), "Valdorie");
    let playing: Vec<NationId> = w.nations_in_play().collect();
    assert_eq!(playing, [NationId(0), NationId(1)]);

    // nobody unknown in a full squad, everybody has his own country and may have a single name
    let first = club(w, "Club 0");
    let there = squad(w, w.senior_team(first), w.meta.today);
    assert_eq!(there.len(), SQUAD);
    for (i, p) in there.iter().enumerate() {
        let nation = w.persons[p.index()].nation;
        assert_eq!(code(nation.index()), CODES[i % CODES.len()], "{}", name(*p));
    }
    assert_eq!(name(there[5]), "J0x5");
    assert_eq!(name(there[6]), "Ilo J0x6");
    // a club that gives five players is completed
    let last = club(w, "Club 9");
    assert!(squad(w, w.senior_team(last), w.meta.today).len() >= 23);

    let (coach, _) = w.head_coach(first, w.meta.today).unwrap();
    let c = &w.persons[coach.index()];
    assert_eq!(name(coach), "Mara Tolvi");
    assert_eq!(
        (c.role, c.birth),
        (Role::Staff(Job::HeadCoach), d(1971, 5, 6))
    );
    assert_eq!(code(c.nation.index()), "TIR");

    // the season before
    let rank = |club: ClubId| {
        let of = |o: &&ofm_world::Outcome| o.team == w.senior_team(club);
        let all = w.outcomes_of(league(w, 0)).iter();
        let own = all.map(|o| &w.outcomes[o.index()]).find(of);
        own.unwrap().position
    };
    assert_eq!((rank(first), rank(club(w, "Club 1"))), (3, 1));

    // the fixtures given, on their days
    let given: BTreeSet<(Date, String, String)> = fixtures()
        .lines()
        .skip(1)
        .map(|l| {
            let cells: Vec<&str> = l.split(',').collect();
            let day: Vec<u16> = cells[3].split('-').map(|n| n.parse().unwrap()).collect();
            let day = d(day[0].into(), day[1] as u8, day[2] as u8);
            (day, cells[4].to_owned(), cells[5].to_owned())
        })
        .collect();
    assert_eq!(given.len(), 90);
    let team = |t: TeamId| w.names.get(w.clubs[w.teams[t.index()].club().index()].name);
    let planned: BTreeSet<_> = (w.fixtures_of(league(w, 1)).iter())
        .map(|f| &w.fixtures[f.index()])
        .map(|f| {
            let on = f.moved_from.unwrap_or(f.date);
            (on, team(f.home).to_owned(), team(f.away).to_owned())
        })
        .collect();
    assert!(planned == given);

    // no transfer before the day, some after
    let from = d(2027, 1, 1);
    assert_eq!(transfer_window(w, NationId(0), d(2026, 8, 1)), None);
    assert_eq!(
        transfer_window(w, NationId(0), from),
        Some((from, d(2027, 1, 31)))
    );
    sim.advance_until(from);
    let w = sim.world();
    // players who came to a club of the nation, or left one for another club
    let moves = |w: &World| {
        let home = |c: &ofm_world::Contract| w.nation_of_team(c.team) == NationId(0);
        let club = |c: &ofm_world::Contract| w.teams[c.team.index()].club();
        let moved = |c: &&ofm_world::Contract| {
            let all = w.contracts_of_person(c.person).iter();
            let all = all.map(|o| &w.contracts[o.index()]);
            let before: Vec<_> = all.filter(|o| o.start < c.start).collect();
            w.persons[c.person.index()].is_player()
                && (d(2026, 7, 2)..=w.meta.today).contains(&c.start)
                && before.iter().all(|o| club(o) != club(c))
                && (home(c) || before.iter().any(|o| home(o)))
        };
        w.contracts.iter().filter(moved).count()
    };
    assert_eq!(moves(w), 0);
    let played = |w: &World| {
        let all = w.fixtures_of(league(w, 1)).iter();
        all.filter(|f| w.fixtures[f.index()].score.is_some())
            .count()
    };
    assert_eq!(played(w), 90);

    sim.advance_until(d(2027, 2, 1));
    assert!(moves(sim.world()) > 0);

    // the next season is planned by the game
    sim.advance_until(d(2027, 8, 20));
    let w = sim.world();
    assert_eq!(w.fixtures_of(league(w, 2)).len(), 90);
    assert_eq!(w.validate(), Ok(()));
    let again = from_bytes(&to_bytes(w)).unwrap();
    assert!(again == *w);
}

#[test]
fn countries_without_a_league_leave_the_rest_of_the_world_alone() {
    // eight nations: they have teams and play each other, the countries without a league do not
    let mut sim = begin(8);
    let w = sim.world();
    let playing: Vec<NationId> = w.nations_in_play().collect();
    assert_eq!((playing.len(), w.nations.len()), (8, 8));
    // four countries for seven invented nations: the strongest nations have their names, in their order
    let mut named: Vec<_> = (w.nations.iter().skip(1))
        .map(|n| (n.strength, w.names.get(n.name)))
        .collect();
    named.sort_unstable();
    let named: Vec<&str> = named.iter().take(4).map(|n| n.1).collect();
    assert_eq!(named, ["Valdorie", "Tirène", "Morvane", "Zédie"]);

    // nations and clubs live through two seasons
    sim.advance_seasons(2);
    assert_eq!(sim.world().validate(), Ok(()));

    let mut few = begin(1);
    few.advance_seasons(2);
    let w = few.world();
    assert_eq!(w.nations.len(), 5);
    assert_eq!(w.nations_in_play().count(), 1);
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn a_country_keeps_the_rules_and_the_calendar_it_is_given() {
    let text = "code,name,strength,profile,calendar\nMOR,Morvane,40,,\nVAL,Valdorie,1,broad,calendar-year\n\
                TIR,Tirène,12,ladder,autumn-spring-festive\nZED,Zédie,,compact,autumn-spring-break\n";
    let files = files(&[("countries.csv", text)]);
    let pack = Pack::parse(&files).unwrap();
    assert_eq!(pack.files()["countries.csv"], text);
    let mut sim = begin_with(&files, 8);
    let of = |name: &str| {
        let w = sim.world();
        let n = w.nations.iter().find(|n| w.names.get(n.name) == name);
        let n = n.unwrap();
        let profile = &w.rules.profiles[usize::from(n.profile)].name;
        let calendar = &w.rules.calendars[usize::from(n.calendar)].name;
        (profile.clone(), calendar.clone())
    };
    let pair = |p: &str, c: &str| (p.to_owned(), c.to_owned());
    assert_eq!(of("Valdorie"), pair("broad", "calendar-year"));
    assert_eq!(of("Tirène"), pair("ladder", "autumn-spring-festive"));
    assert_eq!(of("Zédie"), pair("compact", "autumn-spring-break"));
    sim.advance_seasons(1);
    assert_eq!(sim.world().validate(), Ok(()));
}

#[test]
fn the_same_content_and_seed_give_the_same_world() {
    let run = || {
        let mut sim = begin(2);
        sim.advance_until(d(2026, 10, 1));
        to_bytes(sim.world())
    };
    assert!(run() == run());
}

#[test]
fn every_mistake_in_the_new_files_is_told_with_its_place() {
    let all = fixtures();
    let change = |from: &str, to: &str| {
        assert!(all.contains(from), "{from}");
        said(&files(&[("fixtures.csv", &all.replacen(from, to, 1))]))
    };
    let has = |problems: Vec<String>, words: &[&str]| {
        let found = |p: &String| words.iter().all(|w| p.contains(w));
        assert!(problems.iter().any(found), "{words:?} : {problems:?}");
    };
    assert!(said(&files(&[])).is_empty());
    let line = all.lines().nth(1).unwrap().to_owned();
    has(change("Club 0", "Club X"), &["fixtures.csv", "Club X"]);
    has(change(&format!("{line}\n"), ""), &["Ligue Une", "89", "90"]);
    has(change(&line, &format!("{line}\n{line}")), &["deux fois"]);
    has(
        change("2026-08-22", "2026-06-22"),
        &["2026-06-22", "saison"],
    );
    has(change("2026-08-22", "2026-08-28"), &["jours"]);
    // not every club of the division is there
    let fewer: String = clubs()
        .lines()
        .take(CLUBS)
        .map(|l| format!("{l}\n"))
        .collect();
    has(
        said(&files(&[("clubs.csv", &fewer)])),
        &["Ligue Une", "9", "10"],
    );

    let country = |text: &str| said(&files(&[("countries.csv", text)]));
    has(
        country("code,name\nVAL,Valdorie\nTIR,Tirène\nMOR,Morvane\n"),
        &["ZED"],
    );
    // the same country told twice is one country
    assert!(country(&format!("{COUNTRIES}ORV,Orvanie,3\n")).is_empty());
    has(
        country(&format!("{COUNTRIES}ORV,Orvanie libre,3\n")),
        &["ORV"],
    );
    has(
        country(&format!("{COUNTRIES}VAL,Valdorie bis,3\n")),
        &["VAL"],
    );
    let ruled = |rules: &str| {
        country(&format!(
            "code,name,profile,calendar\nVAL,Valdorie,,\nTIR,Tirène,,\nMOR,Morvane,,\nZED,Zédie,{rules}\n"
        ))
    };
    assert!(ruled("broad,").is_empty());
    has(ruled("large,"), &["profile", "large", "broad"]);
    has(ruled(",hiver"), &["calendar", "hiver", "calendar-year"]);
    let late = NATION.replace("2027-01-01", "bientôt");
    has(
        said(&files(&[("nations/orv.toml", &late)])),
        &["transfers_from"],
    );
    let ranks = clubs()
        .replace(",,,,,1\n", ",,,,,3\n")
        .replace(",,,,1\n", ",,,,3\n");
    has(said(&files(&[("clubs.csv", &ranks)])), &["last_season"]);
}

#[test]
fn a_content_with_the_new_files_is_written_back_the_same() {
    let pack = Pack::parse(&files(&[])).unwrap();
    let again = Pack::parse(&pack.files()).unwrap();
    assert!(again == pack);
    assert_eq!((pack.fixtures.len(), pack.countries.len()), (90, 4));
}
