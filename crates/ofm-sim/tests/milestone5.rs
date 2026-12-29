//! Exit criterion of milestone 5 (SPEC §22): a human coach may lose his dressing room. The same
//! season is played twice at each club, by a coach who breaks his word and shames his leaders and by
//! one who looks after them; then the clubs of the standard world live three seasons on their own.
#![cfg(not(debug_assertions))]

use std::collections::BTreeSet;
use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{
    Climate, Demand, Intent, Mind, Say, Simulation, Tell, dressing_room, league_ranking, new_game,
};
use ofm_world::{Cause, ClubId, Exit, GenParams, PersonId, World, WorldSize, from_bytes, to_bytes};

fn rules() -> RuleSet {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    RuleSet::load_dir(Path::new(data)).expect("repository rules load")
}

/// How a human treats his players.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Manner {
    Harsh,
    Fair,
}

#[derive(Debug)]
struct Season {
    lost: bool,
    sacked: bool,
    /// Lowest support of the group.
    support: u8,
    /// Points a match, in hundredths, with him in charge.
    points: i32,
    played: i32,
}

/// Points and matches of a club in its league.
fn record(w: &World, club: ClubId) -> (i32, i32) {
    let team = w.senior_team(club);
    let league = w.league_at(team, w.meta.today).expect("a league");
    let rows = league_ranking(w, league).rows;
    let row = rows.iter().find(|r| r.team == team.0).expect("a row");
    (row.points.into(), row.played.into())
}

/// What he does today: refusals are part of the game.
fn act(sim: &mut Simulation, me: usize, club: ClubId, manner: Manner) {
    let w = sim.world();
    let mut minds = dressing_room(w, club).minds;
    let answers: Vec<(u8, u8)> = (w.managers[me].press.iter())
        .flat_map(|p| p.questions.iter().flatten().zip(0..))
        .filter(|(q, _)| q.answer.is_none())
        .map(|(q, i)| {
            let replies = &w.rules.press.topic(q.context).replies;
            let worth = |n: &usize| {
                let tone = w.rules.press.tone(&replies[*n]);
                i32::from(tone.squad) + i32::from(tone.player)
            };
            let all = 0..replies.len();
            let chosen = match manner {
                Manner::Harsh => all.min_by_key(worth),
                Manner::Fair => all.max_by_key(worth),
            };
            (i, chosen.expect("a reply") as u8)
        })
        .collect();
    for (question, reply) in answers {
        let _ = sim.submit(me, Intent::Answer { question, reply });
    }
    let talk = |m: &Mind, say| Intent::Talk {
        player: m.person,
        say,
    };
    match manner {
        Manner::Harsh => {
            // promises to those he sets aside, blame for the others
            for (i, m) in minds.iter().enumerate() {
                let say = if i < 3 {
                    Say::PromiseTime
                } else {
                    Say::Criticise
                };
                let _ = sim.submit(me, talk(m, say));
                if i < 3 {
                    let _ = sim.submit(me, Intent::SetAside(m.person));
                }
            }
            let _ = sim.submit(me, Intent::Gather(Tell::Demand));
        }
        Manner::Fair => {
            let mood = |w: &World, p: PersonId| w.persons[p.index()].mood;
            minds.sort_by_key(|m| (mood(sim.world(), m.person), m.person));
            for m in minds.iter().take(4) {
                let _ = sim.submit(me, talk(m, Say::Reassure));
            }
            let _ = sim.submit(me, Intent::Gather(Tell::Encourage));
            let _ = sim.submit(me, Intent::Ask(Demand::Time));
        }
    }
}

fn season(start: &World, club: ClubId, manner: Manner) -> Season {
    let mut sim = Simulation::new(start.clone());
    let me = sim.take_charge(club, ("Ada", "Lune"), None).unwrap();
    let mut season = Season {
        lost: false,
        sacked: false,
        support: 100,
        points: 0,
        played: 0,
    };
    while sim.world().meta.today < Date::from_ymd(2027, 5, 1).unwrap() {
        sim.advance_day();
        let w = sim.world();
        if w.manager_of(club) != Some(me) {
            season.sacked = true;
            break;
        }
        let (points, played) = record(w, club);
        season.played = played;
        season.points = points * 100 / played.max(1);
        if w.meta.today.days() % 7 == 0 {
            act(&mut sim, me, club, manner);
            let room = dressing_room(sim.world(), club);
            season.lost |= room.climate == Climate::Lost;
            season.support = season.support.min(room.support);
        }
    }
    assert_eq!(sim.world().validate(), Ok(()));
    season
}

#[test]
fn a_human_coach_may_lose_his_dressing_room() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    sim.advance_until(Date::from_ymd(2026, 7, 10).unwrap());
    let start = sim.into_world();
    let clubs: Vec<ClubId> = (0..start.clubs.len())
        .map(ClubId::from_index)
        .filter(|c| {
            start
                .league_at(start.senior_team(*c), start.meta.today)
                .is_some()
        })
        .take(10)
        .collect();
    let (mut lost, mut sacked) = ([0; 2], [0; 2]);
    let mut points = [0; 2];
    for &club in &clubs {
        for (i, manner) in [Manner::Harsh, Manner::Fair].into_iter().enumerate() {
            let s = season(&start, club, manner);
            eprintln!("{club:?} {} {s:?}", ["dur", "juste"][i]);
            lost[i] += usize::from(s.lost);
            sacked[i] += usize::from(s.sacked);
            points[i] += s.points;
        }
    }
    let n = clubs.len();
    let mean = points.map(|p| p / n as i32);
    eprintln!(
        "sur {n} clubs, dur puis juste : vestiaires perdus {lost:?}, renvois {sacked:?}, points {mean:?}"
    );
    assert_eq!(lost, [n, 0], "vestiaires perdus");
    assert!(sacked[0] * 10 >= n * 7 && sacked[1] * 2 <= n, "renvois");
    assert!(mean[0] + 25 <= mean[1], "points par match");
}

#[test]
fn the_same_words_give_the_same_season() {
    let play = |reload: bool| {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 11).unwrap();
        let club = ClubId(2);
        let me = sim.take_charge(club, ("Ada", "Lune"), None).unwrap();
        for day in 0..150 {
            sim.advance_day();
            if day % 7 == 3 && sim.world().manager_of(club) == Some(me) {
                act(&mut sim, me, club, Manner::Harsh);
            }
            if reload && day % 30 == 5 {
                sim = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
            }
        }
        to_bytes(sim.world())
    };
    let once = play(false);
    assert!(once == play(false), "deux parties identiques");
    assert!(once == play(true), "une partie rechargée");
}

#[test]
fn clubs_change_coach_and_players_brood_as_in_real_life() {
    const SEASONS: i32 = 3;
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    let start = sim.world().meta.today;
    // the first season starts from a world where everyone has just arrived
    let first = Date::from_ymd(start.ymd().0 + 1, 7, 1).unwrap();
    let end = Date::from_ymd(first.ymd().0 + SEASONS, 7, 1).unwrap();
    let (mut exits, mut sacked, mut mid) = (0, 0, 0);
    let mut touched = BTreeSet::new();
    let mut surprise = [0i64; 2];
    let (mut kept, mut broken) = (0, 0);
    let mut rooms = [0u32; 4];
    let (mut moods, mut unhappy, mut leaving, mut players) = (0u64, 0u32, 0u32, 0u32);
    let mut after: Vec<(Date, ClubId, i16)> = Vec::new();
    while sim.world().meta.today < end {
        let today = sim.world().meta.today;
        let forms: Vec<i16> = sim.world().seats.iter().map(|s| s.form).collect();
        sim.advance_day();
        let w = sim.world();
        for e in w.episodes.iter().filter(|e| e.on == today) {
            kept += u32::from(e.cause == Cause::PromiseKept);
            broken += u32::from(e.cause == Cause::PromiseBroken);
        }
        if today < first {
            continue;
        }
        for d in w.departures.iter().filter(|d| d.on == today) {
            let year = (today.days() - first.days()) / 365;
            exits += 1;
            sacked += u32::from(d.exit == Exit::Sacked);
            mid += u32::from(!(5..=7).contains(&today.ymd().1));
            touched.insert((year, d.club));
            if d.exit == Exit::Sacked && !(4..=7).contains(&today.ymd().1) {
                after.push((today.add_days(56), d.club, forms[d.club.index()]));
            }
        }
        // the results of those who changed, eight weeks later
        for (_, club, before) in after.iter().filter(|(on, ..)| *on == today) {
            surprise[0] += i64::from(*before);
            surprise[1] += i64::from(w.seat(*club).form);
        }
        if today.ymd().2 == 15 && [10, 1, 4].contains(&today.ymd().1) {
            for club in (0..w.clubs.len()).map(ClubId::from_index) {
                let room = dressing_room(w, club);
                rooms[room.climate as usize] += 1;
                for m in &room.minds {
                    let mood = w.persons[m.person.index()].mood;
                    players += 1;
                    moods += u64::from(mood);
                    unhappy += u32::from(mood < 35);
                    leaving += u32::from(w.has_episode(m.person, Cause::WantsAway));
                }
            }
        }
    }
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    let years = f64::from(SEASONS) * w.clubs.len() as f64;
    let share = 100.0 * touched.len() as f64 / years;
    let changes = f64::from(exits) / years;
    let in_season = 100.0 * f64::from(mid) / f64::from(exits);
    let mut posts: Vec<i32> = (0..w.clubs.len())
        .filter_map(|c| w.head_coach(ClubId::from_index(c), w.meta.today))
        .map(|(_, c)| w.meta.today.days() - w.contracts[c.index()].start.days())
        .collect();
    posts.sort_unstable();
    let mean_post = posts.iter().sum::<i32>() / posts.len() as i32;
    eprintln!(
        "{share:.0} % des clubs changent d'entraîneur en un an, {changes:.2} changement par club, {in_season:.0} % d'août à avril, \
         {sacked} renvois sur {exits} départs ; en poste depuis {mean_post} jours en moyenne"
    );
    assert!((45.0..75.0).contains(&share));
    assert!((0.55..1.05).contains(&changes));
    assert!(sacked * 10 > exits * 6);
    assert!((300..=560).contains(&mean_post));
    let vacant = (0..w.clubs.len())
        .filter(|&c| w.head_coach(ClubId::from_index(c), w.meta.today).is_none())
        .count();
    assert!(
        vacant * 100 <= w.clubs.len() * 12,
        "{vacant} clubs sans entraîneur"
    );

    let n = after.iter().filter(|(on, ..)| *on < end).count() as i64;
    let [before, later] = surprise.map(|s| s / n);
    eprintln!("surprise au renvoi {before}, huit semaines après {later}, sur {n} renvois");
    assert!(before < -150 && later > before / 2, "retour à la moyenne");

    let part = |n: u32| 100.0 * f64::from(n) / f64::from(players);
    let all: u32 = rooms.iter().sum();
    let mean_mood = moods as f64 / f64::from(players);
    let climates = rooms.map(|r| 100.0 * f64::from(r) / f64::from(all));
    eprintln!(
        "moral moyen {mean_mood:.0}, {:.1} % de mécontents, {:.1} % veulent partir ; vestiaires perdus, divisés, corrects, unis : \
         {climates:.1?} % ; promesses tenues {kept}, rompues {broken}",
        part(unhappy),
        part(leaving)
    );
    assert!((46.0..58.0).contains(&mean_mood));
    assert!((2.0..10.0).contains(&part(unhappy)));
    assert!((0.5..5.0).contains(&part(leaving)));
    assert!(climates[0] < 3.0 && climates[0] + climates[1] < 20.0 && climates[3] > 10.0);
    assert!(kept > broken && broken > 0);
}
