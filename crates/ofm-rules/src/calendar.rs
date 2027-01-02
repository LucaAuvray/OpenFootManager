//! A season's dates resolved from its calendar model, and the dates of its league rounds.

use crate::{CalendarModel, DateRule, Defaults};
use ofm_core::{Date, Weekday};
use std::cmp::Reverse;
use std::fmt;

/// The dates of a calendar model for the season starting in a given year.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeasonDates {
    pub start: Date,
    pub end: Date,
    pub league_start: Date,
    pub league_end: Date,
    pub cup: Vec<Date>,
    pub league_cup: Vec<Date>,
    pub supercup_opening: Date,
    pub supercup_midseason: Date,
    pub late_cup: Option<Date>,
    pub decider: Date,
    pub playoffs: Vec<Date>,
    pub playouts: Vec<Date>,
}

/// `year` is the year the season starts in.
pub fn season_dates(model: &CalendarModel, year: i32) -> SeasonDates {
    let all = |rules: &[DateRule]| rules.iter().map(|r| r.resolve(year)).collect();
    SeasonDates {
        start: model.season_start.resolve(year),
        end: model.season_end.resolve(year),
        league_start: model.league_start.resolve(year),
        league_end: model.league_end.resolve(year),
        cup: all(&model.cup_dates),
        league_cup: all(&model.league_cup_dates),
        supercup_opening: model.supercup.opening.resolve(year),
        supercup_midseason: model.supercup.midseason.resolve(year),
        late_cup: model.supercup.late_cup.map(|rule| rule.resolve(year)),
        decider: model.decider_date.resolve(year),
        playoffs: all(&model.playoff_dates),
        playouts: all(&model.playout_dates),
    }
}

/// Breaks of the season and, unless its leagues go on during them, international windows of every calendar year it
/// touches, inclusive bounds, sorted.
pub fn blocked_ranges(model: &CalendarModel, defaults: &Defaults, year: i32) -> Vec<(Date, Date)> {
    let first = model.season_start.resolve(year).ymd().0;
    let last = model.season_end.resolve(year).ymd().0;
    let mut ranges: Vec<(Date, Date)> = model.breaks.iter().map(|b| b.resolve(year)).collect();
    let windows = match model.during_internationals {
        true => &[][..],
        false => &defaults.international_windows,
    };
    for civil in first..=last {
        ranges.extend(windows.iter().map(|w| w.resolve(civil)));
    }
    ranges.sort_unstable();
    ranges
}

/// The days of a league round and their weights: a single day of weight 1 for a midweek or
/// holiday round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundSlot {
    pub days: Vec<(Date, u8)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// The dates already taken by other competitions break a calendar rule.
    Specials(String),
    NotEnoughDates {
        needed: usize,
        available: usize,
    },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::Specials(problem) => write!(f, "dates réservées : {problem}"),
            PlanError::NotEnoughDates { needed, available } => write!(
                f,
                "il manque {} dates de championnat ({available} disponibles pour {needed} journées)",
                needed.saturating_sub(*available)
            ),
        }
    }
}

impl std::error::Error for PlanError {}

/// The first `weekday` on or after `day`.
fn next(day: Date, weekday: Weekday) -> Date {
    day.add_days(i32::from((weekday.index() + 7 - day.weekday().index()) % 7))
}

/// `n` items spread evenly over `items`, the first one included; `n <= items.len()`.
fn spread<T: Clone>(items: &[T], n: usize) -> Vec<T> {
    (0..n)
        .map(|i| items[i * (items.len() - 1) / (n - 1).max(1)].clone())
        .collect()
}

/// The league rounds of a season, sorted by first day. `specials` are the dates already taken
/// by the cup, the supercup, the decider and the play-offs. `continental` are the weeks the continental
/// competitions reserve: no midweek round and no special date inside.
pub fn plan_league(
    model: &CalendarModel,
    defaults: &Defaults,
    year: i32,
    rounds: usize,
    specials: &[Date],
    continental: &[(Date, Date)],
) -> Result<Vec<RoundSlot>, PlanError> {
    let dates = season_dates(model, year);
    let rest = i32::from(defaults.min_rest_days);
    let near = |a: Date, b: Date| (a.days() - b.days()).abs() < rest;
    let inside =
        |ranges: &[(Date, Date)], day: Date| ranges.iter().any(|&(a, b)| a <= day && day <= b);
    let blocked = blocked_ranges(model, defaults, year);

    let mut specials = specials.to_vec();
    specials.sort_unstable();
    for &s in &specials {
        let problem = if s < dates.start || s > dates.end {
            "hors de la saison"
        } else if inside(&blocked, s) {
            "dans une période bloquée"
        } else if inside(continental, s) {
            "dans une semaine continentale"
        } else {
            continue;
        };
        return Err(PlanError::Specials(format!("{} {problem}", s)));
    }
    if let Some(w) = specials.windows(2).find(|w| near(w[0], w[1])) {
        return Err(PlanError::Specials(format!(
            "{} et {} : {} jour(s) d'écart, pour un repos minimum de {rest}",
            w[0],
            w[1],
            w[1].days() - w[0].days()
        )));
    }
    let free = |day: Date| {
        dates.league_start <= day
            && day <= dates.league_end
            && !inside(&blocked, day)
            && !specials.iter().any(|&s| near(day, s))
    };

    let mut holidays: Vec<Date> = model
        .holiday_rounds
        .iter()
        .map(|h| h.resolve(year))
        .filter(|&h| free(h))
        .collect();
    holidays.sort_unstable();
    // A league with fewer rounds than holiday rounds plays only the first ones.
    holidays.truncate(rounds);
    let open = |day: Date| free(day) && !holidays.iter().any(|&h| near(day, h));

    // Every weekend with a day in the league period, so a period starting mid-weekend keeps
    // its opening weekend; days outside the period go with the other unusable days.
    let first = model.weekend[0].day;
    let offset = |day: Weekday| i32::from((day.index() + 7 - first.index()) % 7);
    let span = model
        .weekend
        .iter()
        .map(|w| offset(w.day))
        .max()
        .unwrap_or(0);
    let mut blocks: Vec<Vec<(Date, u8)>> = Vec::new();
    let mut a = next(dates.league_start.add_days(-span), first);
    while a <= dates.league_end {
        let block: Vec<(Date, u8)> = model
            .weekend
            .iter()
            .map(|w| (a.add_days(offset(w.day)), w.weight))
            .filter(|&(day, _)| open(day))
            .collect();
        if !block.is_empty() {
            blocks.push(block);
        }
        a = a.add_days(7);
    }

    let needed = rounds - holidays.len();
    let mut slots = if blocks.len() >= needed {
        spread(&blocks, needed)
    } else {
        let missing = needed - blocks.len();
        let mut evenings = Vec::new();
        let mut e = next(dates.league_start, model.midweek);
        while e <= dates.league_end {
            // Refused when it would leave a weekend round without a day.
            if open(e)
                && !inside(continental, e)
                && blocks
                    .iter()
                    .all(|b| b.iter().any(|&(day, _)| !near(day, e)))
            {
                evenings.push(e);
            }
            e = e.add_days(7);
        }
        if evenings.len() < missing {
            return Err(PlanError::NotEnoughDates {
                needed: rounds,
                available: holidays.len() + blocks.len() + evenings.len(),
            });
        }
        let chosen = spread(&evenings, missing);
        for block in &mut blocks {
            block.retain(|&(day, _)| !chosen.iter().any(|&e| near(day, e)));
        }
        blocks.extend(chosen.into_iter().map(|e| vec![(e, 1)]));
        blocks
    };
    slots.extend(holidays.into_iter().map(|h| vec![(h, 1)]));
    slots.sort_unstable_by_key(|days| days[0].0);
    Ok(slots.into_iter().map(|days| RoundSlot { days }).collect())
}

/// The date of each match of a round: each day gets a share of `matches` by largest remainder
/// of `matches × weight / Σ weights` (a tied remainder goes to the earlier day), then match
/// `(i + rotation) % matches` takes the i-th of these dates in order.
pub fn assign_days(slot: &RoundSlot, matches: usize, rotation: usize) -> Vec<Date> {
    let total: usize = slot.days.iter().map(|&(_, w)| usize::from(w)).sum();
    let share = |w: u8| matches * usize::from(w);
    let mut counts: Vec<usize> = slot.days.iter().map(|&(_, w)| share(w) / total).collect();
    let mut order: Vec<usize> = (0..slot.days.len()).collect();
    order.sort_by_key(|&i| (Reverse(share(slot.days[i].1) % total), slot.days[i].0));
    let left = matches - counts.iter().sum::<usize>();
    for &i in &order[..left] {
        counts[i] += 1;
    }
    let mut days: Vec<Date> = slot
        .days
        .iter()
        .zip(counts)
        .flat_map(|(&(day, _), count)| std::iter::repeat_n(day, count))
        .collect();
    days.rotate_right(rotation % matches.max(1));
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LowerDivisions, RuleSet, WeekendDay};
    use ofm_core::Weekday;

    fn shipped() -> RuleSet {
        RuleSet::load_dir(&crate::rules::data_dir()).unwrap()
    }

    fn model(name: &str) -> CalendarModel {
        shipped()
            .calendars
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn season_dates_resolve_specials() {
        let s = season_dates(&model("autumn-spring-break"), 2026);
        assert_eq!((s.start, s.end), (d(2026, 7, 1), d(2027, 6, 30)));
        assert_eq!(
            (s.league_start, s.league_end),
            (d(2026, 8, 1), d(2027, 5, 8))
        );
        assert_eq!(*s.cup.last().unwrap(), d(2027, 5, 1));
        assert_eq!(
            (s.supercup_opening, s.decider),
            (d(2026, 7, 25), d(2027, 5, 15))
        );
        assert_eq!(
            s.playoffs,
            [
                d(2027, 5, 19),
                d(2027, 5, 22),
                d(2027, 5, 25),
                d(2027, 5, 28)
            ]
        );
    }

    #[test]
    fn blocked_covers_breaks_and_windows() {
        let b = blocked_ranges(&model("autumn-spring-break"), &shipped().defaults, 2026);
        for range in [
            (d(2026, 12, 22), d(2027, 1, 4)),
            (d(2026, 9, 21), d(2026, 10, 6)),
            (d(2026, 11, 9), d(2026, 11, 17)),
            (d(2027, 3, 22), d(2027, 3, 30)),
            (d(2027, 6, 7), d(2027, 6, 15)),
        ] {
            assert!(b.contains(&range), "{range:?}");
        }
    }

    #[test]
    fn plans_rounds_respecting_rest_and_blocks() {
        let rules = shipped();
        for m in &rules.calendars {
            let dates = season_dates(m, 2026);
            let specials: Vec<Date> = dates.cup[dates.cup.len() - 8..]
                .iter()
                .copied()
                .chain([dates.supercup_opening, dates.decider])
                .chain(dates.playoffs.iter().copied())
                .collect();
            let blocked = blocked_ranges(m, &rules.defaults, 2026);
            for rounds in [22, 30, 34, 38] {
                let slots = plan_league(m, &rules.defaults, 2026, rounds, &specials, &[]).unwrap();
                assert_eq!(slots.len(), rounds, "{} {rounds}", m.name);
                for w in slots.windows(2) {
                    let gap = w[1].days[0].0.days() - w[0].days.last().unwrap().0.days();
                    assert!(gap >= 3, "{} : {:?}", m.name, w);
                }
                for (day, _) in slots.iter().flat_map(|s| &s.days) {
                    assert!(*day >= dates.league_start && *day <= dates.league_end);
                    assert!(
                        !blocked.iter().any(|&(a, b)| a <= *day && *day <= b),
                        "{day:?} bloqué"
                    );
                    assert!(specials.iter().all(|s| (s.days() - day.days()).abs() >= 3));
                }
            }
        }
    }

    #[test]
    fn few_rounds_use_weekends_only() {
        let slots = plan_league(
            &model("autumn-spring-break"),
            &shipped().defaults,
            2026,
            22,
            &[],
            &[],
        )
        .unwrap();
        let weekend = [Weekday::Fri, Weekday::Sat, Weekday::Sun];
        assert!(
            slots
                .iter()
                .flat_map(|s| &s.days)
                .all(|(day, _)| weekend.contains(&day.weekday()))
        );
    }

    #[test]
    fn holiday_rounds_are_used() {
        let slots = plan_league(
            &model("autumn-spring-festive"),
            &shipped().defaults,
            2026,
            38,
            &[],
            &[],
        )
        .unwrap();
        let days: Vec<Date> = slots
            .iter()
            .filter(|s| s.days.len() == 1)
            .map(|s| s.days[0].0)
            .collect();
        for h in [d(2026, 12, 26), d(2026, 12, 29), d(2027, 1, 1)] {
            assert!(days.contains(&h), "{h:?}");
        }
    }

    #[test]
    fn impossible_requests_are_errors() {
        let m = model("calendar-year");
        assert!(matches!(
            plan_league(&m, &shipped().defaults, 2026, 120, &[], &[]),
            Err(PlanError::NotEnoughDates { needed: 120, .. })
        ));
        let too_close = [d(2026, 5, 6), d(2026, 5, 7)];
        assert!(matches!(
            plan_league(&m, &shipped().defaults, 2026, 10, &too_close, &[]),
            Err(PlanError::Specials(_))
        ));
        let continental = [d(2026, 7, 8)]; // mercredi d'une semaine continentale
        assert!(matches!(
            plan_league(
                &m,
                &shipped().defaults,
                2026,
                10,
                &continental,
                &[(d(2026, 7, 7), d(2026, 7, 9))]
            ),
            Err(PlanError::Specials(_))
        ));
    }

    #[test]
    fn midweek_rounds_avoid_continental_weeks() {
        let (rules, m) = (shipped(), model("autumn-spring-break"));
        let free = plan_league(&m, &rules.defaults, 2026, 38, &[], &[]).unwrap();
        let evening = free
            .iter()
            .flat_map(|s| &s.days)
            .map(|&(day, _)| day)
            .find(|day| day.weekday() == m.midweek)
            .expect("38 rounds need an evening");
        let week = (evening.add_days(-1), evening.add_days(1));
        let slots = plan_league(&m, &rules.defaults, 2026, 38, &[], &[week]).unwrap();
        assert!(
            slots
                .iter()
                .flat_map(|s| &s.days)
                .all(|&(day, _)| day < week.0 || day > week.1)
        );
    }

    #[test]
    fn special_date_in_a_continental_week_is_refused() {
        let week = (d(2026, 9, 15), d(2026, 9, 17));
        let m = model("autumn-spring-break");
        let err = plan_league(
            &m,
            &shipped().defaults,
            2026,
            38,
            &[d(2026, 9, 16)],
            &[week],
        )
        .unwrap_err();
        assert!(
            matches!(&err, PlanError::Specials(p) if p.contains("semaine continentale")),
            "{err:?}"
        );
    }

    #[test]
    fn opening_weekend_and_rounds_never_emptied() {
        let rules = shipped();
        let m = model("autumn-spring-break");
        // The league opens on a Saturday: its weekend keeps Saturday and Sunday.
        let slots = plan_league(&m, &rules.defaults, 2026, 22, &[], &[]).unwrap();
        assert_eq!(slots[0].days, [(d(2026, 8, 1), 5), (d(2026, 8, 2), 4)]);
        // A Monday special leaves its weekend only Friday: the Wednesday before stays unused,
        // even when every usable evening is taken.
        let special = [d(2026, 10, 19)];
        let Err(PlanError::NotEnoughDates { available, .. }) =
            plan_league(&m, &rules.defaults, 2026, 200, &special, &[])
        else {
            panic!("200 journées ne tiennent pas");
        };
        let slots = plan_league(&m, &rules.defaults, 2026, available, &special, &[]).unwrap();
        let days: Vec<Date> = slots.iter().flat_map(|s| &s.days).map(|s| s.0).collect();
        assert!(days.contains(&d(2026, 10, 16)) && !days.contains(&d(2026, 10, 14)));
        let festive = model("autumn-spring-festive");
        assert_eq!(
            plan_league(&festive, &rules.defaults, 2026, 2, &[], &[])
                .unwrap()
                .len(),
            2
        );
    }

    /// The festive calendar with lower divisions that end at the beginning of May.
    fn two_speeds() -> CalendarModel {
        let day = |year, month, day| DateRule {
            year,
            month,
            day,
            ..DateRule::default()
        };
        CalendarModel {
            lower: vec![LowerDivisions {
                from: 2,
                league_start: day(0, 8, 15),
                league_end: day(1, 5, 1),
                weekend: Some(vec![WeekendDay {
                    day: Weekday::Sat,
                    weight: 1,
                }]),
                midweek: Some(Weekday::Tue),
                during_internationals: true,
                decider_date: day(1, 5, 5),
                playoff_dates: vec![day(1, 5, 8), day(1, 5, 12)],
                playout_dates: vec![day(1, 5, 9)],
                stages: None,
            }],
            ..model("autumn-spring-festive")
        }
    }

    #[test]
    fn the_lower_divisions_have_dates_of_their_own() {
        let m = two_speeds();
        assert!(!m.is_lower(0) && m.is_lower(1) && m.is_lower(4));
        assert!(!model("autumn-spring-festive").is_lower(4));
        let (top, low) = (
            season_dates(&m.division(0), 2026),
            season_dates(&m.division(1), 2026),
        );
        assert_eq!(top, season_dates(&m, 2026));
        assert_eq!(
            (low.league_start, low.league_end, low.decider),
            (d(2026, 8, 15), d(2027, 5, 1), d(2027, 5, 5))
        );
        assert_eq!(low.playoffs, [d(2027, 5, 8), d(2027, 5, 12)]);
        assert_eq!((low.playouts, top.playouts), (vec![d(2027, 5, 9)], vec![]));
        assert_eq!(
            (low.start, low.end, &low.cup),
            (top.start, top.end, &top.cup)
        );
        assert_eq!(m.division(3).midweek, Weekday::Tue);
        assert_eq!(m.division(0).midweek, m.midweek);
        let defaults = shipped().defaults;
        let blocked = |tier| blocked_ranges(&m.division(tier), &defaults, 2026).len();
        let windows = 2 * defaults.international_windows.len();
        assert_eq!(
            (blocked(0), blocked(1)),
            (m.breaks.len() + windows, m.breaks.len())
        );
        // 46 rounds fit when the weeks of the continental competitions are not closed
        let slots = plan_league(&m.division(1), &shipped().defaults, 2026, 46, &[], &[]).unwrap();
        assert!(
            slots
                .iter()
                .flat_map(|s| &s.days)
                .all(|&(day, _)| day <= low.league_end)
        );
    }

    #[test]
    fn divisions_may_have_three_sets_of_dates() {
        let mut m = two_speeds();
        let third = LowerDivisions {
            from: 3,
            league_end: DateRule {
                day: 20,
                month: 4,
                ..m.lower[0].league_end
            },
            ..m.lower[0].clone()
        };
        m.lower.push(third);
        assert_eq!([0, 1, 2, 5].map(|tier| m.dates_of(tier)), [0, 1, 2, 2]);
        let end = |tier| season_dates(&m.division(tier), 2026).league_end;
        assert_eq!((end(1), end(2)), (d(2027, 5, 1), d(2027, 4, 20)));
    }

    #[test]
    fn assign_days_follows_weights() {
        let slot = RoundSlot {
            days: vec![(d(2026, 8, 7), 1), (d(2026, 8, 8), 5), (d(2026, 8, 9), 4)],
        };
        let days = assign_days(&slot, 9, 0);
        let count = |x| days.iter().filter(|&&day| day == x).count();
        assert_eq!(
            (
                count(d(2026, 8, 7)),
                count(d(2026, 8, 8)),
                count(d(2026, 8, 9))
            ),
            (1, 4, 4)
        );
        assert_ne!(assign_days(&slot, 9, 1), days);
    }
}
