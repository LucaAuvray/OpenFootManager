use ofm_core::{Date, Weekday};
use serde::{Deserialize, Serialize};

/// How a rule with a weekday snaps onto that weekday.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    /// First such weekday on or after the date.
    #[default]
    After,
    /// Last such weekday on or before the date.
    Before,
    /// Closest such weekday (a tie is impossible: 7 is odd).
    Nearest,
}

/// A date expressed relative to a season's base year: `day/month` of `base + year`,
/// optionally snapped to a weekday.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateRule {
    #[serde(default)]
    pub year: u8,
    pub month: u8,
    pub day: u8,
    #[serde(default)]
    pub weekday: Option<Weekday>,
    #[serde(default)]
    pub align: Align,
}

impl DateRule {
    /// The rule must have passed `check`.
    pub fn resolve(&self, base_year: i32) -> Date {
        let date = Date::from_ymd(base_year + i32::from(self.year), self.month, self.day)
            .expect("date rule checked");
        let Some(wd) = self.weekday else { return date };
        let forward = i32::from((wd.index() + 7 - date.weekday().index()) % 7);
        let backward = (7 - forward) % 7;
        match self.align {
            Align::After => date.add_days(forward),
            Align::Before => date.add_days(-backward),
            Align::Nearest if forward <= 3 => date.add_days(forward),
            Align::Nearest => date.add_days(-backward),
        }
    }

    /// The day must exist every year, so February is capped at 28.
    pub fn check(&self) -> Result<(), String> {
        if self.year > 1 {
            return Err(format!(
                "décalage d'année {} hors limites (0 ou 1)",
                self.year
            ));
        }
        let max = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28,
            m => return Err(format!("mois {m} hors limites (1 à 12)")),
        };
        if !(1..=max).contains(&self.day) {
            return Err(format!(
                "jour {} invalide pour le mois {}",
                self.day, self.month
            ));
        }
        Ok(())
    }
}

/// A run of `days` consecutive days starting at a date rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    pub start: DateRule,
    pub days: u16,
}

impl Interval {
    /// Inclusive bounds.
    pub fn resolve(&self, base_year: i32) -> (Date, Date) {
        let start = self.start.resolve(base_year);
        (start, start.add_days(i32::from(self.days) - 1))
    }

    pub fn check(&self) -> Result<(), String> {
        if self.days == 0 {
            return Err("un intervalle dure au moins 1 jour".into());
        }
        self.start.check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn resolves_plain_and_weekday_rules() {
        let sat = DateRule {
            month: 8,
            day: 8,
            weekday: Some(Weekday::Sat),
            ..Default::default()
        };
        assert_eq!(sat.resolve(2026), d(2026, 8, 8));
        assert_eq!(sat.resolve(2027), d(2027, 8, 14));
        let nearest = DateRule {
            year: 1,
            month: 5,
            day: 9,
            weekday: Some(Weekday::Sat),
            align: Align::Nearest,
        };
        assert_eq!(nearest.resolve(2026), d(2027, 5, 8));
        let before = DateRule {
            month: 5,
            day: 9,
            weekday: Some(Weekday::Fri),
            align: Align::Before,
            ..Default::default()
        };
        assert_eq!(before.resolve(2026), d(2026, 5, 8));
        assert_eq!(
            DateRule {
                year: 1,
                month: 6,
                day: 30,
                ..Default::default()
            }
            .resolve(2026),
            d(2027, 6, 30)
        );
    }

    #[test]
    fn interval_is_inclusive() {
        let i = Interval {
            start: DateRule {
                month: 12,
                day: 22,
                ..Default::default()
            },
            days: 14,
        };
        assert_eq!(i.resolve(2026), (d(2026, 12, 22), d(2027, 1, 4)));
    }

    #[test]
    fn check_rejects_impossible_rules() {
        for (year, month, day) in [
            (0, 13, 1),
            (0, 0, 1),
            (0, 4, 31),
            (0, 2, 29),
            (0, 1, 0),
            (2, 1, 1),
        ] {
            assert!(
                DateRule {
                    year,
                    month,
                    day,
                    ..Default::default()
                }
                .check()
                .is_err(),
                "{year} {month} {day}"
            );
        }
        assert!(
            DateRule {
                month: 2,
                day: 28,
                ..Default::default()
            }
            .check()
            .is_ok()
        );
        assert!(
            Interval {
                start: DateRule {
                    month: 8,
                    day: 1,
                    ..Default::default()
                },
                days: 0
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn parses_toml_with_defaults_and_rejects_unknown_keys() {
        let r: DateRule = toml::from_str("month = 8\nday = 8\nweekday = \"sat\"").unwrap();
        assert_eq!((r.year, r.align), (0, Align::After));
        assert!(toml::from_str::<DateRule>("month = 8\nday = 8\nwekday = \"sat\"").is_err());
        assert!(toml::from_str::<DateRule>("month = 8\nday = 8\nweekday = \"samedi\"").is_err());
    }

    #[test]
    fn postcard_roundtrip() {
        let i = Interval {
            start: DateRule {
                year: 1,
                month: 5,
                day: 9,
                weekday: Some(Weekday::Sat),
                align: Align::Nearest,
            },
            days: 3,
        };
        let bytes = postcard::to_allocvec(&i).unwrap();
        assert_eq!(postcard::from_bytes::<Interval>(&bytes).unwrap(), i);
    }
}
