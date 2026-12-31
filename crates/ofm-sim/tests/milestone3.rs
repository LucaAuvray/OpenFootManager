//! Exit criterion of milestone 3 (SPEC §22): a whole market runs without inconsistency. Three
//! seeds of the standard world over three seasons, one of them over six, a few clubs banned from signing until
//! the end of the second summer: it takes three offences to be, too rare to wait for. Signings are looked at
//! every day, the rest every month.

use std::collections::BTreeMap;
use std::path::Path;
use std::thread;

use ofm_core::Date;
use ofm_rules::{Position, RuleSet};
use ofm_sim::{Simulation, new_game, transfer_window};
use ofm_world::{
    Breach, ClauseKind, ClubId, CompetitionKind, Contract, ContractId, ContractKind, GenParams,
    Line, NationId, Penalty, PersonId, Sanction, TalkEnd, TeamKind, World, WorldSize,
};

/// Seeds, and seasons played with each.
const RUNS: [(u64, i32); 3] = [(1, 3), (5, 6), (3, 3)];
/// Clubs banned from signing at the start of each run, and days they are: contracts end meanwhile.
const BANNED: usize = 10;
const BAN: i32 = 450;

fn rules() -> RuleSet {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    RuleSet::load_dir(Path::new(data)).expect("repository rules load")
}

fn clubs(w: &World) -> impl Iterator<Item = ClubId> {
    (0..w.clubs.len()).map(ClubId::from_index)
}

fn nation_of(w: &World, club: ClubId) -> NationId {
    w.nation_of_team(w.senior_team(club))
}

fn age(w: &World, person: PersonId, on: Date) -> i32 {
    w.persons[person.index()].birth.age_on(on)
}

/// What the market did over a run.
#[derive(Default)]
struct Tally {
    arrivals: usize,
    paid: usize,
    loans: usize,
    free: usize,
    /// Signed for the season to come.
    ahead: usize,
    /// Bought at the end of a loan.
    kept: usize,
    refused: usize,
    /// Signed by a club that may only take players without a club.
    banned: usize,
}

/// Every contract written on `on`, seen the day after.
fn check_signings(w: &World, on: Date, from: usize, tally: &mut Tally) {
    for (i, c) in w.contracts.iter().enumerate().skip(from) {
        let team = &w.teams[c.team.index()];
        if !w.persons[c.person.index()].is_player() || team.kind != TeamKind::Senior {
            continue;
        }
        let what = || format!("{on} {:?} {c:?}", ContractId::from_index(i));
        let nation = w.nation_of_team(c.team);
        let length = c.end.days() - c.start.days();
        let most = if age(w, c.person, on) < 18 { 3 } else { 5 };
        assert!(length < most * 366, "contrat trop long : {}", what());
        assert!(c.start > on && c.weekly_wage > 0 || c.kind == ContractKind::Loan);

        let others = || {
            (w.contracts_of_person(c.person).iter())
                .filter(|o| o.index() != i)
                .map(|o| &w.contracts[o.index()])
        };
        let club = |o: &Contract| w.teams[o.team.index()].club();
        let own = others().any(|o| o.end >= on && o.start <= on && club(o) == team.club());
        // under a contract that goes on: one that ends today leaves him free tomorrow
        let owned = others()
            .any(|o| o.kind == ContractKind::Permanent && o.start <= on && o.end > on && !own);
        // borrowed until today, and now bought
        let borrowed = (others().any(|o| o.kind == ContractKind::Loan && o.end == on)) && own;
        let window = transfer_window(w, nation, on).is_some();
        // the sanctions of today come before the market
        let banned = (w.sanctions.iter()).any(|s| {
            s.club == team.club() && matches!(s.penalty, Penalty::Embargo(until) if on <= until)
        });
        if banned && !own {
            assert!(!owned && c.fee == 0, "club interdit : {}", what());
            tally.banned += 1;
        }
        if c.start > on.add_days(1) {
            assert!(c.start.days() - on.days() <= 185, "trop tôt : {}", what());
            let last = others().filter(|o| o.end >= on).map(|o| o.end).max();
            // or his club had to break his contract today, to respect the lists
            let ends = [Some(c.start.add_days(-1)), window.then_some(on)];
            assert!(ends.contains(&last), "{last:?} : {}", what());
            assert_eq!(c.fee, 0);
            tally.ahead += 1;
        } else if borrowed {
            tally.kept += 1;
        } else if own {
            continue; // from the academy
        } else if c.kind == ContractKind::Loan {
            assert!(window, "prêt hors fenêtre : {}", what());
            tally.loans += 1;
        } else if c.fee > 0 {
            assert!(window, "transfert hors fenêtre : {}", what());
            tally.paid += 1;
        } else {
            assert!(window || !owned, "joueur pris hors fenêtre : {}", what());
            tally.free += 1;
        }
        tally.arrivals += 1;
        if age(w, c.person, c.start) < 18 {
            let abroad = others().any(|o| o.start <= on && w.nation_of_team(o.team) != nation);
            assert!(!abroad, "mineur venu de l'étranger : {}", what());
        }
    }
}

/// Squads and loans of every club the day after a window closes in its nation.
fn check_registration(w: &World, nation: NationId) {
    let today = w.meta.today;
    let profile = w.nations[nation.index()].profile;
    let limits = w.rules.profiles[usize::from(profile)].registration();
    for club in clubs(w).filter(|&c| nation_of(w, c) == nation) {
        let counted: Vec<PersonId> = w
            .squad_at(w.senior_team(club), today)
            .filter(|p| w.persons[p.index()].is_player())
            .filter(|p| age(w, *p, today) > i32::from(limits.free_age))
            .collect();
        assert!(
            counted.len() <= usize::from(limits.squad),
            "{club:?} {today}"
        );
        let foreign = counted
            .iter()
            .filter(|p| w.persons[p.index()].nation != nation);
        assert!(
            foreign.count() <= usize::from(limits.foreigners),
            "{club:?} {today}"
        );
    }
}

/// Loans of adults: six out and six in for a club, three between two clubs.
fn check_loans(w: &World) {
    let today = w.meta.today;
    let (mut out, mut into) = (BTreeMap::new(), BTreeMap::new());
    let mut between: BTreeMap<(ClubId, ClubId), usize> = BTreeMap::new();
    for c in w.contracts.iter().filter(|c| c.kind == ContractKind::Loan) {
        if !(c.start..=c.end).contains(&today) {
            continue;
        }
        let owner = w.owner_contract(c.person, today).expect("un propriétaire");
        let (from, to) = (w.club_of(owner), w.teams[c.team.index()].club());
        *between.entry((from, to)).or_default() += 1;
        if age(w, c.person, c.start) > 21 {
            *out.entry(from).or_insert(0) += 1;
            *into.entry(to).or_insert(0) += 1;
        }
    }
    assert!(
        out.values().chain(into.values()).all(|&n| n <= 6),
        "{today}"
    );
    assert!(between.values().all(|&n| n <= 3), "{today}");
}

/// What one club pays for a player is what others receive, and no club spends what it has not.
fn check_money(w: &World) {
    let traded = [Line::Purchases, Line::Sales, Line::Solidarity];
    let total: i64 = (w.accounts.iter())
        .map(|a| traded.iter().map(|&l| a.line(l)).sum::<i64>())
        .sum();
    assert_eq!(total, 0, "{}", w.meta.today);
    for club in clubs(w) {
        let a = w.account(club);
        assert!(a.transfer_budget >= 0, "{club:?} {}", a.transfer_budget);
    }
}

/// Enough players everywhere, no one retired among them: an eleven, a bench and a keeper, but for
/// the first month of a season, when many have just left. One club in 16 000 starts it with 10 or 11: its
/// under-19s fill the sheets until it has signed others. A release clause cannot be refused either: a club that
/// loses a player that way has a few days to find another, and so has one that sells up to three players it can
/// no longer pay.
fn check_squads(w: &World) {
    let today = w.meta.today;
    for club in clubs(w) {
        let squad: Vec<PersonId> = (w.squad_at(w.senior_team(club), today))
            .filter(|p| w.persons[p.index()].is_player())
            .collect();
        let keeper = |p: &&PersonId| w.persons[p.index()].best_position() == Position::Goalkeeper;
        let season = w.season_at(nation_of(w, club), today).expect("a season");
        let settled = today.days() - w.seasons[season.index()].start.days() >= 31;
        let lately = today.add_days(-i32::from(w.rules.market.every));
        let release = |c: &&ContractId| {
            let clauses = w.clauses_of(**c).iter();
            (lately..today).contains(&w.contracts[c.index()].end)
                && clauses
                    .clone()
                    .any(|c| matches!(c.kind, ClauseKind::Release(_)))
        };
        let taken = w.contracts_of_team(w.senior_team(club)).iter();
        let taken = taken.filter(release).count();
        let sold = (w.squad_at(w.senior_team(club), lately))
            .filter(|p| w.persons[p.index()].is_player())
            .filter(|&p| w.club_on(p, today).is_some_and(|c| c != club))
            .count();
        let sold = sold.saturating_sub(taken).min(3);
        assert!(
            squad.len() + taken + sold >= if settled { 18 } else { 8 },
            "{club:?} {today} : {} joueurs",
            squad.len()
        );
        assert!(
            !settled || squad.iter().any(|p| keeper(&p)),
            "{club:?} {today} : aucun gardien"
        );
    }
}

/// Three new clubs at most for a player in a season, that of the nation he joins: some go from
/// January to December.
fn check_careers(w: &World) {
    for p in (0..w.persons.len()).map(PersonId::from_index) {
        let contracts = w.contracts_of_person(p);
        if contracts.len() < 3 || w.persons[p.index()].is_staff() {
            continue;
        }
        for &last in contracts {
            let joined = w.contracts[last.index()].start;
            let nation = nation_of(w, w.club_of(last));
            let Some(season) = w.season_at(nation, joined) else {
                continue; // signed for a season still to open
            };
            let first = w.seasons[season.index()].start;
            let mut held: Vec<ClubId> = (contracts.iter())
                .filter(|c| (first..=joined).contains(&w.contracts[c.index()].start))
                .map(|&c| w.club_of(c))
                .collect();
            held.sort_unstable();
            held.dedup();
            assert!(held.len() <= 3, "{p:?} : {held:?}");
        }
    }
}

fn run(seed: u64, seasons: i32) -> (Simulation, Tally) {
    let sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), seed).unwrap();
    let mut w = sim.into_world();
    let start = w.meta.today;
    for club in (0..BANNED).map(ClubId::from_index) {
        let season = w.season_at(nation_of(&w, club), start).expect("a season");
        w.sanctions.push(Sanction {
            club,
            season,
            on: start,
            penalty: Penalty::Embargo(start.add_days(BAN)),
            breach: Breach::Losses {
                lost: 1,
                allowed: 0,
            },
        });
    }
    let mut sim = Simulation::new(w);
    let mut tally = Tally::default();
    let mut open: Vec<bool> = vec![false; sim.world().nations.len()];
    while sim.world().meta.today < start.add_days(365 * seasons) {
        let on = sim.world().meta.today;
        let known = sim.world().contracts.len();
        sim.advance_day();
        let w = sim.world();
        check_signings(w, on, known, &mut tally);
        tally.refused += (w.talks.iter())
            .filter(|t| t.on == on && !matches!(t.end, TalkEnd::Signed(_)))
            .count();
        for (n, open) in open.iter_mut().enumerate() {
            let nation = NationId::from_index(n);
            let now = transfer_window(w, nation, w.meta.today).is_some();
            if *open && !now {
                check_registration(w, nation);
            }
            *open = now;
        }
        let (_, month, day) = w.meta.today.ymd();
        if day == 1 {
            assert_eq!(w.validate(), Ok(()));
            check_loans(w);
            check_money(w);
            check_squads(w);
            if month == 7 {
                check_careers(w);
            }
        }
    }
    (sim, tally)
}

fn median(mut values: Vec<i64>) -> i64 {
    values.sort_unstable();
    values[values.len() / 2]
}

#[test]
fn a_whole_market_runs_without_inconsistency() {
    let runs = RUNS.map(|(seed, seasons)| {
        let handle = thread::spawn(move || run(seed, seasons));
        (seed, seasons, handle)
    });
    for (seed, seasons, handle) in runs {
        let (sim, t) = handle.join().expect("no inconsistency");
        let w = sim.world();
        let years = f64::from(seasons) * w.clubs.len() as f64;
        let per_club = |n: usize| n as f64 / years;
        let part = |n: usize| 100 * n / t.arrivals;
        println!(
            "graine {} : {:.1} arrivées par club et par an, dont {} % payantes, {} % prêtées, \
             {} % libres, {} % signées d'avance, {} % après un prêt ; {:.0} refus par club ; {} joueurs libres pour \
             des clubs interdits",
            seed,
            per_club(t.arrivals),
            part(t.paid),
            part(t.loans),
            part(t.free),
            part(t.ahead),
            part(t.kept),
            per_club(t.refused),
            t.banned
        );
        assert!((7.0..=12.0).contains(&per_club(t.arrivals)));
        assert!((10..=45).contains(&part(t.paid)));
        assert!((5..=30).contains(&part(t.loans)));
        assert!((20..=70).contains(&part(t.free)));
        assert!(t.ahead > 0 && t.kept > 0);
        // their academies fill their sheets: they would have signed about a hundred players
        assert!(t.banned <= BANNED, "{} recrues interdites", t.banned);

        // money, over the seasons that are closed
        let mut wages: [Vec<i64>; 2] = Default::default();
        let mut cash = Vec::new();
        for a in &w.accounts {
            if !w.seasons[a.season.index()].closed {
                continue;
            }
            let team = w.senior_team(a.club);
            let league = (w.editions_of_season(a.season).iter())
                .copied()
                .find(|&e| {
                    let c = &w.competitions[w.editions[e.index()].competition.index()];
                    c.kind == CompetitionKind::League && w.teams_in_edition(e).any(|t| t == team)
                })
                .expect("a league");
            let tier = w.competitions[w.editions[league.index()].competition.index()].tier;
            let paid = -(a.line(Line::Wages) + a.line(Line::Charges));
            let revenue = a.revenue().max(1);
            wages[usize::from(tier > 1)].push(paid * 100 / revenue);
            cash.push(a.cash() * 100 / revenue);
        }
        let [top, below] = wages.map(median);
        let cash = median(cash);
        let judged = (w.sanctions.len() - BANNED) as f64 / years;
        println!(
            "  salaires sur revenus {top} % en première division, {below} % ailleurs ; trésorerie \
             médiane {cash} % des revenus ; {judged:.3} sanction par club et par an"
        );
        assert!((50..=75).contains(&top));
        assert!((55..=90).contains(&below));
        assert!((5..=100).contains(&cash));
        assert!(judged < 0.1);
    }
}
