//! Exit criterion of milestone 9 (SPEC §22): a player nobody went to see is a guess, a player followed for half a
//! season is known. Two coaches of the standard world follow the same foreigners, each for his own club.
#![cfg(not(debug_assertions))]

use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{Intent, Judge, Judgement, Simulation, means, new_game};
use ofm_world::{
    Brief, ClubId, GenParams, PersonId, TeamKind, World, WorldSize, from_bytes, to_bytes,
};

fn rules() -> RuleSet {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    RuleSet::load_dir(Path::new(data)).expect("repository rules load")
}

fn day(y: i32, m: u8, d: u8) -> Date {
    Date::from_ymd(y, m, d).unwrap()
}

/// The best players of first teams abroad that the world does not talk about, first at their position in their club:
/// a scout sees nothing of a player left on the bench.
fn foreigners(w: &World, club: ClubId) -> Vec<PersonId> {
    let home = w.nation_of_team(w.senior_team(club));
    let judge = Judge::new(w, Some(club));
    let first = |p: &PersonId| {
        let (own, team) = (&w.persons[p.index()], w.club_on(*p, w.meta.today));
        w.squad_at(w.senior_team(team.unwrap()), w.meta.today)
            .map(|q| &w.persons[q.index()])
            .filter(|q| q.is_player() && q.best_position() == own.best_position())
            .all(|q| q.ability(&w.rules) <= own.ability(&w.rules))
    };
    let mut all: Vec<PersonId> = (0..w.clubs.len())
        .map(|c| w.senior_team(ClubId(c as u32)))
        .filter(|t| w.nation_of_team(*t) != home && w.teams[t.index()].kind == TeamKind::Senior)
        .flat_map(|t| w.squad_at(t, w.meta.today))
        .filter(|p| w.persons[p.index()].is_player() && judge.of(*p).margin >= 20)
        .filter(first)
        .collect();
    all.sort_by_key(|p| {
        (
            std::cmp::Reverse(w.persons[p.index()].ability(&w.rules)),
            *p,
        )
    });
    all
}

fn holds(w: &World, person: PersonId, j: &Judgement) {
    let truth = w.persons[person.index()].ability(&w.rules);
    assert!(
        (j.range().0..=j.range().1).contains(&truth),
        "{truth} {j:?}"
    );
}

/// Two coaches follow twelve players each, the same ones, and send a scout to their league.
fn half_a_season(mut sim: Simulation, saved: bool) -> (Simulation, [ClubId; 2], Vec<PersonId>) {
    let w = sim.world();
    // clubs of two countries, with scouts enough
    let mut clubs: Vec<ClubId> = (0..w.clubs.len() as u32).map(ClubId).collect();
    clubs.sort_by_key(|c| (std::cmp::Reverse(w.clubs[c.index()].reputation), *c));
    let nation = |c: ClubId| w.nation_of_team(w.senior_team(c));
    let first = clubs[0];
    let second = *clubs.iter().find(|c| nation(**c) != nation(first)).unwrap();
    let clubs = [first, second];
    let seats = clubs.map(|c| sim.take_charge(c, ("Ada", "Lune"), None).unwrap());
    sim.advance_until(day(2026, 8, 15));

    let w = sim.world();
    let abroad = foreigners(w, first);
    let theirs = foreigners(w, second);
    let both: Vec<PersonId> = (abroad.into_iter())
        .filter(|p| theirs.contains(p))
        .take(12)
        .collect();
    assert_eq!(both.len(), 12);
    let team = |p: PersonId| w.senior_team(w.club_on(p, w.meta.today).unwrap());
    let league = w.league_at(team(both[0]), w.meta.today).unwrap();
    let brief = Brief {
        competition: w.editions[league.index()].competition,
        position: None,
        age: Some(21),
        weeks: 16,
    };
    for (seat, club) in seats.into_iter().zip(clubs) {
        assert!(means(sim.world(), seat, club).places >= 16);
        for p in &both {
            sim.submit(seat, Intent::Follow(*p)).unwrap();
        }
    }
    sim.submit(seats[0], Intent::Scout(brief)).unwrap();
    sim.advance_until(day(2026, 10, 7));
    if saved {
        sim = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
    }
    sim.advance_until(day(2027, 1, 15));
    (sim, clubs, both)
}

#[test]
fn a_foreigner_is_found_out_in_half_a_season() {
    let mut rules = rules();
    // they do nothing but scout: nobody is to be dismissed for that
    rules.life.board.grace = 200;
    let start = new_game(&GenParams::preset(WorldSize::Standard), rules, 42).unwrap();
    let unknown = {
        let mut sim = Simulation::new(start.world().clone());
        sim.advance_until(day(2027, 1, 15));
        sim
    };
    let again = Simulation::new(start.world().clone());
    let (sim, clubs, both) = half_a_season(start, false);
    let w = sim.world();
    let judges = clubs.map(|c| Judge::new(w, Some(c)));
    let (mut regulars, mut apart, mut guesses) = (0, 0, 0);
    for &p in &both {
        // followed by nobody, he is known no better than in the summer
        let [still, other] = clubs.map(|c| Judge::new(unknown.world(), Some(c)).of(p));
        guesses += usize::from(still.level != other.level);
        holds(unknown.world(), p, &still);
        let [a, b] = [&judges[0], &judges[1]].map(|j| j.of(p));
        holds(w, p, &a);
        holds(w, p, &b);
        apart += usize::from(a.level != b.level);
        let report = |m: usize| w.managers[m].reports.iter().find(|r| r.person == p);
        let seen = report(0).map_or(0, |r| r.seen);
        eprintln!(
            "{} : ±{} sans être suivi ; ±{} après {seen} matchs vus",
            w.persons[p.index()].ability(&w.rules),
            still.margin,
            a.margin
        );
        // a few minutes off the bench teach little
        let lines = w.player_seasons_of(p).iter();
        let starts: u16 = lines.map(|s| w.player_seasons[s.index()].starts).sum();
        if seen >= 7 && starts >= 7 {
            regulars += 1;
            assert!(a.margin <= 5 && b.margin <= 5, "{a:?} {b:?}");
            assert!(still.margin >= 15, "{still:?}");
        }
    }
    // each club has its own opinion, and the more both know, the closer they are
    assert!(regulars >= 5 && guesses >= 6, "{regulars} {guesses}");
    assert!((1..=guesses).contains(&apart), "{apart} {guesses}");
    // the names of the scout sent away are for the club that sent him
    let names = |m: usize| w.managers[m].reports.len();
    // how many depends on the league he is sent to
    assert!(names(0) > names(1) + 25, "{} {}", names(0), names(1));
    assert!(names(1) <= both.len());
    assert_eq!(w.validate(), Ok(()));

    // the same season, saved and loaded on the way
    let (twin, ..) = half_a_season(again, true);
    assert!(to_bytes(twin.world()) == to_bytes(w));
}

/// Players sign, leave, retire; coaches are dismissed: nothing the scouts hold ever points nowhere.
#[test]
fn scouts_live_with_a_world_that_changes() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let mut seats = Vec::new();
    for club in [ClubId(2), ClubId(9)] {
        seats.push(sim.take_charge(club, ("Ada", "Lune"), None).unwrap());
    }
    let mut most = 0;
    for week in 0..160u32 {
        sim.advance_until(sim.world().meta.today.add_days(7));
        for &seat in &seats {
            let w = sim.world();
            // whoever comes by, old and young
            let players =
                (0..12).map(|i| PersonId((week * 977 + i * 131) % w.persons.len() as u32));
            for p in players.collect::<Vec<_>>() {
                let _ = sim.submit(seat, Intent::Follow(p)); // refusals are part of the game
            }
            let competition =
                ofm_world::CompetitionId(week % sim.world().competitions.len() as u32);
            let brief = Brief {
                competition,
                position: None,
                age: None,
                weeks: 4,
            };
            let _ = sim.submit(seat, Intent::Scout(brief));
            let followed = &sim.world().managers[seat].followed;
            if let Some(p) = followed.first().copied().filter(|_| week % 3 == 0) {
                sim.submit(seat, Intent::Unfollow(p)).unwrap();
            }
            most = most.max(sim.world().managers[seat].reports.len());
        }
        if week % 8 == 0 {
            assert_eq!(sim.world().validate(), Ok(()), "week {week}");
            let bytes = to_bytes(sim.world());
            assert!(from_bytes(&bytes).unwrap() == *sim.world());
        }
    }
    assert!(most > 300, "{most}");
}
