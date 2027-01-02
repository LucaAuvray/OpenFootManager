//! Exit criterion of milestone 20: a nation whose reserve teams are made of young players and never leave the last
//! division, with a cup drawn from two pots, a supercup on the ground of whoever challenges the champion, and a play-off
//! that opens on the ground of the better ranked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{
    FEASIBILITY_SEASONS, Simulation, check_feasibility, check_reserves, league_ranking,
    new_game_with,
};
use ofm_world::content::{ClubContent, Content, DivisionContent, NationContent};
use ofm_world::{
    Competition, CompetitionKind, ContractKind, EditionId, Fixture, GenParams, NationId, Reason,
    SeasonId, TeamId, World, WorldSize, from_bytes, to_bytes,
};

const SIZES: [u32; 3] = [18, 18, 20];
const HOME: NationId = NationId(0);
const CALENDAR: &str = include_str!("two-pots/calendar.toml");
const PROFILE: &str = include_str!("two-pots/profile.toml");
/// Clubs with a reserve team.
const PARENTS: [&str; 2] = ["Une 0", "Deux 0"];
/// Numbers a content gives for the first cup.
const NUMBERS: [(&str, u8); 4] = [("Une 1", 33), ("Une 2", 2), ("Deux 1", 1), ("Trois 0", 32)];

fn rules() -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let layer = vec![
        ("calendars/two-pots.toml".to_owned(), CALENDAR.to_owned()),
        ("nations/two-pots.toml".to_owned(), PROFILE.to_owned()),
    ];
    RuleSet::load_layers(&data, &[layer]).unwrap()
}

fn places(rules: &RuleSet) -> (usize, usize) {
    let profile = rules.profiles.iter().position(|p| p.name == "two-pots");
    let calendar = rules.calendars.iter().position(|c| c.name == "two-pots");
    (profile.unwrap(), calendar.unwrap())
}

fn game(seed: u64) -> Simulation {
    let rules = rules();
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
    for parent in PARENTS {
        divisions[2].given.push(ClubContent {
            reserve_of: Some(parent.into()),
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

fn edition(w: &World, season: SeasonId, kind: CompetitionKind, tier: u8) -> EditionId {
    let mut all = w.editions_of_season(season).iter().copied();
    all.find(|e| (competition(w, *e).kind, competition(w, *e).tier) == (kind, tier))
        .unwrap()
}

fn fixtures(w: &World, e: EditionId) -> impl Iterator<Item = &Fixture> {
    w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()])
}

fn club(w: &World, t: TeamId) -> &str {
    w.names.get(w.clubs[w.teams[t.index()].club().index()].name)
}

/// The teams of a division in the order of its table.
fn table(w: &World, season: SeasonId, tier: u8) -> Vec<TeamId> {
    let ranking = league_ranking(w, edition(w, season, CompetitionKind::League, tier));
    ranking.rows.iter().map(|r| TeamId(r.team)).collect()
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

/// The seasons it played, in order.
fn seasons(w: &World) -> Vec<SeasonId> {
    let all = w.seasons_of(HOME).iter().copied();
    all.filter(|s| !w.seasons[s.index()].synthetic).collect()
}

fn reserves(w: &World) -> Vec<TeamId> {
    let all = (0..w.teams.len() as u32).map(TeamId);
    all.filter(|t| {
        let team = &w.teams[t.index()];
        team.nation().is_none() && w.parent_of(*t).is_some() && w.senior_team(team.club()) == *t
    })
    .collect()
}

/// The players of a reserve team too old for it: born before the day that makes them 23 when the season starts.
fn older(w: &World, team: TeamId, on: Date) -> Vec<Date> {
    let (year, month, _) = on.ymd();
    let start = d(year - i32::from(month < 7), 7, 1);
    let own = (w.contracts_of_team(team).iter()).map(|c| &w.contracts[c.index()]);
    own.filter(|c| (c.start..=c.end).contains(&on) && w.persons[c.person.index()].is_player())
        // one lent elsewhere takes no place
        .filter(|c| c.kind == ContractKind::Loan || w.loan_of(c.person, on).is_none())
        .map(|c| w.persons[c.person.index()].birth)
        .filter(|b| b.age_on(start) > 22)
        .collect()
}

#[test]
fn its_rules_hold_in_a_standard_world() {
    let rules = rules();
    let (profile, calendar) = places(&rules);
    check_feasibility(&rules, profile, calendar, &SIZES, 2026, FEASIBILITY_SEASONS).unwrap();
    check_reserves(&rules, profile, &SIZES, 2).unwrap();
    let wrong = |change: fn(&mut RuleSet, usize, usize), sizes: &[u32]| {
        let mut rules = rules.clone();
        change(&mut rules, profile, calendar);
        check_feasibility(&rules, profile, calendar, sizes, 2026, 1).unwrap_err()
    };
    // the first division plays until the 23rd of May, and its third last club has a seat
    let early = |r: &mut RuleSet, _: usize, c: usize| {
        let lower = &mut r.calendars[c].lower[0];
        (lower.league_end.day, lower.decider_date.day) = (2, 5);
        (lower.playoff_dates[0].day, lower.playoff_dates[1].day) = (8, 26);
    };
    let e = wrong(early, &SIZES);
    assert!(e.contains("barrage entre les divisions 1 et 2"), "{e}");
    let e = wrong(|_, _, _| {}, &[100, 100, 100]);
    assert!(e.contains("255"), "{e}");
    let soon = |r: &mut RuleSet, _: usize, c: usize| {
        r.calendars[c].supercup.late_cup = Some(r.calendars[c].supercup.opening);
    };
    let e = wrong(soon, &SIZES);
    assert!(e.contains("supercup.late_cup"), "{e}");
    // nowhere to play
    let e = check_reserves(&rules, profile, &SIZES[..2], 2).unwrap_err();
    assert!(e.contains("reserves_from"), "{e}");
}

#[test]
fn ten_seasons_follow_its_rules() {
    let run = |stops: bool| {
        let mut sim = game(20);
        // as it came
        for team in reserves(sim.world()) {
            assert_eq!(older(sim.world(), team, d(2026, 7, 1)), []);
        }
        for year in 2026..2036 {
            for day in [d(year, 9, 3), d(year + 1, 2, 3)] {
                if !stops {
                    break;
                }
                sim.advance_until(day);
                let w = sim.world();
                let teams = reserves(w);
                assert_eq!(teams.len(), 2);
                for team in teams {
                    let old = older(w, team, day);
                    assert!(old.len() <= 3, "{} le {day} : {old:?}", club(w, team));
                    let squad = w.squad_at(team, day).count();
                    assert!(squad >= 18, "{} le {day} : {squad} joueurs", club(w, team));
                }
                // a game goes on from its file as it would have without it
                sim = Simulation::new(from_bytes(&to_bytes(w)).unwrap());
            }
        }
        sim.advance_until(d(2036, 7, 2));
        sim.into_world()
    };
    let (w, again) = std::thread::scope(|s| {
        let other = s.spawn(|| run(true));
        (run(false), other.join().unwrap())
    });
    assert!(to_bytes(&w) == to_bytes(&again));
    for (team, days) in rests(&w) {
        assert!(days >= 2, "{} : {days} jours", club(&w, team));
    }
    let all = seasons(&w);
    let mut seen = BTreeMap::new();
    for (i, &season) in all.iter().enumerate() {
        for (tier, size) in (1..).zip(SIZES) {
            let league = edition(&w, season, CompetitionKind::League, tier);
            assert_eq!(w.entries_of(league).len() as u32, size);
        }
        let last = edition(&w, season, CompetitionKind::League, 3);
        let there: Vec<TeamId> = w.teams_in_edition(last).collect();
        assert!(reserves(&w).iter().all(|t| there.contains(t)));
        let before = i.checked_sub(1).map(|i| all[i]);
        supercup(&w, season, before, &mut seen);
        if !w.seasons[season.index()].closed {
            continue;
        }
        cup(&w, season, before, &mut seen);
        moves(&w, season, &mut seen);
    }
    for what in ["barrage", "réserve en haut", "petit chez lui", "supercoupe"] {
        assert!(seen.contains_key(what), "{what} : {seen:?}");
    }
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

/// On the ground of the one that is not the champion, the day of the first round of the cup: both play this one later.
fn supercup(w: &World, season: SeasonId, before: Option<SeasonId>, seen: &mut BTreeMap<&str, u32>) {
    let edition = edition(w, season, CompetitionKind::Supercup, 0);
    for f in fixtures(w, edition) {
        assert_eq!(f.venue, w.home_stadium(f.home));
        let year = w.seasons[season.index()].start.ymd().0;
        assert!(
            (d(year, 8, 19)..=d(year, 8, 25)).contains(&f.date),
            "{}",
            f.date
        );
        let cup = self::edition(w, season, CompetitionKind::Cup, 0);
        for c in fixtures(w, cup).filter(|c| c.round == 1) {
            let late = [c.home, c.away]
                .iter()
                .any(|t| [f.home, f.away].contains(t));
            assert_eq!(c.date >= d(year, 8, 29), late, "{} et {}", c.date, f.date);
        }
        if let Some(before) = before {
            assert_eq!(f.away, table(w, before, 1)[0]);
            *seen.entry("supercoupe").or_default() += 1;
        }
    }
}

fn cup(w: &World, season: SeasonId, before: Option<SeasonId>, seen: &mut BTreeMap<&str, u32>) {
    let cup = edition(w, season, CompetitionKind::Cup, 0);
    let number: BTreeMap<TeamId, u16> = (w.entries_of(cup).iter())
        .map(|e| (w.entries[e.index()].team, w.entries[e.index()].seed))
        .collect();
    let mut all: Vec<u16> = number.values().copied().collect();
    all.sort_unstable();
    assert_eq!(all, (1..=54).collect::<Vec<u16>>());
    assert!(number.keys().all(|t| w.parent_of(*t).is_none()));
    if let Some(before) = before {
        // as they finished, reserve teams aside
        let order = (1..=3).flat_map(|tier| table(w, before, tier));
        let order = order.filter(|t| w.parent_of(*t).is_none());
        assert!(order.zip(1..).all(|(t, n)| number[&t] == n));
    } else {
        for (name, n) in NUMBERS {
            let own = number.iter().find(|(t, _)| club(w, **t) == name);
            assert_eq!(own.map(|o| *o.1), Some(n.into()), "{name}");
        }
    }
    let below: BTreeSet<TeamId> = (table(w, season, 3)).into_iter().collect();
    let rounds = [22, 16, 8, 4, 2, 1];
    for (round, matches) in (1..).zip(rounds) {
        let own: Vec<&Fixture> = fixtures(w, cup).filter(|f| f.round == round).collect();
        assert_eq!(own.len(), matches, "tour {round}");
        let sides = |f: &Fixture| [f.home, f.away].map(|t| below.contains(&t));
        match round {
            1 => assert!(
                own.iter()
                    .all(|f| number[&f.home] > 32 && number[&f.away] <= 32)
            ),
            2 => {
                let small = own.iter().flat_map(|f| sides(f)).filter(|b| *b).count();
                let across = own.iter().filter(|f| sides(f) == [true, false]).count();
                assert_eq!(across, small.min(32 - small));
            }
            _ => {}
        }
        if round > 1 && round < 6 {
            assert!(own.iter().all(|f| sides(f) != [false, true]));
            assert!(own.iter().all(|f| f.venue == w.home_stadium(f.home)));
            let small = own.iter().filter(|f| sides(f) == [true, false]).count();
            *seen.entry("petit chez lui").or_default() += small as u32;
        }
    }
}

/// The reserve teams leave the places that go up, and the seats of the play-off, to the next ones; who opens a play-off.
fn moves(w: &World, season: SeasonId, seen: &mut BTreeMap<&str, u32>) {
    let free = |tier| -> Vec<TeamId> {
        let all = table(w, season, tier).into_iter();
        all.filter(|t| w.parent_of(*t).is_none()).collect()
    };
    if free(3)[..3] != table(w, season, 3)[..3] {
        *seen.entry("réserve en haut").or_default() += 1;
    }
    for (tier, opens) in [(1, true), (2, false)] {
        let (upper, lower) = (table(w, season, tier), free(tier + 1));
        let league = edition(w, season, CompetitionKind::League, tier + 1);
        let up: BTreeSet<TeamId> = (w.outcomes_of(league).iter())
            .map(|o| &w.outcomes[o.index()])
            .filter(|o| matches!(o.reason, Reason::Promoted { .. }))
            .map(|o| o.team)
            .collect();
        assert_eq!(up, lower[..2].iter().copied().collect());
        let playoff = edition(w, season, CompetitionKind::Playoff, tier);
        let legs: Vec<(TeamId, TeamId)> = fixtures(w, playoff).map(|f| (f.home, f.away)).collect();
        let pair = (upper[upper.len() - 3], lower[2]);
        let back = (pair.1, pair.0);
        assert_eq!(legs, if opens { [pair, back] } else { [back, pair] });
        *seen.entry("barrage").or_default() += 1;
    }
}
