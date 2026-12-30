//! What the teams do between their matches: the week a coach run by the computer plans, and what
//! his staff is worth.

use ofm_core::Date;
use ofm_rules::{Family, WeekKind, WeekPlan, Weeks};
use ofm_world::{ClubId, Job, Regime, TeamId, World};

/// Weeks looked at when players are reviewed.
const WEEKS: usize = 4;
/// Days before its next match when a team starts to train again after the holidays.
const PREPARATION: i32 = 42;
/// Days between two matches that make a new preparation worth while.
const LONG_BREAK: i32 = 35;
/// A fixture is dated less than this many days after it is created, and fixtures are created in
/// order: once one is this much older than a day, so are all the earlier ones.
pub(crate) const OLD_DAYS: i32 = 400;

/// The first day of the week of `day`.
fn monday(day: Date) -> Date {
    day.add_days(-i32::from(day.weekday().index()))
}

/// What the week of `day` is like for a team, and how many matches it plays.
pub fn week_of(w: &World, team: TeamId, day: Date) -> (WeekKind, u8) {
    let (start, end) = (monday(day), monday(day).add_days(7));
    let (mut matches, mut before, mut after) = (0, None, None);
    let known = (w.fixtures_of_team(team).iter().rev())
        .map(|f| w.fixtures[f.index()].date)
        .take_while(|d| start.days() - d.days() < OLD_DAYS);
    for date in known {
        if date < start {
            before = before.max(Some(date));
        } else if date < end {
            matches += 1;
        } else if after.is_none_or(|a| date < a) {
            after = Some(date);
        }
    }
    let kind = match matches {
        0 => match after.map(|a| a.days() - start.days()) {
            Some(ahead) if ahead <= PREPARATION => {
                let gap = before.map_or(i32::MAX, |b| ahead + start.days() - b.days());
                if gap >= LONG_BREAK {
                    WeekKind::Preparation
                } else {
                    WeekKind::Free
                }
            }
            _ => WeekKind::Holiday,
        },
        1 => WeekKind::Single,
        2 => WeekKind::Double,
        _ => WeekKind::Crowded,
    };
    (kind, matches)
}

/// What a team does in the week of `day`: as the human who coaches it decided before that week, or as
/// its staff does.
pub fn week_plan(w: &World, team: TeamId, day: Date) -> (WeekKind, WeekPlan) {
    let (kind, _) = week_of(w, team, day);
    let usual = *w.rules.development.training.week(kind);
    let own = || {
        let place = WeekKind::PLANNED.iter().position(|k| *k == kind)?;
        let manager = w.manager_of(w.teams[team.index()].club())?;
        let regimes = &w.managers[manager].regimes;
        let regime = regimes.iter().rfind(|r| r.from <= day)?;
        Some(regime.weeks?[place])
    };
    (kind, own().unwrap_or(usual))
}

/// The next Monday, when what is decided today starts.
pub fn next_week(day: Date) -> Date {
    monday(day).add_days(7)
}

/// A human changes the weeks of his team from the next one on.
pub(crate) fn decide(w: &mut World, manager: usize, weeks: Option<Weeks>) {
    let today = w.meta.today;
    let from = next_week(today);
    let regimes = &mut w.managers[manager].regimes;
    regimes.retain(|r| r.from < from);
    regimes.push(Regime { from, weeks });
    // the one in force when the work that still counts began, and those since
    let counts = monday(today).add_days(-7 * (WEEKS as i32 - 1));
    let old = regimes.partition_point(|r| r.from <= counts);
    regimes.drain(..old.saturating_sub(1));
}

/// What the last weeks of a team brought to each family of attributes, in thousandths of an
/// ordinary week, up to the one of `day`.
pub(crate) fn gains(w: &World, team: TeamId, day: Date) -> [i64; Family::COUNT] {
    let rules = &w.rules.development.training;
    let mut sums = [0; Family::COUNT];
    for back in 0..WEEKS as i32 {
        let (_, plan) = week_plan(w, team, day.add_days(-7 * back));
        for (sum, family) in sums.iter_mut().zip(Family::ALL) {
            *sum += rules.gain(&plan, family);
        }
    }
    sums.map(|sum| sum / WEEKS as i64)
}

/// Skill of each member of the staff of a club, in the order of `Job::ALL`; 1 for an empty place, but
/// that of the coach, whom the one of the academy stands in for.
pub(crate) fn staff(w: &World, club: ClubId) -> [i64; Job::ALL.len()] {
    let mut skills = [1; Job::ALL.len()];
    let (mut missing, mut coached) = (skills.len(), false);
    for c in w.contracts_of_team(w.senior_team(club)) {
        let c = &w.contracts[c.index()];
        let p = &w.persons[c.person.index()];
        if let ofm_world::Role::Staff(job) = p.role
            && c.start <= w.meta.today
            && w.meta.today <= c.end
        {
            skills[job as usize] = p.skill.into();
            coached |= job == Job::HeadCoach;
            missing -= 1;
            if missing == 0 {
                break; // they signed first: the players who came since are not read
            }
        }
    }
    let (coach, youth) = (Job::HeadCoach as usize, Job::YouthCoach as usize);
    if missing > 0 && !coached {
        let lacks = i64::from(w.rules.life.coaches.interim);
        skills[coach] = (skills[youth] - lacks).max(1);
    }
    skills
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{demo, rules};
    use crate::{Simulation, new_game};
    use ofm_world::{EditionId, Fixture, GenParams, StadiumId, WorldSize};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn a_human_changes_the_weeks_to_come_and_not_those_gone_by() {
        // a match every Saturday; the review falls on a Monday
        let mondays = d(2026, 9, 7);
        let days: Vec<Date> = (0..12).map(|i| mondays.add_days(5 + 7 * i)).collect();
        let (mut w, team) = playing(&days);
        let club = w.teams[team.index()].club();
        w.meta.today = mondays.add_days(30); // a Wednesday
        let (coach, _) = w.head_coach(club, w.meta.today).unwrap();
        w.managers.push(ofm_world::Manager::new(coach));
        let now = w.meta.today;
        let usual = gains(&w, team, now);
        let hard = WeekPlan {
            programmes: [ofm_rules::Programme::Physical; 3],
            intensity: ofm_rules::Intensity::Hard,
        };
        decide(&mut w, 0, Some([hard; 5]));
        // this week and the past ones are what they were
        assert_eq!(gains(&w, team, now), usual);
        assert_eq!(next_week(now), mondays.add_days(35));
        let physical = |day| gains(&w, team, day)[Family::Physical as usize];
        let steps: Vec<i64> = (0..6).map(|i| physical(now.add_days(7 * i))).collect();
        assert!(steps[..5].is_sorted_by(|a, b| a < b) && steps[4] == steps[5]);
        assert_eq!(
            week_plan(&w, team, next_week(now)),
            (WeekKind::Single, hard)
        );
        // changed again the same week: the last word counts; left to the staff, all is as usual
        decide(&mut w, 0, None);
        assert_eq!(w.managers[0].regimes.len(), 1);
        assert_eq!(gains(&w, team, now.add_days(28)), usual);
        // old regimes are forgotten once their work no longer counts
        for i in 0..8 {
            w.meta.today = now.add_days(7 * i);
            decide(&mut w, 0, (i % 2 == 0).then_some([hard; 5]));
        }
        assert_eq!(w.managers[0].regimes.len(), WEEKS + 1);
        // holidays are holidays
        assert_eq!(week_plan(&w, team, d(2027, 6, 15)).0, WeekKind::Holiday);
        assert_eq!(
            week_plan(&w, team, d(2027, 6, 15)).1.programmes,
            [ofm_rules::Programme::Rest; 3]
        );
    }

    /// A world whose first team plays on these days only.
    fn playing(days: &[Date]) -> (World, TeamId) {
        let mut w = demo();
        w.fixtures.clear();
        w.rebuild_indexes();
        for &date in days {
            w.add_fixture(Fixture {
                edition: EditionId(0),
                round: 1,
                leg: 1,
                date,
                home: TeamId(0),
                away: TeamId(2),
                venue: StadiumId(0),
                score: None,
                moved_from: None,
            });
        }
        (w, TeamId(0))
    }

    #[test]
    fn a_week_follows_the_matches_of_the_team() {
        // Mondays: 3 and 31 August, 7, 14, 21 and 28 September 2026
        let days = [
            d(2026, 8, 15),
            d(2026, 8, 31),
            d(2026, 9, 7),
            d(2026, 9, 13),
            d(2026, 9, 15),
            d(2026, 9, 18),
            d(2026, 9, 20),
            d(2026, 10, 3),
            d(2027, 1, 20),
        ];
        let (w, team) = playing(&days);
        let week = |y, m, day| week_of(&w, team, d(y, m, day));
        assert_eq!(week(2026, 6, 20), (WeekKind::Holiday, 0));
        assert_eq!(week(2026, 7, 3), (WeekKind::Holiday, 0));
        assert_eq!(week(2026, 7, 6), (WeekKind::Preparation, 0));
        assert_eq!(week(2026, 8, 9), (WeekKind::Preparation, 0));
        assert_eq!(week(2026, 8, 25), (WeekKind::Free, 0));
        assert_eq!(week(2026, 9, 6), (WeekKind::Single, 1));
        assert_eq!(week(2026, 9, 10), (WeekKind::Double, 2));
        assert_eq!(week(2026, 9, 14), (WeekKind::Crowded, 3));
        assert_eq!(week(2026, 10, 12), (WeekKind::Holiday, 0));
        assert_eq!(week(2027, 1, 12), (WeekKind::Preparation, 0));
        assert_eq!(week(2027, 2, 1), (WeekKind::Holiday, 0));
        // another team has nothing to do
        assert_eq!(week_of(&w, TeamId(4), days[1]), (WeekKind::Holiday, 0));
    }

    #[test]
    fn a_preparation_builds_the_body_and_the_holidays_nothing() {
        let (w, team) = playing(&[d(2026, 8, 15), d(2026, 8, 22)]);
        let gain = |family: Family, on| gains(&w, team, on)[family as usize];
        let ready = d(2026, 8, 9);
        assert!(gain(Family::Physical, ready) > gain(Family::Technical, ready));
        assert!(gain(Family::Physical, ready) > 2 * gain(Family::Physical, d(2026, 6, 20)));
    }

    #[test]
    fn a_real_season_has_every_kind_of_week() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_until(d(2027, 6, 20));
        let w = Simulation::into_world(sim);
        let team = w.senior_team(ClubId(0));
        let mut count = [0; 6];
        for week in 0..50 {
            count[week_of(&w, team, d(2026, 7, 6).add_days(7 * week)).0 as usize] += 1;
        }
        let [holiday, preparation, _, single, double, _] = count;
        assert!((3..=8).contains(&holiday), "{count:?}");
        assert!((3..=8).contains(&preparation), "{count:?}");
        assert!(single > 15 && double < 10, "{count:?}");
    }

    #[test]
    fn the_staff_of_a_club_is_found_by_job() {
        let mut w = demo();
        let (club, team) = (ClubId(1), w.senior_team(ClubId(1)));
        let found = staff(&w, club);
        assert!(found.iter().all(|s| (1..=20).contains(s)));
        let doctor = (w.contracts_of_team(team).iter())
            .map(|c| w.contracts[c.index()].person)
            .find(|p| w.persons[p.index()].role == ofm_world::Role::Staff(Job::Doctor))
            .unwrap();
        w.persons[doctor.index()].skill = 19;
        assert_eq!(staff(&w, club)[Job::Doctor as usize], 19);
        w.persons[doctor.index()].role = ofm_world::Role::Agent;
        assert_eq!(staff(&w, club)[Job::Doctor as usize], 1);
    }
}
