//! Exit criterion of milestone 4 (SPEC §22): a player evolves credibly over ten seasons. The
//! standard world is played once; the same players are compared from one summer to the next, and
//! every injury is noted on its day. What the ten seasons add to a save is weighed on the way.
#![cfg(not(debug_assertions))]

use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::path::Path;

use ofm_core::Date;
use ofm_rules::{AilmentKind, Position, RuleSet};
use ofm_sim::{Simulation, new_game};
use ofm_world::{GenParams, PersonId, TeamId, TeamKind, World, WorldSize, to_bytes};

const SEASONS: usize = 10;
/// Days after a return during which the same injury is a relapse.
const RELAPSE: i32 = 60;

fn rules() -> RuleSet {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    RuleSet::load_dir(Path::new(data)).expect("repository rules load")
}

/// Matches of a season of the full world, and the budget of its save after ten.
const MATCHES: i64 = 99_000;
const SAVE_BUDGET: i64 = 50 * 1024 * 1024;

/// Bytes a save takes for the persons and for all the rest, persons, and matches played.
struct Weight {
    persons: i64,
    rest: i64,
    people: i64,
    played: i64,
}

fn weight(sim: &Simulation) -> Weight {
    let w = sim.world();
    let bytes = to_bytes(w);
    // the sections follow a header of 16 bytes: a tag, a length and a checksum before each
    let (mut at, mut persons) = (16, 0);
    while at < bytes.len() {
        let length = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap());
        if &bytes[at..at + 4] == b"PERS" {
            persons = i64::from(length);
        }
        at += 12 + length as usize;
    }
    Weight {
        persons,
        rest: bytes.len() as i64 - persons,
        people: w.persons.len() as i64,
        played: w.fixtures.iter().filter(|f| f.score.is_some()).count() as i64,
    }
}

/// The players of every first team.
fn seniors(w: &World) -> Vec<PersonId> {
    (0..w.teams.len())
        .filter(|&t| w.teams[t].kind == TeamKind::Senior)
        .flat_map(|t| w.squad_at(TeamId::from_index(t), w.meta.today))
        .filter(|p| w.persons[p.index()].is_player())
        .collect()
}

/// A player from one 1 July to the next.
struct Year {
    age: i32,
    position: Position,
    room: i32,
    change: i32,
    minutes: u32,
}

#[derive(Default)]
struct Injuries {
    all: u32,
    in_matches: u32,
    /// Up to 3 days, 7, 28, and longer.
    by_length: [u32; 4],
    /// Contacts and sprains, muscles, wear.
    families: [u32; 3],
    relapses: u32,
    /// Players of the first teams who could not play, added up day after day.
    absent: u64,
    days: u64,
}

/// Mean yearly change in tenths of a level, for the players of these ages and positions.
fn change(years: &[Year], ages: RangeInclusive<i32>, of: &[Position]) -> f64 {
    let (sum, n) = (years.iter())
        .filter(|y| ages.contains(&y.age) && of.contains(&y.position))
        .fold((0, 0), |(sum, n), y| (sum + y.change, n + 1));
    assert!(n >= 30, "{n} joueurs de {ages:?} ans");
    f64::from(sum) / f64::from(n)
}

/// The age at which players of these positions are the strongest.
fn peak(years: &[Year], of: &[Position]) -> i32 {
    (20..36)
        .find(|&age| change(years, age..=age + 1, of) <= 0.0)
        .expect("a decline")
}

#[test]
fn a_player_evolves_credibly_over_ten_seasons() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    let new = weight(&sim);
    let mut years: Vec<Year> = Vec::new();
    let mut levels = Vec::new();
    let mut hurt = Injuries::default();
    let (mut minutes_by_age, mut minutes) = (0f64, 0f64);
    let mut careers = Vec::new();
    for season in 0..SEASONS {
        let w = sim.world();
        let start = w.meta.today;
        let squad = seniors(w);
        let mean = |w: &World, of: &[PersonId]| {
            let sum: i32 = of
                .iter()
                .map(|p| w.persons[p.index()].ability(&w.rules))
                .sum();
            f64::from(sum) / of.len() as f64
        };
        levels.push(mean(w, &squad));
        let before = w.persons.clone();
        let mut fit: Vec<Date> = before.iter().map(|p| p.fit_from).collect();
        let mut ailment: Vec<Option<usize>> = before.iter().map(|p| p.last_ailment()).collect();
        let end = Date::from_ymd(start.ymd().0 + 1, 7, 1).unwrap();
        let mut played = Vec::new();
        while sim.world().meta.today < end {
            let today = sim.world().meta.today;
            if today == end.add_days(-30) {
                // before the lines of the season are closed
                let w = sim.world();
                played = (squad.iter())
                    .map(|&p| {
                        (w.player_seasons_of(p).iter())
                            .map(|r| &w.player_seasons[r.index()])
                            .filter(|r| r.detail.is_some())
                            .map(|r| u32::from(r.minutes))
                            .sum()
                    })
                    .collect();
            }
            sim.advance_day();
            let w = sim.world();
            let on_pitch: BTreeSet<PersonId> = (w.sheets.iter().rev())
                .take_while(|s| w.fixtures[s.fixture.index()].date == today)
                .flat_map(|s| s.teams.iter().flat_map(|t| t.players().to_vec()))
                .collect();
            for &id in &squad {
                let (i, p) = (id.index(), &w.persons[id.index()]);
                hurt.days += 1;
                hurt.absent += u64::from(p.fit_from > w.meta.today);
                if p.fit_from > fit[i] && p.fit_from > today {
                    let days = p.fit_from.days() - today.days() - 1;
                    let row = p.last_ailment().expect("a named injury");
                    hurt.all += 1;
                    hurt.in_matches += u32::from(on_pitch.contains(&id));
                    hurt.by_length[match days {
                        ..=3 => 0,
                        4..=7 => 1,
                        8..=28 => 2,
                        _ => 3,
                    }] += 1;
                    let kind = w.rules.matches.ailments[row].family;
                    hurt.families[match kind {
                        AilmentKind::Contact => 0,
                        AilmentKind::Strain => 1,
                        AilmentKind::Wear => 2,
                    }] += 1;
                    let back = today.days() - fit[i].days();
                    hurt.relapses += u32::from(ailment[i] == Some(row) && back <= RELAPSE);
                }
                (fit[i], ailment[i]) = (p.fit_from, p.last_ailment());
            }
        }
        let w = sim.world();
        for (&id, &played) in squad.iter().zip(&played) {
            let (old, new) = (&before[id.index()], &w.persons[id.index()]);
            if !new.is_player() {
                continue; // retired
            }
            let age = old.birth.age_on(start);
            minutes_by_age += f64::from(played) * f64::from(age);
            minutes += f64::from(played);
            years.push(Year {
                age,
                position: old.best_position(),
                room: i32::from(old.potential) * 10 - old.ability(&w.rules),
                change: new.ability(&w.rules) - old.ability(&w.rules),
                minutes: played,
            });
        }
        if season == 0 {
            careers = (squad.iter().copied())
                .filter(|p| before[p.index()].birth.age_on(start) <= 18)
                .map(|p| (p, vec![before[p.index()].ability(&w.rules)]))
                .collect();
        }
        for (id, levels) in &mut careers {
            levels.push(w.persons[id.index()].ability(&w.rules));
        }
    }
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));

    // the level of the squads does not drift
    let last = *levels.last().unwrap();
    eprintln!("niveau moyen des effectifs, par saison : {levels:.1?}");
    assert!((last - levels[0]).abs() < 10.0, "dérive du niveau moyen");
    assert!(
        (last - levels[SEASONS - 4]).abs() < 2.0,
        "toujours en mouvement"
    );

    // the young grow, the others hold, the old decline
    let field = &Position::ALL[1..];
    let by_age: Vec<String> = (17..=35)
        .map(|a| format!("{a} : {:+.1}", change(&years, a..=a, field)))
        .collect();
    eprintln!(
        "évolution en un an, en dixièmes de niveau : {}",
        by_age.join(", ")
    );
    assert!((4.0..9.0).contains(&change(&years, 17..=19, field)));
    assert!((1.0..5.0).contains(&change(&years, 20..=23, field)));
    assert!((-0.5..1.5).contains(&change(&years, 25..=28, field)));
    assert!((-4.0..-0.8).contains(&change(&years, 30..=32, field)));
    assert!(change(&years, 33..=35, field) < change(&years, 30..=32, field) - 1.0);
    let peaks = [
        peak(
            &years,
            &[
                Position::WideMid,
                Position::AttackingMid,
                Position::Winger,
                Position::Striker,
            ],
        ),
        peak(&years, &[Position::CentreBack, Position::FullBack]),
        peak(&years, &[Position::Goalkeeper]),
    ];
    eprintln!(
        "âge du pic : attaque {}, défense {}, gardiens {}",
        peaks[0], peaks[1], peaks[2]
    );
    assert!((25..=28).contains(&peaks[0]), "attaque");
    assert!(peaks[0] < peaks[1] && peaks[1] <= 30, "défense");
    assert!(peaks[1] < peaks[2] && peaks[2] <= 33, "gardiens");

    // no one changes beyond recognition in a year; the level of a goalkeeper, made of fewer qualities, moves more
    for (who, most) in [(false, 25), (true, 29)] {
        let of = years
            .iter()
            .filter(|y| (y.position == Position::Goalkeeper) == who);
        let widest = of.map(|y| y.change.abs()).max().unwrap();
        eprintln!("plus grand changement en un an, gardiens {who} : {widest} dixièmes");
        assert!(widest <= most);
    }

    // playing makes the difference between boys of equal promise
    let boys = |minutes: RangeInclusive<u32>| {
        let of = (years.iter())
            .filter(|y| (17..=20).contains(&y.age) && (20..=50).contains(&y.room))
            .filter(|y| minutes.contains(&y.minutes));
        let (gain, room, n) = of.fold((0, 0, 0), |(gain, room, n), y| {
            (gain + y.change, room + y.room, n + 1)
        });
        assert!(n > 100, "{n} jeunes");
        f64::from(gain) * 100.0 / f64::from(room)
    };
    let (play, watch) = (boys(1_800..=u32::MAX), boys(0..=200));
    eprintln!(
        "jeunes de 17 à 20 ans : {play:.0} % de leur marge comblés en un an en jouant, {watch:.0} % sur le banc"
    );
    assert!(play > 1.35 * watch, "le temps de jeu");

    // boys of the same age end up at very different levels
    let mut ends: Vec<i32> = (careers.iter())
        .filter(|(p, _)| w.persons[p.index()].is_player())
        .map(|(_, levels)| levels[SEASONS] - levels[0])
        .collect();
    ends.sort_unstable();
    let at = |part: usize| ends[ends.len() * part / 10];
    eprintln!(
        "de 17-18 ans à 27-28 ans : {} dixièmes pour un joueur sur dix, {} au milieu, {} pour un sur dix",
        at(1),
        at(5),
        at(9)
    );
    assert!(at(9) - at(1) >= 12, "des carrières différentes");
    let (star, levels) = careers
        .iter()
        .max_by_key(|(p, l)| (l[SEASONS], *p))
        .unwrap();
    eprintln!("le meilleur d'entre eux, {star:?} : {levels:?}");

    // injuries as in the studies of professional clubs
    let per = |n: u32| f64::from(n) / f64::from(hurt.all) * 100.0;
    let season = f64::from(hurt.all) / (hurt.days as f64 / 365.0);
    let match_rate = f64::from(hurt.in_matches) / (minutes / 60_000.0);
    eprintln!(
        "blessures : {season:.2} par joueur et par saison, {match_rate:.1} pour 1 000 h de match, {:.0} % à \
         l'entraînement ; par durée {:.0?} % ; {:.0?} % de chocs, muscles et usure, {:.0} % de rechutes ; {:.1} % des joueurs absents",
        100.0 - per(hurt.in_matches),
        hurt.by_length.map(per),
        hurt.families.map(per),
        per(hurt.relapses),
        100.0 * hurt.absent as f64 / hurt.days as f64
    );
    assert!((1.2..2.4).contains(&season));
    assert!((21.0..33.0).contains(&match_rate));
    assert!((12.0..21.0).contains(&per(hurt.by_length[3])));
    assert!((27.0..45.0).contains(&per(hurt.families[1])));
    assert!((7.0..17.0).contains(&per(hurt.relapses)));

    let age = minutes_by_age / minutes;
    eprintln!("âge moyen des joueurs alignés : {age:.1} ans");
    assert!((25.0..28.0).contains(&age));

    // what the seasons change in a full world: person for person in the table of the persons, which gets lighter as
    // players give up, match for match in the rest. Ten seasons of a full world played for real, which take ten
    // minutes, weigh 4 per cent more: 5 are added
    let old = weight(&sim);
    drop(sim);
    let full = new_game(&GenParams::preset(WorldSize::Full), rules(), 42).unwrap();
    let full = weight(&full);
    let created = full.persons + full.rest;
    let added = (old.persons - new.persons) * full.people / new.people
        + (old.rest - new.rest) * MATCHES * SEASONS as i64 / (old.played - new.played);
    let later = (created + added) * 105 / 100;
    eprintln!(
        "monde complet : {} Ko à la création, {} Ko après {SEASONS} saisons",
        created / 1024,
        later / 1024
    );
    assert!(later < SAVE_BUDGET);
}
