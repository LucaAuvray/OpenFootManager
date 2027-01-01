//! The money of the clubs: tickets after a home match, wages and bills on the last day of the
//! month, prizes and the owner's help when a season closes.

use ofm_core::Date;
use ofm_world::{
    ClubId, CompetitionKind, ContractKind, EditionId, FixtureId, Line, NEUTRAL, Reason, SeasonId,
    World, share,
};

use crate::matchday::is_neutral;
use crate::plan::{editions, leagues, tier_of};

pub(crate) fn month_end(day: Date) -> Date {
    let (year, month, _) = day.ymd();
    let next = match month {
        12 => Date::from_ymd(year + 1, 1, 1),
        _ => Date::from_ymd(year, month + 1, 1),
    };
    next.expect("the first of a month").add_days(-1)
}

/// The part of a yearly amount due on the `month`-th payday of a season, from 1: twelve of them
/// add up to `total`. Nothing before the season starts nor after twelve months.
fn monthly(total: i64, month: i32) -> i64 {
    if !(1..=12).contains(&month) {
        return 0;
    }
    let paid = |months: i32| total * i64::from(months) / 12;
    paid(month) - paid(month - 1)
}

/// What each club pays in wages from `first` to `last`, to the day. Of a player on loan, the club
/// that owns him pays what the borrower does not.
fn wages(w: &World, first: Date, last: Date) -> Vec<i64> {
    let mut bills = vec![0; w.clubs.len()];
    // shortcut: reads every contract ever signed, once a month; keep an index of those that run
    // when it shows in the length of a day
    for c in &w.contracts {
        let (from, to) = (c.start.max(first), c.end.min(last));
        if from > to {
            continue;
        }
        let days = i64::from(to.days() - from.days() + 1);
        let cost = i64::from(c.weekly_wage) * days / 7;
        bills[w.teams[c.team.index()].club().index()] += cost;
        if c.kind == ContractKind::Loan {
            let owner = w
                .owner_contract(c.person, from)
                .expect("a loan has an owner");
            bills[w.club_of(owner).index()] -= cost;
        }
    }
    bills
}

/// Today is the last day of a month: wages and their charges, a twelfth of what the season
/// settled, the interest of an overdraft, then the fees due.
pub(crate) fn payday(w: &mut World) {
    let today = w.meta.today;
    let (year, month, day) = today.ymd();
    let bills = wages(w, today.add_days(1 - i32::from(day)), today);
    let rules = w.rules.finance.clone();
    let [stadium, academy] = rules.running_split;
    for (i, bill) in bills.into_iter().enumerate() {
        let club = ClubId::from_index(i);
        let a = w.account(club);
        let (y, m, _) = w.seasons[a.season.index()].start.ymd();
        let nth = (year - y) * 12 + i32::from(month) - i32::from(m) + 1;
        let running = monthly(a.running, nth);
        let (stadium, academy) = (share(running, stadium), share(running, academy));
        let lines = [
            (Line::Commercial, monthly(a.commercial, nth)),
            (Line::Broadcasting, monthly(a.broadcasting, nth)),
            (Line::Wages, -bill),
            (Line::Charges, -share(bill, rules.charges)),
            (Line::Stadium, -stadium),
            (Line::Academy, -academy),
            (Line::Running, -(running - stadium - academy)),
            (Line::Interest, share(a.cash().min(0), rules.interest) / 12),
        ];
        for (line, amount) in lines {
            w.book(club, line, amount);
        }
    }
    let due = w.payments.partition_point(|p| p.due <= today);
    for p in w.payments.drain(..due).collect::<Vec<_>>() {
        w.book(p.payer, Line::Purchases, -i64::from(p.amount));
        w.book(p.payee, p.line, i64::from(p.amount));
    }
}

/// Spectators a match draws: more for a club better known than those of the home league.
fn attendance(w: &World, fixture: FixtureId, league: EditionId) -> (i64, i64) {
    let f = &w.fixtures[fixture.index()];
    let home = w.teams[f.home.index()].club();
    let fame = |c: ClubId| i64::from(w.clubs[c.index()].reputation);
    let clubs = w.entries_of(league).len() as i64;
    let mean = w.clubs_in(league).map(fame).sum::<i64>() / clubs;
    let appeal = 1_000 + (fame(w.teams[f.away.index()].club()) - mean) / 5;
    let forecast = w.forecast_of(league, home);
    let stadium = &w.stadiums[f.venue.index()];
    let crowd = share(forecast.crowd, appeal.clamp(600, 1_400));
    let mood = i64::from(w.seat(home).fans) - i64::from(NEUTRAL);
    let crowd = share(
        crowd,
        1_000 + mood * i64::from(w.rules.life.fans.crowd) / 50,
    );
    (crowd.min(i64::from(stadium.capacity)), forecast.price)
}

/// Tickets of a match just played, for the home club; on neutral ground, for the organiser.
pub(crate) fn gate(w: &mut World, fixture: FixtureId) {
    let f = &w.fixtures[fixture.index()];
    let (home, on) = (f.home, f.date);
    if is_neutral(w, fixture) {
        return;
    }
    let league = w.league_at(home, on).expect("a club plays in a league");
    let (crowd, price) = attendance(w, fixture, league);
    w.book(
        w.teams[home.index()].club(),
        Line::Tickets,
        crowd * price / 100,
    );
}

/// Money of a season that is over: broadcasting by final rank, the cup, then the owner's help
/// or, for a club too rich to need it all, what he takes back.
pub(crate) fn close(w: &mut World, season: SeasonId) {
    let mut paid = Vec::new();
    let rules = &w.rules.finance;
    let leagues = leagues(w, season);
    for &league in &leagues {
        let level = w.league_level(league);
        let clubs = w.entries_of(league).len() as i64;
        let broadcast = share(rules.revenue.at(level), rules.broadcast.at(level));
        let pool = share(broadcast, rules.broadcast_split[1]) * clubs;
        let shares = clubs * (clubs + 1) / 2;
        for o in w.outcomes_of(league) {
            let o = &w.outcomes[o.index()];
            let weight = clubs + 1 - i64::from(o.position);
            paid.push((o.team, Line::Broadcasting, pool * weight / shares));
        }
    }
    let profile = w.nations[w.season_nation(season).index()].profile;
    let league_cup = &w.rules.profiles[usize::from(profile)].league_cup;
    // the cup of a division is worth what the division is
    let apart = league_cup.as_ref().and_then(|cup| cup.division);
    let apart = apart.and_then(|d| {
        leagues
            .iter()
            .find(|l| tier_of(w, **l) + 1 == usize::from(d))
    });
    let mean = |league: EditionId| rules.revenue.at(w.league_level(league));
    for cup in editions(w, season, CompetitionKind::Cup) {
        let top = match w.competitions[w.editions[cup.index()].competition.index()].tier {
            0 => share(mean(leagues[0]), rules.cup),
            _ => share(mean(*apart.unwrap_or(&leagues[0])), rules.league_cup),
        };
        let outcomes = w.outcomes_of(cup).iter().map(|o| &w.outcomes[o.index()]);
        let round = |r: &Reason| match r {
            Reason::Eliminated { round, .. } => *round,
            _ => 0,
        };
        let last = outcomes
            .clone()
            .map(|o| round(&o.reason))
            .max()
            .unwrap_or(0);
        for o in outcomes {
            let before = match o.reason {
                Reason::Eliminated { round, .. } => last - round + 1,
                _ => 0,
            };
            paid.push((o.team, Line::Prizes, top >> before));
        }
    }
    let (owner, cash_cap) = (rules.owner, rules.cash_cap);
    for (team, line, amount) in paid {
        w.book(w.teams[team.index()].club(), line, amount);
    }
    for league in leagues {
        for club in w.clubs_in(league).collect::<Vec<_>>() {
            let a = w.account(club);
            let (cash, revenue) = (a.cash(), a.revenue().max(0));
            let help = (-cash).clamp(0, share(revenue, owner));
            let taken = (cash - share(revenue, cash_cap)).max(0) / 2;
            w.book(club, Line::Owner, help - taken);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{demo, leagues_of, rules};
    use crate::{Simulation, new_game};
    use ofm_world::{Account, Contract, GenParams, NationId, Payment, WorldSize};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn months_end_and_twelve_parts_make_the_whole() {
        assert_eq!(month_end(d(2028, 2, 3)), d(2028, 2, 29));
        assert_eq!(month_end(d(2026, 12, 31)), d(2026, 12, 31));
        for total in [0, 7, 1_000_003, -50] {
            assert_eq!((-3..20).map(|m| monthly(total, m)).sum::<i64>(), total);
        }
    }

    #[test]
    fn wages_are_paid_to_the_day_and_a_loan_is_shared() {
        let mut w = demo();
        for c in &mut w.contracts {
            c.weekly_wage = 0;
        }
        let owner = (w.contracts.iter())
            .position(|c| c.team == w.senior_team(ClubId(0)) && c.end > d(2027, 8, 1))
            .unwrap();
        let person = w.contracts[owner].person;
        w.contracts[owner].weekly_wage = 700;
        w.contracts[owner].start = d(2026, 7, 11);
        let team = w.senior_team(ClubId(1));
        w.add_contract(Contract {
            person,
            team,
            start: d(2026, 7, 22),
            end: d(2027, 6, 30),
            weekly_wage: 210,
            kind: ContractKind::Loan,
            fee: 0,
        });
        // 21 days owned, 10 of them on loan
        let july = wages(&w, d(2026, 7, 1), d(2026, 7, 31));
        assert_eq!((july[0], july[1]), (2_100 - 300, 300));
        assert!(july[2..].iter().all(|b| *b == 0));
        let august = wages(&w, d(2026, 8, 1), d(2026, 8, 31));
        assert_eq!(august[0] + august[1], 3_100);
    }

    #[test]
    fn fees_due_change_hands_on_payday() {
        let mut w = demo();
        w.meta.today = d(2026, 7, 31);
        for (due, amount) in [(d(2026, 7, 31), 900), (d(2027, 7, 31), 800)] {
            w.add_payment(Payment {
                due,
                payer: ClubId(3),
                payee: ClubId(5),
                amount,
                line: Line::Sales,
            });
        }
        payday(&mut w);
        assert_eq!(w.account(ClubId(3)).line(Line::Purchases), -900);
        assert_eq!(w.account(ClubId(5)).line(Line::Sales), 900);
        assert_eq!(w.payments.len(), 1);
    }

    #[test]
    fn an_overdraft_costs_interest() {
        let mut w = demo();
        w.meta.today = d(2026, 7, 31);
        w.account_mut(ClubId(2)).opening = -1_200_000;
        payday(&mut w);
        let rate = i64::from(w.rules.finance.interest);
        assert_eq!(w.account(ClubId(2)).line(Line::Interest), -100 * rate);
        assert_eq!(w.account(ClubId(1)).line(Line::Interest), 0);
    }

    #[test]
    fn a_season_pays_what_was_expected() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let season = *sim.world().seasons_of(NationId(0)).last().unwrap();
        sim.advance_until(sim.world().seasons[season.index()].end);
        // the plans are dropped when the season closes
        let plans = sim.world().accounts.clone();
        let plan = |a: &Account| &plans[a.club.index()];
        sim.advance_seasons(1);
        let w = sim.world();
        assert_eq!(w.validate(), Ok(()));
        for league in leagues_of(w, season) {
            let accounts: Vec<&Account> = (w.clubs_in(league))
                .map(|c| &w.accounts[w.accounts_of(c)[0].index()])
                .collect();
            let sum = |f: &dyn Fn(&Account) -> i64| accounts.iter().map(|a| f(a)).sum::<i64>();
            let level = w.league_level(league);
            let f = &w.rules.finance;
            let broadcast =
                share(f.revenue.at(level), f.broadcast.at(level)) * accounts.len() as i64;
            let paid = sum(&|a| a.line(Line::Broadcasting));
            assert!((paid - broadcast).abs() < 200, "{paid} pour {broadcast}");
            assert_eq!(
                sum(&|a| a.line(Line::Commercial)),
                sum(&|a| plan(a).commercial)
            );
            let expected = sum(&|a| a.expected);
            let revenue = sum(&|a| a.revenue());
            let share = revenue * 100 / expected;
            assert!((95..=115).contains(&share), "recettes : {share} % du prévu");
            for a in &accounts {
                let costs = a.line(Line::Stadium) + a.line(Line::Academy) + a.line(Line::Running);
                assert!((costs + plan(a).running).abs() <= 2);
                assert_eq!((a.club, a.running), (plan(a).club, 0));
                assert!(a.line(Line::Wages) < 0 && a.line(Line::Tickets) > 0);
            }
        }
        // the first of the league earns more from its rank than the last
        let first = leagues_of(w, season)[0];
        let mut by_rank: Vec<_> = (w.outcomes_of(first).iter())
            .map(|o| &w.outcomes[o.index()])
            .collect();
        by_rank.sort_by_key(|o| o.position);
        let merit = |i: usize| {
            let club = w.teams[by_rank[i].team.index()].club();
            let a = &w.accounts[w.accounts_of(club)[0].index()];
            a.line(Line::Broadcasting) - plan(a).broadcasting
        };
        assert!(merit(0) > 5 * merit(by_rank.len() - 1) && merit(by_rank.len() - 1) > 0);
        // each account opens with the cash of the one before, and the live agenda is the rebuilt one
        assert!((0..w.clubs.len()).all(|c| w.accounts_of(ClubId::from_index(c)).len() == 2));
        assert_eq!(Simulation::new(w.clone()).agenda, sim.agenda);
    }

    #[test]
    fn the_owner_covers_a_debt_up_to_a_limit_and_takes_back_what_is_too_much() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let season = *sim.world().seasons_of(NationId(0)).last().unwrap();
        let end = sim.world().seasons[season.index()].end;
        sim.advance_until(end);
        for (club, debt) in [(0, 100_000), (1, 900_000_000), (2, -900_000_000)] {
            let a = sim.world.account_mut(ClubId(club));
            a.opening -= a.cash() + debt;
        }
        sim.advance_day();
        let account = |c| &sim.world.accounts[sim.world.accounts_of(ClubId(c))[0].index()];
        assert!(account(0).line(Line::Owner) >= 0 && account(0).cash() >= 0);
        let limit = share(account(1).revenue(), sim.world.rules.finance.owner);
        assert_eq!(account(1).line(Line::Owner), limit);
        assert!(account(1).cash() < 0);
        assert_eq!(sim.world.account(ClubId(1)).transfer_budget, 0);
        let kept = share(account(2).revenue(), sim.world.rules.finance.cash_cap);
        let taken = -account(2).line(Line::Owner);
        assert!(taken > 400_000_000);
        assert!((account(2).cash() - kept - taken).abs() <= 1);
    }

    #[test]
    fn sponsors_follow_a_club_up_and_fewer_of_them_down() {
        let mut rules = rules();
        // more than any division pays, so that the rule alone settles their income
        (rules.finance.loyalty, rules.finance.loyalty_down) = (20_000, 10_000);
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules, 7).unwrap();
        sim.advance_seasons(1);
        let w = sim.world();
        let [.., old, new] = w.seasons_of(NationId(0)) else {
            panic!("two seasons");
        };
        let (mut up, mut down) = (0, 0);
        for club in (0..w.clubs.len()).map(ClubId::from_index) {
            let [.., past, now] = w.accounts_of(club) else {
                panic!("two accounts");
            };
            let paid = w.accounts[past.index()].line(Line::Commercial);
            let now = w.accounts[now.index()].commercial;
            let (before, after) = (w.tier_in(club, *old), w.tier_in(club, *new));
            if after < before {
                assert_eq!(now, share(paid, 20_000), "{club:?} : {paid} puis {now}");
                up += 1;
            } else if after > before {
                assert_eq!(now, share(paid, 10_000), "{club:?} : {paid} puis {now}");
                down += 1;
            }
        }
        assert!(up > 0 && down > 0);
    }
}
