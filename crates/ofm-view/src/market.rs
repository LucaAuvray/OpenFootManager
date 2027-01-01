//! Money, contracts and transfers of a club, and the largest transfers.

use std::cmp::Reverse;

use ofm_sim::{player_value, training_week};
use ofm_world::{
    Breach, ClauseKind, ClubId, Contract, ContractId, ContractKind, Line, NationId, Penalty,
    PersonId, TalkEnd, TeamKind, World,
};

use crate::matches::{absence, person_name, position_text};
use crate::person::{level_text, trend, trend_text, week_text};
use crate::{name_of, season_label, short, signed};

/// Days of transfers shown.
const YEAR: i32 = 365;
/// Transfers listed without a club.
const TOP: usize = 20;

/// "12,3 M", "450 k", "850": three significant digits or so.
pub fn money(amount: i64) -> String {
    let sign = if amount < 0 { "−" } else { "" };
    match amount.unsigned_abs() {
        n @ 1_000_000.. => format!("{sign}{},{} M", n / 1_000_000, n / 100_000 % 10),
        n @ 10_000.. => format!("{sign}{} k", n / 1_000),
        n => format!("{sign}{n}"),
    }
}

pub fn club_name(w: &World, club: ClubId) -> &str {
    name_of(w, w.clubs[club.index()].name)
}

pub(crate) fn line_text(line: Line) -> &'static str {
    match line {
        Line::Broadcasting => "droits télévisés",
        Line::Commercial => "sponsors et boutique",
        Line::Tickets => "billetterie",
        Line::Prizes => "primes",
        Line::Parachute => "aide de relégation",
        Line::Sales => "ventes de joueurs",
        Line::Owner => "propriétaire",
        Line::Wages => "salaires",
        Line::Charges => "charges sociales",
        Line::Stadium => "stade",
        Line::Academy => "centre de formation",
        Line::Running => "fonctionnement",
        Line::Purchases => "achats de joueurs",
        Line::Agents => "agents",
        Line::Severance => "ruptures de contrat",
        Line::Solidarity => "solidarité",
        Line::Interest => "intérêts",
        Line::Fines => "amendes",
    }
}

pub(crate) fn breach_text(breach: Breach) -> String {
    match breach {
        Breach::Losses { lost, allowed } => {
            format!("pertes de {}, {} permises", money(lost), money(allowed))
        }
        Breach::SquadCost { share, allowed } => format!(
            "effectif à {} % des revenus, {} % permis",
            share / 10,
            allowed / 10
        ),
        Breach::Ruled => "jugé avant le début de la partie".into(),
    }
}

pub(crate) fn penalty_text(penalty: Penalty) -> String {
    match penalty {
        Penalty::Warning => "avertissement".into(),
        Penalty::Fine(amount) => format!("amende de {}", money(amount.into())),
        Penalty::Embargo(until) => format!("interdiction de recruter jusqu'au {}", short(until)),
        Penalty::Points(points) => format!("{points} points retirés"),
    }
}

/// Weekly wages the club pays today, the part others pay for its players on loan taken off.
pub(crate) fn wage_bill(w: &World, club: ClubId) -> i64 {
    let today = w.meta.today;
    let mut bill = 0;
    for &team in w.teams_of_club(club) {
        for id in w.contracts_of_team(team) {
            let c = &w.contracts[id.index()];
            if !(c.start..=c.end).contains(&today) {
                continue;
            }
            bill += i64::from(c.weekly_wage);
            if let (ContractKind::Permanent, Some(loan)) = (c.kind, w.loan_of(c.person, today)) {
                bill -= i64::from(w.contracts[loan.index()].weekly_wage);
            }
        }
    }
    bill
}

/// The season under way line by line, the budgets, what is owed, the past seasons and the
/// decisions of the financial control.
pub fn account_lines(w: &World, club: ClubId) -> Vec<String> {
    let a = w.account(club);
    let label = |s: ofm_world::SeasonId| season_label(&w.seasons[s.index()]);
    let mut lines = vec![
        format!("{} — finances {}", club_name(w, club), label(a.season)),
        format!("  {:<24}{:>10}", "trésorerie au départ", money(a.opening)),
    ];
    for line in Line::ALL.into_iter().filter(|&l| a.line(l) != 0) {
        lines.push(format!(
            "  {:<24}{:>10}",
            line_text(line),
            money(a.line(line))
        ));
    }
    lines.push(format!("  {:<24}{:>10}", "trésorerie", money(a.cash())));
    lines.push(String::new());
    lines.push(format!(
        "salaires par semaine : {} pour un budget de {}",
        money(wage_bill(w, club)),
        money(a.wage_budget)
    ));
    lines.push(format!(
        "budget de transferts restant : {}",
        money(a.transfer_budget)
    ));
    let due = |owed: &dyn Fn(&ofm_world::Payment) -> bool| -> i64 {
        let rows = w.payments.iter().filter(|p| owed(p));
        rows.map(|p| i64::from(p.amount)).sum()
    };
    let (owes, awaits) = (due(&|p| p.payer == club), due(&|p| p.payee == club));
    if owes + awaits > 0 {
        lines.push(format!(
            "échéances de transferts : {} à payer, {} à recevoir",
            money(owes),
            money(awaits)
        ));
    }
    let past = w.accounts_of(club);
    if past.len() > 1 {
        lines.push(String::new());
        lines.push("saison     revenus  salaires  résultat  trésorerie".into());
        for id in &past[..past.len() - 1] {
            let a = &w.accounts[id.index()];
            lines.push(format!(
                "{:<9}{:>9}{:>10}{:>10}{:>12}",
                label(a.season),
                money(a.revenue()),
                money(-a.line(Line::Wages) - a.line(Line::Charges)),
                money(a.result()),
                money(a.cash())
            ));
        }
    }
    let judged: Vec<String> = (w.sanctions.iter())
        .filter(|s| s.club == club)
        .map(|s| {
            let (penalty, breach) = (penalty_text(s.penalty), breach_text(s.breach));
            format!("  {} : {penalty} ({breach})", s.on)
        })
        .collect();
    if !judged.is_empty() {
        lines.push(String::new());
        lines.push("contrôle financier".into());
        lines.extend(judged);
    }
    lines
}

fn clause_text(w: &World, clause: ClauseKind) -> String {
    match clause {
        ClauseKind::Release(amount) => format!("libéré pour {}", money(amount.into())),
        ClauseKind::SellOn { share, to } => {
            let club = club_name(w, to);
            format!("{} % de la revente à {club}", share / 10)
        }
        ClauseKind::Option(price) => format!("option d'achat à {}", money(price.into())),
        ClauseKind::Obligation(price) => format!("achat obligatoire à {}", money(price.into())),
    }
}

pub(crate) fn clauses_text(w: &World, contract: ContractId) -> String {
    let clauses = w.clauses_of(contract).iter();
    clauses
        .map(|c| format!(", {}", clause_text(w, c.kind)))
        .collect()
}

/// The senior players under contract: level, value, wage, end of contract, loans and clauses.
pub fn contract_lines(w: &World, club: ClubId) -> Vec<String> {
    let today = w.meta.today;
    let mut rows: Vec<(ContractId, &Contract)> = (w.contracts_of_team(w.senior_team(club)).iter())
        .map(|&id| (id, &w.contracts[id.index()]))
        .filter(|(_, c)| c.end >= today && w.persons[c.person.index()].is_player())
        .collect();
    rows.sort_by_key(|(id, c)| {
        let p = &w.persons[c.person.index()];
        (p.best_position(), Reverse(p.ability(&w.rules)), *id)
    });
    let width = (rows.iter())
        .map(|(_, c)| person_name(w, c.person).chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = vec![
        format!(
            "{} — effectif au {today}, {}",
            club_name(w, club),
            week_text(training_week(w, club))
        ),
        format!(
            "  {:<3}  {:<width$}  âge  niveau  par an    valeur   salaire  fin",
            "", ""
        ),
    ];
    for (id, c) in rows {
        let p = &w.persons[c.person.index()];
        let borrowed = c.kind == ContractKind::Loan;
        let owner = w.owner_contract(c.person, c.start).map(|o| w.club_of(o));
        let mut note = match (borrowed, owner, w.loan_of(c.person, today)) {
            (true, Some(owner), _) => format!(", prêté par {}", club_name(w, owner)),
            (false, _, Some(loan)) => format!(", prêté à {}", club_name(w, w.club_of(loan))),
            _ => String::new(),
        };
        if c.start > today {
            note += &format!(", arrive le {}", short(c.start));
        }
        note += &clauses_text(w, id);
        let absent = absence(w, c.person);
        if !absent.is_empty() {
            note += &format!(", {absent}");
        }
        lines.push(format!(
            "  {:<3}  {:<width$}  {:>3}  {:>6}  {:>6}  {:>8}  {:>8}  {}{note}",
            position_text(p.best_position()),
            person_name(w, c.person),
            p.birth.age_on(today),
            level_text(p.ability(&w.rules)),
            trend_text(trend(w, c.person)),
            money(player_value(w, c.person, today)),
            money(c.weekly_wage.into()),
            c.end,
        ));
    }
    lines
}

/// The club a player belonged to just before a contract, unless he was free.
fn origin(w: &World, c: &Contract) -> Option<ClubId> {
    let day = match c.kind {
        ContractKind::Permanent => c.start.add_days(-1),
        ContractKind::Loan => c.start,
    };
    w.owner_contract(c.person, day).map(|o| w.club_of(o))
}

fn price_text(c: &Contract, free: bool) -> String {
    match (c.kind, c.fee) {
        (ContractKind::Loan, _) => "prêt".into(),
        (_, 0) if free => "libre".into(),
        (_, 0) => "sans indemnité".into(),
        (_, fee) => money(fee.into()),
    }
}

/// Whether a contract brings a player to the first team of a club, from elsewhere or its academy.
/// The squads the world was made with did not come from anywhere.
fn is_arrival(w: &World, c: &Contract) -> bool {
    let made = w.contracts[0].start;
    c.start > w.meta.today.add_days(-YEAR).max(made)
        && w.teams[c.team.index()].kind == TeamKind::Senior
        && !w.persons[c.person.index()].is_staff()
}

/// Arrivals and departures of the last twelve months, then the talks of the last weeks and why
/// they ended.
pub fn transfer_lines(w: &World, club: ClubId) -> Vec<String> {
    let mut lines = vec![format!("{} — transferts depuis un an", club_name(w, club))];
    let [arrivals, departures] = moves(w, club);
    push_moves(w, &mut lines, "arrivées", arrivals);
    push_moves(w, &mut lines, "départs", departures);

    let talks: Vec<String> = (w.talks.iter())
        .filter(|t| t.club == club)
        .map(|t| {
            format!(
                "  {}  {} : {}",
                t.on,
                person_name(w, t.person),
                end_text(t.end)
            )
        })
        .collect();
    if !talks.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "discussions des {} derniers jours",
            w.rules.market.memory
        ));
        lines.extend(talks);
    }
    lines
}

/// A player who came or left: the day, and how.
type Move = (ofm_core::Date, PersonId, String);

/// Arrivals and departures of the last twelve months, by date.
pub(crate) fn moves(w: &World, club: ClubId) -> [Vec<Move>; 2] {
    let (today, first) = (w.meta.today, w.meta.today.add_days(-YEAR));
    let of_club = |id: &ContractId| w.club_of(*id) == club;
    let mut arrivals = Vec::new();
    for &id in w.contracts_of_team(w.senior_team(club)) {
        let c = &w.contracts[id.index()];
        if !is_arrival(w, c) {
            continue;
        }
        let from = origin(w, c);
        let whence = match from {
            Some(own) if own == club => "centre de formation".into(),
            Some(other) => format!("de {}", club_name(w, other)),
            None => "sans club".into(),
        };
        let price = match from {
            Some(own) if own == club => "formé".into(),
            _ => price_text(c, from.is_none()),
        };
        let clauses = clauses_text(w, id);
        arrivals.push((c.start, c.person, format!("{price}, {whence}{clauses}")));
    }

    let mut rows = Vec::new();
    for &team in w.teams_of_club(club) {
        for &id in w.contracts_of_team(team) {
            let c = &w.contracts[id.index()];
            let player = !w.persons[c.person.index()].is_staff();
            if !player || c.kind == ContractKind::Loan {
                continue;
            }
            if let Some(loan) = w.loan_of(c.person, today).filter(|_| c.end >= today) {
                let l = &w.contracts[loan.index()];
                let to = club_name(w, w.club_of(loan));
                rows.push((l.start, c.person, format!("prêt, à {to}")));
            }
            if c.end <= first || c.end >= today {
                continue;
            }
            let next = w.owner_contract(c.person, c.end.add_days(1));
            if next.is_some_and(|n| of_club(&n)) {
                continue; // from the academy to the first team
            }
            let text = next.map_or("fin de contrat".into(), |n| {
                let price = price_text(&w.contracts[n.index()], false);
                format!("{price}, à {}", club_name(w, w.club_of(n)))
            });
            rows.push((c.end, c.person, text));
        }
    }
    arrivals.sort();
    rows.sort();
    [arrivals, rows]
}

fn push_moves(w: &World, lines: &mut Vec<String>, title: &str, rows: Vec<Move>) {
    lines.push(String::new());
    lines.push(format!("{title} : {}", rows.len()));
    for (on, person, text) in rows {
        let p = &w.persons[person.index()];
        lines.push(format!(
            "  {on}  {:<3}  {} : {text}",
            position_text(p.best_position()),
            person_name(w, person)
        ));
    }
}

/// How talks ended, with every part of the decision.
pub fn end_text(end: TalkEnd) -> String {
    match end {
        TalkEnd::Signed(i) => format!(
            "signé (besoin {}, valeur {}, finances {}, calendrier {})",
            i.need, i.value, i.finances, i.timing
        ),
        TalkEnd::TooExpensive { asked, offered } => format!(
            "trop cher, {} demandés, {} au plus",
            money(asked.into()),
            money(offered.into())
        ),
        TalkEnd::NoReplacement => "son club n'a personne pour le remplacer".into(),
        TalkEnd::JustArrived => "son club vient de le recruter".into(),
        TalkEnd::FailedMedical => "visite médicale ratée".into(),
        TalkEnd::Declined(m) => {
            let marks = [
                (m.wage, "salaire"),
                (m.playing_time, "temps de jeu"),
                (m.level, "niveau du club"),
                (m.home, "attaches"),
                (m.mood, "moral"),
            ];
            let parts: Vec<String> = (marks.iter())
                .filter(|(mark, what)| *what != "moral" || *mark != 0)
                .map(|(mark, what)| format!("{what} {}", signed(i32::from(*mark))))
                .collect();
            format!("le joueur refuse ({})", parts.join(", "))
        }
        TalkEnd::ChoseAnother => "le joueur a choisi un autre club".into(),
        TalkEnd::NotForSale => "son entraîneur le garde".into(),
    }
}

/// The largest fees of the last twelve months, in the world or paid by the clubs of a nation.
pub fn top_lines(w: &World, nation: Option<NationId>) -> Vec<String> {
    let first = w.meta.today.add_days(-YEAR);
    let mut bought: Vec<&Contract> = (w.contracts.iter())
        .filter(|c| c.fee > 0 && c.start > first)
        .filter(|c| nation.is_none_or(|n| w.nation_of_team(c.team) == n))
        .collect();
    let total: i64 = bought.iter().map(|c| i64::from(c.fee)).sum();
    bought.sort_by_key(|c| (Reverse(c.fee), c.person, c.start));
    let place = nation.map_or("monde", |n| name_of(w, w.nations[n.index()].name));
    let mut lines = vec![format!(
        "{place} — {} transferts payants depuis un an, {} en tout",
        bought.len(),
        money(total)
    )];
    for c in bought.into_iter().take(TOP) {
        let club = w.teams[c.team.index()].club();
        let from = origin(w, c).map_or("", |o| club_name(w, o));
        lines.push(format!(
            "  {:>8}  {} ({}, {} ans) : de {from} à {}",
            money(c.fee.into()),
            person_name(w, c.person),
            position_text(w.persons[c.person.index()].best_position()),
            w.persons[c.person.index()].birth.age_on(c.start),
            club_name(w, club)
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_lines;
    use crate::tests::rules;
    use ofm_sim::new_game;
    use ofm_world::{GenParams, Sanction, WorldSize};

    #[test]
    fn amounts_are_short() {
        for (amount, text) in [
            (0, "0"),
            (850, "850"),
            (45_600, "45 k"),
            (12_345_678, "12,3 M"),
            (-2_050_000, "−2,0 M"),
        ] {
            assert_eq!(money(amount), text);
        }
    }

    /// The same transfer seen by its buyer, its seller and the world, then a club punished.
    #[test]
    fn a_transfer_and_a_penalty_are_shown_wherever_they_count() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        for _ in 0..240 {
            sim.advance_day();
        }
        let mut w = sim.into_world();
        let bought = (w.contracts.iter())
            .filter(|c| c.fee > 0 && c.kind == ContractKind::Permanent)
            .max_by_key(|c| (c.fee, Reverse(c.person)))
            .expect("a transfer in eight months");
        let (name, fee) = (person_name(&w, bought.person), money(bought.fee.into()));
        let club = w.teams[bought.team.index()].club();
        let seller = origin(&w, bought).unwrap();
        let shown = |lines: Vec<String>| {
            let found = lines.iter().any(|l| l.contains(&name) && l.contains(&fee));
            assert!(found, "{name}, {fee} :\n{}", lines.join("\n"));
        };
        shown(transfer_lines(&w, club));
        shown(transfer_lines(&w, seller));
        shown(top_lines(&w, None));
        shown(top_lines(&w, Some(NationId(0))));
        assert!(contract_lines(&w, club).iter().any(|l| l.contains(&name)));
        let says = |lines: &[String], text: &str| lines.iter().any(|l| l.contains(text));
        assert!(says(&account_lines(&w, club), "achats de joueurs"));
        assert!(!says(&account_lines(&w, club), "contrôle financier"));

        let season = w.account(club).season;
        w.sanctions.push(Sanction {
            club,
            season,
            on: w.meta.today,
            penalty: Penalty::Points(6),
            breach: Breach::Losses {
                lost: 3_000_000,
                allowed: 1_500_000,
            },
        });
        assert!(says(
            &account_lines(&w, club),
            "6 points retirés (pertes de 3,0 M, 1,5 M permises)"
        ));
        let league = w.league_at(w.senior_team(club), w.meta.today).unwrap();
        assert!(says(&table_lines(&w, league), "6 points retirés"));
    }
}
