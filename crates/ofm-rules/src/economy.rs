//! Money and the market as data: curves, club finances, contracts, transfer windows, limits,
//! financial control and prize money. Amounts are whole currency units, shares are thousandths.

use ofm_core::Date;
use serde::{Deserialize, Serialize};

use crate::DateRule;
use crate::rules::{RulesError, ensure};

/// A line through points `[x, y]`, flat before the first one and after the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curve(pub Vec<[i64; 2]>);

impl Curve {
    pub fn at(&self, x: i64) -> i64 {
        let after = self.0.partition_point(|p| p[0] <= x);
        let (Some(&[x0, y0]), Some(&[x1, y1])) = (
            after.checked_sub(1).and_then(|i| self.0.get(i)),
            self.0.get(after),
        ) else {
            // before the first point or past the last one
            return self.0[after.saturating_sub(1)][1];
        };
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }

    /// The value at an age in months, for a curve by age in years.
    pub fn at_months(&self, months: i64) -> i64 {
        let after = self.0.partition_point(|p| p[0] * 12 <= months);
        let (Some(&[x0, y0]), Some(&[x1, y1])) = (
            after.checked_sub(1).and_then(|i| self.0.get(i)),
            self.0.get(after),
        ) else {
            return self.0[after.saturating_sub(1)][1];
        };
        y0 + (y1 - y0) * (months - x0 * 12) / ((x1 - x0) * 12)
    }

    /// The largest `x` between the first and last points whose value is at most `y`, for a curve
    /// that never goes down.
    pub fn reach(&self, y: i64) -> i64 {
        let (mut low, mut high) = (self.0[0][0], self.0[self.0.len() - 1][0]);
        while low < high {
            let middle = (low + high + 1) / 2;
            if self.at(middle) <= y {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        low
    }

    pub(crate) fn check(&self, key: &str) -> Result<(), RulesError> {
        ensure(!self.0.is_empty(), key, "aucun point")?;
        ensure(
            self.0.windows(2).all(|p| p[0][0] < p[1][0]),
            key,
            "les points doivent se suivre, de gauche à droite",
        )?;
        ensure(self.0.iter().all(|p| p[1] >= 0), key, "valeur négative")
    }

    fn check_rising(&self, key: &str) -> Result<(), RulesError> {
        self.check(key)?;
        ensure(
            self.0.windows(2).all(|p| p[0][1] <= p[1][1]),
            key,
            "la courbe ne doit jamais descendre",
        )
    }
}

/// When players can be registered, bounds included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferWindow {
    pub open: DateRule,
    pub close: DateRule,
}

/// Longest windows of a season, in days: twelve weeks around its start, eight in its middle.
const LONGEST_WINDOWS: [i32; 2] = [12 * 7, 8 * 7];
/// Longest time they may cover together.
const LONGEST_IN_ALL: i32 = 16 * 7;

impl TransferWindow {
    pub fn resolve(&self, year: i32) -> (Date, Date) {
        (self.open.resolve(year), self.close.resolve(year))
    }
}

pub(crate) fn check_windows(windows: &[TransferWindow]) -> Result<(), RulesError> {
    ensure(
        windows.len() == LONGEST_WINDOWS.len(),
        "transfer_windows",
        format!("{} fenêtre(s) : il en faut deux par saison", windows.len()),
    )?;
    let mut in_all = 0;
    for (i, (w, longest)) in windows.iter().zip(LONGEST_WINDOWS).enumerate() {
        let key = format!("transfer_windows[{i}]");
        for rule in [&w.open, &w.close] {
            rule.check().or_else(|p| ensure(false, &key, p))?;
        }
        let (open, close) = w.resolve(2026);
        let days = close.days() - open.days() + 1;
        ensure(
            (1..=longest).contains(&days),
            &key,
            format!("{days} jours : de 1 à {longest}"),
        )?;
        in_all += days;
    }
    ensure(
        in_all <= LONGEST_IN_ALL,
        "transfer_windows",
        format!("{in_all} jours en tout : au plus {LONGEST_IN_ALL}"),
    )
}

/// Who a club can register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    /// Players over `free_age` in a senior squad.
    pub squad: u8,
    /// Players this young or younger take no place.
    pub free_age: u8,
    /// Players over `free_age` from another nation, within `squad`.
    pub foreigners: u8,
    /// Players over `free_age` loaned out, and as many loaned in.
    pub loans: u8,
    /// Loans between the same two clubs, each way.
    pub loans_per_club: u8,
    /// Clubs a player can be registered with in a season.
    pub clubs_per_season: u8,
    /// Another limit for the reserve teams.
    #[serde(default)]
    pub reserves: Option<ReserveAge>,
}

/// The players over an age a reserve team may have: theirs on the first day of the season.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveAge {
    pub free_age: u8,
    pub over: u8,
}

impl Registration {
    pub(crate) fn check(&self, key: &str) -> Result<(), RulesError> {
        ensure(
            self.squad >= 18 && self.foreigners <= self.squad,
            key,
            "au moins 18 joueurs, étrangers compris",
        )?;
        ensure(
            self.reserves.is_none_or(|r| r.free_age >= 19),
            key,
            "réserves : un âge d'au moins 19 ans",
        )?;
        ensure(
            self.clubs_per_season >= 1,
            key,
            "au moins un club par saison",
        )
    }
}

/// Financial control, checked when a season closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    /// Losses allowed over `seasons` seasons, as a share of a season's revenue; 0 for no limit.
    pub loss_limit: u16,
    pub seasons: u8,
    /// Highest cost of the squad as a share of revenue; 0 for no limit.
    pub squad_cost: u16,
    /// Fine, as a share of the excess.
    pub fine: u16,
    /// Points withdrawn at the last step.
    pub points: u8,
    /// Seasons a breach is remembered.
    pub memory: u8,
}

impl Control {
    pub(crate) fn check(&self, key: &str) -> Result<(), RulesError> {
        ensure(
            self.seasons >= 1 && self.memory >= 1,
            key,
            "seasons et memory : au moins 1",
        )
    }
}

/// Prize money of a continental competition.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prizes {
    /// To a club beaten in a qualifying round.
    pub qualifying: u32,
    /// For entering the league phase.
    pub entry: u32,
    pub win: u32,
    pub draw: u32,
    /// Per rank above the last one, itself included.
    pub place: u32,
    /// For the clubs straight in the round of 16, and for those seeded in the play-offs.
    pub top: [u32; 2],
    /// For playing the play-offs, the round of 16, the quarter-finals, the semi-finals, the final.
    pub rounds: [u32; 5],
    pub winner: u32,
    /// Shared between the clubs of the league phase by rank of coefficient.
    pub standing: u32,
}

/// What clubs earn and spend. A curve by level reads tenths of a level: the level of a division.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finance {
    /// Mean revenue of the clubs of a division, by its level.
    pub revenue: Curve,
    /// Shares of it from broadcasting and from tickets; the rest is commercial.
    pub broadcast: Curve,
    pub matchday: Curve,
    /// Share of the expected revenue spent on wages and their charges, and on running the club.
    pub wages: Curve,
    pub running: Curve,
    /// Mean attendance of a league match.
    pub crowd: Curve,
    /// Weight of a club by its place in its division, by reputation: 0 for the first, 100 for the
    /// last. Its share is its weight over those of the division.
    pub commercial_by_place: Curve,
    pub crowd_by_place: Curve,
    /// How much these weights count, by the level of the division: all at 1000, clubs are equal at 0.
    pub place_gap: Curve,
    /// Share of its commercial income a club keeps at least from one season to the next: its sponsors follow it.
    pub loyalty: u16,
    /// The same for a club that goes down.
    pub loyalty_down: u16,
    /// Shares of the broadcasting money: equal, by final rank, by audience.
    pub broadcast_split: [u16; 3],
    /// Shares of the running costs: stadium, academy; the rest is the staff and the offices.
    pub running_split: [u16; 2],
    /// Paid by the club on top of the wages.
    pub charges: u16,
    /// Yearly rate of an overdraft.
    pub interest: u16,
    /// Cash of a new game, as a share of the expected revenue.
    pub opening_cash: u16,
    /// Cash kept out of the transfer budget, as a share of the expected revenue.
    pub reserve: u16,
    /// Share of the cash above it handed to the transfer budget.
    pub spend: u16,
    /// Share of the cash above it added to the yearly wages, or of what is missing taken off.
    pub wage_spend: u16,
    /// Share of a sale handed to the transfer budget.
    pub sale_share: u16,
    /// Most the owner pays in at the end of a season to cover a debt, as a share of the revenue.
    pub owner: u16,
    /// Cash a club may keep then, as a share of the revenue: the owner takes half of the rest.
    pub cash_cap: u16,
    /// Broadcasting money of the division left, for the seasons that follow a relegation.
    pub parachute: Vec<u16>,
    /// Change of the wages after a relegation and after a promotion.
    pub relegation_cut: u16,
    pub promotion_raise: u16,
    /// Prize of the winner of a cup, as a share of the mean revenue of the first division: half as
    /// much for each round before.
    pub cup: u16,
    /// Likewise, that of the cup of the leagues.
    pub league_cup: u16,
}

impl Finance {
    pub(crate) fn check(&self) -> Result<(), RulesError> {
        self.revenue.check_rising("revenue")?;
        self.crowd.check_rising("crowd")?;
        for (key, curve) in [
            ("broadcast", &self.broadcast),
            ("matchday", &self.matchday),
            ("wages", &self.wages),
            ("running", &self.running),
            ("commercial_by_place", &self.commercial_by_place),
            ("crowd_by_place", &self.crowd_by_place),
            ("place_gap", &self.place_gap),
        ] {
            curve.check(key)?;
        }
        let share = |list: &[u16]| list.iter().map(|&s| u32::from(s)).sum::<u32>();
        ensure(
            share(&self.broadcast_split) == 1_000,
            "broadcast_split",
            "les trois parts font 1000",
        )?;
        ensure(
            share(&self.running_split) <= 1_000,
            "running_split",
            "au plus 1000 en tout",
        )?;
        ensure(
            self.relegation_cut < 1_000,
            "relegation_cut",
            "moins de 1000",
        )
    }
}

/// A release clause goes up to this share of the value.
const RELEASE: i128 = 3_000;
/// The dearest weekly wage, far under what 32 bits hold: raises come on top.
const TOP_WAGE: i64 = 10_000_000;

/// How players are valued and paid, and how clubs run by the computer deal with one another.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Market {
    /// Reference weekly wage and transfer value, by ability in tenths of a level. The value is
    /// that of a player at his best age, three years before the end of his contract.
    pub wage: Curve,
    /// Tenths of a level between the middle of a squad and its best third, or its weakest.
    pub spread: u8,
    pub value: Curve,
    /// Share of what separates a player from his potential that counts in his value, by age.
    pub promise: Curve,
    /// Value by age, and by days left on the contract.
    pub value_by_age: Curve,
    pub value_by_days: Curve,
    /// Longest contract offered, by age, in years.
    pub years: Curve,
    /// Longest contract by level of the squad, in tenths: small clubs sign for a season or two.
    pub years_by_level: Curve,
    /// Most a club offers one player, in thousandths of its wage budget.
    pub top_wage: u16,
    /// Goalkeepers wanted in a senior squad, and other players: these are spread as the formation of the club asks.
    pub keepers: u8,
    pub outfield: u8,
    /// Places a club leaves free for newcomers when it offers new contracts for the season to come.
    pub newcomers: u8,
    /// Senior players a club never goes under by selling, and over by buying.
    pub squad: [u8; 2],
    /// A club looks at the market one day out of this many while a window is open.
    pub every: u8,
    /// Players looked at on such a day, and talks opened.
    pub candidates: u16,
    pub talks: u8,
    /// Days an offer turned down is remembered.
    pub memory: u16,
    pub seller: Seller,
    /// Most a buyer pays, as a share of the value.
    pub buyer: u16,
    /// Agents, as a share of the fee.
    pub agents: u16,
    /// Of the fee, to the clubs that trained the player between 12 and 23.
    pub solidarity: u16,
    /// Of the wages left, to a player whose contract is broken.
    pub severance: u16,
    /// Fees paid over several years start at this amount.
    pub instalments: u32,
    /// How often, in thousandths, a contract holds a release clause, a sale a share of the next
    /// one, a loan an option, an obligation to buy.
    pub release: u16,
    pub sell_on: u16,
    pub option: u16,
    pub obligation: u16,
    pub answer: AnswerRules,
    pub human: HumanRules,
}

/// The market as a human meets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HumanRules {
    /// Days an offer for one of his players stands.
    pub days: u8,
    /// Price a club says, over the one it takes, in thousandths.
    pub margin: u16,
    /// Talks that fail before no one listens any more.
    pub tries: u8,
    /// What a player feels when he is kept from a club this much better, in marks of level.
    pub chance: u8,
    pub blocked: i8,
}

/// Price asked, as a share of the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seller {
    pub key: u16,
    pub rotation: u16,
    pub surplus: u16,
    /// Added for a buyer of the same division.
    pub rival: u16,
    /// Taken off by a club in debt or over its wage budget.
    pub debt: u16,
}

/// The marks a player gives an offer: he accepts when they add up to 0 or more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerRules {
    /// Raise a player under contract expects to move, in thousandths.
    pub raise: u16,
    /// Least share of the reference wage a player under contract accepts.
    pub free: u16,
    /// Share a free player asks for at first, how much it falls a month, and down to what.
    pub free_first: u16,
    pub free_step: u16,
    pub free_least: u16,
    /// Highest and lowest mark of the wage.
    pub wage: u8,
    /// Mark of a place in the eleven over a place on the bench, and of the bench over nothing.
    pub playing_time: u8,
    /// Reputation points worth one mark, and the highest mark they give.
    pub reputation: u16,
    pub level: u8,
    /// Mark lost by leaving one's country, won by coming back; won by staying at one's club.
    pub home: u8,
    /// Mood under which a player listens to others, half a mark a point, and the mark once he has
    /// asked to leave.
    pub unhappy: u8,
    pub wants_away: u8,
}

impl Market {
    /// Players of a full senior squad.
    pub fn full_squad(&self) -> usize {
        usize::from(self.keepers) + usize::from(self.outfield)
    }

    /// Weekly wage of the players of a squad of this level, on average.
    pub fn mean_wage(&self, level: i64) -> i64 {
        let spread = i64::from(self.spread);
        let all = [level - spread, level, level + spread].map(|l| self.wage.at(l));
        all.iter().sum::<i64>() / 3
    }

    /// The highest level of a squad whose players cost at most `wage` a week on average.
    pub fn level_paid(&self, wage: i64) -> i64 {
        let points = &self.wage.0;
        let (mut low, mut high) = (points[0][0], points[points.len() - 1][0]);
        while low < high {
            let middle = (low + high + 1) / 2;
            if self.mean_wage(middle) <= wage {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        low
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        self.wage.check_rising("wage")?;
        self.value.check_rising("value")?;
        for (key, curve) in [
            ("promise", &self.promise),
            ("value_by_age", &self.value_by_age),
            ("value_by_days", &self.value_by_days),
        ] {
            curve.check(key)?;
        }
        let peak = |c: &Curve| c.0.iter().map(|p| i128::from(p[1])).max().unwrap_or(0);
        let s = &self.seller;
        let asked = i128::from(s.key.max(s.rotation).max(s.surplus)) + i128::from(s.rival);
        let dearest = peak(&self.value) * peak(&self.value_by_age) * peak(&self.value_by_days)
            / 1_000_000
            * asked.max(RELEASE)
            / 1_000;
        ensure(
            dearest <= i128::from(u32::MAX),
            "value",
            format!("un prix irait jusqu'à {dearest} : au plus {}", u32::MAX),
        )?;
        ensure(
            peak(&self.wage) <= i128::from(TOP_WAGE),
            "wage",
            format!("au plus {TOP_WAGE} par semaine"),
        )?;
        for (key, curve) in [
            ("years", &self.years),
            ("years_by_level", &self.years_by_level),
        ] {
            curve.check(key)?;
            ensure(
                curve.0.iter().all(|p| (1..=5).contains(&p[1])),
                key,
                "un contrat dure de 1 à 5 ans",
            )?;
        }
        ensure(
            self.keepers >= 1
                && self.squad[0] >= 18
                && (usize::from(self.squad[0])..=usize::from(self.squad[1]))
                    .contains(&self.full_squad()),
            "squad",
            "au moins 18 joueurs, dont un gardien, et keepers + outfield entre les deux bornes",
        )?;
        ensure(
            usize::from(self.newcomers) + 11 <= self.full_squad(),
            "newcomers",
            "au moins onze joueurs à garder",
        )?;
        ensure(
            self.every >= 1 && self.talks >= 1 && self.candidates >= 1,
            "every",
            "every, talks et candidates : au moins 1",
        )?;
        ensure(
            self.human.days > 0
                && self.human.tries > 0
                && (1_000..=2_000).contains(&self.human.margin)
                && (-50..=0).contains(&self.human.blocked),
            "human",
            "un jour et un essai au moins, marge de 1 000 à 2 000, déception de -50 à 0",
        )?;
        ensure(
            (1..=1_000).contains(&self.top_wage),
            "top_wage",
            "de 1 à 1 000 millièmes",
        )?;
        ensure(
            self.answer.reputation >= 1,
            "answer.reputation",
            "au moins 1",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_goes_straight_between_its_points_and_flat_outside() {
        let c = Curve(vec![[10, 100], [20, 300], [40, 200]]);
        assert_eq!(
            [0, 10, 15, 20, 30, 40, 99].map(|x| c.at(x)),
            [100, 100, 200, 300, 250, 200, 200]
        );
        assert_eq!(Curve(vec![[5, 7]]).at(-3), 7);
    }

    #[test]
    fn reach_is_the_inverse_of_a_rising_curve() {
        let c = Curve(vec![[10, 100], [20, 300], [40, 5_000]]);
        assert_eq!(
            [0, 100, 200, 300, 9_999].map(|y| c.reach(y)),
            [10, 10, 15, 20, 40]
        );
        for x in 10..=40 {
            assert_eq!(c.reach(c.at(x)), x);
        }
    }

    #[test]
    fn bad_curves_are_refused() {
        assert!(Curve(vec![]).check("c").is_err());
        assert!(Curve(vec![[2, 1], [2, 3]]).check("c").is_err());
        assert!(Curve(vec![[1, -1]]).check("c").is_err());
        assert!(Curve(vec![[1, 3], [2, 1]]).check("c").is_ok());
        assert!(Curve(vec![[1, 3], [2, 1]]).check_rising("c").is_err());
    }

    #[test]
    fn windows_keep_to_the_international_limits() {
        let day = |month, day| DateRule {
            month,
            day,
            ..DateRule::default()
        };
        let w = |open, close| TransferWindow { open, close };
        let summer = w(day(7, 1), day(9, 1));
        let winter = w(day(1, 1), day(1, 31));
        assert!(check_windows(&[summer, winter]).is_ok());
        assert!(check_windows(&[summer]).is_err());
        assert!(
            check_windows(&[w(day(6, 1), day(9, 1)), winter]).is_err(),
            "93 jours"
        );
        assert!(check_windows(&[summer, w(day(1, 1), day(2, 28))]).is_err());
        assert!(
            check_windows(&[w(day(9, 1), day(7, 1)), winter]).is_err(),
            "à l'envers"
        );
    }
}
