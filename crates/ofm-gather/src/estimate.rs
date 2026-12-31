//! From facts to levels: what the clubs, the matches, the goals and the caps of a player say of him.

use ofm_core::Date;
use ofm_rules::{Attr, Curve, Formation, Position, Positions, RuleSet};
use serde::Deserialize;

use crate::people::{Captain, Career, Season};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Estimate {
    pub goal: f64,
    pub still: f64,
    pub season_weight: u32,
    pub recent_seasons: i32,
    played: Curve,
    idle: i64,
    pub reserve: i64,
    age: Curve,
    growth: i64,
    national_level: Curve,
    caps: Curve,
    caps_weight: f64,
    squad_gap: i64,
    unknown_gap: i64,
    squad_weight: f64,
    goals: Goals,
    goals_still: f64,
    goals_level: f64,
    goals_level_most: f64,
    goals_shooting: f64,
    goals_shooting_most: f64,
    room: Curve,
    lead: i64,
    lead_limits: [i64; 2],
    tall: i32,
    tall_most: i32,
    leadership: [u8; 2],
    also: u8,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Goals {
    striker: f64,
    winger: f64,
    attacking_mid: f64,
}

/// A season and where it was played: the level there, in tenths, and the matches of a team in it.
pub struct Placed<'a> {
    pub season: &'a Season,
    pub level: i64,
    pub matches: f64,
}

/// What is known of a player beside his career.
pub struct Subject<'a> {
    pub career: &'a Career,
    pub birth: Date,
    pub position: Position,
    /// Level of his club, in tenths.
    pub club: i64,
    /// Rank of his national team, 1 for the strongest.
    pub national_rank: i64,
    /// Whether he has a page.
    pub known: bool,
}

impl Estimate {
    /// Kept as data: these values are tuned, not computed.
    pub fn standard() -> Estimate {
        toml::from_str(include_str!("estimate.toml")).expect("checked by a test")
    }

    /// In tenths of a level, `now` being the season being played, by its first year.
    pub fn level(&self, who: &Subject, seasons: &[Placed], now: i32) -> i64 {
        let age_in = |year: i32| {
            let middle = Date::from_ymd(year + 1, 1, 1).expect("a first of January");
            self.age.at(who.birth.age_on(middle).into())
        };
        let since = |year: i32| {
            let gain = age_in(now) - age_in(year);
            // what a boy will gain is a hope, what an old player loses is not
            if gain > 0 {
                gain * self.growth / 100
            } else {
                gain
            }
        };
        let recent = |year: i32| (f64::from(self.season_weight) / 100.0).powi((now - year).max(0));

        let (mut sum, mut all) = (0.0, 0.0);
        let mut add = |level: i64, weight: f64| {
            sum += level as f64 * weight;
            all += weight;
        };
        let years = seasons.iter().map(|s| s.season.year);
        let years: std::collections::BTreeSet<i32> = years.collect();
        for year in years {
            let of = || seasons.iter().filter(move |s| s.season.year == year);
            // two clubs in a season: what he played in all, shared as his matches were
            let part = |s: &Placed| s.season.matches / s.matches.max(1.0);
            let total: f64 = of().map(part).sum();
            let played = (total * 100.0).min(100.0) as i64;
            let weight = (self.idle + (100 - self.idle) * played / 100) as f64 / 100.0;
            for s in of() {
                let share = if total > 0.0 {
                    part(s) / total
                } else {
                    1.0 / of().count() as f64
                };
                let level = s.level + self.played.at(played) + since(year);
                add(level, share * weight * recent(year));
            }
        }
        if who.career.caps > 0 {
            let level = self.national_level.at(who.national_rank)
                + self.caps.at(who.career.caps.into())
                + since(who.career.last_cap);
            let weight = self.caps_weight / 100.0;
            add(level, weight * recent(who.career.last_cap));
        }
        // at his best age, a player of a squad is a little under its best eleven
        let gap = if who.known {
            self.squad_gap
        } else {
            self.unknown_gap
        };
        add(who.club + gap + age_in(now), self.squad_weight / 100.0);
        let bonus = self.scoring(who, seasons, now).unwrap_or(0.0) * self.goals_level;
        let bonus = bonus.clamp(-self.goals_level_most, self.goals_level_most);
        (sum / all + bonus).round() as i64
    }

    /// Goals a forward scores over what his position asks, in tens for a hundred matches.
    fn scoring(&self, who: &Subject, seasons: &[Placed], now: i32) -> Option<f64> {
        let expected = match who.position {
            Position::Striker => self.goals.striker,
            Position::Winger => self.goals.winger,
            Position::AttackingMid => self.goals.attacking_mid,
            _ => return None,
        };
        let (mut goals, mut matches) = (0.0, 0.0);
        for s in seasons {
            let weight = f64::from(self.season_weight) / 100.0;
            let weight = weight.powi((now - s.season.year).max(0));
            goals += s.season.goals * weight;
            matches += s.season.matches * weight;
        }
        let still = self.goals_still;
        let rate = (goals * 100.0 + expected * still) / (matches + still);
        Some((rate - expected) / 10.0)
    }

    /// From 1 to 20. `level` and `usual`, that of the division, are in tenths.
    pub fn potential(&self, level: i64, usual: i64, age: i32) -> u8 {
        let ahead = level - usual - self.age.at(age.into());
        let [least, most] = self.lead_limits;
        let part = (100 + ahead * 100 / self.lead).clamp(least, most);
        let best = level + self.room.at(age.into()) * part / 100;
        ((best + 5) / 10).clamp(1, 20) as u8
    }

    /// The attributes facts say something of, 0 for the others.
    pub fn attributes(
        &self,
        who: &Subject,
        seasons: &[Placed],
        (level, now): (i64, i32),
        captain: Captain,
        positions: &Positions,
    ) -> [u8; Attr::COUNT] {
        let mut attrs = [0; Attr::COUNT];
        // as an average player of his level and position, moved by some tenths of a point
        let mut give = |attr: Attr, more: i32| {
            let usual = level as i32 * 100 + positions.apart(who.position, attr);
            attrs[attr as usize] = ((usual + more * 100 + 500) / 1_000).clamp(1, 20) as u8;
        };
        if who.position != Position::Goalkeeper
            && let Some(height) = who.career.height
        {
            let usual = positions.height[who.position as usize];
            let taller = (i32::from(height) - i32::from(usual)) * 10 / self.tall;
            let taller = taller.clamp(-self.tall_most * 10, self.tall_most * 10);
            give(Attr::Heading, taller);
            give(Attr::Jumping, taller);
        }
        if let Some(over) = self.scoring(who, seasons, now) {
            let most = self.goals_shooting_most;
            let more = (over * self.goals_shooting).clamp(-most, most);
            give(Attr::Shooting, more.round() as i32);
        }
        match captain {
            Captain::First => attrs[Attr::Leadership as usize] = self.leadership[0],
            Captain::Vice => attrs[Attr::Leadership as usize] = self.leadership[1],
            Captain::No => {}
        }
        attrs
    }

    /// How well he knows each position, 0 for his own and those his page does not name.
    pub fn also(&self, career: &Career, own: Position) -> [u8; Position::COUNT] {
        let mut also = [0; Position::COUNT];
        for &p in career.positions.iter().filter(|p| **p != own) {
            also[p as usize] = self.also;
        }
        also
    }
}

/// A player of a squad to settle: his level in tenths, and what he knows of each position, out of 20.
#[derive(Clone, Copy, Debug)]
pub struct Settled {
    pub level: i64,
    pub known: [u8; Position::COUNT],
}

/// Moves the levels of a squad together until the best eleven a coach can make of it averages `target`.
pub fn settle(squad: &mut [Settled], target: i64, rules: &RuleSet) {
    // twice: a player out of his position does not gain a whole tenth from a tenth
    for _ in 0..2 {
        let Some(now) = eleven(squad, rules) else {
            return;
        };
        let shift = (target as f64 - now).round() as i64;
        squad.iter_mut().for_each(|p| p.level += shift);
    }
}

/// Average of the best eleven of a squad, in the formation that suits it.
fn eleven(squad: &[Settled], rules: &RuleSet) -> Option<f64> {
    let loss = f64::from(rules.matches.duel.unfamiliar_loss);
    let worth = |p: &Settled, at: Position| {
        p.level as f64 * (1.0 - loss * (1.0 - f64::from(p.known[at as usize]) / 20.0))
    };
    let average = |formation: &Formation| {
        let mut places: Vec<Position> = formation.slots.iter().map(|s| s.position).collect();
        let mut left: Vec<&Settled> = squad.iter().collect();
        let mut sum = 0.0;
        while !places.is_empty() && !left.is_empty() {
            let pairs = (0..places.len()).flat_map(|s| (0..left.len()).map(move |p| (s, p)));
            let of = |&(s, p): &(usize, usize)| worth(left[p], places[s]);
            let best = pairs.max_by(|a, b| of(a).total_cmp(&of(b)))?;
            sum += of(&best);
            places.remove(best.0);
            left.remove(best.1);
        }
        let filled = formation.slots.len() - places.len();
        (filled > 0).then_some(sum / filled as f64)
    };
    let played = rules.tactics.formations.iter().filter(|f| f.popularity > 0);
    played.filter_map(average).max_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::Club;

    fn career(caps: u32) -> Career {
        Career {
            caps,
            last_cap: 2026,
            ..Career::default()
        }
    }

    fn season(year: i32, matches: f64, goals: f64) -> Season {
        Season {
            year,
            club: Club::default(),
            league: None,
            matches,
            goals,
        }
    }

    fn level_of(career: &Career, born: i32, position: Position, seasons: &[(Season, i64)]) -> i64 {
        let e = Estimate::standard();
        let who = Subject {
            career,
            birth: Date::from_ymd(born, 6, 1).unwrap(),
            position,
            club: 160,
            national_rank: 5,
            known: true,
        };
        let placed: Vec<Placed> = (seasons.iter())
            .map(|(season, level)| Placed {
                season,
                level: *level,
                matches: 34.0,
            })
            .collect();
        e.level(&who, &placed, 2026)
    }

    #[test]
    fn a_career_makes_a_level() {
        let back = Position::CentreBack;
        let of = |matches: f64, level| {
            level_of(
                &career(0),
                1999,
                back,
                &[
                    (season(2025, matches, 0.0), level),
                    (season(2024, matches, 0.0), level),
                ],
            )
        };
        let (regular, spare) = (of(32.0, 160), of(4.0, 160));
        assert!((155..=165).contains(&regular), "{regular}");
        assert!(regular > spare + 8, "{regular}, {spare}");
        assert!(
            of(32.0, 185) > regular + 12,
            "un championnat plus fort dit plus"
        );
        // caps for a strong nation
        let seasons = [(season(2025, 32.0, 0.0), 160)];
        let capped = level_of(&career(30), 1999, back, &seasons);
        assert!(capped > regular + 4, "{capped}, {regular}");
        // the same seasons, long ago
        let past = [
            (season(2020, 32.0, 0.0), 160),
            (season(2019, 32.0, 0.0), 160),
        ];
        assert!(level_of(&career(0), 1989, back, &past) < regular - 10);
    }

    #[test]
    fn a_forward_is_known_by_his_goals() {
        let of = |goals: f64, position| {
            let seasons = [(season(2025, 30.0, goals), 160)];
            level_of(&career(0), 1999, position, &seasons)
        };
        let (many, few) = (of(22.0, Position::Striker), of(2.0, Position::Striker));
        assert!(many > few + 5 && many < few + 15, "{many}, {few}");
        assert_eq!(
            of(0.0, Position::CentreBack),
            of(4.0, Position::CentreBack),
            "un défenseur n'est pas jugé là-dessus"
        );
    }

    #[test]
    fn two_clubs_in_a_season_make_one_season() {
        let whole = [(season(2025, 34.0, 0.0), 160)];
        let halves = [
            (season(2025, 17.0, 0.0), 160),
            (season(2025, 17.0, 0.0), 160),
        ];
        let of = |s: &[(Season, i64)]| level_of(&career(0), 1999, Position::CentreBack, s);
        assert_eq!(of(&whole), of(&halves));
    }

    #[test]
    fn a_squad_is_as_strong_as_its_club() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
        let rules = RuleSet::load_dir(data.as_ref()).unwrap();
        let player = |at: Position, level| {
            let mut known = [0; Position::COUNT];
            known[at as usize] = 20;
            Settled { level, known }
        };
        let of = |shape: [i64; Position::COUNT]| -> Vec<Settled> {
            let one = |(&at, n): (&Position, i64)| (0..n).map(move |i| player(at, 170 - i));
            Position::ALL.iter().zip(shape).flat_map(one).collect()
        };
        // two of each position, and more of those who come in number
        let mut whole = of([2; Position::COUNT]);
        settle(&mut whole, 180, &rules);
        assert!((eleven(&whole, &rules).unwrap() - 180.0).abs() < 1.0);
        assert_eq!(whole[0].level - whole[1].level, 1, "les écarts restent");
        // strikers in number do not hide that no one can defend
        let mut shape = [0; Position::COUNT];
        (shape[0], shape[Position::Striker as usize]) = (1, 20);
        let mut strikers = of(shape);
        settle(&mut strikers, 180, &rules);
        assert!(strikers[1].level > 195, "{:?}", strikers[1]);
        settle(&mut [], 100, &rules);
    }

    #[test]
    fn a_boy_ahead_of_his_age_goes_further() {
        let e = Estimate::standard();
        let (ahead, usual) = (e.potential(165, 165, 18), e.potential(138, 165, 18));
        assert!(ahead >= 20 && usual <= 18, "{ahead}, {usual}");
        assert_eq!(e.potential(165, 165, 31), 17);
    }
}
