//! The rule set read from `data/`: types, inheritance (defaults → nation → competition → phase)
//! and validation.

use crate::continental::{Confederation, from_continental_texts};
use crate::development::Development;
use crate::economy::{Control, Finance, Market, Registration, TransferWindow, check_windows};
use crate::international::{COMMON, International, from_international_texts};
use crate::life::{Life, Press};
use crate::match_rules::MatchRules;
use crate::news::NewsRules;
use crate::scouting::ScoutingRules;
use crate::tactics::Tactics;
use crate::{DateRule, Interval};

const CONFEDERATION: &str = "continental/confederation.toml";
use ofm_core::{Date, Weekday};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;
use std::path::Path;

/// Points for a win, a draw and a loss.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Points {
    pub win: u8,
    pub draw: u8,
    pub loss: u8,
}

/// How a knockout tie still level settles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tie {
    #[default]
    ExtraTimeThenPenalties,
    Penalties,
    /// The better-ranked team goes through.
    BetterRanked,
    /// The better-ranked team, when extra time does not settle it.
    ExtraTimeThenBetterRanked,
    /// The better-ranked team, unless both had as many points in their league: then extra time and penalties. Only in a
    /// play-off, which settles which of the two it is before the match.
    BetterRankedUnlessLevel,
}

impl Tie {
    pub fn has_extra_time(self) -> bool {
        matches!(
            self,
            Tie::ExtraTimeThenPenalties | Tie::ExtraTimeThenBetterRanked
        )
    }

    pub fn has_shootout(self) -> bool {
        matches!(self, Tie::ExtraTimeThenPenalties | Tie::Penalties)
    }
}

/// A league tie-breaker. Points always come first, implicitly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    #[default]
    GoalDifference,
    GoalsFor,
    HeadToHeadPoints,
    HeadToHeadGoalDifference,
    HeadToHeadGoalsFor,
    HeadToHeadAwayGoals,
    Wins,
    AwayWins,
    AwayGoalsFor,
    /// Points of the opponents met, over the whole table.
    OpponentsPoints,
    OpponentsGoalDifference,
    OpponentsGoalsFor,
    /// Fewer cards first.
    Discipline,
    /// Club coefficient.
    Coefficient,
}

/// What separates teams still level after every criterion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LastResort {
    /// Drawing of lots.
    #[default]
    Lots,
    /// A one-off match on neutral ground when the place is decisive, lots otherwise.
    Decider,
}

/// Who may play in a match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Squad {
    /// Substitutes on the sheet.
    pub bench: u8,
    pub substitutions: u8,
    /// Stoppages a team may use to make them, half-time aside.
    pub windows: u8,
    /// Changes, and stoppages, added by extra time.
    pub extra_time_substitutions: u8,
}

/// Matches missed for cards, in the competition where they were shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discipline {
    /// Yellow cards that cost a match: at the first count, then every `step`.
    pub first: u8,
    pub step: u8,
    /// With it, each step is one card shorter than the one before, down to this one.
    #[serde(default)]
    pub shortest_step: Option<u8>,
    pub second_yellow: u8,
    /// Least and most matches for a straight red card.
    pub red: [u8; 2],
    /// What a caution and a dismissal count for between teams level in a table.
    pub points: [u8; 2],
}

impl Discipline {
    /// Whether the count of yellow cards just reached costs a match.
    pub fn suspends(&self, cautions: u8) -> bool {
        let Some(mut over) = cautions.checked_sub(self.first) else {
            return false;
        };
        let mut step = self.step;
        while over >= step && self.shortest_step.is_some_and(|shortest| step > shortest) {
            over -= step;
            step -= 1;
        }
        over.is_multiple_of(step)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    /// Minimum days between two matches of a team.
    pub min_rest_days: u8,
    /// Times each team meets each other in a league.
    pub legs: u8,
    pub tie: Tie,
    pub points: Points,
    pub squad: Squad,
    pub discipline: Discipline,
    pub registration: Registration,
    pub control: Control,
    /// Days a match sheet is kept: as long, the match can be played again as it was.
    pub match_sheet_days: u16,
    /// Resolved with the calendar year as base.
    pub international_windows: Vec<Interval>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekendDay {
    pub day: Weekday,
    /// Relative share of a weekend round's matches played that day.
    pub weight: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupercupDates {
    pub opening: DateRule,
    pub midseason: DateRule,
    /// On the days of a round of the national cup, when its clubs play this round.
    #[serde(default)]
    pub late_cup: Option<DateRule>,
}

/// A season calendar. Its rules resolve with the season's start year as base.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarModel {
    pub name: String,
    pub season_start: DateRule,
    pub season_end: DateRule,
    pub league_start: DateRule,
    pub league_end: DateRule,
    /// Consecutive days a weekend round spreads over.
    pub weekend: Vec<WeekendDay>,
    /// Day of midweek rounds.
    pub midweek: Weekday,
    /// Blocked periods, such as a winter break.
    #[serde(default)]
    pub breaks: Vec<Interval>,
    /// Its leagues go on while the national teams play, without the players called up.
    #[serde(default)]
    pub during_internationals: bool,
    /// League rounds on fixed dates, whatever the weekday.
    #[serde(default)]
    pub holiday_rounds: Vec<DateRule>,
    pub cup_dates: Vec<DateRule>,
    /// The first around the start of the season, the second in its middle.
    pub transfer_windows: Vec<TransferWindow>,
    pub supercup: SupercupDates,
    pub decider_date: DateRule,
    pub playoff_dates: Vec<DateRule>,
    /// Those of the play-outs: the play-offs to stay up, in the upper of their two divisions.
    #[serde(default)]
    pub playout_dates: Vec<DateRule>,
    /// Those of the cup of the leagues, the last ones used like `cup_dates`. A continental week may hold one.
    #[serde(default)]
    pub league_cup_dates: Vec<DateRule>,
    /// From the top down, each until the next one.
    #[serde(default)]
    pub lower: Vec<LowerDivisions>,
    /// Those of a division in two stages (`NationProfile::second_stage`).
    #[serde(default)]
    pub stages: Option<StageDates>,
}

/// The last day of the first stage of a division and the first day of its second one, between its league dates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageDates {
    pub first_end: DateRule,
    pub second_start: DateRule,
}

/// Dates that replace those of the calendar from a division down. Those divisions play during the continental weeks too.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LowerDivisions {
    /// The first one, 2 at least.
    pub from: u8,
    pub league_start: DateRule,
    pub league_end: DateRule,
    /// As in the calendar; its own without them.
    #[serde(default)]
    pub weekend: Option<Vec<WeekendDay>>,
    #[serde(default)]
    pub midweek: Option<Weekday>,
    #[serde(default)]
    pub during_internationals: bool,
    pub decider_date: DateRule,
    pub playoff_dates: Vec<DateRule>,
    #[serde(default)]
    pub playout_dates: Vec<DateRule>,
    #[serde(default)]
    pub stages: Option<StageDates>,
}

impl CalendarModel {
    /// The dates of one stage of a division that has two: the league dates of `self` without `stages`.
    pub fn stage(&self, second: bool) -> CalendarModel {
        let mut model = self.clone();
        match self.stages {
            Some(dates) if second => model.league_start = dates.second_start,
            Some(dates) => model.league_end = dates.first_end,
            None => {}
        }
        model
    }

    /// Which dates division `tier` (0 = top) has: 0 for those of the calendar, then those of `lower`, in order.
    pub fn dates_of(&self, tier: usize) -> usize {
        let has = |l: &&LowerDivisions| tier + 1 >= usize::from(l.from);
        self.lower.iter().take_while(has).count()
    }

    /// Whether division `tier` (0 = top) has dates of its own.
    pub fn is_lower(&self, tier: usize) -> bool {
        self.dates_of(tier) > 0
    }

    /// The calendar of division `tier` (0 = top).
    pub fn division(&self, tier: usize) -> Cow<'_, CalendarModel> {
        match self.dates_of(tier).checked_sub(1).map(|i| &self.lower[i]) {
            Some(l) => Cow::Owned(CalendarModel {
                league_start: l.league_start,
                league_end: l.league_end,
                weekend: l.weekend.as_ref().unwrap_or(&self.weekend).clone(),
                midweek: l.midweek.unwrap_or(self.midweek),
                during_internationals: l.during_internationals,
                decider_date: l.decider_date,
                playoff_dates: l.playoff_dates.clone(),
                playout_dates: l.playout_dates.clone(),
                stages: l.stages,
                ..self.clone()
            }),
            None => Cow::Borrowed(self),
        }
    }
}

/// Size of the top tier, target size of the lower tiers, smallest tier allowed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pyramid {
    pub top: u32,
    pub lower: u32,
    pub min: u32,
}

/// Which of the two tiers around a boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Upper,
    Lower,
}

/// A league position entering a play-off: `rank > 0` counts from the top, `< 0` from the bottom.
/// An upper seat counts from the bottom, a lower one from the top (`check_nation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    pub side: Side,
    pub rank: i8,
}

/// Who meets whom in a round of a play-off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pairing {
    /// The best ranked meets the worst, and so on.
    #[default]
    Ranked,
    /// The same, but the winner of a match has the place of the better ranked of its two clubs.
    Bracket,
    /// The same as the first, in each group of the lower division.
    Groups,
    /// Half of the clubs are seeded, those entering first, then the best ranked: each is drawn against another.
    Seeded,
    /// Drawn without condition.
    Open,
}

/// The seats entering a round meet the previous round's winners, who stay in their bracket when there are none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayoffRound {
    pub seats: Vec<Seat>,
    pub legs: u8,
    #[serde(default)]
    pub tie: Option<Tie>,
    #[serde(default)]
    pub neutral: bool,
    #[serde(default)]
    pub pairing: Pairing,
    /// One more seat, for the winner of the cup of the lower division, or else its other finalist: whoever ended up
    /// between the seats of the later rounds and this position.
    #[serde(default)]
    pub league_cup_seat: Option<u8>,
    /// Over two legs, the better ranked is at home in the first one, not in the last.
    #[serde(default)]
    pub better_ranked_opens: bool,
}

/// Moves between a tier and the one below: direct relegations, direct promotions, play-off. They are those of each
/// group, in a tier of several.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub down: u8,
    pub up: u8,
    #[serde(default)]
    pub playoff: Vec<PlayoffRound>,
    /// With as many points between its first two seats, the play-off is not played: the first one has won it.
    #[serde(default)]
    pub playoff_settled_by: Option<u8>,
    /// A play-off between clubs of the upper tier: its winners stay, the others go down.
    #[serde(default)]
    pub playout: Vec<PlayoffRound>,
    #[serde(default)]
    pub playout_settled_by: Option<u8>,
}

/// A cup whose first two rounds are drawn from two pots. The club of the second one is at home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CupPots {
    /// In the first round, how many clubs the first pot has: the best of the season before.
    pub best: u8,
    /// In the second one, it has those of so many divisions. From then on, a club from below is at home against them.
    pub divisions: u8,
}

/// A cup whose clubs have a number each, and whose matches are known from the start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CupBracket {
    /// How many clubs enter at each round, from the first one: the last numbers enter first.
    pub entrants: Vec<u8>,
    /// The numbers from the top of the bracket to the bottom: at each round, the clubs already in meet their neighbours.
    pub order: Vec<u8>,
}

impl CupBracket {
    /// How many clubs take part.
    pub fn clubs(&self) -> u32 {
        self.entrants.iter().map(|&n| u32::from(n)).sum()
    }

    /// The round number `number` enters at, 1 for the first.
    pub fn round(&self, number: u8) -> u8 {
        let mut first = self.clubs();
        for (round, &n) in (1..).zip(&self.entrants) {
            first -= u32::from(n);
            if u32::from(number) > first {
                return round;
            }
        }
        unreachable!("a number of the bracket")
    }

    fn check(&self) -> Result<(), String> {
        let clubs = self.clubs();
        let mut order: Vec<u32> = self.order.iter().map(|&n| u32::from(n)).collect();
        order.sort_unstable();
        if !(2..=255).contains(&clubs) || order != (1..=clubs).collect::<Vec<_>>() {
            return Err(format!(
                "order doit avoir une fois chaque numéro de 1 à {clubs}, la somme d'entrants"
            ));
        }
        let mut left = 0;
        for (round, &n) in (1..).zip(&self.entrants) {
            let playing = left + u32::from(n);
            if playing < 2 || playing % 2 != 0 {
                return Err(format!(
                    "{playing} club(s) au tour {round} : il en faut un nombre pair, au moins 2"
                ));
            }
            left = playing / 2;
        }
        if left.is_power_of_two() {
            return Ok(());
        }
        Err(format!(
            "{left} vainqueurs une fois tous les clubs entrés : il en faut 1, 2, 4, 8…"
        ))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CupRules {
    /// Nominal round at which tier `i` enters (0 = top tier); tiers past the list enter at round 1.
    pub entry_rounds: Vec<u8>,
    #[serde(default)]
    pub lower_tier_home: bool,
    /// Up to this round only: then the first drawn is at home.
    #[serde(default)]
    pub lower_tier_home_until: Option<u8>,
    #[serde(default)]
    pub tie: Option<Tie>,
    /// That of the semi-finals and of the final, when it is another one.
    #[serde(default)]
    pub late_tie: Option<Tie>,
    /// How many divisions take part, from the top one; all of them without it.
    #[serde(default)]
    pub divisions: Option<u8>,
    #[serde(default)]
    pub full: Option<FullRound>,
    /// Round of entry of the clubs of a continental competition. In the cup of the leagues, they do not meet in it.
    #[serde(default)]
    pub continental_round: Option<u8>,
    /// Round of entry of the clubs of the supercup of the season.
    #[serde(default)]
    pub supercup_round: Option<u8>,
    /// Up to this round, the biggest clubs are drawn against the smallest: those of the supercup, then by division.
    #[serde(default)]
    pub seeded_until: Option<u8>,
    /// On the ground of the final.
    #[serde(default)]
    pub neutral_semi_finals: bool,
    #[serde(default)]
    pub two_legged_semi_finals: bool,
    /// On the grounds of its two clubs.
    #[serde(default)]
    pub two_legged_final: bool,
    /// Its winner has the last continental place of its nation.
    #[serde(default)]
    pub continental_place: bool,
    /// The only division that takes part, its reserve teams included; 1 for the top one. Its clubs that also play the
    /// national cup are the first exempted from a round.
    #[serde(default)]
    pub division: Option<u8>,
    /// Up to this round, clubs are drawn against others of their region.
    #[serde(default)]
    pub regional_until: Option<u8>,
    /// Without a draw. The places the `divisions` leave go to the best clubs of the next one.
    #[serde(default)]
    pub bracket: Option<CupBracket>,
    #[serde(default)]
    pub pots: Option<CupPots>,
    /// Only so many clubs of each division, from the top one: the best of the season before, reserve teams left out. They
    /// have the numbers of the `bracket` in that order.
    #[serde(default)]
    pub best: Vec<u8>,
}

/// The round a cup has its whole number of clubs at, a power of two. The rounds before leave just enough in: byes make up
/// the number, or a preliminary round, one before the first, when there are too many clubs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FullRound {
    pub round: u8,
    pub clubs: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupercupFormat {
    /// Champion against cup winner.
    #[default]
    Two,
    /// Semi-finals between champion, runner-up, cup winner and cup finalist, then a final.
    Four,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupercupTiming {
    #[default]
    Opening,
    Midseason,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupercupRules {
    pub format: SupercupFormat,
    pub timing: SupercupTiming,
    #[serde(default)]
    pub tie: Option<Tie>,
    /// When a club has won both, the other one is the finalist of the cup, not the runner-up of the league.
    #[serde(default)]
    pub cup_finalist: bool,
    /// Between two clubs, on the ground of the one that is not the champion.
    #[serde(default)]
    pub at_challenger: bool,
}

/// Clubs of the top division level on points play again before any tie-breaker, over so many legs: 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelOnPoints {
    /// For the title.
    #[serde(default)]
    pub title: u8,
    /// For the last place that does not go down.
    #[serde(default)]
    pub relegation: u8,
}

/// A division whose clubs, once their groups are over, play again in other ones, the pools.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecondStage {
    /// 1 for the top one. The last of its nation.
    pub division: u8,
    /// The places of its boundary, up or in the play-off, are those of the first pool, and so is the title.
    pub pools: Vec<StagePool>,
    /// The points each club starts with, in the order of the whole division after the first stage: by place, then by record
    /// between the clubs of a place. None without it.
    #[serde(default)]
    pub points: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StagePool {
    /// After that of the division in the name of its competition.
    pub name: String,
    /// Who plays in it: a group and a place in it, from 1.
    pub seats: Vec<[u8; 2]>,
}

impl SecondStage {
    /// How many clubs the division has.
    pub fn clubs(&self) -> usize {
        self.pools.iter().map(|p| p.seats.len()).sum()
    }

    /// The pool of the club that finished at `place` of `group`, both from 1.
    pub fn pool(&self, group: u8, place: u8) -> Option<usize> {
        let has = |p: &StagePool| p.seats.contains(&[group, place]);
        self.pools.iter().position(has)
    }

    /// `groups`: how many its division has.
    fn check(&self, groups: u32) -> Result<(), RulesError> {
        ensure(
            self.division >= 2,
            "second_stage.division",
            "2 au moins : la première division est un seul championnat",
        )?;
        let mut seats: Vec<[u8; 2]> = self.pools.iter().flat_map(|p| &p.seats).copied().collect();
        seats.sort_unstable();
        let places = (seats.len() / groups as usize) as u8;
        let all = (1..=groups as u8).flat_map(|g| (1..=places).map(move |place| [g, place]));
        ensure(
            self.pools.iter().all(|p| p.seats.len() >= 2) && seats.iter().copied().eq(all),
            "second_stage.pools",
            format!(
                "au moins deux clubs par poule, et une fois chaque place des {groups} groupe(s), [groupe, rang]"
            ),
        )?;
        for (i, pool) in self.pools.iter().enumerate() {
            ensure(
                !pool.name.is_empty() && self.pools[..i].iter().all(|p| p.name != pool.name),
                "second_stage.pools",
                "chaque poule a son nom",
            )?;
        }
        ensure(
            self.points.is_empty() || self.points.len() == seats.len(),
            "second_stage.points",
            format!(
                "{} valeurs pour les {} clubs de la division",
                self.points.len(),
                seats.len()
            ),
        )
    }
}

/// The competition rules of a family of nations. `Option` fields inherit at load time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationProfile {
    pub name: String,
    pub pyramid: Pyramid,
    /// How many groups each tier plays in, as many leagues of the same size; one past the list.
    #[serde(default)]
    pub groups: Vec<u8>,
    #[serde(default)]
    pub second_stage: Option<SecondStage>,
    /// `boundaries[i]` sits between tiers `i` and `i + 1`; the last one repeats below.
    pub boundaries: Vec<Boundary>,
    pub tie_breakers: Vec<Criterion>,
    pub last_resort: LastResort,
    #[serde(default)]
    pub level_on_points: Option<LevelOnPoints>,
    #[serde(default)]
    pub points: Option<Points>,
    #[serde(default)]
    pub legs: Option<u8>,
    #[serde(default)]
    pub tie: Option<Tie>,
    #[serde(default)]
    pub squad: Option<Squad>,
    #[serde(default)]
    pub discipline: Option<Discipline>,
    #[serde(default)]
    pub registration: Option<Registration>,
    #[serde(default)]
    pub control: Option<Control>,
    pub cup: CupRules,
    pub supercup: SupercupRules,
    /// A second cup, for the clubs of the leagues.
    #[serde(default)]
    pub league_cup: Option<CupRules>,
    /// The highest division a reserve team may play in, 1 for the top one; the second one without it.
    #[serde(default)]
    pub reserves_from: Option<u8>,
}

/// Values of the world outside the matches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Balance {
    /// Length of an automatically renewed contract.
    pub renewal_years: u8,
    pub nation_level: NationLevel,
}

/// How far the squads and reputations of a generated nation sit from the reference division
/// levels, in tenths of a level: evenly from `best` (strength rank 1) to `worst` (rank `ranks`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationLevel {
    pub best: i16,
    pub worst: i16,
    pub ranks: u8,
    /// Club reputation lost per tenth of a level under `best`.
    pub reputation_per_tenth: u16,
}

impl NationLevel {
    pub fn tenths(&self, strength: u8) -> i32 {
        let (best, worst) = (i32::from(self.best), i32::from(self.worst));
        let steps = i32::from(strength.min(self.ranks)) - 1;
        best + (worst - best) * steps / (i32::from(self.ranks) - 1)
    }

    /// Offset of the clubs' reputation, 0 for the strongest nation.
    pub fn reputation(&self, strength: u8) -> i32 {
        (self.tenths(strength) - i32::from(self.best)) * i32::from(self.reputation_per_tenth)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSet {
    pub defaults: Defaults,
    pub balance: Balance,
    /// Settings of the match engine.
    pub matches: MatchRules,
    pub tactics: Tactics,
    pub market: Market,
    pub finance: Finance,
    pub development: Development,
    pub life: Life,
    pub press: Press,
    pub news: NewsRules,
    pub scouting: ScoutingRules,
    pub calendars: Vec<CalendarModel>,
    pub profiles: Vec<NationProfile>,
    /// Continental competitions; `None` when `data/continental/` is absent.
    #[serde(default)]
    pub continental: Option<Confederation>,
    /// Competitions between nations; `None` when `data/international/` is absent.
    #[serde(default)]
    pub international: Option<International>,
}

pub(crate) const RESOLVED: &str = "résolu au chargement";

impl NationProfile {
    pub fn points(&self) -> Points {
        self.points.expect(RESOLVED)
    }

    pub fn legs(&self) -> u8 {
        self.legs.expect(RESOLVED)
    }

    pub fn tie(&self) -> Tie {
        self.tie.expect(RESOLVED)
    }

    pub fn squad(&self) -> Squad {
        self.squad.expect(RESOLVED)
    }

    pub fn discipline(&self) -> Discipline {
        self.discipline.expect(RESOLVED)
    }

    /// The highest division a reserve team may play in, 0 for the top one.
    pub fn reserves_from(&self) -> usize {
        self.reserves_from.map_or(1, |d| usize::from(d) - 1)
    }

    pub fn registration(&self) -> Registration {
        self.registration.expect(RESOLVED)
    }

    pub fn control(&self) -> Control {
        self.control.expect(RESOLVED)
    }

    fn inherit(&mut self, defaults: &Defaults) {
        self.registration.get_or_insert(defaults.registration);
        self.control.get_or_insert(defaults.control);
        self.squad.get_or_insert(defaults.squad);
        self.discipline.get_or_insert(defaults.discipline);
        self.points.get_or_insert(defaults.points);
        self.legs.get_or_insert(defaults.legs);
        let tie = *self.tie.get_or_insert(defaults.tie);
        self.cup.tie.get_or_insert(tie);
        if let Some(cup) = &mut self.league_cup {
            cup.tie.get_or_insert(tie);
        }
        // A supercup goes straight to penalties: it does not inherit.
        self.supercup.tie.get_or_insert(Tie::Penalties);
        let rounds =
            (self.boundaries.iter_mut()).flat_map(|b| b.playoff.iter_mut().chain(&mut b.playout));
        for round in rounds {
            round.tie.get_or_insert(tie);
        }
    }
}

impl CupRules {
    pub fn tie(&self) -> Tie {
        self.tie.expect(RESOLVED)
    }

    /// Whether the clubs of `tier` (0 = top tier) enter it, as a division.
    pub fn takes(&self, tier: usize) -> bool {
        match self.division {
            Some(only) => tier + 1 == usize::from(only),
            None if !self.best.is_empty() => tier < self.best.len(),
            None => self.divisions.is_none_or(|d| tier < usize::from(d)),
        }
    }

    /// Whether the club of the lower division is at home in `round` (1 = first).
    pub fn lower_tier_home(&self, round: u8) -> bool {
        self.lower_tier_home && self.lower_tier_home_until.is_none_or(|last| round <= last)
    }

    /// The days of each of `rounds` rounds, one per leg: the last of `dates`. `None` when there are too few.
    pub fn round_dates(&self, rounds: u8, dates: &[Date]) -> Option<Vec<Vec<Date>>> {
        let legs = |r: u8| {
            let twice = self.two_legged_semi_finals && r + 1 == rounds
                || self.two_legged_final && r == rounds;
            1 + usize::from(twice)
        };
        let needed = (1..=rounds).map(legs).sum();
        let mut days = dates[dates.len().checked_sub(needed)?..].iter().copied();
        let round = |r| days.by_ref().take(legs(r)).collect();
        Some((1..=rounds).map(round).collect())
    }

    /// `key`: that of the cup in the profile.
    fn check(&self, key: &str) -> Result<(), RulesError> {
        let at = |what: &str| format!("{key}.{what}");
        for (i, &round) in self.entry_rounds.iter().enumerate() {
            let key = at(&format!("entry_rounds[{i}]"));
            ensure(round >= 1, &key, "les tours sont numérotés à partir de 1")?;
            if let Some(full) = self.full {
                ensure(
                    round <= full.round,
                    &key,
                    format!("la coupe est pleine au tour {}", full.round),
                )?;
            }
        }
        for (name, tie) in [("tie", self.tie), ("late_tie", self.late_tie)] {
            ensure(
                tie.is_none_or(Tie::has_shootout),
                &at(name),
                "une coupe n'a pas de classement : il faut des tirs au but",
            )?;
        }
        ensure(self.tie.is_some(), &at("tie"), "non résolu")?;
        ensure(self.divisions != Some(0), &at("divisions"), "au moins 1")?;
        if let Some(full) = self.full {
            ensure(
                full.clubs >= 2 && full.clubs.is_power_of_two(),
                &at("full.clubs"),
                format!("{} clubs : il faut 2, 4, 8, 16, 32…", full.clubs),
            )?;
            ensure(full.round >= 1, &at("full.round"), "au moins 1")?;
        }
        if let Some(round) = self.continental_round {
            ensure(
                self.full.is_some_and(|f| (1..=f.round).contains(&round)),
                &at("continental_round"),
                "il faut la clé full, et un tour qui ne vient pas après le sien",
            )?;
        }
        if let Some(round) = self.supercup_round {
            ensure(
                self.full.is_some_and(|f| (1..=f.round).contains(&round)),
                &at("supercup_round"),
                "il faut la clé full, et un tour qui ne vient pas après le sien",
            )?;
        }
        for (name, until) in [
            ("seeded_until", self.seeded_until),
            ("regional_until", self.regional_until),
        ] {
            ensure(
                until != Some(0),
                &at(name),
                "les tours sont numérotés à partir de 1",
            )?;
        }
        ensure(
            self.lower_tier_home_until
                .is_none_or(|last| last > 0 && self.lower_tier_home),
            &at("lower_tier_home_until"),
            "un tour, numéroté à partir de 1, et avec lower_tier_home",
        )?;
        ensure(
            self.continental_round.is_none() || self.supercup_round.is_none(),
            &at("continental_round"),
            "pas avec supercup_round : un club ne peut pas entrer à deux tours",
        )?;
        ensure(
            self.regional_until.is_none() || self.seeded_until.is_none(),
            &at("regional_until"),
            "pas avec seeded_until",
        )?;
        ensure(
            self.division.is_none_or(|d| d > 0)
                && (self.division.is_none() || self.divisions.is_none()),
            &at("division"),
            "une division, numérotée à partir de 1, et sans la clé divisions",
        )?;
        if let Some(bracket) = &self.bracket {
            bracket
                .check()
                .or_else(|say| ensure(false, &at("bracket"), say))?;
            let drawn = self.lower_tier_home
                || self.full.is_some()
                || self.seeded_until.is_some()
                || self.regional_until.is_some();
            ensure(
                !drawn && (self.divisions.is_some() || !self.best.is_empty()),
                &at("bracket"),
                "il faut la clé divisions ou best, et aucune de celles d'un tirage (full, seeded_until, regional_until, lower_tier_home)",
            )?;
        }
        let taken: u32 = self.best.iter().map(|&n| u32::from(n)).sum();
        ensure(
            self.best.is_empty()
                || self.divisions.is_none()
                    && self.division.is_none()
                    && (self.bracket.as_ref()).is_some_and(|b| b.clubs() == taken),
            &at("best"),
            format!(
                "{taken} clubs : il faut un tableau (bracket) d'autant de numéros, sans les clés division et divisions"
            ),
        )?;
        if let Some(pots) = self.pots {
            let other = self.bracket.is_some()
                || self.division.is_some()
                || self.lower_tier_home
                || self.seeded_until.is_some()
                || self.regional_until.is_some()
                || self.continental_round.is_some()
                || self.supercup_round.is_some();
            ensure(
                !other && pots.best > 0 && pots.divisions > 0,
                &at("pots"),
                "il faut des clubs et des divisions dans le premier chapeau, et aucune autre clé qui dit qui joue contre qui, qui entre plus tard ou qui reçoit (bracket, division, seeded_until, regional_until, continental_round, supercup_round, lower_tier_home)",
            )?;
        }
        ensure(
            !(self.neutral_semi_finals && self.two_legged_semi_finals),
            &at("neutral_semi_finals"),
            "terrain neutre seulement en match unique",
        )
    }
}

impl SupercupRules {
    pub fn tie(&self) -> Tie {
        self.tie.expect(RESOLVED)
    }
}

impl PlayoffRound {
    pub fn tie(&self) -> Tie {
        self.tie.expect(RESOLVED)
    }
}

/// A refused rule: the file, the key inside it (empty for the whole file) and the problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesError {
    pub file: String,
    pub key: String,
    pub problem: String,
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.key.is_empty() {
            write!(f, "{} : {}", self.file, self.problem)
        } else {
            write!(f, "{}, clé {} : {}", self.file, self.key, self.problem)
        }
    }
}

impl std::error::Error for RulesError {}

/// An error whose file is filled in by the caller (`in_file`).
pub(crate) fn ensure(ok: bool, key: &str, problem: impl Into<String>) -> Result<(), RulesError> {
    if ok {
        Ok(())
    } else {
        Err(RulesError {
            file: String::new(),
            key: key.into(),
            problem: problem.into(),
        })
    }
}

pub(crate) fn in_file(file: &str) -> impl FnOnce(RulesError) -> RulesError + '_ {
    move |e| RulesError {
        file: file.into(),
        ..e
    }
}

fn check_rule(key: &str, rule: &DateRule) -> Result<(), RulesError> {
    rule.check().or_else(|p| ensure(false, key, p))
}

fn check_rules(key: &str, rules: &[DateRule]) -> Result<(), RulesError> {
    for (i, rule) in rules.iter().enumerate() {
        check_rule(&format!("{key}[{i}]"), rule)?;
    }
    Ok(())
}

fn check_intervals(key: &str, intervals: &[Interval]) -> Result<(), RulesError> {
    for (i, interval) in intervals.iter().enumerate() {
        interval
            .check()
            .or_else(|p| ensure(false, &format!("{key}[{i}]"), p))?;
    }
    Ok(())
}

/// How many teams win a play-off between tiers of so many `groups`, the upper one first. It is well formed when every
/// round has an even number of teams (its seats in each group plus the previous round's winners), at least two.
pub fn playoff_winners(rounds: &[PlayoffRound], groups: [u32; 2]) -> Result<u32, String> {
    let mut winners = 0;
    for (j, round) in rounds.iter().enumerate() {
        let seats = round.seats.iter().map(|s| groups[s.side as usize]);
        let entering = seats.sum::<u32>() + u32::from(round.league_cup_seat.is_some());
        let teams = entering + winners;
        if teams < 2 || teams % 2 != 0 {
            return Err(format!(
                "le tour playoff[{j}] compte {teams} équipe(s) : il en faut un nombre pair, au moins 2"
            ));
        }
        match round.pairing {
            Pairing::Groups => {
                let apart = rounds[..=j].iter().all(|r| {
                    r.pairing == Pairing::Groups
                        && r.league_cup_seat.is_none()
                        && r.seats.iter().all(|s| s.side == Side::Lower)
                });
                if !apart || teams % (2 * groups[1]) != 0 {
                    return Err(format!(
                        "le tour playoff[{j}] se joue dans chaque groupe : il lui faut un nombre pair d'équipes de chacun, et aucun tour d'une autre sorte avant lui"
                    ));
                }
            }
            Pairing::Seeded if 2 * entering > teams => {
                return Err(format!(
                    "le tour playoff[{j}] a {entering} équipe(s) qui entrent pour {} têtes de série",
                    teams / 2
                ));
            }
            _ => {}
        }
        winners = teams / 2;
    }
    Ok(winners)
}

impl Defaults {
    fn check(&self) -> Result<(), RulesError> {
        ensure(self.min_rest_days >= 1, "min_rest_days", "au moins 1 jour")?;
        ensure(
            (1..=4).contains(&self.legs),
            "legs",
            format!("{} manche(s) : il en faut de 1 à 4", self.legs),
        )?;
        self.squad.check("squad")?;
        self.discipline.check("discipline")?;
        ensure(
            self.match_sheet_days >= 1,
            "match_sheet_days",
            "au moins 1 jour",
        )?;
        check_intervals("international_windows", &self.international_windows)
    }
}

impl Squad {
    pub(crate) fn check(&self, key: &str) -> Result<(), RulesError> {
        ensure(
            (3..=15).contains(&self.bench),
            &format!("{key}.bench"),
            format!("{} : de 3 à 15 remplaçants (loi 3)", self.bench),
        )?;
        ensure(
            self.substitutions <= 15 && self.windows <= 15 && self.extra_time_substitutions <= 15,
            key,
            "au plus 15 changements et 15 arrêts",
        )
    }
}

impl Discipline {
    pub(crate) fn check(&self, key: &str) -> Result<(), RulesError> {
        ensure(
            self.first >= 1 && self.step >= 1,
            key,
            "first et step : au moins 1",
        )?;
        ensure(
            (self.shortest_step).is_none_or(|s| (1..=self.step).contains(&s)),
            key,
            "shortest_step : de 1 à step",
        )?;
        ensure(
            self.red[0] <= self.red[1],
            &format!("{key}.red"),
            "le minimum dépasse le maximum",
        )
    }
}

impl Balance {
    fn check(&self) -> Result<(), RulesError> {
        ensure(self.renewal_years >= 1, "renewal_years", "au moins 1 an")?;
        ensure(
            self.nation_level.ranks >= 2 && self.nation_level.worst <= self.nation_level.best,
            "nation_level",
            "au moins 2 rangs, worst au plus égal à best",
        )
    }
}

/// Holiday-round gaps are measured in a non-leap year (2026, followed by 2027): the worst case.
const NON_LEAP_BASE: i32 = 2026;

impl CalendarModel {
    fn check(&self, rest: u8) -> Result<(), RulesError> {
        for (key, rule) in [
            ("season_start", &self.season_start),
            ("season_end", &self.season_end),
            ("league_start", &self.league_start),
            ("league_end", &self.league_end),
            ("supercup.opening", &self.supercup.opening),
            ("supercup.midseason", &self.supercup.midseason),
            ("decider_date", &self.decider_date),
        ] {
            check_rule(key, rule)?;
        }
        check_rules("supercup.late_cup", self.supercup.late_cup.as_slice())?;
        check_rules("holiday_rounds", &self.holiday_rounds)?;
        check_rules("cup_dates", &self.cup_dates)?;
        check_rules("playoff_dates", &self.playoff_dates)?;
        check_rules("playout_dates", &self.playout_dates)?;
        check_rules("league_cup_dates", &self.league_cup_dates)?;
        if let Some(StageDates {
            first_end,
            second_start,
        }) = &self.stages
        {
            check_rule("stages.first_end", first_end)?;
            check_rule("stages.second_start", second_start)?;
            let order = [
                &self.league_start,
                first_end,
                second_start,
                &self.league_end,
            ];
            let follow = |y: i32| order.map(|rule| rule.resolve(y)).is_sorted_by(|a, b| a < b);
            ensure(
                (NON_LEAP_BASE..NON_LEAP_BASE + 28).all(follow),
                "stages",
                "dans l'ordre : league_start, first_end, second_start, league_end",
            )?;
            let apart = |y: i32| second_start.resolve(y).days() - first_end.resolve(y).days();
            ensure(
                (NON_LEAP_BASE..NON_LEAP_BASE + 28).all(|y| apart(y) >= i32::from(rest)),
                "stages.second_start",
                format!("il faut {rest} jours de repos après first_end"),
            )?;
        }
        let mut above = 1;
        for (i, lower) in self.lower.iter().enumerate() {
            ensure(
                lower.from > above,
                &format!("lower[{i}].from"),
                format!("il faut une division après la {above}, qui a déjà ses dates"),
            )?;
            above = lower.from;
            let own = CalendarModel {
                lower: Vec::new(),
                ..self.division(usize::from(lower.from) - 1).into_owned()
            };
            own.check(rest).map_err(|e| RulesError {
                key: format!("lower[{i}].{}", e.key),
                ..e
            })?;
        }
        check_intervals("breaks", &self.breaks)?;
        check_windows(&self.transfer_windows)?;
        ensure(
            self.season_start.year == 0,
            "season_start",
            "la saison commence l'année de base (year = 0)",
        )?;
        // every weekday of every date comes back within 28 years
        let follows =
            |y: i32| self.season_end.resolve(y).add_days(1) == self.season_start.resolve(y + 1);
        ensure(
            (NON_LEAP_BASE..NON_LEAP_BASE + 28).all(follows),
            "season_end",
            "la saison suivante doit commencer le lendemain",
        )?;

        let days = self.weekend.len();
        ensure(
            (1..=4).contains(&days),
            "weekend",
            format!("{days} jour(s) : il en faut de 1 à 4"),
        )?;
        let first = self.weekend[0].day.index();
        for (i, w) in (0u8..).zip(&self.weekend) {
            ensure(
                w.day.index() == (first + i) % 7,
                &format!("weekend[{i}].day"),
                "les jours du week-end doivent se suivre",
            )?;
            ensure(w.weight >= 1, &format!("weekend[{i}].weight"), "au moins 1")?;
        }
        // Days from `a` forward to `b`.
        let gap = |a: Weekday, b: Weekday| (b.index() + 7 - a.index()) % 7;
        let last = self.weekend[days - 1].day;
        ensure(
            self.weekend.iter().all(|w| w.day != self.midweek),
            "midweek",
            "ce jour fait partie du week-end",
        )?;
        ensure(
            gap(last, self.midweek) >= rest,
            "midweek",
            format!(
                "{} jour(s) après la fin du week-end, pour un repos minimum de {rest}",
                gap(last, self.midweek)
            ),
        )?;
        ensure(
            self.weekend
                .iter()
                .any(|w| gap(self.midweek, w.day) >= rest),
            "midweek",
            format!("aucun jour du week-end ne laisse {rest} jours de repos après ce jour"),
        )?;

        for (i, rule) in self.holiday_rounds.iter().enumerate() {
            let key = format!("holiday_rounds[{i}]");
            ensure(
                rule.weekday.is_none(),
                &key,
                "une journée de fête a une date fixe, sans weekday",
            )?;
            let day = rule.resolve(NON_LEAP_BASE).days();
            for (j, other) in self.holiday_rounds[..i].iter().enumerate() {
                let apart = (day - other.resolve(NON_LEAP_BASE).days()).abs();
                ensure(
                    apart >= i32::from(rest),
                    &key,
                    format!(
                        "{apart} jour(s) d'écart avec holiday_rounds[{j}], pour un repos minimum de {rest}"
                    ),
                )?;
            }
        }
        ensure(
            !self.cup_dates.is_empty(),
            "cup_dates",
            "aucune date de coupe",
        )
    }
}

impl NationProfile {
    /// How many groups `tier` plays in (0 = top tier).
    pub fn groups(&self, tier: usize) -> u32 {
        self.groups.get(tier).map_or(1, |&g| u32::from(g))
    }

    /// The second stage of `tier` (0 = top tier), when it has one.
    pub fn stage_of(&self, tier: usize) -> Option<&SecondStage> {
        let here = |s: &&SecondStage| usize::from(s.division) == tier + 1;
        self.second_stage.as_ref().filter(here)
    }

    /// In how many tables the places of `tier` are counted: its groups, or the first pool of a second stage.
    pub(crate) fn tables(&self, tier: usize) -> u32 {
        self.stage_of(tier).map_or(self.groups(tier), |_| 1)
    }

    /// Whether as many clubs go up as down between tiers `upper` and `upper + 1`.
    pub(crate) fn check_moves(&self, upper: usize) -> Result<(), String> {
        let b = &self.boundaries[upper.min(self.boundaries.len() - 1)];
        let groups = [self.tables(upper), self.tables(upper + 1)];
        let winners = playoff_winners(&b.playoff, groups)?;
        let saved = playoff_winners(&b.playout, groups)?;
        let of = |rounds: &[PlayoffRound], side| {
            let seats = rounds.iter().flat_map(|r| &r.seats);
            seats.filter(|s| s.side == side).count() as u32
        };
        let defending = of(&b.playoff, Side::Upper) * groups[0];
        let falling = of(&b.playout, Side::Upper) * groups[0];
        if !b.playout.is_empty() {
            let other = of(&b.playout, Side::Lower) > 0
                || b.playout.iter().any(|r| r.league_cup_seat.is_some());
            if other || defending > 0 {
                return Err(
                    "playout n'a que des sièges de la division du dessus, et playoff n'en a alors aucun"
                        .to_owned(),
                );
            }
        }
        for (name, settled, rounds, side) in [
            ("playoff", b.playoff_settled_by, &b.playoff, Side::Lower),
            ("playout", b.playout_settled_by, &b.playout, Side::Upper),
        ] {
            let Some(points) = settled else { continue };
            let won = playoff_winners(rounds, groups)?;
            let seats = rounds.iter().flat_map(|r| &r.seats);
            let alone = seats.clone().all(|s| s.side == side) && seats.count() > 1;
            if points == 0 || won != 1 || !alone || groups[side as usize] > 1 {
                return Err(format!(
                    "{name}_settled_by : il faut au moins 1 point, un seul vainqueur, et des sièges d'une seule division sans groupes"
                ));
            }
        }
        let (down, up) = (u32::from(b.down) * groups[0], u32::from(b.up) * groups[1]);
        let down = down + falling - saved;
        if down + defending == up + winners {
            return Ok(());
        }
        Err(format!(
            "{down} descente(s) et {defending} siège(s) de la division du dessus en barrage, pour {up} montée(s) et {winners} vainqueur(s) : les divisions changeraient de taille"
        ))
    }

    fn check<'a>(&'a self) -> Result<(), RulesError> {
        self.squad().check("squad")?;
        self.discipline().check("discipline")?;
        self.registration().check("registration")?;
        self.control().check("control")?;
        for (key, clubs) in [
            ("pyramid.top", self.pyramid.top),
            ("pyramid.lower", self.pyramid.lower),
            ("pyramid.min", self.pyramid.min),
        ] {
            ensure(
                (2..=100).contains(&clubs),
                key,
                format!("{clubs} clubs : il en faut de 2 à 100"),
            )?;
        }
        ensure(
            !self.boundaries.is_empty(),
            "boundaries",
            "aucune frontière entre divisions",
        )?;
        for (tier, &groups) in self.groups.iter().enumerate() {
            let key = format!("groups[{tier}]");
            ensure(groups >= 1, &key, "au moins 1")?;
            ensure(
                tier > 0 || groups == 1,
                &key,
                "la première division a un seul champion, donc un seul groupe",
            )?;
        }
        if let Some(stage) = &self.second_stage {
            let tier = usize::from(stage.division).saturating_sub(1);
            stage.check(self.groups(tier))?;
            let above = (self.boundaries.get(tier - 1)).or(self.boundaries.last());
            let mut rounds = above.into_iter().flat_map(|b| &b.playoff);
            ensure(
                rounds.all(|r| r.pairing != Pairing::Groups && r.league_cup_seat.is_none()),
                "second_stage.division",
                "son barrage se joue entre clubs de la première poule : ni pairing = \"groups\", ni league_cup_seat",
            )?;
        }
        for (i, b) in self.boundaries.iter().enumerate() {
            let key = format!("boundaries[{i}]");
            let rounds = |name, rounds: &'a [PlayoffRound]| {
                (0..)
                    .zip(rounds)
                    .map(move |(j, r): (usize, _)| (name, j, r))
            };
            for (name, j, round) in
                rounds("playoff", &b.playoff).chain(rounds("playout", &b.playout))
            {
                let key = format!("{key}.{name}[{j}]");
                ensure(
                    (1..=2).contains(&round.legs),
                    &format!("{key}.legs"),
                    format!("{} manche(s) : il en faut 1 ou 2", round.legs),
                )?;
                ensure(
                    !round.neutral || round.legs == 1,
                    &format!("{key}.neutral"),
                    "terrain neutre seulement en match unique (legs = 1)",
                )?;
                ensure(round.tie.is_some(), &format!("{key}.tie"), "non résolu")?;
                ensure(
                    !round.better_ranked_opens
                        || round.legs == 2 && round.tie.is_some_and(Tie::has_shootout),
                    &format!("{key}.better_ranked_opens"),
                    "seulement sur deux manches (legs = 2), avec des tirs au but pour finir",
                )?;
                ensure(
                    round.league_cup_seat.is_none()
                        || round.pairing == Pairing::Seeded
                            && (self.league_cup.as_ref())
                                .is_some_and(|c| c.division.map(usize::from) == Some(i + 2)),
                    &format!("{key}.league_cup_seat"),
                    "il faut un tour à têtes de série (pairing = \"seeded\") et une league_cup réservée à la division du dessous",
                )?;
            }
            self.check_moves(i).or_else(|p| ensure(false, &key, p))?;
        }
        ensure(
            self.reserves_from.is_none_or(|d| d >= 2),
            "reserves_from",
            "2 au moins : la première division n'est pas pour les équipes réserves",
        )?;
        for (i, c) in self.tie_breakers.iter().enumerate() {
            ensure(
                !self.tie_breakers[..i].contains(c),
                &format!("tie_breakers[{i}]"),
                "critère en double",
            )?;
        }
        ensure(
            self.cup.best.is_empty(),
            "cup.best",
            "seulement dans league_cup",
        )?;
        self.cup.check("cup")?;
        ensure(
            !self.cup.continental_place,
            "cup.continental_place",
            "seulement dans league_cup : la liste d'accès donne la sienne au vainqueur de la coupe",
        )?;
        if let Some(cup) = &self.league_cup {
            cup.check("league_cup")?;
            ensure(
                cup.bracket.is_none() || !cup.best.is_empty(),
                "league_cup.bracket",
                "seulement dans cup, ou avec la clé best",
            )?;
            ensure(
                cup.best.is_empty() || self.cup.bracket.is_none() && self.cup.pots.is_none(),
                "league_cup.best",
                "pas avec cup.bracket ni cup.pots : la saison d'avant donne des numéros à une seule coupe",
            )?;
            ensure(cup.pots.is_none(), "league_cup.pots", "seulement dans cup")?;
            ensure(
                cup.supercup_round.is_none(),
                "league_cup.supercup_round",
                "seulement dans cup",
            )?;
        }
        ensure(
            self.cup.division.is_none(),
            "cup.division",
            "seulement dans league_cup",
        )?;
        if let Some(legs) = self.level_on_points {
            ensure(
                legs.title <= 2 && legs.relegation <= 2,
                "level_on_points",
                "0, 1 ou 2 manches",
            )?;
        }
        ensure(self.points.is_some(), "points", "non résolu")?;
        ensure(
            !self.supercup.at_challenger || self.supercup.format == SupercupFormat::Two,
            "supercup.at_challenger",
            "seulement entre deux clubs (format = \"two\")",
        )?;
        for (key, tie) in [("tie", self.tie), ("supercup.tie", self.supercup.tie)] {
            ensure(tie.is_some(), key, "non résolu")?;
            ensure(
                tie != Some(Tie::BetterRankedUnlessLevel),
                key,
                "better_ranked_unless_level ne vaut que dans un barrage",
            )?;
        }
        // The same bounds as `defaults.legs`, which this overrides.
        let legs = self.legs.unwrap_or(0);
        ensure(
            (1..=4).contains(&legs),
            "legs",
            format!("{legs} manche(s) : il en faut de 1 à 4"),
        )
    }
}

impl RuleSet {
    /// Reads `defaults.toml`, `balance.toml`, `calendars/*.toml` and `nations/*.toml` (files
    /// sorted by name), resolves inheritance and validates.
    pub fn load_dir(dir: &Path) -> Result<RuleSet, RulesError> {
        RuleSet::load_layers(dir, &[])
    }

    /// The same with house rules laid over, in order: `(path under dir, text)`. In a file that exists, tables
    /// merge and any other value replaces the one below. A new calendar, profile or continental competition
    /// comes after the ones of `dir`.
    pub fn load_layers(
        dir: &Path,
        layers: &[Vec<(String, String)>],
    ) -> Result<RuleSet, RulesError> {
        for (file, _) in layers.iter().flatten() {
            ensure(
                is_rules_file(file),
                "",
                "ce n'est pas un fichier des règles du jeu",
            )
            .map_err(in_file(file))?;
        }
        let read_file = |rel: &str| lay_over(rel, Some(read_file(dir, rel)?), layers);
        let read_folder = |sub: &str| {
            let mut files = read_folder(dir, sub)?;
            for (file, text) in &mut files {
                *text = lay_over(file, Some(std::mem::take(text)), layers)?;
            }
            for (file, _) in layers.iter().flatten() {
                let inside = file
                    .split_once('/')
                    .is_some_and(|(folder, _)| folder == sub);
                if inside && files.iter().all(|(f, _)| f != file) {
                    files.push((file.clone(), lay_over(file, None, layers)?));
                }
            }
            Ok(files)
        };
        fn pairs(files: &[(String, String)]) -> Vec<(&str, &str)> {
            files
                .iter()
                .map(|(f, t)| (f.as_str(), t.as_str()))
                .collect()
        }
        let calendars = read_folder("calendars")?;
        let nations = read_folder("nations")?;
        let mut rules = from_texts(
            &read_file("defaults.toml")?,
            &read_file("balance.toml")?,
            &read_file("match.toml")?,
            &read_file("tactics.toml")?,
            &read_file("market.toml")?,
            &read_file("finance.toml")?,
            &read_file("development.toml")?,
            &read_file("dressing_room.toml")?,
            &read_file("press.toml")?,
            &read_file("news.toml")?,
            &read_file("scouting.toml")?,
            &pairs(&calendars),
            &pairs(&nations),
        )?;
        if dir.join("continental").is_dir() {
            let files = read_folder("continental")?;
            let (conf, competitions) = split_main(&files, CONFEDERATION)?;
            rules.continental = Some(from_continental_texts(
                conf,
                &competitions,
                &rules.defaults,
            )?);
        }
        if dir.join("international").is_dir() {
            let files = read_folder("international")?;
            let (common, competitions) = split_main(&files, COMMON)?;
            rules.international = Some(from_international_texts(
                common,
                &competitions,
                &rules.defaults,
            )?);
        }
        Ok(rules)
    }

    /// The boundary between tiers `upper_tier` and `upper_tier + 1` (0 = top tier); past the
    /// list, the last boundary repeats.
    pub fn boundary(&self, profile: usize, upper_tier: usize) -> &Boundary {
        let boundaries = &self.profiles[profile].boundaries;
        &boundaries[upper_tier.min(boundaries.len() - 1)]
    }

    /// Checks resolved rules, such as those stored in a game. Files are named after the
    /// calendars and profiles.
    pub fn validate(&self) -> Result<(), RulesError> {
        let calendars: Vec<String> = self
            .calendars
            .iter()
            .map(|c| format!("calendars/{}.toml", c.name))
            .collect();
        let nations: Vec<String> = self
            .profiles
            .iter()
            .map(|p| format!("nations/{}.toml", p.name))
            .collect();
        self.check(&calendars, &nations)
    }

    /// `calendar_files[i]` and `nation_files[i]` name the file of `calendars[i]` and `profiles[i]`.
    fn check(&self, calendar_files: &[String], nation_files: &[String]) -> Result<(), RulesError> {
        self.defaults.check().map_err(in_file("defaults.toml"))?;
        self.balance.check().map_err(in_file("balance.toml"))?;
        self.matches.check().map_err(in_file("match.toml"))?;
        self.tactics.check().map_err(in_file("tactics.toml"))?;
        self.market.check().map_err(in_file("market.toml"))?;
        self.finance.check().map_err(in_file("finance.toml"))?;
        self.development
            .check()
            .map_err(in_file("development.toml"))?;
        self.life.check().map_err(in_file("dressing_room.toml"))?;
        self.press.check().map_err(in_file("press.toml"))?;
        self.news.check().map_err(in_file("news.toml"))?;
        self.scouting.check().map_err(in_file("scouting.toml"))?;
        ensure(!self.calendars.is_empty(), "", "aucun modèle de calendrier")
            .map_err(in_file("calendars/"))?;
        ensure(!self.profiles.is_empty(), "", "aucun profil de nation")
            .map_err(in_file("nations/"))?;
        for (i, (cal, file)) in self.calendars.iter().zip(calendar_files).enumerate() {
            ensure(
                self.calendars[..i].iter().all(|c| c.name != cal.name),
                "name",
                format!("nom « {} » déjà utilisé", cal.name),
            )
            .and_then(|()| cal.check(self.defaults.min_rest_days))
            .map_err(in_file(file))?;
        }
        for (i, (profile, file)) in self.profiles.iter().zip(nation_files).enumerate() {
            ensure(
                self.profiles[..i].iter().all(|p| p.name != profile.name),
                "name",
                format!("nom « {} » déjà utilisé", profile.name),
            )
            .and_then(|()| profile.check())
            .map_err(in_file(file))?;
        }
        if let Some(conf) = &self.continental {
            conf.check(&self.defaults)?;
        }
        match &self.international {
            Some(rules) => rules.check(&self.defaults),
            None => Ok(()),
        }
    }
}

/// A file: its name, then its text.
type Named<'a> = (&'a str, &'a str);

/// The text of the file `main` of a folder, then the other files with their names in it.
fn split_main<'a>(
    files: &'a [(String, String)],
    main: &str,
) -> Result<(&'a str, Vec<Named<'a>>), RulesError> {
    let found = files.iter().find(|(f, _)| f == main);
    let (_, text) = found.ok_or_else(|| RulesError {
        file: main.into(),
        key: String::new(),
        problem: "fichier absent".into(),
    })?;
    let others = (files.iter().filter(|(f, _)| f != main))
        .map(|(f, t)| (f.rsplit('/').next().unwrap_or(f), t.as_str()))
        .collect();
    Ok((text, others))
}

pub(crate) fn parse<T: DeserializeOwned>(file: &str, text: &str) -> Result<T, RulesError> {
    toml::from_str(text).map_err(|e| RulesError {
        file: file.into(),
        key: String::new(),
        problem: e.to_string(),
    })
}

/// `(file name, content)` pairs: the name is the one errors report.
#[allow(clippy::too_many_arguments)] // one per file
pub(crate) fn from_texts(
    defaults: &str,
    balance: &str,
    matches: &str,
    tactics: &str,
    market: &str,
    finance: &str,
    development: &str,
    life: &str,
    press: &str,
    news: &str,
    scouting: &str,
    calendars: &[(&str, &str)],
    nations: &[(&str, &str)],
) -> Result<RuleSet, RulesError> {
    let files = |pairs: &[(&str, &str)]| -> Vec<String> {
        pairs.iter().map(|(file, _)| file.to_string()).collect()
    };
    let defaults: Defaults = parse("defaults.toml", defaults)?;
    let mut rules = RuleSet {
        balance: parse("balance.toml", balance)?,
        matches: parse("match.toml", matches)?,
        tactics: parse("tactics.toml", tactics)?,
        market: parse("market.toml", market)?,
        finance: parse("finance.toml", finance)?,
        development: parse("development.toml", development)?,
        life: parse("dressing_room.toml", life)?,
        press: parse("press.toml", press)?,
        news: parse("news.toml", news)?,
        scouting: parse("scouting.toml", scouting)?,
        calendars: calendars
            .iter()
            .map(|(file, text)| parse(file, text))
            .collect::<Result<_, _>>()?,
        profiles: nations
            .iter()
            .map(|(file, text)| parse(file, text))
            .collect::<Result<_, _>>()?,
        defaults,
        continental: None,
        international: None,
    };
    for profile in &mut rules.profiles {
        profile.inherit(&rules.defaults);
    }
    rules.check(&files(calendars), &files(nations))?;
    Ok(rules)
}

fn read_file(dir: &Path, rel: &str) -> Result<String, RulesError> {
    std::fs::read_to_string(dir.join(rel)).map_err(|e| RulesError {
        file: rel.into(),
        key: String::new(),
        problem: e.to_string(),
    })
}

/// The files at the root of the rules.
const ROOT_FILES: [&str; 11] = [
    "defaults.toml",
    "balance.toml",
    "match.toml",
    "tactics.toml",
    "market.toml",
    "finance.toml",
    "development.toml",
    "dressing_room.toml",
    "press.toml",
    "news.toml",
    "scouting.toml",
];

/// A root file, or `folder/name.toml` with a plain name: never a way out of the folder.
fn is_rules_file(file: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    match file.split_once('/') {
        None => ROOT_FILES.contains(&file),
        Some((folder, name)) => {
            ["calendars", "nations", "continental", "international"].contains(&folder)
                && (name.strip_suffix(".toml"))
                    .is_some_and(|stem| !stem.is_empty() && stem.chars().all(plain))
        }
    }
}

/// The text of a file once those of the layers are laid over it; as it is when none is.
fn lay_over(
    file: &str,
    below: Option<String>,
    layers: &[Vec<(String, String)>],
) -> Result<String, RulesError> {
    let above: Vec<&str> = (layers.iter().flatten())
        .filter(|(f, _)| f == file)
        .map(|(_, text)| text.as_str())
        .collect();
    let mut all = below.as_deref().into_iter().chain(above.iter().copied());
    let first = all.next().unwrap_or_default();
    if above.is_empty() {
        return Ok(first.to_owned());
    }
    let mut table: toml::Table = parse(file, first)?;
    for text in all {
        merge(&mut table, parse(file, text)?);
    }
    Ok(table.to_string())
}

fn merge(below: &mut toml::Table, above: toml::Table) {
    for (key, value) in above {
        match (below.get_mut(&key), value) {
            (Some(toml::Value::Table(old)), toml::Value::Table(new)) => merge(old, new),
            (_, value) => {
                below.insert(key, value);
            }
        }
    }
}

/// The `.toml` files of `dir/sub`, sorted by name, as `("sub/name.toml", content)`.
fn read_folder(dir: &Path, sub: &str) -> Result<Vec<(String, String)>, RulesError> {
    let fail = |e: std::io::Error| RulesError {
        file: format!("{sub}/"),
        key: String::new(),
        problem: e.to_string(),
    };
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir.join(sub)).map_err(fail)? {
        let name = entry
            .map_err(fail)?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if name.ends_with(".toml") {
            names.push(name);
        }
    }
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let rel = format!("{sub}/{name}");
            read_file(dir, &rel).map(|text| (rel, text))
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::ReserveAge;

    /// A shipped data file, with line endings normalised: git may check `data/` out with CRLF.
    fn read(rel: &str) -> String {
        std::fs::read_to_string(data_dir().join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    }

    /// The error of the shipped rules with one file of a content laid over them.
    fn refusal(file: &str, text: &str) -> RulesError {
        let layer = vec![(file.to_owned(), text.to_owned())];
        RuleSet::load_layers(&data_dir(), &[layer]).unwrap_err()
    }

    #[test]
    fn a_league_cup_is_checked() {
        let with = |keys: &str| format!("league_cup = {{ entry_rounds = [3, 2, 2], {keys} }}");
        let sound = with("divisions = 3, full = { round = 4, clubs = 32 }, continental_round = 4");
        let layer = vec![("nations/compact.toml".to_owned(), sound)];
        let rules = RuleSet::load_layers(&data_dir(), &[layer]).unwrap();
        let compact = rules.profiles.iter().find(|p| p.name == "compact").unwrap();
        // the tie rule is inherited like that of the cup
        let cup = compact.league_cup.as_ref().unwrap();
        assert_eq!(cup.tie(), compact.tie());
        for (keys, key) in [
            ("full = { round = 4, clubs = 30 }", "league_cup.full.clubs"),
            (
                "full = { round = 2, clubs = 32 }",
                "league_cup.entry_rounds[0]",
            ),
            ("continental_round = 4", "league_cup.continental_round"),
            ("divisions = 0", "league_cup.divisions"),
            (
                "neutral_semi_finals = true, two_legged_semi_finals = true",
                "league_cup.neutral_semi_finals",
            ),
        ] {
            let e = refusal("nations/compact.toml", &with(keys));
            assert_eq!(e.key, key, "{e}");
        }
        // so does the national cup
        let with = |round: u8| {
            format!("cup = {{ full = {{ round = 5, clubs = 32 }}, continental_round = {round} }}")
        };
        let layer = vec![("nations/compact.toml".to_owned(), with(5))];
        assert!(RuleSet::load_layers(&data_dir(), &[layer]).is_ok());
        let e = refusal("nations/compact.toml", &with(6));
        assert_eq!(e.key, "cup.continental_round", "{e}");
    }

    #[test]
    fn a_cup_for_the_best_clubs_is_checked() {
        let file = "nations/compact.toml";
        let with = |keys: &str| {
            format!("league_cup = {{ entry_rounds = [], neutral_semi_finals = true, {keys} }}")
        };
        let bracket = "bracket = { entrants = [8], order = [1, 8, 3, 6, 2, 7, 4, 5] }";
        let sound = with(&format!("best = [6, 2], {bracket}"));
        let layer = vec![(file.to_owned(), sound.clone())];
        let rules = RuleSet::load_layers(&data_dir(), &[layer]).unwrap();
        let compact = rules.profiles.iter().find(|p| p.name == "compact").unwrap();
        let cup = compact.league_cup.as_ref().unwrap();
        assert_eq!([0, 1, 2].map(|tier| cup.takes(tier)), [true, true, false]);
        for (keys, key) in [
            (format!("best = [6, 3], {bracket}"), "league_cup.best"),
            (
                format!("best = [6, 2], divisions = 2, {bracket}"),
                "league_cup.best",
            ),
            ("best = [6, 2]".to_owned(), "league_cup.best"),
            (format!("divisions = 2, {bracket}"), "league_cup.bracket"),
        ] {
            let e = refusal(file, &with(&keys));
            assert_eq!(e.key, key, "{e}");
        }
        let national = format!("cup = {{ entry_rounds = [], best = [6, 2], {bracket} }}");
        assert_eq!(refusal(file, &national).key, "cup.best");
        // both would read the places of the season before in the same column of a content
        let both = format!(
            "{sound}\ncup = {{ entry_rounds = [1], lower_tier_home = false, pots = {{ best = 32, divisions = 2 }} }}"
        );
        assert_eq!(refusal(file, &both).key, "league_cup.best");
    }

    #[test]
    fn where_a_cup_is_played_is_checked() {
        let file = "nations/compact.toml";
        let with = |home: bool, until: u8| {
            format!(
                "cup = {{ entry_rounds = [1], lower_tier_home = {home}, lower_tier_home_until = {until} }}"
            )
        };
        assert!(
            RuleSet::load_layers(&data_dir(), &[vec![(file.to_owned(), with(true, 1))]]).is_ok()
        );
        for (home, until) in [(true, 0), (false, 1)] {
            let e = refusal(file, &with(home, until));
            assert_eq!(e.key, "cup.lower_tier_home_until", "{e}");
        }
    }

    #[test]
    fn the_second_stage_of_a_division_is_checked() {
        let seats = "{ side = \"upper\", rank = -3 }, { side = \"lower\", rank = 3 }";
        let with = |division: u8, up: &str, stay: &str, rest: &str, round: &str| {
            format!(
                "groups = [1, 1, 2]\n\
                 second_stage = {{ division = {division}, pools = [{{ name = \"montée\", seats = [{up}] }}, {{ name = \"maintien\", seats = [{stay}] }}]{rest} }}\n\
                 [[boundaries]]\ndown = 2\nup = 2\nplayoff = []\n\
                 [[boundaries]]\ndown = 2\nup = 2\nplayoff = [{{ seats = [{seats}], legs = 2{round} }}]\n"
            )
        };
        let (up, stay) = ("[1, 1], [2, 1], [1, 2], [2, 2]", "[1, 3], [2, 3]");
        let file = "nations/compact.toml";
        // the places of the boundary are those of the first pool, not of each group
        let layer = vec![(
            file.to_owned(),
            with(3, up, stay, ", points = [0, 0, 0, 0, 2, 1]", ""),
        )];
        let rules = RuleSet::load_layers(&data_dir(), &[layer]).unwrap();
        let compact = rules.profiles.iter().find(|p| p.name == "compact").unwrap();
        let stage = compact.second_stage.as_ref().unwrap();
        assert_eq!((stage.pools.len(), stage.clubs()), (2, 6));
        for (text, key) in [
            (with(1, up, stay, "", ""), "second_stage.division"),
            (with(3, up, "[1, 3]", "", ""), "second_stage.pools"),
            (with(3, up, "[1, 3], [2, 4]", "", ""), "second_stage.pools"),
            (with(3, up, "[1, 3], [1, 3]", "", ""), "second_stage.pools"),
            (with(3, up, "[1, 3], [3, 3]", "", ""), "second_stage.pools"),
            (
                with(3, up, stay, ", points = [2, 1]", ""),
                "second_stage.points",
            ),
            (
                with(3, up, stay, "", ", pairing = \"groups\""),
                "second_stage.division",
            ),
        ] {
            let e = refusal(file, &text);
            assert_eq!(e.key, key, "{e}");
        }
    }

    #[test]
    fn the_dates_of_two_stages_are_checked() {
        let with = |end: u8, start: u8| {
            format!(
                "[[lower]]\nfrom = 2\nleague_start = {{ month = 8, day = 15 }}\nleague_end = {{ year = 1, month = 5, day = 1 }}\n\
                 stages = {{ first_end = {{ year = 1, month = 1, day = {end} }}, second_start = {{ year = 1, month = 2, day = {start} }} }}\n\
                 decider_date = {{ year = 1, month = 5, day = 4 }}\nplayoff_dates = [{{ year = 1, month = 5, day = 8 }}]\n"
            )
        };
        let file = "calendars/autumn-spring-festive.toml";
        let layer = vec![(file.to_owned(), with(25, 10))];
        let rules = RuleSet::load_layers(&data_dir(), &[layer]).unwrap();
        let model = (rules.calendars.iter())
            .find(|c| !c.lower.is_empty())
            .unwrap();
        let day = |rule: DateRule| rule.resolve(2026).to_string();
        let span = |second| {
            let stage = model.division(1).stage(second);
            [stage.league_start, stage.league_end].map(day)
        };
        assert_eq!(span(false), ["2026-08-15", "2027-01-25"]);
        assert_eq!(span(true), ["2027-02-10", "2027-05-01"]);
        let wrong = with(25, 10).replace("month = 2, day = 10", "month = 1, day = 20");
        assert_eq!(refusal(file, &wrong).key, "lower[0].stages");
        let soon = with(25, 10).replace("month = 2, day = 10", "month = 1, day = 27");
        assert_eq!(refusal(file, &soon).key, "lower[0].stages.second_start");
    }

    #[test]
    fn the_groups_of_a_division_are_checked() {
        let seats = "{ side = \"lower\", rank = 2 }, { side = \"lower\", rank = 3 }";
        let with = |groups: &str, down: u8| {
            format!(
                "groups = {groups}\n[[boundaries]]\ndown = 3\nup = 3\nplayoff = []\n\
                 [[boundaries]]\ndown = {down}\nup = 1\nplayoff = [{{ seats = [{seats}], legs = 2 }}]\n"
            )
        };
        let file = "nations/compact.toml";
        // one promotion a group, two by the play-off
        let layer = vec![(file.to_owned(), with("[1, 1, 2]", 4))];
        let rules = RuleSet::load_layers(&data_dir(), &[layer]).unwrap();
        let compact = rules.profiles.iter().find(|p| p.name == "compact").unwrap();
        assert_eq!([0, 2, 7].map(|tier| compact.groups(tier)), [1, 2, 1]);
        assert_eq!(refusal(file, &with("[1, 1, 2]", 3)).key, "boundaries[1]");
        assert_eq!(refusal(file, &with("[1, 1, 0]", 4)).key, "groups[2]");
        assert_eq!(refusal(file, &with("[2, 1, 2]", 4)).key, "groups[0]");
    }

    #[test]
    fn the_late_entries_of_a_cup_are_checked() {
        let file = "nations/compact.toml";
        let with = |keys: &str| format!("cup = {{ entry_rounds = [1], {keys} }}");
        let sound = with("full = { round = 3, clubs = 32 }, supercup_round = 3, seeded_until = 4");
        assert!(RuleSet::load_layers(&data_dir(), &[vec![(file.to_owned(), sound)]]).is_ok());
        for (keys, key) in [
            ("supercup_round = 3", "cup.supercup_round"),
            (
                "full = { round = 3, clubs = 32 }, supercup_round = 4",
                "cup.supercup_round",
            ),
            ("seeded_until = 0", "cup.seeded_until"),
        ] {
            let e = refusal(file, &with(keys));
            assert_eq!(e.key, key, "{e}");
        }
        let second = "league_cup = { entry_rounds = [1], full = { round = 3, clubs = 32 }, supercup_round = 3 }";
        assert_eq!(refusal(file, second).key, "league_cup.supercup_round");
        let ranked = with("tie = \"extra_time_then_better_ranked\"");
        assert_eq!(refusal(file, &ranked).key, "cup.tie");
    }

    #[test]
    fn the_pots_of_a_cup_are_checked() {
        let file = "nations/compact.toml";
        let with =
            |keys: &str| format!("cup = {{ entry_rounds = [1], lower_tier_home = false, {keys} }}");
        let pots = "pots = { best = 32, divisions = 2 }";
        let full = "full = { round = 2, clubs = 32 }";
        let sound = vec![(file.to_owned(), with(&format!("{pots}, {full}")))];
        let rules = RuleSet::load_layers(&data_dir(), &[sound]).unwrap();
        let cup = &rules
            .profiles
            .iter()
            .find(|p| p.name == "compact")
            .unwrap()
            .cup;
        assert_eq!(
            cup.pots,
            Some(CupPots {
                best: 32,
                divisions: 2
            })
        );
        for (keys, key) in [
            ("pots = { best = 0, divisions = 2 }", "cup.pots"),
            ("pots = { best = 32, divisions = 0 }", "cup.pots"),
            (&format!("{pots}, seeded_until = 2"), "cup.pots"),
            (&format!("{pots}, regional_until = 2"), "cup.pots"),
            (&format!("{pots}, {full}, supercup_round = 2"), "cup.pots"),
        ] {
            let e = refusal(file, &with(keys));
            assert_eq!(e.key, key, "{e}");
        }
        let home = format!("cup = {{ entry_rounds = [1], lower_tier_home = true, {pots} }}");
        assert_eq!(refusal(file, &home).key, "cup.pots");
        let four = "supercup = { format = \"four\", timing = \"opening\", at_challenger = true }";
        assert_eq!(refusal(file, four).key, "supercup.at_challenger");
        let second = format!("league_cup = {{ entry_rounds = [1], {pots} }}");
        assert_eq!(refusal(file, &second).key, "league_cup.pots");
    }

    #[test]
    fn what_a_reserve_team_may_do_is_checked() {
        let file = "nations/compact.toml";
        let with = |reserves: &str| {
            format!(
                "reserves_from = 3\nregistration = {{ squad = 30, free_age = 21, foreigners = 17, loans = 6, loans_per_club = 3, clubs_per_season = 3{reserves} }}"
            )
        };
        let sound = with(", reserves = { free_age = 22, over = 3 }");
        let layer = vec![(file.to_owned(), sound)];
        let rules = RuleSet::load_layers(&data_dir(), &[layer]).unwrap();
        let compact = rules.profiles.iter().find(|p| p.name == "compact").unwrap();
        assert_eq!(compact.reserves_from, Some(3));
        let young = ReserveAge {
            free_age: 22,
            over: 3,
        };
        assert_eq!(compact.registration().reserves, Some(young));
        assert_eq!(rules.defaults.registration.reserves, None);
        assert_eq!(refusal(file, "reserves_from = 1").key, "reserves_from");
        let old = with(", reserves = { free_age = 16, over = 3 }");
        assert_eq!(refusal(file, &old).key, "registration");
    }

    #[test]
    fn who_opens_a_play_off_of_one_match_is_refused() {
        let file = "nations/compact.toml";
        let with = |legs: u8| {
            format!(
                "[[boundaries]]\ndown = 2\nup = 2\nplayoff = [{{ seats = [{{ side = \"upper\", rank = -3 }}, {{ side = \"lower\", rank = 3 }}], \
                 legs = {legs}, better_ranked_opens = true }}]\n[[boundaries]]\ndown = 3\nup = 3\n"
            )
        };
        assert!(RuleSet::load_layers(&data_dir(), &[vec![(file.to_owned(), with(2))]]).is_ok());
        let e = refusal(file, &with(1));
        assert_eq!(e.key, "boundaries[0].playoff[0].better_ranked_opens", "{e}");
    }

    #[test]
    fn the_dates_of_the_lower_divisions_are_checked() {
        let with = |from: u8, midweek: &str| {
            format!(
                "[[lower]]\nfrom = {from}\nmidweek = \"{midweek}\"\nweekend = [{{ day = \"sat\", weight = 1 }}]\nleague_start = {{ month = 8, day = 15 }}\n\
                 league_end = {{ year = 1, month = 5, day = 1 }}\ndecider_date = {{ year = 1, month = 5, day = 4 }}\n\
                 playoff_dates = [{{ year = 1, month = 5, day = 8 }}]\n"
            )
        };
        let file = "calendars/autumn-spring-festive.toml";
        let layer = vec![(file.to_owned(), with(2, "tue"))];
        assert!(RuleSet::load_layers(&data_dir(), &[layer]).is_ok());
        assert_eq!(refusal(file, &with(1, "tue")).key, "lower[0].from");
        assert_eq!(refusal(file, &with(2, "sat")).key, "lower[0].midweek");
        let twice = |second| with(2, "tue") + &with(second, "tue");
        assert!(RuleSet::load_layers(&data_dir(), &[vec![(file.to_owned(), twice(3))]]).is_ok());
        assert_eq!(refusal(file, &twice(2)).key, "lower[1].from");
    }

    #[test]
    fn shipped_data_loads_and_resolves() {
        let r = RuleSet::load_dir(&data_dir()).unwrap();
        assert_eq!((r.calendars.len(), r.profiles.len()), (3, 4));
        for p in &r.profiles {
            assert_eq!(
                p.points(),
                Points {
                    win: 3,
                    draw: 1,
                    loss: 0
                }
            );
            assert_eq!(p.supercup.tie(), Tie::Penalties);
            assert!(
                p.boundaries
                    .iter()
                    .flat_map(|b| &b.playoff)
                    .all(|round| round.tie.is_some())
            );
        }
        let ladder = r.profiles.iter().find(|p| p.name == "ladder").unwrap();
        assert_eq!(ladder.cup.tie(), Tie::Penalties);
        assert_eq!(r.boundary(0, 5), r.profiles[0].boundaries.last().unwrap()); // la dernière frontière se répète
        assert_eq!(r.validate(), Ok(())); // as on rules stored in a game
    }

    #[test]
    fn inheritance_prefers_the_closest_level() {
        // en tête de fichier : après un [[boundaries]], les clés appartiendraient à la frontière
        let nation = format!(
            "points = {{ win = 2, draw = 1, loss = 0 }}\ntie = \"penalties\"\n{}",
            read("nations/compact.toml")
        );
        let r = from_texts(
            &read("defaults.toml"),
            &read("balance.toml"),
            &read("match.toml"),
            &read("tactics.toml"),
            &read("market.toml"),
            &read("finance.toml"),
            &read("development.toml"),
            &read("dressing_room.toml"),
            &read("press.toml"),
            &read("news.toml"),
            &read("scouting.toml"),
            &[("calendars/c.toml", &read("calendars/calendar-year.toml"))],
            &[("nations/x.toml", &nation)],
        )
        .unwrap();
        assert_eq!(r.profiles[0].points().win, 2);
        assert_eq!(r.profiles[0].cup.tie(), Tie::Penalties);
        assert_eq!(r.profiles[0].legs(), 2);
    }

    #[test]
    fn unknown_key_names_file_and_key() {
        let nation = read("nations/compact.toml").replace("pyramid", "pyramd");
        let e = from_texts(
            &read("defaults.toml"),
            &read("balance.toml"),
            &read("match.toml"),
            &read("tactics.toml"),
            &read("market.toml"),
            &read("finance.toml"),
            &read("development.toml"),
            &read("dressing_room.toml"),
            &read("press.toml"),
            &read("news.toml"),
            &read("scouting.toml"),
            &[("calendars/c.toml", &read("calendars/calendar-year.toml"))],
            &[("nations/x.toml", &nation)],
        )
        .unwrap_err();
        assert_eq!(e.file, "nations/x.toml");
        assert!(e.to_string().contains("pyramd"), "{e}");
    }

    #[test]
    fn a_season_starts_the_day_after_the_one_before() {
        let year = read("calendars/calendar-year.toml");
        let late = year.replace(
            "season_start = { month = 1, day = 1 }",
            "season_start = { month = 2, day = 1 }",
        );
        assert_ne!(year, late);
        let e = from_texts(
            &read("defaults.toml"),
            &read("balance.toml"),
            &read("match.toml"),
            &read("tactics.toml"),
            &read("market.toml"),
            &read("finance.toml"),
            &read("development.toml"),
            &read("dressing_room.toml"),
            &read("press.toml"),
            &read("news.toml"),
            &read("scouting.toml"),
            &[("calendars/c.toml", &late)],
            &[("nations/x.toml", &read("nations/compact.toml"))],
        )
        .unwrap_err();
        assert!(e.to_string().contains("season_end"), "{e}");
    }

    #[test]
    fn nation_level_falls_evenly_with_the_strength_rank() {
        let level = NationLevel {
            best: 10,
            worst: -30,
            ranks: 5,
            reputation_per_tenth: 50,
        };
        let tenths: Vec<i32> = (1..=6).map(|s| level.tenths(s)).collect();
        assert_eq!(tenths, [10, 0, -10, -20, -30, -30]); // beyond the last rank: the last level
        assert_eq!(level.reputation(1), 0); // the best nations keep the whole scale
        assert_eq!(level.reputation(5), -2_000);
    }

    #[test]
    fn unbalanced_or_malformed_boundaries_are_refused() {
        let cases = [
            ("down = 3\nup = 3\n", "down = 2\nup = 3\n"), // pas de barrage : down != up
            ("legs = 2 }]", "legs = 3 }]"),               // manches hors de 1..=2
            (
                "{ side = \"lower\", rank = 3 }], legs = 2 }]", // trois sièges au premier tour
                "{ side = \"lower\", rank = 3 }, { side = \"lower\", rank = 4 }], legs = 2 }]",
            ),
        ];
        for (from, to) in cases {
            let nation = read("nations/compact.toml").replacen(from, to, 1);
            let e = from_texts(
                &read("defaults.toml"),
                &read("balance.toml"),
                &read("match.toml"),
                &read("tactics.toml"),
                &read("market.toml"),
                &read("finance.toml"),
                &read("development.toml"),
                &read("dressing_room.toml"),
                &read("press.toml"),
                &read("news.toml"),
                &read("scouting.toml"),
                &[("calendars/c.toml", &read("calendars/calendar-year.toml"))],
                &[("nations/x.toml", &nation)],
            )
            .unwrap_err();
            assert!(e.key.starts_with("boundaries["), "{from} → {e}");
        }
    }

    #[test]
    fn calendar_incompatible_with_rest_is_refused() {
        let cal =
            read("calendars/calendar-year.toml").replace("midweek = \"thu\"", "midweek = \"tue\"");
        let e = from_texts(
            &read("defaults.toml"),
            &read("balance.toml"),
            &read("match.toml"),
            &read("tactics.toml"),
            &read("market.toml"),
            &read("finance.toml"),
            &read("development.toml"),
            &read("dressing_room.toml"),
            &read("press.toml"),
            &read("news.toml"),
            &read("scouting.toml"),
            &[("calendars/c.toml", &cal)],
            &[("nations/x.toml", &read("nations/compact.toml"))],
        )
        .unwrap_err();
        assert_eq!(
            (e.file.as_str(), e.key.as_str()),
            ("calendars/c.toml", "midweek")
        );
    }

    #[test]
    fn other_refusals_name_their_key() {
        let cal = || read("calendars/autumn-spring-festive.toml");
        let nation = || read("nations/compact.toml");
        let cases = [
            // (calendar, nation, expected file, expected key)
            (
                cal().replace("day = 29 }", "day = 28 }"),
                nation(),
                "calendars/c.toml",
                "holiday_rounds[1]",
            ),
            (
                cal().replace("day = \"sun\"", "day = \"mon\""),
                nation(),
                "calendars/c.toml",
                "weekend[1].day",
            ),
            (
                cal(),
                nation().replace("\"goals_for\"]", "\"goal_difference\"]"),
                "nations/x.toml",
                "tie_breakers[3]",
            ),
            (
                cal(),
                nation().replace("true }", "true, tie = \"better_ranked\" }"),
                "nations/x.toml",
                "cup.tie",
            ),
            (
                cal(),
                format!("legs = 0\n{}", nation()),
                "nations/x.toml",
                "legs",
            ),
        ];
        for (cal, nation, file, key) in cases {
            let e = from_texts(
                &read("defaults.toml"),
                &read("balance.toml"),
                &read("match.toml"),
                &read("tactics.toml"),
                &read("market.toml"),
                &read("finance.toml"),
                &read("development.toml"),
                &read("dressing_room.toml"),
                &read("press.toml"),
                &read("news.toml"),
                &read("scouting.toml"),
                &[("calendars/c.toml", &cal)],
                &[("nations/x.toml", &nation)],
            )
            .unwrap_err();
            assert_eq!((e.file.as_str(), e.key.as_str()), (file, key), "{e}");
        }
        let e = from_texts(
            &read("defaults.toml"),
            &read("balance.toml"),
            &read("match.toml"),
            &read("tactics.toml"),
            &read("market.toml"),
            &read("finance.toml"),
            &read("development.toml"),
            &read("dressing_room.toml"),
            &read("press.toml"),
            &read("news.toml"),
            &read("scouting.toml"),
            &[("calendars/a.toml", &cal()), ("calendars/b.toml", &cal())],
            &[("nations/x.toml", &nation())],
        )
        .unwrap_err();
        assert_eq!(
            (e.file.as_str(), e.key.as_str()),
            ("calendars/b.toml", "name")
        );
    }

    /// The shipped rules with one nation, one file changed by `edit`.
    fn edited(file: &str, edit: impl Fn(String) -> String) -> Result<RuleSet, RulesError> {
        let text = |rel: &str| {
            let text = read(rel);
            if rel == file { edit(text) } else { text }
        };
        from_texts(
            &text("defaults.toml"),
            &text("balance.toml"),
            &text("match.toml"),
            &text("tactics.toml"),
            &text("market.toml"),
            &text("finance.toml"),
            &text("development.toml"),
            &text("dressing_room.toml"),
            &text("press.toml"),
            &text("news.toml"),
            &text("scouting.toml"),
            &[("calendars/c.toml", &read("calendars/calendar-year.toml"))],
            &[("nations/x.toml", &text("nations/compact.toml"))],
        )
    }

    #[test]
    fn cards_and_squads_follow_the_competition() {
        let r = edited("nations/compact.toml", |nation| {
            format!(
                "squad = {{ bench = 7, substitutions = 3, windows = 3, extra_time_substitutions = 1 }}\n\
                 discipline = {{ first = 3, step = 3, second_yellow = 1, red = [1, 2], points = [1, 3] }}\n{nation}"
            )
        })
        .unwrap();
        assert_eq!(r.profiles[0].squad().bench, 7);
        assert_eq!(r.profiles[0].discipline().first, 3);
        let r = RuleSet::load_dir(&data_dir()).unwrap();
        let costly = |d: Discipline| (0..=12).filter(|&n| d.suspends(n)).collect::<Vec<u8>>();
        assert_eq!(costly(r.profiles[0].discipline()), [5, 10]);
        // each step one card shorter, down to the shortest one
        let with = |shortest: u8| Discipline {
            step: 4,
            shortest_step: Some(shortest),
            ..r.defaults.discipline
        };
        assert_eq!(costly(with(3)), [5, 9, 12]);
        let all = |d: Discipline| (0..=20).filter(|&n| d.suspends(n)).collect::<Vec<u8>>();
        assert_eq!(all(with(2)), [5, 9, 12, 14, 16, 18, 20]);
        assert_eq!(all(with(3)), [5, 9, 12, 15, 18]);
        assert!(with(2).check("discipline").is_ok());
        assert!(with(0).check("discipline").is_err() && with(5).check("discipline").is_err());
        let conf = r.continental.as_ref().unwrap();
        assert_eq!(costly(conf.discipline()), [4, 6, 8, 10, 12]);
        assert_eq!((r.defaults.squad.bench, conf.squad().bench), (9, 12));
    }

    #[test]
    fn a_club_knows_what_its_best_players_cost_when_it_sets_its_level() {
        let market = &RuleSet::load_dir(&data_dir()).unwrap().market;
        let spread = i64::from(market.spread);
        for level in [90, 120, 150, 170] {
            let mean = market.mean_wage(level);
            let ends = [level - spread, level + spread].map(|l| market.wage.at(l));
            assert!((ends[0]..ends[1]).contains(&mean));
            // more than if they were all alike
            assert!(mean > market.wage.at(level), "{level}");
            assert_eq!(market.level_paid(mean), level);
            assert_eq!(market.level_paid(mean - 1), level - 1);
        }
        assert_eq!([0, i64::MAX].map(|w| market.level_paid(w)), [50, 200]);
    }

    #[test]
    fn absurd_match_rules_are_refused_with_their_key() {
        let cases = [
            (
                "match.toml",
                "penalty = 0.75",
                "penalty = 1.5",
                "shot.penalty",
            ),
            (
                "match.toml",
                "penalty = 0.75",
                "penalty = nan",
                "shot.penalty",
            ),
            (
                "match.toml",
                "stamina = { stamina = 1 }",
                "stamina = {}",
                "skills.stamina",
            ),
            ("match.toml", "far = 13.0", "far = 2.0", "cross.near"),
            (
                "match.toml",
                "days = [1, 3]",
                "days = [3, 1]",
                "ailments[0]",
            ),
            (
                "scouting.toml",
                "[950, 2], [1_000, 1]]",
                "[950, 2], [1_000, 0]]",
                "margin",
            ),
            ("scouting.toml", "[150, 24]", "[150, 34]", "margin"),
            ("scouting.toml", "abroad = 150", "abroad = 1_500", "abroad"),
            ("scouting.toml", "focus = 3", "focus = 0", "focus"),
            (
                "development.toml",
                "kept = 953",
                "kept = 1_001",
                "load.kept",
            ),
            (
                "development.toml",
                "[[1, 850], [10, 1_000], [20, 1_150]]",
                "[[1, 850], [1, 1_000]]",
                "factors.staff",
            ),
            (
                "development.toml",
                "loss = [[28, 0]",
                "loss = [[28, -5]",
                "families.physical.loss",
            ),
            (
                "development.toml",
                "acceleration = 3,",
                "passing = 3,",
                "families.physical.fragile",
            ),
            ("development.toml", "winger = 9", "winger = 90", "maturity"),
            (
                "dressing_room.toml",
                "step = 150",
                "step = 1_500",
                "mood.step",
            ),
            (
                "dressing_room.toml",
                "[[8, 0], [20, -7], [40, -15]]",
                "[[8, 0], [20, -7], [40, -150]]",
                "mood.level",
            ),
            ("dressing_room.toml", "lost = 28", "lost = 45", "support"),
            (
                "dressing_room.toml",
                "broken = -24",
                "broken = 24",
                "words.promise.broken",
            ),
            (
                "dressing_room.toml",
                "sack = 12",
                "sack = 90",
                "board.notice",
            ),
            (
                "dressing_room.toml",
                "stop = [62, 72]",
                "stop = [45, 72]",
                "coaches.stop",
            ),
            (
                "press.toml",
                "{ tone = \"own_up\", text = \"Les",
                "{ tone = \"own\", text = \"Les",
                "topics[0]",
            ),
            (
                "press.toml",
                "context = \"lost_group\"",
                "context = \"notice\"",
                "topics",
            ),
            (
                "press.toml",
                "\"Votre poste se joue-t-il sur les prochains matchs ?\"",
                "\"Et {joueur} ?\"",
                "topics[0]",
            ),
            (
                "press.toml",
                "contre {adversaire} :",
                "contre {rival} :",
                "topics[8]",
            ),
            (
                "news.toml",
                "story = \"win\"",
                "story = \"draw\"",
                "stories",
            ),
            (
                "news.toml",
                "Match nul contre {adversaire}",
                "Match nul contre {rival}",
                "stories[2]",
            ),
            (
                "news.toml",
                "{joueur} veut quitter le club.",
                "{joueur} veut {montant}.",
                "stories[16]",
            ),
            ("match.toml", "odds = [25,", "odds = [95,", "weather"),
            ("match.toml", "shooting      = [", "shoting = [", ""),
            (
                "match.toml",
                "heading       = [0, 7",
                "heading = [0, 70",
                "positions.needs.heading",
            ),
            (
                "tactics.toml",
                "position = \"goalkeeper\"",
                "position = \"striker\"",
                "formations[0].slots[0]",
            ),
            (
                "tactics.toml",
                "side = 50 }",
                "side = 150 }",
                "formations[0].slots[0]",
            ),
            (
                "tactics.toml",
                "tendencies = { forward = -1, marking = 1 }",
                "tendencies = { forward = -128, marking = 1 }",
                "roles[1].tendencies.forward",
            ),
            (
                "tactics.toml",
                "popularity = 18",
                "popularity = 1800",
                "formations[0].popularity",
            ),
            ("market.toml", "outfield = 22", "outfield = 40", "squad"),
            (
                "market.toml",
                "newcomers = 12",
                "newcomers = 15",
                "newcomers",
            ),
            ("defaults.toml", "bench = 9", "bench = 2", "squad.bench"),
            ("defaults.toml", "step = 5", "step = 0", "discipline"),
            (
                "defaults.toml",
                "red = [1, 3]",
                "red = [3, 1]",
                "discipline.red",
            ),
            (
                "defaults.toml",
                "match_sheet_days = 30",
                "match_sheet_days = 0",
                "match_sheet_days",
            ),
            // a release clause at three times the price would not hold in 32 bits
            (
                "market.toml",
                "[200, 180_000_000]]",
                "[200, 1_800_000_000]]",
                "value",
            ),
            (
                "market.toml",
                "[200, 420_000]]",
                "[200, 42_000_000]]",
                "wage",
            ),
        ];
        for (file, from, to, key) in cases {
            assert!(read(file).contains(from), "{file} : {from}");
            let e = edited(file, |text| text.replacen(from, to, 1)).unwrap_err();
            assert_eq!((e.file.as_str(), e.key.as_str()), (file, key), "{e}");
        }
        let e = edited("match.toml", |t| t.replace("\"strain\"", "\"wear\"")).unwrap_err();
        assert_eq!(
            (e.file.as_str(), e.key.as_str()),
            ("match.toml", "ailments")
        );
        let e = edited("tactics.toml", |t| t.replacen("role = \"", "role = \"x", 1)).unwrap_err();
        assert!(e.problem.contains("inconnu"), "{e}");
        let e = edited("nations/compact.toml", |t| {
            format!("discipline = {{ first = 0, step = 1, second_yellow = 1, red = [1, 2], points = [1, 3] }}\n{t}")
        })
        .unwrap_err();
        assert_eq!(
            (e.file.as_str(), e.key.as_str()),
            ("nations/x.toml", "discipline")
        );
    }

    #[test]
    fn rules_roundtrip_through_postcard() {
        let r = RuleSet::load_dir(&data_dir()).unwrap();
        let bytes = postcard::to_allocvec(&r).unwrap();
        assert_eq!(postcard::from_bytes::<RuleSet>(&bytes).unwrap(), r);
    }

    #[test]
    fn playoff_shapes() {
        let seat = |rank| Seat {
            side: Side::Lower,
            rank,
        };
        let round = |seats: Vec<Seat>| PlayoffRound {
            seats,
            legs: 1,
            ..PlayoffRound::default()
        };
        let winners = |rounds: &[PlayoffRound]| playoff_winners(rounds, [1, 1]);
        assert_eq!(winners(&[]), Ok(0));
        let ladder = [round(vec![seat(4), seat(5)]), round(vec![seat(3)])];
        assert_eq!(winners(&ladder), Ok(1));
        assert!(winners(&[round(vec![seat(3), seat(4), seat(5)])]).is_err());
        assert!(winners(&[round(vec![seat(3), seat(6)]), round(vec![])]).is_err()); // un seul participant au tour 2
        // the seats are those of each group: two of them meet
        let cross = [round((2..=5).map(seat).collect()), round(vec![])];
        assert_eq!(winners(&cross), Ok(1));
        assert_eq!(playoff_winners(&cross, [1, 2]), Ok(2));
        // a round in each group needs an even number of clubs in each, one with seeded clubs no more than half of them new
        let paired = |ranks: &[i8], pairing| PlayoffRound {
            pairing,
            ..round(ranks.iter().map(|r| seat(*r)).collect())
        };
        let three = |rounds: &[PlayoffRound]| playoff_winners(rounds, [1, 3]);
        let first = paired(&[5, 6, 7, 8, 9, 10], Pairing::Groups);
        let second = paired(&[4], Pairing::Groups);
        let mut third = paired(&[3], Pairing::Seeded);
        assert!(three(&[first.clone(), second.clone(), third.clone()]).is_err()); // neuf équipes
        third.league_cup_seat = Some(15);
        assert_eq!(three(&[first.clone(), second.clone(), third]), Ok(5));
        assert!(three(&[paired(&[4, 5, 6], Pairing::Groups)]).is_err());
        assert!(three(&[round(vec![seat(3), seat(4)]), second]).is_err());
        assert!(three(&[first, paired(&[2, 3, 4, 1], Pairing::Seeded)]).is_err());
    }

    #[test]
    fn the_four_doors_are_checked() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ofm-sim/tests/four-doors");
        let read = |name| {
            std::fs::read_to_string(dir.join(name))
                .unwrap()
                .replace("\r\n", "\n")
        };
        let (profile, calendar) = (read("profile.toml"), read("calendar.toml"));
        let load = |profile: &str, calendar: &str| {
            let layer = vec![
                ("nations/four-doors.toml".to_owned(), profile.to_owned()),
                ("calendars/four-doors.toml".to_owned(), calendar.to_owned()),
            ];
            RuleSet::load_layers(&data_dir(), &[layer])
        };
        load(&profile, &calendar).unwrap();
        for (from, to, key) in [
            ("title = 1", "title = 3", "level_on_points"),
            (
                "playoff_settled_by = 15",
                "playoff_settled_by = 0",
                "boundaries[0]",
            ),
            (
                "rank = -5",
                "rank = -5 }, { side = \"upper\", rank = -6",
                "boundaries[1]",
            ),
            (
                "{ side = \"upper\", rank = -5 }",
                "{ side = \"lower\", rank = 2 }",
                "boundaries[1]",
            ),
            ("playout_settled_by", "playoff_settled_by", "boundaries[1]"),
            (
                "division = 3\n",
                "division = 2\n",
                "boundaries[1].playoff[2].league_cup_seat",
            ),
            (
                "division = 3\n",
                "division = 3\ndivisions = 2\n",
                "league_cup.division",
            ),
            (
                "regional_until = 3",
                "regional_until = 0",
                "league_cup.regional_until",
            ),
            (
                "entrants = [8, 28, 0, 8]",
                "entrants = [8, 28, 0, 7]",
                "cup.bracket",
            ),
            (
                "entrants = [8, 28, 0, 8]",
                "entrants = [8, 26, 0, 10]",
                "cup.bracket",
            ),
            ("1, 16, 40", "1, 1, 40", "cup.bracket"),
            (
                "divisions = 2\n",
                "divisions = 2\nlower_tier_home = true\n",
                "cup.bracket",
            ),
            (
                "divisions = 2\n",
                "divisions = 2\ndivision = 1\n",
                "cup.division",
            ),
            (
                "last_resort = \"lots\"",
                "last_resort = \"lots\"\ntie = \"better_ranked_unless_level\"",
                "tie",
            ),
        ] {
            let changed = profile.replacen(from, to, 1);
            assert_ne!(changed, profile, "{from}");
            let e = load(&changed, &calendar).unwrap_err();
            assert_eq!(e.key, key, "{from} → {to} : {e}");
        }
    }
}
