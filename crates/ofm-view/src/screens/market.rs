//! The market: offers received, players on the list, talks, moves; and the search.

use ofm_rules::Position;
use ofm_sim::{Intent, transfer_window};
use ofm_world::{Bid, Cause, ClubId, ContractKind, PersonId};

use super::player::{answers, short_of};
use super::scouts::known_cell;
use super::team::{place_cell, seen_level, seen_value, seen_wage};
use super::{Eye, Page, heading, short};
use crate::market::{club_name, end_text, money, moves};
use crate::matches::{person_name, position_text};
use crate::view::{
    Act, Block, Cell, Choice, Column, Field, Form, Make, Screen, Search, Table, Tone, Unit, Which,
};

/// Players shown by a search.
const SHOWN: usize = 200;

pub(super) fn bid_blocks(eye: &Eye, b: &Bid) -> Vec<Block> {
    let w = eye.w;
    let (club, who) = (club_name(w, b.club), person_name(w, b.person));
    let loan = b.kind == ContractKind::Loan;
    let what = if loan {
        format!(
            "{club} veut emprunter {who} et paierait {} par semaine",
            money(b.wage.into())
        )
    } else {
        format!("{club} offre {} pour {who}", money(b.fee.into()))
    };
    let mut blocks = vec![
        Block::Lines(vec![
            Cell::new(what)
                .tone(Tone::Accent)
                .open(Screen::Player(b.person)),
            Cell::new(format!(
                "{} ; réponse avant le {}",
                short_of(eye, b.person),
                short(b.until)
            ))
            .tone(Tone::Muted),
        ]),
        Block::Acts(answers(b.club, b.person)),
    ];
    if !loan {
        blocks.push(Block::Form(Form {
            title: "Demander plus".into(),
            fields: vec![Field {
                label: "Prix".into(),
                value: i64::from(b.fee) * 6 / 5,
                min: b.fee.into(),
                max: u32::MAX.into(),
                unit: Unit::Money,
            }],
            submit: "Répondre".into(),
            make: Make::Ask(b.club, b.person),
            blocked: None,
        }));
    }
    blocks
}

/// An offer another human has still to answer.
fn sent_text(eye: &Eye, b: &Bid) -> Cell {
    let what = match b.kind {
        ContractKind::Loan => "un prêt".into(),
        ContractKind::Permanent => money(b.fee.into()),
    };
    let who = eye.who(b.person);
    Cell {
        text: format!("{} : {what}, réponse avant le {}", who.text, short(b.until)),
        ..who
    }
}

pub(super) fn market(eye: &Eye, manager: usize, club: ClubId) -> Page {
    let w = eye.w;
    let m = &w.managers[manager];
    let nation = eye.nation_of(club);
    let window = transfer_window(w, nation, eye.today);
    let from = w.nations[nation.index()].transfers_from;
    let note = match (window, from.filter(|day| *day > eye.today)) {
        (Some((_, end)), _) => format!("Marché ouvert jusqu'au {}", short(end)),
        (None, Some(day)) => format!(
            "Marché fermé jusqu'au {} : cet effectif est déjà celui de ce jour",
            short(day)
        ),
        (None, None) => "Marché fermé : joueurs libres et fins de contrat seulement".into(),
    };
    let a = w.account(club);
    let who = Choice {
        label: "Recrutement".into(),
        options: vec![
            Act::send("le directeur sportif s'en charge", Intent::Recruit(false)),
            Act::send("je décide", Intent::Recruit(true)),
        ],
        chosen: m.recruits.into(),
        hint: "Achats, ventes, prêts et prolongations".into(),
    };
    let mut left = vec![
        Block::Choices(vec![who]),
        Block::facts(vec![
            ("Budget de transferts", money(a.transfer_budget).into()),
            (
                "Budget salarial",
                format!("{} par semaine", money(a.wage_budget)).into(),
            ),
        ]),
        Block::Acts(vec![
            Act::open("Chercher un joueur", Screen::Search(Search::default())),
            Act::open("Vos recruteurs", Screen::Scouts(None)),
        ]),
        heading("Offres reçues"),
    ];
    if m.bids.is_empty() {
        left.push(Block::Lines(vec![
            Cell::new("Aucune offre en attente").tone(Tone::Muted),
        ]));
    }
    for b in &m.bids {
        left.extend(bid_blocks(eye, b));
    }
    let sent = (w.managers.iter().flat_map(|m| &m.bids)).filter(|b| b.club == club);
    let sent: Vec<Cell> = sent.map(|b| sent_text(eye, b)).collect();
    if !sent.is_empty() {
        left.extend([heading("Offres envoyées"), Block::Lines(sent)]);
    }
    if !m.listed.is_empty() {
        let listed = m.listed.iter().map(|l| {
            let how = l
                .price
                .map_or("en prêt".into(), |p| format!("à {}", money(p.into())));
            let who = eye.who(l.person);
            Cell {
                text: format!("{} : {how}", who.text),
                ..who
            }
        });
        left.extend([
            heading("Proposés aux autres clubs"),
            Block::Lines(listed.collect()),
        ]);
    }
    let rows = (w.talks.iter().rev()).filter(|t| t.club == club).map(|t| {
        vec![
            Cell::num(t.on.days(), short(t.on)),
            eye.who(t.person),
            end_text(t.end).into(),
        ]
    });
    let talks = Table {
        name: "talks".into(),
        columns: vec![
            Column::text("Le"),
            Column::text("Joueur"),
            Column::text("Résultat"),
        ],
        rows: rows.collect(),
        marked: Vec::new(),
    };
    let right = vec![
        heading("Discussions récentes"),
        Block::Table(talks),
        heading("Mouvements depuis un an"),
        Block::Table(move_table(eye, club)),
    ];
    Page::new("Transferts", note, vec![Block::Columns(vec![left, right])])
}

pub(super) fn move_table(eye: &Eye, club: ClubId) -> Table {
    let w = eye.w;
    let [arrivals, departures] = moves(w, club);
    let row = |sense: &'static str| {
        move |(on, person, text): (ofm_core::Date, PersonId, String)| {
            let at = w.persons[person.index()].best_position();
            vec![
                Cell::num(on.days(), short(on)),
                Cell::new(sense),
                place_cell(at),
                eye.who(person),
                text.into(),
            ]
        }
    };
    let mut rows: Vec<Vec<Cell>> = (arrivals.into_iter().map(row("arrivée")))
        .chain(departures.into_iter().map(row("départ")))
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r[0].key));
    Table {
        name: "moves".into(),
        columns: vec![
            Column::text("Le"),
            Column::text(""),
            Column::text("Poste"),
            Column::text("Joueur"),
            Column::text("Détail"),
        ],
        rows,
        marked: Vec::new(),
    }
}

pub(super) fn search(eye: &Eye, s: &Search) -> Page {
    let (w, today) = (eye.w, eye.today);
    let with = |change: &dyn Fn(&mut Search)| {
        let mut next = s.clone();
        change(&mut next);
        Screen::Search(next)
    };
    let positions = std::iter::once(None).chain(Position::ALL.map(Some));
    let ages = [None, Some(19), Some(21), Some(23), Some(26), Some(30)];
    let levels = [0, 60, 80, 100, 110, 120, 130, 140, 150, 160];
    let kinds = [
        (Which::All, "tous"),
        (Which::Free, "sans club"),
        (Which::Ending, "en fin de contrat"),
        (Which::Leaving, "veulent partir"),
        (Which::Seen, "vus par vos recruteurs"),
    ];
    let filters = vec![
        Choice {
            label: "Poste".into(),
            chosen: s.position.map_or(0, |p| p as usize + 1),
            options: positions
                .map(|p| {
                    let label = p.map_or("tous", position_text);
                    Act::open(label, with(&|s| s.position = p))
                })
                .collect(),
            hint: String::new(),
        },
        Choice {
            label: "Âge".into(),
            chosen: ages.iter().position(|a| *a == s.age).unwrap_or(0),
            options: (ages.iter())
                .map(|&a| {
                    let label = a.map_or("tous".into(), |a| format!("{a} ans au plus"));
                    Act::open(label, with(&|s| s.age = a))
                })
                .collect(),
            hint: String::new(),
        },
        Choice {
            label: "Niveau".into(),
            chosen: levels.iter().position(|l| *l == s.level).unwrap_or(0),
            options: (levels.iter())
                .map(|&l| {
                    let label = match l {
                        0 => "tous".into(),
                        l => format!("{} au moins", l / 10),
                    };
                    Act::open(label, with(&|s| s.level = l))
                })
                .collect(),
            hint: String::new(),
        },
        Choice {
            label: "Situation".into(),
            chosen: kinds.iter().position(|k| k.0 == s.which).unwrap_or(0),
            options: (kinds.iter())
                .map(|&(k, label)| Act::open(label, with(&|s| s.which = k)))
                .collect(),
            hint: String::new(),
        },
    ];

    let (found, all) = matching(eye, s);
    let rows = found.iter().map(|&p| {
        let of = &w.persons[p.index()];
        let contract = w.owner_contract(p, today);
        let seen = eye.judge.of(p);
        vec![
            place_cell(of.best_position()),
            eye.who(p),
            Cell::count(of.birth.age_on(today)),
            seen_level(&seen),
            known_cell(&seen),
            contract.map_or(Cell::new("sans club").tone(Tone::Fair), |c| {
                eye.club(w.club_of(c))
            }),
            eye.nation_name(of.nation).into(),
            seen_value(eye, p, &seen),
            contract.map_or("".into(), |c| {
                seen_wage(&seen, w.contracts[c.index()].weekly_wage)
            }),
            contract.map_or("".into(), |c| {
                let end = w.contracts[c.index()].end;
                Cell::num(end.days(), short(end))
            }),
        ]
    });
    let table = Table {
        name: "search".into(),
        columns: vec![
            Column::text("Poste"),
            Column::text("Joueur"),
            Column::number("Âge"),
            Column::number("Niveau"),
            Column::number("Connu").hint("Ce que votre club sait de lui"),
            Column::text("Club"),
            Column::text("Nationalité"),
            Column::number("Valeur"),
            Column::number("Salaire"),
            Column::number("Contrat"),
        ],
        rows: rows.collect(),
        marked: Vec::new(),
    };
    let mut blocks = vec![Block::Look(s.clone()), Block::Choices(filters)];
    let clubs = clubs_named(eye, &s.text);
    if !clubs.is_empty() {
        let cells = clubs.into_iter().map(|c| {
            let cell = eye.club(c);
            let nation = eye.nation_name(eye.nation_of(c));
            Cell {
                text: format!("{} ({nation})", cell.text),
                ..cell
            }
        });
        blocks.extend([heading("Clubs"), Block::Lines(cells.collect())]);
    }
    blocks.push(Block::Table(table));
    let note = match all {
        0 => "Aucun joueur".into(),
        n if n > SHOWN => {
            let about = if s.level > 0 { "environ " } else { "" };
            format!("{about}{n} joueurs, les {SHOWN} meilleurs affichés")
        }
        1 => "1 joueur".into(),
        n => format!("{n} joueurs"),
    };
    Page::new("Recherche", note, blocks)
}

fn clubs_named(eye: &Eye, text: &str) -> Vec<ClubId> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return Vec::new();
    }
    (0..eye.w.clubs.len())
        .map(ClubId::from_index)
        .filter(|c| club_name(eye.w, *c).to_lowercase().contains(&wanted))
        .take(12)
        .collect()
}

/// The best players a search finds, and how many there are, more or less when a level is asked for.
fn matching(eye: &Eye, s: &Search) -> (Vec<PersonId>, usize) {
    let (w, today) = (eye.w, eye.today);
    let wanted = s.text.trim().to_lowercase();
    // the same few thousand names come back all the time: each is compared once
    let words: Vec<&str> = wanted.split_whitespace().collect();
    let names = || w.names.as_slice().iter();
    let named: Vec<Vec<bool>> = (words.iter())
        .map(|word| names().map(|n| n.to_lowercase().contains(word)).collect())
        .collect();
    let (y, m, d) = today.ymd();
    let born_after = s.age.map(|a| {
        let y = y - i32::from(a) - 1;
        ofm_core::Date::from_ymd(y, m, d.min(28)).expect("a day every month has")
    });
    // no club is further from the truth: most players need not be judged to know that they are
    // not among the best, or that they are good enough
    let (far, least) = (w.rules.scouting.margin.at(0) as i32, i32::from(s.level));
    let mut found: Vec<(i32, PersonId)> = Vec::new();
    for (i, p) in w.persons.iter().enumerate() {
        let fits = p.is_player()
            && s.position.is_none_or(|at| p.positions[at as usize] >= 15)
            && born_after.is_none_or(|d| p.birth > d)
            && named
                .iter()
                .all(|n| n[p.first_name.index()] || n[p.last_name.index()]);
        if !fits {
            continue;
        }
        let (person, ability) = (PersonId::from_index(i), p.ability(&w.rules));
        if ability + far < least {
            continue;
        }
        let ok = match s.which {
            Which::All => true,
            Which::Free => w.owner_contract(person, today).is_none(),
            Which::Ending => (w.owner_contract(person, today)).is_some_and(|c| {
                let end = w.contracts[c.index()].end.days() - today.days();
                end < 200 && w.next_contract(person, today).is_none()
            }),
            Which::Leaving => w.has_episode(person, Cause::WantsAway),
            Which::Seen => eye
                .reports()
                .binary_search_by_key(&person, |r| r.person)
                .is_ok(),
        };
        if ok {
            found.push((-ability, person));
        }
    }
    let cut = if found.len() > SHOWN {
        -found.select_nth_unstable(SHOWN - 1).1.0 - 2 * far
    } else {
        i32::MIN
    };
    // those are only counted, by what they are worth: as many are taken for better as for worse
    let below = |(level, _): &(i32, PersonId)| -level < cut && -level >= least;
    let below = found.iter().filter(|f| below(f)).count();
    found.retain_mut(|(level, person)| {
        let near = -*level >= cut;
        if near {
            *level = -eye.judge.level(*person);
        }
        near && -*level >= least
    });
    let all = found.len() + below;
    if found.len() > SHOWN {
        found.select_nth_unstable(SHOWN);
        found.truncate(SHOWN);
    }
    found.sort_unstable();
    (found.into_iter().map(|(_, p)| p).collect(), all)
}
