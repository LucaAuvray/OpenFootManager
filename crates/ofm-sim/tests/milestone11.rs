//! Exit criterion of milestone 11 (SPEC §22): a club brings in about ten players a year and they play; a player no
//! club wants stops waiting.
#![cfg(not(debug_assertions))]

use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::new_game;
use ofm_world::{ClubId, Contract, ContractKind, GenParams, PersonId, TeamKind, World, WorldSize};

const SEEDS: [u64; 2] = [1, 2];
/// Seasons looked at, by the year they start in: the first ones still live on the contracts of the new world.
const SEASONS: std::ops::Range<i32> = 2028..2030;

fn day(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

#[derive(Default)]
struct Tally {
    clubs: usize,
    /// On loan, bought, free.
    arrivals: [usize; 3],
    /// Minutes of the first divisions, and those of the players signed in summer.
    minutes: [u64; 2],
    /// Players under contract and without a club, at the end.
    players: [usize; 2],
}

/// The contracts of a player before this one, and whether he was already at the club.
fn stays(w: &World, p: PersonId, i: usize, since: Date) -> bool {
    let of = |i: usize| -> &Contract { &w.contracts[w.contracts_of_person(p)[i].index()] };
    let club = |c: &Contract| w.teams[c.team.index()].club();
    (0..i).any(|j| club(of(j)) == club(of(i)) && of(j).end >= since)
}

fn in_first_division(w: &World, club: ClubId) -> bool {
    let league = w.league_at(w.senior_team(club), w.meta.today);
    let tier =
        |e: ofm_world::EditionId| w.competitions[w.editions[e.index()].competition.index()].tier;
    league.is_some_and(|e| tier(e) == 1)
}

/// Minutes played this season in the first divisions, before its last days.
fn minutes(w: &World, summer: i32, t: &mut Tally) {
    let clubs = (0..w.clubs.len()).map(ClubId::from_index);
    for club in clubs.filter(|&c| in_first_division(w, c)) {
        let team = w.senior_team(club);
        for p in w.squad_at(team, w.meta.today) {
            let rows = w
                .player_seasons_of(p)
                .iter()
                .map(|r| &w.player_seasons[r.index()]);
            let played: u64 = rows
                .filter(|r| r.detail.is_some() && r.team == team)
                .map(|r| u64::from(r.minutes))
                .sum();
            let contracts = w.contracts_of_person(p);
            let joined = (0..contracts.len()).rfind(|&i| {
                let c = &w.contracts[contracts[i].index()];
                c.team == team && (day(summer, 6, 25)..=day(summer, 9, 30)).contains(&c.start)
            });
            t.minutes[0] += played;
            if joined.is_some_and(|i| !stays(w, p, i, day(summer, 5, 1))) {
                t.minutes[1] += played;
            }
        }
    }
}

/// Players who joined a senior team since `known` contracts.
fn arrivals(w: &World, known: usize, t: &mut Tally) {
    for (i, c) in w.contracts.iter().enumerate().skip(known) {
        let senior = w.teams[c.team.index()].kind == TeamKind::Senior;
        if !senior || !w.persons[c.person.index()].is_player() {
            continue;
        }
        let own = w.contracts_of_person(c.person);
        let i = own.iter().position(|o| o.index() == i).unwrap();
        if stays(w, c.person, i, c.start.add_days(-1)) {
            continue;
        }
        t.arrivals[match (c.kind, c.fee) {
            (ContractKind::Loan, _) => 0,
            (ContractKind::Permanent, 1..) => 1,
            _ => 2,
        }] += 1;
    }
}

fn run(seed: u64) -> Tally {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    let rules = RuleSet::load_dir(Path::new(data)).expect("repository rules load");
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules, seed).unwrap();
    let mut t = Tally::default();
    sim.advance_until(day(SEASONS.start, 7, 15));
    for year in SEASONS {
        let known = sim.world().contracts.len();
        sim.advance_until(day(year + 1, 5, 12));
        minutes(sim.world(), year, &mut t);
        sim.advance_until(day(year + 1, 7, 15));
        arrivals(sim.world(), known, &mut t);
        t.clubs += sim.world().clubs.len();
    }
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    for p in (0..w.persons.len()).map(PersonId::from_index) {
        if w.persons[p.index()].is_player() {
            t.players[usize::from(w.owner_contract(p, w.meta.today).is_none())] += 1;
        }
    }
    t
}

#[test]
fn a_club_brings_in_ten_players_a_year_and_they_play() {
    let runs = SEEDS.map(|seed| thread::spawn(move || run(seed)));
    for (seed, handle) in SEEDS.into_iter().zip(runs) {
        let t = handle.join().expect("two seasons");
        let all: usize = t.arrivals.iter().sum();
        let per_club = all as f64 / t.clubs as f64;
        let [loans, paid, free] = t.arrivals.map(|n| 100 * n / all);
        let played = 100 * t.minutes[1] / t.minutes[0];
        let waiting = 100 * t.players[1] / t.players[0];
        println!(
            "graine {seed} : {per_club:.1} arrivées par club et par an, {free} % libres, {paid} % payantes, {loans} % prêtées ; \
             recrues d'été {played} % des minutes en première division ; {waiting} joueurs sans club pour 100 sous contrat"
        );
        assert!((8.0..=12.0).contains(&per_club), "{per_club}");
        assert!((16..=30).contains(&played), "{played}");
        assert!(
            (50..=75).contains(&free) && (15..=35).contains(&paid),
            "{free} {paid}"
        );
        assert!((5..=20).contains(&loans), "{loans}");
        assert!(waiting < 100, "{waiting}");
    }
}
