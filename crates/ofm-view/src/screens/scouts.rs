//! His scouts: where they are, whom they follow, what they have seen.

use ofm_rules::Position;
use ofm_sim::{Intent, Judgement, Refusal, means, places};
use ofm_world::{Brief, ClubId, CompetitionId, CompetitionKind, Job, NationId, PersonId, Role};

use super::player::status_text;
use super::team::{place_cell, seen_level, seen_potential, seen_value};
use super::{Eye, Page, grade, heading, lines, short};
use crate::life::brief_text;
use crate::matches::position_text;
use crate::name_of;
use crate::view::{Act, Block, Cell, Choice, Column, Screen, Search, Table, Tone, Which};

/// Reports shown, the latest first.
const SHOWN: usize = 100;
/// Weeks a mission may last.
const WEEKS: [u8; 4] = [4, 8, 16, 32];

/// What his club knows of a player, in per cent.
pub(super) fn known_cell(j: &Judgement) -> Cell {
    let part = (j.known / 10) as i32;
    Cell::num(part, format!("{part} %")).tone(grade(part, 40, 75))
}

/// Why no other player can be followed, or no other scout sent.
fn busy(eye: &Eye, manager: usize, club: ClubId, more: usize) -> Option<String> {
    let followed = eye.w.managers[manager].followed.len();
    let full = followed + more > means(eye.w, manager, club).places;
    full.then(|| Refusal::NoScout.to_string())
}

/// On the page of a player of another club.
pub(super) fn report(eye: &Eye, person: PersonId, seen: &Judgement) -> Vec<Block> {
    let (Some(club), Some(manager)) = (eye.club, eye.manager) else {
        return Vec::new();
    };
    let row = eye.reports().binary_search_by_key(&person, |r| r.person);
    let visits = match row.map(|row| &eye.reports()[row]) {
        Ok(r) if r.seen == 1 => format!("un match, vers le {}", short(r.on)),
        Ok(r) => format!("{} matchs, le dernier vers le {}", r.seen, short(r.on)),
        Err(_) => "jamais".into(),
    };
    let (worst, best) = places(eye.w, club, person, seen.range());
    let place = if worst == best {
        format!("{}, sans hésiter", status_text(best))
    } else {
        format!(
            "{} au pire, {} au mieux",
            status_text(worst),
            status_text(best)
        )
    };
    let act = if eye.w.managers[manager].followed.contains(&person) {
        Act::send("Ne plus le suivre", Intent::Unfollow(person))
    } else {
        Act::send("Le faire suivre", Intent::Follow(person))
            .hint("Vu une fois par semaine, s'il joue")
            .blocked(busy(eye, manager, club, 1))
    };
    vec![
        heading("Vos recruteurs"),
        Block::facts(vec![
            ("Connu", known_cell(seen)),
            ("Vu", visits.into()),
            ("Avis", place.into()),
        ]),
        Block::Acts(vec![act]),
    ]
}

/// A league first: that is where players are found.
fn first_of(eye: &Eye, nation: Option<NationId>) -> Option<CompetitionId> {
    grounds(eye, nation).first().copied()
}

/// The competitions a scout can be sent to, the leagues first.
fn grounds(eye: &Eye, nation: Option<NationId>) -> Vec<CompetitionId> {
    let w = eye.w;
    let of = |c: &CompetitionId| &w.competitions[c.index()];
    let mut all: Vec<CompetitionId> = match nation {
        Some(n) => w.competitions_of(n).to_vec(),
        None => (0..w.competitions.len())
            .map(CompetitionId::from_index)
            .filter(|c| of(c).nation.is_none())
            .collect(),
    };
    all.retain(|c| {
        use CompetitionKind::{Continental, Cup, League};
        matches!(of(c).kind, League | Cup | Continental)
    });
    all.sort_by_key(|c| (of(c).kind != CompetitionKind::League, of(c).tier, *c));
    all
}

fn choices(eye: &Eye, brief: Brief) -> Block {
    let w = eye.w;
    let go = |label: &str, brief: Brief| Act::open(label, Screen::Scouts(Some(brief)));
    let here = w.competitions[brief.competition.index()].nation;
    let mut nations: Vec<(Option<NationId>, &str)> = (0..w.nations.len())
        .map(NationId::from_index)
        .map(|n| (Some(n), eye.nation_name(n)))
        .collect();
    nations.sort_by_key(|(n, name)| (*name, *n));
    nations.insert(0, (None, "tout le continent"));
    let nations: Vec<_> = (nations.into_iter())
        .filter_map(|(n, name)| Some((n, name, first_of(eye, n)?)))
        .collect();
    let there = grounds(eye, here);
    let positions = std::iter::once(None).chain(Position::ALL.map(Some));
    let ages = [None, Some(18), Some(21), Some(23), Some(26), Some(30)];
    let choice = |label: &str, chosen: Option<usize>, options, hint: &str| Choice {
        label: label.into(),
        chosen: chosen.unwrap_or(0),
        options,
        hint: hint.into(),
    };
    Block::Choices(vec![
        choice(
            "Pays",
            nations.iter().position(|n| n.0 == here),
            (nations.iter())
                .map(|&(_, name, competition)| {
                    go(
                        name,
                        Brief {
                            competition,
                            ..brief
                        },
                    )
                })
                .collect(),
            "",
        ),
        choice(
            "Compétition",
            there.iter().position(|c| *c == brief.competition),
            (there.iter())
                .map(|&competition| {
                    let name = name_of(w, w.competitions[competition.index()].name);
                    go(
                        name,
                        Brief {
                            competition,
                            ..brief
                        },
                    )
                })
                .collect(),
            "",
        ),
        choice(
            "Poste",
            brief.position.map(|p| p as usize + 1),
            positions
                .map(|position| {
                    let label = position.map_or("tous", position_text);
                    go(label, Brief { position, ..brief })
                })
                .collect(),
            "Moins il regarde de joueurs à la fois, mieux il les voit",
        ),
        choice(
            "Âge",
            ages.iter().position(|a| *a == brief.age),
            (ages.iter())
                .map(|&age| {
                    let label = age.map_or("tous".into(), |a| format!("{a} ans au plus"));
                    go(&label, Brief { age, ..brief })
                })
                .collect(),
            "",
        ),
        choice(
            "Durée",
            WEEKS.iter().position(|n| *n == brief.weeks),
            (WEEKS.iter())
                .map(|&weeks| go(&format!("{weeks} semaines"), Brief { weeks, ..brief }))
                .collect(),
            "En semaines de matchs",
        ),
    ])
}

pub(super) fn scouts(eye: &Eye, manager: usize, club: ClubId, brief: Option<Brief>) -> Page {
    let w = eye.w;
    let (m, now) = (&w.managers[manager], means(w, manager, club));
    let senior = w.senior_team(club);
    let head = (w.contracts_of_team(senior).iter())
        .map(|c| &w.contracts[c.index()])
        .filter(|c| c.start <= eye.today && eye.today <= c.end)
        .map(|c| c.person)
        .find(|p| w.persons[p.index()].role == Role::Staff(Job::HeadScout));
    let head = head.map_or(Cell::new("personne").tone(Tone::Bad), |p| {
        let skill = w.persons[p.index()].skill;
        let who = crate::matches::person_name(w, p);
        Cell::new(format!("{who}, compétence {skill}"))
    });
    let mut left = vec![Block::facts(vec![
        ("Responsable", head),
        (
            "Recruteurs",
            Cell::new(format!("{}, dont {} en mission", now.scouts, now.away))
                .hint("Leur nombre suit la réputation du club"),
        ),
        (
            "Joueurs suivis",
            Cell::new(format!("{} sur {} possibles", m.followed.len(), now.places)).hint(
                "Un recruteur qui n'est pas en mission en suit quelques-uns, une fois par semaine",
            ),
        ),
    ])];

    left.push(heading("Missions"));
    let mut told = Vec::new();
    let mut acts = Vec::new();
    for s in &m.missions {
        let what = brief_text(w, &s.brief);
        let when = match s.back {
            Some(day) => format!("rentré le {}", short(day)),
            None => format!("encore {} semaines de matchs", s.left),
        };
        let text = format!("{what} : {when}, joueurs vus : {}", s.found);
        if s.back.is_none() {
            let number = acts.len() as u8;
            acts.push(Act::send(
                format!("Rappeler : {what}"),
                Intent::Recall(number),
            ));
        }
        told.push(Cell::new(text));
        if let Some(best) = s.best {
            let who = eye.who(best);
            let text = format!("Le mieux noté : {}", who.text);
            told.push(Cell { text, ..who });
        }
    }
    if told.is_empty() {
        told.push(Cell::new("Aucun recruteur en mission").tone(Tone::Muted));
    }
    left.push(Block::Lines(told));
    if !acts.is_empty() {
        left.push(Block::Acts(acts));
    }

    let league = w.league_at(senior, eye.today);
    let usual = || Brief {
        competition: league.map_or(CompetitionId(0), |e| w.editions[e.index()].competition),
        position: None,
        age: None,
        weeks: WEEKS[1],
    };
    let brief = brief.unwrap_or_else(usual);
    let one = usize::from(w.rules.scouting.matches);
    let right = vec![
        heading("Envoyer un recruteur"),
        choices(eye, brief),
        Block::Acts(vec![
            Act::send("L'envoyer", Intent::Scout(brief)).blocked(busy(eye, manager, club, one)),
        ]),
    ];

    let mut blocks = vec![Block::Columns(vec![left, right]), heading("Joueurs suivis")];
    if m.followed.is_empty() {
        let text = "Personne : le bouton est sur la fiche d'un joueur".to_owned();
        blocks.push(lines([text]));
    } else {
        blocks.push(Block::Table(table(
            eye,
            "followed",
            m.followed.iter().copied(),
        )));
    }
    blocks.push(heading("Derniers rapports"));
    let mut latest: Vec<_> = eye.reports().iter().collect();
    latest.sort_by_key(|r| std::cmp::Reverse((r.on, r.learnt, r.person)));
    let latest = latest.into_iter().take(SHOWN).map(|r| r.person);
    blocks.extend([
        Block::Table(table(eye, "reports", latest)),
        Block::Acts(vec![Act::open(
            "Chercher parmi les joueurs vus",
            Screen::Search(Search {
                which: Which::Seen,
                ..Search::default()
            }),
        )]),
    ]);
    let note =
        "Un joueur d'un autre club n'est connu qu'à peu près ; le voir jouer resserre l'estimation";
    Page::new("Recruteurs", note, blocks)
}

fn table(eye: &Eye, name: &'static str, people: impl Iterator<Item = PersonId>) -> Table {
    let w = eye.w;
    // one who has just stopped stays on the lists until the scouts next meet
    let people = people.filter(|p| w.persons[p.index()].is_player());
    let rows = people.map(|p| {
        let (of, seen) = (&w.persons[p.index()], eye.judge.of(p));
        let row = eye.reports().binary_search_by_key(&p, |r| r.person);
        let report = row.ok().map(|row| &eye.reports()[row]);
        vec![
            place_cell(of.best_position()),
            eye.who(p),
            Cell::count(of.birth.age_on(eye.today)),
            seen_level(&seen),
            seen_potential(&seen),
            known_cell(&seen),
            Cell::count(report.map_or(0, |r| r.seen)),
            (w.club_on(p, eye.today))
                .map_or(Cell::new("sans club").tone(Tone::Fair), |c| eye.club(c)),
            seen_value(eye, p, &seen),
        ]
    });
    Table {
        name: name.into(),
        columns: vec![
            Column::text("Poste"),
            Column::text("Joueur"),
            Column::number("Âge"),
            Column::number("Niveau"),
            Column::number("Potentiel"),
            Column::number("Connu").hint("Ce que votre club sait de lui"),
            Column::number("Vu").hint("Matchs vus par vos recruteurs"),
            Column::text("Club"),
            Column::number("Valeur"),
        ],
        rows: rows.collect(),
        marked: Vec::new(),
    }
}
