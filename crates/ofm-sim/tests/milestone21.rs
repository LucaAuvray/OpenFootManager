//! Exit criterion of milestone 21: a nation whose last division is played in two stages, with a cup of the leagues kept for
//! the best clubs of the season before, and a national cup the clubs engaged in Europe enter late.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{
    FEASIBILITY_SEASONS, Simulation, check_feasibility, check_reserves, league_ranking,
    new_game_with,
};
use ofm_world::content::{ClubContent, Content, DivisionContent, NationContent, StadiumContent};
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{
    Competition, CompetitionKind, EditionId, Entry, Fixture, GenParams, NationId, Reason, SeasonId,
    TeamId, World, WorldSize, from_bytes, to_bytes,
};

const SIZES: [u32; 3] = [18, 18, 20];
const HOME: NationId = NationId(0);
const CALENDAR: &str = include_str!("two-stages/calendar.toml");
const PROFILE: &str = include_str!("two-stages/profile.toml");
/// Clubs with a reserve team, and the division it starts in.
const PARENTS: [(&str, usize); 3] = [("Une 0", 1), ("Une 1", 1), ("Deux 0", 2)];
/// Numbers a content gives for the first cup of the leagues.
const NUMBERS: [(&str, u8); 3] = [("Une 1", 2), ("Une 2", 8), ("Trois 0", 7)];
/// The points a club starts the second stage with, from the best of the division to the last.
const START: [i16; 20] = [0, 0, 0, 0, 0, 0, 0, 0, 9, 8, 8, 7, 6, 6, 5, 4, 3, 2, 1, 1];
/// Who plays in each pool: group and place.
const POOLS: [&[[usize; 2]]; 3] = [
    &[
        [1, 1],
        [2, 1],
        [1, 2],
        [2, 2],
        [1, 3],
        [2, 3],
        [1, 4],
        [2, 4],
    ],
    &[[1, 5], [2, 6], [2, 7], [1, 8], [1, 9], [2, 10]],
    &[[2, 5], [1, 6], [1, 7], [2, 8], [2, 9], [1, 10]],
];

fn rules() -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let layer = vec![
        ("calendars/two-stages.toml".to_owned(), CALENDAR.to_owned()),
        ("nations/two-stages.toml".to_owned(), PROFILE.to_owned()),
    ];
    RuleSet::load_layers(&data, &[layer]).unwrap()
}

fn places(rules: &RuleSet) -> (usize, usize) {
    let profile = rules.profiles.iter().position(|p| p.name == "two-stages");
    let calendar = rules.calendars.iter().position(|c| c.name == "two-stages");
    (profile.unwrap(), calendar.unwrap())
}

fn game(seed: u64, rules: RuleSet, params: &GenParams) -> Simulation {
    let (profile, calendar) = places(&rules);
    let named = |name: &str| ClubContent {
        name: name.into(),
        cup_rank: NUMBERS.iter().find(|n| n.0 == name).map(|n| n.1),
        ..ClubContent::default()
    };
    let mut divisions: Vec<DivisionContent> = (SIZES.into_iter().zip(["Une", "Deux", "Trois"]))
        .map(|(clubs, name)| DivisionContent {
            name: name.into(),
            clubs,
            given: (0..3).map(|i| named(&format!("{name} {i}"))).collect(),
            fixtures: Vec::new(),
        })
        .collect();
    for (parent, division) in PARENTS {
        divisions[division].given.push(ClubContent {
            reserve_of: Some(parent.into()),
            ..named(&format!("{parent} B"))
        });
    }
    let ground = |name: &str| StadiumContent {
        name: name.into(),
        city: "Port-Orvan".into(),
        capacity: 30_000,
    };
    let nation = NationContent {
        code: *b"ORV",
        name: "Orvanie".into(),
        profile: profile as u16,
        calendar: calendar as u16,
        strength: Some(1),
        first_names: Vec::new(),
        last_names: Vec::new(),
        cup: None,
        supercup: None,
        league_cup: None,
        stadium: Some(ground("National")),
        supercup_stadium: Some(ground("Stade de la Supercoupe")),
        league_cup_stadium: Some(ground("Stade de la Ligue")),
        transfers_from: None,
        performance_place: false,
        divisions,
    };
    let content = Content {
        nations: vec![nation],
        own_profiles: 1,
        own_calendars: 1,
        ..Content::default()
    };
    new_game_with(params, rules, &content, seed).unwrap()
}

fn competition(w: &World, e: EditionId) -> &Competition {
    &w.competitions[w.editions[e.index()].competition.index()]
}

fn editions(w: &World, season: SeasonId, kind: CompetitionKind, tier: u8) -> Vec<EditionId> {
    let all = w.editions_of_season(season).iter().copied();
    all.filter(|e| (competition(w, *e).kind, competition(w, *e).tier) == (kind, tier))
        .collect()
}

fn fixtures(w: &World, e: EditionId) -> Vec<&Fixture> {
    let all = w.fixtures_of(e).iter();
    all.map(|f| &w.fixtures[f.index()]).collect()
}

fn entries(w: &World, e: EditionId) -> Vec<&Entry> {
    let all = w.entries_of(e).iter();
    all.map(|e| &w.entries[e.index()]).collect()
}

fn club(w: &World, t: TeamId) -> &str {
    w.names.get(w.clubs[w.teams[t.index()].club().index()].name)
}

/// The teams of a league, or of a pool, in the order of its table.
fn table(w: &World, e: EditionId) -> Vec<TeamId> {
    let rows = league_ranking(w, e).rows;
    rows.iter().map(|r| TeamId(r.team)).collect()
}

fn league(w: &World, season: SeasonId, tier: u8) -> EditionId {
    editions(w, season, CompetitionKind::League, tier)[0]
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

/// The seasons it played, in order.
fn seasons(w: &World) -> Vec<SeasonId> {
    let all = w.seasons_of(HOME).iter().copied();
    all.filter(|s| !w.seasons[s.index()].synthetic).collect()
}

fn first_team(w: &World, t: TeamId) -> bool {
    w.parent_of(t).is_none()
}

#[test]
fn its_rules_hold_in_a_standard_world() {
    let rules = rules();
    let (profile, calendar) = places(&rules);
    check_feasibility(&rules, profile, calendar, &SIZES, 2026, FEASIBILITY_SEASONS).unwrap();
    check_reserves(&rules, profile, &SIZES, 4).unwrap();
    let wrong = |change: fn(&mut RuleSet, usize, usize), sizes: &[u32]| {
        let mut rules = rules.clone();
        change(&mut rules, profile, calendar);
        check_feasibility(&rules, profile, calendar, sizes, 2026, 1).unwrap_err()
    };
    let e = wrong(|r, _, c| r.calendars[c].lower[1].stages = None, &SIZES);
    assert!(e.contains("division 3") && e.contains("stages"), "{e}");
    let e = wrong(|_, _, _| {}, &[18, 18, 22]);
    assert!(e.contains("22 clubs pour les 20 places"), "{e}");
    // fourteen rounds in two months
    let late = |r: &mut RuleSet, _: usize, c: usize| {
        let stages = r.calendars[c].lower[1].stages.as_mut().unwrap();
        stages.second_start.month = 4;
    };
    assert!(wrong(late, &SIZES).contains("division 3"));
    // semi-finals and final of the cup of the leagues two days apart
    let soon = |r: &mut RuleSet, _: usize, c: usize| {
        r.calendars[c].league_cup_dates[2].day = 7;
        r.calendars[c].league_cup_dates[2].weekday = Some(ofm_core::Weekday::Thu);
    };
    assert!(wrong(soon, &SIZES).contains("coupe de la ligue"));
    // the second division would have no two clubs for its places
    let e = check_reserves(&rules, profile, &SIZES, 17).unwrap_err();
    assert!(e.contains("coupe de la ligue"), "{e}");
}

#[test]
fn eight_seasons_follow_its_rules() {
    let params = GenParams::preset(WorldSize::Standard);
    let run = |stops: bool| {
        let mut sim = game(21, rules(), &params);
        for year in 2026..2034 {
            // in the first stage, between the two, and in the second one
            for day in [d(year, 10, 30), d(year + 1, 2, 9), d(year + 1, 4, 6)] {
                if !stops {
                    break;
                }
                sim.advance_until(day);
                sim = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
            }
        }
        sim.advance_until(d(2034, 7, 2));
        sim.into_world()
    };
    let (w, again) = std::thread::scope(|s| {
        let other = s.spawn(|| run(true));
        (run(false), other.join().unwrap())
    });
    assert!(to_bytes(&w) == to_bytes(&again));
    assert_eq!(w.validate(), Ok(()));
    let all = seasons(&w);
    let mut seen = BTreeMap::new();
    for (i, &season) in all.iter().enumerate() {
        for (tier, size) in (1..).zip(SIZES) {
            let groups = editions(&w, season, CompetitionKind::League, tier);
            let clubs: usize = groups.iter().map(|e| w.entries_of(*e).len()).sum();
            assert_eq!(clubs as u32, size);
        }
        league_cup(&w, season, i.checked_sub(1).map(|i| all[i]));
        let supercup = editions(&w, season, CompetitionKind::Supercup, 0)[0];
        for f in fixtures(&w, supercup) {
            let ground = w.stadiums[f.venue.index()].name;
            assert_eq!(w.names.get(ground), "Stade de la Supercoupe");
        }
        if !w.seasons[season.index()].closed {
            continue;
        }
        stages(&w, season);
        moves(&w, season, &mut seen);
        cup(&w, season, &mut seen);
    }
    for what in [
        "réserve en haut",
        "grand chez lui",
        "club européen",
        "clubs européens face à face",
    ] {
        assert!(seen.contains_key(what), "{what} : {seen:?}");
    }
}

/// The groups, then the pools: who plays where, from how many points, and when.
fn stages(w: &World, season: SeasonId) {
    let groups = editions(w, season, CompetitionKind::League, 3);
    let pools = editions(w, season, CompetitionKind::SecondStage, 3);
    assert_eq!((groups.len(), pools.len()), (2, 3));
    let name = |e: EditionId| w.names.get(competition(w, e).name);
    let names: Vec<&str> = pools.iter().map(|e| name(*e)).collect();
    assert_eq!(
        names,
        ["Trois, montée", "Trois, maintien 1", "Trois, maintien 2"]
    );
    let dates = |e: EditionId| fixtures(w, e).into_iter().map(|f| f.date);
    let last = groups.iter().flat_map(|e| dates(*e)).max().unwrap();
    let first = pools.iter().flat_map(|e| dates(*e)).min().unwrap();
    assert!(last < first, "{last} puis {first}");
    let tables: Vec<Vec<TeamId>> = groups.iter().map(|e| table(w, *e)).collect();
    // from the best of the division to the last: by place, then by what they did
    let mut order: Vec<(usize, [i32; 3], TeamId)> = Vec::new();
    for e in &groups {
        assert_eq!(fixtures(w, *e).len(), 90);
        for (place, r) in league_ranking(w, *e).rows.iter().enumerate() {
            let [scored, conceded] = [r.goals_for, r.goals_against].map(i32::from);
            let did = [-i32::from(r.points), conceded - scored, -scored];
            order.push((place, did, TeamId(r.team)));
        }
    }
    order.sort_unstable();
    for (pool, seats) in pools.iter().zip(POOLS) {
        let there: BTreeSet<TeamId> = w.teams_in_edition(*pool).collect();
        let wanted = seats.iter().map(|[g, place]| tables[g - 1][place - 1]);
        assert_eq!(there, wanted.collect());
        assert_eq!(fixtures(w, *pool).len(), seats.len() * (seats.len() - 1));
        for r in league_ranking(w, *pool).rows {
            let rank = order.iter().position(|o| o.2 == TeamId(r.team)).unwrap();
            let won = 3 * i16::try_from(r.won).unwrap() + i16::try_from(r.drawn).unwrap();
            assert_eq!(r.points, START[rank] + won, "{}", club(w, TeamId(r.team)));
        }
    }
    // the group keeps the place, and tells what the pool decided
    let reason = |e: EditionId, team: TeamId| {
        let mut all = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
        all.find(|o| o.team == team)
            .map(|o| (o.position, o.reason))
            .unwrap()
    };
    for (group, table) in groups.iter().zip(&tables) {
        for (place, team) in (1..).zip(table) {
            let pool = pools
                .iter()
                .find(|p| w.teams_in_edition(**p).any(|t| t == *team));
            let (position, fate) = reason(*group, *team);
            assert_eq!(position, place);
            assert_eq!(fate, reason(*pool.unwrap(), *team).1);
        }
    }
}

/// The two best clubs of the first pool go up, and the third one meets the third last of the division above, at home last;
/// a reserve team leaves its place.
fn moves(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let pool = editions(w, season, CompetitionKind::SecondStage, 3)[0];
    let above = table(w, league(w, season, 2));
    // a reserve team may not join the division its club plays in, or is to play in
    let club_goes = |t: TeamId| {
        let club = w.senior_team(w.parent_of(t)?);
        let all = (1..=3)
            .flat_map(|tier| editions(w, season, CompetitionKind::League, tier))
            .flat_map(|e| w.outcomes_of(e));
        let own = (all.map(|o| &w.outcomes[o.index()])).find(|o| o.team == club)?;
        let tier = competition(w, own.edition).tier;
        Some(match own.reason {
            Reason::Promoted { .. } => tier - 1,
            Reason::Relegated { .. } => tier + 1,
            _ => tier,
        })
    };
    let free: Vec<TeamId> = (table(w, pool).into_iter())
        .filter(|t| club_goes(*t).is_none_or(|tier| tier < 2))
        .collect();
    if free[..3] != table(w, pool)[..3] {
        *seen.entry("réserve en haut").or_default() += 1;
    }
    let outcomes = (w.outcomes_of(pool).iter()).map(|o| &w.outcomes[o.index()]);
    let up = outcomes.filter(|o| matches!(o.reason, Reason::Promoted { .. }));
    let up: BTreeSet<TeamId> = up.map(|o| o.team).collect();
    assert_eq!(up, free[..2].iter().copied().collect());
    let playoff = editions(w, season, CompetitionKind::Playoff, 2)[0];
    let legs = fixtures(w, playoff);
    let [first, second] = legs[..] else {
        panic!("{} manches", legs.len())
    };
    assert_eq!((first.home, first.away), (second.away, second.home));
    assert_eq!(first.away, free[2]);
    // the other playoff seat of that division, to go up, is in its upper half
    let seat = (w.outcomes_of(league(w, season, 2)).iter())
        .map(|o| &w.outcomes[o.index()])
        .filter(|o| o.reason == Reason::PlayoffSpot && above[9..].contains(&o.team));
    assert_eq!(seat.map(|o| o.team).collect::<Vec<_>>(), [first.home]);
    assert!(fixtures(w, pool).iter().all(|f| f.date < first.date));
}

/// The first six clubs of the top division and the first two of the next one, in a bracket, the best ranked at home; the
/// last three matches on one ground.
fn league_cup(w: &World, season: SeasonId, before: Option<SeasonId>) {
    let cup = editions(w, season, CompetitionKind::Cup, 1)[0];
    let number: BTreeMap<u16, TeamId> =
        (entries(w, cup).iter()).map(|e| (e.seed, e.team)).collect();
    assert_eq!(
        number.keys().copied().collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert!(number.values().all(|t| first_team(w, *t)));
    match before {
        Some(before) => {
            let best = |tier, n| {
                let all = table(w, league(w, before, tier)).into_iter();
                all.filter(|t| first_team(w, *t)).take(n)
            };
            let wanted: Vec<TeamId> = best(1, 6).chain(best(2, 2)).collect();
            assert_eq!(number.values().copied().collect::<Vec<_>>(), wanted);
        }
        None => {
            for (name, n) in NUMBERS {
                assert_eq!(club(w, number[&n.into()]), name);
            }
        }
    }
    if !w.seasons[season.index()].closed {
        return;
    }
    let all = fixtures(w, cup);
    let of = |round: u8| all.iter().filter(move |f| f.round == round);
    let first: BTreeSet<(TeamId, TeamId)> = of(1).map(|f| (f.home, f.away)).collect();
    let pairs = [(1, 8), (3, 6), (2, 7), (4, 5)];
    assert_eq!(
        first,
        pairs
            .map(|(a, b)| (number[&a], number[&b]))
            .into_iter()
            .collect()
    );
    assert_eq!((of(2).count(), of(3).count()), (2, 1));
    // the winners of 1–8 and 3–6 meet, and those of the other two
    for f in of(2) {
        let half = |t| [1, 8, 3, 6].iter().any(|n| number[n] == t);
        assert_eq!(half(f.home), half(f.away));
    }
    for f in of(2).chain(of(3)) {
        let ground = w.stadiums[f.venue.index()].name;
        assert_eq!(w.names.get(ground), "Stade de la Ligue");
    }
    assert!(of(2).all(|f| of(3).all(|last| last.date.days() - f.date.days() >= 2)));
}

fn cup(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let cup = editions(w, season, CompetitionKind::Cup, 0)[0];
    let year = w.seasons[season.index()].start.ymd().0;
    let engaged: BTreeSet<TeamId> = (0..w.editions.len())
        .map(EditionId::from_index)
        .filter(|e| competition(w, *e).kind == CompetitionKind::Continental)
        .filter(|e| {
            let season = &w.seasons[w.editions[e.index()].season.index()];
            !season.synthetic && season.start.ymd().0 == year
        })
        .flat_map(|e| w.teams_in_edition(e).collect::<Vec<_>>())
        .collect();
    let mut late = 0;
    for e in entries(w, cup) {
        assert!(first_team(w, e.team));
        let europe = engaged.contains(&e.team);
        assert_eq!(e.round, if europe { 2 } else { 1 }, "{}", club(w, e.team));
        late += u32::from(europe);
    }
    *seen.entry("club européen").or_default() += late;
    assert_eq!(w.entries_of(cup).len(), 53);
    let mut tier = BTreeMap::new();
    for division in 1..=3 {
        for e in editions(w, season, CompetitionKind::League, division) {
            tier.extend(w.teams_in_edition(e).map(|t| (t, division)));
        }
    }
    for (round, matches) in (1..).zip([21, 16, 8, 4, 2, 1]) {
        let own: Vec<&Fixture> = (fixtures(w, cup).into_iter())
            .filter(|f| f.round == round)
            .collect();
        assert_eq!(own.len(), matches, "tour {round}");
        for f in own {
            let higher = tier[&f.home] < tier[&f.away];
            if round == 2 && [f.home, f.away].iter().all(|t| engaged.contains(t)) {
                *seen.entry("clubs européens face à face").or_default() += 1;
            }
            assert!(
                round > 1 || !higher,
                "le club du dessus reçoit au premier tour"
            );
            if round >= 5 {
                let ground = w.stadiums[f.venue.index()].name;
                assert_eq!(w.names.get(ground), "National");
            } else if higher {
                *seen.entry("grand chez lui").or_default() += 1;
            }
        }
    }
}

/// Level on points is level on everything: clubs of a pool play again, and it closes on it.
#[test]
fn a_pool_has_its_deciders() {
    let mut rules = rules();
    let (profile, _) = places(&rules);
    rules.profiles[profile].tie_breakers.clear();
    let clubs = SIZES.iter().sum();
    let params = GenParams {
        clubs,
        persons: clubs * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Demo)
    };
    let mut sim = game(5, rules, &params);
    let mut played = 0;
    for year in 2027..2037 {
        sim.advance_until(d(year, 7, 2));
        let w = sim.world();
        let season = *seasons(w).iter().rev().nth(1).unwrap();
        let pool = editions(w, season, CompetitionKind::SecondStage, 3)[0];
        let there: BTreeSet<TeamId> = w.teams_in_edition(pool).collect();
        for decider in editions(w, season, CompetitionKind::Decider, 0) {
            for f in fixtures(w, decider)
                .into_iter()
                .filter(|f| there.contains(&f.home))
            {
                assert!(there.contains(&f.away));
                let order = table(w, pool);
                let at = |t: TeamId| order.iter().position(|o| *o == t).unwrap();
                assert_eq!(at(f.home).abs_diff(at(f.away)), 1);
                played += 1;
            }
        }
        stages(w, season);
    }
    assert!(played > 0, "aucun match d'appui en dix saisons");
}
