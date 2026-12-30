//! Exit criterion of milestone 12 (SPEC §22): four years of matches between nations, without anyone's help.
#![cfg(not(debug_assertions))]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::{NationsFormat, Position, RuleSet, Stage};
use ofm_sim::{Simulation, nations_rules, nations_winner, new_game};
use ofm_world::{
    EditionId, FixtureId, GenParams, NationId, PersonId, TeamId, World, WorldSize, generate,
};

/// A standard world, whose eight nations are close to each other, and forty nations of twenty-four clubs, whose
/// first ones are far above the last.
fn worlds() -> [(u64, GenParams); 2] {
    let many = GenParams {
        nations: 40,
        clubs: 960,
        persons: 960 * generate::PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Demo)
    };
    [(1, GenParams::preset(WorldSize::Standard)), (2, many)]
}

fn day(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

fn new(size: GenParams, seed: u64) -> Simulation {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    let rules = RuleSet::load_dir(Path::new(data)).expect("repository rules load");
    new_game(&size, rules, seed).unwrap()
}

#[derive(Default)]
struct Tally {
    nations: usize,
    /// Matches of a nation in a year.
    by_year: BTreeMap<(TeamId, i32), usize>,
    matches: usize,
    goals: usize,
    /// The first quarter of the nations against the others: won, drawn, lost.
    strong: [usize; 3],
    gatherings: usize,
    finals: usize,
    /// Players on a sheet, at least.
    shortest: usize,
    /// Injured in a match with their nation.
    injured: usize,
    /// Minutes with a nation of those who were called up.
    played: BTreeMap<PersonId, usize>,
}

fn is_between_nations(w: &World, f: FixtureId) -> bool {
    let season = w.editions[w.fixtures[f.index()].edition.index()].season;
    w.seasons[season.index()].international
}

/// On the first morning of a window or of a tournament: the lists, by nation.
fn check_lists(w: &World, today: Date, t: &mut Tally) {
    let mut lists: BTreeMap<TeamId, Vec<PersonId>> = BTreeMap::new();
    for c in w.call_ups.iter().filter(|c| c.from == today) {
        lists.entry(c.team).or_default().push(c.person);
    }
    for (team, players) in lists {
        t.gatherings += 1;
        assert_eq!(players.len(), 26, "{team:?} le {today}");
        let of = |p: &PersonId| &w.persons[p.index()];
        let keepers = players
            .iter()
            .filter(|p| of(p).best_position() == Position::Goalkeeper);
        assert_eq!(keepers.count(), 3);
        assert!(
            players
                .iter()
                .all(|p| Some(of(p).nation) == w.teams[team.index()].nation())
        );
    }
}

/// The matches of a day: nobody plays for his club while he is with his nation.
fn check_sheets(w: &World, on: Date, t: &mut Tally) {
    let mut seen = BTreeSet::new();
    let of_day = |s: &&ofm_world::MatchSheet| w.fixtures[s.fixture.index()].date == on;
    for s in w.sheets.iter().rev().take_while(of_day) {
        let f = &w.fixtures[s.fixture.index()];
        let between = is_between_nations(w, s.fixture);
        if between && f.round == Stage::Final.round() {
            // whoever has no match left went home
            for c in w.call_ups.iter().filter(|c| c.from <= on && on <= c.until) {
                let mut own = w.fixtures_of_team(c.team).iter();
                let left = |f: &FixtureId| (on..=c.until).contains(&w.fixtures[f.index()].date);
                assert!(own.any(left), "{:?} le {on}", c.team);
            }
            t.finals += 1;
        }
        for (team, side) in [f.home, f.away].into_iter().zip(&s.teams) {
            if between {
                t.shortest = t.shortest.min(side.players().len());
                assert!(side.count > 0, "{team:?} n'a personne le {on} : {f:?}");
                let first = &w.persons[side.players()[0].index()];
                assert_eq!(first.best_position(), Position::Goalkeeper);
            }
            for p in side.players() {
                assert!(seen.insert(*p), "{p:?} joue deux fois le {on}");
                assert_eq!(
                    w.away_with(*p, on),
                    between.then_some(team),
                    "{p:?} le {on}"
                );
                if between && w.persons[p.index()].fit_from > on.add_days(1) {
                    t.injured += 1;
                }
            }
        }
    }
}

/// Every match between nations that was played: when, and what came of it.
fn check_matches(w: &World, t: &mut Tally) {
    let first = w.nations.len() / 4;
    let strong =
        |team: TeamId| usize::from(w.nations[w.nation_of_team(team).index()].strength) <= first;
    let editions = w
        .international_seasons()
        .iter()
        .flat_map(|s| w.editions_of_season(*s));
    for f in editions
        .flat_map(|e| w.fixtures_of(*e))
        .map(|f| &w.fixtures[f.index()])
    {
        let Some(score) = &f.score else { continue };
        let year = f.date.ymd().0;
        let finals = nations_rules(w, f.edition)
            .is_some_and(|c| Stage::from_round(f.round).is_some_and(|s| c.in_finals(s)));
        let mut windows = w
            .rules
            .defaults
            .international_windows
            .iter()
            .map(|i| i.resolve(year));
        let inside = windows.any(|(from, until)| (from..=until).contains(&f.date));
        assert!(inside || finals, "{} hors fenêtre", f.date);
        for team in [f.home, f.away] {
            *t.by_year.entry((team, year)).or_default() += 1;
        }
        t.matches += 1;
        t.goals += usize::from(score.home + score.away);
        let (home, away) = (strong(f.home), strong(f.away));
        if home != away {
            let gap = i32::from(score.home) - i32::from(score.away);
            let gap = if home { gap } else { -gap };
            t.strong[(1 - gap.signum()) as usize] += 1;
        }
    }
}

fn run(seed: u64, size: GenParams) -> Tally {
    let mut sim = new(size, seed);
    let mut t = Tally {
        nations: sim.world().nations.len(),
        shortest: usize::MAX,
        ..Tally::default()
    };
    while sim.world().meta.today < day(2030, 7, 20) {
        let today = sim.world().meta.today;
        sim.advance_day();
        let w = sim.world();
        check_lists(w, today, &mut t);
        check_sheets(w, today, &mut t);
    }
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    check_matches(w, &mut t);
    for p in (0..w.persons.len()).map(PersonId::from_index) {
        let caps = w.caps_of(p).0;
        if caps > 0 {
            t.played.insert(p, caps.into());
        }
    }

    // the league by divisions twice, the championship of the continent and that of the world
    let editions = w
        .international_seasons()
        .iter()
        .flat_map(|s| w.editions_of_season(*s));
    let held: Vec<EditionId> = editions
        .copied()
        .filter(|e| nations_rules(w, *e).is_some())
        .collect();
    assert_eq!(held.len(), 4);
    let winners: Vec<NationId> = held
        .iter()
        .map(|e| nations_winner(w, *e).expect("over"))
        .collect();
    let tournaments = held
        .iter()
        .filter(|e| nations_rules(w, **e).is_some_and(|c| c.format == NationsFormat::Qualified));
    assert_eq!(tournaments.count(), 2);
    println!(
        "graine {seed} : vainqueurs {:?}",
        winners
            .iter()
            .map(|n| w.nations[n.index()].strength)
            .collect::<Vec<_>>()
    );
    t
}

#[test]
fn four_years_between_nations() {
    let runs = worlds().map(|(seed, size)| thread::spawn(move || run(seed, size)));
    for handle in runs {
        let t = handle.join().expect("four years");
        let nations = t.nations;
        let full = || {
            t.by_year
                .iter()
                .filter(|((_, y), _)| (2027..2030).contains(y))
        };
        assert_eq!(full().count(), 3 * nations);
        let (least, most) = (
            full().map(|(_, n)| *n).min().unwrap(),
            full().map(|(_, n)| *n).max().unwrap(),
        );
        let goals = t.goals as f64 / t.matches as f64;
        let [won, drawn, lost] = t.strong;
        let caps = t.played.values().max().unwrap();
        println!(
            "{nations} nations : {} matchs, {goals:.2} buts par match, de {least} à {most} par nation et par an ; \
             le premier quart contre les autres : {won} gagnés, {drawn} nuls, {lost} perdus ; {} listes, {} joueurs au moins sur une feuille ; {} blessés ; \
             {} internationaux, {caps} sélections au plus",
            t.matches,
            t.gatherings,
            t.shortest,
            t.injured,
            t.played.len()
        );
        assert!(least >= 8 && most <= 17, "{least} à {most}");
        assert!((2.0..=3.4).contains(&goals), "{goals}");
        assert!(t.shortest >= 18, "{}", t.shortest);
        assert_eq!(t.finals, 4);
        // eight nations at the top of the world are a tenth of a level apart
        assert!(nations < 40 || won > lost * 2, "{won} {lost}");
        assert!((40..=160).contains(caps), "{caps}");
        let per_match = t.injured as f64 / t.matches as f64;
        assert!((0.5..=1.3).contains(&per_match), "{per_match}");
    }
}

/// The same seed gives the same world, whatever is played side by side.
#[test]
fn the_same_seed_calls_up_the_same_players() {
    let year = || {
        let size = GenParams {
            nations: 8,
            clubs: 96,
            persons: 96 * generate::PERSONS_PER_CLUB,
            ..GenParams::preset(WorldSize::Demo)
        };
        let mut sim = new(size, 5);
        sim.advance_until(day(2027, 7, 5));
        sim.into_world()
    };
    let (a, b) = thread::scope(|s| {
        let other = s.spawn(year);
        (year(), other.join().unwrap())
    });
    assert_eq!(
        a.international_seasons().len(),
        b.international_seasons().len()
    );
    assert!(a == b, "deux mondes différents");
}
