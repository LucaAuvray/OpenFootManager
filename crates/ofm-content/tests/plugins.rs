//! Scripts of the contents: what they show, what they are told, and what they can never do.

use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, Plugins, Problem};
use ofm_rules::RuleSet;
use ofm_sim::{Judge, Simulation, believed_value, new_game, outlook, player_value};
use ofm_view::view;
use ofm_view::view::{Block, Screen, Tone, View};
use ofm_world::{ClubId, GenParams, PersonId, WorldSize};

fn game() -> (Simulation, usize) {
    let data: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let rules = RuleSet::load_dir(&data).unwrap();
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules, 7).unwrap();
    let me = sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
    sim.advance_day();
    (sim, me)
}

const MANIFEST: &str = "format = 1\nid = \"essai\"\nname = \"Essai\"\nversion = \"1\"\napi = 1\n";

fn files(script: &str) -> Files {
    let texts = [("pack.toml", MANIFEST), ("scripts/a.rhai", script)];
    texts.map(|(p, t)| (p.to_owned(), t.to_owned())).into()
}

fn plugins(script: &str) -> Plugins {
    let pack = Pack::parse(&files(script)).unwrap_or_else(|p| panic!("{p:#?}"));
    Plugins::load(&[pack])
}

/// The screen a body makes.
fn shown(sim: &mut Simulation, me: usize, body: &str) -> View {
    let script = format!(
        "fn screens() {{ [#{{ id: \"s\", title: \"Essai\" }}] }}\nfn screen(id, arg) {{\n{body}\n}}\n"
    );
    let mut plugins = plugins(&script);
    let screen = plugins.menu()[0].1.clone();
    plugins.view(sim, Some(me), &screen)
}

fn table(v: &View) -> &ofm_view::view::Table {
    let found = v.each().into_iter().find_map(|b| match b {
        Block::Table(t) => Some(t),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{:#?}", v.blocks))
}

/// The reason why a screen was not drawn.
fn failure(v: &View) -> Option<&str> {
    match v.blocks.as_slice() {
        [Block::Heading(h), Block::Lines(lines)] if h == "Ce greffon s'est arrêté" => {
            assert_eq!(lines[0].tone, Tone::Bad);
            Some(&lines[0].text)
        }
        _ => None,
    }
}

#[test]
fn a_script_shows_a_screen_like_those_of_the_game() {
    let (mut sim, me) = game();
    let before = sim.world().clone();
    let v = shown(
        &mut sim,
        me,
        r##"
        let team = squad(my_club());
        team.sort(|a, b| b.level - a.level);
        let rows = [];
        for p in team {
            rows.push([
                #{ text: p.name, player: p.id },
                p.age,
                #{ text: decimal(p.level, 1), key: p.level, tone: if p.level >= 140 { "good" } else { "plain" } },
                #{ text: money(p.value), key: p.value, hint: "Valeur" },
                (),
            ]);
        }
        let c = club(my_club());
        let mine = table(c.competition).filter(|r| r.club == c.id);
        [
            #{ heading: c.name },
            #{ table: #{
                columns: ["Joueur", #{ title: "Âge", number: true }, #{ title: "Niveau", number: true, hint: "Sur 20" }, "Valeur", ""],
                rows: rows,
                marked: [0],
            } },
            #{ columns: [
                [#{ lines: ["Rang " + mine[0].rank, #{ text: "Détail", screen: "s", arg: "7" }] }],
                [#{ bars: [#{ label: "Forme", value: 30, max: 40 }] }],
            ] },
        ]
        "##,
    );
    assert_eq!(failure(&v), None);
    assert_eq!(v.title, "Essai");
    let w = sim.world();
    let team = w.senior_team(ClubId(3));
    let squad = w.squad_at(team, w.meta.today);
    let squad: Vec<PersonId> = squad.filter(|p| w.persons[p.index()].is_player()).collect();
    let t = table(&v);
    assert_eq!(
        (t.rows.len(), t.columns.len(), &t.marked[..]),
        (squad.len(), 5, &[0][..])
    );
    let levels: Vec<i64> = t.rows.iter().map(|r| r[2].key.unwrap()).collect();
    assert!(levels.is_sorted_by(|a, b| a >= b), "{levels:?}");
    let players = v
        .links()
        .into_iter()
        .filter(|l| matches!(l, Screen::Player(p) if squad.contains(p)));
    assert_eq!(players.count(), squad.len());
    let own = Screen::Plugin {
        pack: "essai".into(),
        id: "s".into(),
        arg: "7".into(),
    };
    assert!(v.links().contains(&own));
    assert!(
        v.each()
            .iter()
            .any(|b| matches!(b, Block::Bars(bars) if bars[0].text == "30"))
    );
    assert!(*sim.world() == before, "a script changed the world");
}

/// A script knows no more than the manager who looks at its screen.
#[test]
fn a_script_is_told_what_the_scouts_believe() {
    let (mut sim, me) = game();
    let body = r##"
        let rows = [];
        for c in [my_club(), 9] {
            for p in squad(c) {
                rows.push([c, p.id, p.level, p.potential, p.value, p.wage, attribute(p.id, "passing"), p.known]);
            }
        }
        [#{ table: #{ columns: ["Club", "Joueur", "", "", "", "", "", ""], rows: rows } }]
        "##;
    let v = shown(&mut sim, me, body);
    assert_eq!(failure(&v), None);
    let w = sim.world();
    let judge = Judge::new(w, Some(ClubId(3)));
    let (mut own, mut others, mut wrong) = (0, 0, 0);
    for row in &table(&v).rows {
        let told: Vec<i64> = row.iter().map(|c| c.text.parse().unwrap()).collect();
        let person = PersonId(told[1] as u32);
        let (p, seen) = (&w.persons[person.index()], judge.of(person));
        let truth = [
            p.ability(&w.rules).into(),
            outlook(w, person, w.meta.today).into(),
            player_value(w, person, w.meta.today),
        ];
        let passing = p.attr(ofm_world::Attr::Passing);
        if told[0] == 3 {
            own += 1;
            assert_eq!((&told[2..5], told[6]), (&truth[..], passing.into()));
            assert_eq!(told[7], 100);
        } else {
            others += 1;
            wrong += u32::from(told[2..5] != truth);
            assert_eq!(told[2], i64::from(seen.level));
            assert_eq!(told[3], i64::from(seen.potential));
            assert_eq!(told[4], believed_value(w, person, &seen));
            let (low, high) = seen.attr(p, ofm_world::Attr::Passing);
            assert!((low.into()..=high.into()).contains(&told[6]));
            assert!(told[7] < 100);
        }
    }
    assert!(
        own > 15 && others > 15 && wrong > others / 2,
        "{own} {others} {wrong}"
    );
}

#[test]
fn the_world_a_script_reads_is_whole() {
    let (mut sim, me) = game();
    for _ in 0..80 {
        sim.advance_day();
    }
    let v = shown(
        &mut sim,
        me,
        r##"
        let all = competitions();
        let league = all.filter(|c| c.kind == "league" && c.tier == 1)[0];
        let stats = stats(league.id);
        stats.sort(|a, b| b.goals - a.goals);
        let best = player(stats[0].player);
        let games = fixtures(my_club());
        let played = games.filter(|m| m.played);
        let m = played[0];
        let n = nations()[0];
        [#{ lines: [
            "auj " + today() + " " + date_text(today()),
            "écart " + days_between(games[0].date, games[1].date),
            "comp " + league.name + " " + league.nation,
            "buteur " + best.name + " " + best.goals + " " + best.matches + " " + attribute(best.id, "shooting"),
            "match " + m.home_name + " " + m.home_goals + "-" + m.away_goals + " " + m.away_name,
            "clubs " + clubs(n.id).len() + " " + clubs().len() + " " + matches(league.id).len(),
            "actu " + news().len(),
            #{ text: "a", player: best.id }, #{ text: "b", club: m.home }, #{ text: "c", game: m.id },
            #{ text: "d", competition: m.competition }, #{ text: "e", club: () },
        ] }]
        "##,
    );
    assert_eq!(failure(&v), None);
    let Block::Lines(lines) = &v.blocks[0] else {
        panic!("{v:#?}");
    };
    assert!(lines[0].text.starts_with("auj 2026-") && lines[0].text.ends_with("/2026"));
    assert!(!lines[3].text.contains(" 0 "), "{}", lines[3].text);
    assert!(matches!(
        v.links()[..],
        [
            Screen::Player(_),
            Screen::Club(_),
            Screen::Match(_),
            Screen::Edition(_)
        ]
    ));
    for link in v.links() {
        assert!(!view(sim.world(), Some(me), &link).title.is_empty());
    }
}

#[test]
fn what_a_script_does_wrong_stops_it_and_not_the_game() {
    let (mut sim, me) = game();
    let before = sim.world().clone();
    let long = "let r = []; for i in 0..3000 { r.push([i]); } [#{ table: #{ columns: [\"a\"], rows: r } }]";
    for (body, expected) in [
        ("loop {}", "trop de calculs"),
        ("let s = \"abcd\"; loop { s += s; }", "trop volumineu"),
        ("let a = [0]; loop { a += a; }", "trop volumineu"),
        ("let a = [\"x\"]; loop { a.push(a); }", "trop"),
        ("screen(id, arg)", "trop d'appels"),
        ("loop { squad(my_club()); }", "trop de données lues"),
        ("loop { news(); }", "trop de données lues"),
        ("player(-1)", "aucun joueur -1"),
        ("player(999999999)", "aucun joueur 999999999"),
        ("club(4294967299)", "aucun club 4294967299"),
        ("table(999999)", "aucune compétition 999999"),
        (
            "attribute(0, \"potential\")",
            "aucun attribut « potential »",
        ),
        ("date_text(\"hier\")", "« hier »"),
        ("throw \"assez\"", "assez"),
        ("nothing_like_it()", "nothing_like_it"),
        ("player(0).potentiel", "potentiel"),
        ("1 / 0", "ligne 3"),
        ("9223372036854775807 + 1", "ligne 3"),
        ("42", "une liste de blocs"),
        ("[#{ tabel: 1 }]", "« tabel »"),
        ("[#{ heading: \"a\", lines: [] }]", "bloc 1"),
        ("[#{ heading: \"a\" }, #{ lines: 3 }]", "bloc 2"),
        (
            "[#{ lines: [#{ text: \"a\", player: 999999999 }] }]",
            "aucun joueur",
        ),
        (
            "[#{ lines: [#{ text: \"a\", tone: \"rouge\" }] }]",
            "« rouge »",
        ),
        ("[#{ lines: [#{ texte: \"a\" }] }]", "« texte »"),
        (
            "[#{ table: #{ columns: [\"a\", \"b\"], rows: [[1]] } }]",
            "1 case pour 2 colonnes",
        ),
        (
            "[#{ table: #{ columns: [\"a\"], rows: [], marked: [4] } }]",
            "marked",
        ),
        ("[#{ columns: [[#{ columns: [] }]] }]", "« columns »"),
        ("[#{ bars: [#{ label: \"a\", value: 1, max: 0 }] }]", "max"),
        (long, "2000"),
    ] {
        let v = shown(&mut sim, me, body);
        let why = failure(&v).unwrap_or_else(|| panic!("{body} : {:#?}", v.blocks));
        assert!(why.contains(expected), "{body} : {why}");
        assert!(why.starts_with("scripts/a.rhai"), "{why}");
    }
    assert!(*sim.world() == before, "a script changed the world");
}

#[test]
fn a_script_knows_no_more_than_a_coach() {
    let (mut sim, me) = game();
    let v = shown(
        &mut sim,
        me,
        "let r = []; for p in squad(my_club(), \"under19\") { r.push([p.id, p.potential]); } \
         [#{ table: #{ columns: [\"a\", \"b\"], rows: r } }]",
    );
    let w = sim.world();
    let mut told_apart = 0;
    for row in &table(&v).rows {
        let person = PersonId(row[0].key.unwrap() as u32);
        let guess = outlook(w, person, w.meta.today);
        assert_eq!(row[1].key, Some(guess.into()));
        told_apart += i32::from(guess != i32::from(w.persons[person.index()].potential) * 10);
    }
    assert!(told_apart > 3, "the true potential shows");
}

#[test]
fn a_script_comments_the_news_and_may_stop_the_days() {
    let (mut sim, me) = game();
    let mut plugins = plugins(
        "fn on_event(e) {\n\
           if e.kind in [\"win\", \"big_win\"] { return \"Bravo : \" + e.text; }\n\
           if e.kind in [\"defeat\", \"heavy_defeat\"] {\n\
             return #{ text: \"Aïe\", stop: true, club: e.other, tone: \"bad\" };\n\
           }\n\
         }",
    );
    assert!(plugins.menu().is_empty());
    let (mut praised, mut stopped, mut listed) = (0, 0, 0);
    for _ in 0..240 {
        sim.advance_day();
        for told in plugins.stops(&mut sim, Some(me)) {
            assert_eq!((told.text.as_str(), told.tone), ("Aïe", Tone::Bad));
            assert!(matches!(told.open, Some(Screen::Club(_))));
            stopped += 1;
        }
        let mut v = view(sim.world(), Some(me), &Screen::News(None));
        plugins.comment(&mut sim, Some(me), &mut v);
        let lines = v.each().into_iter().filter_map(|b| match b {
            Block::Lines(cells) => Some(cells),
            _ => None,
        });
        let texts: Vec<&str> = lines.flatten().map(|c| c.text.as_str()).collect();
        praised += texts.iter().filter(|t| t.starts_with("Bravo : ")).count();
        listed += texts.iter().filter(|t| **t == "Aïe").count();
    }
    assert!(praised > 0 && stopped > 0, "{praised} {stopped}");
    assert!(listed > stopped, "a comment stays with its news");
}

#[test]
fn a_faulty_comment_is_told_once_and_the_news_stay() {
    let (mut sim, me) = game();
    let mut plugins = plugins("fn on_event(e) { loop {} }");
    for _ in 0..60 {
        sim.advance_day();
    }
    let plain = view(sim.world(), Some(me), &Screen::News(None));
    let mut v = plain.clone();
    plugins.comment(&mut sim, Some(me), &mut v);
    assert_ne!(v, plain);
    let text = format!("{:?}", v.blocks);
    assert_eq!(text.matches("trop de calculs").count(), 1, "{text}");
    assert!(
        plugins.stops(&mut sim, Some(me)).is_empty(),
        "days would never go by"
    );
}

#[test]
fn broken_scripts_are_told_when_the_content_is_read() {
    let said = |files: &Files| -> Vec<String> {
        let problems: Vec<Problem> = Pack::parse(files).unwrap_err();
        problems.iter().map(ToString::to_string).collect()
    };
    let ok = "fn screens() { [#{ id: \"s\", title: \"T\" }] }\nfn screen(id, arg) { [] }\n";
    assert!(Pack::parse(&files(ok)).is_ok());
    for (script, expected) in [
        ("fn screens() {\n  [\n}\n", "scripts/a.rhai, ligne 3 : "),
        ("fn screens() { nothing }", "nothing"),
        ("fn screens() { eval(\"1\") }", "eval"),
        ("fn hello() { 1 }", "screens"),
        (
            "fn screens() { [#{ id: \"s\", title: \"T\" }] }",
            "screen(id, arg)",
        ),
        ("fn screens() { 3 }\nfn screen(id, arg) { [] }", "screens()"),
        (
            "fn screens() { [#{ id: \"s\" }] }\nfn screen(id, arg) { [] }",
            "title",
        ),
        (
            "fn screens() { today() }\nfn screen(id, arg) { [] }",
            "hors d'une partie",
        ),
        (
            "fn screens() { loop {} }\nfn screen(id, arg) { [] }",
            "trop de calculs",
        ),
    ] {
        let all = said(&files(script));
        assert!(
            all.iter().any(|p| p.contains(expected)),
            "{script}\n{all:#?}"
        );
    }
    let mut twice = files(ok);
    twice.insert("scripts/b.rhai".into(), ok.into());
    assert!(said(&twice)[0].contains("scripts/b.rhai : l'écran « s » existe déjà"));
    for (api, expected) in [("", "api = 1"), ("api = 2\n", "api 2")] {
        let mut other = files(ok);
        other.insert("pack.toml".into(), MANIFEST.replace("api = 1\n", api));
        assert!(said(&other)[0].contains(expected), "{:?}", said(&other));
    }
}

#[test]
fn a_screen_of_a_content_that_is_gone_says_so() {
    let (mut sim, me) = game();
    let gone = Screen::Plugin {
        pack: "parti".into(),
        id: "s".into(),
        arg: String::new(),
    };
    let v = Plugins::load(&[]).view(&mut sim, Some(me), &gone);
    assert!(format!("{:?}", v.blocks).contains("n'est pas installé"));
    assert_eq!(v, view(sim.world(), Some(me), &gone));
}

/// Whatever a script does, the game waits for it a second at most.
#[test]
#[cfg(not(debug_assertions))]
fn the_worst_script_is_stopped_in_time() {
    let (mut sim, me) = game();
    for body in [
        "loop {}",
        "let s = \"abcdefgh\"; for i in 0..15 { s += s; } loop { s.contains(\"zz\"); }",
        "let s = \"a\"; loop { s.pad(500000, \"b\"); let t = s + \"c\"; }",
        "let a = []; a.pad(19000, \"x\"); loop { let b = a; b.push(1); b.reverse(); }",
        "loop { squad(0); }",
        "loop { table(1); }",
        "loop { news(); }",
        "loop { clubs(); }",
        "loop { fixtures(0); }",
        "loop { player(0); }",
        "fn_that = |x| x; loop {}",
    ] {
        let start = std::time::Instant::now();
        let v = shown(&mut sim, me, &format!("let fn_that = 0; {body}"));
        let time = start.elapsed();
        println!("{time:>10.1?}  {body}  {:?}", failure(&v));
        assert!(failure(&v).is_some(), "{body}");
        assert!(time.as_millis() < 1_500, "{body} : {time:?}");
    }
}

/// The matches between nations are matches like the others, of teams that belong to no club.
#[test]
fn a_script_reads_the_competitions_between_nations() {
    let data: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let params = GenParams {
        nations: 8,
        clubs: 96,
        persons: 96 * ofm_world::generate::PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Demo)
    };
    let mut sim = new_game(&params, RuleSet::load_dir(&data).unwrap(), 11).unwrap();
    let me = sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
    sim.advance_until(ofm_core::Date::from_ymd(2026, 9, 28).unwrap());
    let v = shown(
        &mut sim,
        me,
        r##"
        let between = competitions().filter(|c| c.kind == "international");
        let c = between[0];
        let played = matches(c.id).filter(|m| m.played);
        let m = played[0];
        let s = stats(c.id)[0];
        let p = player(s.player);
        [#{ lines: [
            c.name,
            "" + (m.home == ()) + " " + (m.home_name != ""),
            "" + (s.club == ()) + " " + s.club_name,
            "" + (p.caps >= s.matches),
            "" + table(c.id).len(),
        ] }]
        "##,
    );
    assert_eq!(failure(&v), None);
    let Block::Lines(lines) = &v.blocks[0] else {
        panic!("{:?}", v.blocks);
    };
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!((texts[0], texts[1]), ("Série des Nations", "true true"));
    assert!(
        texts[2].starts_with("true ") && texts[2].len() > 5,
        "{texts:?}"
    );
    assert_eq!((texts[3], texts[4]), ("true", "0"));
}
