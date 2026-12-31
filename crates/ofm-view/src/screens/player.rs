//! A player: who he is, how he is, what he thinks, and what can be done about him.

use std::collections::BTreeMap;

use ofm_rules::Family;
use ofm_sim::{
    Barrier, Intent, Reply, Say, Status, Way, energy_at, expected_return, extension, injury_risk,
    load_at, mind, player_value, progress, quote, release_cost,
};
use ofm_world::{Cause, ClauseKind, ContractKind, Foot, PersonId, Position, TeamKind};

use super::team::{focus_choice, seen_level, seen_potential, seen_value, seen_wage, trend_cell};
use super::{Eye, Page, grade, heading, lines, short};
use crate::life::{mood_reasons, reasons_text, recent_text, standing_text, trust_reasons};
use crate::market::{clauses_text, club_name, money};
use crate::matches::{absence, hundredths, person_name, position_text};
use crate::person::{attr_text, family_text, is_keeper, level_text, progress_lines, rhythm_text};
use crate::season_label;
use crate::view::{Act, Bar, Block, Cell, Column, Field, Form, Make, Screen, Table, Tone, Unit};

pub(super) fn status_text(place: Status) -> &'static str {
    match place {
        Status::Surplus => "en trop",
        Status::Rotation => "remplaçant",
        Status::Key => "titulaire",
    }
}

fn money_field(label: &'static str, value: i64) -> Field {
    let value = value.max(0);
    Field {
        label: label.into(),
        value,
        min: 0,
        max: i64::from(u32::MAX),
        unit: Unit::Money,
    }
}

fn seasons_field(most: u8) -> Field {
    Field {
        label: "Saisons".into(),
        value: i64::from(most.min(3)),
        min: 1,
        max: most.into(),
        unit: Unit::Seasons,
    }
}

pub(super) fn player(eye: &Eye, person: PersonId) -> Page {
    let (w, today) = (eye.w, eye.today);
    let p = &w.persons[person.index()];
    let name = person_name(w, person);
    let age = p.birth.age_on(today);
    if !p.is_player() {
        let note = format!("{age} ans, {}", eye.nation_name(p.nation));
        let blocks = vec![
            lines(["Il ne joue pas, ou plus.".to_owned()]),
            career(eye, person),
        ];
        return Page::new(name, note, blocks);
    }
    let keeper = is_keeper(w, person);
    let seen = eye.judge.of(person);
    // his own, on loan or not: the others keep how theirs are to themselves
    let known = seen.margin == 0;
    let owner = w.owner_contract(person, today);
    let loan = w.loan_of(person, today);

    let foot = match p.foot {
        Foot::Left => "gaucher",
        Foot::Right => "droitier",
        Foot::Both => "deux pieds",
    };
    let also: Vec<&str> = (Position::ALL.into_iter())
        .filter(|&at| p.positions[at as usize] >= 15 && at != p.best_position())
        .map(position_text)
        .collect();
    let mut who = vec![
        ("Né le", Cell::new(short(p.birth))),
        (
            "Gabarit",
            Cell::new(format!("{} cm, {} kg, {foot}", p.height_cm, p.weight_kg)),
        ),
        ("Poste", position_text(p.best_position()).into()),
    ];
    if !also.is_empty() {
        who.push(("Joue aussi", also.join(", ").into()));
    }
    who.extend([
        (
            "Niveau",
            seen_level(&seen).hint("Sur 20, à son meilleur poste"),
        ),
        (
            "Potentiel",
            seen_potential(&seen).hint("Ce que les clubs en pensent, avec leur marge d'erreur"),
        ),
    ]);
    if known {
        who.push(("Progression", trend_cell(eye, person)));
    }
    who.push(("Valeur", seen_value(eye, person, &seen)));
    match owner {
        Some(id) => {
            let c = &w.contracts[id.index()];
            who.push(("Club", eye.club(w.club_of(id))));
            if let Some(loan) = loan {
                who.push(("Prêté à", eye.club(w.club_of(loan))));
            }
            let wage = seen_wage(&seen, c.weekly_wage);
            who.push(("Salaire", format!("{} par semaine", wage.text).into()));
            who.push(("Contrat", format!("jusqu'au {}", short(c.end)).into()));
            let clauses = clauses_text(w, id);
            if let Some(text) = clauses.strip_prefix(", ") {
                who.push(("Clauses", text.into()));
            }
            if let Some(next) = w.next_contract(person, today) {
                who.push(("Ensuite", eye.club(w.club_of(next))));
            }
        }
        None => who.push(("Club", Cell::new("sans club").tone(Tone::Fair))),
    }

    who.push(("Nation", eye.nation(p.nation)));
    who.extend(super::nation::caps(eye, person).map(|c| ("Sélection", c)));

    let mut state = Vec::new();
    if known {
        let form = i32::from(energy_at(p, today, &w.rules) / 10);
        let risk = i32::from(injury_risk(w, person));
        let load = load_at(p, today, &w.rules.development.load);
        state.extend([
            (
                "Forme",
                Cell::new(format!("{form} %")).tone(grade(form, 80, 92)),
            ),
            (
                "Fatigue",
                Cell::new(hundredths(load.into())).hint(
                    "Matchs joués ces dernières semaines, les plus récents comptant davantage",
                ),
            ),
            (
                "Risque de blessure",
                Cell::new(format!("{risk} % de la normale")).tone(match risk {
                    ..121 => Tone::Plain,
                    121..160 => Tone::Fair,
                    _ => Tone::Bad,
                }),
            ),
        ]);
    } else if w.has_episode(person, Cause::WantsAway) {
        state.push((
            "Avenir",
            Cell::new("veut quitter son club").tone(Tone::Accent),
        ));
    }
    let absent = absence(w, person);
    if !absent.is_empty() {
        state.push(("Absent", Cell::new(absent).tone(Tone::Bad)));
    } else if let (Some(row), None) = (p.last_ailment(), expected_return(w, person)) {
        let ailment = &w.rules.matches.ailments[row];
        let text = format!("{}, de retour le {}", ailment.name, short(p.fit_from));
        state.push(("Dernière blessure", text.into()));
    }
    if state.is_empty() {
        state.push(("Absent", "non".into()));
    }

    let mut left = vec![
        heading("Identité"),
        Block::facts(who),
        heading("État"),
        Block::facts(state),
    ];
    if let Some(m) = mind(w, person).filter(|_| known) {
        let facts =
            vec![
                (
                    "Moral",
                    Cell::new(format!("{} sur 100, tend vers {}", p.mood, m.mood_target))
                        .tone(grade(p.mood.into(), 40, 60)),
                ),
                ("Pourquoi", reasons_text(&mood_reasons(&m)).into()),
                (
                    "Confiance",
                    Cell::new(format!("{} sur 100, tend vers {}", p.trust, m.trust_target))
                        .tone(grade(p.trust.into(), 40, 60))
                        .hint("Envers son entraîneur"),
                ),
                ("Pourquoi", reasons_text(&trust_reasons(&m)).into()),
                (
                    "Temps de jeu",
                    format!("{} % des minutes, en attend {} %", m.share, m.expected).into(),
                ),
            ];
        left.extend([heading("Tête"), Block::facts(facts)]);
        let standing = standing_text(w, person);
        let more = standing.strip_prefix(" ; ").map(str::to_owned);
        left.push(lines(more.into_iter().chain(recent_text(w, person))));
    }

    let mut middle = Vec::new();
    for family in Family::ALL {
        if family == Family::Goalkeeping && !keeper {
            continue;
        }
        let bars = (family.attrs().iter()).map(|&a| {
            let (low, high) = seen.attr(p, a);
            let (sure, value) = (i32::from(low), i32::from(high));
            Bar {
                label: attr_text(a).into(),
                value,
                sure,
                max: 20,
                text: if sure == value {
                    value.to_string()
                } else {
                    format!("{sure}–{value}")
                },
                tone: grade((sure + value) / 2, 8, 14),
                hint: String::new(),
            }
        });
        let mut title = family_text(family).to_owned();
        title[..1].make_ascii_uppercase();
        middle.extend([heading(title), Block::Bars(bars.collect())]);
    }

    let mut right = Vec::new();
    if !known {
        right.extend(super::scouts::report(eye, person, &seen));
    }
    right.extend(deal_blocks(eye, person));
    let note = format!(
        "{} · {age} ans · {} · {}",
        position_text(p.best_position()),
        eye.nation_name(p.nation),
        (loan.or(owner)).map_or("sans club", |c| club_name(w, w.club_of(c)))
    );
    let mut blocks = vec![
        Block::Columns(vec![left, middle, right]),
        career(eye, person),
    ];
    if known {
        let mut why = progress_lines(&progress(w, person), keeper);
        why.push(rhythm_text(w, person).into());
        blocks.extend([heading("Pourquoi il progresse ou recule"), lines(why)]);
    }
    Page::new(name, note, blocks)
}

fn deal_blocks(eye: &Eye, person: PersonId) -> Vec<Block> {
    let (w, today) = (eye.w, eye.today);
    let (Some(club), Some(manager)) = (eye.club, eye.manager) else {
        return Vec::new();
    };
    let m = &w.managers[manager];
    let owner = w
        .owner_contract(person, today)
        .filter(|c| w.club_of(*c) == club);
    let borrowed = w.loan_of(person, today).filter(|c| w.club_of(*c) == club);
    let mut out = Vec::new();
    let team = w.senior_team(club);
    if w.squad_at(team, today).any(|p| p == person) {
        let talk = |label: &str, say| {
            Act::send(
                label,
                Intent::Talk {
                    player: person,
                    say,
                },
            )
        };
        let aside = if w.has_episode(person, Cause::SetAside) {
            Act::send("Le réintégrer", Intent::TakeBack(person))
        } else {
            Act::send("L'écarter du groupe", Intent::SetAside(person))
                .hint("Il s'entraîne à part et ne joue plus ; ses proches le prennent mal")
                .confirm("L'écarter du groupe ? Lui et ses proches le prendront mal.")
        };
        out.extend([
            heading("Lui parler"),
            Block::Acts(vec![
                talk("Le féliciter", Say::Praise).hint("Juste après un bon match, c'est mérité"),
                talk("Le critiquer", Say::Criticise),
                talk("Le rassurer", Say::Reassure),
                talk("Promettre du temps de jeu", Say::PromiseTime)
                    .hint("Une promesse rompue coûte plus qu'elle n'a rapporté"),
                talk("Promettre un départ", Say::PromiseExit),
                aside,
            ]),
        ]);
        if !is_keeper(w, person) {
            out.push(Block::Choices(vec![focus_choice(eye, person)]));
        }
    }

    if owner.is_none() && borrowed.is_none() || borrowed.is_some() {
        if let Some(loan) = borrowed {
            let price = (w.clauses_of(loan).iter()).find_map(|c| match c.kind {
                ClauseKind::Option(price) => Some(price),
                _ => None,
            });
            if let Some(price) = price {
                let yes = m.options.contains(&person);
                let label = if yes {
                    "Ne plus l'acheter à la fin du prêt".to_owned()
                } else {
                    format!("L'acheter à la fin du prêt pour {}", money(price.into()))
                };
                let act = Act::send(
                    label,
                    Intent::TakeUp {
                        player: person,
                        yes: !yes,
                    },
                );
                out.extend([heading("Option d'achat"), Block::Acts(vec![act])]);
            }
            return out;
        }
        out.push(heading("Le recruter"));
        if !m.recruits {
            out.push(leave_to_club());
            return out;
        }
        let seen = eye.judge.of(person);
        match quote(w, club, person) {
            Err(barrier) => out.push(refusal(barrier)),
            Ok(q) => {
                let mut facts = vec![
                    (
                        "Salaire attendu",
                        Cell::new(money(q.wage)).hint("Ce qu'il a en tête ; il peut accepter moins pour un meilleur club ou plus de temps de jeu"),
                    ),
                    ("Marge salariale", money(q.room).into()),
                    ("Chez nous", status_text(q.place).into()),
                    ("Arrivée", short(q.start).into()),
                ];
                let budget = w.account(club).transfer_budget;
                facts.push(("Budget", money(budget).into()));
                if q.way == Way::Now {
                    let price = q
                        .price
                        .map_or("pas à vendre".into(), |p| Cell::new(money(p)));
                    let guess =
                        "Une estimation : son club ne donne son prix qu'en réponse à une offre";
                    let price = match q.told {
                        true => ("Prix demandé", price),
                        false => ("Prix estimé", price.hint(guess)),
                    };
                    facts.insert(0, price);
                }
                if q.human {
                    let theirs = w.owner_contract(person, today);
                    let coach = theirs.and_then(|c| w.manager_of(w.club_of(c)));
                    let coach = coach.map(|m| person_name(w, w.managers[m].person));
                    let days = w.rules.market.human.days;
                    let text = format!(
                        "à {}, sous {days} jours",
                        coach.unwrap_or("son entraîneur".into())
                    );
                    facts.push(("Réponse", text.into()));
                }
                out.push(Block::facts(facts));
                match (q.way, q.price) {
                    (Way::Now, Some(price)) => out.push(Block::Form(Form {
                        title: "Acheter".into(),
                        fields: vec![
                            money_field("Indemnité", price),
                            money_field("Salaire", q.wage),
                            seasons_field(q.seasons),
                        ],
                        submit: "Faire une offre".into(),
                        make: Make::Buy(person),
                        blocked: None,
                    })),
                    (Way::Now, None) => {}
                    (way, _) => out.push(Block::Form(Form {
                        title: if way == Way::Free {
                            "Joueur libre".into()
                        } else {
                            "En fin de contrat : le signer pour la suite".into()
                        },
                        fields: vec![money_field("Salaire", q.wage), seasons_field(q.seasons)],
                        submit: "Lui faire une offre".into(),
                        make: Make::Sign(person),
                        blocked: None,
                    })),
                }
                if q.loan {
                    let paid = w
                        .owner_contract(person, today)
                        .map_or(0, |c| w.contracts[c.index()].weekly_wage);
                    out.push(Block::Form(Form {
                        title: "L'emprunter jusqu'à la fin de la saison".into(),
                        fields: vec![money_field("Part du salaire", seen.amount(paid.into()))],
                        submit: "Demander un prêt".into(),
                        make: Make::Borrow(person),
                        blocked: None,
                    }));
                }
            }
        }
        return out;
    }

    let Some(id) = owner else { return out };
    out.push(heading("Contrat et départ"));
    if !m.recruits {
        out.push(leave_to_club());
        return out;
    }
    for b in m.bids.iter().filter(|b| b.person == person) {
        out.extend(super::market::bid_blocks(eye, b));
    }
    match extension(w, club, person) {
        Ok((wage, most)) => out.push(Block::Form(Form {
            title: "Prolonger, en plus de cette saison".into(),
            fields: vec![money_field("Salaire", wage), seasons_field(most)],
            submit: "Proposer".into(),
            make: Make::Extend(person),
            blocked: None,
        })),
        Err(barrier) => out.push(refusal(barrier)),
    }
    let c = &w.contracts[id.index()];
    if w.teams[c.team.index()].kind != TeamKind::Senior || c.kind == ContractKind::Loan {
        return out;
    }
    let listed = m.listed.iter().find(|l| l.person == person);
    let mut acts = Vec::new();
    match listed {
        Some(l) => {
            let how = l
                .price
                .map_or("pour un prêt".into(), |p| format!("à {}", money(p.into())));
            out.push(lines([format!("Proposé aux autres clubs {how}")]));
            acts.push(Act::send("Le retirer de la liste", Intent::Unlist(person)));
        }
        None => {
            out.push(Block::Form(Form {
                title: "Le mettre en vente".into(),
                fields: vec![money_field("Prix", player_value(w, person, today))],
                submit: "Mettre en vente".into(),
                make: Make::List(person),
                blocked: None,
            }));
            let intent = Intent::List {
                player: person,
                price: None,
            };
            acts.push(Act::send("Proposer en prêt", intent));
        }
    }
    let cost = money(release_cost(w, id));
    acts.push(
        Act::send("Rompre son contrat", Intent::Release(person))
            .hint(format!("Il part libre ; indemnité : {cost}"))
            .confirm(format!(
                "Rompre son contrat ? Il part libre et touche {cost}."
            )),
    );
    out.push(Block::Acts(acts));
    out
}

fn refusal(barrier: Barrier) -> Block {
    let mut text = barrier.to_string();
    let first = text.chars().next().map_or(0, char::len_utf8);
    let capital = text[..first].to_uppercase();
    text.replace_range(..first, &capital);
    Block::Lines(vec![Cell::new(text).tone(Tone::Muted)])
}

fn leave_to_club() -> Block {
    let why = "Votre directeur sportif s'occupe des transferts et des contrats";
    Block::Lines(vec![Cell::new(why).open(Screen::Market)])
}

fn career(eye: &Eye, person: PersonId) -> Block {
    let w = eye.w;
    let mut rows = BTreeMap::new();
    for s in w.club_seasons_of(person) {
        let season = &w.seasons[w.editions[s.edition.index()].season.index()];
        let row = (rows.entry((season.start, s.team)))
            .or_insert_with(|| (season_label(season), [0u32; 5]));
        let own = [
            s.matches.into(),
            s.minutes.into(),
            s.goals.into(),
            s.assists.into(),
            s.ratings,
        ];
        row.1.iter_mut().zip(own).for_each(|(sum, n)| *sum += n);
    }
    let rows = rows.into_iter().rev();
    let rows = rows.map(
        |((start, team), (season, [matches, minutes, goals, assists, ratings]))| {
            let rating = (ratings / matches.max(1)) as i32;
            vec![
                Cell::num(start.days(), season),
                eye.club(w.teams[team.index()].club()),
                Cell::count(matches),
                Cell::count(minutes),
                Cell::count(goals),
                Cell::count(assists),
                Cell::num(rating, hundredths(rating)).tone(grade(rating, 620, 700)),
            ]
        },
    );
    Block::Table(Table {
        name: "career".into(),
        columns: vec![
            Column::text("Saison"),
            Column::text("Club"),
            Column::number("Matchs"),
            Column::number("Minutes"),
            Column::number("Buts"),
            Column::number("Passes"),
            Column::number("Note"),
        ],
        rows: rows.collect(),
        marked: Vec::new(),
    })
}

/// Shown when a club asks about a player: what he is worth to compare with the offer.
pub(super) fn short_of(eye: &Eye, person: PersonId) -> String {
    let p = &eye.w.persons[person.index()];
    format!(
        "{}, {} ans, niveau {}, valeur {}",
        position_text(p.best_position()),
        p.birth.age_on(eye.today),
        level_text(p.ability(&eye.w.rules)),
        money(player_value(eye.w, person, eye.today))
    )
}

/// The two plain answers to an offer.
pub(super) fn answers(club: ofm_world::ClubId, player: PersonId) -> Vec<Act> {
    let answer = |label: &str, reply| {
        Act::send(
            label,
            Intent::Reply {
                club,
                player,
                reply,
            },
        )
    };
    vec![
        answer("Accepter", Reply::Accept).confirm("Accepter cette offre ? Il part demain."),
        answer("Refuser", Reply::Refuse).hint(
            "Un joueur qui veut partir, ou à qui un bien meilleur club fait signe, le vit mal",
        ),
    ]
}
