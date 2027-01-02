//! Exit criterion of milestone 18: a nation whose last division plays in two groups, with reserve teams that never meet
//! their club, and a cup whose biggest clubs enter late and draw the smallest.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{FEASIBILITY_SEASONS, Simulation, check_feasibility, check_reserves, new_game_with};
use ofm_world::content::{ClubContent, Content, DivisionContent, NationContent};
use ofm_world::{
    Competition, CompetitionKind, EditionId, Fixture, GenParams, NationId, Outcome, Reason,
    SeasonId, TeamId, World, WorldSize, to_bytes,
};

const SIZES: [u32; 3] = [20, 22, 40];
const HOME: NationId = NationId(0);
/// Clubs of the first division with a reserve team in the second one, then in each group of the third one; clubs of the
/// second one with a reserve team in the third one.
const RESERVES: [(&str, usize, Option<u8>); 9] = [
    ("Une 0", 1, None),
    ("Une 1", 1, None),
    ("Une 2", 1, None),
    ("Une 3", 2, Some(1)),
    ("Une 4", 2, Some(1)),
    ("Une 5", 2, Some(2)),
    ("Deux 0", 2, Some(1)),
    ("Deux 1", 2, Some(2)),
    ("Deux 2", 2, Some(2)),
];

const CALENDAR: &str = include_str!("grouped/calendar.toml");
const PROFILE: &str = include_str!("grouped/profile.toml");

fn rules_with(profile: &str) -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let layer = vec![
        ("calendars/grouped.toml".to_owned(), CALENDAR.to_owned()),
        ("nations/grouped.toml".to_owned(), profile.to_owned()),
    ];
    RuleSet::load_layers(&data, &[layer]).unwrap()
}

/// The places of its profile and of its calendar.
fn places(rules: &RuleSet) -> (usize, usize) {
    let profile = rules.profiles.iter().position(|p| p.name == "grouped");
    let calendar = rules.calendars.iter().position(|c| c.name == "grouped");
    (profile.unwrap(), calendar.unwrap())
}

fn game(seed: u64) -> Simulation {
    let rules = rules_with(PROFILE);
    let (profile, calendar) = places(&rules);
    let named = |name: &str| ClubContent {
        name: name.into(),
        ..ClubContent::default()
    };
    let mut divisions: Vec<DivisionContent> = (SIZES.into_iter().zip(["Une", "Deux", "Trois"]))
        .map(|(clubs, name)| DivisionContent {
            name: name.into(),
            clubs,
            given: Vec::new(),
            fixtures: Vec::new(),
        })
        .collect();
    for i in 0..6 {
        divisions[0].given.push(named(&format!("Une {i}")));
    }
    for i in 0..3 {
        divisions[1].given.push(named(&format!("Deux {i}")));
    }
    for (parent, division, group) in RESERVES {
        divisions[division].given.push(ClubContent {
            reserve_of: Some(parent.into()),
            group,
            ..named(&format!("{parent} B"))
        });
    }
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
        stadium: None,
        supercup_stadium: None,
        league_cup_stadium: None,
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
    let params = GenParams::preset(WorldSize::Standard);
    new_game_with(&params, rules, &content, seed).unwrap()
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

fn competition(w: &World, e: EditionId) -> &Competition {
    &w.competitions[w.editions[e.index()].competition.index()]
}

fn editions(w: &World, season: SeasonId, kind: CompetitionKind, tier: u8) -> Vec<EditionId> {
    let all = w.editions_of_season(season).iter().copied();
    all.filter(|e| (competition(w, *e).kind, competition(w, *e).tier) == (kind, tier))
        .collect()
}

fn fixtures(w: &World, e: EditionId) -> impl Iterator<Item = &Fixture> {
    w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()])
}

fn outcomes(w: &World, e: EditionId) -> impl Iterator<Item = &Outcome> {
    w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()])
}

/// The division and the group of each team of a season.
fn leagues(w: &World, season: SeasonId) -> BTreeMap<TeamId, (u8, usize)> {
    let mut of = BTreeMap::new();
    for tier in 1..=3 {
        let groups = editions(w, season, CompetitionKind::League, tier);
        for (g, e) in groups.into_iter().enumerate() {
            of.extend(w.teams_in_edition(e).map(|t| (t, (tier, g))));
        }
    }
    of
}

#[test]
fn seasons_run_with_groups_and_reserve_teams() {
    let seasons = 2026..2034;
    let run = || {
        let mut sim = game(42).with_drawn_scores();
        sim.advance_until(d(seasons.end, 7, 2));
        sim.into_world()
    };
    let (w, again) = std::thread::scope(|s| {
        let other = s.spawn(run);
        (run(), other.join().unwrap())
    });
    assert!(to_bytes(&w) == to_bytes(&again), "même graine, même monde");
    let parent = |t: TeamId| w.parent_of(t).map(|c| w.senior_team(c));
    // what the seasons must have shown at least once
    let (mut stopped, mut joined, mut apart) = (0, 0, 0);
    for year in seasons.clone() {
        let season = w.season_at(HOME, d(year, 9, 1)).unwrap();
        let next = w.season_at(HOME, d(year + 1, 9, 1)).unwrap();
        let (now, then) = (leagues(&w, season), leagues(&w, next));
        for (tier, groups) in [(1, vec![20]), (2, vec![22]), (3, vec![20, 20])] {
            let all = editions(&w, season, CompetitionKind::League, tier);
            let sizes: Vec<usize> = all.iter().map(|e| w.entries_of(*e).len()).collect();
            assert_eq!(sizes, groups);
            for (e, clubs) in all.into_iter().zip(groups) {
                assert_eq!(fixtures(&w, e).count(), clubs * (clubs - 1));
                let (first, last) = (d(year, 8, 15), d(year + 1, 5, 28));
                assert!(fixtures(&w, e).all(|f| (first..=last).contains(&f.date)));
            }
        }

        // a reserve team is under its club, unless there is nothing lower
        for (&team, &(tier, _)) in &now {
            let Some(club) = parent(team) else { continue };
            assert!(
                now[&club].0 < tier || tier == 3,
                "{year} : {} en division {tier}",
                name_of(&w, team)
            );
            joined += usize::from(now[&club].0 == tier);
        }

        // as many up as down: one from each group and two by the play-off, or the next ones
        let moves = |from: u8, to: u8| -> BTreeSet<TeamId> {
            let all = now.iter().filter(|(_, n)| n.0 == from);
            all.filter(|(t, _)| then[t].0 == to)
                .map(|(t, _)| *t)
                .collect()
        };
        assert_eq!(moves(1, 2).len(), moves(2, 1).len());
        assert_eq!(moves(2, 3).len(), moves(3, 2).len());
        assert!((2..=4).contains(&moves(3, 2).len()));
        let groups = editions(&w, season, CompetitionKind::League, 3);
        let mut seats = BTreeMap::new();
        for (g, &e) in groups.iter().enumerate() {
            let mut rows: Vec<&Outcome> = outcomes(&w, e).collect();
            rows.sort_by_key(|o| o.position);
            let up: Vec<&&Outcome> = (rows.iter())
                .filter(|o| matches!(o.reason, Reason::Promoted { .. }))
                .collect();
            assert_eq!(up.len(), 1);
            // whoever is above the promoted club could not go up
            for o in &rows[..usize::from(up[0].position) - 1] {
                let club = parent(o.team).expect("une équipe réserve");
                assert!(now[&club].0 == 2 || then[&club].0 >= 2);
                stopped += 1;
            }
            let spots = rows.iter().filter(|o| o.reason == Reason::PlayoffSpot);
            let spots: Vec<&&Outcome> = spots.collect();
            assert_eq!(spots.len(), 4);
            for (rank, o) in spots.into_iter().enumerate() {
                seats.insert(o.team, (rank, g));
            }
        }

        // second to fifth of each group, second against fifth of the other one; then the winner of a match meets that
        // of the opposite one
        let playoff = editions(&w, season, CompetitionKind::Playoff, 2)[0];
        assert_eq!(w.entries_of(playoff).len(), 8);
        assert_eq!(fixtures(&w, playoff).count(), 12);
        let side = |t: TeamId| {
            let (rank, g) = seats[&t];
            rank % 2 == g
        };
        for f in fixtures(&w, playoff) {
            let (a, b) = (seats[&f.home], seats[&f.away]);
            if f.round == 1 {
                assert!(a.0 + b.0 == 3 && a.1 != b.1, "{a:?} {b:?}");
                // the better ranked one is at home last
                assert_eq!(a.0 > b.0, f.leg == 1);
            }
            assert_eq!(side(f.home), side(f.away));
            apart += 1;
        }
        let won = outcomes(&w, playoff).filter(|o| matches!(o.reason, Reason::Won { .. }));
        assert_eq!(won.count(), 2);
        let lost = outcomes(&w, playoff).filter(|o| o.position == 2);
        assert_eq!(lost.count(), 2);

        // the cup: no reserve team, and the clubs of the supercup among the last 32
        let cup = editions(&w, season, CompetitionKind::Cup, 0)[0];
        assert_eq!(w.entries_of(cup).len(), 82 - RESERVES.len());
        assert!(w.teams_in_edition(cup).all(|t| parent(t).is_none()));
        let rounds = |r: u8| fixtures(&w, cup).filter(move |f| f.round == r);
        let counts: Vec<usize> = (1..=8).map(|r| rounds(r).count()).collect();
        assert_eq!(counts, [13, 28, 16, 8, 4, 4, 1, 0]);
        let supercup = editions(&w, season, CompetitionKind::Supercup, 0)[0];
        let four: BTreeSet<TeamId> = w.teams_in_edition(supercup).collect();
        assert_eq!(four.len(), 4);
        let in_round = |t: TeamId, r: u8| rounds(r).any(|f| [f.home, f.away].contains(&t));
        for &t in &four {
            assert!(!in_round(t, 1) && !in_round(t, 2) && in_round(t, 3));
        }
        // until the last sixteen, nobody has an opponent bigger than that of a bigger club
        let size = |t: TeamId| if four.contains(&t) { 0 } else { now[&t].0 };
        for r in 1..=4 {
            let pairs: Vec<(u8, u8)> = rounds(r)
                .map(|f| (size(f.home), size(f.away)))
                .map(|(a, b)| (a.min(b), a.max(b)))
                .collect();
            let fair = |a: &(u8, u8), b: &(u8, u8)| a.0 <= b.1 && (a.0 >= b.0 || a.1 >= b.1);
            let all = pairs.iter().all(|a| pairs.iter().all(|b| fair(a, b)));
            assert!(all, "{pairs:?}");
        }
        for f in rounds(1).chain(rounds(2)).chain(rounds(3)) {
            assert!(now[&f.home].0 >= now[&f.away].0);
        }
    }
    assert!(stopped > 0 && joined > 0 && apart > 0, "{stopped} {joined}");
    for (team, n) in rests(&w) {
        assert!(n >= 3, "{} : {n} jours", name_of(&w, team));
    }
}

fn name_of(w: &World, team: TeamId) -> &str {
    w.names
        .get(w.clubs[w.teams[team.index()].club().index()].name)
}

/// The shortest rest of each team of the nation.
fn rests(w: &World) -> BTreeMap<TeamId, i32> {
    let mut days: BTreeMap<TeamId, Vec<i32>> = BTreeMap::new();
    for f in &w.fixtures {
        for team in [f.home, f.away] {
            if w.nation_of_team(team) == HOME && w.teams[team.index()].nation().is_none() {
                days.entry(team).or_default().push(f.date.days());
            }
        }
    }
    (days.into_iter())
        .map(|(team, mut days)| {
            days.sort_unstable();
            let least = days.windows(2).map(|p| p[1] - p[0]).min().unwrap();
            (team, least)
        })
        .collect()
}

#[test]
fn a_nation_its_reserve_teams_would_upset_is_refused() {
    let rules = rules_with(PROFILE);
    let (at, calendar) = places(&rules);
    let feasible =
        |sizes| check_feasibility(&rules, at, calendar, sizes, 2026, FEASIBILITY_SEASONS);
    assert_eq!(feasible(&SIZES), Ok(()));
    let e = feasible(&[20, 22, 41]).unwrap_err();
    assert!(e.contains("2 groupes"), "{e}");

    assert_eq!(check_reserves(&rules, at, &SIZES, 9), Ok(()));
    // too few clubs left for the 56 places of the second round
    let e = check_reserves(&rules, at, &[20, 22, 20], 9).unwrap_err();
    assert!(e.contains("coupe"), "{e}");
    // the places of a division are for the other clubs
    let e = check_reserves(&rules, at, &[20, 12, 60], 9).unwrap_err();
    assert!(e.contains("division 2"), "{e}");
    let profile = PROFILE.replace("full = { round = 3, clubs = 32 }, supercup_round = 3, ", "");
    let e = check_reserves(&rules_with(&profile), at, &SIZES, 9).unwrap_err();
    assert!(e.contains("full"), "{e}");
}
