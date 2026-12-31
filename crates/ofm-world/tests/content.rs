//! A world made from a content: what it gives is there, the generator completes the rest.

use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_world::content::{
    ClubContent, Content, DivisionContent, NationContent, PackRef, PlayerContent,
};
use ofm_world::generate::{PERSONS_PER_CLUB, SENIORS, generate_with};
use ofm_world::{
    Attr, ClubId, CompetitionKind, Foot, GenParams, NationId, Position, TeamKind, World, WorldSize,
    from_bytes, generate, to_bytes,
};

fn rules() -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    RuleSet::load_dir(&data).unwrap()
}

fn day(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

fn player(last: &str, position: Position) -> PlayerContent {
    PlayerContent {
        first_name: "Ilian".into(),
        last_name: last.into(),
        birth: day(2001, 3, 4),
        nationality: None,
        team: TeamKind::Senior,
        position,
        also: [0; Position::COUNT],
        level: None,
        potential: None,
        foot: None,
        height_cm: None,
        weight_kg: None,
        attrs: [0; Attr::COUNT],
    }
}

fn club(name: &str) -> ClubContent {
    ClubContent {
        name: name.into(),
        ..ClubContent::default()
    }
}

/// Two divisions of twelve clubs, three of them given.
fn orvanie() -> NationContent {
    let first = DivisionContent {
        name: "Ligue Une".into(),
        clubs: 12,
        given: vec![
            ClubContent {
                city: Some("Port-Orvan".into()),
                population: Some(812_000),
                stadium: Some("Les Docks".into()),
                capacity: Some(41_500),
                reputation: Some(9_100),
                colors: [Some([10, 20, 30]), None],
                ..club("Marine de Port-Orvan")
            },
            ClubContent {
                city: Some("Port-Orvan".into()),
                ..club("Dockers FC")
            },
        ],
    };
    let second = DivisionContent {
        name: "Ligue Deux".into(),
        clubs: 12,
        given: vec![club("Étoile de Brume")],
    };
    NationContent {
        code: *b"ORV",
        name: "Orvanie".into(),
        profile: 1,
        calendar: 0,
        strength: Some(2),
        first_names: vec!["Ilian".into(), "Maro".into()],
        last_names: vec!["Tarec".into()],
        cup: Some("Coupe des Phares".into()),
        supercup: None,
        divisions: vec![first, second],
    }
}

fn content(nations: Vec<NationContent>) -> Content {
    Content {
        packs: vec![PackRef {
            id: "orvanie".into(),
            name: "Orvanie".into(),
            version: "1.2".into(),
        }],
        nations,
        ..Content::default()
    }
}

fn name_of(w: &World, club: ClubId) -> &str {
    w.names.get(w.clubs[club.index()].name)
}

fn find(w: &World, name: &str) -> ClubId {
    let found = (0..w.clubs.len()).map(ClubId::from_index);
    let found: Vec<ClubId> = found.filter(|c| name_of(w, *c) == name).collect();
    assert_eq!(found.len(), 1, "{name}");
    found[0]
}

#[test]
fn an_empty_content_changes_nothing() {
    let params = GenParams::preset(WorldSize::Demo);
    let empty = generate_with(&params, &rules(), &Content::default(), 7);
    assert_eq!(empty, generate(&params, &rules(), 7));
    assert!(empty.packs.is_empty());
}

#[test]
fn a_nation_comes_with_its_names_and_the_generator_completes_it() {
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(vec![orvanie()]), 7);
    assert_eq!(w.validate(), Ok(()));
    assert_eq!((w.nations.len(), w.clubs.len()), (1, 24));
    let n = &w.nations[0];
    assert_eq!((w.names.get(n.name), &n.code), ("Orvanie", b"ORV"));
    assert_eq!((n.profile, n.calendar), (1, 0));
    let named = |kind, tier| {
        let c = (w.competitions.iter()).find(|c| c.kind == kind && c.tier == tier);
        w.names.get(c.unwrap().name)
    };
    assert_eq!(named(CompetitionKind::League, 1), "Ligue Une");
    assert_eq!(named(CompetitionKind::League, 2), "Ligue Deux");
    assert_eq!(named(CompetitionKind::Cup, 0), "Coupe des Phares");
    assert_eq!(named(CompetitionKind::Supercup, 0), "Orvanie Super Cup");

    let marine = &w.clubs[find(&w, "Marine de Port-Orvan").index()];
    let stadium = &w.stadiums[marine.stadium.index()];
    let city = &w.cities[marine.city.index()];
    assert_eq!((marine.reputation, marine.colors[0]), (9_100, [10, 20, 30]));
    assert_eq!(
        (w.names.get(stadium.name), stadium.capacity),
        ("Les Docks", 41_500)
    );
    assert_eq!(
        (w.names.get(city.name), city.population),
        ("Port-Orvan", 812_000)
    );
    let dockers = &w.clubs[find(&w, "Dockers FC").index()];
    assert_eq!(dockers.city, marine.city, "une ville, deux clubs");
    let star = find(&w, "Étoile de Brume");
    let league = w.league_at(w.senior_team(star), w.meta.today).unwrap();
    let league = &w.competitions[w.editions[league.index()].competition.index()];
    assert_eq!(league.tier, 2);
    let last_names = |p: &ofm_world::Person| w.names.get(p.last_name);
    let here = (w.persons.iter()).filter(|p| p.nation == NationId(0));
    assert!(here.clone().count() > 1_000 && here.clone().all(|p| last_names(p) == "Tarec"));
}

#[test]
fn given_players_take_the_place_of_invented_ones() {
    let mut nation = orvanie();
    let star = PlayerContent {
        birth: day(1999, 11, 2),
        level: Some(163),
        potential: Some(18),
        foot: Some(Foot::Left),
        height_cm: Some(171),
        weight_kg: Some(66),
        ..player("Kelm", Position::Winger)
    };
    let mut tall = player("Orsk", Position::CentreBack);
    tall.attrs[Attr::Heading as usize] = 19;
    let mut boy = player("Vint", Position::Goalkeeper);
    (boy.birth, boy.team) = (day(2009, 1, 1), TeamKind::Under19);
    (boy.level, boy.nationality) = (Some(70), Some(*b"ZZZ"));
    nation.divisions[0].given[0].players = vec![star.clone(), tall, boy];
    // more strikers than the usual squad
    nation.divisions[0].given[1].players = (0..7)
        .map(|i| player(&format!("Pointe {i}"), Position::Striker))
        .collect();
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(vec![nation]), 7);
    assert_eq!(w.validate(), Ok(()));

    let squad = |club, kind| {
        let team =
            (0..w.teams.len()).find(|t| (w.teams[*t].club(), w.teams[*t].kind) == (club, kind));
        let team = ofm_world::TeamId::from_index(team.unwrap());
        let of = w.squad_at(team, params.start);
        let players: Vec<_> = (of.into_iter())
            .map(|p| &w.persons[p.index()])
            .filter(|p| p.is_player())
            .collect();
        players
    };
    let marine = find(&w, "Marine de Port-Orvan");
    let senior = squad(marine, TeamKind::Senior);
    let system = &w.rules.tactics.formations[w.system_of(marine, params.start)];
    let shape = system.squad(SENIORS.0, SENIORS.1);
    for (position, count) in Position::ALL.into_iter().zip(shape) {
        let have = senior.iter().filter(|p| p.best_position() == position);
        assert_eq!(have.count(), usize::from(count), "{position:?}");
    }
    let named = |of: &[&ofm_world::Person], name: &str| {
        let p = of.iter().find(|p| w.names.get(p.last_name) == name);
        (*p.unwrap_or_else(|| panic!("{name} est absent"))).clone()
    };
    let kelm = named(&senior, "Kelm");
    assert_eq!(kelm.birth, star.birth);
    assert_eq!((kelm.ability(&w.rules), kelm.potential), (163, 18));
    assert_eq!(
        (kelm.foot, kelm.height_cm, kelm.weight_kg),
        (Foot::Left, 171, 66)
    );
    assert_eq!(kelm.reputation, kelm.deserved_reputation(&w.rules));
    assert_eq!(named(&senior, "Orsk").attr(Attr::Heading), 19);
    let vint = named(&squad(marine, TeamKind::Under19), "Vint");
    assert_eq!(
        (vint.ability(&w.rules), vint.best_position()),
        (70, Position::Goalkeeper)
    );
    assert_eq!(vint.nation, NationId(0), "aucun pays inventé où le loger");
    let dockers = squad(find(&w, "Dockers FC"), TeamKind::Senior);
    let strikers = dockers
        .iter()
        .filter(|p| p.best_position() == Position::Striker);
    assert_eq!(strikers.count(), 7);
}

#[test]
fn invented_nations_fill_the_world_and_keep_the_rules_of_the_game() {
    let mut rules = rules();
    let mut house = rules.profiles[0].clone();
    house.name = "maison".into();
    rules.profiles.push(house);
    let mut nation = orvanie();
    nation.profile = u16::try_from(rules.profiles.len() - 1).unwrap();
    nation.divisions[0].given[0].players = vec![
        PlayerContent {
            nationality: Some(*b"QQA"),
            ..player("Un", Position::Winger)
        },
        PlayerContent {
            nationality: Some(*b"QQA"),
            ..player("Deux", Position::Winger)
        },
    ];
    let content = Content {
        own_profiles: 1,
        ..content(vec![nation])
    };
    let params = GenParams {
        nations: 6,
        clubs: 144,
        persons: 144 * PERSONS_PER_CLUB + 500,
        ..GenParams::preset(WorldSize::Standard)
    };
    let w = generate_with(&params, &rules, &content, 3);
    assert_eq!(w.validate(), Ok(()));
    assert_eq!((w.nations.len(), w.clubs.len()), (6, 144));
    assert_eq!(w.persons.len(), 144 * PERSONS_PER_CLUB as usize + 500);
    assert_eq!(w.nations[0].strength, 2);
    let mut strengths: Vec<u8> = w.nations.iter().map(|n| n.strength).collect();
    strengths.sort_unstable();
    assert_eq!(strengths, [1, 2, 3, 4, 5, 6]);
    assert!(w.nations[1..].iter().all(|n| n.profile != 4));
    let from = |name: &str| {
        let p = w.persons.iter().find(|p| w.names.get(p.last_name) == name);
        p.unwrap().nation
    };
    assert_eq!(from("Un"), from("Deux"), "un code, un pays");
    assert_ne!(from("Un"), NationId(0));
}

#[test]
fn more_nations_than_asked_are_all_there_and_strengths_never_clash() {
    let mut nations = Vec::new();
    for (code, name) in [(*b"AAA", "Aa"), (*b"BBB", "Bb"), (*b"CCC", "Cc")] {
        nations.push(NationContent {
            code,
            name: name.into(),
            strength: Some(9),
            ..orvanie()
        });
    }
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(nations), 7);
    assert_eq!(w.validate(), Ok(()));
    assert_eq!((w.nations.len(), w.clubs.len()), (3, 72));
    let mut strengths: Vec<u8> = w.nations.iter().map(|n| n.strength).collect();
    strengths.sort_unstable();
    assert_eq!(strengths, [1, 2, 3]);
}

#[test]
fn a_game_remembers_its_contents() {
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(vec![orvanie()]), 7);
    assert_eq!(w.packs[0].version, "1.2");
    assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
}
