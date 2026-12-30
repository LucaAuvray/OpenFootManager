//! What is new, and what waits for him.

use ofm_rules::Group;
use ofm_sim::{board_view, line_up, news as latest, next_fixture};

use super::play::{fixture_columns, fixture_row};
use super::{Eye, Page, day_cell, heading, short};
use crate::market::club_name;
use crate::news::{group_text, news_screen, news_text, news_tone};
use crate::season_fixtures;
use crate::view::{Act, Block, Cell, Screen, Table, Tone};

/// Matches shown on each side of today.
const AROUND: usize = 4;

pub(super) fn news(eye: &Eye, group: Option<Group>) -> Page {
    let w = eye.w;
    let (Some(manager), Some(club)) = (eye.manager, eye.club) else {
        let text = match eye.manager {
            Some(_) => "Vous n'avez plus de club. Le jeu continue : un poste peut se libérer.",
            None => "Prenez un club pour commencer.",
        };
        let find = Act::open("Trouver un club", Screen::Clubs(None));
        let blocks = vec![Block::Lines(vec![text.into()]), Block::Acts(vec![find])];
        return Page::new("Actualités", "Sans club", blocks);
    };
    let m = &w.managers[manager];
    let mut waiting = Vec::new();
    for b in &m.bids {
        let who = eye.who(b.person);
        waiting.push(
            Cell::new(format!(
                "{} veut {} : répondre avant le {}",
                club_name(w, b.club),
                who.text,
                short(b.until)
            ))
            .tone(Tone::Accent)
            .open(Screen::Market),
        );
    }
    let asked = m.press.iter().flat_map(|p| p.questions.iter().flatten());
    match asked.filter(|q| q.answer.is_none()).count() {
        0 => {}
        1 => waiting.push(Cell::new("La presse attend une réponse").open(Screen::Press)),
        n => waiting.push(Cell::new(format!("La presse attend {n} réponses")).open(Screen::Press)),
    }
    if let Some(l) = line_up(w, club).filter(|l| !l.missing.is_empty()) {
        let n = l.missing.len();
        let text = format!(
            "{n} joueur{} de votre équipe ne peut pas jouer",
            if n > 1 { "s" } else { "" }
        );
        waiting.push(Cell::new(text).tone(Tone::Bad).open(Screen::Tactics));
    }
    if board_view(w, club).notice.is_some() {
        waiting.push(
            Cell::new("La direction vous a lancé un ultimatum")
                .tone(Tone::Bad)
                .open(Screen::Board),
        );
    }
    if waiting.is_empty() {
        waiting.push(Cell::new("Rien ne vous attend").tone(Tone::Muted));
    }

    let team = w.senior_team(club);
    let all = season_fixtures(w, team);
    let next = all.partition_point(|f| w.fixtures[f.index()].score.is_some());
    let around = &all[next.saturating_sub(AROUND)..all.len().min(next + AROUND)];
    let matches = Table {
        name: "near".into(),
        columns: fixture_columns(),
        rows: around
            .iter()
            .map(|f| fixture_row(eye, *f, Some(team)))
            .collect(),
        marked: vec![next.min(AROUND)],
    };
    let mut left = vec![heading("Ce qui vous attend"), Block::Lines(waiting)];
    let mut day = None;
    for n in latest(w, club) {
        if group.is_some_and(|g| w.rules.news.story(n.story).group != g) {
            continue;
        }
        let line = Cell::new(news_text(w, &n))
            .tone(news_tone(&n))
            .open(news_screen(&n));
        if day != Some(n.on) {
            day = Some(n.on);
            left.extend([heading(day_cell(n.on).text), Block::Lines(Vec::new())]);
        }
        if let Some(Block::Lines(lines)) = left.last_mut() {
            lines.push(line);
        }
    }
    if day.is_none() {
        left.push(Block::Lines(vec![
            Cell::new("Aucune nouvelle ces derniers jours").tone(Tone::Muted),
        ]));
    }
    let right = vec![heading("Vos matchs"), Block::Table(matches)];
    let note = match next_fixture(w, team) {
        Some(f) => {
            let days = w.fixtures[f.index()].date.days() - eye.today.days();
            match days {
                ..=0 => "Match aujourd'hui".into(),
                1 => "Match demain".into(),
                n => format!("Prochain match dans {n} jours"),
            }
        }
        None => "Aucun match prévu".into(),
    };
    let tabs = std::iter::once((None, "Tout")).chain(Group::ALL.map(|g| (Some(g), group_text(g))));
    let tabs = tabs.map(|(g, label)| Act::open(label, Screen::News(g)));
    Page::new("Actualités", note, vec![Block::Columns(vec![left, right])]).tabs(tabs.collect())
}
