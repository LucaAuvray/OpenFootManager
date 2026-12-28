//! Milestone 1b exit criterion: on a world of 40 nations, three continental seasons run without
//! intervention. Then the calibration of the nations' level and the reload in mid-season.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_core::{Date, Weekday};
use ofm_rules::{RuleSet, Stage};
use ofm_sim::{
    Simulation, league_phase_ranking, nation_coefficient, nation_ranking, nation_season_value,
    national_continental_weeks, new_game,
};
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{
    CompetitionKind, EditionId, GenParams, NationId, Reason, SeasonId, TeamId, World, WorldSize,
    from_bytes, to_bytes,
};

fn rules() -> RuleSet {
    RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .expect("shipped rules load")
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

/// Forty nations with the smallest elites that fill the three competitions.
fn forty(seed: u64) -> Simulation {
    let clubs = 960;
    let params = GenParams {
        nations: 40,
        clubs,
        persons: clubs * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Full)
    };
    new_game(&params, rules(), seed).unwrap()
}

fn standard() -> Simulation {
    new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap()
}

fn kind(w: &World, e: EditionId) -> CompetitionKind {
    w.competitions[w.editions[e.index()].competition.index()].kind
}

/// The continental season starting in `year`, and its competitions by tier.
fn season_of(w: &World, year: i32) -> (SeasonId, Vec<EditionId>) {
    let season = *(w.continental_seasons().iter())
        .find(|s| w.seasons[s.index()].start.ymd().0 == year)
        .unwrap();
    let editions = w.editions_of_season(season).iter().copied();
    let ranked = editions.filter(|&e| kind(w, e) == CompetitionKind::Continental);
    (season, ranked.collect())
}

fn winner(w: &World, e: EditionId) -> TeamId {
    let mut outcomes = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
    let won = outcomes.find(|o| matches!(o.reason, Reason::Won { .. }));
    won.expect("a finished competition has a winner").team
}

/// No team plays twice in less than three days, all competitions together.
fn assert_rested(w: &World) {
    let mut days: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
    for f in &w.fixtures {
        days.entry(f.home).or_default().push(f.date);
        days.entry(f.away).or_default().push(f.date);
    }
    for (team, days) in &mut days {
        days.sort_unstable();
        let close = days.windows(2).find(|p| p[1].days() - p[0].days() < 3);
        assert_eq!(close, None, "{team:?}");
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "critère mesuré en --release")]
fn three_continental_seasons_run_without_intervention() {
    let run = || {
        let mut sim = forty(42);
        sim.advance_until(d(2029, 7, 1));
        sim.into_world()
    };
    let (w, again) = std::thread::scope(|s| {
        let other = s.spawn(run);
        (run(), other.join().unwrap())
    });
    assert_eq!(
        crc32fast::hash(&to_bytes(&w)),
        crc32fast::hash(&to_bytes(&again))
    );
    let w = &w;
    for year in 2026..2029 {
        let (season, editions) = season_of(w, year);
        assert!(w.seasons[season.index()].closed);
        assert_eq!(editions.len(), 3);
        // The access list read the ranking of two seasons before.
        let ranking = nation_ranking(w, year - 2);
        for e in editions {
            assert_eq!(league_phase_ranking(w, e).rows.len(), 36);
            let teams: BTreeSet<TeamId> = w.teams_in_edition(e).collect();
            assert_eq!(teams.len(), w.entries_of(e).len());
            assert_eq!(teams.len(), w.outcomes_of(e).len());
            for &entry in w.entries_of(e) {
                let q = w.qualification_of(entry).expect("une raison par engagé");
                let nation = w.nation_of_team(w.entries[entry.index()].team);
                assert_eq!(ranking[usize::from(q.nation_rank) - 1], nation);
            }
            winner(w, e);
        }
    }
    assert_rested(w);
    assert_eq!(w.validate(), Ok(()));
}

/// Twenty seasons of standard worlds: the calendar always has room for every match. Seeds 2, 76
/// and 117 once had none left for a league match in autumn, on the calendar year.
#[test]
#[cfg_attr(debug_assertions, ignore = "mesuré en --release")]
fn long_games_always_find_a_day_for_every_match() {
    let seeds: Vec<u64> = [2, 76, 117].into_iter().chain(200..221).collect();
    for chunk in seeds.chunks(8) {
        std::thread::scope(|s| {
            for &seed in chunk {
                s.spawn(move || {
                    let params = GenParams::preset(WorldSize::Standard);
                    let sim = new_game(&params, rules(), seed).unwrap();
                    let mut sim = sim.with_drawn_scores();
                    sim.advance_until(d(2046, 12, 31));
                    assert_rested(sim.world());
                });
            }
        });
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "calibrage mesuré en --release")]
fn nation_levels_are_calibrated() {
    const SEEDS: [u64; 2] = [42, 1_234];
    const YEARS: std::ops::Range<i32> = 2026..2034;
    const LAST: i32 = YEARS.end - 1;
    let worlds: Vec<World> = std::thread::scope(|s| {
        let runs = SEEDS.map(|seed| {
            s.spawn(move || {
                let mut sim = forty(seed);
                sim.advance_until(d(YEARS.end, 7, 1));
                sim.into_world()
            })
        });
        runs.map(|r| r.join().unwrap()).into()
    });
    let (mut titles, mut kept) = (0, 0);
    let mut by_strength = vec![[0u64; 2]; 40]; // season values: invented, then the last five
    for w in &worlds {
        let strength = |n: NationId| w.nations[n.index()].strength;
        titles += YEARS
            .map(|year| winner(w, season_of(w, year).1[0]))
            .filter(|&t| strength(w.nation_of_team(t)) <= 5)
            .count();
        let last = nation_ranking(w, LAST);
        kept += last[..10].iter().filter(|&&n| strength(n) <= 10).count();
        for n in (0..40).map(NationId) {
            let row = &mut by_strength[usize::from(strength(n)) - 1];
            row[0] += (2021..=2025)
                .map(|y| u64::from(nation_season_value(w, n, y)))
                .sum::<u64>();
            row[1] += (LAST - 4..=LAST)
                .map(|y| u64::from(nation_season_value(w, n, y)))
                .sum::<u64>();
        }
    }
    let seeds = SEEDS.len();
    for (rank, [invented, played]) in by_strength.iter().enumerate() {
        let mean = |total: &u64| total / (5 * seeds as u64);
        eprintln!(
            "force {:>2} : inventé {:>6}, joué {:>6}",
            rank + 1,
            mean(invented),
            mean(played)
        );
    }
    let ratios: Vec<u32> = (worlds.iter())
        .map(|w| {
            let ranking = nation_ranking(w, LAST);
            let of = |place: usize| nation_coefficient(w, ranking[place - 1], LAST);
            of(1) * 100 / of(20)
        })
        .collect();
    let ratio = ratios.iter().sum::<u32>() / seeds as u32;
    eprintln!(
        "C1 gagnées par les cinq nations les plus fortes : {titles} sur {} ; dix plus fortes dans \
         le top 10 : {kept} sur {} ; 1re nation sur 20e : {ratios:?} centièmes",
        YEARS.len() * seeds,
        10 * seeds
    );
    assert!(
        titles * 10 >= YEARS.len() * seeds * 6,
        "titres des plus fortes"
    );
    assert!((300..=600).contains(&ratio), "rapport 1re sur 20e");
    assert!(kept >= 7 * seeds, "classement renversé");
}

#[test]
fn demo_world_has_no_continental_play() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 42).unwrap();
    sim.advance_seasons(1);
    let w = sim.world();
    let played = (w.fixtures.iter()).filter(|f| kind(w, f.edition).is_continental());
    assert_eq!(played.count(), 0);
}

#[test]
fn standard_season_runs_with_two_smaller_competitions() {
    let mut sim = standard();
    sim.advance_seasons(1);
    let w = sim.world();
    let (_, editions) = season_of(w, 2026);
    let sizes: Vec<u16> = (editions.iter())
        .map(|&e| w.continental_edition(e).unwrap().size)
        .collect();
    assert_eq!(sizes.len(), 2);
    assert!(sizes.iter().all(|s| (12..36).contains(s)), "{sizes:?}");
    editions.iter().for_each(|&e| {
        winner(w, e);
    });
    assert_rested(w);
}

#[test]
fn no_national_match_is_planned_on_a_continental_evening() {
    let mut sim = standard();
    sim.advance_seasons(1);
    let w = sim.world();
    let mut midweek = 0;
    for f in &w.fixtures {
        let season = &w.seasons[w.editions[f.edition.index()].season.index()];
        let evening = matches!(f.date.weekday(), Weekday::Tue | Weekday::Wed | Weekday::Thu);
        if season.nation.is_none() || !evening {
            continue;
        }
        midweek += 1;
        let weeks = national_continental_weeks(&w.rules, season.start, season.end);
        let taken = weeks.iter().any(|&(a, b)| (a..=b).contains(&f.date));
        assert!(!taken, "{} : {f:?}", f.date);
    }
    assert!(midweek > 0);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "mesuré en --release")]
fn a_reload_in_the_league_phase_changes_nothing() {
    let mut sim = standard();
    sim.advance_until(d(2026, 12, 1));
    let bytes = to_bytes(sim.world());
    let mut loaded = Simulation::new(from_bytes(&bytes).unwrap());
    sim.advance_until(d(2027, 7, 1));
    loaded.advance_until(d(2027, 7, 1));
    assert!(sim.world() == loaded.world());
    // The rounds after the league phase were played.
    let (_, editions) = season_of(sim.world(), 2026);
    let last = (sim.world().fixtures_of(editions[0]).last()).unwrap();
    assert_eq!(
        sim.world().fixtures[last.index()].round,
        Stage::Final.round()
    );
}
