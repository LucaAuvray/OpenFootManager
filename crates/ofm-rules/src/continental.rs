//! Continental competitions as data: the confederation (access list, coefficient scales,
//! invented history), each competition (rounds, paths, dates, bonuses) and their dates.

use crate::economy::{Control, Prizes};
use crate::rules::{
    Criterion, Defaults, Discipline, RESOLVED, RulesError, Squad, ensure, in_file, parse,
};
use crate::{DateRule, Interval, check_plans};
use ofm_core::{Date, Weekday};
use serde::{Deserialize, Serialize};

/// A round of a continental competition. The value is the round number stored in fixtures and
/// entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Stage {
    Q1 = 1,
    Q2 = 2,
    Q3 = 3,
    Playoff = 4,
    League = 5,
    KnockoutPlayoff = 6,
    Last16 = 7,
    Quarter = 8,
    Semi = 9,
    Final = 10,
}

impl Stage {
    pub const ALL: [Stage; 10] = [
        Stage::Q1,
        Stage::Q2,
        Stage::Q3,
        Stage::Playoff,
        Stage::League,
        Stage::KnockoutPlayoff,
        Stage::Last16,
        Stage::Quarter,
        Stage::Semi,
        Stage::Final,
    ];

    pub fn round(self) -> u8 {
        self as u8
    }

    pub fn from_round(round: u8) -> Option<Stage> {
        Stage::ALL.get(usize::from(round).checked_sub(1)?).copied()
    }

    /// Qualifying rounds come before the league phase.
    pub fn is_qualifying(self) -> bool {
        self <= Stage::Playoff
    }

    pub fn next(self) -> Option<Stage> {
        Stage::from_round(self.round() + 1)
    }
}

/// Qualifying path: national champions, or the other places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    Champions,
    Main,
}

fn one() -> Vec<u8> {
    vec![1]
}

/// Consecutive match days from `start`; `weights[i]` is the share of matches played on
/// `start + i`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    pub start: DateRule,
    #[serde(default = "one")]
    pub weights: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageRules {
    pub stage: Stage,
    /// Qualifying rounds only.
    #[serde(default)]
    pub paths: Vec<Path>,
    /// Legs of a tie, or matchdays of the league phase.
    pub legs: Vec<Leg>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaguePhase {
    pub size: u16,
    pub pots: u8,
    /// Opponents drawn from each pot.
    pub per_pot: u8,
}

impl LeaguePhase {
    pub fn matchdays(&self) -> u8 {
        self.pots * self.per_pot
    }

    /// Sizes the draw can handle are multiples of this: with one opponent per pot, the clubs of a
    /// pot also meet two by two.
    pub fn step(&self) -> u16 {
        u16::from(self.pots) * if self.per_pot == 1 { 2 } else { 1 }
    }
}

/// Club and nation bonuses, in thousandths of a point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bonus {
    pub participation: u32,
    /// Per place from 24th to 9th of a 36-team league phase.
    pub step_low: u32,
    /// Per place from 9th to 1st.
    pub step_high: u32,
    /// Per knockout round reached from the last 16.
    pub knockout_round: u32,
    /// Floor of a club's league-phase points, bonuses aside.
    #[serde(default)]
    pub minimum: u32,
    /// Club points for an exit in Q1, Q2, Q3 or the play-off round.
    #[serde(default)]
    pub qualifying_exit: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalCompetition {
    /// File name without extension, used by the access list.
    #[serde(default)]
    pub key: String,
    pub name: String,
    pub tier: u8,
    pub league_phase: LeaguePhase,
    pub tie_breakers: Vec<Criterion>,
    pub bonus: Bonus,
    pub prizes: Prizes,
    pub stages: Vec<StageRules>,
}

impl ContinentalCompetition {
    pub fn stage(&self, s: Stage) -> Option<&StageRules> {
        self.stages.iter().find(|r| r.stage == s)
    }
}

/// Who moves up when a titleholder does not need its berth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rebalance {
    /// The best club of the champions path.
    Champions,
    /// The best club of the main path.
    Main,
    /// Every cup winner whose nation ranks below the direct cup places, by one rank.
    Cup,
}

/// Losers of a round of another competition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoserSource {
    pub competition: String,
    pub stage: Stage,
    /// `None`: every path of that round.
    #[serde(default)]
    pub path: Option<Path>,
}

/// One line of the access list: who enters which round of which competition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessLine {
    pub competition: String,
    pub stage: Stage,
    #[serde(default)]
    pub path: Option<Path>,
    /// Nation ranks covered, inclusive, for a `place` or `cup` line.
    #[serde(default)]
    pub ranks: Option<[u8; 2]>,
    /// League position.
    #[serde(default)]
    pub place: Option<u8>,
    /// The cup winner.
    #[serde(default)]
    pub cup: bool,
    /// The holder of this competition.
    #[serde(default)]
    pub titleholder: Option<String>,
    /// With `titleholder`: who takes the berth when the holder does not need it.
    #[serde(default)]
    pub rebalance: Option<Rebalance>,
    /// Places given to the nations with the best coefficient of the last season.
    #[serde(default)]
    pub performance: Option<u8>,
    #[serde(default)]
    pub losers: Option<LoserSource>,
}

/// The invented coefficients before the first season.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// Season value of the strongest nation, in thousandths.
    pub best: u32,
    /// Ratio, per thousand, between a nation and the next stronger one.
    pub decay_permille: u16,
    pub noise_percent: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalSupercup {
    pub name: String,
    pub date: Leg,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confederation {
    pub name: String,
    /// Ranks the access list describes: the most nations a world may have.
    pub ranks: u8,
    /// Opening of a continental season, relative to the year it starts.
    pub open: DateRule,
    /// Below this, a competition is not held.
    pub min_size: u16,
    /// Nation points for a win and a draw, in thousandths.
    pub win: u32,
    pub draw: u32,
    /// Seasons summed into a coefficient.
    pub seasons: u8,
    /// The ranking at the end of season n sets the access list of season n + delay.
    pub access_delay: u8,
    /// A club's coefficient is at least this share of its nation's.
    pub club_share_permille: u16,
    /// Inherited from the defaults when absent.
    #[serde(default)]
    pub squad: Option<Squad>,
    #[serde(default)]
    pub discipline: Option<Discipline>,
    /// Of the clubs that take part.
    pub control: Control,
    pub supercup: ContinentalSupercup,
    pub history: History,
    pub access: Vec<AccessLine>,
    #[serde(default)]
    pub competitions: Vec<ContinentalCompetition>,
}

impl Confederation {
    pub fn squad(&self) -> Squad {
        self.squad.expect(RESOLVED)
    }

    pub fn discipline(&self) -> Discipline {
        self.discipline.expect(RESOLVED)
    }

    pub fn competition_index(&self, key: &str) -> Option<usize> {
        self.competitions.iter().position(|c| c.key == key)
    }

    /// Checks the confederation and its competitions; errors name the file and the key.
    pub fn check(&self, defaults: &Defaults) -> Result<(), RulesError> {
        const CONF: &str = "continental/confederation.toml";
        (self.squad().check("squad"))
            .and_then(|()| self.discipline().check("discipline"))
            .map_err(in_file(CONF))?;
        ensure(self.ranks > 0, "ranks", "au moins un rang").map_err(in_file(CONF))?;
        ensure(self.seasons > 0, "seasons", "au moins une saison").map_err(in_file(CONF))?;
        ensure(self.min_size >= 2, "min_size", "au moins 2 clubs").map_err(in_file(CONF))?;
        ensure(
            self.club_share_permille <= 1000,
            "club_share_permille",
            "au plus 1000",
        )
        .map_err(in_file(CONF))?;
        ensure(
            self.history.decay_permille <= 1000 && self.history.noise_percent <= 100,
            "history",
            "decay_permille au plus 1000, noise_percent au plus 100",
        )
        .map_err(in_file(CONF))?;
        self.open
            .check()
            .or_else(|p| ensure(false, "open", p))
            .and_then(|()| check_leg("supercup.date", &self.supercup.date))
            .map_err(in_file(CONF))?;
        ensure(!self.competitions.is_empty(), "", "aucune compétition")
            .map_err(in_file("continental/"))?;
        for (i, c) in self.competitions.iter().enumerate() {
            ensure(
                usize::from(c.tier) == i + 1,
                "tier",
                format!(
                    "rang {} : les rangs vont de 1 à {} sans trou",
                    c.tier,
                    self.competitions.len()
                ),
            )
            .and_then(|()| c.check(self.min_size))
            .map_err(in_file(&format!("continental/{}.toml", c.key)))?;
        }
        for (i, line) in self.access.iter().enumerate() {
            self.check_line(&format!("access[{i}]"), line)
                .map_err(in_file(CONF))?;
        }
        check_plans(self)
            .or_else(|p| ensure(false, "access", p))
            .map_err(in_file(CONF))?;
        check_continental(self, defaults, FIRST_CHECKED_YEAR, CHECKED_SEASONS).map_err(|p| {
            RulesError {
                file: "continental/".into(),
                key: String::new(),
                problem: p,
            }
        })
    }

    fn check_line(&self, key: &str, line: &AccessLine) -> Result<(), RulesError> {
        let domestic = line.place.is_some() || line.cup;
        let sources = [
            domestic,
            line.titleholder.is_some(),
            line.performance.is_some(),
            line.losers.is_some(),
        ];
        ensure(
            sources.iter().filter(|&&s| s).count() == 1 && !(line.place.is_some() && line.cup),
            key,
            "une seule source par ligne : place, cup, titleholder, performance ou losers",
        )?;
        ensure(
            domestic == line.ranks.is_some(),
            &format!("{key}.ranks"),
            "ranks accompagne place ou cup, et eux seuls",
        )?;
        if let Some([a, b]) = line.ranks {
            ensure(
                1 <= a && a <= b && b <= self.ranks,
                &format!("{key}.ranks"),
                format!("[{a}, {b}] : rangs de 1 à {}, croissants", self.ranks),
            )?;
        }
        ensure(
            line.titleholder.is_some() == line.rebalance.is_some(),
            &format!("{key}.rebalance"),
            "rebalance accompagne titleholder, et lui seul",
        )?;
        ensure(line.place != Some(0), &format!("{key}.place"), "position 0")?;
        ensure(
            line.performance != Some(0),
            &format!("{key}.performance"),
            "au moins une place",
        )?;
        let target = self.competition_index(&line.competition);
        let Some(target) = target else {
            return ensure(
                false,
                &format!("{key}.competition"),
                format!("compétition « {} » inconnue", line.competition),
            );
        };
        check_entry_stage(
            &format!("{key}.stage"),
            &self.competitions[target],
            line.stage,
            line.path,
        )?;
        if let Some(holder) = &line.titleholder {
            ensure(
                self.competition_index(holder).is_some(),
                &format!("{key}.titleholder"),
                format!("compétition « {holder} » inconnue"),
            )?;
        }
        if let Some(src) = &line.losers {
            let k = format!("{key}.losers");
            let Some(source) = self.competition_index(&src.competition) else {
                return ensure(
                    false,
                    &k,
                    format!("compétition « {} » inconnue", src.competition),
                );
            };
            ensure(
                source < target,
                &k,
                "les repêchés viennent d'une compétition de rang supérieur",
            )?;
            let rules = self.competitions[source].stage(src.stage);
            ensure(
                src.stage.is_qualifying() && rules.is_some(),
                &k,
                format!(
                    "{:?} n'est pas un tour qualificatif de {}",
                    src.stage, src.competition
                ),
            )?;
            if let (Some(p), Some(r)) = (src.path, rules) {
                ensure(
                    r.paths.contains(&p),
                    &k,
                    format!("voie {p:?} absente de ce tour"),
                )?;
            }
        }
        Ok(())
    }
}

/// A line may only enter a qualifying round (with one of its paths) or the league phase.
fn check_entry_stage(
    key: &str,
    c: &ContinentalCompetition,
    stage: Stage,
    path: Option<Path>,
) -> Result<(), RulesError> {
    let Some(rules) = c.stage(stage) else {
        return ensure(false, key, format!("tour {stage:?} absent de {}", c.key));
    };
    match (stage.is_qualifying(), path) {
        (true, Some(p)) => ensure(
            rules.paths.contains(&p),
            key,
            format!("voie {p:?} absente du tour {stage:?}"),
        ),
        (true, None) => ensure(false, key, "un tour qualificatif demande une voie (path)"),
        (false, None) => ensure(
            stage == Stage::League,
            key,
            "on entre en qualification ou en phase de ligue",
        ),
        (false, Some(_)) => ensure(false, key, "la phase de ligue n'a pas de voie"),
    }
}

fn check_leg(key: &str, leg: &Leg) -> Result<(), RulesError> {
    leg.start.check().or_else(|p| ensure(false, key, p))?;
    ensure(
        (1..=3).contains(&leg.weights.len()) && leg.weights.iter().all(|&w| w > 0),
        &format!("{key}.weights"),
        "de 1 à 3 jours, chacun de poids non nul",
    )
}

impl ContinentalCompetition {
    fn check(&self, min_size: u16) -> Result<(), RulesError> {
        let lp = self.league_phase;
        ensure(
            lp.pots > 0
                && (1..=2).contains(&lp.per_pot)
                && lp.matchdays().is_multiple_of(2)
                && lp.size.is_multiple_of(lp.step())
                && lp.size >= min_size
                && min_size >= u16::from(lp.pots) * (u16::from(lp.per_pot) + 1),
            "league_phase",
            format!(
                "{} clubs, {} chapeaux, {} par chapeau : 1 ou 2 adversaires par chapeau, nombre pair de journées, chapeaux égaux (et pairs avec 1 adversaire), au moins min_size ({min_size}) clubs, et min_size assez grand pour remplir chaque chapeau",
                lp.size, lp.pots, lp.per_pot
            ),
        )?;
        ensure(
            self.bonus.qualifying_exit.is_empty() || self.bonus.qualifying_exit.len() == 4,
            "bonus.qualifying_exit",
            "aucune valeur, ou une par tour qualificatif (4)",
        )?;
        for (i, w) in self.stages.windows(2).enumerate() {
            ensure(
                w[0].stage < w[1].stage,
                &format!("stages[{}]", i + 1),
                "tours dans l'ordre, chacun une fois",
            )?;
        }
        for s in [
            Stage::Playoff,
            Stage::League,
            Stage::KnockoutPlayoff,
            Stage::Last16,
            Stage::Quarter,
            Stage::Semi,
            Stage::Final,
        ] {
            ensure(
                self.stage(s).is_some(),
                "stages",
                format!("tour {s:?} manquant"),
            )?;
        }
        for (i, s) in self.stages.iter().enumerate() {
            let key = format!("stages[{i}]");
            let legs = match s.stage {
                Stage::League => usize::from(lp.matchdays()),
                Stage::Final => 1,
                _ => 2,
            };
            ensure(
                s.legs.len() == legs,
                &format!("{key}.legs"),
                format!(
                    "{:?} : {legs} jambe(s) attendue(s), {} lue(s)",
                    s.stage,
                    s.legs.len()
                ),
            )?;
            ensure(
                s.stage.is_qualifying() != s.paths.is_empty(),
                &format!("{key}.paths"),
                "une voie au moins en qualification, aucune ensuite",
            )?;
            for (j, leg) in s.legs.iter().enumerate() {
                check_leg(&format!("{key}.legs[{j}]"), leg)?;
            }
        }
        ensure(
            self.stage(Stage::Playoff)
                .is_some_and(|s| s.paths.contains(&Path::Main)),
            "stages",
            "le barrage doit avoir la voie principale (main)",
        )
    }
}

/// Weekday patterns repeat every 28 years between 1901 and 2099.
const FIRST_CHECKED_YEAR: i32 = 2026;
const CHECKED_SEASONS: u32 = 28;

fn leg_dates(leg: &Leg, year: i32) -> Vec<(Date, u8)> {
    let start = leg.start.resolve(year);
    leg.weights
        .iter()
        .enumerate()
        .map(|(i, &w)| (start.add_days(i as i32), w))
        .collect()
}

/// Days of leg `leg` (0-based) of `stage` for the continental season starting in `year`, with
/// their weights.
pub fn leg_days(
    c: &ContinentalCompetition,
    stage: Stage,
    leg: usize,
    year: i32,
) -> Vec<(Date, u8)> {
    leg_dates(&c.stage(stage).expect("stage checked").legs[leg], year)
}

/// Tuesday to Thursday of the week of `days` when they all fall on those days, else the days
/// themselves.
fn week_range(days: &[(Date, u8)]) -> (Date, Date) {
    let (first, last) = (days[0].0, days[days.len() - 1].0);
    let midweek =
        |d: Date| (Weekday::Tue.index()..=Weekday::Thu.index()).contains(&d.weekday().index());
    if days.iter().all(|&(d, _)| midweek(d)) {
        let tue = first.add_days(-i32::from(first.weekday().index() - Weekday::Tue.index()));
        (tue, tue.add_days(2))
    } else {
        (first, last)
    }
}

/// A leg: its competition (`None` for the supercup), its stage and its days.
type LegDays = (Option<usize>, Option<Stage>, Vec<(Date, u8)>);

/// Every leg of every competition and the supercup, as `(competition index or None, stage, days)`.
fn all_legs(conf: &Confederation, year: i32) -> Vec<LegDays> {
    let mut out = vec![(None, None, leg_dates(&conf.supercup.date, year))];
    for (k, c) in conf.competitions.iter().enumerate() {
        for s in &c.stages {
            for leg in &s.legs {
                out.push((Some(k), Some(s.stage), leg_dates(leg, year)));
            }
        }
    }
    out
}

/// Weeks the continental season starting in `year` reserves in national calendars, sorted and
/// merged. Finals and the supercup, single matches between two clubs, reserve nothing: a national
/// match of a finalist moves instead.
pub fn continental_weeks(conf: &Confederation, year: i32) -> Vec<(Date, Date)> {
    let mut ranges: Vec<(Date, Date)> = all_legs(conf, year)
        .iter()
        .filter(|(_, stage, _)| stage.is_some_and(|s| s != Stage::Final))
        .map(|(_, _, days)| week_range(days))
        .collect();
    ranges.sort();
    let mut merged: Vec<(Date, Date)> = Vec::new();
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a.days() <= last.1.days() + 1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// First and last day of the continental season starting in `year`.
pub fn continental_season(year: i32) -> (Date, Date) {
    (
        Date::from_ymd(year, 7, 1).expect("valid"),
        Date::from_ymd(year + 1, 6, 30).expect("valid"),
    )
}

/// Day of the supercup of the season starting in `year`.
pub fn supercup_day(conf: &Confederation, year: i32) -> Date {
    leg_dates(&conf.supercup.date, year)[0].0
}

/// Checks the dates of `seasons` continental seasons from `first_year`: inside the season, out
/// of international windows, with rest between the legs a club can play in a row, and the next
/// opening after the last final.
pub fn check_continental(
    conf: &Confederation,
    defaults: &Defaults,
    first_year: i32,
    seasons: u32,
) -> Result<(), String> {
    let rest = i32::from(defaults.min_rest_days);
    for year in first_year..first_year + seasons as i32 {
        let windows: Vec<(Date, Date)> = [year, year + 1]
            .iter()
            .flat_map(|&y| {
                defaults
                    .international_windows
                    .iter()
                    .map(move |w: &Interval| w.resolve(y))
            })
            .collect();
        let (start, end) = continental_season(year);
        let label = |k: Option<usize>, s: Option<Stage>| match (k, s) {
            (Some(k), Some(s)) => format!("{} {s:?}", conf.competitions[k].key),
            _ => "supercoupe".to_string(),
        };
        for (k, s, days) in all_legs(conf, year) {
            for &(day, _) in &days {
                if day < start || day > end {
                    return Err(format!(
                        "saison {year} : {} le {day} hors de la saison",
                        label(k, s)
                    ));
                }
                if windows.iter().any(|&(a, b)| a <= day && day <= b) {
                    return Err(format!(
                        "saison {year} : {} le {day} dans une pause internationale",
                        label(k, s)
                    ));
                }
            }
        }
        let finals = all_legs(conf, year).into_iter().flat_map(|(.., days)| days);
        let last = finals
            .map(|(day, _)| day)
            .max()
            .expect("a supercup at least");
        let opening = conf.open.resolve(year + 1);
        if opening <= last {
            return Err(format!(
                "saison {year} : l'ouverture de la suivante, le {opening}, ne suit pas le dernier match, le {last}"
            ));
        }
        for c in &conf.competitions {
            let legs: Vec<(Stage, Vec<(Date, u8)>)> = c
                .stages
                .iter()
                .flat_map(|s| s.legs.iter().map(move |l| (s.stage, leg_dates(l, year))))
                .collect();
            for w in legs.windows(2) {
                let (prev, next) = (w[0].1.last().unwrap().0, w[1].1[0].0);
                if next.days() - prev.days() < rest {
                    return Err(format!(
                        "saison {year} : {} {:?} le {next} à moins de {rest} jours du {prev}",
                        c.key, w[1].0
                    ));
                }
            }
        }
        for line in &conf.access {
            let Some(src) = &line.losers else { continue };
            let source =
                &conf.competitions[conf.competition_index(&src.competition).expect("checked")];
            let target =
                &conf.competitions[conf.competition_index(&line.competition).expect("checked")];
            let last = source.stage(src.stage).expect("checked").legs.len() - 1;
            let ends = leg_days(source, src.stage, last, year).last().unwrap().0;
            let starts = leg_days(target, line.stage, 0, year)[0].0;
            if starts.days() - ends.days() < rest + 1 {
                return Err(format!(
                    "saison {year} : les repêchés de {} {:?} (le {ends}) entrent en {} {:?} le {starts}, trop tôt",
                    source.key, src.stage, target.key, line.stage
                ));
            }
        }
        let supercup = leg_dates(&conf.supercup.date, year).last().unwrap().0;
        for c in &conf.competitions {
            let first = leg_days(c, Stage::League, 0, year)[0].0;
            if first.days() - supercup.days() < rest {
                return Err(format!(
                    "saison {year} : la supercoupe du {supercup} est à moins de {rest} jours de la phase de ligue de {}",
                    c.key
                ));
            }
        }
    }
    Ok(())
}

/// Parses `continental/confederation.toml` and the competition files `(name, content)`, then
/// checks them.
pub fn from_continental_texts(
    confederation: &str,
    competitions: &[(&str, &str)],
    defaults: &Defaults,
) -> Result<Confederation, RulesError> {
    let mut conf: Confederation = parse("continental/confederation.toml", confederation)?;
    for (file, text) in competitions {
        let path = format!("continental/{file}");
        let mut c: ContinentalCompetition = parse(&path, text)?;
        c.key = file.trim_end_matches(".toml").to_string();
        conf.competitions.push(c);
    }
    conf.squad.get_or_insert(defaults.squad);
    conf.discipline.get_or_insert(defaults.discipline);
    conf.competitions.sort_by_key(|c| c.tier);
    conf.check(defaults)?;
    Ok(conf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::data_dir;
    use crate::{Defaults, RuleSet};
    use std::collections::BTreeMap;

    fn shipped() -> RuleSet {
        RuleSet::load_dir(&data_dir()).unwrap()
    }

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// Teams declared by domestic lines (place or cup) for ranks `1..=nations`.
    fn domestic_counts(
        conf: &Confederation,
        nations: u8,
    ) -> BTreeMap<(String, Stage, Option<Path>), u32> {
        let mut counts = BTreeMap::new();
        for line in &conf.access {
            let Some([a, b]) = line.ranks else { continue };
            let n = if a > nations {
                0
            } else {
                u32::from(b.min(nations) - a + 1)
            };
            *counts
                .entry((line.competition.clone(), line.stage, line.path))
                .or_insert(0) += n;
        }
        counts
    }

    #[test]
    fn shipped_continental_rules_load() {
        let rules = shipped();
        let conf = rules.continental.as_ref().unwrap();
        assert_eq!(conf.ranks, 55);
        let tiers: Vec<(String, u8)> = conf
            .competitions
            .iter()
            .map(|c| (c.key.clone(), c.tier))
            .collect();
        assert_eq!(
            tiers,
            [("c1".into(), 1), ("c2".into(), 2), ("c3".into(), 3)]
        );
        assert_eq!(conf.competitions[2].league_phase.matchdays(), 6);
    }

    #[test]
    fn access_list_counts_match_the_real_default() {
        let counts = domestic_counts(shipped().continental.as_ref().unwrap(), 55);
        let c = |k: &str, s, p| counts[&(k.to_string(), s, p)];
        assert_eq!(c("c1", Stage::League, None), 25);
        assert_eq!(c("c1", Stage::Q1, Some(Path::Champions)), 32);
        assert_eq!(c("c1", Stage::Q3, Some(Path::Main)), 5);
        assert_eq!(c("c2", Stage::League, None), 12);
        assert_eq!(c("c2", Stage::Q1, Some(Path::Main)), 18);
        assert_eq!(c("c3", Stage::Q1, Some(Path::Main)), 58);
        assert_eq!(c("c3", Stage::Playoff, Some(Path::Main)), 5);
    }

    #[test]
    fn dates_resolve_to_the_real_2026_27_calendar() {
        let conf = shipped().continental.unwrap();
        let day =
            |c: usize, s: Stage, leg: usize| leg_days(&conf.competitions[c], s, leg, 2026)[0].0;
        assert_eq!(day(0, Stage::Q1, 0), d(2026, 7, 7));
        assert_eq!(day(0, Stage::League, 0), d(2026, 9, 8));
        assert_eq!(
            leg_days(&conf.competitions[0], Stage::League, 0, 2026).len(),
            3
        );
        assert_eq!(day(0, Stage::League, 3), d(2026, 11, 3));
        assert_eq!(day(0, Stage::League, 7), d(2027, 1, 27));
        assert_eq!(day(0, Stage::Last16, 1), d(2027, 3, 16));
        assert_eq!(day(0, Stage::Final, 0), d(2027, 6, 5));
        assert_eq!(day(1, Stage::League, 0), d(2026, 9, 16));
        assert_eq!(day(1, Stage::Final, 0), d(2027, 5, 26));
        assert_eq!(day(2, Stage::League, 5), d(2026, 12, 17));
        assert_eq!(day(2, Stage::Final, 0), d(2027, 6, 2));
    }

    #[test]
    fn shipped_dates_hold_for_28_seasons() {
        let rules = shipped();
        assert_eq!(
            check_continental(
                rules.continental.as_ref().unwrap(),
                &rules.defaults,
                2026,
                28
            ),
            Ok(())
        );
    }

    #[test]
    fn date_in_an_international_window_is_refused() {
        let rules = shipped();
        let mut conf = rules.continental.unwrap();
        let leg = &mut conf.competitions[0]
            .stages
            .iter_mut()
            .find(|s| s.stage == Stage::League)
            .unwrap()
            .legs[3];
        leg.start.day = 10;
        leg.start.month = 11;
        let err = check_continental(&conf, &rules.defaults, 2026, 1).unwrap_err();
        assert!(err.contains("pause internationale"), "{err}");
    }

    #[test]
    fn continental_weeks_cover_tuesday_to_thursday() {
        let conf = shipped().continental.unwrap();
        let weeks = continental_weeks(&conf, 2026);
        assert!(weeks.contains(&(d(2026, 9, 8), d(2026, 9, 10))));
        assert!(weeks.contains(&(d(2026, 10, 13), d(2026, 10, 15))));
        assert!(
            weeks
                .iter()
                .all(|&(a, b)| b < d(2027, 5, 25) || a > d(2027, 6, 5))
        );
    }

    #[test]
    fn bad_access_line_names_file_and_key() {
        let dir = data_dir().join("continental");
        let read = |f: &str| {
            std::fs::read_to_string(dir.join(f))
                .unwrap()
                .replace("\r\n", "\n")
        };
        let conf = read("confederation.toml").replacen(
            "place = 1\n",
            "place = 1\ntitleholder = \"c1\"\n",
            1,
        );
        let comps = ["c1.toml", "c2.toml", "c3.toml"].map(|f| (f, read(f)));
        let comps: Vec<(&str, &str)> = comps.iter().map(|(f, t)| (*f, t.as_str())).collect();
        let defaults: Defaults = shipped().defaults;
        let err = from_continental_texts(&conf, &comps, &defaults).unwrap_err();
        assert_eq!(err.file, "continental/confederation.toml");
        assert!(err.key.starts_with("access[0]"), "{err}");
    }
}
