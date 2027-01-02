//! Contracts, clauses, money and what clubs told one another: the tables of the market and of the
//! finances, and what a division is worth.

use ofm_core::Date;
use ofm_rules::{Control, Finance, StagePool};
use serde::{Deserialize, Serialize};

use crate::generate::club_spread;
use crate::ids::*;
use crate::model::*;
use crate::world::{IntegrityError, World, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClauseKind {
    /// Any club paying this may talk to the player.
    Release(u32),
    /// Share, in thousandths, of the next fee owed to the club that sold him.
    SellOn { share: u16, to: ClubId },
    /// Of a loan: the borrower may keep the player for this.
    Option(u32),
    /// Of a loan: the borrower buys the player for this when it ends.
    Obligation(u32),
}

/// A clause of a contract, written when it is signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clause {
    pub contract: ContractId,
    pub kind: ClauseKind,
}

/// Part of a fee paid later; the row goes once it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Payment {
    pub due: Date,
    pub payer: ClubId,
    pub payee: ClubId,
    pub amount: u32,
    /// What it is for the club that receives it: a purchase for the other.
    pub line: Line,
}

/// What money is earned from or spent on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Line {
    Broadcasting,
    Commercial,
    Tickets,
    Prizes,
    /// After a relegation.
    Parachute,
    Sales,
    /// Money put in by the owner, or taken back.
    Owner,
    Wages,
    Charges,
    Stadium,
    Academy,
    Running,
    Purchases,
    Agents,
    Severance,
    /// Received by the clubs that trained a player, out of the fee.
    Solidarity,
    Interest,
    Fines,
}

impl Line {
    pub const COUNT: usize = 18;
    pub const ALL: [Line; Line::COUNT] = [
        Line::Broadcasting,
        Line::Commercial,
        Line::Tickets,
        Line::Prizes,
        Line::Parachute,
        Line::Sales,
        Line::Owner,
        Line::Wages,
        Line::Charges,
        Line::Stadium,
        Line::Academy,
        Line::Running,
        Line::Purchases,
        Line::Agents,
        Line::Severance,
        Line::Solidarity,
        Line::Interest,
        Line::Fines,
    ];
    /// What a club earns by playing: neither sales nor the owner's money.
    pub const REVENUE: [Line; 5] = [
        Line::Broadcasting,
        Line::Commercial,
        Line::Tickets,
        Line::Prizes,
        Line::Parachute,
    ];
}

/// The money of a club over a season of its nation, and what its board decided for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub club: ClubId,
    pub season: SeasonId,
    pub opening: i64,
    /// Revenue the budgets are drawn from.
    pub expected: i64,
    /// Settled for the season: sponsors, and the part of the broadcasting money that does not
    /// depend on the final rank.
    pub commercial: i64,
    pub broadcasting: i64,
    pub running: i64,
    /// Weekly, before charges.
    pub wage_budget: i64,
    /// Left to spend on fees.
    pub transfer_budget: i64,
    /// Received (positive) and paid (negative), by `Line`.
    pub lines: [i64; Line::COUNT],
}

impl Account {
    pub fn line(&self, line: Line) -> i64 {
        self.lines[line as usize]
    }

    pub fn cash(&self) -> i64 {
        self.opening + self.lines.iter().sum::<i64>()
    }

    /// What the season brought or cost, but for the owner's money.
    pub fn result(&self) -> i64 {
        self.cash() - self.opening - self.line(Line::Owner)
    }

    pub fn revenue(&self) -> i64 {
        Line::REVENUE.iter().map(|&l| self.line(l)).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Penalty {
    Warning,
    Fine(u32),
    /// No new player until this day, included.
    Embargo(Date),
    /// Points taken off in the league of the season.
    Points(u8),
}

/// Amounts and shares (thousandths) as they were judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Breach {
    Losses {
        lost: i64,
        allowed: i64,
    },
    SquadCost {
        share: u32,
        allowed: u16,
    },
    /// Judged before the game began.
    Ruled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sanction {
    pub club: ClubId,
    /// The season it is served in.
    pub season: SeasonId,
    pub on: Date,
    pub penalty: Penalty,
    pub breach: Breach,
}

/// The marks a player gives an offer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    pub wage: i16,
    pub playing_time: i16,
    pub level: i16,
    pub home: i16,
    /// How happy he is where he is.
    pub mood: i16,
}

impl Marks {
    pub fn total(&self) -> i16 {
        self.wage + self.playing_time + self.level + self.home + self.mood
    }
}

/// Why a club wants a player, each part out of 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interest {
    pub need: i16,
    pub value: i16,
    pub finances: i16,
    pub timing: i16,
}

impl Interest {
    pub fn total(&self) -> i16 {
        self.need + self.value + self.finances + self.timing
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TalkEnd {
    Signed(Interest),
    /// The club that owns the player asked more than the buyer would pay.
    TooExpensive {
        asked: u32,
        offered: u32,
    },
    /// The club that owns the player has no one to replace him.
    NoReplacement,
    /// The club that owns the player has just signed him.
    JustArrived,
    /// He is out for too long to pass the medical.
    FailedMedical,
    /// The player said no: his lowest mark is his reason.
    Declined(Marks),
    /// The player preferred another club.
    ChoseAnother,
    /// The human who coaches the player keeps him.
    NotForSale,
}

/// How a club's talks for a player ended; kept for some days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub on: Date,
    pub club: ClubId,
    pub person: PersonId,
    pub end: TalkEnd,
}

/// What a club can expect from a season in its division.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forecast {
    pub commercial: i64,
    /// Equal share and audience.
    pub broadcasting: i64,
    /// Share by final rank, at mid-table.
    pub merit: i64,
    pub tickets: i64,
    /// Mean attendance of its league matches.
    pub crowd: i64,
    /// Mean price of a ticket, in hundredths.
    pub price: i64,
}

impl Forecast {
    pub fn total(&self) -> i64 {
        self.commercial + self.broadcasting + self.merit + self.tickets
    }
}

/// `amount` thousandths of `base`.
pub fn share(base: i64, amount: impl Into<i64>) -> i64 {
    base * amount.into() / 1_000
}

/// Money of a division of `clubs` clubs, `home` league matches each at home, whose level is
/// `level`; `place` is the club's place by reputation, 0 for the first.
pub fn forecast(
    rules: &Finance,
    level: i64,
    (place, clubs): (usize, usize),
    capacity: u32,
    home: u32,
) -> Forecast {
    let mean = rules.revenue.at(level);
    let percent = |place: usize| (100 * place).checked_div(clubs - 1).unwrap_or(50) as i64;
    // what the club gets when the mean is `mean` and each club counts for its weight
    let gap = rules.place_gap.at(level);
    let weighted = |mean: i64, curve: &ofm_rules::Curve| {
        let weight = |place| 1_000 + share(curve.at(percent(place)) - 1_000, gap);
        let all: i64 = (0..clubs).map(weight).sum();
        mean * clubs as i64 * weight(place) / all.max(1)
    };
    let broadcast = share(mean, rules.broadcast.at(level));
    let matchday = share(mean, rules.matchday.at(level));
    let [equal, merit, audience] = rules.broadcast_split.map(|s| share(broadcast, s));
    let (home, usual) = (i64::from(home.max(1)), rules.crowd.at(level).max(1));
    let price = matchday * 100 / (home * usual);
    let crowd = weighted(usual, &rules.crowd_by_place).min(i64::from(capacity));
    Forecast {
        commercial: weighted(mean - broadcast - matchday, &rules.commercial_by_place),
        broadcasting: equal + weighted(audience, &rules.commercial_by_place),
        merit,
        tickets: home * crowd * price / 100,
        crowd,
        price,
    }
}

impl World {
    pub fn add_person(&mut self, p: Person) -> PersonId {
        let id = PersonId::from_index(self.persons.len());
        self.index.contracts_by_person.push(Vec::new());
        self.index.player_seasons_by_person.push(Vec::new());
        self.persons.push(p);
        id
    }

    /// A player or a coach stops: he keeps his name and his history, not his attributes. Without a history, nothing
    /// is left but his name, his birth and his country.
    pub fn retire(&mut self, person: PersonId) {
        let unknown = self.contracts_of_person(person).is_empty()
            && self.player_seasons_of(person).is_empty();
        let p = &mut self.persons[person.index()];
        debug_assert!(p.is_player() || p.is_staff());
        p.role = Role::Retired;
        p.attrs = [0; ofm_rules::Attr::COUNT];
        p.potential = 0;
        (p.skill, p.load, p.ailment, p.fit_from) = (0, 0, 0, Date::default());
        // the state of a player who has none any more: a constant weighs nothing in a save
        (p.mood, p.trust) = (crate::NEUTRAL, crate::NEUTRAL);
        (p.energy, p.played_on) = (1_000, Date::default());
        if unknown {
            (p.height_cm, p.weight_kg, p.foot) = (0, 0, Foot::Right);
            (p.positions, p.reputation) = ([0; ofm_rules::Position::COUNT], 0);
        }
    }

    pub fn add_contract(&mut self, c: Contract) -> ContractId {
        let id = ContractId::from_index(self.contracts.len());
        self.index.contracts_by_team[c.team.index()].push(id);
        self.index.contracts_by_person[c.person.index()].push(id);
        self.contracts.push(c);
        id
    }

    /// Clauses are written with their contract, so they stay sorted.
    pub fn add_clause(&mut self, contract: ContractId, kind: ClauseKind) {
        debug_assert!(self.clauses.last().is_none_or(|c| c.contract <= contract));
        self.clauses.push(Clause { contract, kind });
    }

    pub fn clauses_of(&self, contract: ContractId) -> &[Clause] {
        let first = self.clauses.partition_point(|c| c.contract < contract);
        let last = self.clauses.partition_point(|c| c.contract <= contract);
        &self.clauses[first..last]
    }

    /// The contract with the club that owns the player, on loan or not.
    pub fn owner_contract(&self, person: PersonId, on: Date) -> Option<ContractId> {
        self.contracts_at(person, on)
            .find(|c| self.contracts[c.index()].kind == ContractKind::Permanent)
    }

    pub fn loan_of(&self, person: PersonId, on: Date) -> Option<ContractId> {
        self.contracts_at(person, on)
            .find(|c| self.contracts[c.index()].kind == ContractKind::Loan)
    }

    /// The club he plays for on a day, on loan or not.
    pub fn club_on(&self, person: PersonId, on: Date) -> Option<ClubId> {
        let c = (self.loan_of(person, on)).or_else(|| self.owner_contract(person, on))?;
        Some(self.club_of(c))
    }

    /// The contract he has signed for later.
    pub fn next_contract(&self, person: PersonId, on: Date) -> Option<ContractId> {
        self.contracts_of_person(person)
            .iter()
            .copied()
            .find(|c| self.contracts[c.index()].start > on)
    }

    pub fn club_of(&self, contract: ContractId) -> ClubId {
        self.teams[self.contracts[contract.index()].team.index()].club()
    }

    pub fn senior_team(&self, club: ClubId) -> TeamId {
        self.team_of_kind(club, TeamKind::Senior)
    }

    pub fn team_of_kind(&self, club: ClubId, kind: TeamKind) -> TeamId {
        *(self.teams_of_club(club).iter())
            .find(|t| self.teams[t.index()].kind == kind)
            .expect("a club has a team of each kind")
    }

    pub fn accounts_of(&self, club: ClubId) -> &[AccountId] {
        &self.index.accounts_by_club[club.index()]
    }

    /// The account of the season in progress.
    pub fn account(&self, club: ClubId) -> &Account {
        let current = self
            .accounts_of(club)
            .last()
            .expect("a club has an account");
        &self.accounts[current.index()]
    }

    pub fn account_mut(&mut self, club: ClubId) -> &mut Account {
        let current = *self
            .accounts_of(club)
            .last()
            .expect("a club has an account");
        &mut self.accounts[current.index()]
    }

    /// Money received (positive) or paid (negative).
    pub fn book(&mut self, club: ClubId, line: Line, amount: i64) {
        self.account_mut(club).lines[line as usize] += amount;
    }

    pub fn add_account(&mut self, a: Account) -> AccountId {
        let id = AccountId::from_index(self.accounts.len());
        self.index.accounts_by_club[a.club.index()].push(id);
        self.accounts.push(a);
        id
    }

    /// Payments stay sorted by day.
    pub fn add_payment(&mut self, p: Payment) {
        let at = self.payments.partition_point(|other| *other <= p);
        self.payments.insert(at, p);
    }

    /// Divisions of a nation.
    pub fn tiers(&self, nation: NationId) -> usize {
        let all = self.competitions_of(nation).iter();
        all.map(|c| &self.competitions[c.index()])
            .filter(|c| c.kind == CompetitionKind::League)
            .map(|c| usize::from(c.tier))
            .max()
            .unwrap_or(0)
    }

    /// Level of a division (0 for the first), in tenths: what its clubs are built around, and what
    /// its money depends on. It never changes, whatever its clubs become.
    pub fn division_level(&self, nation: NationId, tier: usize) -> i32 {
        let strength = self.nations[nation.index()].strength;
        division_level(tier, self.tiers(nation)) + self.rules.balance.nation_level.tenths(strength)
    }

    /// Level of the division a league edition is played in, in tenths.
    pub fn league_level(&self, league: EditionId) -> i64 {
        let c = &self.competitions[self.editions[league.index()].competition.index()];
        let nation = c.nation.expect("a league belongs to a nation");
        i64::from(self.division_level(nation, usize::from(c.tier) - 1))
    }

    /// Clubs of a league better known than this one.
    fn rank_by_reputation(&self, league: EditionId, club: ClubId) -> usize {
        let fame = |c: ClubId| (self.clubs[c.index()].reputation, c);
        self.clubs_in(league)
            .filter(|&c| fame(c) > fame(club))
            .count()
    }

    /// Level a club of a league is built around, in tenths.
    pub fn club_level(&self, league: EditionId, club: ClubId) -> i32 {
        let rank = self.rank_by_reputation(league, club);
        self.league_level(league) as i32 + club_spread(rank, self.entries_of(league).len())
    }

    /// What a club can expect from a season in `league`, which it plays in.
    pub fn forecast_of(&self, league: EditionId, club: ClubId) -> Forecast {
        let c = &self.competitions[self.editions[league.index()].competition.index()];
        let nation = &self.nations[c.nation.expect("a league belongs to a nation").index()];
        let profile = &self.rules.profiles[usize::from(nation.profile)];
        let better = self.rank_by_reputation(league, club);
        let clubs = self.entries_of(league).len();
        // those of a second stage: the mean of its pools, since nobody knows who plays in which
        let then = (profile.stage_of(usize::from(c.tier) - 1)).map_or(0, |stage| {
            let matches = |p: &StagePool| p.seats.len() * (p.seats.len() - 1);
            let all: usize = stage.pools.iter().map(matches).sum();
            (2 * all + stage.clubs()) / (2 * stage.clubs())
        });
        let stadium = self.clubs[club.index()].stadium;
        forecast(
            &self.rules.finance,
            self.league_level(league),
            (better, clubs),
            self.stadiums[stadium.index()].capacity,
            (clubs - 1 + then) as u32 * u32::from(profile.legs()) / 2,
        )
    }

    /// The clubs of a league, in the order of its entries.
    pub fn clubs_in(&self, league: EditionId) -> impl Iterator<Item = ClubId> + '_ {
        self.teams_in_edition(league)
            .map(|t| self.teams[t.index()].club())
    }

    /// Opens the accounts of a season: what each club expects, and the budgets of its board.
    pub fn open_accounts(&mut self, season: SeasonId) {
        let leagues: Vec<EditionId> = (self.editions_of_season(season).iter().copied())
            .filter(|e| {
                let c = self.editions[e.index()].competition;
                self.competitions[c.index()].kind == CompetitionKind::League
            })
            .collect();
        // what each club has to pay for past transfers less what it is to receive: in all, and by the
        // end of the season
        let end = self.seasons[season.index()].end;
        let mut owed = vec![[0; 2]; self.clubs.len()];
        for p in &self.payments {
            let amount = i64::from(p.amount);
            for (club, amount) in [(p.payer, amount), (p.payee, -amount)] {
                let [all, soon] = &mut owed[club.index()];
                *all += amount;
                *soon += if p.due <= end { amount } else { 0 };
            }
        }
        for league in leagues {
            let level = self.league_level(league);
            for club in self.clubs_in(league).collect::<Vec<_>>() {
                let rules = &self.rules.finance;
                let mut f = self.forecast_of(league, club);
                f.commercial = f.commercial.max(self.followed(club, season));
                let parachute = self.parachute(club, season);
                let expected = f.total() + parachute;
                let running = share(expected, rules.running.at(level));
                let opening = match self.accounts_of(club).last().copied() {
                    None => share(expected, rules.opening_cash),
                    Some(past) => {
                        // the plans of a season that is over no longer matter
                        let past = &mut self.accounts[past.index()];
                        (past.commercial, past.broadcasting, past.running) = (0, 0, 0);
                        (past.wage_budget, past.transfer_budget) = (0, 0);
                        past.cash()
                    }
                };
                // the budgets it was charged to are over: what it owes is no longer its own
                let [owed, soon] = owed[club.index()];
                let own = opening - owed;
                let spare = own - share(expected, rules.reserve);
                let usual = share(expected, rules.wages.at(level));
                // what it can lose this season, on wages for a half at most
                let planned = expected - usual - running;
                let most = planned - soon + self.loss_margin(club, expected);
                let extra = share(spare, rules.wage_spend).min(most / 2);
                let wages = (usual + extra).clamp(usual / 2, usual * 3 / 2);
                let mut lines = [0; Line::COUNT];
                lines[Line::Parachute as usize] = parachute;
                self.add_account(Account {
                    club,
                    season,
                    opening,
                    expected,
                    commercial: f.commercial,
                    broadcasting: f.broadcasting,
                    running,
                    wage_budget: wages * 1_000 / (1_000 + i64::from(rules.charges)) / 52,
                    transfer_budget: if own < 0 {
                        0
                    } else {
                        (planned + share(spare.max(0), rules.spend))
                            .min(most - extra)
                            .max(0)
                    },
                    lines,
                });
            }
            self.set_goals(league);
        }
    }

    /// The board of each club asks for the place its wages pay for.
    fn set_goals(&mut self, league: EditionId) {
        let mut clubs: Vec<ClubId> = self.clubs_in(league).collect();
        clubs.sort_by_key(|&c| (std::cmp::Reverse(self.account(c).wage_budget), c));
        for (i, club) in clubs.into_iter().enumerate() {
            self.seats[club.index()].goal = (i + 1).min(255) as u8;
        }
    }

    /// What the club may lose this season within the losses its nation allows, from the seasons
    /// before this one, and no more than an even part of them.
    fn loss_margin(&self, club: ClubId, expected: i64) -> i64 {
        let nation = self.nation_of_team(self.senior_team(club));
        let profile = self.nations[nation.index()].profile;
        let control = self.rules.profiles[usize::from(profile)].control();
        if control.loss_limit == 0 {
            return i64::MAX / 2;
        }
        let seasons = usize::from(control.seasons);
        let (lost, allowed) = self.losses(club, &control, seasons - 1, expected);
        let even = share(expected, control.loss_limit) / seasons as i64;
        (allowed - lost).min(even)
    }

    /// Losses of a club over its last `count` accounts, and those allowed over the seasons of the
    /// control: an even part of the limit for each, on its own revenue. The seasons without an
    /// account count for `other`.
    pub fn losses(&self, club: ClubId, control: &Control, count: usize, other: i64) -> (i64, i64) {
        let last = self.accounts_of(club).iter().rev().take(count);
        let last: Vec<&Account> = last.map(|a| &self.accounts[a.index()]).collect();
        let missing = i64::from(control.seasons) - last.len() as i64;
        let revenue = last.iter().map(|a| a.revenue()).sum::<i64>() + missing * other;
        (
            -last.iter().map(|a| a.result()).sum::<i64>(),
            share(revenue, control.loss_limit) / i64::from(control.seasons),
        )
    }

    /// The commercial income that follows a club from the season before: less of it when it went down.
    fn followed(&self, club: ClubId, season: SeasonId) -> i64 {
        let Some(past) = self.accounts_of(club).last() else {
            return 0;
        };
        let past = &self.accounts[past.index()];
        let rules = &self.rules.finance;
        let down = self.tier_in(club, past.season) < self.tier_in(club, season);
        let kept = if down {
            rules.loyalty_down
        } else {
            rules.loyalty
        };
        share(past.line(Line::Commercial), kept)
    }

    /// The division a club plays in, 1 for the first.
    pub fn tier_in(&self, club: ClubId, season: SeasonId) -> Option<usize> {
        let team = self.senior_team(club);
        self.editions_of_season(season).iter().find_map(|&e| {
            let c = &self.competitions[self.editions[e.index()].competition.index()];
            (c.kind == CompetitionKind::League && self.teams_in_edition(e).any(|t| t == team))
                .then_some(usize::from(c.tier))
        })
    }

    /// Broadcasting money a relegated club still gets in `season` from the division it left: for
    /// each of the last seasons it was one or more divisions higher.
    pub fn parachute(&self, club: ClubId, season: SeasonId) -> i64 {
        let nation = self.season_nation(season);
        let tier_in = |season| self.tier_in(club, season);
        let seasons = self.seasons_of(nation);
        let at = seasons
            .iter()
            .position(|&s| s == season)
            .expect("its season");
        let Some(now) = tier_in(season) else { return 0 };
        let rules = &self.rules.finance;
        // the last season it was higher, unless it is too long ago
        (rules.parachute.iter().zip(seasons[..at].iter().rev()))
            .find_map(|(&part, &past)| {
                let left = tier_in(past).filter(|&t| t < now)?;
                let level = i64::from(self.division_level(nation, left - 1));
                let equal = share(
                    share(rules.revenue.at(level), rules.broadcast.at(level)),
                    rules.broadcast_split[0],
                );
                Some(share(equal, part))
            })
            .unwrap_or(0)
    }

    /// Contracts, clauses, accounts, payments and sanctions. Reads no index: it runs before they
    /// exist.
    pub(crate) fn validate_economy(&self) -> Result<(), IntegrityError> {
        let club = |c: ClubId| c.index() < self.clubs.len();
        let season = |s: SeasonId| s.index() < self.seasons.len();
        // one owner at a time, and loans within the contract of the owner
        let mut rows: Vec<(PersonId, Date, Date, usize)> = (self.contracts.iter().enumerate())
            .map(|(i, c)| (c.person, c.start, c.end, i))
            .collect();
        rows.sort_unstable();
        for of_person in rows.chunk_by(|a, b| a.0 == b.0) {
            let kind = |row: &(PersonId, Date, Date, usize)| self.contracts[row.3].kind;
            for wanted in [ContractKind::Permanent, ContractKind::Loan] {
                let mut last: Option<Date> = None;
                for row in of_person.iter().filter(|r| kind(r) == wanted) {
                    ensure(
                        last.is_none_or(|end| end < row.1),
                        "contracts",
                        row.3,
                        "deux contrats en même temps",
                    )?;
                    last = Some(row.2);
                }
            }
            for loan in of_person.iter().filter(|r| kind(r) == ContractKind::Loan) {
                let owned = of_person
                    .iter()
                    .any(|o| kind(o) == ContractKind::Permanent && o.1 <= loan.1 && loan.2 <= o.2);
                ensure(owned, "contracts", loan.3, "prêt sans contrat d'origine")?;
            }
        }
        for (i, c) in self.clauses.iter().enumerate() {
            ensure(
                c.contract.index() < self.contracts.len(),
                "clauses",
                i,
                "contrat inconnu",
            )?;
            ensure(
                i == 0 || self.clauses[i - 1].contract <= c.contract,
                "clauses",
                i,
                "clauses en désordre",
            )?;
            if let ClauseKind::SellOn { share, to } = c.kind {
                ensure(club(to) && share <= 1_000, "clauses", i, "part impossible")?;
            }
        }
        for (i, p) in self.payments.iter().enumerate() {
            ensure(
                club(p.payer) && club(p.payee),
                "payments",
                i,
                "club inconnu",
            )?;
            ensure(
                p.due >= self.meta.today && (i == 0 || self.payments[i - 1] <= *p),
                "payments",
                i,
                "échéance passée ou en désordre",
            )?;
        }
        let mut last: Vec<Option<&Account>> = vec![None; self.clubs.len()];
        for (i, a) in self.accounts.iter().enumerate() {
            ensure(
                club(a.club) && season(a.season),
                "accounts",
                i,
                "club ou saison inconnus",
            )?;
            let before = last[a.club.index()].replace(a);
            ensure(
                before.is_none_or(|b| b.cash() == a.opening && b.season < a.season),
                "accounts",
                i,
                "la trésorerie ne suit pas celle de la saison précédente",
            )?;
        }
        for e in &self.entries {
            let competition = self.editions[e.edition.index()].competition;
            if self.competitions[competition.index()].kind != CompetitionKind::League {
                continue;
            }
            let club = self.teams[e.team.index()].club().index();
            ensure(last[club].is_some(), "accounts", club, "club sans compte")?;
        }
        for (i, s) in self.sanctions.iter().enumerate() {
            ensure(
                club(s.club) && season(s.season),
                "sanctions",
                i,
                "club ou saison inconnus",
            )?;
        }
        for (i, t) in self.talks.iter().enumerate() {
            ensure(
                club(t.club) && t.person.index() < self.persons.len(),
                "talks",
                i,
                "club ou joueur inconnus",
            )?;
        }
        Ok(())
    }
}

/// Level of a division in a nation of reference strength, in tenths.
pub(crate) fn division_level(tier: usize, tiers: usize) -> i32 {
    // in tenths, so that a deep pyramid still drops at every division
    140 - (tier * 80 / tiers) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::test_rules;
    use crate::{GenParams, WorldSize, from_bytes, generate, to_bytes};

    fn demo() -> World {
        generate(&GenParams::preset(WorldSize::Demo), &test_rules(), 7)
    }

    /// A player of the first club, lent to the second for a year.
    fn lend(w: &mut World) -> (PersonId, ContractId) {
        let day = w.meta.today;
        let owner = (w.contracts.iter())
            .position(|c| {
                c.team == w.senior_team(ClubId(0))
                    && c.end > day.add_days(400)
                    && w.persons[c.person.index()].is_player()
            })
            .expect("a long contract");
        let person = w.contracts[owner].person;
        let loan = w.add_contract(Contract {
            person,
            team: w.senior_team(ClubId(1)),
            start: day.add_days(1),
            end: day.add_days(300),
            weekly_wage: 10,
            kind: ContractKind::Loan,
            fee: 0,
        });
        (person, loan)
    }

    #[test]
    fn a_player_who_never_played_leaves_only_his_name() {
        let mut w = demo();
        let players = |w: &World, signed: bool| {
            (0..w.persons.len())
                .map(PersonId::from_index)
                .find(|&p| {
                    let none = w.contracts_of_person(p).is_empty();
                    w.persons[p.index()].is_player() && none != signed
                })
                .unwrap()
        };
        let (signed, unknown) = (players(&w, true), players(&w, false));
        let before = [signed, unknown].map(|p| w.persons[p.index()].clone());
        w.retire(signed);
        w.retire(unknown);
        let body = |p: &Person| (p.height_cm, p.weight_kg, p.positions, p.reputation);
        assert_eq!(body(&w.persons[signed.index()]), body(&before[0]));
        let left = &w.persons[unknown.index()];
        assert_eq!(body(left), (0, 0, [0; ofm_rules::Position::COUNT], 0));
        assert_eq!(left.foot, Foot::Right);
        let name = |p: &Person| (p.first_name, p.last_name, p.birth, p.nation);
        assert_eq!(name(left), name(&before[1]));
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn a_player_on_loan_plays_for_the_borrower_and_belongs_to_his_club() {
        let mut w = demo();
        let day = w.meta.today;
        let (person, loan) = lend(&mut w);
        let plays_for = |club: u32, on: Date| {
            let team = w.senior_team(ClubId(club));
            w.squad_at(team, on).any(|p| p == person)
        };
        assert!(plays_for(0, day) && !plays_for(1, day));
        for on in [day.add_days(1), day.add_days(300)] {
            assert!(!plays_for(0, on) && plays_for(1, on));
            let owner = w.owner_contract(person, on).unwrap();
            assert_eq!(
                (w.club_of(owner), w.loan_of(person, on)),
                (ClubId(0), Some(loan))
            );
        }
        assert!(plays_for(0, day.add_days(301)) && !plays_for(1, day.add_days(301)));
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn impossible_contracts_are_refused() {
        let mut w = demo();
        let (_, loan) = lend(&mut w);
        let mut alone = w.clone();
        alone.contracts[loan.index()].end = w.meta.today.add_days(9_999);
        assert_eq!(
            alone.validate().unwrap_err().problem,
            "prêt sans contrat d'origine"
        );
        w.contracts[loan.index()].kind = ContractKind::Permanent;
        assert_eq!(
            w.validate().unwrap_err().problem,
            "deux contrats en même temps"
        );
    }

    #[test]
    fn cash_is_what_the_lines_add_up_to_from_one_season_to_the_next() {
        let mut w = demo();
        let club = ClubId(3);
        let before = w.account(club).cash();
        w.book(club, Line::Sales, 5_000);
        w.book(club, Line::Wages, -1_200);
        assert_eq!(w.account(club).cash(), before + 3_800);
        assert_eq!(
            w.account(club).revenue(),
            0,
            "une vente n'est pas un revenu courant"
        );
        let (season, next) = (w.account(club).season, w.seasons[1].clone());
        let next = w.add_season(next);
        w.add_account(Account {
            opening: before + 3_800,
            season: next,
            lines: [0; Line::COUNT],
            ..w.account(club).clone()
        });
        assert_eq!(w.accounts_of(club).len(), 2);
        assert_eq!(w.validate(), Ok(()));
        let first = w
            .accounts
            .iter()
            .position(|a| (a.club, a.season) == (club, season));
        w.accounts[first.unwrap()].lines[0] += 1;
        assert_eq!(w.validate().unwrap_err().table, "accounts");
        let mut w = demo();
        w.accounts.retain(|a| a.club != club);
        assert_eq!(w.validate().unwrap_err().table, "accounts", "sans compte");
    }

    #[test]
    fn the_tables_of_the_market_are_saved() {
        let mut w = demo();
        let (day, season) = (w.meta.today, w.account(ClubId(0)).season);
        let (person, loan) = lend(&mut w);
        w.add_clause(loan, ClauseKind::Option(500_000));
        w.add_clause(
            loan,
            ClauseKind::SellOn {
                share: 150,
                to: ClubId(2),
            },
        );
        for (days, amount) in [(700, 3), (365, 2), (365, 1)] {
            let due = day.add_days(days);
            w.add_payment(Payment {
                due,
                payer: ClubId(1),
                payee: ClubId(0),
                amount,
                line: Line::Sales,
            });
        }
        w.sanctions.push(Sanction {
            club: ClubId(4),
            season,
            on: day,
            penalty: Penalty::Points(6),
            breach: Breach::Losses {
                lost: 9_000_000,
                allowed: 4_000_000,
            },
        });
        w.talks.push(Talk {
            on: day,
            club: ClubId(5),
            person,
            end: TalkEnd::Declined(Marks {
                wage: -20,
                playing_time: 5,
                level: -3,
                home: 0,
                mood: 0,
            }),
        });
        assert_eq!(
            w.payments.iter().map(|p| p.amount).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(w.clauses_of(loan).len(), 2);
        assert!(w.clauses_of(ContractId(0)).is_empty());
        let loaded = from_bytes(&to_bytes(&w)).unwrap();
        assert!(loaded == w);
    }

    #[test]
    fn a_division_shares_its_money_and_a_bigger_club_gets_more() {
        let rules = test_rules().finance;
        let clubs = 20;
        let all: Vec<Forecast> = (0..clubs)
            .map(|p| forecast(&rules, 160, (p, clubs), 1_000_000, 19))
            .collect();
        let total: i64 = all.iter().map(Forecast::total).sum();
        let expected = rules.revenue.at(160) * clubs as i64;
        assert!(
            (total - expected).abs() < expected / 200,
            "{total} pour {expected}"
        );
        assert!(all.windows(2).all(|f| f[0].total() > f[1].total()));
        let small = forecast(&rules, 160, (0, clubs), 5_000, 19);
        assert_eq!(small.crowd, 5_000, "le stade borne l'affluence");
        assert!(small.tickets < all[0].tickets);
        assert!(
            forecast(&rules, 160, (0, 1), 9_000, 0).total() > 0,
            "un club seul"
        );
    }

    #[test]
    fn clubs_start_within_their_means_and_the_best_divisions_earn_most() {
        let w = generate(&GenParams::preset(WorldSize::Full), &test_rules(), 42);
        let mut bills = vec![0; w.clubs.len()];
        for (i, c) in w.contracts.iter().enumerate() {
            bills[w.club_of(ContractId::from_index(i)).index()] += i64::from(c.weekly_wage);
        }
        for (i, bill) in bills.iter().enumerate() {
            let a = w.account(ClubId::from_index(i));
            assert!(a.opening > 0 && a.transfer_budget >= 0);
            // under a few hundred a week, the least wage weighs too much
            if a.wage_budget > 20_000 {
                let used = bill * 100 / a.wage_budget;
                assert!(
                    (90..=97).contains(&used),
                    "club {i} : {used} % du budget salarial"
                );
            }
        }
        let mean = |nation: NationId, tier: u8| {
            let season = *w.seasons_of(nation).last().unwrap();
            let league = w.editions_of_season(season).iter().find(|e| {
                let c = &w.competitions[w.editions[e.index()].competition.index()];
                (c.kind, c.tier) == (CompetitionKind::League, tier)
            });
            let league = *league.unwrap();
            let all = w.clubs_in(league).map(|c| w.forecast_of(league, c).total());
            all.sum::<i64>() / w.entries_of(league).len() as i64
        };
        let mut nations: Vec<NationId> = (0..w.nations.len()).map(NationId::from_index).collect();
        nations.sort_by_key(|n| w.nations[n.index()].strength);
        let top: Vec<i64> = nations.iter().map(|&n| mean(n, 1) / 1_000_000).collect();
        eprintln!("revenu moyen en première division, en millions : {top:?}");
        assert!(
            (250..=420).contains(&top[0]) && (90..=200).contains(&top[4]),
            "{top:?}"
        );
        assert!(top.windows(2).all(|p| p[0] >= p[1]) && top[39] <= 5);
        for &n in &nations {
            let tiers = w.tiers(n) as u8;
            assert!((1..tiers).all(|t| mean(n, t) > mean(n, t + 1)));
        }
    }

    #[test]
    fn going_up_never_ruins_a_club() {
        let w = generate(&GenParams::preset(WorldSize::Full), &test_rules(), 7);
        let rules = &w.rules.finance;
        for nation in (0..w.nations.len()).map(NationId::from_index) {
            for tier in 1..w.tiers(nation) {
                let at = |tier, place| {
                    let level = i64::from(w.division_level(nation, tier));
                    forecast(rules, level, (place, 18), 20_000, 17)
                };
                // the best known of its division becomes the least known of the next one
                let (first, last) = (at(tier, 0), at(tier - 1, 17));
                let followed = share(first.commercial, rules.loyalty).max(last.commercial);
                let (before, after) = (first.total(), last.total() - last.commercial + followed);
                assert!(
                    after * 100 >= before * 85,
                    "nation {nation:?}, division {tier} : {before} puis {after}"
                );
            }
        }
    }
}
