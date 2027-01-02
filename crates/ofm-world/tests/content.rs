//! A world made from a content: what it gives is there, the generator completes the rest.

use std::path::Path;

use ofm_core::Date;
use ofm_rules::{CupRules, FullRound, RuleSet, SecondStage, StagePool, SupercupFormat};
use ofm_world::content::{
    ClubContent, CoachContent, Content, CountryContent, DivisionContent, NationContent, PackRef,
    PlayerContent, StadiumContent,
};
use ofm_world::generate::{PERSONS_PER_CLUB, SENIORS, generate_with};
use ofm_world::{
    Attr, Breach, ClubId, CompetitionKind, EditionId, Foot, GenParams, NationId, Penalty, Position,
    Sanction, TeamKind, World, WorldSize, from_bytes, generate, to_bytes,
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
        contract: None,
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
        fixtures: Vec::new(),
    };
    let second = DivisionContent {
        name: "Ligue Deux".into(),
        clubs: 12,
        given: vec![club("Étoile de Brume")],
        fixtures: Vec::new(),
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
        league_cup: None,
        stadium: None,

        supercup_stadium: None,

        league_cup_stadium: None,

        transfers_from: None,
        performance_place: false,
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

/// Three divisions of 12, 12 and 24 clubs, the last one in two groups: the first club of the nation has a reserve team, and
/// so many clubs of the third division are from the region of the first group.
fn orvanie_in_groups(first_region: usize) -> (RuleSet, Content) {
    let mut rules = rules();
    let profile = &mut rules.profiles[1];
    profile.groups = vec![1, 1, 2];
    profile.cup = CupRules {
        entry_rounds: vec![1],
        tie: profile.cup.tie,
        full: Some(FullRound {
            round: 3,
            clubs: 16,
        }),
        supercup_round: Some(3),
        ..CupRules::default()
    };
    profile.supercup.format = SupercupFormat::Four;
    let mut boundary = profile.boundaries[0].clone();
    boundary.playoff.clear();
    (boundary.down, boundary.up) = (4, 2);
    profile.boundaries = vec![profile.boundaries[0].clone(), boundary];
    assert_eq!(rules.validate(), Ok(()));
    let mut nation = orvanie();
    nation.divisions[1].given[0].group = Some(2);
    let mut given: Vec<ClubContent> = (0..first_region)
        .map(|i| ClubContent {
            group: Some(1),
            ..club(&format!("Nord {i}"))
        })
        .collect();
    given[3].reserve_of = Some("Marine de Port-Orvan".into());
    given.push(ClubContent {
        group: Some(2),
        ..club("Rade Sud")
    });
    nation.divisions.push(DivisionContent {
        name: "Ligue Trois".into(),
        clubs: 24,
        given,
        fixtures: Vec::new(),
    });
    (rules, content(vec![nation]))
}

#[test]
fn a_division_in_groups_is_as_many_leagues() {
    let params = GenParams {
        clubs: 48,
        ..GenParams::preset(WorldSize::Demo)
    };
    for first_region in [7, 15] {
        let (rules, content) = orvanie_in_groups(first_region);
        let w = generate_with(&params, &rules, &content, 7);
        assert_eq!(w.validate(), Ok(()));
        let nation = NationId(0);
        assert_eq!(w.tiers(nation), 3);
        let season = *w.seasons_of(nation).last().unwrap();
        let groups: Vec<EditionId> = (w.editions_of_season(season).iter().copied())
            .filter(|e| {
                let c = &w.competitions[w.editions[e.index()].competition.index()];
                (c.kind, c.tier) == (CompetitionKind::League, 3)
            })
            .collect();
        let named = |e: &EditionId| {
            w.names
                .get(w.competitions[w.editions[e.index()].competition.index()].name)
        };
        let names: Vec<&str> = groups.iter().map(named).collect();
        assert_eq!(names, ["Ligue Trois, groupe 1", "Ligue Trois, groupe 2"]);
        for &g in &groups {
            assert_eq!(w.entries_of(g).len(), 12);
        }
        let group_of = |name: &str| {
            let team = w.senior_team(find(&w, name));
            groups
                .iter()
                .position(|g| w.teams_in_edition(*g).any(|t| t == team))
        };
        assert_eq!(group_of("Rade Sud"), Some(1));
        // each in the group of its region, the last ones in the other when it is full
        for i in 0..first_region {
            assert_eq!(group_of(&format!("Nord {i}")), Some(usize::from(i >= 12)));
        }
    }
}

#[test]
fn a_reserve_team_has_its_club_and_no_cup() {
    let params = GenParams {
        clubs: 48,
        ..GenParams::preset(WorldSize::Demo)
    };
    let (rules, content) = orvanie_in_groups(7);
    let w = generate_with(&params, &rules, &content, 7);
    let (reserve, parent) = (find(&w, "Nord 3"), find(&w, "Marine de Port-Orvan"));
    assert_eq!(w.parent_of(w.senior_team(reserve)), Some(parent));
    assert_eq!(w.parent_of(w.senior_team(parent)), None);
    let season = *w.seasons_of(NationId(0)).last().unwrap();
    let edition = |kind| {
        let of =
            |e: &&EditionId| w.competitions[w.editions[e.index()].competition.index()].kind == kind;
        *w.editions_of_season(season).iter().find(of).unwrap()
    };
    let cup = edition(CompetitionKind::Cup);
    assert_eq!(w.entries_of(cup).len(), 47);
    assert!(w.teams_in_edition(cup).all(|t| t != w.senior_team(reserve)));
    // the clubs of the supercup enter later than the others
    let four: Vec<_> = w
        .teams_in_edition(edition(CompetitionKind::Supercup))
        .collect();
    assert_eq!(four.len(), 4);
    for e in w.entries_of(cup).iter().map(|e| &w.entries[e.index()]) {
        assert_eq!(e.round, if four.contains(&e.team) { 3 } else { 1 });
    }
    assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
    let mut broken = w.clone();
    broken.clubs[parent.index()].parent = Some(reserve);
    assert!(broken.validate().is_err());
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
        contract: Some(2030),
        foot: Some(Foot::Left),
        height_cm: Some(171),
        weight_kg: Some(66),
        ..player("Kelm", Position::Winger)
    };
    let mut tall = player("Orsk", Position::CentreBack);
    tall.attrs[Attr::Heading as usize] = 19;
    tall.height_cm = Some(204);
    // over before the season is: he has it all the same
    tall.contract = Some(2020);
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
    let until = |name: &str| {
        let one = |p: &ofm_world::Person| w.names.get(p.last_name) == name;
        let person = w.persons.iter().position(one).unwrap();
        let mut own = w.contracts.iter();
        own.find(|c| c.person.index() == person).unwrap().end.ymd()
    };
    assert_eq!(
        (until("Kelm"), until("Orsk")),
        ((2030, 6, 30), (2027, 6, 30))
    );
    let orsk = named(&senior, "Orsk");
    assert_eq!((orsk.attr(Attr::Heading), orsk.height_cm), (19, 204));
    assert!(
        (93..=109).contains(&orsk.weight_kg),
        "{} kg",
        orsk.weight_kg
    );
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
fn a_nation_may_have_a_ground_of_its_own_and_a_second_cup() {
    let mut rules = rules();
    rules.profiles[1].league_cup = Some(rules.profiles[1].cup.clone());
    let mut nation = orvanie();
    nation.league_cup = Some("Coupe des Ligues".into());
    nation.stadium = Some(StadiumContent {
        name: "Stade du Phare".into(),
        city: "Port-Orvan".into(),
        capacity: 30_000,
    });
    nation.divisions[1].given[0].last_league_cup = Some(1);
    nation.divisions[0].given[1].last_league_cup = Some(2);
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules, &content(vec![nation.clone()]), 7);
    assert_eq!(w.validate(), Ok(()));
    // smaller than that of a club, and yet the national one; in the city that is there already
    let ground = &w.stadiums[w.national_stadium(NationId(0)).index()];
    assert_eq!(
        (w.names.get(ground.name), ground.capacity),
        ("Stade du Phare", 30_000)
    );
    let marine = &w.clubs[find(&w, "Marine de Port-Orvan").index()];
    assert_eq!(ground.city, marine.city);

    let cups: Vec<_> = (w.competitions.iter())
        .filter(|c| c.kind == CompetitionKind::Cup)
        .map(|c| (w.names.get(c.name), c.tier))
        .collect();
    assert_eq!(cups, [("Coupe des Phares", 0), ("Coupe des Ligues", 1)]);
    let cup = (w.competitions.iter())
        .position(|c| (c.kind, c.tier) == (CompetitionKind::Cup, 1))
        .unwrap();
    let editions: Vec<_> = (0..w.editions.len())
        .map(EditionId::from_index)
        .filter(|e| w.editions[e.index()].competition.index() == cup)
        .collect();
    // last season: who won it; this one: who enters is not known yet
    let [last, now] = editions[..] else {
        panic!("{editions:?}")
    };
    let places: Vec<_> = (w.outcomes_of(last).iter())
        .map(|o| &w.outcomes[o.index()])
        .map(|o| (o.position, w.teams[o.team.index()].club()))
        .collect();
    let (star, dockers) = (find(&w, "Étoile de Brume"), find(&w, "Dockers FC"));
    assert_eq!(places, [(1, star), (2, dockers)]);
    assert!(w.entries_of(now).is_empty());

    nation.stadium.as_mut().unwrap().city = "Cap-Gris".into();
    let w = generate_with(&params, &rules, &content(vec![nation]), 7);
    let ground = &w.stadiums[w.national_stadium(NationId(0)).index()];
    assert_eq!(w.names.get(w.cities[ground.city.index()].name), "Cap-Gris");
    assert_eq!(w.validate(), Ok(()));
}

/// The last division in two stages: two pools of its two groups of twelve.
#[test]
fn a_division_in_two_stages_has_its_pools() {
    let (mut rules, mut content) = orvanie_in_groups(7);
    let once = {
        let w = generate_with(
            &GenParams {
                clubs: 48,
                ..GenParams::preset(WorldSize::Demo)
            },
            &rules,
            &content,
            7,
        );
        let season = *w.seasons_of(NationId(0)).last().unwrap();
        let last = *(w.editions_of_season(season).iter())
            .find(|e| w.competitions[w.editions[e.index()].competition.index()].tier == 3)
            .unwrap();
        w.forecast_of(last, w.clubs_in(last).next().unwrap())
    };
    let seats = |places: std::ops::RangeInclusive<u8>| -> Vec<[u8; 2]> {
        places.flat_map(|p| [[1, p], [2, p]]).collect()
    };
    let profile = &mut rules.profiles[1];
    profile.second_stage = Some(SecondStage {
        division: 3,
        pools: vec![
            StagePool {
                name: "montée".into(),
                seats: seats(1..=4),
            },
            StagePool {
                name: "maintien".into(),
                seats: seats(5..=12),
            },
        ],
        points: Vec::new(),
    });
    // two go up from the first pool, no more from each group
    profile.boundaries[1].down = 2;
    profile.cup.continental_round = Some(3);
    profile.cup.supercup_round = None;
    assert_eq!(rules.validate(), Ok(()));
    content.nations[0].supercup_stadium = Some(StadiumContent {
        name: "Stade du Cap".into(),
        city: "Cap-Gris".into(),
        capacity: 20_000,
    });
    let params = GenParams {
        clubs: 48,
        ..GenParams::preset(WorldSize::Demo)
    };
    let w = generate_with(&params, &rules, &content, 7);
    assert_eq!(w.validate(), Ok(()));
    let season = *w.seasons_of(NationId(0)).last().unwrap();
    let of = |e: &EditionId| &w.competitions[w.editions[e.index()].competition.index()];
    let editions = w.editions_of_season(season);
    let pools: Vec<&EditionId> = (editions.iter())
        .filter(|e| of(e).kind == CompetitionKind::SecondStage)
        .collect();
    let named: Vec<_> = pools
        .iter()
        .map(|e| (w.names.get(of(e).name), of(e).tier))
        .collect();
    assert_eq!(
        named,
        [("Ligue Trois, montée", 3), ("Ligue Trois, maintien", 3)]
    );
    // nobody yet; nor in the cup, whose clubs engaged in Europe enter later
    let cup = editions
        .iter()
        .find(|e| of(e).kind == CompetitionKind::Cup)
        .unwrap();
    assert!(
        pools
            .iter()
            .chain([&cup])
            .all(|e| w.entries_of(**e).is_empty())
    );
    let supercup = editions
        .iter()
        .find(|e| of(e).kind == CompetitionKind::Supercup)
        .unwrap();
    let ground = &w.stadiums[of(supercup).stadium.unwrap().index()];
    assert_eq!(w.names.get(ground.name), "Stade du Cap");
    assert_eq!(w.names.get(w.cities[ground.city.index()].name), "Cap-Gris");
    assert_eq!(of(cup).stadium, None);
    // eleven matches at home, then 7 or 15: the same money over more of them
    let last = *editions.iter().find(|e| of(e).tier == 3).unwrap();
    let now = w.forecast_of(last, w.clubs_in(last).next().unwrap());
    assert!(now.price < once.price, "{} puis {}", once.price, now.price);
    assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
    let mut broken = w.clone();
    broken.competitions[0].stadium = Some(ofm_world::StadiumId(u32::MAX));
    assert!(broken.validate().is_err());
}

#[test]
fn the_continental_titleholders_may_be_given() {
    let mut nation = orvanie();
    nation.divisions[1].given[0].last_continental = Some(3);
    nation.divisions[0].given[0].last_continental = Some(1);
    let params = GenParams {
        nations: 6,
        clubs: 144,
        persons: 144 * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Standard)
    };
    for seed in [3, 4] {
        let w = generate_with(&params, &rules(), &content(vec![nation.clone()]), seed);
        assert_eq!(w.validate(), Ok(()));
        let winner = |tier: u8| {
            let won = w.outcomes.iter().find(|o| {
                let c = &w.competitions[w.editions[o.edition.index()].competition.index()];
                (c.kind, c.tier) == (CompetitionKind::Continental, tier)
            });
            w.teams[won.unwrap().team.index()].club()
        };
        assert_eq!(winner(1), find(&w, "Marine de Port-Orvan"));
        assert_eq!(winner(3), find(&w, "Étoile de Brume"));
        assert!(![winner(1), winner(3)].contains(&winner(2)));
    }
}

#[test]
fn a_nation_may_have_had_the_best_continental_season() {
    let params = GenParams {
        nations: 6,
        clubs: 144,
        persons: 144 * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Standard)
    };
    let mut nation = orvanie();
    nation.strength = Some(4);
    let last = |nation: &NationContent, seed| -> Vec<u32> {
        let w = generate_with(&params, &rules(), &content(vec![nation.clone()]), seed);
        assert_eq!(w.validate(), Ok(()));
        let nations = (0..6).map(NationId);
        nations
            .map(|n| w.nation_coefficients_of(n).last().unwrap().points)
            .collect()
    };
    for seed in 1..=5 {
        nation.performance_place = false;
        let drawn = last(&nation, seed);
        nation.performance_place = true;
        let told = last(&nation, seed);
        assert!(told[1..].iter().all(|p| *p < told[0]), "{told:?}");
        assert_eq!(told[1..], drawn[1..]);
    }
}

#[test]
fn a_club_may_start_with_points_withdrawn() {
    let mut nation = orvanie();
    nation.divisions[1].given[0].points_deducted = Some(4);
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(vec![nation]), 7);
    assert_eq!(w.validate(), Ok(()));
    let season = w.seasons_of(NationId(0))[1];
    let ruled = Sanction {
        club: find(&w, "Étoile de Brume"),
        season,
        on: w.seasons[season.index()].start,
        penalty: Penalty::Points(4),
        breach: Breach::Ruled,
    };
    assert_eq!(w.sanctions, [ruled]);
    assert!(from_bytes(&to_bytes(&w)).unwrap().sanctions == w.sanctions);
}

#[test]
fn a_game_remembers_its_contents() {
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(vec![orvanie()]), 7);
    assert_eq!(w.packs[0].version, "1.2");
    assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
}

#[test]
fn a_whole_squad_has_nobody_invented() {
    let field = [
        Position::CentreBack,
        Position::CentralMid,
        Position::Striker,
    ];
    let squad = |count: usize, keepers: usize| -> Vec<PlayerContent> {
        let position = |i: usize| match i {
            i if i < keepers => Position::Goalkeeper,
            i => field[i % field.len()],
        };
        let named = |i| player(&format!("Joueur{i}"), position(i));
        (0..count).map(named).collect()
    };
    let mut nation = orvanie();
    let given = &mut nation.divisions[0].given;
    given[0].players = squad(18, 1);
    given[1].players = squad(17, 1);
    let w = generate_with(
        &GenParams::preset(WorldSize::Demo),
        &rules(),
        &content(vec![nation]),
        7,
    );
    assert_eq!(w.validate(), Ok(()));
    let of = |club: &str| {
        let contracts = w.contracts_of_team(w.senior_team(find(&w, club))).iter();
        let people = contracts.map(|c| &w.persons[w.contracts[c.index()].person.index()]);
        let players: Vec<_> = people.filter(|p| p.is_player()).collect();
        let keepers = |p: &&&ofm_world::Person| p.best_position() == Position::Goalkeeper;
        (players.len(), players.iter().filter(keepers).count())
    };
    // one goalkeeper is not enough for a season
    assert_eq!(of("Marine de Port-Orvan"), (19, 2));
    assert!(of("Dockers FC").0 >= 25);
}

#[test]
fn countries_name_the_invented_nations_and_the_rest_have_no_league() {
    let country = |code: &[u8; 3], name: &str, strength| CountryContent {
        code: *code,
        name: name.into(),
        strength,
        profile: None,
        calendar: None,
    };
    let mut nation = orvanie();
    nation.divisions[0].given[0].players = vec![PlayerContent {
        first_name: String::new(),
        nationality: Some(*b"ZED"),
        ..player("Oumari", Position::Striker)
    }];
    nation.divisions[0].given[0].coach = Some(CoachContent {
        first_name: "Mara".into(),
        last_name: "Tolvi".into(),
        birth: Some(day(1971, 5, 6)),
        nationality: Some(*b"TIR"),
    });
    let all = Content {
        countries: vec![
            country(b"ZED", "Zédie", None),
            country(b"TIR", "Tirène", Some(12)),
            country(b"VAL", "Valdorie", Some(1)),
        ],
        ..content(vec![nation])
    };
    let params = GenParams {
        nations: 2,
        ..GenParams::preset(WorldSize::Demo)
    };
    let w = generate_with(&params, &rules(), &all, 7);
    assert_eq!(w.validate(), Ok(()));
    let codes: Vec<&[u8; 3]> = w.nations.iter().map(|n| &n.code).collect();
    assert_eq!(codes, [b"ORV", b"VAL", b"TIR", b"ZED"]);
    let playing: Vec<NationId> = w.nations_in_play().collect();
    assert_eq!(playing, [NationId(0), NationId(1)]);
    assert!(w.seasons_of(NationId(2)).is_empty());
    let named = |last: &str| {
        let own = |p: &&ofm_world::Person| w.names.get(p.last_name) == last;
        w.persons.iter().find(own).unwrap()
    };
    assert_eq!(named("Oumari").nation, NationId(3));
    assert_eq!(w.names.get(named("Oumari").first_name), "");
    let coach = named("Tolvi");
    assert_eq!((coach.nation, coach.birth), (NationId(2), day(1971, 5, 6)));
    let club = find(&w, "Marine de Port-Orvan");
    let first = w.seasons_of(NationId(0))[1];
    let (head, _) = w.head_coach(club, w.seasons[first.index()].start).unwrap();
    assert_eq!(&w.persons[head.index()], coach);
    // nobody invented comes from a country without a league
    let from = |n: u32| w.persons.iter().filter(|p| p.nation == NationId(n)).count();
    assert_eq!((from(2), from(3)), (1, 1));
}

#[test]
fn the_season_before_is_the_one_a_content_tells() {
    let mut nation = orvanie();
    nation.divisions[0].given[0].last_season = Some(4);
    nation.divisions[0].given[1].last_season = Some(1);
    // relegated since, but it won the cup
    let third = &mut nation.divisions[1].given[0];
    (third.last_season, third.last_cup) = (Some(12), Some(1));
    let params = GenParams::preset(WorldSize::Demo);
    let w = generate_with(&params, &rules(), &content(vec![nation]), 7);
    assert_eq!(w.validate(), Ok(()));
    let season = w.seasons_of(NationId(0))[0];
    let ranks = |edition: usize| -> Vec<&str> {
        let edition = w.editions_of_season(season)[edition];
        let all = w.outcomes_of(edition).iter();
        let all = all.map(|o| &w.outcomes[o.index()]);
        let mut all: Vec<_> = all.map(|o| (o.position, o.team)).collect();
        all.sort_unstable();
        let name = |t: ofm_world::TeamId| name_of(&w, w.teams[t.index()].club());
        all.into_iter().map(|(_, t)| name(t)).collect()
    };
    let league = ranks(0);
    assert_eq!(league.len(), 12);
    assert_eq!(league[0], "Dockers FC");
    assert_eq!(league[3], "Marine de Port-Orvan");
    assert_eq!(league[11], "Étoile de Brume");
    assert_eq!(ranks(1)[0], "Étoile de Brume");
}
