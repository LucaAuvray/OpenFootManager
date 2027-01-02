//! A club: what it is, its money, its staff, its board; and the clubs one can take.

use ofm_sim::{Demand, Intent, board_view, crowns, league_ranking, table_of};
use ofm_world::{
    ClubId, CompetitionKind, Conference, Job, Line, NationId, PersonId, Question, Role, TeamKind,
    World,
};

use super::team::club_tabs;
use super::{Eye, Page, grade, heading, lines, short};
use crate::life::{coach_text, exit_text, marks_text, question_text};
use crate::market::{breach_text, club_name, line_text, money, penalty_text, wage_bill};
use crate::matches::person_name;
use crate::view::{Act, Bar, Block, Cell, Choice, Column, Do, Screen, Table, Tone};
use crate::{competition_of, continental, name_of, score_text, season_label, team_name};

pub(super) fn club(eye: &Eye, club: ClubId) -> Page {
    let w = eye.w;
    let c = &w.clubs[club.index()];
    let (city, stadium) = (&w.cities[c.city.index()], &w.stadiums[c.stadium.index()]);
    let team = w.senior_team(club);
    let mut facts = vec![
        (
            "Ville",
            format!("{} ({} habitants)", name_of(w, city.name), city.population).into(),
        ),
        ("Nation", eye.nation(city.nation)),
        (
            "Stade",
            format!("{}, {} places", name_of(w, stadium.name), stadium.capacity).into(),
        ),
        ("Réputation", c.reputation.to_string().into()),
        ("Entraîneur", coach_text(w, club).into()),
    ];
    if let Some(parent) = c.parent {
        let hint = "Elle ne joue pas la coupe et ne monte pas dans la division de son club : sa place passe au suivant. Elle descend si son club la rejoint.";
        facts.push(("Réserve de", eye.club(parent).hint(hint)));
    }
    if let Some(reserve) = w.clubs.iter().position(|c| c.parent == Some(club)) {
        facts.push(("Équipe réserve", eye.club(ClubId(reserve as u32))));
    }
    if let Some(league) = w.league_at(team, eye.today) {
        let league = table_of(w, w.editions[league.index()].season, team);
        let ranking = league_ranking(w, league);
        let place = ranking.rows.iter().position(|r| r.team == team.0);
        let name = name_of(w, competition_of(w, league).name);
        let text = match place {
            Some(i) if ranking.rows[i].played > 0 => {
                format!("{name}, {}e sur {}", i + 1, ranking.rows.len())
            }
            _ => name.to_owned(),
        };
        facts.push(("Championnat", Cell::new(text).open(Screen::Edition(league))));
    }
    let mut won = Vec::new();
    for o in w.outcomes.iter().filter(|o| o.team == team) {
        let kind = competition_of(w, o.edition).kind;
        let first = match kind {
            CompetitionKind::League | CompetitionKind::SecondStage => {
                o.position == 1 && crowns(w, o.edition)
            }
            CompetitionKind::Playoff | CompetitionKind::Playout | CompetitionKind::Decider => false,
            _ => matches!(o.reason, ofm_world::Reason::Won { .. }),
        };
        if first {
            let season = &w.seasons[w.editions[o.edition.index()].season.index()];
            let name = name_of(w, competition_of(w, o.edition).name);
            let text = format!("{name} {}", season_label(season));
            won.push(Cell::new(text).open(Screen::Edition(o.edition)));
        }
    }
    won.reverse();
    if won.is_empty() {
        won.push(Cell::new("Aucun titre").tone(Tone::Muted));
    }
    let left = vec![
        heading("Le club"),
        Block::facts(facts),
        heading("Palmarès"),
        Block::Lines(won),
    ];
    let mut right = vec![heading("Prochaine qualification continentale")];
    right.push(lines(
        continental::qualification_lines(w, team)
            .into_iter()
            .skip(1),
    ));
    if !eye.owns(club) {
        right.push(Block::Acts(vec![take(eye, club)]));
    }
    right.extend([
        heading("Mouvements depuis un an"),
        Block::Table(super::market::move_table(eye, club)),
    ]);
    let note = eye.nation_name(city.nation).to_owned();
    Page::new(
        club_name(w, club),
        note,
        vec![Block::Columns(vec![left, right])],
    )
    .tabs(club_tabs(club))
}

/// He left the club within the year.
fn own_departure(eye: &Eye, club: ClubId) -> bool {
    let person = eye.manager.map(|m| eye.w.managers[m].person);
    let mut left = eye.w.departures.iter();
    left.any(|d| d.club == club && Some(d.person) == person)
}

/// To take a club: any one to begin with, then those without a coach.
fn take(eye: &Eye, club: ClubId) -> Act {
    let w = eye.w;
    let began = eye.manager.is_some();
    let held = w.head_coach(club, eye.today.add_days(1)).map(|(p, _)| p);
    let mut humans = w.managers.iter().enumerate();
    let human = humans.any(|(m, of)| Some(of.person) == held && Some(m) != eye.manager);
    let fame = |p: PersonId| w.persons[p.index()].reputation;
    let own = eye.manager.map(|m| fame(w.managers[m].person));
    let blocked = if human {
        Some("Ce club est dirigé par un autre manager".to_owned())
    } else if began && held.is_some() {
        Some("Ce club a déjà un entraîneur".to_owned())
    } else if own_departure(eye, club) {
        Some("Vous venez de quitter ce club".to_owned())
    } else if own.is_some_and(|own| w.clubs[club.index()].reputation > own + own / 4) {
        Some("Ce club vise un entraîneur plus réputé".to_owned())
    } else {
        None
    };
    let act = Act::new("Prendre ce club", Do::Take(club)).blocked(blocked);
    if eye.club.is_some() {
        act.confirm("Quitter votre club pour celui-ci ?")
    } else {
        act
    }
}

/// Whether `manager`, or someone new, may take a club today; if not, why.
pub fn takeable(w: &World, manager: Option<usize>, club: ClubId) -> Result<(), String> {
    if club.index() >= w.clubs.len() {
        return Err("Club inconnu".into());
    }
    let eye = Eye {
        club: None,
        ..Eye::new(w, manager)
    };
    take(&eye, club).blocked.map_or(Ok(()), Err)
}

/// The clubs without a coach that would have a human who has already coached, in the country
/// where he last did.
pub fn openings(w: &World, manager: usize) -> Vec<ClubId> {
    let eye = Eye {
        club: None,
        ..Eye::new(w, Some(manager))
    };
    let person = w.managers[manager].person;
    let Some(last) = w.contracts_of_person(person).last() else {
        return Vec::new();
    };
    let nation = eye.nation_of(w.club_of(*last));
    (0..w.clubs.len())
        .map(ClubId::from_index)
        .filter(|&c| eye.nation_of(c) == nation && take(&eye, c).blocked.is_none())
        .collect()
}

pub(super) fn clubs(eye: &Eye, nation: Option<NationId>) -> Page {
    let w = eye.w;
    let mut nations: Vec<NationId> = w.nations_in_play().collect();
    nations.sort_by_key(|n| (w.nations[n.index()].strength, *n));
    let nation = nation
        .or(eye.club.map(|c| eye.nation_of(c)))
        .unwrap_or(nations[0]);
    let choice = Choice {
        label: "Nation".into(),
        chosen: nations.iter().position(|n| *n == nation).unwrap_or(0),
        options: (nations.iter())
            .map(|n| Act::open(eye.nation_name(*n), Screen::Clubs(Some(*n))))
            .collect(),
        hint: String::new(),
    };
    let mut rows = Vec::new();
    for i in 0..w.clubs.len() {
        let club = ClubId::from_index(i);
        if eye.nation_of(club) != nation {
            continue;
        }
        let league = w.league_at(w.senior_team(club), eye.today);
        let tier = league.map_or(99, |e| competition_of(w, e).tier);
        let a = w.account(club);
        let act = take(eye, club);
        let free = act.blocked.is_none();
        rows.push(vec![
            Cell::num(
                tier,
                league.map_or("—", |e| name_of(w, competition_of(w, e).name)),
            ),
            eye.club(club),
            Cell::count(w.clubs[i].reputation),
            Cell::count(w.seat(club).goal).hint("Place attendue par la direction"),
            Cell::num(a.transfer_budget, money(a.transfer_budget)),
            Cell::num(a.wage_budget, money(a.wage_budget)),
            Cell::new(act.blocked.unwrap_or("possible".into())).tone(if free {
                Tone::Good
            } else {
                Tone::Muted
            }),
        ]);
    }
    rows.sort_by_key(|r| (r[0].key, std::cmp::Reverse(r[2].key)));
    let table = Table {
        name: "clubs".into(),
        columns: vec![
            Column::text("Division"),
            Column::text("Club"),
            Column::number("Réputation"),
            Column::number("Objectif").hint("Place attendue par la direction"),
            Column::number("Transferts").hint("Budget de transferts"),
            Column::number("Salaires").hint("Budget par semaine"),
            Column::text("Le prendre"),
        ],
        rows,
        marked: Vec::new(),
    };
    let note = "Ouvrez un club pour le voir de près et le prendre";
    Page::new(
        "Trouver un club",
        note,
        vec![Block::Choices(vec![choice]), Block::Table(table)],
    )
}

pub(super) fn finances(eye: &Eye, club: ClubId) -> Page {
    let w = eye.w;
    let a = w.account(club);
    let mut rows = vec![vec![
        "Trésorerie au départ".into(),
        Cell::num(a.opening, money(a.opening)),
    ]];
    for line in Line::ALL.into_iter().filter(|&l| a.line(l) != 0) {
        let amount = a.line(line);
        let tone = if amount < 0 { Tone::Bad } else { Tone::Good };
        let mut label = line_text(line).to_owned();
        label[..1].make_ascii_uppercase();
        rows.push(vec![
            label.into(),
            Cell::num(amount, money(amount)).tone(tone),
        ]);
    }
    rows.push(vec![
        "Trésorerie".into(),
        Cell::num(a.cash(), money(a.cash())).tone(Tone::Accent),
    ]);
    let marked = vec![rows.len() - 1];
    let season = Table {
        name: "season".into(),
        columns: vec![Column::text("Ligne"), Column::number("Montant")],
        rows,
        marked,
    };
    let bill = wage_bill(w, club);
    let due = |payer: bool| -> i64 {
        let own = |p: &&ofm_world::Payment| {
            if payer {
                p.payer == club
            } else {
                p.payee == club
            }
        };
        w.payments
            .iter()
            .filter(own)
            .map(|p| i64::from(p.amount))
            .sum()
    };
    let facts = vec![
        (
            "Salaires",
            Cell::new(format!(
                "{} par semaine pour un budget de {}",
                money(bill),
                money(a.wage_budget)
            ))
            .tone(if bill > a.wage_budget {
                Tone::Bad
            } else {
                Tone::Plain
            }),
        ),
        ("Budget de transferts", money(a.transfer_budget).into()),
        (
            "Reste à payer",
            Cell::new(money(due(true))).hint("Échéances des transferts passés"),
        ),
        ("Reste à recevoir", money(due(false)).into()),
    ];
    let past = w.accounts_of(club);
    let label = |s: ofm_world::SeasonId| season_label(&w.seasons[s.index()]);
    let old = past[..past.len() - 1].iter().rev().map(|id| {
        let a = &w.accounts[id.index()];
        let wages = -a.line(Line::Wages) - a.line(Line::Charges);
        let result = a.result();
        vec![
            label(a.season).into(),
            Cell::num(a.revenue(), money(a.revenue())),
            Cell::num(wages, money(wages)),
            Cell::num(result, money(result)).tone(if result < 0 { Tone::Bad } else { Tone::Good }),
            Cell::num(a.cash(), money(a.cash())),
        ]
    });
    let old = Table {
        name: "past".into(),
        columns: vec![
            Column::text("Saison"),
            Column::number("Revenus"),
            Column::number("Salaires"),
            Column::number("Résultat"),
            Column::number("Trésorerie"),
        ],
        rows: old.collect(),
        marked: Vec::new(),
    };
    let judged: Vec<String> = (w.sanctions.iter())
        .filter(|s| s.club == club)
        .map(|s| {
            format!(
                "{} : {} ({})",
                short(s.on),
                penalty_text(s.penalty),
                breach_text(s.breach)
            )
        })
        .collect();
    let judged = if judged.is_empty() {
        vec!["Aucune sanction".into()]
    } else {
        judged
    };
    let left = vec![
        heading(format!("Saison {}", label(a.season))),
        Block::Table(season),
    ];
    let right = vec![
        heading("Budgets"),
        Block::facts(facts),
        heading("Saisons passées"),
        Block::Table(old),
        heading("Contrôle financier"),
        lines(judged),
    ];
    let title = format!("{} — finances", club_name(w, club));
    Page::new(title, "", vec![Block::Columns(vec![left, right])]).tabs(club_tabs(club))
}

pub(super) fn staff(eye: &Eye, club: ClubId) -> Page {
    let w = eye.w;
    let mut rows = Vec::new();
    for &team in w.teams_of_club(club) {
        for id in w.contracts_of_team(team) {
            let c = &w.contracts[id.index()];
            let p = &w.persons[c.person.index()];
            let Role::Staff(job) = p.role else { continue };
            if !(c.start..=c.end).contains(&eye.today) {
                continue;
            }
            let (what, why) = match job {
                Job::HeadCoach => ("Entraîneur", "Fait progresser la technique et le mental"),
                Job::FitnessCoach => ("Préparateur physique", "Progrès physiques, blessures"),
                Job::YouthCoach => ("Responsable des jeunes", "Progrès du centre de formation"),
                Job::Doctor => ("Médecin", "Durée des blessures"),
                Job::HeadScout => (
                    "Responsable du recrutement",
                    "Ce que les recruteurs apprennent à chaque match",
                ),
            };
            let of = match w.teams[team.index()].kind {
                TeamKind::Senior => "équipe première",
                TeamKind::Under19 => "jeunes",
                TeamKind::National => "sélection",
            };
            rows.push(vec![
                Cell::num(job as i64, what).hint(why),
                person_name(w, c.person).into(),
                of.into(),
                Cell::count(p.birth.age_on(eye.today)),
                Cell::count(p.skill).tone(grade(p.skill.into(), 8, 14)),
                Cell::count(p.reputation),
                Cell::num(c.weekly_wage, money(c.weekly_wage.into())),
                Cell::num(c.end.days(), short(c.end)),
            ]);
        }
    }
    rows.sort_by_key(|r| r[0].key);
    let table = Table {
        name: "staff".into(),
        columns: vec![
            Column::text("Métier"),
            Column::text("Nom"),
            Column::text("Équipe"),
            Column::number("Âge"),
            Column::number("Compétence").hint("Sur 20"),
            Column::number("Réputation"),
            Column::number("Salaire"),
            Column::number("Contrat"),
        ],
        rows,
        marked: Vec::new(),
    };
    let title = format!("{} — staff", club_name(w, club));
    Page::new(
        title,
        "Le club renouvelle lui-même son staff",
        vec![Block::Table(table)],
    )
    .tabs(club_tabs(club))
}

pub(super) fn board(eye: &Eye, club: ClubId) -> Page {
    let w = eye.w;
    let v = board_view(w, club);
    let sack = w.rules.life.board.sack;
    let confidence = i32::from(v.confidence);
    let bars = vec![Bar {
        label: "Confiance".into(),
        value: confidence,
        sure: confidence,
        max: 100,
        text: confidence.to_string(),
        tone: match v.confidence {
            c if c < sack => Tone::Bad,
            c if c < v.limit => Tone::Fair,
            _ => Tone::Good,
        },
        hint: format!(
            "Ultimatum au-dessous de {}, renvoi au-dessous de {sack}",
            v.limit
        ),
    }];
    let mut facts = vec![
        ("Pourquoi", marks_text(&v.marks).into()),
        (
            "Objectif",
            format!("place {} du championnat", v.goal).into(),
        ),
    ];
    if let Some(s) = v.standing.filter(|s| s.played > 0) {
        let tone = if s.rank > v.goal.into() {
            Tone::Bad
        } else {
            Tone::Good
        };
        let text = format!(
            "{}e sur {} après {} matchs sur {}",
            s.rank, s.clubs, s.played, s.total
        );
        facts.push(("Aujourd'hui", Cell::new(text).tone(tone)));
    }
    if let Some(n) = v.notice {
        let text = format!(
            "depuis le {} : {} points pris sur {} demandés, encore {} matchs",
            short(n.on),
            n.won,
            n.wanted,
            n.left
        );
        facts.push(("Ultimatum", Cell::new(text).tone(Tone::Bad)));
    }
    facts.push((
        "Supporters",
        format!("{} sur 100", w.seat(club).fans).into(),
    ));
    let ask = |label: &str, what| Act::send(label, Intent::Ask(what));
    let asks = vec![
        ask("Plus d'argent pour les transferts", Demand::Transfers),
        ask("Plus d'argent pour les salaires", Demand::Wages),
        ask("Du temps", Demand::Time).hint("La direction s'engage à patienter"),
    ];
    let resign = Act::send("Démissionner", Intent::Resign)
        .confirm("Démissionner ? Vous n'aurez plus de club à partir de demain.");
    let gone = w
        .departures
        .iter()
        .rev()
        .filter(|d| d.club == club)
        .map(|d| {
            format!(
                "{} : {} {}, confiance {}",
                short(d.on),
                person_name(w, d.person),
                exit_text(d.exit),
                d.marks.confidence()
            )
        });
    let gone: Vec<String> = gone.collect();
    let mut blocks = vec![
        Block::Bars(bars),
        Block::facts(facts),
        heading("Demander à la direction"),
        Block::Acts(asks),
        heading("Partir"),
        Block::Acts(vec![resign]),
    ];
    if !gone.is_empty() {
        blocks.extend([heading("Entraîneurs partis depuis un an"), lines(gone)]);
    }
    Page::new("Direction", club_name(w, club), blocks)
}

/// What a conference follows.
pub(super) fn occasion(eye: &Eye, press: &Conference) -> String {
    let w = eye.w;
    match press.fixture.map(|f| &w.fixtures[f.index()]) {
        Some(f) => format!(
            "Après {} {} {}, le {}",
            team_name(w, f.home),
            f.score.as_ref().map_or(String::new(), score_text),
            team_name(w, f.away),
            short(f.date)
        ),
        None => "Conférence d'arrivée".into(),
    }
}

pub(super) fn press(eye: &Eye, manager: usize, club: ClubId) -> Page {
    let w = eye.w;
    let Some(press) = &w.managers[manager].press else {
        let none =
            vec!["Aucune conférence pour l'instant : la presse vous attend après un match".into()];
        return Page::new("Presse", "", vec![lines(none)]);
    };
    let mut blocks = Vec::new();
    for (i, q) in press.questions.iter().enumerate() {
        let Some(q) = q else { continue };
        blocks.push(heading(question_text(w, press, q, club)));
        blocks.push(answers(eye, i, q));
    }
    Page::new("Presse", occasion(eye, press), blocks)
}

fn answers(eye: &Eye, i: usize, q: &Question) -> Block {
    let replies = &eye.w.rules.press.topic(q.context).replies;
    match q.answer {
        Some(a) => {
            let said = &replies[usize::from(a)].text;
            Block::Lines(vec![
                Cell::new(format!("Votre réponse : {said}")).tone(Tone::Muted),
            ])
        }
        None => Block::Acts(
            (replies.iter().enumerate())
                .map(|(n, r)| {
                    let intent = Intent::Answer {
                        question: i as u8,
                        reply: n as u8,
                    };
                    Act::send(r.text.clone(), intent)
                })
                .collect(),
        ),
    }
}
