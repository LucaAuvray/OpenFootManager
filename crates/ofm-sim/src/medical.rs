//! How matches weigh on players, how likely they are to get hurt, and the injuries of training.

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{InjuryCause, LoadRules, RuleSet};
use ofm_world::{ClubId, FixtureId, Hurt, Job, Person, PersonId, TeamId, World};

use crate::training::{staff, week_of, week_plan};
use crate::{Simulation, in_parallel};

/// Bounds of a risk, in per cent of the usual one.
const RISK: (i64, i64) = (30, 250);
/// Risks are known to this many per cent: written on every match sheet, they stay small.
const RISK_STEP: i64 = 10;
/// How wrong doctors may be about the time an injury takes, in thousandths.
const MISTAKEN: i32 = 250;
/// Fewest days a team trains in a week.
const TRAINING_DAYS: i64 = 3;
/// More players than any squad: what bounds the injuries of a day before a squad is read.
const LARGEST_SQUAD: i64 = 40;

/// What sets a player apart, all his career.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Character {
    /// Months his body is ahead of his age.
    pub ahead: i32,
    /// Share of the training he turns to good account, in thousandths.
    pub earnest: i64,
    /// His risk of injury, in thousandths of the usual one.
    pub frail: i64,
    /// Which way, and how far, clubs misjudge what he may become: from -1 000 to 1 000.
    pub misjudged: i64,
    /// How badly he takes to be told off, from -100 to 100.
    pub pride: i32,
}

/// Derived from the seed of the game: nothing to save.
pub fn character(w: &World, person: PersonId) -> Character {
    let rules = &w.rules.development.character;
    let mut rng = Rng::substream(w.meta.seed, Stream::Character, u64::from(person.0));
    let mut around = |most: i32| rng.range(-most, most);
    Character {
        ahead: around(rules.early_or_late.into()),
        earnest: 1_000 + i64::from(around(rules.earnest.into())),
        frail: 1_000 + i64::from(around(rules.frail.into())),
        misjudged: around(1_000).into(),
        pride: around(100),
    }
}

/// The matches of the last weeks as they weigh on a player on `on`, in hundredths of a match.
pub fn load_at(person: &Person, on: Date, rules: &LoadRules) -> u16 {
    rules.after(person.load, on.days() - person.played_on.days())
}

/// Back from a long absence, a player is short of rhythm: for a few weeks, or until he plays.
pub(crate) fn comes_back(person: &Person, on: Date, rules: &RuleSet) -> bool {
    let medical = &rules.development.medical;
    let since = on.days() - person.fit_from.days();
    person.ailment > 0
        && (0..i32::from(medical.comeback_days)).contains(&since)
        && person.fit_from.days() - person.played_on.days() > i32::from(medical.long_absence)
}

/// The injury that may come back, as `Person::ailment` numbers it; 0 for none.
pub(crate) fn weak_spot(person: &Person, on: Date, rules: &RuleSet) -> u8 {
    let since = on.days() - person.fit_from.days();
    let threatens = (0..i32::from(rules.development.medical.relapse_days)).contains(&since);
    if threatens { person.ailment } else { 0 }
}

/// What the doctor and the fitness coach of a club do for the risk, in thousandths.
pub(crate) fn care(w: &World, club: ClubId) -> i64 {
    let skills = staff(w, club);
    let mean = (skills[Job::Doctor as usize] + skills[Job::FitnessCoach as usize] + 1) / 2;
    w.rules.development.medical.staff.at(mean)
}

/// Risk of injury of a player on `on`, in per cent of the usual one; `care` is that of his club.
pub(crate) fn risk(w: &World, person: PersonId, on: Date, care: i64) -> u8 {
    let (p, rules) = (&w.persons[person.index()], &w.rules.development);
    let load = i64::from(load_at(p, on, &rules.load));
    let relapse = if weak_spot(p, on, &w.rules) > 0 {
        i64::from(rules.medical.relapse_risk)
    } else {
        1_000
    };
    let mut risk = 100 * 1_000;
    for factor in [
        character(w, person).frail,
        rules.medical.age.at(p.birth.age_on(on).into()),
        rules.load.risk.at(load),
        relapse,
        care,
    ] {
        risk = risk * factor / 1_000;
    }
    let whole = (risk / 1_000 + RISK_STEP / 2) / RISK_STEP * RISK_STEP;
    whole.clamp(RISK.0, RISK.1) as u8
}

/// Risk of injury of a player today, in per cent of the usual one.
pub fn injury_risk(w: &World, person: PersonId) -> u8 {
    let today = w.meta.today;
    let contract = (w.loan_of(person, today)).or_else(|| w.owner_contract(person, today));
    let care = contract.map_or(1_000, |c| care(w, w.club_of(c)));
    risk(w, person, today, care)
}

/// When the doctors expect a player back, `None` if he is fit: the longer he is out, the further
/// they may be from the truth.
pub fn expected_return(w: &World, person: PersonId) -> Option<Date> {
    let today = w.meta.today;
    let back = w.persons[person.index()].fit_from;
    let left = back.days() - today.days();
    if left <= 0 {
        return None;
    }
    let key = 1 << 47 | (back.days() as u64 & 0xFFFF) << 28 | u64::from(person.0);
    let mut rng = Rng::substream(w.meta.seed, Stream::Character, key);
    let seen = left * (1_000 + rng.range(-MISTAKEN, MISTAKEN)) / 1_000;
    Some(today.add_days(seen.max(1)))
}

/// The training of the day, for the senior teams that do not play: at most one injury a team.
// shortcut: the academies train without injuries, since nobody would see them; to change with
// youth competitions
pub(crate) fn train(sim: &mut Simulation, played: &[FixtureId]) {
    let w = &sim.world;
    let today = w.meta.today;
    let mut plays = vec![false; w.teams.len()];
    for f in played {
        let fx = &w.fixtures[f.index()];
        plays[fx.home.index()] = true;
        plays[fx.away.index()] = true;
    }
    let hurt = in_parallel(
        sim.threads,
        w.clubs.len(),
        || (),
        |(), c| {
            let club = ClubId::from_index(c);
            let team = w.senior_team(club);
            if plays[team.index()] {
                return None;
            }
            hurt_in_training(w, club, team, today)
        },
    );
    for (person, row, days) in hurt.into_iter().flatten() {
        keep_out(&mut sim.world.persons[person.index()], today, row, days);
    }
}

/// A player is hurt on `on`: he cannot play for `days`, unless he was out for longer already.
pub(crate) fn keep_out(p: &mut Person, on: Date, row: usize, days: u16) {
    let back = on.add_days(1 + i32::from(days));
    if back > p.fit_from {
        p.fit_from = back;
        p.ailment = row as u8 + 1;
    }
}

/// Every human learns who of his players was hurt today.
pub(crate) fn admit(w: &mut World) {
    let today = w.meta.today;
    let recent = today.add_days(-i32::from(w.rules.news.days));
    for m in 0..w.managers.len() {
        let mut known = std::mem::take(&mut w.managers[m].infirmary);
        known.retain(|h| h.until > today || h.on >= recent);
        if let Some(job) = w.owner_contract(w.managers[m].person, today) {
            let arrives = w.contracts[job.index()].start == today;
            let on = if arrives { Date::default() } else { today };
            for person in w.squad_at(w.senior_team(w.club_of(job)), today) {
                let until = w.persons[person.index()].fit_from;
                if until > today && !known.iter().any(|h| (h.person, h.until) == (person, until)) {
                    known.push(Hurt { on, person, until });
                }
            }
        }
        w.managers[m].infirmary = known;
    }
}

/// Who is hurt today, his injury and how long he is out.
fn hurt_in_training(
    w: &World,
    club: ClubId,
    team: TeamId,
    today: Date,
) -> Option<(PersonId, usize, u16)> {
    let (rules, medical) = (&w.rules.development.training, &w.rules.development.medical);
    let key = u64::from(team.0) << 20 | (today.days() as u64 & 0xF_FFFF);
    let mut rng = Rng::substream(w.meta.seed, Stream::Training, key);
    let mut draw = (rng.next_u64() % 1_000_000_000_000) as i64;
    let (_, matches) = week_of(w, team, today);
    let plan = &week_plan(w, team, today).1;
    let days = (7 - i64::from(matches)).max(TRAINING_DAYS);
    let intensity = i64::from(rules.intensity(plan.intensity).risk);
    // odds that a player is hurt, for each per cent of risk, in units of 1 / 10^12: `training` is
    // for a million hours, hours are in tenths, the intensity in thousandths
    let usual = i64::from(medical.training) * rules.hours(plan) * intensity / days;
    // most days, no squad could be unlucky enough: it is not read
    if draw >= usual.saturating_mul(LARGEST_SQUAD * RISK.1) {
        return None;
    }
    let care = care(w, club);
    for person in w.squad_at(team, today) {
        let p = &w.persons[person.index()];
        if !p.is_player() || p.fit_from > today || w.away_with(person, today).is_some() {
            continue;
        }
        draw -= usual * i64::from(risk(w, person, today, care));
        if draw < 0 {
            let weak = usize::from(weak_spot(p, today, &w.rules)).checked_sub(1);
            let below = |n| rng.below(n);
            let (row, days) = (w.rules.matches).draw_ailment(InjuryCause::Training, weak, below);
            return Some((person, row, days));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{demo, rules};
    use crate::{energy_at, new_game};
    use ofm_rules::AilmentKind;
    use ofm_world::{GenParams, WorldSize};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// Plays `count` full matches, one every `every` days; the day of the last one.
    fn play(p: &mut Person, count: i32, every: i32, rules: &RuleSet) -> Date {
        let mut day = d(2026, 9, 1);
        for _ in 0..count {
            day = day.add_days(every);
            p.load = load_at(p, day, &rules.development.load) + 100;
            (p.energy, p.played_on) = (700, day);
        }
        day
    }

    #[test]
    fn two_matches_a_week_leave_a_player_tired_and_fragile() {
        let rules = rules();
        let mut w = demo();
        let id = w.squad_at(TeamId(0), w.meta.today).next().unwrap();
        let state = |w: &mut World, every: i32| {
            let last = play(&mut w.persons[id.index()], 12, every, &rules);
            let next = last.add_days(every);
            (
                energy_at(&w.persons[id.index()], next, &rules),
                risk(w, id, next, 1_000),
            )
        };
        let (rested, usual) = state(&mut w, 7);
        let (tired, high) = state(&mut w, 3);
        assert!(rested > 970 && tired < 930, "{rested} {tired}");
        assert!(f64::from(high) > 1.2 * f64::from(usual), "{usual} {high}");
    }

    #[test]
    fn a_player_comes_back_short_of_rhythm_and_may_relapse() {
        let rules = rules();
        let mut w = demo();
        let id = w.squad_at(TeamId(0), w.meta.today).next().unwrap();
        let p = &mut w.persons[id.index()];
        let back = d(2026, 11, 1);
        p.played_on = d(2026, 9, 1);
        keep_out(p, d(2026, 9, 1), 4, 60);
        assert_eq!((p.fit_from, p.last_ailment()), (back, Some(4)));
        // a knock meanwhile changes nothing
        keep_out(p, d(2026, 9, 20), 0, 3);
        assert_eq!((p.fit_from, p.last_ailment()), (back, Some(4)));
        let energy = |p: &Person, days| energy_at(p, back.add_days(days), &rules);
        let bridled = rules.development.medical.comeback_energy;
        assert_eq!(
            (energy(p, 0), energy(p, 27), energy(p, 28)),
            (bridled, bridled, 1_000)
        );
        assert_eq!(weak_spot(p, back.add_days(-1), &rules), 0, "encore blessé");
        assert_eq!(
            (
                weak_spot(p, back, &rules),
                weak_spot(p, back.add_days(60), &rules)
            ),
            (5, 0)
        );
        // his first match puts him back in the rhythm
        (p.energy, p.played_on) = (700, back.add_days(1));
        assert!(energy(p, 14) > 950);
        assert!(risk(&w, id, back, 1_000) > risk(&w, id, back.add_days(60), 1_000));
        // a short absence costs nothing
        let p = &mut w.persons[id.index()];
        p.played_on = back.add_days(-10);
        assert!(!comes_back(p, back, &rules));
    }

    #[test]
    fn care_and_age_change_the_risk() {
        let w = demo();
        let all: Vec<PersonId> = (0..w.clubs.len())
            .flat_map(|c| w.squad_at(w.senior_team(ClubId::from_index(c)), w.meta.today))
            .filter(|p| w.persons[p.index()].is_player())
            .collect();
        let mean = |ages: std::ops::RangeInclusive<i32>, care: i64| {
            let risks: Vec<f64> = (all.iter())
                .filter(|p| ages.contains(&w.persons[p.index()].birth.age_on(w.meta.today)))
                .map(|&p| risk(&w, p, w.meta.today, care).into())
                .collect();
            risks.iter().sum::<f64>() / risks.len() as f64
        };
        assert!(mean(17..=40, 850) < 0.95 * mean(17..=40, 1_000));
        assert!(mean(30..=36, 1_000) > 1.2 * mean(17..=22, 1_000));
        assert!((95.0..125.0).contains(&mean(17..=40, 1_000)));
    }

    #[test]
    fn training_hurts_as_often_as_in_real_life() {
        // the summer: no match until August, a preparation, holidays for no one
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 3).unwrap();
        for p in &mut sim.world.persons {
            p.fit_from = Date::default();
        }
        let today = sim.world.meta.today.add_days(14);
        sim.world.meta.today = today;
        let (mut hurt, mut hours, mut wear) = (0.0, 0.0, 0);
        for _ in 0..40 {
            // the same day, drawn again
            sim.world.meta.seed += 1;
            for p in &mut sim.world.persons {
                p.fit_from = Date::default();
            }
            train(&mut sim, &[]);
            let w = &sim.world;
            for p in w.persons.iter().filter(|p| p.fit_from > today) {
                hurt += 1.0;
                let ailment = &w.rules.matches.ailments[p.last_ailment().unwrap()];
                wear += u32::from(ailment.family == AilmentKind::Wear);
            }
            for c in (0..w.clubs.len()).map(ClubId::from_index) {
                let team = w.senior_team(c);
                let (kind, matches) = week_of(w, team, today);
                let rules = &w.rules.development.training;
                let players = w.squad_at(team, today).count() - Job::ALL.len();
                let week = rules.hours(rules.week(kind)) as f64 / 10.0;
                hours += week / f64::from(7 - matches) * players as f64;
            }
        }
        let rate = hurt / hours * 1_000.0;
        println!("{rate:.1} pour 1 000 heures, {hurt} blessures dont {wear} d'usure");
        assert!((3.5..6.0).contains(&rate), "{rate}");
        assert!(f64::from(wear) > 0.15 * hurt);
    }

    #[test]
    fn nobody_trains_on_a_match_day_or_on_holiday() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 3).unwrap();
        sim.world.rules.development.medical.training = 100_000_000;
        let fixture = (0..sim.world.fixtures.len())
            .map(FixtureId::from_index)
            .find(|f| {
                let f = &sim.world.fixtures[f.index()];
                f.score.is_none() && f.date > d(2026, 9, 1)
            })
            .unwrap();
        let fx = &sim.world.fixtures[fixture.index()];
        let (teams, day) = ([fx.home, fx.away], fx.date);
        sim.world.meta.today = day;
        let before = sim.world.clone();
        let hurt_in = |sim: &Simulation, team: TeamId| {
            (before.squad_at(team, day))
                .filter(|p| sim.world.persons[p.index()] != before.persons[p.index()])
                .count()
        };
        train(&mut sim, &[fixture]);
        let all = (0..before.clubs.len()).map(|c| before.senior_team(ClubId::from_index(c)));
        for team in all {
            let expected = usize::from(!teams.contains(&team));
            assert_eq!(hurt_in(&sim, team), expected, "{team:?}");
        }
        // no match is planned any more: the players are away
        sim.world = before.clone();
        sim.world.meta.today = d(2028, 1, 1);
        let world = sim.world.clone();
        train(&mut sim, &[]);
        assert_eq!(sim.world, world);
    }
}
