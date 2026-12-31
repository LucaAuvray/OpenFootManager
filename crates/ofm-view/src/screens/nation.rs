//! The team of a nation, and the pages of the competitions between nations.

use ofm_rules::Ranking;
use ofm_sim::{nations_host, world_ranking};
use ofm_world::{EditionId, NationId};

use super::play::{fixture_columns, fixture_row, standings};
use super::team::{place_cell, seen_level};
use super::{Eye, Page, heading};
use crate::international::{groups, matches_of, past, rounds, squad, standing, window_text};
use crate::view::{Act, Block, Cell, Column, Screen, Table, Tone};
use crate::{edition_title, team_name};

pub(super) fn nation(eye: &Eye, nation: NationId) -> Page {
    let w = eye.w;
    let name = eye.nation_name(nation);
    let tabs = vec![
        Act::open("Clubs", Screen::Clubs(Some(nation))),
        Act::open("Compétitions", Screen::Competitions),
    ];
    let (Some(team), Some((rank, points))) = (w.national_team(nation), standing(w, nation)) else {
        let why = if w.competitions_of(nation).is_empty() {
            "Ce pays n'a ni championnat ni sélection dans ce monde"
        } else {
            "Ce monde a trop peu de nations pour que leurs sélections jouent"
        };
        let why = Block::Lines(vec![Cell::new(why).tone(Tone::Muted)]);
        return Page::new(name, "Sélection nationale", vec![why]).tabs(tabs);
    };
    let called = squad(w, nation);
    let mut left = Vec::new();
    if let Some(when) = window_text(&called) {
        left.push(heading(format!("Sélectionnés {when}")));
    }
    let rows = called.iter().map(|c| {
        let p = &w.persons[c.person.index()];
        let (caps, goals) = w.caps_of(c.person);
        vec![
            place_cell(p.best_position()),
            eye.who(c.person),
            Cell::count(p.birth.age_on(eye.today)),
            seen_level(&eye.judge.of(c.person)),
            Cell::count(caps),
            Cell::count(goals),
            (w.club_on(c.person, eye.today)).map_or("sans club".into(), |club| eye.club(club)),
        ]
    });
    left.push(Block::Table(Table {
        name: "called".into(),
        rows: rows.collect(),
        columns: vec![
            Column::text("Poste"),
            Column::text("Joueur"),
            Column::number("Âge"),
            Column::number("Niveau").hint("Sur 20, à son meilleur poste"),
            Column::number("Sél.").hint("Matchs avec sa sélection"),
            Column::number("Buts").hint("Avec sa sélection"),
            Column::text("Club"),
        ],
        marked: Vec::new(),
    }));
    if called.is_empty() {
        left = vec![Block::Lines(vec![
            Cell::new("Aucun joueur appelé depuis la dernière fenêtre internationale")
                .tone(Tone::Muted),
        ])];
    }

    let all = matches_of(w, team);
    let next = (all.iter()).position(|f| w.fixtures[f.index()].score.is_none());
    // the competition last: its name is long
    let mut columns = fixture_columns();
    let competition = columns.remove(1);
    columns.push(competition);
    let rows = all.iter().map(|f| {
        let mut row = fixture_row(eye, *f, Some(team));
        let competition = row.remove(1);
        row.push(competition);
        row
    });
    let matches = Table {
        name: "fixtures".into(),
        columns,
        rows: rows.collect(),
        marked: next.into_iter().collect(),
    };
    let mut right = vec![heading("Matchs"), Block::Table(matches)];
    right.extend([heading("Classement des nations"), ranking(eye, nation)]);
    let past: Vec<Cell> = (past(w, nation).into_iter())
        .map(|(e, text)| {
            let line = format!("{} : {text}", edition_title(w, e));
            Cell::new(line).open(Screen::Edition(e))
        })
        .collect();
    if !past.is_empty() {
        left.extend([heading("Compétitions passées"), Block::Lines(past)]);
    }
    let note = format!(
        "{} au classement des nations, {points} points",
        crate::continental::rank_text(rank)
    );
    Page::new(name, note, vec![Block::Columns(vec![left, right])]).tabs(tabs)
}

/// The nations by the points of their matches, one of them marked.
fn ranking(eye: &Eye, own: NationId) -> Block {
    let all = world_ranking(eye.w, eye.today);
    let rows = (1..).zip(&all).map(|(rank, (n, points))| {
        vec![
            Cell::count(rank),
            eye.nation(*n),
            Cell::count(*points).tone(Tone::Accent),
        ]
    });
    Block::Table(Table {
        name: "nations".into(),
        rows: rows.collect(),
        columns: vec![
            Column::number("#"),
            Column::text("Sélection"),
            Column::number("Points").hint("Chaque match en fait passer d'un camp à l'autre"),
        ],
        marked: all
            .iter()
            .position(|(n, _)| *n == own)
            .into_iter()
            .collect(),
    })
}

/// The knockout rounds of an edition, then its groups.
pub(super) fn edition(eye: &Eye, id: EditionId) -> Vec<Block> {
    let w = eye.w;
    let mut blocks = Vec::new();
    if let Some(host) = nations_host(w, id) {
        let host = team_name(w, host);
        blocks.push(super::lines([format!("Pays hôte : {host}")]));
    }
    for (title, ties) in rounds(w, id) {
        blocks.extend([heading(title), Block::Listing(ties)]);
    }
    for (title, ranking) in groups(w, id) {
        blocks.extend([heading(title), table_of(eye, &ranking)]);
    }
    blocks
}

fn table_of(eye: &Eye, ranking: &Ranking) -> Block {
    standings(eye, ranking, "group", "Sélection")
}

/// What a player did for his nation, leading to it.
pub(super) fn caps(eye: &Eye, person: ofm_world::PersonId) -> Option<Cell> {
    let text = crate::international::career_text(eye.w, person)?;
    let nation = eye.w.persons[person.index()].nation;
    Some(Cell::new(text).open(Screen::Nation(nation)))
}
