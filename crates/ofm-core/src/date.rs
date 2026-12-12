use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    #[default]
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];

    /// Monday is 0.
    pub fn index(self) -> u8 {
        self as u8
    }

    /// Index modulo 7, so `from_index(7)` is Monday.
    pub fn from_index(i: u8) -> Weekday {
        Weekday::ALL[usize::from(i % 7)]
    }
}

/// A civil day (proleptic Gregorian calendar), counted in days since 1970-01-01.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Date(i32);

impl Date {
    pub const fn from_days(days: i32) -> Date {
        Date(days)
    }

    pub const fn days(self) -> i32 {
        self.0
    }

    /// Returns `None` when the date does not exist or falls outside the `i32` day range.
    pub fn from_ymd(year: i32, month: u8, day: u8) -> Option<Date> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        // Howard Hinnant's days_from_civil, with March as the first month of the year.
        let (m, d) = (i64::from(month), i64::from(day));
        let y = i64::from(year) - i64::from(month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        i32::try_from(era * 146_097 + doe - 719_468).ok().map(Date)
    }

    pub fn ymd(self) -> (i32, u8, u8) {
        // Howard Hinnant's civil_from_days.
        let z = i64::from(self.0) + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
        let year = yoe + era * 400 + i64::from(month <= 2);
        (year as i32, month, day)
    }

    /// 1970-01-01 was a Thursday.
    pub fn weekday(self) -> Weekday {
        Weekday::from_index((self.0 + 3).rem_euclid(7) as u8)
    }

    pub fn add_days(self, n: i32) -> Date {
        Date(self.0 + n)
    }

    /// `self` is a birth date; returns the number of full years lived on `on`.
    pub fn age_on(self, on: Date) -> i32 {
        let (by, bm, bd) = self.ymd();
        let (oy, om, od) = on.ymd();
        oy - by - i32::from((om, od) < (bm, bd))
    }
}

/// `YYYY-MM-DD`.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd();
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_as_iso_date() {
        assert_eq!(
            Date::from_ymd(2026, 8, 1).unwrap().to_string(),
            "2026-08-01"
        );
    }

    #[test]
    fn known_day_numbers() {
        assert_eq!(Date::from_ymd(1970, 1, 1), Some(Date::from_days(0)));
        assert_eq!(Date::from_ymd(1969, 12, 31), Some(Date::from_days(-1)));
        assert_eq!(Date::from_ymd(2000, 3, 1), Some(Date::from_days(11017)));
        assert_eq!(Date::from_ymd(2024, 2, 29), Some(Date::from_days(19782)));
        assert_eq!(Date::from_ymd(2026, 7, 1), Some(Date::from_days(20635)));
        assert_eq!(Date::from_ymd(2027, 6, 30), Some(Date::from_days(20999)));
        assert_eq!(Date::from_ymd(1600, 1, 1), Some(Date::from_days(-135140)));
    }

    #[test]
    fn rejects_impossible_dates() {
        for (y, m, d) in [
            (2026, 2, 29),
            (2100, 2, 29),
            (2026, 13, 1),
            (2026, 0, 1),
            (2026, 4, 31),
            (2026, 1, 0),
        ] {
            assert_eq!(Date::from_ymd(y, m, d), None, "{y}-{m}-{d}");
        }
        assert!(Date::from_ymd(2000, 2, 29).is_some());
    }

    #[test]
    fn ymd_roundtrips_over_five_centuries() {
        for days in -135_140..=60_000 {
            let (y, m, d) = Date::from_days(days).ymd();
            assert_eq!(Date::from_ymd(y, m, d), Some(Date::from_days(days)));
        }
    }

    #[test]
    fn weekday_of_known_dates() {
        let wd = |y, m, d| Date::from_ymd(y, m, d).unwrap().weekday();
        assert_eq!(wd(1970, 1, 1), Weekday::Thu);
        assert_eq!(wd(1969, 12, 31), Weekday::Wed);
        assert_eq!(wd(2000, 2, 29), Weekday::Tue);
        assert_eq!(wd(2026, 7, 1), Weekday::Wed);
        assert_eq!(wd(2026, 8, 8), Weekday::Sat);
        assert_eq!(wd(2027, 5, 8), Weekday::Sat);
        assert_eq!(Weekday::from_index(7), Weekday::Mon);
    }

    #[test]
    fn age_counts_full_years_and_leap_birthdays() {
        let leap = Date::from_ymd(2004, 2, 29).unwrap();
        assert_eq!(leap.age_on(Date::from_ymd(2026, 2, 28).unwrap()), 21);
        assert_eq!(leap.age_on(Date::from_ymd(2026, 3, 1).unwrap()), 22);
        let born = Date::from_ymd(2000, 7, 1).unwrap();
        assert_eq!(born.age_on(Date::from_ymd(2026, 6, 30).unwrap()), 25);
        assert_eq!(born.age_on(Date::from_ymd(2026, 7, 1).unwrap()), 26);
    }
}
