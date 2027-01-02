//! A whole survey, from pages already read: nothing is asked to anyone. Its world is invented.

use std::fs;
use std::path::{Path, PathBuf};

use ofm_content::{Pack, PlayerLine, read};
use ofm_gather::gather;
use ofm_rules::{Attr, Position};
use ofm_world::Foot;

const SURVEY: &str = r#"
wiki = "https://wiki.invalid/w/api.php"
french_wiki = "https://fr.wiki.invalid/w/api.php"
season = 2026
start = "2026-08-20"
end = "2027-05-20"
today = "2026-12-31"
national_teams = ["TIR", "ORV"]
codes = { TRN = "TIR" }
homes = { "Vieux Club" = "Ligue Deux" }
results = [{ page = "2026–27 Ligue Une", league = "Ligue Une", season = 2026 }]
leagues = [
    { names = ["Ligue Une"], level = 160, matches = 10 },
    { names = ["Ligue Deux"], level = 120, matches = 10 },
]

[[divisions]]
nation = "ORV"
division = 1
league = "Ligue Une"
fixtures = "https://files.invalid/orv.txt"
clubs = [
    { name = "Marine", page = "Marine FC", calls = ["Marine de Port-Orvan"] },
    { name = "Dockers", page = "Dockers", french_squad = "Modèle:Effectif des Dockers" },
]

[[corrections]]
player = "Ossian Vell"
why = "sa page ne dit pas sa date de naissance"
birth = "2004-02-03"
last_name = "Vell-Aro"
level = 171

[[corrections]]
player = "Personne"
why = "n'existe plus"
"#;

fn name_of(title: &str) -> String {
    let one = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    title.bytes().map(one).collect()
}

struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(name: &str) -> Case {
        let dir = std::env::temp_dir().join(format!("ofm-gather-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("cache/fr")).unwrap();
        fs::create_dir_all(dir.join("cache/es")).unwrap();
        fs::create_dir_all(dir.join("cache/de")).unwrap();
        fs::create_dir_all(dir.join("pack/nations")).unwrap();
        Case { dir }
    }

    fn page(&self, kind: &str, asked: &str, title: &str, text: &str) {
        let file = format!("cache/{kind}-{}.txt", name_of(asked));
        fs::write(self.dir.join(file), format!("{title}\n{text}")).unwrap();
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.dir.join(file), text).unwrap();
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn player(place: &str, born: i32, position: &str, table: &str) -> String {
    format!(
        "{{{{Infobox football biography\n|birth_date={{{{birth date and age|{born}|5|6}}}}\n|height=1.80 m\n|position=[[{position}]]\n{place}}}}}\n\
         == Career statistics ==\n{{|\n|-\n!Club!!Season!!colspan=3|League\n|-\n!!!!!Division!!Apps!!Goals\n{table}|}}\n"
    )
}

/// A survey of two clubs and what its sources said.
fn case(name: &str) -> Case {
    let c = Case::new(name);
    c.write("releve.toml", SURVEY);
    c.write(
        "pack/pack.toml",
        "# à la main\nformat = 1\nid = \"orv\"\nname = \"Orvanie\"\nversion = \"1\"\n",
    );
    c.write("pack/countries.csv", "code,name,strength\nTIR,Tirène,1\n");
    c.write(
        "pack/nations/orv.toml",
        "code = \"ORV\"\nname = \"Orvanie\"\nprofile = \"ladder\"\ncalendar = \"autumn\"\n[[divisions]]\nname = \"Ligue Une\"\nclubs = 18\n",
    );
    c.write(
        "pack/clubs.csv",
        "nation,division,name\nORV,1,Marine\nORV,1,Dockers\n",
    );
    let grid = "{{#invoke:Sports table|main\n|name_MA=[[Marine]]\n|name_DO=[[Dockers]]\n|match_MA_DO=3–0\n|match_DO_MA=0–2\n}}";
    c.page("page", "2026–27 Ligue Une", "2026–27 Ligue Une", grid);
    c.write(
        &format!("cache/{}.txt", name_of("https://files.invalid/orv.txt")),
        "▪ Matchday 1\n  Fri Aug 21 2026\n    20:45  Marine de Port-Orvan  v Dockers  3-0 (1-0)\n▪ Matchday 2\n  Sun Jan 17\n    Dockers v Marine de Port-Orvan\n",
    );
    let line =
        |n: usize, club: &str| format!("{{{{fs player|nat=ORV|pos=DF|name=[[{club} {n}]]}}}}\n");
    for club in ["Marine", "Dockers"] {
        let many: String = (0..11).map(|n| line(n, club)).collect();
        let mut squad =
            format!("== Effectif ==\n{many}{{{{fs player|nat=ORV|pos=FW|name=Un Inconnu}}}}\n");
        if club == "Marine" {
            squad += "{{fs player|nat=TRN|pos=FW|name=[[Ilo (joueur)|Ilo]]|other=[[Captain|captain]]}}\n";
            squad += "{{fs player|nat=ORV|pos=GK|name=[[Ossian Vell]]}}\n";
        }
        let asked = if club == "Marine" { "Marine FC" } else { club };
        c.page("page", asked, club, &squad);
        for n in 0..11 {
            // the first ones play, the last ones do not
            let table = format!("|-\n|[[{club}]]||2025–26||[[Ligue Une]]||{}||0\n", 10 - n);
            let place = [
                "Goalkeeper",
                "Centre-back",
                "Centre-back",
                "Right-back",
                "Left-back",
                "Defensive midfielder",
                "Midfielder",
                "Attacking midfielder",
                "Winger",
                "Winger",
                "Striker",
            ][n];
            let text = player("", 1998, place, &table);
            c.page("fr", &format!("{club} {n}"), &format!("{club} {n}"), "");
            c.page(
                "page",
                &format!("{club} {n}"),
                &format!("{club} {n}"),
                &text,
            );
        }
    }
    let table = "|-\n|[[Marine]]||2025–26||[[Ligue Une]]||10||9\n|-\n|[[FC Loin]]||2024–25||[[Ligue Lointaine]]||10||9\n";
    let caps = "|nationalyears1=2024–|nationalteam1=[[Tirène]]|nationalcaps1=20\n";
    c.page(
        "page",
        "Ilo (joueur)",
        "Ilo",
        &player(caps, 2000, "Striker", table).replace("football bio", "soccer bio"),
    );
    let vell = "{{Infobox football biography\n|years1=2023–2025|clubs1=[[Vieux Club]]|caps1=20|goals1=0\n}}";
    c.page("page", "Ossian Vell", "Ossian Vell", vell);
    c.page("intro", "Vieux Club", "Vieux Club", "Un club.");
    c.page("fr", "Ossian Vell", "Ossian Vell", "");
    c.page("fr", "Ilo (joueur)", "Ilo", "Ilo Tamar");
    let left = "{{Infobox Footballeur\n| pied = [[Gauche]]\n}}";
    c.page("fr/page", "Ilo Tamar", "Ilo Tamar", left);
    let lines = "{{Feff joueur|prénom=Un|nom=Inconnu|jour=1|mois=2|an=2008|contrat=2026-2028}}\n{{Feff joueur|prénom=Ossian|nom=Vell|contrat=2024-2029}}\n{{Feff joueur|prénom=Ilo|nom=|contrat=}}";
    c.page("fr/page", "La Marine", "La Marine", lines);
    c.page("fr", "Marine FC", "Marine", "La Marine");
    c.page("fr", "Dockers", "Dockers", "");
    let apart = "Modèle:Effectif des Dockers";
    let line = "{{Feff joueur|prénom=Dockers|nom=3|contrat=2026-2031}}";
    c.page("fr/page", apart, apart, line);
    for (club, league) in [
        ("Marine", "Ligue Une"),
        ("Dockers", "Ligue Une"),
        ("FC Loin", "Ligue Lointaine"),
    ] {
        c.page(
            "intro",
            club,
            club,
            &format!("{{{{Infobox football club|league=[[{league}]]}}}}"),
        );
    }
    c.page(
        "intro",
        "Marine FC",
        "Marine",
        "{{Infobox football club|league=[[Ligue Une]]}}",
    );
    for league in ["Ligue Une", "Ligue Deux", "Ligue Lointaine"] {
        c.page("intro", league, league, "Un championnat.");
    }
    c
}

fn data() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"))
}

#[test]
fn a_survey_makes_players_and_matches() {
    let c = case("whole");
    let to = c.dir.join("pack");
    let report = gather(&c.dir.join("releve.toml"), &to, data(), &|say| {
        panic!("{say}")
    })
    .unwrap();
    assert_eq!((report.players, report.fixtures), (25, 2));
    assert_eq!(report.left_out, ["Un Inconnu (Dockers)"]);
    assert_eq!(report.unknown_leagues, [("Ligue Lointaine".to_owned(), 1)]);
    assert_eq!(report.warnings, ["correction sans joueur : Personne"]);

    let files = read(&to).unwrap();
    assert!(
        files["pack.toml"].starts_with("# à la main"),
        "les autres fichiers restent"
    );
    let pack = Pack::parse(&files).unwrap();
    let named = |name: &str| -> &PlayerLine {
        pack.players
            .iter()
            .find(|l| l.player.last_name == name)
            .unwrap()
    };
    let ilo = &named("Ilo").player;
    assert_eq!(
        (ilo.first_name.as_str(), ilo.position),
        ("", Position::Striker)
    );
    assert_eq!((ilo.nationality, ilo.height_cm), (Some(*b"TIR"), Some(180)));
    assert_eq!(ilo.attrs[Attr::Leadership as usize], 17);
    assert_eq!((ilo.foot, ilo.contract), (Some(Foot::Left), None));
    let unknown = &named("Inconnu").player;
    assert_eq!(unknown.birth.ymd(), (2008, 2, 1));
    assert_eq!(
        (unknown.contract, named("Vell-Aro").player.contract),
        (Some(2028), Some(2029))
    );
    let mut all = pack.players.iter();
    let third = all.find(|l| l.club == "Dockers" && l.player.last_name == "3");
    assert_eq!(third.unwrap().player.contract, Some(2031));
    let level = |l: &PlayerLine| i32::from(l.player.level.unwrap());
    let shooting = 10 * i32::from(ilo.attrs[Attr::Shooting as usize]);
    assert!(shooting > level(named("Ilo")) + 10, "{ilo:?}");
    assert_eq!(
        (
            level(named("Vell-Aro")),
            named("Vell-Aro").player.birth.ymd()
        ),
        (171, (2004, 2, 3))
    );
    // a name may be corrected without the other
    assert_eq!(named("Vell-Aro").player.first_name, "Ossian");

    // the best club has the best eleven, and its regulars are better than its spares
    let of = |club: &str| {
        let own = pack
            .players
            .iter()
            .filter(|l| l.club == club && l.player.last_name.len() < 3);
        own.map(level).collect::<Vec<_>>()
    };
    let (marine, dockers) = (of("Marine"), of("Dockers"));
    assert!(marine[0] > marine[10] + 5, "{marine:?}");
    assert!(marine[0] > dockers[0] + 10, "{marine:?} {dockers:?}");

    let first = &pack.fixtures[0];
    assert_eq!(
        (first.home.as_str(), first.away.as_str()),
        ("Marine", "Dockers")
    );
    assert_eq!((first.round, first.date.ymd()), (1, (2026, 8, 21)));
    assert_eq!(pack.fixtures[1].date.ymd(), (2027, 1, 17));

    // a calendar made by hand sits beside the survey
    let address = "https://files.invalid/orv.txt";
    let cached = c
        .dir
        .join("cache")
        .join(format!("{}.txt", name_of(address)));
    c.write("orv.txt", &fs::read_to_string(cached).unwrap());
    let beside = c.dir.join("pack-2");
    for (name, text) in files.iter().filter(|f| f.0 != "fixtures.csv") {
        let file = beside.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    c.write("voisin.toml", &SURVEY.replace(address, "orv.txt"));
    gather(&c.dir.join("voisin.toml"), &beside, data(), &|_| ()).unwrap();
    assert_eq!(
        read(&beside).unwrap()["fixtures.csv"],
        files["fixtures.csv"]
    );
    for elsewhere in ["../orv.txt", "http://files.invalid/orv.txt", "C:orv.txt"] {
        c.write("voisin.toml", &SURVEY.replace(address, elsewhere));
        let told = gather(&c.dir.join("voisin.toml"), &beside, data(), &|_| ()).unwrap_err();
        assert!(told[0].text.contains("fichier voisin"), "{told:?}");
    }

    // twice the same, whatever the file it made before has become
    c.write("pack/players.csv", "nation,club\nORV,Marine\n");
    gather(&c.dir.join("releve.toml"), &to, data(), &|_| ()).unwrap();
    assert_eq!(read(&to).unwrap(), files);
}

#[test]
fn a_correction_may_be_for_the_player_of_one_club() {
    let c = case("namesakes");
    let fix = "\n[[corrections]]\nplayer = \"Un Inconnu\"\nclub = \"Dockers\"\nwhy = \"son homonyme joue à la Marine\"\nbirth = \"1999-04-05\"\n";
    c.write("releve.toml", &format!("{SURVEY}{fix}"));
    let to = c.dir.join("pack");
    let report = gather(&c.dir.join("releve.toml"), &to, data(), &|_| ()).unwrap();
    assert_eq!(report.warnings, ["correction sans joueur : Personne"]);
    let pack = Pack::parse(&read(&to).unwrap()).unwrap();
    let both = (pack.players.iter()).filter(|l| l.player.last_name == "Inconnu");
    let both: Vec<_> = both
        .map(|l| (l.club.as_str(), l.player.birth.ymd()))
        .collect();
    assert_eq!(both, [("Marine", (2008, 2, 1)), ("Dockers", (1999, 4, 5))]);
}

#[test]
fn a_squad_in_spanish_comes_before_the_one_in_french() {
    let c = case("spanish");
    let french = "french_wiki = ";
    let spanish = "spanish_wiki = \"https://es.wiki.invalid/w/api.php\"\n";
    c.write(
        "releve.toml",
        &SURVEY.replace(french, &format!("{spanish}{french}")),
    );
    c.page("es", "Marine FC", "Marine", ""); // no page there: the one in French stays
    c.page("es", "Dockers", "Dockers", "Estibadores");
    let line = |name: &str| {
        format!(
            "{{{{Jugador de fútbol|nombre={name}|edad={{{{edad|7|3|2007}}}}|contrato=2030}}}}\n"
        )
    };
    let mut squad: String = (0..10).map(|n| line(&format!("[[Dockers {n}]]"))).collect();
    squad = format!("== Plantilla ==\n{squad}{}", line("Un Inconnu"));
    c.page("es/page", "Estibadores", "Estibadores", &squad);
    let to = c.dir.join("pack");
    let report = gather(&c.dir.join("releve.toml"), &to, data(), &|say| {
        panic!("{say}")
    })
    .unwrap();
    assert_eq!((report.players, report.left_out.len()), (26, 0));
    let pack = Pack::parse(&read(&to).unwrap()).unwrap();
    let told = |club: &str, name: &str| {
        let mut all = pack.players.iter().map(|l| (&l.club, &l.player));
        let own = all.find(|(c, p)| *c == club && p.last_name == name);
        let own = own.unwrap().1;
        (own.birth.ymd(), own.contract)
    };
    assert_eq!(told("Dockers", "Inconnu"), ((2007, 3, 7), Some(2030)));
    assert_eq!(told("Dockers", "3"), ((1998, 5, 6), Some(2030))); // his page says his birth
    assert_eq!(told("Marine", "Inconnu"), ((2008, 2, 1), Some(2028)));
}

#[test]
fn a_page_in_german_tells_of_who_has_none_in_english() {
    let c = case("german");
    let german = "german_wiki = \"https://de.wiki.invalid/w/api.php\"\n";
    c.write(
        "releve.toml",
        &SURVEY.replace("french_wiki = ", &format!("{german}french_wiki = ")),
    );
    c.page("de", "Marine FC", "Marine", ""); // no page there: the one in French stays
    c.page("de", "Dockers", "Dockers", "Hafen");
    let line = |name: &str| format!("|-\n| 1 || {name} || {{{{DatumZelle|2007-03-07}}}} || 2030\n");
    let lines: String = (0..10).map(|n| line(&format!("Dockers {n}"))).collect();
    let squad = format!(
        "== Kader ==\n{{|\n|-\n! Nr. !! Spieler !! Geboren !! Vertrag bis\n{lines}{}|}}\n",
        line("{{PersonZelle|Un|Inconnu}}")
    );
    c.page("de/page", "Hafen", "Hafen", &squad);
    let own = "{{Infobox Fußballspieler|geburtstag=[[9. März]] [[2007]]|größe=201 cm|position=[[Torwart]]\n\
               |vereine_tabelle={{Team-Station|2025–2026|[[Weitweg]]|30 (0)}}}}";
    c.page("de/page", "Un Inconnu", "Un Inconnu", own);
    c.page("de/en", "Weitweg", "Weitweg", "FC Loin");
    let to = c.dir.join("pack");
    let report = gather(&c.dir.join("releve.toml"), &to, data(), &|say| {
        panic!("{say}")
    })
    .unwrap();
    assert_eq!((report.players, report.left_out.len()), (26, 0));
    // his club has another title in English
    assert_eq!(report.unknown_leagues, [("Ligue Lointaine".to_owned(), 2)]);
    let pack = Pack::parse(&read(&to).unwrap()).unwrap();
    let told = |club: &str, name: &str| {
        let mut all = pack.players.iter().map(|l| (&l.club, &l.player));
        let own = all.find(|(c, p)| *c == club && p.last_name == name);
        own.unwrap().1
    };
    let him = told("Dockers", "Inconnu");
    assert_eq!((him.birth.ymd(), him.contract), ((2007, 3, 9), Some(2030)));
    assert_eq!(
        (him.height_cm, him.position),
        (Some(201), Position::Goalkeeper)
    );
    assert_eq!(told("Dockers", "3").contract, Some(2030));
    assert_eq!(told("Marine", "Inconnu").contract, Some(2028));
}

#[test]
fn someone_in_two_squads_plays_for_one_club() {
    let c = case("twice");
    let file = c.dir.join("cache/page-Dockers.txt");
    let more = "{{fs player|nat=TRN|pos=FW|name=[[Ilo (joueur)|Ilo]]|other=on loan from [[Marine]]}}\n\
        {{fs player|nat=ORV|pos=GK|name=[[Ossian Vell]]}}\n\
        {{fs player|nat=ORV|pos=DF|name=[[Marine 3]]}}\n\
        {{fs player|nat=ORV|pos=DF|name=Marine 4}}\n";
    fs::write(&file, fs::read_to_string(&file).unwrap() + more).unwrap();
    let vell = "{{Infobox football biography\n|currentclub=[[Dockers|Les Dockers]]\n|years1=2023–2025|clubs1=[[Vieux Club]]|caps1=20|goals1=0\n}}";
    c.page("page", "Ossian Vell", "Ossian Vell", vell);
    let to = c.dir.join("pack");
    let report = gather(&c.dir.join("releve.toml"), &to, data(), &|_| ()).unwrap();
    let pack = Pack::parse(&read(&to).unwrap()).unwrap();
    let clubs = |name: &str| -> Vec<&str> {
        let own = pack.players.iter().filter(|l| l.player.last_name == name);
        own.map(|l| l.club.as_str()).collect()
    };
    assert_eq!(clubs("Ilo"), ["Dockers"], "il y est en prêt");
    assert_eq!(clubs("Vell-Aro"), ["Dockers"], "sa page le dit");
    assert_eq!(clubs("3"), ["Marine", "Dockers"], "deux noms différents");
    let third = |l: &&PlayerLine| l.player.first_name == "Marine" && l.player.last_name == "3";
    let third: Vec<&PlayerLine> = pack.players.iter().filter(third).collect();
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].club, "Marine", "le premier des deux");
    // a name without a link is not the one who has a page under that name
    assert!(report.left_out.contains(&"Marine 4 (Dockers)".to_owned()));
    assert!(
        (report.warnings).contains(&"Ilo : dans deux effectifs, gardé à Dockers".to_owned()),
        "{:?}",
        report.warnings
    );
}

#[test]
fn what_cannot_be_read_is_said() {
    let c = case("wrong");
    let to = c.dir.join("pack");
    let try_with = |from: &str, by: &str| {
        c.write("releve.toml", &SURVEY.replace(from, by));
        let problems = gather(&c.dir.join("releve.toml"), &to, data(), &|_| ()).unwrap_err();
        problems[0].text.clone()
    };
    assert!(
        try_with("calls = [\"Marine de Port-Orvan\"]", "calls = []")
            .contains("Marine de Port-Orvan")
    );
    assert!(try_with("2026-08-20", "2026-8-32").contains("AAAA-MM-JJ"));
    assert!(try_with("https://wiki", "http://wiki").contains("https"));
    assert!(try_with("https://files", "--output").contains("https"));
    assert!(
        try_with(
            "league = \"Ligue Une\", season",
            "league = \"Ligue X\", season"
        )
        .contains("Ligue X")
    );
    assert!(
        !to.join("players.csv").exists(),
        "rien n'est écrit à moitié"
    );
}
