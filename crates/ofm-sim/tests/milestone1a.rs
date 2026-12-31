//! Milestone 1a exit criterion: a season runs without intervention (standard world, seed 42).
//! Then the results of the world against those of real football. The performance budgets are in
//! `budgets.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_core::Date;
use ofm_rules::{RuleSet, blocked_ranges};
use ofm_sim::{Simulation, league_ranking, new_game, team_strength};
use ofm_world::{
    CompetitionKind, EditionId, Fixture, GenParams, NationId, Outcome, Reason, SeasonId, TeamId,
    World, WorldSize, from_bytes, to_bytes,
};

// Empreinte du monde démo, graine 42, après une saison. Elle doit être identique sous Linux et
// Windows. Si un changement voulu du générateur, de la simulation, du format ou des données (les
// règles de `data/`, dont balance.toml, sont sauvegardées dans le monde) la modifie, la mettre à
// jour dans le même commit, comme `DEMO_FINGERPRINT` (ofm-world/tests/milestone0.rs).
const DEMO_SEASON_FINGERPRINT: u32 = 1_767_054_744;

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
#[cfg_attr(debug_assertions, ignore = "calibrage mesuré en --release")]
fn calibration_targets_hold() {
    let mut sim = standard();
    // Strength of the teams of each elite edition, read on the day it starts (or on the first day
    // of the game): later, those who have retired since would be missing.
    let mut strengths: BTreeMap<EditionId, BTreeMap<TeamId, u8>> = BTreeMap::new();
    let nations: Vec<NationId> = (0..sim.world().nations.len())
        .map(NationId::from_index)
        .collect();
    let played = |w: &World, n: NationId| {
        let seasons = w.seasons_of(n).iter().map(|s| &w.seasons[s.index()]);
        seasons.filter(|s| s.closed && !s.synthetic).count()
    };
    while nations.iter().any(|&n| played(sim.world(), n) < 4) {
        let (w, today) = (sim.world(), sim.world().meta.today);
        for e in (nations.iter().filter_map(|&n| w.season_at(n, today)))
            .flat_map(|season| w.editions_of_season(season))
        {
            let c = &w.competitions[w.editions[e.index()].competition.index()];
            if (c.kind, c.tier) == (CompetitionKind::League, 1) {
                strengths.entry(*e).or_insert_with(|| {
                    (w.teams_in_edition(*e))
                        .map(|t| (t, team_strength(w, t, today)))
                        .collect()
                });
            }
        }
        sim.advance_day();
    }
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
    // Cup ties by divisions between the teams (an entry is seeded by its division): how often the
    // lower one goes through.
    let mut ties = [[0u32; 2]; 4];
    for (i, e) in w.editions.iter().enumerate() {
        let id = EditionId::from_index(i);
        if kind(w, id) != CompetitionKind::Cup || w.seasons[e.season.index()].synthetic {
            continue;
        }
        let division = |t: TeamId| {
            let entries = w.entries_of(id).iter().map(|e| &w.entries[e.index()]);
            entries
                .filter(|e| e.team == t)
                .map(|e| e.seed)
                .next()
                .unwrap()
        };
        for f in fixtures(w, id) {
            let Some(s) = f.score else { continue };
            let (h, a) = s.penalties.unwrap_or(s.total());
            let (home, away) = (division(f.home), division(f.away));
            let gap = usize::from(home.abs_diff(away)).min(3);
            ties[gap][0] += 1;
            ties[gap][1] += u32::from((h > a) == (home > away));
        }
    }
    let through = |[ties, upsets]: [u32; 2]| upsets * 1000 / ties;
    let one = through(ties[1]);
    let more = through([ties[2][0] + ties[3][0], ties[2][1] + ties[3][1]]);
    eprintln!(
        "coupes, par écart de division [matchs, exploits] : {ties:?} ; une division {one} ‰, plus {more} ‰"
    );
    // about 320 in reality; 16 either way is chance alone on this many ties
    assert!((240..=380).contains(&one), "exploits d'une division");
    assert!(
        (70..=230).contains(&more),
        "exploits de deux divisions ou plus"
    );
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
        let strength = |t: TeamId| strengths[&e][&t];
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
    // the target is 70 % in the long run (73 % of 160 championships on five seeds, milestone 5);
    // 8 points either way is chance alone on the 32 of this test
    assert!(
        top_four * 100 >= elites * 60,
        "champion parmi les quatre plus forts"
    );
    assert!(strongest < elites, "le plus fort toujours champion");
}
