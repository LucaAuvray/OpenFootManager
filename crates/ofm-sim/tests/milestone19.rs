//! Exit criterion of milestone 19: a nation whose clubs level on points play again before any tie-breaker, with a play-off
//! to go up and another to stay up, a last division in three groups with a cup of its own, and a national cup whose
//! bracket is known from the start.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{
    FEASIBILITY_SEASONS, Simulation, check_feasibility, check_reserves, league_ranking,
    new_game_with, tie_winner,
};
use ofm_world::content::{ClubContent, Content, DivisionContent, NationContent};
use ofm_world::{
    Competition, CompetitionKind, EditionId, Fixture, FixtureId, GenParams, NationId, Outcome,
    Reason, SeasonId, TeamId, World, WorldSize, to_bytes,
};

const SIZES: [u32; 3] = [20, 20, 60];
const HOME: NationId = NationId(0);
const CALENDAR: &str = include_str!("four-doors/calendar.toml");
const PROFILE: &str = include_str!("four-doors/profile.toml");

fn rules() -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let layer = vec![
        ("calendars/four-doors.toml".to_owned(), CALENDAR.to_owned()),
        ("nations/four-doors.toml".to_owned(), PROFILE.to_owned()),
    ];
    RuleSet::load_layers(&data, &[layer]).unwrap()
}

/// The places of its profile and of its calendar.
fn places(rules: &RuleSet) -> (usize, usize) {
    let profile = rules.profiles.iter().position(|p| p.name == "four-doors");
    let calendar = rules.calendars.iter().position(|c| c.name == "four-doors");
    (profile.unwrap(), calendar.unwrap())
}

/// Two clubs of the first division share their ground, three have a reserve team in the last one, and four clubs have
/// their number in the first cup.
fn game(seed: u64) -> Simulation {
    let rules = rules();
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
    for i in 0..3 {
        divisions[0].given.push(ClubContent {
            city: Some("Port".into()),
            stadium: Some(if i < 2 { "Partage" } else { "Seul" }.into()),
            cup_rank: [None, Some(2), Some(44)][i],
            ..named(&format!("Une {i}"))
        });
        divisions[2].given.push(ClubContent {
            reserve_of: Some(format!("Une {i}")),
            group: Some(i as u8 + 1),
            ..named(&format!("Une {i} B"))
        });
    }
    for (name, rank) in [("Trois 0", 41), ("Trois 1", 1)] {
        divisions[2].given.push(ClubContent {
            cup_rank: Some(rank),
            ..named(name)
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
    new_game_with(
        &GenParams::preset(WorldSize::Standard),
        rules,
        &content,
        seed,
    )
    .unwrap()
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

fn club(w: &World, t: TeamId) -> &str {
    w.names.get(w.clubs[w.teams[t.index()].club().index()].name)
}

/// The legs of each tie of a round, in the order of the matches.
fn ties(w: &World, e: EditionId, round: u8) -> Vec<Vec<FixtureId>> {
    let mut ties: Vec<Vec<FixtureId>> = Vec::new();
    for &f in w.fixtures_of(e) {
        let fx = &w.fixtures[f.index()];
        if fx.round != round {
            continue;
        }
        let same = |legs: &&mut Vec<FixtureId>| w.fixtures[legs[0].index()].home == fx.away;
        match ties.iter_mut().find(same) {
            Some(legs) => legs.push(f),
            None => ties.push(vec![f]),
        }
    }
    ties
}

/// The one at home in the last leg, and the other.
fn sides(w: &World, legs: &[FixtureId]) -> (TeamId, TeamId) {
    let last = &w.fixtures[legs[legs.len() - 1].index()];
    (last.home, last.away)
}

/// The place, the points and the group of each team of a division.
fn table(w: &World, season: SeasonId, tier: u8) -> BTreeMap<TeamId, (u16, i16, usize)> {
    let mut all = BTreeMap::new();
    for (g, e) in (editions(w, season, CompetitionKind::League, tier).into_iter()).enumerate() {
        for (position, row) in (1..).zip(&league_ranking(w, e).rows) {
            all.insert(TeamId(row.team), (position, row.points, g));
        }
    }
    all
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

/// The fewest days between two matches of each team.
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
            let least = days.windows(2).map(|p| p[1] - p[0]).min();
            (team, least.unwrap_or(99))
        })
        .collect()
}

fn played(w: &World, season: SeasonId) -> bool {
    !w.seasons[season.index()].synthetic && w.seasons[season.index()].closed
}

#[test]
fn seasons_run_through_every_door() {
    // the second time, started again from its world, as when loaded: between two rounds of each play-off, and while
    // deciders are played
    let run = |stops: &[Date]| {
        let mut sim = game(42).with_drawn_scores();
        for &day in stops {
            sim.advance_until(day);
            sim = Simulation::new(sim.into_world()).with_drawn_scores();
        }
        sim.advance_until(d(2036, 7, 2));
        sim.into_world()
    };
    let stops = [d(2026, 8, 1), d(2027, 5, 4), d(2027, 5, 23), d(2027, 6, 3)];
    let (w, again) = std::thread::scope(|s| {
        let other = s.spawn(|| run(&stops));
        (run(&[]), other.join().unwrap())
    });
    assert!(to_bytes(&w) == to_bytes(&again));
    // three days, or two as a last resort, when a club of a lower division plays in Europe
    for (team, days) in rests(&w) {
        assert!(days >= 2, "{} : {days} jours", club(&w, team));
    }
    let seasons: Vec<SeasonId> = w.seasons_of(HOME).to_vec();
    let over: Vec<SeasonId> = (seasons.iter().copied())
        .filter(|s| played(&w, *s))
        .collect();
    assert_eq!(over.len(), 10);
    let mut seen = BTreeMap::new();
    for &season in &over {
        going_up(&w, season, &mut seen);
        staying_up(&w, season, &mut seen);
        last_division(&w, season, &mut seen);
        cups(&w, season, &mut seen);
    }
    // what may not happen in a season has happened in ten
    for what in ["barrage", "barrage de maintien", "coupe de la division"] {
        assert!(seen.contains_key(what), "{what} : {seen:?}");
    }
    for season in seasons.iter().filter(|s| !w.seasons[s.index()].synthetic) {
        let sizes: [Vec<usize>; 3] = [1, 2, 3].map(|tier| {
            let leagues = editions(&w, *season, CompetitionKind::League, tier);
            leagues.iter().map(|e| w.entries_of(*e).len()).collect()
        });
        assert_eq!(sizes, [vec![20], vec![20], vec![20, 20, 20]]);
        // the two clubs of a ground never are at home in the same round
        let home = |name| {
            let league = editions(&w, *season, CompetitionKind::League, 1)
                .into_iter()
                .chain(editions(&w, *season, CompetitionKind::League, 2));
            let mut rounds = BTreeSet::new();
            for e in league {
                let own = fixtures(&w, e).filter(|f| club(&w, f.home) == name);
                rounds.extend(own.map(|f| (e, f.round)));
            }
            rounds
        };
        assert!(home("Une 0").is_disjoint(&home("Une 1")));
    }
}

/// From the second division to the first one.
fn going_up(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let table = table(w, season, 2);
    let at = |place| *table.iter().find(|(_, r)| r.0 == place).unwrap().0;
    let league = editions(w, season, CompetitionKind::League, 2)[0];
    let up: Vec<TeamId> = outcomes(w, league)
        .filter(|o| matches!(o.reason, Reason::Promoted { .. }))
        .map(|o| o.team)
        .collect();
    let playoff = editions(w, season, CompetitionKind::Playoff, 1)[0];
    let clear = table[&at(3)].1 - table[&at(4)].1;
    if clear >= 15 {
        assert_eq!((up.len(), w.entries_of(playoff).len()), (3, 0));
        assert!(up.contains(&at(3)));
        *seen.entry("barrage réglé").or_default() += 1;
        return;
    }
    *seen.entry("barrage").or_default() += 1;
    assert_eq!((up.len(), w.entries_of(playoff).len()), (2, 6));
    if table.keys().any(|t| w.parent_of(*t).is_some()) {
        return; // it may leave its seat to the next one
    }
    let place = |t: TeamId| table[&t].0;
    // the fifth against the eighth, and the winner against the fourth
    let first: Vec<(TeamId, TeamId)> = ties(w, playoff, 1).iter().map(|t| sides(w, t)).collect();
    let pairs: Vec<(u16, u16)> = first.iter().map(|t| (place(t.0), place(t.1))).collect();
    assert_eq!(pairs, [(5, 8), (6, 7)]);
    for legs in ties(w, playoff, 2) {
        let (better, worse) = sides(w, &legs);
        let from = first.iter().position(|t| [t.0, t.1].contains(&worse));
        assert_eq!((place(better), legs.len()), ([4, 3][from.unwrap()], 2));
        let last = w.fixtures[legs[1].index()].score.unwrap();
        assert!(last.extra.is_none() && last.penalties.is_none());
    }
    let last = &ties(w, playoff, 3)[0];
    let (better, worse) = sides(w, last);
    assert!(place(better) < place(worse));
    unless_level(w, last, table[&better].1 == table[&worse].1);
}

/// Penalties only between clubs that had as many points; or else the better ranked goes through.
fn unless_level(w: &World, legs: &[FixtureId], level: bool) {
    let goals = |t: TeamId| -> u32 {
        let all = legs.iter().map(|f| &w.fixtures[f.index()]);
        all.map(|f| {
            let s = f.score.unwrap();
            u32::from(if f.home == t { s.home } else { s.away })
        })
        .sum()
    };
    let (better, worse) = sides(w, legs);
    let last = w.fixtures[legs[legs.len() - 1].index()].score.unwrap();
    let tied = goals(better) == goals(worse);
    assert_eq!(last.penalties.is_some(), tied && level);
    if tied && !level {
        assert_eq!(tie_winner(w, legs), better);
    }
}

/// Between the second division and the third one.
fn staying_up(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let table = table(w, season, 2);
    let at = |place| *table.iter().find(|(_, r)| r.0 == place).unwrap().0;
    let league = editions(w, season, CompetitionKind::League, 2)[0];
    let down: BTreeSet<TeamId> = outcomes(w, league)
        .filter(|o| matches!(o.reason, Reason::Relegated { .. }))
        .map(|o| o.team)
        .collect();
    let playout = editions(w, season, CompetitionKind::Playout, 2)[0];
    assert!([18, 19, 20].iter().all(|p| down.contains(&at(*p))));
    if table[&at(16)].1 - table[&at(17)].1 >= 5 {
        assert!(down.len() == 4 && down.contains(&at(17)));
        assert!(w.entries_of(playout).is_empty());
        *seen.entry("barrage de maintien réglé").or_default() += 1;
        return;
    }
    *seen.entry("barrage de maintien").or_default() += 1;
    let legs = &ties(w, playout, 1)[0];
    assert_eq!((sides(w, legs), legs.len()), ((at(16), at(17)), 2));
    unless_level(w, legs, table[&at(16)].1 == table[&at(17)].1);
    let saved = tie_winner(w, legs);
    let next = w.seasons_of(HOME).iter().find(|s| **s > season).unwrap();
    let second = editions(w, *next, CompetitionKind::League, 2)[0];
    let there: BTreeSet<TeamId> = w.teams_in_edition(second).collect();
    // a reserve team whose club comes down leaves its place to one of those that were to go down
    let parent = |t: &TeamId| {
        let own = Some(w.teams[t.index()].club());
        w.clubs.iter().any(|c| c.parent == own)
    };
    let joined = there.iter().any(parent);
    for t in [at(16), at(17)] {
        assert!(
            there.contains(&t) == (t == saved) || joined,
            "{}",
            club(w, t)
        );
    }
}

/// The twenty-eight clubs of the three groups, for one place above.
fn last_division(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let table = table(w, season, 3);
    let playoff = editions(w, season, CompetitionKind::Playoff, 2)[0];
    assert_eq!(w.entries_of(playoff).len(), 28);
    let entered: BTreeMap<TeamId, u8> = (w.entries_of(playoff).iter())
        .map(|e| (w.entries[e.index()].team, w.entries[e.index()].round))
        .collect();
    let cup = editions(w, season, CompetitionKind::Cup, 1)[0];
    let finalist = |place| outcomes(w, cup).find(|o| o.position == place).unwrap().team;
    // above its place in the play-off, or too low in the table, the winner leaves it to the other finalist
    let holder = [finalist(1), finalist(2)]
        .into_iter()
        .find(|t| (4..=15).contains(&table[t].0) && !reserve_of_second(w, season, *t));
    if let Some(holder) = holder {
        assert_eq!(entered[&holder], 3, "{}", club(w, holder));
        *seen.entry("coupe de la division").or_default() += 1;
    }
    let count = |round| entered.values().filter(|r| **r == round).count();
    assert_eq!([1, 2, 3, 4].map(count), [18, 3, 4, 3]);
    let better = |a: TeamId, b: TeamId| {
        let key = |t: TeamId| (table[&t].0, -table[&t].1);
        key(a) <= key(b)
    };
    for round in 1..=6 {
        let ties = ties(w, playoff, round);
        assert_eq!(ties.len(), [9, 6, 5, 4, 2, 1][usize::from(round) - 1]);
        for legs in &ties {
            let (home, away) = sides(w, legs);
            assert_eq!(legs.len(), if round <= 2 { 1 } else { 2 });
            match round {
                1 | 2 => {
                    assert_eq!(
                        table[&home].2, table[&away].2,
                        "deux groupes au tour {round}"
                    );
                    assert!(better(home, away));
                }
                // one that enters is seeded
                3 | 4 => assert!(entered[&away] < round),
                _ => {}
            }
            let last = w.fixtures[legs[legs.len() - 1].index()].score.unwrap();
            assert!(round > 4 || last.extra.is_none() && last.penalties.is_none());
        }
    }
}

/// Whether its club will play the second division, which closes it to the team.
fn reserve_of_second(w: &World, season: SeasonId, t: TeamId) -> bool {
    let Some(parent) = w.parent_of(t) else {
        return false;
    };
    let next = w.seasons_of(HOME).iter().find(|s| **s > season).unwrap();
    let top = editions(w, *next, CompetitionKind::League, 1)[0];
    !w.teams_in_edition(top)
        .any(|own| own == w.senior_team(parent))
}

fn cups(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let cup = editions(w, season, CompetitionKind::Cup, 0)[0];
    let number: BTreeMap<TeamId, u16> = (w.entries_of(cup).iter())
        .map(|e| (w.entries[e.index()].team, w.entries[e.index()].seed))
        .collect();
    let mut all: Vec<u16> = number.values().copied().collect();
    all.sort_unstable();
    assert_eq!(all, (1..=44).collect::<Vec<u16>>());
    assert!(number.keys().all(|t| w.parent_of(*t).is_none()));
    let division: BTreeMap<TeamId, u8> = (1..=3)
        .flat_map(|tier| {
            let leagues = editions(w, season, CompetitionKind::League, tier);
            let teams = leagues.into_iter().flat_map(|e| w.teams_in_edition(e));
            teams.map(move |t| (t, tier)).collect::<Vec<_>>()
        })
        .collect();
    // a reserve team of the second division leaves its place to one more club of the third one
    let reserves = division
        .iter()
        .filter(|(t, tier)| **tier < 3 && w.parent_of(**t).is_some());
    let reserves = reserves.count() as u16;
    let guests = number.keys().filter(|t| division[t] == 3).count() as u16;
    assert_eq!(guests, 4 + reserves);

    // who can meet whom is known from the start
    let pairs = |round| -> BTreeSet<(u16, u16)> {
        let ties = ties(w, cup, round);
        let of = |legs: &Vec<FixtureId>| sides(w, legs);
        ties.iter()
            .map(of)
            .map(|(a, b)| (number[&a], number[&b]))
            .collect()
    };
    assert_eq!(pairs(1), [(40, 44), (37, 41), (38, 42), (39, 43)].into());
    let second = pairs(2);
    assert!(second.contains(&(24, 36)) && second.contains(&(9, 29)) && second.len() == 16);
    let fourth = pairs(4);
    assert_eq!(fourth.len(), 8);
    assert!(fourth.iter().all(|(a, b)| *a <= 8 && *b > 8), "{fourth:?}");
    let quarters = pairs(5);
    assert!(quarters.iter().all(|(a, b)| a < b));
    let legs: Vec<usize> = (6..=7).map(|r| ties(w, cup, r)[0].len()).collect();
    assert_eq!(legs, [2, 1]);

    // the numbers of a later season come from the one before
    let before = w.seasons_of(HOME).iter().rev().find(|s| **s < season);
    let before = *before.unwrap();
    if played(w, before) {
        let old = editions(w, before, CompetitionKind::Cup, 0)[0];
        let holder = outcomes(w, old).find(|o| o.position == 1).unwrap().team;
        assert_eq!(number.get(&holder), Some(&1));
        let places = table(w, before, 1);
        let mut stayed: Vec<(u16, u16)> = (places.iter())
            .filter(|(t, _)| **t != holder && division[t] == 1)
            .map(|(t, row)| (row.0, number[t]))
            .collect();
        stayed.sort_unstable();
        assert!(stayed.windows(2).all(|p| p[0].1 < p[1].1), "{stayed:?}");
        // whoever won the cup may have gone down since
        let mut guests = number.iter().filter(|(t, _)| division[t] == 3);
        assert!(
            guests.all(|(t, n)| *n > 40 - reserves || *t == holder),
            "{number:?}"
        );
    } else {
        let named = |name: &str| *number.iter().find(|(t, _)| club(w, **t) == name).unwrap().1;
        let given = ["Une 1", "Une 2", "Trois 0", "Trois 1"].map(named);
        assert_eq!(given, [2, 44, 41, 1]);
    }

    // the cup of the last division: everybody, those of the national cup a round later
    let own = editions(w, season, CompetitionKind::Cup, 1)[0];
    assert_eq!(w.entries_of(own).len(), 60);
    let mut late = BTreeSet::new();
    for e in w.entries_of(own).iter().map(|e| &w.entries[e.index()]) {
        assert_eq!(division[&e.team], 3);
        assert!(e.round == 1 || e.round == 2 && number.contains_key(&e.team));
        if e.round == 2 {
            late.insert(e.team);
        }
    }
    assert_eq!(late.len(), 4);
    let legs: Vec<usize> = (1..=6).map(|r| ties(w, own, r)[0].len()).collect();
    assert_eq!(legs, [1, 1, 1, 1, 2, 2]);
    assert!(ties(w, own, 2).iter().all(|t| {
        let (home, away) = sides(w, t);
        late.contains(&home) || !late.contains(&away)
    }));

    // champion against cup winner, or against the other finalist
    let supercup = editions(w, season, CompetitionKind::Supercup, 0)[0];
    if played(w, before) {
        let winners = |kind, tier| {
            let e = editions(w, before, kind, tier)[0];
            let mut best: Vec<(u16, TeamId)> = (outcomes(w, e))
                .filter(|o| o.position > 0)
                .map(|o| (o.position, o.team))
                .collect();
            best.sort_unstable();
            (best[0].1, best[1].1)
        };
        let (champion, _) = winners(CompetitionKind::League, 1);
        let (winner, finalist) = winners(CompetitionKind::Cup, 0);
        let other = if champion == winner { finalist } else { winner };
        let teams: BTreeSet<TeamId> = w.teams_in_edition(supercup).collect();
        assert_eq!(teams, [champion, other].into());
        *seen.entry("supercoupe").or_default() += 1;
    }
}

#[test]
fn clubs_level_on_points_play_again_before_any_tie_breaker() {
    let mut title = 0;
    let mut saved = 0;
    for seed in 0..12 {
        let mut sim = game(seed).with_drawn_scores();
        sim.advance_until(d(2028, 7, 2));
        let w = sim.into_world();
        for &season in w.seasons_of(HOME) {
            if !played(&w, season) {
                continue;
            }
            let league = editions(&w, season, CompetitionKind::League, 1)[0];
            let rows = league_ranking(&w, league).rows;
            let decider = editions(&w, season, CompetitionKind::Decider, 0);
            let all: Vec<Vec<FixtureId>> = (decider.iter()).flat_map(|d| ties(&w, *d, 1)).collect();
            let mut expected = 0;
            for (line, legs) in [(1, 1), (17, 2)] {
                let (above, below) = (&rows[line - 1], &rows[line]);
                let pair = [TeamId(above.team), TeamId(below.team)];
                let own = all.iter().find(|t| {
                    let (a, b) = sides(&w, t);
                    pair.contains(&a) && pair.contains(&b)
                });
                assert_eq!(own.is_some(), above.points == below.points, "graine {seed}");
                let Some(own) = own else { continue };
                expected += 1;
                *(if line == 1 { &mut title } else { &mut saved }) += 1;
                assert_eq!(own.len(), legs);
                assert_eq!(tie_winner(&w, own), pair[0]);
                // each at home once, or the better ranked
                let venue = |f: &FixtureId| {
                    let f = &w.fixtures[f.index()];
                    f.venue == w.home_stadium(f.home)
                };
                assert!(own.iter().all(venue));
                let fate = |t| outcomes(&w, league).find(|o| o.team == t).unwrap();
                assert_eq!(fate(pair[0]).position as usize, line);
                if line == 17 {
                    assert_eq!(fate(pair[0]).reason, Reason::Stay);
                    assert!(matches!(fate(pair[1]).reason, Reason::Relegated { .. }));
                }
            }
            assert_eq!(all.len(), expected, "un match d'appui de trop");
        }
    }
    assert!(
        title > 0 && saved > 0,
        "{title} pour le titre, {saved} pour le maintien"
    );
}

#[test]
fn such_a_nation_is_feasible_every_year() {
    let rules = rules();
    let (profile, calendar) = places(&rules);
    check_feasibility(&rules, profile, calendar, &SIZES, 2026, FEASIBILITY_SEASONS).unwrap();
    check_reserves(&rules, profile, &SIZES, 6).unwrap();
    let wrong = |change: fn(&mut RuleSet, usize, usize), sizes: &[u32]| {
        let mut rules = rules.clone();
        change(&mut rules, profile, calendar);
        check_feasibility(&rules, profile, calendar, sizes, 2026, 1).unwrap_err()
    };
    let e = wrong(|_, _, _| {}, &[20, 20]);
    assert!(e.contains("44"), "{e}"); // nobody for the last four places of the cup
    let e = wrong(|_, _, _| {}, &[24, 24, 60]);
    assert!(e.contains("44"), "{e}");
    let e = wrong(
        |r, _, c| r.calendars[c].lower[0].playout_dates.truncate(1),
        &SIZES,
    );
    assert!(e.contains("barrage de maintien"), "{e}");
    let late = |r: &mut RuleSet, _, c: usize| {
        let last = r.calendars[c].league_cup_dates.last_mut().unwrap();
        (last.month, last.day) = (5, 20);
    };
    let e = wrong(late, &SIZES);
    assert!(e.contains("coupe de la ligue"), "{e}");
}
