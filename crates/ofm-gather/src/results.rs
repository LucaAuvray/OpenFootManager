//! What matches say: the strength of each team, and the days of a season to play.

use std::collections::BTreeMap;

use ofm_core::Date;

use crate::wiki;

pub struct Match {
    pub home: String,
    pub away: String,
    /// Goals of the home team over those of the other one.
    pub margin: i32,
    /// 1 for the matches of the season being played.
    pub weight: f64,
}

/// The matches played in the grid of a season page; teams go by the titles of their pages.
pub fn grid(text: &str, weight: f64) -> Vec<Match> {
    let tables = wiki::templates(&wiki::clean(text), |name| {
        name.starts_with("#invoke:sports")
    });
    let params = || tables.iter().flat_map(|(_, table)| &table.params);
    let names: BTreeMap<&str, String> = params()
        .filter_map(|(key, value)| {
            let page = wiki::link(value).map_or_else(|| wiki::plain(value), |(page, _)| page);
            Some((key.strip_prefix("name_")?, page))
        })
        .collect();
    let mut matches = BTreeMap::new();
    for (key, value) in params() {
        let teams = key.strip_prefix("match_").and_then(|t| t.split_once('_'));
        let Some((home, away)) = teams else { continue };
        let teams = names.get(home).zip(names.get(away));
        if let (Some((home, away)), Some((own, other))) = (teams, score(value)) {
            let one = Match {
                home: home.clone(),
                away: away.clone(),
                margin: own - other,
                weight,
            };
            // the same grid may be there twice
            matches.insert(key, one);
        }
    }
    matches.into_values().collect()
}

/// "2–1", whatever stands around.
fn score(text: &str) -> Option<(i32, i32)> {
    let text = text.replace(['–', '−'], "-");
    text.match_indices('-').find_map(|(at, _)| {
        let digit = |c: char| c.is_ascii_digit();
        let own = text[..at].rsplit(|c| !digit(c)).next()?.parse().ok()?;
        let other = text[at + 1..].split(|c| !digit(c)).next()?.parse().ok()?;
        Some((own, other))
    })
}

/// Largest margin that counts: beyond, a match says little more.
const WIDE: f64 = 3.0;
const ROUNDS: usize = 400;

/// Goals each team is worth over an average one, those that explain the margins best. `still` matches against a team of
/// its own strength are added to each, so that a few matches do not say too much.
pub fn ratings(matches: &[Match], still: f64) -> BTreeMap<String, f64> {
    let mut worth: BTreeMap<String, f64> = BTreeMap::new();
    let mut home_edge = 0.0;
    for m in matches {
        worth.entry(m.home.clone()).or_default();
        worth.entry(m.away.clone()).or_default();
    }
    let played: f64 = matches.iter().map(|m| m.weight).sum();
    for _ in 0..ROUNDS {
        let mut sums: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
        let mut edge = 0.0;
        for m in matches {
            let margin = f64::from(m.margin).clamp(-WIDE, WIDE);
            let (home, away) = (worth[&m.home], worth[&m.away]);
            let mut add = |team, value: f64| {
                let sum = sums.entry(team).or_default();
                sum.0 += m.weight * value;
                sum.1 += m.weight;
            };
            add(&m.home, margin - home_edge + away);
            add(&m.away, home - margin + home_edge);
            edge += m.weight * (margin - home + away);
        }
        let next: Vec<(String, f64)> = (sums.into_iter())
            .map(|(team, (sum, weight))| (team.to_owned(), sum / (weight + still)))
            .collect();
        worth.extend(next);
        home_edge = edge / played.max(1.0);
    }
    worth
}

#[derive(Debug, PartialEq, Eq)]
pub struct Fixture {
    pub round: u8,
    pub date: Date,
    pub home: String,
    pub away: String,
}

pub const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// 1 for "Jan" or "January".
pub fn month(word: &str) -> Option<u8> {
    let start = word.get(..3)?.to_lowercase();
    let at = MONTHS.iter().position(|m| *m == start)?;
    Some(at as u8 + 1)
}

/// The season of a text file: a title a round, a line a day, a line a match (`20:45  A  v  B  4-0`).
pub fn fixtures(text: &str, first_year: i32) -> Vec<Fixture> {
    let (mut round, mut date) = (0, None);
    let mut found = Vec::new();
    for line in text.lines() {
        let bare = line.trim();
        if let Some(title) = bare.strip_prefix('▪') {
            let digits = title.split(|c: char| !c.is_ascii_digit());
            round = digits
                .filter_map(|d| d.parse().ok())
                .next()
                .unwrap_or(round);
        } else if let Some((home, away)) = bare.split_once(" v ") {
            // two spaces or more between a name and what follows
            let home = home.trim().rsplit("  ").next().unwrap_or_default().trim();
            let away = away.trim().split("  ").next().unwrap_or_default().trim();
            if let Some(date) = date {
                found.push(Fixture {
                    round,
                    date,
                    home: home.to_owned(),
                    away: away.to_owned(),
                });
            }
        } else if let [_, name, day, ref rest @ ..] =
            bare.split_whitespace().collect::<Vec<_>>()[..]
            && let (Some(month), Ok(day)) = (month(name), day.parse())
        {
            let year = first_year + i32::from(month < 7);
            let year = rest.first().and_then(|y| y.parse().ok()).unwrap_or(year);
            date = Date::from_ymd(year, month, day).or(date);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_of_a_season_is_read_with_the_pages_of_its_teams() {
        let text = "{{#invoke:Sports table|main|style=WDL\n|name_AA=[[FC A|A]]<ref>x</ref>\n|name_BB={{nowrap|[[Stade B]]}} |name_CC=C\n}}\n\
            {{#invoke:Sports results|main\n|match_AA_BB= 2–1\n|match_BB_AA=<!-- 3-0 -->\n|match_CC_AA={{abbr|0–3|forfait}}\n|match_AA_ZZ=1–1\n}}";
        let found = grid(text, 0.5);
        let found: Vec<_> = (found.iter())
            .map(|m| (&*m.home, &*m.away, m.margin))
            .collect();
        assert_eq!(found, [("FC A", "Stade B", 1), ("C", "FC A", -3)]);
    }

    #[test]
    fn ratings_explain_the_margins() {
        // A beats B by one and C by two on neutral ground; B beats C by one
        let one = |home: &str, away: &str, margin| Match {
            home: home.into(),
            away: away.into(),
            margin,
            weight: 1.0,
        };
        let matches = [
            one("A", "B", 1),
            one("B", "A", -1),
            one("A", "C", 2),
            one("C", "A", -2),
            one("B", "C", 1),
            one("C", "B", -1),
        ];
        let exact = ratings(&matches, 0.0);
        for (team, worth) in [("A", 1.0), ("B", 0.0), ("C", -1.0)] {
            assert!((exact[team] - worth).abs() < 0.01, "{exact:?}");
        }
        assert!(ratings(&matches, 2.0)["A"] < 0.9);
    }

    #[test]
    fn a_season_file_gives_rounds_and_days() {
        let text = "= Ligue 2026/27\n\n# Matches  4\n\n▪ Matchday 1\n  Fri Aug 21 2026\n    20:45  FC A de B  v Stade C     4-0 (0-0)\n  Sat Aug 22\n           D v A Vaillante\n▪ Matchday 17\n  Sun Jan 3\n    15:00  Stade C   v FC A de B\n";
        let day = |y, m, d| Date::from_ymd(y, m, d).unwrap();
        let one = |round, date, home: &str, away: &str| Fixture {
            round,
            date,
            home: home.into(),
            away: away.into(),
        };
        let expected = [
            one(1, day(2026, 8, 21), "FC A de B", "Stade C"),
            one(1, day(2026, 8, 22), "D", "A Vaillante"),
            one(17, day(2027, 1, 3), "Stade C", "FC A de B"),
        ];
        assert_eq!(fixtures(text, 2026), expected);
    }
}
