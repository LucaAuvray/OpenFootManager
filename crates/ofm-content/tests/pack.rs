//! A content is read, checked whole, laid over the game and written back.

use std::path::{Path, PathBuf};

use ofm_content::{
    Files, Pack, Plugins, archive, assemble, attributes, read, read_archive, write_dir,
};
use ofm_sim::Simulation;
use ofm_view::view::Block;
use ofm_world::generate::generate_with;
use ofm_world::{GenParams, World, WorldSize};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

const PACK: &str = r#"
format = 1
id = "orvanie"
name = "Orvanie"
version = "0.1"
"#;
const NATION: &str = r#"
code = "ORV"
name = "Orvanie"
profile = "compact"
calendar = "calendar-year"
[[divisions]]
name = "Ligue Une"
clubs = 10
[[divisions]]
name = "Ligue Deux"
clubs = 10
"#;

fn files(more: &[(&str, &str)]) -> Files {
    let base = [("pack.toml", PACK), ("nations/orv.toml", NATION)];
    let all = base.iter().chain(more);
    all.map(|(f, t)| (f.to_string(), t.to_string())).collect()
}

fn said(files: &Files) -> Vec<String> {
    let problems = match Pack::parse(files) {
        Err(problems) => problems,
        Ok(pack) => match assemble(&data(), &[pack]) {
            Err(problems) => problems,
            Ok(_) => return Vec::new(),
        },
    };
    problems.iter().map(ToString::to_string).collect()
}

fn play(packs: &[Pack]) -> Simulation {
    let setup = assemble(&data(), packs).unwrap_or_else(|p| panic!("{p:?}"));
    setup
        .new_game(&GenParams::preset(WorldSize::Demo), 7)
        .unwrap()
}

fn club_names(w: &World) -> Vec<&str> {
    w.clubs.iter().map(|c| w.names.get(c.name)).collect()
}

#[test]
fn a_nation_of_ten_lines_is_playable() {
    let sim = play(&[Pack::parse(&files(&[])).unwrap()]);
    let w = sim.world();
    assert_eq!((w.nations.len(), w.clubs.len()), (1, 20));
    assert_eq!(w.packs[0].id, "orvanie");
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn a_french_spreadsheet_is_read_like_any_other() {
    let clubs = "\u{feff}nation;division;name;city;capacity;color1\r\n\
                 ORV;1;\"Marine; Port-Orvan\";Port-Orvan;12000;#0a141e\r\n";
    let players = "nation;club;first_name;last_name;birth;position;level;passing;also;foot\n\
                   ORV;Marine;x\nORV;Marine;x\n";
    let all = said(&files(&[("clubs.csv", clubs), ("players.csv", players)]));
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[1].ends_with("players.csv, ligne 3 : 3 valeurs pour 10 colonnes"));
    let players = "nation;club;first_name;last_name;birth;position;level;passing;also;foot\n\
                   ORV;\"Marine; Port-Orvan\";Ilian;Kelm;2001-03-04;winger;14,5;17;striker:12 full_back:8;left\n";
    let pack = Pack::parse(&files(&[("clubs.csv", clubs), ("players.csv", players)])).unwrap();
    let kelm = &pack.players[0].player;
    assert_eq!((kelm.level, kelm.also.iter().sum::<u8>()), (Some(145), 20));
    // the world as it is written, before the months already played on the first day change him a little
    let setup = assemble(&data(), &[pack]).unwrap();
    let params = GenParams::preset(WorldSize::Demo);
    let w = &generate_with(&params, &setup.rules, &setup.content, 7);
    assert!(club_names(w).contains(&"Marine; Port-Orvan"));
    let kelm = w
        .persons
        .iter()
        .find(|p| w.names.get(p.last_name) == "Kelm");
    assert_eq!(kelm.unwrap().ability(&w.rules), 145);
}

#[test]
fn every_mistake_is_told_at_once_with_its_place() {
    let clubs = "nation,division,name,reputation,color1\n\
                 ORV,1,Marine,12000,#0a141e\n\
                 ORV,3,Dockers,,\n\
                 ZZZ,1,Phare,,bleu\n\
                 ORV,un,Brume,,\n\
                 ORV,2,,,\n";
    let players = "nation,club,first_name,last_name,birth,position,shoe\n\
                   ORV,Marine,Ilian,Kelm,04/03/2001,ailier,42\n";
    let all = said(&files(&[("clubs.csv", clubs), ("players.csv", players)]));
    for expected in [
        "clubs.csv, ligne 2 : colonne reputation, « 12000 » : il faut un nombre de 1 à 10000",
        "clubs.csv, ligne 4 : colonne color1, « bleu » : il faut une couleur comme #1a2b3c",
        "clubs.csv, ligne 5 : colonne division, « un » : il faut un nombre de 1 à 20",
        "clubs.csv, ligne 6 : colonne name : valeur manquante",
        "players.csv, ligne 1 : colonne inconnue « shoe »",
        "players.csv, ligne 2 : colonne birth, « 04/03/2001 » : il faut une date AAAA-MM-JJ",
        "players.csv, ligne 2 : colonne position, « ailier » : il faut goalkeeper, centre_back",
    ] {
        assert!(
            all.iter().any(|p| p.contains(expected)),
            "{expected}\n{all:#?}"
        );
    }
    assert_eq!(all.len(), 7, "{all:#?}");
    // once each value is right, what they refer to
    let clubs = "nation,division,name\nORV,1,Marine\nORV,3,Dockers\nZZZ,1,Phare\nORV,2,Marine\n";
    let players = "nation,club,first_name,last_name,birth,position\n\
                   ORV,Absent,Ilian,Kelm,2001-03-04,winger\n\
                   ORV,Marine,Ilian,Kelm,2020-03-04,winger\n";
    let all = said(&files(&[("clubs.csv", clubs), ("players.csv", players)]));
    for expected in [
        "clubs.csv, ligne 3 : ORV n'a pas de division 3",
        "clubs.csv, ligne 4 : aucun pays de code ZZZ",
        "clubs.csv, ligne 5 : ORV a déjà un club « Marine »",
        "players.csv, ligne 2 : aucun club « Absent » dans ORV",
        "players.csv, ligne 3 : né le 2020-03-04",
    ] {
        assert!(
            all.iter().any(|p| p.contains(expected)),
            "{expected}\n{all:#?}"
        );
    }
    assert_eq!(all.len(), 5, "{all:#?}");
}

#[test]
fn nations_and_rules_that_cannot_hold_are_refused() {
    let swap = |from: &str, to: &str| ("nations/orv.toml", NATION.replace(from, to));
    for ((file, text), expected) in [
        (
            ("pack.toml", PACK.replace("format = 1", "format = 2")),
            "format 2",
        ),
        (("pack.toml", PACK.replace("orvanie", "../orv")), "id"),
        (
            ("pack.toml", PACK.replace("version", "verzion")),
            "unknown field",
        ),
        (swap("compact", "absent"), "compact, "),
        (swap("calendar-year", "absent"), "calendar-year"),
        (swap("ORV", "orv"), "trois lettres"),
        (swap("clubs = 10", "clubs = 1"), "de 2 à 100"),
        (swap("clubs = 10", "clubs = 60"), "Orvanie"),
        (
            ("rules/defaults.toml", "legs = 12".into()),
            "rules/defaults.toml",
        ),
        (
            ("rules/defauts.toml", "legs = 2".into()),
            "rules/defauts.toml",
        ),
        (("club.csv", "nation".into()), "club.csv : fichier inconnu"),
        (("nations/orv2.toml", NATION.into()), "ORV est déjà"),
    ] {
        let mut files = files(&[]);
        files.insert(file.into(), text);
        let all = said(&files);
        assert!(
            all.iter().any(|p| p.contains(expected)),
            "{expected}\n{all:#?}"
        );
    }
}

#[test]
fn contents_add_up_and_never_overwrite_each_other() {
    let clubs = "nation,division,name\nORV,1,Marine\n";
    let first = files(&[("clubs.csv", clubs), ("rules/defaults.toml", "legs = 4")]);
    let more = "nation,club,first_name,last_name,birth,position\nORV,Marine,Ilian,Kelm,2001-03-04,winger\n";
    let second: Files = [
        ("pack.toml", PACK.replace("orvanie", "joueurs")),
        ("players.csv", more.into()),
    ]
    .map(|(f, t)| (f.to_string(), t))
    .into();
    let packs = [&first, &second].map(|f| Pack::parse(f).unwrap());
    let sim = play(&packs);
    let w = sim.world();
    assert!(w.persons.iter().any(|p| w.names.get(p.last_name) == "Kelm"));
    assert_eq!((w.packs.len(), w.rules.defaults.legs), (2, 4));
    // alone, it has nobody to play for
    let alone = assemble(&data(), &packs[1..]).err().unwrap();
    assert!(
        alone[0].to_string().contains("aucun club « Marine »"),
        "{alone:?}"
    );
    let twice = assemble(&data(), &[packs[0].clone(), packs[0].clone()]);
    let twice = twice.err().unwrap();
    assert!(twice[0].to_string().contains("deux fois"), "{twice:?}");
}

#[test]
fn a_content_is_the_same_as_a_folder_and_as_a_file() {
    let clubs = "nation,division,name,city,capacity,color1\n\
                 ORV,1,\"Marine, de \"\"Port\"\"\",Port-Orvan,12000,#0A141E\nORV,2,Phare,,,\n";
    let players = "nation,club,first_name,last_name,birth,position,level,also,heading\n\
                   ORV,Phare,Ilian,Kelm,2001-03-04,winger,14.5,striker:12,18\n";
    let house = "legs = 4\n";
    let files = files(&[
        ("clubs.csv", clubs),
        ("players.csv", players),
        ("rules/nations/compact.toml", house),
    ]);
    let pack = Pack::parse(&files).unwrap();
    let written = pack.files();
    assert_eq!(Pack::parse(&written).unwrap().files(), written, "stable");
    assert_eq!(written["rules/nations/compact.toml"], house);

    let folder = std::env::temp_dir().join(format!("ofm-content-{}", std::process::id()));
    write_dir(&folder, &Files::new(), &written).unwrap();
    std::fs::write(folder.join("LISEZMOI.md"), "à lire").unwrap();
    let back = read(&folder).unwrap();
    assert_eq!(back, written);
    let bytes = archive(&written);
    let file = folder.join("orvanie.ofmpack");
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(read(&file).unwrap(), written);

    // written over what was read: what is gone goes, what is not ours stays, what changed elsewhere is kept
    let mut fewer = written.clone();
    fewer.remove("players.csv");
    write_dir(&folder, &written, &fewer).unwrap();
    assert!(!folder.join("players.csv").exists() && folder.join("LISEZMOI.md").exists());
    std::fs::write(folder.join("clubs.csv"), "autre").unwrap();
    let e = write_dir(&folder, &fewer, &written).unwrap_err();
    assert!(e.to_string().contains("clubs.csv"), "{e}");
    assert!(!folder.join("players.csv").exists(), "rien n'est écrit");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_damaged_file_is_refused_without_harm() {
    let bytes = archive(&files(&[]));
    assert_eq!(read_archive(&bytes).unwrap(), files(&[]));
    for len in 0..bytes.len() {
        assert!(read_archive(&bytes[..len]).is_err(), "longueur {len}");
    }
    for at in 0..bytes.len() {
        let mut b = bytes.clone();
        b[at] ^= 0x55;
        assert!(read_archive(&b).is_err(), "octet {at}");
    }
    assert!(read_archive(b"PK\x03\x04 une archive d'ailleurs").is_err());
    // a path that leaves the folder is refused before anything is written
    for path in [
        "../pack.toml",
        "nations/../../x.toml",
        "C:/x.toml",
        "/x.toml",
        "nations\\x.toml",
    ] {
        let mut files = files(&[]);
        files.insert(path.into(), String::new());
        assert!(Pack::parse(&files).is_err(), "{path}");
        let folder = std::env::temp_dir().join(format!("ofm-out-{}", std::process::id()));
        assert!(write_dir(&folder, &Files::new(), &files).is_err(), "{path}");
        assert!(!folder.exists());
    }
}

#[test]
fn the_shipped_example_loads() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orvanie");
    let pack = Pack::parse(&read(&folder).unwrap()).unwrap_or_else(|p| panic!("{p:#?}"));
    let sim = play(&[pack]);
    let w = sim.world();
    assert_eq!((w.nations.len(), w.clubs.len()), (1, 24));
    assert_eq!(
        w.rules.profiles[usize::from(w.nations[0].profile)].legs(),
        3
    );
    assert!(w.persons.iter().any(|p| w.names.get(p.last_name) == "Kelm"));
}

/// The examples of the documentation work, and it names every column and every kind of news.
#[test]
fn the_documentation_tells_the_truth() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/CONTENT-FORMAT.md");
    let docs = std::fs::read_to_string(docs).unwrap().replace("\r\n", "\n");
    let block = |has: &str| {
        let mut blocks = docs.split("```").skip(1).step_by(2);
        let found = blocks
            .find(|b| b.contains(has))
            .unwrap_or_else(|| panic!("{has}"));
        found.split_once('\n').unwrap().1.to_owned()
    };
    let manifest = format!("{PACK}api = 1\n");
    let texts = [
        ("pack.toml", manifest),
        ("nations/orvanie.toml", block("code = \"ORV\"")),
        ("rules/defaults.toml", block("# rules/defaults.toml")),
        ("scripts/cadors.rhai", block("fn screens()")),
    ];
    let shown: Files = texts.map(|(path, text)| (path.to_owned(), text)).into();
    let pack = Pack::parse(&shown).unwrap_or_else(|p| panic!("{p:#?}"));
    let setup = assemble(&data(), std::slice::from_ref(&pack)).unwrap_or_else(|p| panic!("{p:#?}"));
    assert_eq!(setup.rules.defaults.squad.substitutions, 7);
    let mut sim = play(std::slice::from_ref(&pack));
    let mut plugins = Plugins::load(&[pack]);
    let screen = plugins.menu()[0].1.clone();
    let view = plugins.view(&mut sim, None, &screen);
    let rows = view.each().into_iter().find_map(|b| match b {
        Block::Table(t) => Some(t.rows.len()),
        _ => None,
    });
    assert_eq!(rows, Some(10), "{:?}", view.blocks);

    let columns = attributes().into_iter().map(|(name, _)| name);
    let news = std::fs::read_to_string(data().join("news.toml")).unwrap();
    let news: toml::Table = news.parse().unwrap();
    let kinds = news["stories"].as_array().unwrap().iter();
    let kinds = kinds.map(|s| s["story"].as_str().unwrap().to_owned());
    for word in columns.chain(kinds) {
        assert!(docs.contains(&format!("`{word}`")), "{word}");
    }
    for file in ["clubs.csv", "players.csv", "fixtures.csv", "countries.csv"] {
        let told = said(&files(&[(file, "nonsense\n")])).concat();
        let known = told.split("connues : ").nth(1).unwrap();
        for word in known.split(')').next().unwrap().split(", ") {
            assert!(docs.contains(&format!("`{word}`")), "{file}: {word}");
        }
    }
}

/// Spreadsheets do not end their lines alike: a mistake is told on the line a person sees.
#[test]
fn a_mistake_is_on_the_same_line_whatever_ends_the_lines() {
    let clubs = "nation,division,name\nORV,1,Phare\nORV,x,Marine\nORV,1,Brume\nORV,y,Cap\n";
    for end in ["\n", "\r\n", "\r"] {
        let told = said(&files(&[("clubs.csv", &clubs.replace('\n', end))]));
        let lines: Vec<bool> = [3, 5]
            .iter()
            .zip(&told)
            .map(|(n, say)| say.contains(&format!("clubs.csv, ligne {n} :")))
            .collect();
        assert_eq!(lines, [true, true], "{end:?} {told:?}");
    }
}
