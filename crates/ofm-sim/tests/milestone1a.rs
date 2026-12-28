//! Milestone 1a exit criterion: a season runs without intervention (standard world, seed 42).
//! Then the performance budgets and the calibration of the score model.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use ofm_core::Date;
use ofm_rules::{Pyramid, RuleSet, blocked_ranges, pyramid_sizes};
use ofm_sim::{Simulation, league_ranking, new_game, team_strength};
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{
    CompetitionKind, EditionId, Fixture, GenParams, NationId, Outcome, Reason, SeasonId, TeamId,
    World, WorldSize, from_bytes, load, save, to_bytes,
};

// Empreinte du monde démo, graine 42, après une saison. Elle doit être identique sous Linux et
// Windows. Si un changement voulu du générateur, de la simulation, du format ou des données (les
// règles de `data/`, dont balance.toml, sont sauvegardées dans le monde) la modifie, la mettre à
// jour dans le même commit, comme `DEMO_FINGERPRINT` (ofm-world/tests/milestone0.rs).
const DEMO_SEASON_FINGERPRINT: u32 = 3_587_049_232;

const MB: u64 = 1024 * 1024;

fn rules() -> RuleSet {
    RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .expect("shipped rules load")
}

fn date(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

fn standard() -> Simulation {
    new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap()
}

/// The standard world, seed 42, once every nation has closed its first season.
fn first_season() -> Simulation {
    let mut sim = standard();
    sim.advance_seasons(1);
    sim
}

/// The first simulated season of each nation, by nation: the one before is invented.
fn first_seasons(w: &World) -> Vec<SeasonId> {
    (0..w.nations.len())
        .map(|n| {
            *(w.seasons_of(NationId::from_index(n)).iter())
                .find(|s| !w.seasons[s.index()].synthetic)
                .expect("a simulated season")
        })
        .collect()
}

fn kind(w: &World, e: EditionId) -> CompetitionKind {
    w.competitions[w.editions[e.index()].competition.index()].kind
}

fn editions_of(w: &World, season: SeasonId, k: CompetitionKind) -> Vec<EditionId> {
    (w.editions_of_season(season).iter().copied())
        .filter(|&e| kind(w, e) == k)
        .collect()
}

/// League editions of the season, top division first.
fn leagues(w: &World, season: SeasonId) -> Vec<EditionId> {
    let mut v = editions_of(w, season, CompetitionKind::League);
    v.sort_by_key(|e| w.competitions[w.editions[e.index()].competition.index()].tier);
    v
}

fn fixtures(w: &World, e: EditionId) -> impl Iterator<Item = &Fixture> {
    w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()])
}

fn outcomes(w: &World, e: EditionId) -> impl Iterator<Item = &Outcome> {
    w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()])
}

#[test]
fn every_team_plays_its_full_league_schedule() {
    let sim = first_season();
    let w = sim.world();
    for season in first_seasons(w) {
        let nation = w.season_nation(season);
        let legs =
            usize::from(w.rules.profiles[usize::from(w.nations[nation.index()].profile)].legs());
        let leagues = leagues(w, season);
        assert!(!leagues.is_empty(), "saison sans championnat");
        for e in leagues {
            let n = w.entries_of(e).len();
            let mut played: BTreeMap<TeamId, usize> =
                w.teams_in_edition(e).map(|t| (t, 0)).collect();
            for f in fixtures(w, e) {
                assert!(f.score.is_some(), "rencontre du {} non jouée", f.date);
                for team in [f.home, f.away] {
                    *played.get_mut(&team).expect("a team of the league") += 1;
                }
            }
            for (team, count) in played {
                assert_eq!(count, legs * (n - 1), "{team:?}, championnat de {n}");
            }
        }
    }
}

#[test]
fn every_knockout_has_one_winner() {
    let sim = first_season();
    let w = sim.world();
    let mut seen = [0usize; 5]; // editions by kind
    for season in first_seasons(w) {
        for &e in w.editions_of_season(season) {
            let k = kind(w, e);
            if k == CompetitionKind::League {
                continue;
            }
            seen[k as usize] += 1;
            assert_eq!(outcomes(w, e).count(), w.entries_of(e).len(), "{k:?}");
            if k == CompetitionKind::Decider {
                // one edition per season: each of its matches has its own winner
                for &f in w.fixtures_of(e) {
                    let won = Reason::Won { fixture: Some(f) };
                    assert_eq!(outcomes(w, e).filter(|o| o.reason == won).count(), 1);
                }
            } else {
                let won = outcomes(w, e).filter(|o| matches!(o.reason, Reason::Won { .. }));
                assert_eq!(won.count(), 1, "{k:?}");
            }
        }
    }
    for k in [
        CompetitionKind::Cup,
        CompetitionKind::Supercup,
        CompetitionKind::Playoff,
    ] {
        assert!(seen[k as usize] > 0, "{k:?}");
    }
    eprintln!(
        "coupes, supercoupes, barrages, matchs d'appui : {:?}",
        &seen[1..]
    );
}

#[test]
fn calendar_rules_hold() {
    let sim = first_season();
    let w = sim.world();
    let rest = i32::from(w.rules.defaults.min_rest_days);
    let mut by_team: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
    for f in &w.fixtures {
        by_team.entry(f.home).or_default().push(f.date);
        by_team.entry(f.away).or_default().push(f.date);
    }
    for (team, mut dates) in by_team {
        dates.sort_unstable();
        if let Some(p) = dates.windows(2).find(|p| p[1].days() - p[0].days() < rest) {
            panic!("{team:?} joue le {} puis le {}", p[0], p[1]);
        }
    }
    for f in &w.fixtures {
        let season = &w.seasons[w.editions[f.edition.index()].season.index()];
        let Some(nation) = season.nation else {
            continue; // on the dates of the confederation, checked by milestone1b
        };
        let calendar = w.nations[nation.index()].calendar;
        let model = &w.rules.calendars[usize::from(calendar)];
        let year = season.start.ymd().0;
        let blocked = blocked_ranges(model, &w.rules.defaults, year);
        assert!(
            !blocked.iter().any(|&(a, b)| a <= f.date && f.date <= b),
            "rencontre le {} pendant une période bloquée",
            f.date
        );
        if kind(w, f.edition) == CompetitionKind::League && f.score.is_some() {
            // the planned day: a match may move to rest a team
            let planned = f.moved_from.unwrap_or(f.date);
            let day = planned.weekday();
            let weekend = model.weekend.iter().any(|d| d.day == day);
            let holiday = model
                .holiday_rounds
                .iter()
                .any(|h| h.resolve(year) == planned);
            assert!(
                weekend || day == model.midweek || holiday,
                "journée de championnat le {} ({day:?}), modèle {}",
                f.date,
                model.name
            );
        }
    }
}

#[test]
fn first_season_was_already_running_for_calendar_year_nations() {
    let start = GenParams::preset(WorldSize::Standard).start;
    let sim = first_season();
    let w = sim.world();
    let mut calendar_year = 0;
    for season in first_seasons(w) {
        let nation = &w.nations[w.season_nation(season).index()];
        if w.rules.calendars[usize::from(nation.calendar)].name == "calendar-year" {
            calendar_year += 1;
            let first = (w.editions_of_season(season).iter())
                .flat_map(|&e| fixtures(w, e))
                .map(|f| f.date)
                .min()
                .expect("a season with fixtures");
            assert!(first < start, "première rencontre le {first}");
        }
        let supercup = editions_of(w, season, CompetitionKind::Supercup);
        assert_eq!(supercup.len(), 1);
        assert!(fixtures(w, supercup[0]).count() > 0);
        assert!(fixtures(w, supercup[0]).all(|f| f.score.is_some()));
    }
    assert!(calendar_year > 0, "aucune nation sur l'année civile");
}

#[test]
fn seasons_roll_over() {
    let sim = first_season();
    let w = sim.world();
    for season in first_seasons(w) {
        let nation = w.season_nation(season);
        let profile = usize::from(w.nations[nation.index()].profile);
        let next = *w.seasons_of(nation).last().unwrap();
        assert!(w.seasons[season.index()].closed);
        assert!(next != season && !w.seasons[next.index()].closed);
        let (before, after) = (leagues(w, season), leagues(w, next));
        assert!(!before.is_empty(), "saison sans championnat");
        let sizes = |v: &[EditionId]| v.iter().map(|&e| w.entries_of(e).len()).collect::<Vec<_>>();
        assert_eq!(sizes(&before), sizes(&after));
        assert!(after.iter().all(|&e| !w.fixtures_of(e).is_empty()));
        let playoffs = editions_of(w, season, CompetitionKind::Playoff);
        let in_playoff: BTreeSet<TeamId> = playoffs
            .iter()
            .flat_map(|&e| w.teams_in_edition(e))
            .collect();
        for (d, &e) in before.iter().enumerate() {
            let size = w.entries_of(e).len();
            // boundaries[b] sits between divisions b and b + 1 (0 = top)
            let up = d
                .checked_sub(1)
                .map_or(0, |b| w.rules.boundary(profile, b).up);
            let down = (d + 1 < before.len()).then(|| w.rules.boundary(profile, d).down);
            let down = down.unwrap_or(0);
            let ranking = league_ranking(w, e);
            assert_eq!(outcomes(w, e).count(), size);
            for o in outcomes(w, e) {
                let p = usize::from(o.position);
                let expected = if p <= usize::from(up) {
                    Reason::Promoted { places: up }
                } else if p + usize::from(down) > size {
                    Reason::Relegated { places: down }
                } else if in_playoff.contains(&o.team) {
                    Reason::PlayoffSpot
                } else {
                    Reason::Stay
                };
                assert_eq!(o.reason, expected, "division {}, position {p}", d + 1);
                assert_eq!(
                    ranking.rows[p - 1].team,
                    o.team.0,
                    "le classement de clôture"
                );
            }
            for (i, pair) in ranking.rows.windows(2).enumerate() {
                if pair[0].points == pair[1].points {
                    assert!(
                        ranking.splits.iter().any(|s| s.upper == i),
                        "division {}, égalité aux places {} et {} sans départage",
                        d + 1,
                        i + 1,
                        i + 2
                    );
                }
            }
        }
    }
}

#[test]
fn same_seed_same_world() {
    assert!(to_bytes(first_season().world()) == to_bytes(first_season().world()));
}

/// A supercup of four between its semi-finals and its final.
fn supercup_final_ahead(w: &World) -> bool {
    (0..w.editions.len()).map(EditionId::from_index).any(|e| {
        kind(w, e) == CompetitionKind::Supercup
            && fixtures(w, e).any(|f| f.score.is_some())
            && fixtures(w, e).any(|f| f.round == 2 && f.score.is_none())
    })
}

/// A cup under way with its next round still to draw.
fn cup_draw_ahead(w: &World) -> bool {
    (0..w.editions.len()).map(EditionId::from_index).any(|e| {
        kind(w, e) == CompetitionKind::Cup
            && w.outcomes_of(e).is_empty()
            && fixtures(w, e).count() > 0
            && fixtures(w, e).all(|f| f.score.is_some())
    })
}

/// A play-off with matches played and matches to play.
fn playoff_half_played(w: &World) -> bool {
    (0..w.editions.len()).map(EditionId::from_index).any(|e| {
        kind(w, e) == CompetitionKind::Playoff
            && fixtures(w, e).any(|f| f.score.is_some())
            && fixtures(w, e).any(|f| f.score.is_none())
    })
}

#[test]
fn reload_mid_season_continues_identically() {
    let end = date(2027, 7, 15);
    // each reload falls in a case the rebuilt agenda must get right
    let cases = [
        (date(2027, 1, 8), supercup_final_ahead as fn(&World) -> bool),
        (date(2027, 2, 10), cup_draw_ahead),
        (date(2027, 5, 21), playoff_half_played),
    ];
    let mut a = standard();
    for (on, holds) in cases {
        a.advance_until(on);
        assert!(
            holds(a.world()),
            "{on} : le cas visé n'arrive pas à cette date"
        );
        a = Simulation::new(from_bytes(&to_bytes(a.world())).unwrap());
    }
    a.advance_until(end);
    let mut b = standard();
    b.advance_until(end);
    assert!(to_bytes(a.world()) == to_bytes(b.world()));
    let w = a.world();
    for (n, first) in first_seasons(w).into_iter().enumerate() {
        let now = w.season_at(NationId::from_index(n), end).unwrap();
        assert!(
            now != first && w.seasons[first.index()].closed,
            "nation {n}"
        );
    }
}

#[test]
fn demo_season_is_identical_on_every_platform() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 42).unwrap();
    sim.advance_seasons(1);
    assert_eq!(
        crc32fast::hash(&to_bytes(sim.world())),
        DEMO_SEASON_FINGERPRINT
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn full_world_busiest_day_under_one_second() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Full), rules(), 42).unwrap();
    let mut closed = vec![false; sim.world().nations.len()];
    let (mut max, mut busiest, mut total, mut days) = (Duration::ZERO, None, Duration::ZERO, 0);
    // The first evening of the continental league phase is one of the days measured.
    let first_evening = Date::from_ymd(2026, 9, 8).unwrap();
    let mut evening = None;
    while closed.contains(&false) {
        let t = Instant::now();
        let report = sim.advance_day();
        let took = t.elapsed();
        if report.date == first_evening {
            evening = Some(took);
        }
        if took > max {
            (max, busiest) = (took, Some(report.date));
        }
        total += took;
        days += 1;
        for s in report.seasons_closed {
            closed[sim.world().season_nation(s).index()] = true;
        }
    }
    eprintln!(
        "monde complet : {days} jours en {total:?}, journée la plus chargée {max:?} le {}, \
         premier soir de phase de ligue {:?}",
        busiest.unwrap(),
        evening.unwrap()
    );
    let continental = (sim.world().fixtures.iter())
        .filter(|f| f.date == first_evening)
        .filter(|f| kind(sim.world(), f.edition) == CompetitionKind::Continental);
    assert!(continental.count() > 0);
    assert!(
        max < Duration::from_secs(1),
        "journée la plus chargée {max:?}"
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn three_division_season_under_two_minutes() {
    let mut r = rules();
    r.profiles.truncate(1);
    r.profiles[0].pyramid = Pyramid {
        top: 20,
        lower: 20,
        min: 10,
    };
    assert_eq!(pyramid_sizes(60, &r.profiles[0].pyramid), [20, 20, 20]);
    let params = GenParams {
        nations: 1,
        clubs: 60,
        persons: 60 * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Demo)
    };
    let mut sim = new_game(&params, r, 42).unwrap();
    let t = Instant::now();
    sim.advance_seasons(1);
    let took = t.elapsed();
    eprintln!("saison à trois divisions : {took:?}");
    assert!(took < Duration::from_secs(120), "saison {took:?}");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn standard_world_after_a_season_meets_save_budgets() {
    let world = first_season().into_world();
    let path = std::env::temp_dir().join(format!("ofm-m1a-{}.ofm", std::process::id()));
    let t = Instant::now();
    save(&world, &path).unwrap();
    let saved = t.elapsed();
    let file = std::fs::metadata(&path).unwrap().len();
    let t = Instant::now();
    let loaded = load(&path).unwrap();
    let loaded_in = t.elapsed();
    std::fs::remove_file(&path).unwrap();
    eprintln!(
        "monde standard après une saison : sauvegarde {saved:?}, chargement {loaded_in:?}, fichier {} Ko",
        file / 1024
    );
    assert!(saved < Duration::from_secs(2), "sauvegarde {saved:?}");
    assert!(file < 50 * MB, "fichier {} Mo", file / MB);
    assert!(
        loaded_in < Duration::from_secs(2),
        "chargement {loaded_in:?}"
    );
    assert!(loaded == world);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "calibrage mesuré en --release")]
fn calibration_targets_hold() {
    let mut sim = standard();
    sim.advance_seasons(4);
    let w = sim.world();
    let (mut matches, mut goals, mut home_wins, mut draws) = (0u32, 0u32, 0u32, 0u32);
    for f in &w.fixtures {
        let Some(s) = f
            .score
            .filter(|_| kind(w, f.edition) == CompetitionKind::League)
        else {
            continue;
        };
        matches += 1;
        goals += u32::from(s.home) + u32::from(s.away);
        home_wins += u32::from(s.home > s.away);
        draws += u32::from(s.home == s.away);
    }
    let permille = |n: u32| n * 1000 / matches;
    // Closed elite editions: is the champion among the four strongest squads at the start? Equal
    // strengths are equally strong: fewer than four squads stronger than the champion puts it in
    // the four; as strong as the best makes it the strongest.
    let (mut elites, mut top_four, mut strongest) = (0u32, 0u32, 0u32);
    for e in (0..w.editions.len()).map(EditionId::from_index) {
        let edition = &w.editions[e.index()];
        let season = &w.seasons[edition.season.index()];
        let c = &w.competitions[edition.competition.index()];
        if c.kind != CompetitionKind::League || c.tier != 1 || season.synthetic || !season.closed {
            continue;
        }
        let strength = |t: TeamId| team_strength(w, t, season.start);
        let champion = outcomes(w, e).find(|o| o.position == 1).unwrap().team;
        let best = w.teams_in_edition(e).map(strength).max().unwrap();
        let above = w
            .teams_in_edition(e)
            .filter(|&t| strength(t) > strength(champion))
            .count();
        elites += 1;
        top_four += u32::from(above < 4);
        strongest += u32::from(strength(champion) == best);
    }
    eprintln!(
        "{matches} rencontres de championnat : {} ‰ buts par match, {} ‰ victoires à domicile, {} ‰ nuls ; \
         {elites} élites : champion parmi les quatre plus forts {top_four} fois, le plus fort {strongest} fois",
        permille(goals),
        permille(home_wins),
        permille(draws)
    );
    assert!((2300..=3000).contains(&permille(goals)), "buts");
    assert!(
        (400..=500).contains(&permille(home_wins)),
        "victoires à domicile"
    );
    assert!((220..=300).contains(&permille(draws)), "nuls");
    assert!(
        top_four * 10 >= elites * 7,
        "champion parmi les quatre plus forts"
    );
    assert!(strongest < elites, "le plus fort toujours champion");
}
