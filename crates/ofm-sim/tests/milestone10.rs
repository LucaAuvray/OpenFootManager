//! Exit criterion of milestone 10 (SPEC §22): a club has a formation, sticks to it and signs players for it.
#![cfg(not(debug_assertions))]

use std::collections::BTreeMap;
use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::{Position, RuleSet};
use ofm_sim::new_game;
use ofm_world::{ContractKind, GenParams, PersonId, TeamId, World, WorldSize};

const SEEDS: [u64; 2] = [1, 2];
/// Fee, in the first division, of the signings the studies call big: about ten million in reality.
const DEAR: u32 = 8_000_000;

fn day(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

/// What two seasons of league matches show.
#[derive(Default)]
struct Tally {
    /// Matches of each team in each formation, by season.
    formations: BTreeMap<(TeamId, i32), BTreeMap<u8, u32>>,
    /// Matches of the teams of the players signed in summer, and those whose formation had no place for them.
    signed: [u32; 2],
    /// Minutes of the dear ones, and those they could have played.
    dear: [u64; 2],
}

/// The start of the summer a player joined a team, if he came from another club that summer.
fn joined(w: &World, p: PersonId, team: TeamId, year: i32) -> Option<(ContractKind, u32)> {
    let contracts = w.contracts_of_person(p);
    let of = |i: usize| &w.contracts[contracts[i].index()];
    let i = (0..contracts.len()).rfind(|&i| {
        of(i).team == team && (day(year, 6, 25)..=day(year, 9, 30)).contains(&of(i).start)
    })?;
    let club = |t: TeamId| w.teams[t.index()].club();
    let own = (0..i).any(|j| club(of(j).team) == club(team) && of(j).end >= day(year, 5, 1));
    (!own && i > 0).then_some((of(i).kind, of(i).fee))
}

fn run(seed: u64) -> (World, Tally) {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    let rules = RuleSet::load_dir(Path::new(data)).expect("repository rules load");
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules, seed).unwrap();
    let mut t = Tally::default();
    // the first summer opens before the game does: the next two count
    while sim.world().meta.today < day(2029, 5, 31) {
        let on = sim.world().meta.today;
        sim.advance_day();
        let year = on.ymd().0 - i32::from(on.ymd().1 < 7);
        if year < 2027 {
            continue;
        }
        let w = sim.world();
        for s in &w.sheets {
            let f = &w.fixtures[s.fixture.index()];
            if f.date != on {
                continue;
            }
            for (team, sheet) in [f.home, f.away].into_iter().zip(&s.teams) {
                if w.league_at(team, on) != Some(f.edition) {
                    continue;
                }
                let first = w.competitions[w.editions[f.edition.index()].competition.index()].tier;
                let used = t.formations.entry((team, year)).or_default();
                *used.entry(sheet.formation).or_default() += 1;
                let formation = &w.rules.tactics.formations[usize::from(sheet.formation)];
                let places = formation.places();
                let minutes = |p: PersonId| -> u64 {
                    let rows = w.player_seasons_of(p).iter();
                    rows.map(|r| &w.player_seasons[r.index()])
                        .filter(|r| r.edition == f.edition && r.team == team)
                        .map(|r| u64::from(r.minutes))
                        .sum()
                };
                // the dear ones are counted once a season, on the day of the last match
                let over = w.fixtures_of(f.edition).iter().all(|o| {
                    let o = &w.fixtures[o.index()];
                    o.score.is_some() || (o.home != team && o.away != team)
                });
                let matches: u32 = t.formations[&(team, year)].values().sum();
                for p in w.squad_at(team, on) {
                    let person = &w.persons[p.index()];
                    if !person.is_player() {
                        continue;
                    }
                    let Some((kind, fee)) = joined(w, p, team, year) else {
                        continue;
                    };
                    t.signed[0] += 1;
                    t.signed[1] += u32::from(places[person.best_position() as usize] == 0);
                    if first == 1 && over && kind == ContractKind::Permanent && fee >= DEAR {
                        t.dear[0] += minutes(p);
                        t.dear[1] += 90 * u64::from(matches);
                    }
                }
            }
        }
    }
    (sim.into_world(), t)
}

#[test]
fn clubs_play_and_buy_for_the_formation_of_their_coach() {
    let runs = SEEDS.map(|seed| thread::spawn(move || run(seed)));
    let mut names: BTreeMap<String, u32> = BTreeMap::new();
    let (mut main, mut all, mut back, mut signed, mut dear) = (0, 0, 0, [0; 2], [0; 2]);
    for handle in runs {
        let (w, t) = handle.join().expect("a season");
        assert_eq!(w.validate(), Ok(()));
        for used in t.formations.values() {
            main += used.values().max().unwrap();
            for (&f, n) in used {
                let formation = &w.rules.tactics.formations[usize::from(f)];
                all += n;
                *names.entry(formation.name.clone()).or_default() += n;
                if formation.places()[Position::CentreBack as usize] > 2 {
                    back += n;
                }
            }
        }
        for i in 0..2 {
            signed[i] += t.signed[i];
            dear[i] += t.dear[i];
        }
    }
    let part = |n: u32, of: u32| 100 * n / of;
    let common = 100 * names["4-2-3-1"] / all;
    let (main, back, lost) = (part(main, all), part(back, all), part(signed[1], signed[0]));
    let played = 100 * dear[0] / dear[1];
    println!(
        "formation principale {main} % des matchs ; 4-2-3-1 {common} %, trois centraux {back} % ; recrues d'été sans \
         place dans la formation du jour {lost} % ; les plus chères jouent {played} % des minutes ; {names:?}"
    );
    assert!((60..=85).contains(&main), "{main}");
    assert!(names.values().all(|n| *n <= names["4-2-3-1"]), "{names:?}");
    assert!((30..=60).contains(&common), "{common}");
    assert!((5..=25).contains(&back), "{back}");
    assert!(lost <= 8, "{lost}");
    assert!((40..=60).contains(&played), "{played}");
}
