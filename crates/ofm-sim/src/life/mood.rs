//! What a player feels, and why: how happy he is, what he thinks of his coach, his weight in the
//! group, and how the group stands behind the coach. Every part is worked out again when asked.

use std::cmp::Reverse;

use ofm_core::Date;
use ofm_rules::{Attr, Position};
use ofm_world::{ClubId, Job, PersonId, World};

use crate::development::{playing_share, season_so_far};
use crate::market::{ClubSquad, Status};
use crate::medical::load_at;
use crate::training::staff;

/// Load of the team, in hundredths of a match, from which the last weeks tell who plays.
const ENOUGH: i64 = 200;
/// Days after a return, or an arrival, when a player does not mind the bench.
const PATIENT: i32 = 45;
/// Days in a month of seniority.
const MONTH: i32 = 30;
const MOST_DRIVE: i32 = 3;

/// Points for or against his mood.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoodReasons {
    pub playing_time: i32,
    pub results: i32,
    pub wage: i32,
    /// He is too good for his team.
    pub level: i32,
    pub coach: i32,
    pub events: i32,
}

/// Points for or against the coach.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrustReasons {
    /// What the coach is worth.
    pub coach: i32,
    pub results: i32,
    pub playing_time: i32,
    /// What the leaders think of him.
    pub leaders: i32,
    pub events: i32,
}

/// Everything a player has in mind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mind {
    pub person: PersonId,
    /// Share of the minutes he plays and share he expects, in per cent.
    pub share: i32,
    pub expected: i32,
    /// He is hurt, just back or just arrived: he does not ask to play yet.
    pub patient: bool,
    /// His weekly wage, and what his club pays at his level.
    pub wage: i64,
    pub usual_wage: i64,
    pub influence: i32,
    pub leader: bool,
    pub mood: MoodReasons,
    pub trust: TrustReasons,
    /// Where his mood and his trust are heading, from 0 to 100.
    pub mood_target: u8,
    pub trust_target: u8,
}

/// How a group stands behind its coach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Climate {
    /// The coach has lost the dressing room.
    Lost,
    Split,
    Fair,
    United,
}

pub(crate) struct Mate {
    pub person: PersonId,
    pub status: Status,
    pub weight: i32,
    pub leader: bool,
    /// Months at the club.
    pub months: i32,
}

/// The senior squad of a club as a group of people.
pub(crate) struct Group {
    pub club: ClubId,
    pub on: Date,
    pub squad: ClubSquad,
    pub mates: Vec<Mate>,
    /// Skill of the coach above the level of the squad, in tenths.
    edge: i32,
    level: i32,
    matches: i64,
    /// Load of a player who would have played every match.
    full: i64,
}

impl Group {
    pub fn new(w: &World, club: ClubId, on: Date) -> Group {
        let rules = &w.rules.life.influence;
        let squad = ClubSquad::new(w, club, on);
        let mut mates: Vec<Mate> = (squad.members.iter())
            .map(|m| {
                let p = &w.persons[m.person.index()];
                let status = squad.status(m.person).expect("one of its players");
                let since = on.days() - w.contracts[m.contract.index()].start.days();
                let months = since.max(0) / MONTH;
                let weight = i32::from(p.attr(Attr::Leadership)) * i32::from(rules.leadership) / 10
                    + rules.seniority.at(months.into()) as i32
                    + rules.age.at(p.birth.age_on(on).into()) as i32
                    + i32::from(rules.place[status as usize]);
                Mate {
                    person: m.person,
                    status,
                    weight: weight.max(1),
                    leader: false,
                    months,
                }
            })
            .collect();
        let mut order: Vec<usize> = (0..mates.len()).collect();
        order.sort_unstable_by_key(|&i| (Reverse(mates[i].weight), mates[i].person));
        for &i in order.iter().take(rules.leaders.into()) {
            mates[i].leader = true;
        }
        let level = squad.level();
        let (matches, full) = season_so_far(w, w.senior_team(club), on);
        Group {
            club,
            on,
            edge: staff(w, club)[Job::HeadCoach as usize] as i32 * 10 - level,
            level,
            matches,
            full,
            squad,
            mates,
        }
    }

    /// What the group thinks of its coach, from 0 to 100, each in proportion to his weight.
    pub fn support(&self, w: &World) -> i32 {
        self.opinion(w, |_| true)
    }

    fn opinion(&self, w: &World, of: impl Fn(&Mate) -> bool) -> i32 {
        let (mut sum, mut weights) = (0, 0);
        for m in self.mates.iter().filter(|m| of(m)) {
            sum += i32::from(w.persons[m.person.index()].trust) * m.weight;
            weights += m.weight;
        }
        if weights == 0 {
            return 50;
        }
        sum / weights
    }

    /// What the dressing room adds to the skills of the team, in hundredths of a point.
    pub fn spirit(&self, w: &World) -> i8 {
        let rules = &w.rules.life.support;
        let months: i32 = self.mates.iter().map(|m| m.months).sum();
        let mean = months / (self.mates.len() as i32).max(1);
        (rules.spirit.at(self.support(w).into()) + rules.together.at(mean.into())) as i8
    }

    pub fn mind(&self, w: &World, i: usize) -> Mind {
        let (rules, on) = (&w.rules.life, self.on);
        let (mate, member) = (&self.mates[i], &self.squad.members[i]);
        let person = mate.person;
        let p = &w.persons[person.index()];
        let (form, age) = (i64::from(w.seat(self.club).form), p.birth.age_on(on));

        let mut share = playing_share(w, person, on, self.matches) as i32;
        if self.full >= ENOUGH {
            let load = i64::from(load_at(p, on, &w.rules.development.load));
            share = (share + (load * 100 / self.full).min(100) as i32) / 2;
        }
        // a second goalkeeper knows what he signed for
        let place = match mate.status {
            Status::Rotation if member.position == Position::Goalkeeper => Status::Surplus,
            status => status,
        };
        let expected = i64::from(rules.mood.expected_time[place as usize])
            * rules.mood.patience.at(age.into())
            / 1_000;
        let back = on.days() - p.fit_from.days();
        let patient = (p.fit_from > on || (p.ailment > 0 && back < PATIENT))
            || on.days() - w.contracts[member.contract.index()].start.days() < PATIENT;
        let gap = i64::from(share) - expected;
        let mut playing_time = rules.mood.playing_time.at(gap) as i32;
        if patient {
            playing_time = playing_time.max(0);
        }

        let usual_wage = self.squad.wage(w, member.ability).max(1);
        // the borrower pays a part of it only: the wage is the one his own club signed
        let owned = w.owner_contract(person, on).unwrap_or(member.contract);
        let wage = i64::from(w.contracts[owned.index()].weekly_wage);
        let paid = if member.borrowed {
            0
        } else {
            rules.mood.wage.at((wage - usual_wage) * 100 / usual_wage) as i32
        };
        let memory = rules.words.memory;
        let events: i32 = (w.episodes_of(person).iter())
            .map(|e| e.weight(on, memory))
            .sum();
        let mood = MoodReasons {
            playing_time,
            results: rules.mood.results.at(form) as i32,
            wage: paid,
            level: rules.mood.level.at((member.ability - self.level).into()) as i32,
            coach: (i32::from(p.trust) - 50) * i32::from(rules.mood.coach) / 1_000,
            events,
        };
        let others = self.opinion(w, |m| m.leader && m.person != person);
        let trust = TrustReasons {
            coach: rules.trust.coach.at(self.edge.into()) as i32,
            results: rules.trust.results.at(form) as i32,
            playing_time: playing_time * i32::from(rules.trust.playing_time) / 1_000,
            leaders: (others - 50) * i32::from(rules.trust.leaders) / 1_000,
            events,
        };
        let m = &mood;
        let happy = m.playing_time + m.results + m.wage + m.level + m.coach + m.events;
        let t = &trust;
        let sure = t.coach + t.results + t.playing_time + t.leaders + t.events;
        let target = |base: u8, sum: i32| (i32::from(base) + sum).clamp(0, 100) as u8;
        Mind {
            person,
            share,
            expected: expected as i32,
            patient,
            wage,
            usual_wage,
            influence: mate.weight,
            leader: mate.leader,
            mood,
            trust,
            mood_target: target(rules.mood.base, happy),
            trust_target: target(rules.trust.base, sure),
        }
    }
}

/// Part of the way from `now` to `target`, never standing still short of it.
pub(crate) fn approach(now: u8, target: u8, step: u16) -> u8 {
    let gap = i32::from(target) - i32::from(now);
    let way = (gap.abs() * i32::from(step) + 999) / 1_000;
    (i32::from(now) + gap.signum() * way) as u8
}

/// What the mood of a player adds to his play, in steps.
pub(crate) fn drive(w: &World, person: PersonId) -> i8 {
    let rules = &w.rules.life;
    let above = i32::from(w.persons[person.index()].mood) - i32::from(rules.mood.base);
    (above / i32::from(rules.support.drive)).clamp(-MOST_DRIVE, MOST_DRIVE) as i8
}

pub(crate) fn climate(w: &World, support: i32) -> Climate {
    let rules = &w.rules.life.support;
    match support {
        s if s < rules.lost.into() => Climate::Lost,
        s if s < rules.split.into() => Climate::Split,
        s if s < rules.united.into() => Climate::Fair,
        _ => Climate::United,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_game;
    use crate::test_support::{demo, rules};
    use ofm_world::{Cause, Episode, GenParams, WorldSize};

    const CLUB: ClubId = ClubId(0);

    /// A demo world a few weeks into the season, and its first club.
    fn season() -> World {
        static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
            let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
            sim.advance_until(Date::from_ymd(2026, 10, 20).unwrap());
            sim.into_world()
        });
        WORLD.clone()
    }

    fn key_player(w: &World) -> usize {
        let g = Group::new(w, CLUB, w.meta.today);
        let of = |i: &usize| {
            let m = g.mind(w, *i);
            // neither a boy nor a veteran, who expect less
            g.mates[*i].status == Status::Key && !m.patient && m.expected > 60
        };
        (0..g.mates.len()).find(of).expect("a key player")
    }

    fn mind(w: &World, i: usize) -> Mind {
        Group::new(w, CLUB, w.meta.today).mind(w, i)
    }

    #[test]
    fn a_key_player_left_out_is_unhappy_unless_he_is_hurt() {
        let mut w = season();
        let i = key_player(&w);
        let before = mind(&w, i);
        assert!(before.expected > 40, "{before:?}");
        for r in &mut w.player_seasons {
            if r.person == before.person && r.detail.is_some() {
                r.minutes = 0;
            }
        }
        w.persons[before.person.index()].load = 0;
        let out = mind(&w, i);
        assert!(out.share < before.expected - 20);
        assert!(out.mood.playing_time < -12, "{out:?}");
        assert!(out.trust.playing_time < 0 && out.trust.playing_time > out.mood.playing_time);
        assert!(out.mood_target < before.mood_target);
        w.persons[before.person.index()].fit_from = w.meta.today.add_days(9);
        let hurt = mind(&w, i);
        assert!(hurt.patient && hurt.mood.playing_time == 0);
    }

    #[test]
    fn wages_results_and_events_count_in_the_direction_they_say() {
        let mut w = season();
        let i = key_player(&w);
        w.seats[0].form = 0;
        let before = mind(&w, i);
        let contract = w.owner_contract(before.person, w.meta.today).unwrap();
        w.contracts[contract.index()].weekly_wage = (before.usual_wage / 2) as u32;
        assert!(mind(&w, i).mood.wage <= -8);
        w.contracts[contract.index()].weekly_wage = before.usual_wage as u32;
        assert_eq!(mind(&w, i).mood.wage, 0);
        w.seats[0].form = -500;
        let losing = mind(&w, i);
        assert!(losing.mood.results < -8 && losing.trust.results < losing.mood.results);
        w.add_episode(Episode {
            person: before.person,
            on: w.meta.today,
            cause: Cause::PromiseBroken,
            by: -24,
        });
        let betrayed = mind(&w, i);
        assert_eq!(betrayed.mood.events, losing.mood.events - 24);
        assert_eq!(betrayed.trust.events, losing.trust.events - 24);
    }

    #[test]
    fn leaders_carry_the_others_with_them() {
        let mut w = season();
        for p in &mut w.persons {
            p.trust = 50;
        }
        let g = Group::new(&w, CLUB, w.meta.today);
        assert_eq!(g.support(&w), 50);
        let leaders: Vec<usize> = (0..g.mates.len()).filter(|&i| g.mates[i].leader).collect();
        assert_eq!(leaders.len(), 4);
        let lightest = leaders.iter().map(|&i| g.mates[i].weight).min().unwrap();
        assert!((g.mates.iter()).all(|m| m.leader || m.weight <= lightest));
        for &i in &leaders {
            w.persons[g.mates[i].person.index()].trust = 10;
        }
        let of_leaders = g.support(&w);
        let follower = (0..g.mates.len()).find(|i| !leaders.contains(i)).unwrap();
        assert_eq!(g.mind(&w, follower).trust.leaders, -18);
        // four who weigh less change less
        for &i in &leaders {
            w.persons[g.mates[i].person.index()].trust = 50;
        }
        let mut light: Vec<usize> = (0..g.mates.len()).collect();
        light.sort_by_key(|&i| g.mates[i].weight);
        for &i in &light[..4] {
            w.persons[g.mates[i].person.index()].trust = 10;
        }
        assert!(of_leaders < g.support(&w));
    }

    #[test]
    fn a_group_that_turns_against_its_coach_plays_worse() {
        let mut w = season();
        let group = |w: &World| {
            let g = Group::new(w, CLUB, w.meta.today);
            (climate(w, g.support(w)), g.spirit(w))
        };
        let mut found = Vec::new();
        for trust in [15, 35, 50, 85] {
            for p in &mut w.persons {
                p.trust = trust;
            }
            found.push(group(&w));
        }
        let climates: Vec<Climate> = found.iter().map(|f| f.0).collect();
        use Climate::*;
        assert_eq!(climates, [Lost, Split, Fair, United]);
        assert!(found.windows(2).all(|f| f[0].1 < f[1].1), "{found:?}");
        let person = PersonId(0);
        let mut steps = Vec::new();
        for mood in [0, 40, 55, 70, 100] {
            w.persons[0].mood = mood;
            steps.push(drive(&w, person));
        }
        assert_eq!(steps, [-3, -1, 0, 1, 3]);
    }

    #[test]
    fn feelings_reach_where_they_are_heading() {
        let mut mood = 50;
        for _ in 0..60 {
            mood = approach(mood, 71, 150);
        }
        assert_eq!(mood, 71);
        assert_eq!(approach(50, 0, 1_000), 0);
        assert_eq!(approach(50, 50, 150), 50);
        assert!(demo().persons.iter().all(|p| p.mood == 50));
    }
}
