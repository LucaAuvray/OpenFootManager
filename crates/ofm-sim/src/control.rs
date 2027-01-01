//! Financial control. When a season closes, the clubs that lost too much, and those of the
//! continental competitions whose squad costs too much, are punished: a warning, then a fine,
//! then no new player for a window, then points withdrawn.

use std::collections::BTreeSet;
use std::mem::discriminant;

use ofm_rules::Control;
use ofm_world::{Breach, ClubId, Line, Penalty, Sanction, SeasonId, TeamId, World, share};

use crate::continental::entered;
use crate::market::{first_window_end, profile};
use crate::plan::leagues;

/// Judges the clubs of a nation on the season just closed. The penalties are served in `next`,
/// open but without accounts yet: a fine still counts in the season judged.
pub(crate) fn review(w: &mut World, season: SeasonId, next: SeasonId) {
    let nation = w.season_nation(season);
    let national = profile(w, nation).control();
    let continental = (w.rules.continental.as_ref()).map(|c| c.control);
    let abroad: BTreeSet<TeamId> = entered(w, w.seasons[season.index()].start.ymd().0);
    let mut judged: Vec<(ClubId, Breach, Control)> = Vec::new();
    for league in leagues(w, season) {
        for club in w.clubs_in(league) {
            judged.extend(losses(w, club, &national).map(|b| (club, b, national)));
            let Some(control) = continental.filter(|_| abroad.contains(&w.senior_team(club)))
            else {
                continue;
            };
            judged.extend(squad_cost(w, club, &control).map(|b| (club, b, control)));
        }
    }
    for (club, breach, control) in judged {
        let penalty = penalty(w, club, &breach, &control, next);
        if let Penalty::Fine(amount) = penalty {
            w.book(club, Line::Fines, -i64::from(amount));
        }
        w.sanctions.push(Sanction {
            club,
            season: next,
            on: w.meta.today,
            penalty,
            breach,
        });
    }
}

/// Losses over the last seasons, the owner's money left out, when they pass those allowed.
fn losses(w: &World, club: ClubId, control: &Control) -> Option<Breach> {
    let revenue = w.account(club).revenue();
    let (lost, allowed) = w.losses(club, control, control.seasons.into(), revenue);
    (control.loss_limit > 0 && lost > allowed).then_some(Breach::Losses { lost, allowed })
}

/// Wages, agents and money lost on transfers, as a share of the revenue and of the money made on
/// transfers, when it passes the limit.
// shortcut: fees count when they are paid, not spread over the contracts; to change if the
// accounts ever show the value of the squad
fn squad_cost(w: &World, club: ClubId, control: &Control) -> Option<Breach> {
    let a = w.account(club);
    let traded = a.line(Line::Sales) + a.line(Line::Purchases);
    let wages = [Line::Wages, Line::Charges, Line::Agents];
    let paid: i64 = wages.iter().map(|&l| a.line(l)).sum();
    let cost = -(paid + traded.min(0));
    let part = cost * 1_000 / (a.revenue() + traded.max(0)).max(1);
    let share = u32::try_from(part.max(0)).unwrap_or(u32::MAX);
    let allowed = control.squad_cost;
    (allowed > 0 && share > u32::from(allowed)).then_some(Breach::SquadCost { share, allowed })
}

/// One step harder than the last time, within the seasons the control remembers.
fn penalty(w: &World, club: ClubId, breach: &Breach, control: &Control, next: SeasonId) -> Penalty {
    let nation = w.season_nation(next);
    let seasons = w.seasons_of(nation);
    let first = seasons[seasons
        .len()
        .saturating_sub(1 + usize::from(control.memory))];
    let before = (w.sanctions.iter())
        .filter(|s| s.club == club && s.season >= first)
        .filter(|s| discriminant(&s.breach) == discriminant(breach))
        .count();
    let excess = match *breach {
        Breach::Losses { lost, allowed } => lost - allowed,
        Breach::Ruled => 0,
        Breach::SquadCost {
            share: part,
            allowed,
        } => share(
            w.account(club).revenue(),
            i64::from(part) - i64::from(allowed),
        ),
    };
    let fine = share(excess, control.fine).clamp(1, u32::MAX.into()) as u32;
    match before {
        0 => Penalty::Warning,
        1 => Penalty::Fine(fine),
        2 => Penalty::Embargo(first_window_end(w, nation, w.meta.today)),
        _ if control.points > 0 => Penalty::Points(control.points),
        _ => Penalty::Embargo(first_window_end(w, nation, w.meta.today)),
    }
}

/// Points a club starts the season with in its league: none, or less.
pub(crate) fn withdrawn(w: &World, club: ClubId, season: SeasonId) -> i16 {
    (w.sanctions.iter())
        .filter(|s| s.club == club && s.season == season)
        .map(|s| match s.penalty {
            Penalty::Points(points) => i16::from(points),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::demo;
    use crate::{Simulation, league_ranking};
    use ofm_core::Date;
    use ofm_world::Payment;

    const POOR: ClubId = ClubId(3);
    const SOUND: ClubId = ClubId(4);

    /// Closes a season in which the club lost this share of its revenue, and opens the next one.
    fn season(sim: &mut Simulation, lost: i64) -> Option<Penalty> {
        let w = &mut sim.world;
        let nation = ofm_world::NationId(0);
        let season = *w.seasons_of(nation).last().unwrap();
        w.meta.today = w.seasons[season.index()].end;
        for (club, revenue, lost) in [(POOR, 1_000_000, lost), (SOUND, 1_000_000, 100)] {
            let opening = w.account(club).opening;
            let a = w.account_mut(club);
            a.lines = [0; Line::COUNT];
            a.lines[Line::Tickets as usize] = revenue;
            a.lines[Line::Wages as usize] = -revenue - share(revenue, lost);
            assert_eq!(a.opening, opening);
        }
        let start = w.seasons[season.index()].start.ymd().0;
        let tiers: Vec<Vec<TeamId>> = (leagues(w, season).into_iter())
            .map(|l| w.teams_in_edition(l).collect())
            .collect();
        let next = w.open_season(nation, start + 1, &tiers, Some(season));
        review(w, season, next);
        w.open_accounts(next);
        assert!(w.sanctions.iter().all(|s| s.club != SOUND), "un club sain");
        assert_eq!(w.validate(), Ok(()));
        let last = w.sanctions.last().filter(|s| s.season == next)?;
        assert_eq!(last.club, POOR);
        Some(last.penalty)
    }

    #[test]
    fn losses_are_punished_a_step_harder_each_season() {
        let mut sim = Simulation::new(demo());
        // three seasons together may lose 40 % of the revenue of one
        assert_eq!(season(&mut sim, 300), None);
        assert_eq!(season(&mut sim, 200), Some(Penalty::Warning));
        // 700 lost out of 400 allowed: a tenth of the difference
        assert_eq!(season(&mut sim, 200), Some(Penalty::Fine(30_000)));
        let closed = sim.world.accounts_of(POOR)[2];
        assert_eq!(
            sim.world.accounts[closed.index()].line(Line::Fines),
            -30_000
        );

        let Some(Penalty::Embargo(until)) = season(&mut sim, 200) else {
            panic!("{:?}", sim.world.sanctions)
        };
        let w = &sim.world;
        let (_, close) = crate::transfer_window(w, ofm_world::NationId(0), until).unwrap();
        assert_eq!(until, close);
        assert!((until.days() - w.meta.today.days()) < 100);

        assert_eq!(season(&mut sim, 200), Some(Penalty::Points(6)));
        let w = &sim.world;
        let current = *w.seasons_of(ofm_world::NationId(0)).last().unwrap();
        let team = w.senior_team(POOR);
        let league = w.league_at(team, w.seasons[current.index()].start).unwrap();
        let table = league_ranking(w, league);
        let last = table.rows.last().unwrap();
        assert_eq!((last.team, last.points), (team.0, -6));
        assert_eq!(withdrawn(w, SOUND, current), 0);

        // a sound season: nothing new, and the table starts from zero again
        assert_eq!(season(&mut sim, -2_000), None);
        let _: Date = sim.world.meta.today;
    }

    #[test]
    fn a_board_plans_no_more_losses_than_its_nation_allows() {
        let mut w = demo();
        let season = w.account(POOR).season;
        let control = profile(&w, ofm_world::NationId(0)).control();
        for (club, spent) in [(POOR, 3), (SOUND, 0)] {
            let a = w.account_mut(club);
            a.lines = [0; Line::COUNT];
            a.lines[Line::Tickets as usize] = a.expected;
            a.lines[Line::Wages as usize] = -spent * a.expected;
            a.opening = (10 + spent) * a.expected;
        }
        // 40 % of the mean revenue of three seasons, two of them in a higher division
        let expected = w.account(POOR).expected;
        let (lost, allowed) = w.losses(POOR, &control, 3, 3 * expected);
        assert_eq!(
            (lost, allowed),
            (2 * expected, share(7 * expected, 400) / 3)
        );

        let before = [POOR, SOUND].map(|c| w.account(c).wage_budget);
        w.open_accounts(season);
        let (poor, sound) = (w.account(POOR), w.account(SOUND));
        assert!(poor.wage_budget < before[0] && poor.transfer_budget == 0);
        assert!(sound.wage_budget > before[1] && sound.transfer_budget > 0);
        // both are as rich: only the losses already made tell them apart
        assert!(poor.opening > 10 * expected && sound.opening > 10 * sound.expected);
        let allowed = share(sound.expected, control.loss_limit) / 3;
        let wages = share(
            sound.wage_budget * 52,
            1_000 + i64::from(w.rules.finance.charges),
        );
        let lost = wages + sound.running + sound.transfer_budget - sound.expected;
        assert!(
            (allowed * 95 / 100..=allowed).contains(&lost),
            "{lost} {allowed}"
        );
    }

    #[test]
    fn a_board_does_not_spend_what_it_still_owes() {
        const SELLER: ClubId = ClubId(5);
        let mut w = demo();
        let season = w.account(SOUND).season;
        for club in [SOUND, SELLER] {
            let a = w.account_mut(club);
            a.lines = [0; Line::COUNT];
            a.lines[Line::Tickets as usize] = a.expected;
            a.lines[Line::Wages as usize] = -a.expected;
            // little enough for its cash, not the losses allowed, to bound its budget
            a.opening = a.expected / 4;
        }
        let cash = w.account(SOUND).cash();
        let budgets = |owed: i64, seasons: i32| {
            let mut w = w.clone();
            w.add_payment(Payment {
                due: w.meta.today.add_days(365 * seasons),
                payer: SOUND,
                payee: SELLER,
                amount: owed as u32,
                line: Line::Sales,
            });
            w.open_accounts(season);
            [SOUND, SELLER].map(|c| w.account(c).transfer_budget)
        };
        let [free, seller] = budgets(1, 2);
        let [tied, richer] = budgets(cash / 4, 2);
        assert!(0 < tied && tied < free, "{tied} {free}");
        assert!(richer > seller, "{richer} {seller}");
        assert_eq!(budgets(2 * cash, 2)[0], 0);
    }

    #[test]
    fn the_squad_of_a_continental_club_may_cost_seventy_per_cent_of_its_revenue() {
        let mut w = demo();
        let control = Control {
            squad_cost: 700,
            fine: 300,
            seasons: 3,
            memory: 4,
            ..Control::default()
        };
        let mut judge = |wages: i64, sales: i64, purchases: i64| {
            let a = w.account_mut(POOR);
            a.lines = [0; Line::COUNT];
            a.lines[Line::Commercial as usize] = 1_000;
            a.lines[Line::Wages as usize] = -wages;
            a.lines[Line::Sales as usize] = sales;
            a.lines[Line::Purchases as usize] = -purchases;
            squad_cost(&w, POOR, &control)
        };
        assert_eq!(judge(700, 0, 0), None);
        let too_much = |share| {
            Some(Breach::SquadCost {
                share,
                allowed: 700,
            })
        };
        assert_eq!(judge(701, 0, 0), too_much(701));
        assert_eq!(judge(600, 100, 300), too_much(800));
        assert_eq!(judge(900, 400, 100), None);
    }
}
