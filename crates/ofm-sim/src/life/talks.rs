//! What a coach says to his players and promises them, and what becomes of it.

use std::cmp::Reverse;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::Word;
use ofm_world::{Cause, ClubId, Episode, PersonId, Pledge, Promise, World};
use serde::{Deserialize, Serialize};

use super::mood::{Climate, Group, Mind, climate};
use crate::market::{Status, first_window_end};
use crate::medical::character;
use crate::{Simulation, training};

/// What a coach tells a player in his office.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Say {
    Praise,
    Criticise,
    Reassure,
    /// He will play more.
    PromiseTime,
    /// He may leave at the next window.
    PromiseExit,
}

/// What a coach tells the whole squad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tell {
    Calm,
    Encourage,
    Demand,
}

/// How words went down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    pub worked: bool,
    /// Chances they had, in per cent.
    pub odds: u8,
    /// Points of mood and trust.
    pub by: i8,
}

/// How a meeting went down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meeting {
    pub convinced: u8,
    pub of: u8,
    /// Support of the group before and after, from 0 to 100.
    pub support: [u8; 2],
}

/// Season rating, in hundredths, around which a performance is neither good nor bad.
const FAIR_RATING: i64 = 665;
const RATING_MARGIN: i64 = 12;
/// Matches from which a rating means something.
const RATED: u32 = 3;
/// Recent results, in hundredths of a point, from which a squad deserves to be told off or calmed.
const POOR: i16 = -120;
/// Minutes a player must have been able to play for a promise to be judged.
const JUDGED: u16 = 360;
/// Points a player loses over his playing time from which it is what he comes to talk about.
const BENCHED: i32 = -8;

/// The draws of this module: what they are for, for whom, and on which day.
#[derive(Clone, Copy)]
pub(crate) enum Draw {
    Talk = 1,
    Meeting = 2,
    Search = 3,
    Choice = 4,
    Patience = 5,
    Career = 6,
    Beginner = 7,
    Press = 8,
    Demand = 9,
}

pub(crate) fn draws(w: &World, what: Draw, id: u32, day: Date) -> Rng {
    let key = (what as u64) << 44
        | (u64::from(id) & 0xFFF_FFFF) << 16
        | u64::from(day.days() as u32 & 0xFFFF);
    Rng::substream(w.meta.seed, Stream::People, key)
}

/// Something happens to a player: he feels it at once, and remembers it.
pub(crate) fn feel(w: &mut World, person: PersonId, cause: Cause, by: i8) {
    shift(w, person, by.into(), by.into());
    let on = w.meta.today;
    w.add_episode(Episode {
        person,
        on,
        cause,
        by,
    });
}

pub(crate) fn shift(w: &mut World, person: PersonId, mood: i32, trust: i32) {
    let p = &mut w.persons[person.index()];
    p.mood = (i32::from(p.mood) + mood).clamp(0, 100) as u8;
    p.trust = (i32::from(p.trust) + trust).clamp(0, 100) as u8;
}

/// Mean rating of a player this season, in hundredths.
fn rating(w: &World, person: PersonId) -> Option<i64> {
    let rows = (w.player_seasons_of(person).iter())
        .map(|r| &w.player_seasons[r.index()])
        .filter(|r| r.detail.is_some());
    let (sum, matches) = rows.fold((0, 0), |(sum, matches), r| {
        (sum + r.ratings, matches + u32::from(r.matches))
    });
    (matches >= RATED).then(|| i64::from(sum / matches))
}

/// Chances of words to a player, in per cent. `deserved` is 1 when the facts are with the coach,
/// -1 when they are against him, `proud` 1 when pride makes him listen, -1 when it stops him.
fn odds(w: &World, group: &Group, person: PersonId, word: Word, deserved: i32, proud: i32) -> u8 {
    let rules = &w.rules.life.words;
    let trust = i32::from(w.persons[person.index()].trust) - 50;
    let skill = training::staff(w, group.club)[ofm_world::Job::HeadCoach as usize] as i32 - 10;
    let pride = character(w, person).pride;
    let lost = climate(w, group.support(w)) == Climate::Lost;
    let sum = i32::from(word.odds)
        + deserved * i32::from(rules.deserved)
        + trust * i32::from(rules.trust) / 10
        + skill * i32::from(rules.skill) / 10
        + proud * pride * i32::from(rules.pride) / 100
        + if lost { rules.lost.into() } else { 0 };
    sum.clamp(3, 95) as u8
}

/// Days before a player listens again; 0 when he does.
pub(crate) fn talked_lately(w: &World, person: PersonId) -> i32 {
    let words = |c: Cause| {
        matches!(
            c,
            Cause::Praise | Cause::Criticism | Cause::Comfort | Cause::PromiseMade
        )
    };
    let last = (w.episodes_of(person).iter())
        .filter(|e| words(e.cause))
        .map(|e| e.on.days())
        .max();
    let again = i32::from(w.rules.life.words.again);
    last.map_or(0, |on| (on + again - w.meta.today.days()).max(0))
}

/// The coach of `club` talks to one of his players.
pub(crate) fn say(sim: &mut Simulation, club: ClubId, person: PersonId, what: Say) -> Heard {
    let w = &sim.world;
    let (rules, today) = (w.rules.life.words, w.meta.today);
    let group = Group::new(w, club, today);
    let coach = w.head_coach(club, today).expect("a coach talks").0;
    let key = (group.mates.iter()).any(|m| m.person == person && m.status == Status::Key);
    let pledge = match what {
        Say::PromiseTime => Some((
            today.add_days(rules.promise.days.into()),
            Pledge::PlayingTime {
                share: rules.promise.share[usize::from(key)],
                played: 0,
                of: 0,
            },
        )),
        Say::PromiseExit => {
            // a window that is about to close does not leave the time to find a club
            let nation = w.nation_of_team(w.senior_team(club));
            let until = first_window_end(w, nation, today.add_days(rules.again.into()));
            Some((until, Pledge::Leave))
        }
        _ => None,
    };
    if let Some((until, pledge)) = pledge {
        let by = rules.promise.made;
        feel(&mut sim.world, person, Cause::PromiseMade, by);
        sim.world.add_promise(Promise {
            person,
            coach,
            on: today,
            until,
            pledge,
        });
        return Heard {
            worked: true,
            odds: 100,
            by,
        };
    }
    let form = rating(w, person).map_or(0, |r| match r - FAIR_RATING {
        d if d > RATING_MARGIN => 1,
        d if d < -RATING_MARGIN => -1,
        _ => 0,
    });
    let unhappy = w.persons[person.index()].mood < w.rules.life.mood.base;
    let (word, cause, deserved, proud) = match what {
        Say::Praise => (rules.praise, Cause::Praise, form, 1),
        Say::Criticise => (rules.criticise, Cause::Criticism, -form, -1),
        _ => (
            rules.reassure,
            Cause::Comfort,
            if unhappy { 1 } else { -1 },
            0,
        ),
    };
    let odds = odds(w, &group, person, word, deserved, proud);
    let worked = draws(w, Draw::Talk, person.0, today).below(100) < u32::from(odds);
    let by = if worked { word.good } else { word.bad };
    feel(&mut sim.world, person, cause, by);
    Heard { worked, odds, by }
}

/// The coach of `club` gathers his squad: each player hears it in his own way.
pub(crate) fn tell(sim: &mut Simulation, club: ClubId, what: Tell) -> Meeting {
    let w = &sim.world;
    let (rules, today, form) = (w.rules.life.words, w.meta.today, w.seat(club).form);
    let group = Group::new(w, club, today);
    let poor = form < POOR;
    let (word, deserved, proud) = match what {
        Tell::Calm => (rules.calm, if poor { 1 } else { 0 }, 0),
        Tell::Encourage => (rules.encourage, if poor { 0 } else { 1 }, 0),
        Tell::Demand => (rules.demand, if poor { 1 } else { -1 }, -1),
    };
    let mut rng = draws(w, Draw::Meeting, club.0, today);
    let heard: Vec<(PersonId, i8)> = (group.mates.iter())
        .map(|m| {
            let odds = odds(w, &group, m.person, word, deserved, proud);
            let worked = rng.below(100) < u32::from(odds);
            (m.person, if worked { word.good } else { word.bad })
        })
        .collect();
    let before = group.support(w) as u8;
    for &(person, by) in &heard {
        shift(&mut sim.world, person, by.into(), by.into());
    }
    sim.world.seats[club.index()].met = today;
    Meeting {
        convinced: heard.iter().filter(|(_, by)| *by > 0).count() as u8,
        of: heard.len() as u8,
        support: [before, group.support(&sim.world) as u8],
    }
}

/// Keeps a player out of the team. His countrymen abroad take it badly, and so does everyone when
/// he leads them. Returns how many do.
pub(crate) fn set_aside(sim: &mut Simulation, club: ClubId, person: PersonId) -> u8 {
    let w = &sim.world;
    let rules = w.rules.life.words.aside;
    let group = Group::new(w, club, w.meta.today);
    let (country, nation) = (group.squad.nation, w.persons[person.index()].nation);
    let leader = group.mates.iter().any(|m| m.person == person && m.leader);
    let upset: Vec<(PersonId, i8)> = (group.mates.iter())
        .filter(|m| m.person != person)
        .filter_map(|m| {
            let friend = nation != country && w.persons[m.person.index()].nation == nation;
            match (friend, leader) {
                (true, _) => Some((m.person, rules.friends)),
                (false, true) => Some((m.person, rules.group)),
                _ => None,
            }
        })
        .collect();
    let w = &mut sim.world;
    feel(w, person, Cause::SetAside, rules.player);
    for &(friend, by) in &upset {
        feel(w, friend, Cause::Friend, by);
    }
    upset.len() as u8
}

pub(crate) fn take_back(sim: &mut Simulation, person: PersonId) {
    let by = sim.world.rules.life.words.aside.back;
    sim.world.drop_episodes(person, Cause::SetAside);
    feel(&mut sim.world, person, Cause::TakenBack, by);
}

/// What a match makes of a promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    Counting(Pledge),
    Kept,
    Broken,
    /// Nobody can hold him to it.
    Void,
}

/// `minutes` he has just played; `could` tells whether he was neither hurt nor suspended.
pub(crate) fn settle(w: &World, p: &Promise, on: Date, minutes: u16, could: bool) -> Settled {
    let rules = &w.rules.life.words.promise;
    let over = on >= p.until;
    match p.pledge {
        Pledge::Leave if over => Settled::Broken,
        Pledge::Leave => Settled::Counting(p.pledge),
        Pledge::PlayingTime { share, played, of } => {
            let counts = could || minutes > 0;
            let played = played + minutes;
            let of = of + if counts { 90 } else { 0 };
            if !over {
                return Settled::Counting(Pledge::PlayingTime { share, played, of });
            }
            if of < JUDGED {
                return Settled::Void;
            }
            let had = u32::from(played) * 100 / u32::from(of);
            if had + u32::from(rules.slack) >= share.into() {
                Settled::Kept
            } else {
                Settled::Broken
            }
        }
    }
}

/// Writes down what became of the promises made to a player, one after the other.
pub(crate) fn write_down(w: &mut World, person: PersonId, settled: &[Settled]) {
    let rules = w.rules.life.words.promise;
    for (p, s) in w.promises_of_mut(person).iter_mut().zip(settled) {
        if let Settled::Counting(pledge) = s {
            p.pledge = *pledge;
        }
    }
    if settled.iter().all(|s| matches!(s, Settled::Counting(_))) {
        return;
    }
    let mut each = settled.iter();
    w.promises
        .retain(|p| p.person != person || matches!(each.next(), None | Some(Settled::Counting(_))));
    w.drop_episodes(person, Cause::PromiseMade);
    for s in settled {
        match s {
            Settled::Kept => feel(w, person, Cause::PromiseKept, rules.kept),
            Settled::Broken => feel(w, person, Cause::PromiseBroken, rules.broken),
            Settled::Counting(_) | Settled::Void => {}
        }
    }
}

/// What a coach run by the computer does about his dressing room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Talk(PersonId, Say),
    Gather(Tell),
}

/// He gathers a group that splits, and receives the most influential of the unhappy players.
pub(crate) fn react(w: &World, group: &Group, minds: &[Mind]) -> Option<Act> {
    let (rules, seat) = (&w.rules.life.words, w.seat(group.club));
    let today = w.meta.today;
    let rested = today.days() - seat.met.days() >= i32::from(rules.meeting_again);
    if rested && group.support(w) < rules.worried[1].into() {
        return Some(Act::Gather(if seat.form < POOR {
            Tell::Calm
        } else {
            Tell::Encourage
        }));
    }
    let sad = |m: &&Mind| {
        w.persons[m.person.index()].mood < rules.worried[0] && talked_lately(w, m.person) == 0
    };
    let m = (minds.iter().filter(sad)).max_by_key(|m| (m.influence, Reverse(m.person)))?;
    let mate = group.mates.iter().find(|o| o.person == m.person)?;
    let benched = m.mood.playing_time <= BENCHED && mate.status != Status::Surplus;
    let what = if benched && w.promises_of(m.person).is_empty() {
        Say::PromiseTime
    } else {
        Say::Reassure
    };
    Some(Act::Talk(m.person, what))
}

/// A player joins a club, for good or on loan: he starts afresh.
pub(crate) fn join(w: &mut World, person: PersonId) {
    w.episodes.retain(|e| e.person != person);
    w.promises.retain(|p| p.person != person);
    let base = &w.rules.life;
    let (mood, trust) = (base.mood.base, base.trust.base);
    let p = &mut w.persons[person.index()];
    (p.mood, p.trust) = (mood, trust);
}

/// A new coach finds players who forget most of what they thought of the last one.
pub(crate) fn turn_page(w: &mut World, club: ClubId, coach: PersonId) {
    let rules = &w.rules.life.trust;
    let (base, kept) = (i32::from(rules.base), i32::from(rules.kept));
    let on = w.meta.today;
    let squad: Vec<PersonId> = (w.squad_at(w.senior_team(club), on))
        .filter(|p| w.persons[p.index()].is_player())
        .collect();
    for person in squad {
        let p = &mut w.persons[person.index()];
        p.trust = (base + (i32::from(p.trust) - base) * kept / 1_000) as u8;
        w.drop_episodes(person, Cause::SetAside);
        w.drop_episodes(person, Cause::PromiseMade);
        w.drop_episodes(person, Cause::PromiseBroken);
    }
    w.promises.retain(|p| p.coach != coach);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_game;
    use crate::test_support::rules;
    use ofm_world::{GenParams, WorldSize, from_bytes, to_bytes};

    const CLUB: ClubId = ClubId(0);

    fn season() -> Simulation {
        static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
            let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
            sim.advance_until(Date::from_ymd(2026, 9, 10).unwrap());
            let mut w = sim.into_world();
            // nothing said yet
            (w.episodes, w.promises) = (Vec::new(), Vec::new());
            w
        });
        Simulation::new(WORLD.clone())
    }

    /// The most influential players of the club, those who are fit first.
    fn leaders(sim: &Simulation) -> Vec<PersonId> {
        let w = sim.world();
        let group = Group::new(w, CLUB, w.meta.today);
        let mut all: Vec<_> = group.mates.iter().filter(|m| m.leader).collect();
        all.sort_by_key(|m| {
            (
                w.persons[m.person.index()].fit_from > w.meta.today,
                m.person,
            )
        });
        all.into_iter().map(|m| m.person).collect()
    }

    fn promise(w: &World, played: u16, of: u16) -> Promise {
        Promise {
            person: PersonId(0),
            coach: PersonId(1),
            on: w.meta.today.add_days(-80),
            until: w.meta.today,
            pledge: Pledge::PlayingTime {
                share: 45,
                played,
                of,
            },
        }
    }

    #[test]
    fn a_promise_is_judged_on_the_minutes_he_could_have_played() {
        let sim = season();
        let (w, today) = (sim.world(), sim.world().meta.today);
        let judged =
            |played, of, minutes, could| settle(w, &promise(w, played, of), today, minutes, could);
        assert_eq!(judged(300, 630, 90, true), Settled::Kept);
        assert_eq!(judged(100, 630, 0, true), Settled::Broken);
        // hurt all along: nobody can hold his coach to it
        assert_eq!(judged(0, 270, 0, false), Settled::Void);
        // the matches he missed injured do not count
        assert_eq!(judged(180, 450, 0, false), Settled::Kept);
        let before = settle(w, &promise(w, 90, 180), today.add_days(-1), 0, false);
        let pledge = promise(w, 90, 180).pledge;
        assert_eq!(before, Settled::Counting(pledge));
        let exit = Promise {
            pledge: Pledge::Leave,
            ..promise(w, 0, 0)
        };
        assert_eq!(settle(w, &exit, today, 0, true), Settled::Broken);
    }

    #[test]
    fn a_kept_promise_pleases_and_a_broken_one_hurts_far_more() {
        let after = |settled: Settled| {
            let mut sim = season();
            let person = leaders(&sim)[0];
            sim.world.persons[person.index()].trust = 50;
            say(&mut sim, CLUB, person, Say::PromiseTime);
            assert_eq!(sim.world.promises_of(person).len(), 1);
            assert!(sim.world.has_episode(person, Cause::PromiseMade));
            let trust = i32::from(sim.world.persons[person.index()].trust);
            assert!(trust > 50);
            write_down(&mut sim.world, person, &[settled]);
            assert!(sim.world.promises_of(person).is_empty());
            assert!(!sim.world.has_episode(person, Cause::PromiseMade));
            i32::from(sim.world.persons[person.index()].trust) - trust
        };
        let (kept, broken) = (after(Settled::Kept), after(Settled::Broken));
        assert!(kept > 0 && broken < -2 * kept, "{kept} et {broken}");
        assert_eq!(after(Settled::Void), 0);
    }

    #[test]
    fn a_player_set_aside_never_plays_and_the_group_resents_it() {
        let mut sim = season();
        let leader = leaders(&sim)[0];
        let mood = |sim: &Simulation, p: PersonId| sim.world().persons[p.index()].mood;
        let before = (mood(&sim, leader), mood(&sim, leaders(&sim)[1]));
        let upset = set_aside(&mut sim, CLUB, leader);
        assert!(upset >= 20, "{upset} coéquipiers");
        assert!(mood(&sim, leader) + 25 <= before.0 && mood(&sim, leaders(&sim)[1]) < before.1);
        let today = sim.world().meta.today;
        sim.advance_until(today.add_days(28));
        let played = (sim.world().sheets.iter())
            .filter(|s| sim.world().fixtures[s.fixture.index()].date >= today)
            .flat_map(|s| &s.teams)
            .any(|t| t.players().contains(&leader));
        assert!(!played, "il joue alors qu'il est à l'écart");
        take_back(&mut sim, leader);
        assert!(!sim.world().has_episode(leader, Cause::SetAside));
        assert_eq!(sim.world().validate(), Ok(()));
        let saved = from_bytes(&to_bytes(sim.world())).unwrap();
        assert!(&saved == sim.world());
    }

    #[test]
    fn words_carry_when_the_facts_and_the_trust_are_there() {
        let mut sim = season();
        let person = leaders(&sim)[0];
        let word = rules().life.words.criticise;
        let chances = |sim: &Simulation, deserved| {
            let w = sim.world();
            odds(
                w,
                &Group::new(w, CLUB, w.meta.today),
                person,
                word,
                deserved,
                -1,
            )
        };
        let fair = chances(&sim, 1);
        assert!(fair > chances(&sim, -1) + 30);
        sim.world.persons[person.index()].trust = 5;
        assert!(chances(&sim, 1) < fair);
        for p in &mut sim.world.persons {
            p.trust = 10;
        }
        assert_eq!(chances(&sim, -1), 3); // the dressing room is lost: nobody listens
    }

    #[test]
    fn a_meeting_moves_everyone_and_a_player_is_not_received_twice_in_a_row() {
        let mut sim = season();
        let person = leaders(&sim)[0];
        assert_eq!(talked_lately(sim.world(), person), 0);
        let heard = say(&mut sim, CLUB, person, Say::Praise);
        assert_eq!(heard.worked, heard.by > 0);
        assert_eq!(talked_lately(sim.world(), person), 14);
        let meeting = tell(&mut sim, CLUB, Tell::Encourage);
        assert!(meeting.of >= 20 && meeting.convinced > 0);
        let [before, after] = meeting.support;
        assert_eq!(after > before, meeting.convinced * 8 > meeting.of * 3);
        assert_eq!(sim.world().seat(CLUB).met, sim.world().meta.today);
    }

    #[test]
    fn a_borrowed_player_goes_home_without_the_grudges_of_his_loan() {
        let mut sim = season();
        let w = sim.world();
        let today = w.meta.today;
        let loan = (w.contracts.iter())
            .position(|c| c.kind == ofm_world::ContractKind::Loan && c.end > today)
            .map(ofm_world::ContractId::from_index)
            .expect("a loan");
        let (club, person) = (w.club_of(loan), w.contracts[loan.index()].person);
        set_aside(&mut sim, club, person);
        crate::market::cut(&mut sim, loan, today.add_days(1));
        sim.advance_until(today.add_days(2));
        let w = sim.world();
        assert_eq!(w.loan_of(person, w.meta.today), None);
        assert!(!w.has_episode(person, Cause::SetAside));
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn a_player_who_changes_club_starts_afresh() {
        let mut sim = season();
        let person = leaders(&sim)[0];
        set_aside(&mut sim, CLUB, person);
        say(&mut sim, CLUB, person, Say::PromiseExit);
        join(&mut sim.world, person);
        let w = sim.world();
        assert!(w.episodes_of(person).is_empty() && w.promises_of(person).is_empty());
        assert_eq!(w.persons[person.index()].mood, w.rules.life.mood.base);
        // the others remember
        assert!(!w.episodes.is_empty());
    }
}
