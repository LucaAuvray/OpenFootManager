//! His team: squad, line-up and tactics, training, dressing room.

use ofm_rules::{Family, Intensity, Orders, Programme, WeekKind, WeekPlan};
use ofm_sim::{
    Climate, Intent, Judgement, LineUp, Missing, Tell, believed_value, dressing_room, energy_at,
    line_up, next_week, week_plan,
};
use ofm_world::{ClubId, ContractKind, PersonId, Plan, Position, TeamId, TeamKind};

use super::{Eye, Page, day_cell, grade, heading, short};
use crate::life::{climate_text, mood_reasons, reasons_text, standing_text, trust_reasons};
use crate::market::{club_name, money};
use crate::matches::{absence, hundredths, position_text, season_sums};
use crate::person::{family_text, level_text, trend, trend_text, week_text};
use crate::team_name;
use crate::view::{Act, Block, Cell, Choice, Column, Screen, Spot, Table, Tone};

/// The screens of a club.
pub(super) fn club_tabs(club: ClubId) -> Vec<Act> {
    vec![
        Act::open("Effectif", Screen::Squad(club)),
        Act::open("Centre de formation", Screen::Academy(club)),
        Act::open("Calendrier", Screen::Fixtures(club)),
        Act::open("Club", Screen::Club(club)),
        Act::open("Finances", Screen::Finances(club)),
        Act::open("Staff", Screen::Staff(club)),
    ]
}

/// The place that sorts first: goalkeeper to striker.
pub(super) fn place_cell(at: Position) -> Cell {
    Cell::num(at as i64, position_text(at))
}

pub(super) fn level_cell(level: i32) -> Cell {
    Cell::num(level, level_text(level))
}

/// A level between two bounds, sorted by what is believed.
fn guessed_cell(level: i32, (low, high): (i32, i32)) -> Cell {
    if low == high {
        return level_cell(level);
    }
    let text = format!("{} à {}", level_text(low), level_text(high));
    Cell::num(level, text)
}

/// His level as the one who looks knows it.
pub(super) fn seen_level(j: &Judgement) -> Cell {
    guessed_cell(j.level, j.range())
}

pub(super) fn seen_potential(j: &Judgement) -> Cell {
    guessed_cell(j.potential, j.hopes())
}

/// Money nobody told him is only an estimate.
fn about(j: &Judgement, amount: i64) -> Cell {
    let text = money(amount);
    Cell::num(
        amount,
        if j.margin == 0 {
            text
        } else {
            format!("env. {text}")
        },
    )
}

pub(super) fn seen_value(eye: &Eye, person: PersonId, j: &Judgement) -> Cell {
    about(j, believed_value(eye.w, person, j))
}

pub(super) fn seen_wage(j: &Judgement, weekly: u32) -> Cell {
    about(j, j.amount(weekly.into()))
}

pub(super) fn trend_cell(eye: &Eye, person: PersonId) -> Cell {
    let by = trend(eye.w, person);
    let tone = match by {
        ..-1 => Tone::Bad,
        2.. => Tone::Good,
        _ => Tone::Muted,
    };
    Cell::num(by, trend_text(by))
        .tone(tone)
        .hint("Niveau gagné ou perdu en un an à ce rythme")
}

fn table(eye: &Eye, team: TeamId, name: &'static str) -> Table {
    let (w, today) = (eye.w, eye.today);
    // what only a club sees of its players
    let own = eye.owns(w.teams[team.index()].club());
    let mut people: Vec<(PersonId, Judgement)> = (w.squad_at(team, today))
        .filter(|p| w.persons[p.index()].is_player())
        .map(|p| (p, eye.judge.of(p)))
        .collect();
    people.sort_by_key(|(p, seen)| {
        let of = &w.persons[p.index()];
        (of.best_position(), std::cmp::Reverse(seen.level), *p)
    });
    let rows = people.iter().map(|&(p, seen)| {
        let of = &w.persons[p.index()];
        let [matches, minutes, goals, assists, _, ratings] = season_sums(w, team, p);
        let form = i32::from(energy_at(of, today, &w.rules) / 10);
        let rating = (ratings / matches.max(1)) as i32;
        let absent = absence(w, p);
        let owner = w.owner_contract(p, today);
        let loan = w
            .loan_of(p, today)
            .filter(|c| w.contracts[c.index()].team == team);
        let contract = loan.or(owner).map(|c| &w.contracts[c.index()]);
        let mut state = Cell::new(absent.clone()).tone(Tone::Bad);
        if absent.is_empty()
            && let (Some(_), Some(owner)) = (loan, owner)
        {
            state = Cell::new(format!("prêté par {}", club_name(w, w.club_of(owner))));
        }
        let mut row = vec![
            place_cell(of.best_position()),
            eye.who(p),
            Cell::count(of.birth.age_on(today)),
            seen_level(&seen),
        ];
        if own {
            row.extend([
                trend_cell(eye, p),
                Cell::num(form, format!("{form} %")).tone(grade(form, 80, 92)),
                Cell::num(of.mood, of.mood.to_string()).tone(grade(of.mood.into(), 40, 60)),
            ]);
        }
        row.extend([
            Cell::num(matches, matches.to_string()).hint(format!("{minutes} minutes")),
            Cell::count(goals),
            Cell::count(assists),
            match matches {
                0 => Cell::num(0, "—").tone(Tone::Muted),
                _ => Cell::num(rating, hundredths(rating)).tone(grade(rating, 620, 700)),
            },
            seen_value(eye, p, &seen),
            contract.map_or("".into(), |c| seen_wage(&seen, c.weekly_wage)),
            contract.map_or("".into(), |c| Cell::num(c.end.days(), short(c.end))),
            state,
        ]);
        row
    });
    let mut columns = vec![
        Column::text("Poste"),
        Column::text("Joueur"),
        Column::number("Âge"),
        Column::number("Niveau").hint("Sur 20, à son meilleur poste"),
    ];
    if own {
        columns.extend([
            Column::number("Par an").hint("Progression au rythme actuel"),
            Column::number("Forme").hint("Énergie retrouvée depuis son dernier match"),
            Column::number("Moral").hint("Sur 100"),
        ]);
    }
    columns.extend([
        Column::number("Matchs"),
        Column::number("Buts"),
        Column::number("Passes").hint("Passes décisives"),
        Column::number("Note").hint("Moyenne de la saison"),
        Column::number("Valeur"),
        Column::number("Salaire").hint("Par semaine"),
        Column::number("Contrat").hint("Dernier jour"),
        Column::text("État"),
    ]);
    Table {
        name: name.into(),
        columns,
        rows: rows.collect(),
        marked: Vec::new(),
    }
}

pub(super) fn squad(eye: &Eye, club: ClubId) -> Page {
    let w = eye.w;
    let team = w.senior_team(club);
    let table = table(eye, team, "squad");
    let note = format!("{} joueurs", table.rows.len());
    let mut blocks = vec![Block::Table(table)];
    let away: Vec<Cell> = (w.contracts_of_team(team).iter())
        .map(|c| &w.contracts[c.index()])
        .filter(|c| c.kind == ContractKind::Permanent && c.start <= eye.today)
        .filter(|c| c.end >= eye.today && w.persons[c.person.index()].is_player())
        .filter_map(|c| {
            let loan = w.loan_of(c.person, eye.today)?;
            let who = eye.who(c.person);
            let to = club_name(w, w.club_of(loan));
            Some(Cell {
                text: format!("{} : prêté à {to}", who.text),
                ..who
            })
        })
        .collect();
    if !away.is_empty() {
        blocks.extend([heading("Joueurs prêtés"), Block::Lines(away)]);
    }
    Page::new(club_name(w, club), note, blocks).tabs(club_tabs(club))
}

pub(super) fn academy(eye: &Eye, club: ClubId) -> Page {
    let table = table(eye, eye.w.team_of_kind(club, TeamKind::Under19), "academy");
    let note = format!(
        "{} jeunes ; ils rejoignent l'équipe première à 19 ans et dépannent avant",
        table.rows.len()
    );
    let title = format!("{} — centre de formation", club_name(eye.w, club));
    Page::new(title, note, vec![Block::Table(table)]).tabs(club_tabs(club))
}

fn missing_text(why: Missing) -> &'static str {
    match why {
        Missing::Injured => "blessé",
        Missing::Suspended => "suspendu",
        Missing::SetAside => "à l'écart",
        Missing::Gone => "n'est plus au club",
        Missing::Called => "en sélection",
    }
}

/// The plan he has, or an empty one in the formation his assistant would choose.
fn base(eye: &Eye, manager: usize, line: Option<&LineUp>) -> Plan {
    eye.w.managers[manager].plan.unwrap_or(Plan {
        formation: line.map_or(0, |l| l.sheet.formation),
        orders: Orders::default(),
        roles: Default::default(),
        players: Default::default(),
    })
}

/// The plan in another formation: whoever was chosen stays where his position still exists.
fn reshaped(eye: &Eye, plan: Plan, formation: usize) -> Plan {
    let all = &eye.w.rules.tactics.formations;
    let (old, new) = (&all[usize::from(plan.formation)], &all[formation]);
    let mut left: Vec<(Position, PersonId)> = (old.slots.iter().zip(plan.players))
        .filter_map(|(s, p)| Some((s.position, p?)))
        .collect();
    let mut next = Plan {
        formation: formation as u8,
        roles: Default::default(),
        ..plan
    };
    for (slot, player) in new.slots.iter().zip(&mut next.players) {
        let at = left
            .iter()
            .position(|(position, _)| *position == slot.position);
        *player = at.map(|i| left.remove(i).1);
    }
    next
}

/// The plan with a player at a place; who held it takes the place he leaves.
fn placed(plan: Plan, place: usize, person: Option<PersonId>) -> Plan {
    let mut next = plan;
    if let Some(from) = person.and_then(|p| plan.players.iter().position(|q| *q == Some(p))) {
        next.players[from] = plan.players[place];
    }
    next.players[place] = person;
    next
}

const ORDERS: [(&str, [&str; 5], &str); 5] = [
    (
        "Bloc",
        ["très bas", "bas", "médian", "haut", "très haut"],
        "Où l'équipe défend : haut, elle récupère plus près du but adverse et laisse de l'espace derrière",
    ),
    (
        "Pressing",
        ["très faible", "faible", "normal", "fort", "très fort"],
        "Fort, il gêne la relance et fatigue",
    ),
    (
        "Largeur",
        ["très étroite", "étroite", "normale", "large", "très large"],
        "Large, le jeu passe par les côtés",
    ),
    (
        "Rythme",
        ["très lent", "lent", "normal", "rapide", "très rapide"],
        "Rapide, plus d'occasions des deux côtés",
    ),
    (
        "Relance",
        ["très courte", "courte", "variée", "longue", "très longue"],
        "Des passes courtes aux longs ballons",
    ),
];

fn order(orders: &mut Orders, i: usize) -> &mut i8 {
    match i {
        0 => &mut orders.height,
        1 => &mut orders.pressing,
        2 => &mut orders.width,
        3 => &mut orders.tempo,
        _ => &mut orders.directness,
    }
}

/// The formation, then each order, every change through `make`.
pub(super) fn order_choices(now: Orders, make: &dyn Fn(Orders) -> Act) -> Vec<Choice> {
    let one = |(i, (label, names, hint)): (usize, (&str, [&str; 5], &str))| {
        let options = (names.into_iter().zip(-Orders::LIMIT..))
            .map(|(name, value)| {
                let mut orders = now;
                *order(&mut orders, i) = value;
                Act {
                    label: name.into(),
                    ..make(orders)
                }
            })
            .collect();
        let mut orders = now;
        Choice {
            label: label.into(),
            options,
            chosen: (*order(&mut orders, i) + Orders::LIMIT) as usize,
            hint: hint.into(),
        }
    };
    ORDERS.into_iter().enumerate().map(one).collect()
}

/// Everyone who could be named for the next match, the fittest for a position first.
fn candidates(eye: &Eye, club: ClubId, at: Option<Position>) -> Vec<(PersonId, String)> {
    let w = eye.w;
    let mut all: Vec<PersonId> = (w.squad_at(w.senior_team(club), eye.today))
        .filter(|p| w.persons[p.index()].is_player())
        .collect();
    let fit = |p: &PersonId| {
        let of = &w.persons[p.index()];
        at.map_or(20, |at| of.positions[at as usize])
    };
    all.sort_by_key(|p| {
        (
            std::cmp::Reverse((fit(p), w.persons[p.index()].ability(&w.rules))),
            *p,
        )
    });
    let label = |p: PersonId| {
        let of = &w.persons[p.index()];
        let form = energy_at(of, eye.today, &w.rules) / 10;
        let absent = if absence(w, p).is_empty() {
            ""
        } else {
            " — absent"
        };
        format!(
            "{} ({}, {}, {form} %){absent}",
            crate::matches::person_name(w, p),
            position_text(of.best_position()),
            level_text(of.ability(&w.rules)),
        )
    };
    all.into_iter().map(|p| (p, label(p))).collect()
}

pub(super) fn tactics(eye: &Eye, manager: usize, club: ClubId) -> Page {
    let w = eye.w;
    let line = line_up(w, club);
    let plan = base(eye, manager, line.as_ref());
    let own = w.managers[manager].plan.is_some();
    let send = |plan: Plan| Act::send("", Intent::Line(Some(plan)));
    let tactics = &w.rules.tactics;
    let formation = &tactics.formations[usize::from(plan.formation)];

    let mut choices = vec![Choice {
        label: "Formation".into(),
        options: (tactics.formations.iter().enumerate())
            .map(|(i, f)| Act {
                label: f.name.clone(),
                ..send(reshaped(eye, plan, i))
            })
            .collect(),
        chosen: plan.formation.into(),
        hint: String::new(),
    }];
    choices.extend(order_choices(plan.orders, &|orders| {
        send(Plan { orders, ..plan })
    }));

    let shown = line
        .as_ref()
        .filter(|l| l.sheet.formation == plan.formation);
    let named = |place: usize| {
        let sheet = &shown?.sheet;
        sheet.players().get(place).copied()
    };
    let mut spots = Vec::new();
    for (i, slot) in formation.slots.iter().enumerate() {
        let usual = tactics.role(&slot.role).map_or("", |r| &r.name);
        let options = std::iter::once(("Au choix de l'adjoint".to_owned(), None)).chain(
            (candidates(eye, club, Some(slot.position)).into_iter()).map(|(p, l)| (l, Some(p))),
        );
        let (labels, people): (Vec<_>, Vec<_>) = options.unzip();
        let chosen = people
            .iter()
            .position(|p| *p == plan.players[i])
            .unwrap_or(0);
        let pick = Choice {
            label: "Joueur".into(),
            options: (labels.into_iter().zip(people))
                .map(|(label, p)| Act {
                    label,
                    ..send(placed(plan, i, p))
                })
                .collect(),
            chosen,
            hint: String::new(),
        };
        let role = |n: usize| {
            let mut next = plan;
            next.roles[i] = n as u8;
            send(next)
        };
        let names = std::iter::once(format!("{usual} (d'origine)"))
            .chain(tactics.roles.iter().map(|r| r.name.clone()));
        let roles = Choice {
            label: "Rôle".into(),
            options: (names.enumerate())
                .map(|(n, label)| Act { label, ..role(n) })
                .collect(),
            chosen: plan.roles[i].into(),
            hint: "Ce qu'il fait de sa place : monter, décrocher, tirer de loin, marquer".into(),
        };
        let (player, note) = match named(i) {
            Some(p) => {
                let of = &w.persons[p.index()];
                let form = i32::from(energy_at(of, eye.today, &w.rules) / 10);
                let at = i32::from(of.positions[slot.position as usize]);
                let name = Cell::new(crate::name_of(w, of.last_name))
                    .open(Screen::Player(p))
                    .hint(format!("{} à ce poste sur 20", at))
                    .tone(grade(at, 10, 15));
                (
                    name,
                    format!("{} · {form} %", level_text(of.ability(&w.rules))),
                )
            }
            None => (Cell::new("—").tone(Tone::Muted), String::new()),
        };
        let role_now = match plan.roles[i] {
            0 => usual,
            n => &tactics.roles[usize::from(n) - 1].name,
        };
        spots.push(Spot {
            side: slot.side,
            depth: slot.depth,
            place: format!("{} · {role_now}", position_text(slot.position)),
            player,
            note,
            fixed: plan.players[i].is_some(),
            choices: vec![pick, roles],
        });
    }

    let mut side = vec![heading("Consignes"), Block::Choices(choices)];
    let mut acts = Vec::new();
    if own {
        acts.push(
            Act::send("Tout laisser à l'adjoint", Intent::Line(None))
                .hint("Il choisit la formation, les joueurs et les consignes selon l'adversaire"),
        );
    }
    if let Some(l) = shown {
        let mut frozen = plan;
        frozen.players = Default::default();
        for (to, p) in frozen.players.iter_mut().zip(l.sheet.players()) {
            *to = Some(*p);
        }
        if frozen != plan {
            acts.push(
                Act::send("Figer cette équipe", Intent::Line(Some(frozen)))
                    .hint("Les mêmes titulaires et remplaçants à chaque match, sauf absence"),
            );
        }
    }
    side.push(Block::Acts(acts));
    if let Some(l) = &line {
        let bench: Vec<Cell> = (l.sheet.players().iter().skip(spots.len()))
            .map(|&p| {
                let of = &w.persons[p.index()];
                let who = eye.who(p);
                Cell {
                    text: format!(
                        "{} · {} · {}",
                        position_text(of.best_position()),
                        who.text,
                        level_text(of.ability(&w.rules))
                    ),
                    ..who
                }
            })
            .collect();
        side.extend([heading("Remplaçants"), Block::Lines(bench)]);
        if !l.missing.is_empty() {
            let out = l.missing.iter().map(|&(p, why)| {
                let who = eye.who(p);
                let text = format!(
                    "{} : {}, remplacé par l'adjoint",
                    who.text,
                    missing_text(why)
                );
                Cell { text, ..who }.tone(Tone::Bad)
            });
            side.extend([
                heading("Absents de votre équipe"),
                Block::Lines(out.collect()),
            ]);
        }
    }
    let note = match &line {
        Some(l) => {
            let f = &w.fixtures[l.fixture.index()];
            format!(
                "Prochain match : {} – {}, {}",
                team_name(w, f.home),
                team_name(w, f.away),
                short(f.date)
            )
        }
        None => "Aucun match prévu".into(),
    };
    let blocks = vec![Block::Columns(vec![vec![Block::Pitch(spots)], side])];
    Page::new("Tactique", note, blocks)
}

const PROGRAMMES: [(Programme, &str); 5] = [
    (Programme::Rest, "repos"),
    (Programme::Recovery, "récupération"),
    (Programme::Physical, "physique"),
    (Programme::Technical, "technique"),
    (Programme::Tactical, "tactique"),
];
const INTENSITIES: [(Intensity, &str); 3] = [
    (Intensity::Light, "légère"),
    (Intensity::Normal, "normale"),
    (Intensity::Hard, "forte"),
];

pub(super) fn training(eye: &Eye, manager: usize, club: ClubId) -> Page {
    let (w, team) = (eye.w, eye.w.senior_team(club));
    let m = &w.managers[manager];
    let usual = || WeekKind::PLANNED.map(|k| *w.rules.development.training.week(k));
    let own = m.regimes.last().and_then(|r| r.weeks);
    let weeks = own.unwrap_or_else(usual);
    let mut plans = Vec::new();
    for (i, kind) in WeekKind::PLANNED.into_iter().enumerate() {
        let change = |plan: WeekPlan| {
            let mut next = weeks;
            next[i] = plan;
            Act::send("", Intent::Train(Some(next)))
        };
        let mut choices: Vec<Choice> = (0..weeks[i].programmes.len())
            .map(|n| Choice {
                label: format!("Séance {}", n + 1),
                options: (PROGRAMMES.iter())
                    .map(|&(programme, label)| {
                        let mut plan = weeks[i];
                        plan.programmes[n] = programme;
                        Act {
                            label: label.into(),
                            ..change(plan)
                        }
                    })
                    .collect(),
                chosen: (PROGRAMMES.iter())
                    .position(|(p, _)| *p == weeks[i].programmes[n])
                    .unwrap_or(0),
                hint: String::new(),
            })
            .collect();
        choices.push(Choice {
            label: "Intensité".into(),
            options: (INTENSITIES.iter())
                .map(|&(intensity, label)| Act {
                    label: label.into(),
                    ..change(WeekPlan {
                        intensity,
                        ..weeks[i]
                    })
                })
                .collect(),
            chosen: (INTENSITIES.iter())
                .position(|(k, _)| *k == weeks[i].intensity)
                .unwrap_or(1),
            hint: "Forte, elle fait progresser plus vite et blesse plus".into(),
        });
        let mut name = week_text(kind).to_owned();
        name[..1].make_ascii_uppercase();
        plans.extend([heading(name), Block::Choices(choices)]);
    }
    if own.is_some() {
        plans.push(Block::Acts(vec![Act::send(
            "Tout laisser au staff",
            Intent::Train(None),
        )]));
    }

    let ahead = (0..4).map(|i| {
        let day = next_week(eye.today).add_days(7 * (i - 1));
        let (kind, plan) = week_plan(w, team, day);
        let named = |p: Programme| PROGRAMMES.iter().find(|(q, _)| *q == p).map_or("", |q| q.1);
        vec![
            Cell::num(day.days(), short(day)),
            week_text(kind).into(),
            Cell::new(plan.programmes.map(named).join(", ")),
        ]
    });
    let calendar = Table {
        name: "weeks".into(),
        columns: vec![
            Column::text("Semaine du"),
            Column::text("Calendrier"),
            Column::text("Séances"),
        ],
        rows: ahead.collect(),
        marked: Vec::new(),
    };
    let mut people: Vec<PersonId> = (w.squad_at(team, eye.today))
        .filter(|p| w.persons[p.index()].is_player())
        .collect();
    people.sort_by_key(|p| (w.persons[p.index()].best_position(), *p));
    let rows = people.iter().map(|&p| {
        let on = m.focus.iter().find(|f| f.person == p);
        vec![
            place_cell(w.persons[p.index()].best_position()),
            eye.who(p),
            trend_cell(eye, p),
            on.map_or(Cell::new("—").tone(Tone::Muted), |f| {
                family_text(f.family).into()
            }),
        ]
    });
    let alone = Table {
        name: "focus".into(),
        columns: vec![
            Column::text("Poste"),
            Column::text("Joueur"),
            Column::number("Par an"),
            Column::text("Travail individuel").hint("Se règle sur la page du joueur"),
        ],
        rows: rows.collect(),
        marked: Vec::new(),
    };
    let right = vec![
        heading("À venir"),
        Block::Table(calendar),
        heading("Joueurs"),
        Block::Table(alone),
    ];
    let note = format!(
        "Un changement compte à partir du lundi {}",
        short(next_week(eye.today))
    );
    Page::new(
        "Entraînement",
        note,
        vec![Block::Columns(vec![plans, right])],
    )
}

/// What a player may work on alone.
pub(super) fn focus_choice(eye: &Eye, person: PersonId) -> Choice {
    let m = eye.manager.map(|m| &eye.w.managers[m]);
    let now = m.and_then(|m| m.focus.iter().find(|f| f.person == person));
    let all = [
        None,
        Some(Family::Technical),
        Some(Family::Mental),
        Some(Family::Physical),
    ];
    Choice {
        label: "Travail individuel".into(),
        options: (all.iter())
            .map(|&family| {
                let label = family.map_or("aucun", family_text);
                Act::send(
                    label,
                    Intent::Focus {
                        player: person,
                        family,
                    },
                )
            })
            .collect(),
        chosen: all
            .iter()
            .position(|f| *f == now.map(|n| n.family))
            .unwrap_or(0),
        hint: "Cette famille progresse un peu plus vite, les autres un peu moins".into(),
    }
}

pub(super) fn room(eye: &Eye, club: ClubId) -> Page {
    let w = eye.w;
    let room = dressing_room(w, club);
    let rows = room.minds.iter().map(|m| {
        let of = &w.persons[m.person.index()];
        let gap = m.share - m.expected;
        let influence = Cell::num(m.influence, m.influence.to_string());
        vec![
            eye.who(m.person),
            if m.leader {
                influence.tone(Tone::Accent).hint("Cadre du vestiaire")
            } else {
                influence
            },
            Cell::num(of.trust, of.trust.to_string())
                .tone(grade(of.trust.into(), 40, 60))
                .hint(reasons_text(&trust_reasons(m))),
            Cell::num(of.mood, of.mood.to_string()).tone(grade(of.mood.into(), 40, 60)),
            Cell::num(m.share, format!("{} %", m.share)).tone(match gap {
                ..-15 => Tone::Bad,
                _ => Tone::Plain,
            }),
            Cell::num(m.expected, format!("{} %", m.expected)),
            Cell::new(format!(
                "{}{}",
                reasons_text(&mood_reasons(m)),
                standing_text(w, m.person)
            )),
        ]
    });
    let table = Table {
        name: "room".into(),
        columns: vec![
            Column::text("Joueur"),
            Column::number("Influence")
                .hint("Son poids dans le vestiaire ; en couleur, les cadres"),
            Column::number("Confiance").hint("En vous, sur 100 ; au survol, ses raisons"),
            Column::number("Moral").hint("Sur 100"),
            Column::number("Joue").hint("Part des minutes de l'équipe"),
            Column::number("Attend").hint("Part des minutes qu'il pense mériter"),
            Column::text("Ce qui joue sur son moral"),
        ],
        rows: rows.collect(),
        marked: Vec::new(),
    };
    let tone = match room.climate {
        Climate::Lost => Tone::Bad,
        Climate::Split => Tone::Fair,
        Climate::Fair => Tone::Plain,
        Climate::United => Tone::Good,
    };
    let facts = vec![
        (
            "Vestiaire",
            Cell::new(climate_text(room.climate)).tone(tone),
        ),
        ("Soutien", Cell::new(format!("{} sur 100", room.support))),
    ];
    let met = w.seat(club).met;
    let last = if met.days() + 400 > eye.today.days() {
        format!("Dernière réunion le {}", day_cell(met).text)
    } else {
        "Aucune réunion récente".into()
    };
    let meeting = vec![
        Act::send("Parler calmement", Intent::Gather(Tell::Calm))
            .hint("Peu de risque, peu d'effet"),
        Act::send("Encourager", Intent::Gather(Tell::Encourage))
            .hint("Remonte le moral quand les résultats sont mauvais"),
        Act::send("Exiger", Intent::Gather(Tell::Demand))
            .hint("Secoue un groupe qui vous fait confiance, braque les autres"),
    ];
    let blocks = vec![
        Block::facts(facts),
        heading("Réunir l'équipe"),
        Block::Acts(meeting),
        heading("Joueurs"),
        Block::Table(table),
    ];
    Page::new("Vestiaire", last, blocks)
}
