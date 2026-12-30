//! Competitions between nations as data: what they share, then each one with its format and dates.

use std::collections::BTreeSet;

use ofm_core::Date;
use serde::{Deserialize, Serialize};

use crate::economy::Curve;
use crate::rules::{
    Criterion, Defaults, Discipline, RESOLVED, RulesError, Squad, ensure, in_file, parse,
};
use crate::{DateRule, Interval, MAX_SQUAD, Position, Stage};

pub(crate) const COMMON: &str = "international/common.toml";

/// Weekday patterns repeat every 28 years between 1901 and 2099.
const FIRST_CHECKED_YEAR: i32 = 2026;
const CHECKED_YEARS: i32 = 28;

/// Of nations, by the matches they played.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationRankingRules {
    /// Points of the strongest nation of a new world, and what each of the next ones has less.
    pub best: i32,
    pub step: i32,
    /// What a friendly matters.
    pub friendly: i32,
    /// Result expected from a gap in points, in thousandths of a win.
    pub expected: Curve,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallUpRules {
    pub places: Vec<(Position, u8)>,
    /// Tenths of a level, at most: for playing every match of his club, and for `veteran` caps.
    pub playing: i32,
    pub experience: i32,
    pub veteran: u16,
    /// Age from which he may leave the team of his nation after a summer tournament.
    pub retire_from: u8,
    /// Odds in thousandths at that age, and as much more each year.
    pub retire: u16,
}

impl CallUpRules {
    pub fn size(&self) -> usize {
        self.places.iter().map(|p| usize::from(p.1)).sum()
    }
}

/// The caps and goals the players of a new world are given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PastCaps {
    /// Age of the first one.
    pub debut: u8,
    /// Fewest and most caps in a year.
    pub per_year: [u8; 2],
    /// Goals in a thousand matches.
    pub goals: Vec<(Position, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NationsFormat {
    /// Every nation in a group of its division; the best of the first division play for the title.
    Divisions,
    /// Qualifying groups and play-offs, then a final tournament in the country of a host.
    Qualified,
}

/// A round and the days of each of its legs, or of each matchday of its groups.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationsStage {
    pub stage: Stage,
    pub legs: Vec<Interval>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationsCompetition {
    /// File name without extension.
    #[serde(default)]
    pub key: String,
    pub name: String,
    /// From 1, without a gap.
    pub order: u8,
    /// Year the first edition starts in; dates are relative to it.
    pub first: i32,
    pub every: u8,
    /// Day of the draw.
    pub open: DateRule,
    pub format: NationsFormat,
    /// What a match matters to the ranking of nations: up to the qualifying rounds or the groups of the
    /// divisions, then after them.
    pub weight: [i32; 2],
    pub tie_breakers: Vec<Criterion>,
    pub stages: Vec<NationsStage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct International {
    /// Below this, a world holds no international competition.
    pub min_nations: u8,
    /// Nations in a group, at most.
    pub group: u8,
    /// Nations in a division; half of it when the world has fewer.
    pub division: u8,
    /// `[nations, places]`: places of a final tournament from that many nations, host included.
    pub places: Vec<[u8; 2]>,
    pub friendlies: String,
    /// Days between the choice of an opponent and the friendly window.
    pub friendly_notice: u8,
    /// Inherited from the defaults when absent.
    #[serde(default)]
    pub squad: Option<Squad>,
    #[serde(default)]
    pub discipline: Option<Discipline>,
    pub ranking: NationRankingRules,
    pub call_up: CallUpRules,
    pub past: PastCaps,
    #[serde(default)]
    pub competitions: Vec<NationsCompetition>,
}

impl NationsCompetition {
    /// Whether an edition starts in `year`.
    pub fn held(&self, year: i32) -> bool {
        year >= self.first && (year - self.first) % i32::from(self.every) == 0
    }

    pub fn stage(&self, stage: Stage) -> Option<&NationsStage> {
        self.stages.iter().find(|s| s.stage == stage)
    }

    /// The days of a leg, or of a matchday, from 0, of the edition that starts in `year`.
    pub fn days(&self, stage: Stage, leg: usize, year: i32) -> Vec<Date> {
        let rounds = self.stage(stage).expect("a round of this format");
        let (first, last) = rounds.legs[leg].resolve(year);
        (0..=last.days() - first.days())
            .map(|i| first.add_days(i))
            .collect()
    }

    /// The day of the draw and that of the final.
    pub fn span(&self, year: i32) -> (Date, Date) {
        let last = *self.days(Stage::Final, 0, year).last().expect("a day");
        (self.open.resolve(year), last)
    }

    /// Whether a round belongs to the tournament of the summer, out of the windows.
    pub fn in_finals(&self, stage: Stage) -> bool {
        self.format == NationsFormat::Qualified && !stage.is_qualifying()
    }

    fn check(&self, rules: &International, defaults: &Defaults) -> Result<(), RulesError> {
        ensure(self.every > 0, "every", "au moins un an")?;
        ensure(
            self.weight.iter().all(|w| (1..=100).contains(w)),
            "weight",
            "de 1 à 100",
        )?;
        self.open.check().or_else(|p| ensure(false, "open", p))?;
        ensure(
            self.open.resolve(self.first).ymd().0 == self.first,
            "open",
            "un jour de l'année où l'édition commence",
        )?;
        let round_robin = 2 * (usize::from(rules.group) - 1);
        let wanted: &[(Stage, usize)] = match self.format {
            NationsFormat::Divisions => &[
                (Stage::League, round_robin),
                (Stage::Quarter, 2),
                (Stage::Semi, 1),
                (Stage::Final, 1),
            ],
            NationsFormat::Qualified => &[
                (Stage::Q1, round_robin),
                (Stage::Playoff, 2),
                (Stage::League, round_robin / 2),
                (Stage::Quarter, 1),
                (Stage::Semi, 1),
                (Stage::Final, 1),
            ],
        };
        let read: Vec<(Stage, usize)> = (self.stages.iter())
            .map(|s| (s.stage, s.legs.len()))
            .collect();
        ensure(
            read == wanted,
            "stages",
            format!("tours et journées attendus : {wanted:?}, lus : {read:?}"),
        )?;
        for (i, s) in self.stages.iter().enumerate() {
            for (j, leg) in s.legs.iter().enumerate() {
                let key = format!("stages[{i}].legs[{j}]");
                leg.check().or_else(|p| ensure(false, &key, p))?;
                ensure(
                    leg.days == s.legs[0].days && leg.days <= 7,
                    &key,
                    "autant de jours à chaque journée d'un tour, sept au plus",
                )?;
            }
        }
        for year in FIRST_CHECKED_YEAR..FIRST_CHECKED_YEAR + CHECKED_YEARS {
            self.check_dates(defaults, year)
                .or_else(|p| ensure(false, "stages", format!("édition {year} : {p}")))?;
        }
        Ok(())
    }

    /// Rest between the matches of a nation, and official matches inside the windows.
    fn check_dates(&self, defaults: &Defaults, year: i32) -> Result<(), String> {
        let rest = i32::from(defaults.min_rest_days);
        let windows: Vec<(Date, Date)> = [year, year + 1]
            .iter()
            .flat_map(|&y| {
                defaults
                    .international_windows
                    .iter()
                    .map(move |w| w.resolve(y))
            })
            .collect();
        let mut before = self.open.resolve(year);
        for s in &self.stages {
            for (i, leg) in s.legs.iter().enumerate() {
                let (first, last) = leg.resolve(year);
                // nations keep their day from one matchday to the next
                let gap = if i > 0 {
                    first.days() - before.days()
                } else {
                    rest
                };
                if gap < rest || i == 0 && first <= before {
                    return Err(format!(
                        "{:?} : la journée du {first} vient trop tôt",
                        s.stage
                    ));
                }
                before = if i + 1 < s.legs.len() {
                    first
                } else {
                    last.add_days(rest - 1)
                };
                let inside = |w: &(Date, Date)| w.0 <= first && last <= w.1;
                if !self.in_finals(s.stage) && !windows.iter().any(inside) {
                    return Err(format!(
                        "{:?} : la journée du {first} sort des fenêtres internationales",
                        s.stage
                    ));
                }
            }
        }
        Ok(())
    }
}

impl International {
    pub fn squad(&self) -> Squad {
        self.squad.expect(RESOLVED)
    }

    pub fn discipline(&self) -> Discipline {
        self.discipline.expect(RESOLVED)
    }

    /// Places of a final tournament in a world of `nations`, host included.
    pub fn places(&self, nations: usize) -> usize {
        let fits = |p: &&[u8; 2]| usize::from(p[0]) <= nations;
        (self.places.iter().rev().find(fits)).map_or(0, |p| p[1].into())
    }

    /// Nations in each division but the last one.
    pub fn division(&self, nations: usize) -> usize {
        let full = usize::from(self.division);
        if nations < full { full / 2 } else { full }
    }

    pub fn check(&self, defaults: &Defaults) -> Result<(), RulesError> {
        self.check_common().map_err(in_file(COMMON))?;
        for (i, c) in self.competitions.iter().enumerate() {
            ensure(
                usize::from(c.order) == i + 1,
                "order",
                format!(
                    "rang {} : les rangs vont de 1 à {} sans trou",
                    c.order,
                    self.competitions.len()
                ),
            )
            .and_then(|()| c.check(self, defaults))
            .map_err(in_file(&format!("international/{}.toml", c.key)))?;
        }
        Ok(())
    }

    fn check_common(&self) -> Result<(), RulesError> {
        (self.squad().check("squad")).and_then(|()| self.discipline().check("discipline"))?;
        ensure(
            self.group == 4,
            "group",
            "seuls les groupes de 4 sont gérés",
        )?;
        ensure(
            [8, 16].contains(&self.division) && self.min_nations >= self.division / 2,
            "division",
            "8 ou 16 nations, et min_nations au moins la moitié",
        )?;
        ensure(
            self.places
                .first()
                .is_some_and(|p| p[0] <= self.min_nations)
                && self.places.windows(2).all(|p| p[0][0] < p[1][0])
                && (self.places.iter()).all(|p| [4, 8, 16].contains(&p[1]) && p[1] < p[0]),
            "places",
            "nations croissantes à partir de min_nations, 4, 8 ou 16 places, moins que de nations",
        )?;
        ensure(
            self.friendly_notice > 0,
            "friendly_notice",
            "au moins un jour",
        )?;
        let r = &self.ranking;
        r.expected.check("ranking.expected")?;
        ensure(
            r.step >= 0 && r.best - r.step * i32::from(u8::MAX) > -10_000 && r.friendly >= 0,
            "ranking",
            "step et friendly positifs, best assez grand",
        )?;
        let c = &self.call_up;
        let each = |places: &mut dyn Iterator<Item = Position>, key: &str| {
            let all: Vec<Position> = places.collect();
            let unique: BTreeSet<Position> = all.iter().copied().collect();
            ensure(
                all.len() == Position::COUNT && unique.len() == Position::COUNT,
                key,
                "une ligne par poste",
            )
        };
        each(&mut c.places.iter().map(|p| p.0), "call_up.places")?;
        each(&mut self.past.goals.iter().map(|p| p.0), "past.goals")?;
        let least = crate::ELEVEN + usize::from(self.squad().bench);
        ensure(
            (least..=MAX_SQUAD).contains(&c.size()) && c.places.iter().all(|p| p.1 > 0),
            "call_up.places",
            format!(
                "{} joueurs : de {least}, une feuille complète, à {MAX_SQUAD}, au moins un par poste",
                c.size()
            ),
        )?;
        ensure(
            (0..=50).contains(&c.playing)
                && (0..=50).contains(&c.experience)
                && c.veteran > 0
                && c.retire <= 1_000,
            "call_up",
            "playing et experience de 0 à 50, veteran non nul, retire au plus 1000",
        )?;
        let [few, many] = self.past.per_year;
        ensure(few <= many, "past.per_year", "bornes dans l'ordre")
    }
}

pub fn from_international_texts(
    common: &str,
    competitions: &[(&str, &str)],
    defaults: &Defaults,
) -> Result<International, RulesError> {
    let mut rules: International = parse(COMMON, common)?;
    for (file, text) in competitions {
        let mut c: NationsCompetition = parse(&format!("international/{file}"), text)?;
        c.key = file.trim_end_matches(".toml").to_string();
        rules.competitions.push(c);
    }
    rules.squad.get_or_insert(defaults.squad);
    rules.discipline.get_or_insert(defaults.discipline);
    rules.competitions.sort_by_key(|c| c.order);
    rules.check(defaults)?;
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;

    fn shipped() -> RuleSet {
        RuleSet::load_dir(&data_dir()).unwrap()
    }

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn shipped_international_rules_load() {
        let rules = shipped().international.unwrap();
        let names: Vec<&str> = rules.competitions.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(names, ["divisions", "championship", "world"]);
        assert_eq!(rules.call_up.size(), 26);
        assert_eq!([7, 8, 20, 40].map(|n| rules.places(n)), [0, 4, 8, 16]);
        assert_eq!([8, 15, 16, 40].map(|n| rules.division(n)), [8, 8, 16, 16]);
    }

    /// As in real life: divisions in the autumn of even years, qualifiers in that of odd years, and a
    /// tournament every even summer, one of the continent then one of the world.
    #[test]
    fn a_cycle_follows_the_real_calendar() {
        let rules = shipped().international.unwrap();
        let held = |year: i32| -> Vec<&str> {
            let all = rules.competitions.iter().filter(|c| c.held(year));
            all.map(|c| c.key.as_str()).collect()
        };
        assert_eq!(
            [2025, 2026, 2027, 2028, 2029, 2030, 2031].map(held),
            [
                vec![],
                vec!["divisions"],
                vec!["championship"],
                vec!["divisions"],
                vec!["world"],
                vec!["divisions"],
                vec!["championship"]
            ]
        );
        let [divisions, championship, _] = &rules.competitions[..] else {
            panic!("trois compétitions");
        };
        // the window of the autumn of 2026: from 21 September to 6 October
        assert_eq!(divisions.days(Stage::League, 0, 2026)[0], d(2026, 9, 24));
        assert_eq!(divisions.days(Stage::League, 3, 2026)[2], d(2026, 10, 5));
        assert_eq!(divisions.span(2026).1, d(2027, 6, 13));
        assert_eq!(championship.days(Stage::League, 0, 2027)[0], d(2028, 6, 16));
        assert_eq!(championship.span(2027).1, d(2028, 7, 9));
        assert!(championship.in_finals(Stage::League) && !divisions.in_finals(Stage::League));
    }

    #[test]
    fn a_mistake_is_told_with_its_file_and_key() {
        let dir = data_dir().join("international");
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let common = read("common.toml");
        let divisions = read("divisions.toml");
        let defaults = shipped().defaults;
        let told = |common: &str, divisions: &str| {
            let all = [("divisions.toml", divisions)];
            let e = from_international_texts(common, &all, &defaults).unwrap_err();
            (e.file, e.key, e.problem)
        };
        let (file, key, problem) = told(
            &common,
            &divisions.replace("day = 9, weekday = \"sun\"", "day = 8, weekday = \"sat\""),
        );
        assert_eq!(
            (file.as_str(), key.as_str()),
            ("international/divisions.toml", "stages")
        );
        assert!(problem.contains("trop tôt"), "{problem}");
        let late = divisions
            .replace("month = 11, day = 6,", "month = 11, day = 20,")
            .replace("month = 11, day = 9,", "month = 11, day = 23,");
        assert!(told(&common, &late).2.contains("sort des fenêtres"));
        let (file, key, _) = told(
            &common.replace("[\"striker\", 3]", "[\"winger\", 3]"),
            &divisions,
        );
        assert_eq!((file.as_str(), key.as_str()), (COMMON, "call_up.places"));
        assert_eq!(
            told(&common.replace("group = 4", "group = 6"), &divisions).1,
            "group"
        );
        assert_eq!(
            told(&common, &divisions.replace("order = 1", "order = 2")).1,
            "order"
        );
    }
}
