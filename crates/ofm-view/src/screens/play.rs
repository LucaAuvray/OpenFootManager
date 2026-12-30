//! Matches and competitions.

use ofm_match::Report;
use ofm_rules::Ranking;
use ofm_sim::{league_ranking, replay, world_ranking};
use ofm_world::{
    ClubId, CompetitionKind, EditionId, FixtureId, MatchSheet, Owner, PlayerSeason, TeamId,
    TeamKind, World,
};

use super::team::club_tabs;
use super::{Eye, Page, day_cell, grade, heading, lines, nation};
use crate::film::film;
use crate::matches::{
    best_of, deeds, figures, hundredths, mean_rating, position_text, slot_position, story, whys,
};
use crate::view::{Act, Block, Cell, Column, Screen, Table, Tone};
use crate::{
    competition_of, continental, edition_title, international, name_of, ranking_notes, score_text,
    season_fixtures, team_name,
};

fn team_cell(eye: &Eye, team: TeamId) -> Cell {
    let cell = match eye.w.teams[team.index()].owner {
        Owner::Club(c) => eye.club(c),
        Owner::Nation(n) => eye.nation(n),
    };
    Cell {
        text: team_name(eye.w, team),
        ..cell
    }
}

/// The page of a team.
fn team_act(w: &World, team: TeamId) -> Act {
    let screen = match w.teams[team.index()].owner {
        Owner::Club(c) => Screen::Club(c),
        Owner::Nation(n) => Screen::Nation(n),
    };
    Act::open(team_name(w, team), screen)
}

/// A match as a row: date, competition, teams and score.
pub(super) fn fixture_row(eye: &Eye, id: FixtureId, team: Option<TeamId>) -> Vec<Cell> {
    let w = eye.w;
    let f = &w.fixtures[id.index()];
    let score = match &f.score {
        None => Cell::new("à jouer").tone(Tone::Muted),
        Some(s) => {
            let (h, a) = s.total();
            let (own, other) = if team == Some(f.away) { (a, h) } else { (h, a) };
            let tone = match (team, own.cmp(&other)) {
                (None, _) => Tone::Plain,
                (_, std::cmp::Ordering::Greater) => Tone::Good,
                (_, std::cmp::Ordering::Less) => Tone::Bad,
                _ => Tone::Fair,
            };
            Cell::new(score_text(s)).tone(tone)
        }
    };
    let mut day = day_cell(f.date);
    if let Some(first) = f.moved_from {
        day = day.hint(format!("Décalé du {}", day_cell(first).text));
    }
    vec![
        day,
        Cell::new(continental::round_label(w, f)).open(Screen::Edition(f.edition)),
        team_cell(eye, f.home),
        score.open(Screen::Match(id)),
        team_cell(eye, f.away),
    ]
}

pub(super) fn fixture_columns() -> Vec<Column> {
    vec![
        Column::text("Date"),
        Column::text("Compétition"),
        Column::text("Domicile"),
        Column::text("Score"),
        Column::text("Extérieur"),
    ]
}

pub(super) fn fixtures(eye: &Eye, club: ClubId) -> Page {
    let team = eye.w.senior_team(club);
    let all = season_fixtures(eye.w, team);
    let rows: Vec<Vec<Cell>> = (all.iter())
        .map(|f| fixture_row(eye, *f, Some(team)))
        .collect();
    let next = (all.iter()).position(|f| eye.w.fixtures[f.index()].score.is_none());
    let played = next.unwrap_or(rows.len());
    let note = format!("{played} matchs joués, {} à venir", rows.len() - played);
    let table = Table {
        name: "fixtures".into(),
        columns: fixture_columns(),
        rows,
        marked: next.into_iter().collect(),
    };
    let title = format!("{} — calendrier", crate::market::club_name(eye.w, club));
    Page::new(title, note, vec![Block::Table(table)]).tabs(club_tabs(club))
}

/// Referee and weather.
pub(super) fn conditions(eye: &Eye, sheet: &MatchSheet) -> String {
    let referee = sheet.referee.map_or(String::new(), |r| {
        format!(" · arbitre : {}", crate::matches::person_name(eye.w, r))
    });
    format!(
        "{referee} · {}",
        crate::matches::weather_text(sheet.weather)
    )
}

pub(super) fn figures_table(report: &Report) -> Block {
    let rows = figures(report).map(|(name, home, away)| {
        vec![
            Cell::new(home),
            Cell::new(name).tone(Tone::Muted),
            Cell::new(away),
        ]
    });
    Block::Table(Table {
        name: "figures".into(),
        columns: vec![
            Column::text("Domicile"),
            Column::text(""),
            Column::text("Extérieur"),
        ],
        rows: rows.into(),
        marked: Vec::new(),
    })
}

pub(super) fn one_match(eye: &Eye, id: FixtureId) -> Page {
    let w = eye.w;
    let f = &w.fixtures[id.index()];
    let score = f.score.as_ref().map_or("–".into(), score_text);
    let title = format!("{} {score} {}", team_name(w, f.home), team_name(w, f.away));
    let mut note = format!(
        "{} · {}",
        continental::round_label(w, f),
        day_cell(f.date).text
    );
    let links = vec![
        team_act(w, f.home),
        team_act(w, f.away),
        Act::open("Compétition", Screen::Edition(f.edition)),
    ];
    let (Some(sheet), Some(again)) = (w.sheet_of(id), replay(w, id)) else {
        let why = match &f.score {
            None => "Ce match n'est pas encore joué.".to_owned(),
            Some(_) => format!(
                "Le détail d'un match est gardé {} jours.",
                w.rules.defaults.match_sheet_days
            ),
        };
        return Page::new(title, note, vec![lines([why])]).tabs(links);
    };
    note += &conditions(eye, sheet);

    let causes = whys(w, &again).into_iter().map(|(goals, text)| {
        let tone = match goals {
            g if g > 0.0 => Tone::Good,
            _ => Tone::Bad,
        };
        let text_of = format!("{goals:+.2}").replace('.', ",");
        vec![
            Cell::num((goals * 100.0) as i64, text_of).tone(tone),
            text.into(),
        ]
    });
    let causes = Table {
        name: "causes".into(),
        columns: vec![
            Column::number("Buts").hint("En plus pour l'équipe à domicile, en moins pour l'autre"),
            Column::text("Cause"),
        ],
        rows: causes.collect(),
        marked: Vec::new(),
    };
    let team = |side: usize| {
        let sheet = &sheet.teams[side];
        let formation = &w.rules.tactics.formations[usize::from(sheet.formation)];
        let rows = (sheet.players().iter().enumerate())
            .map(|(i, &p)| (i, p, again.line(side, i)))
            .filter(|(_, _, line)| line.played)
            .map(|(i, p, line)| {
                let at = slot_position(w, sheet, i);
                let total = line.rating.total();
                let part = |n: i32| format!("{:+.2}", f64::from(n) / 100.0).replace('.', ",");
                let r = &line.rating;
                let why = format!(
                    "Attaque {}, défense {}, discipline {}, efficacité {}",
                    part(r.attack),
                    part(r.defence),
                    part(r.discipline),
                    part(r.efficiency)
                );
                vec![
                    Cell::num(i as i64, position_text(at)),
                    eye.who(p),
                    Cell::num(line.minutes, format!("{}'", line.minutes)),
                    Cell::num(total, hundredths(total))
                        .tone(grade(total, 600, 720))
                        .hint(why),
                    deeds(line).into(),
                ]
            });
        let table = Table {
            name: ["home", "away"][side].into(),
            columns: vec![
                Column::text("Poste"),
                Column::text("Joueur"),
                Column::number("Joué"),
                Column::number("Note").hint("Au survol, ce qui la compose"),
                Column::text("Faits"),
            ],
            rows: rows.collect(),
            marked: Vec::new(),
        };
        let name = team_name(w, [f.home, f.away][side]);
        vec![
            heading(format!("{name} ({})", formation.name)),
            Block::Table(table),
        ]
    };
    let told = story(w, f, sheet, &again);
    let blocks = vec![
        Block::Film(film(w, f, sheet, &again, None)),
        Block::Columns(vec![
            vec![heading("Le match"), lines(told)],
            vec![
                heading("Statistiques"),
                figures_table(&again.report),
                heading("Pourquoi ce résultat"),
                Block::Table(causes),
            ],
        ]),
        Block::Columns(vec![team(0), team(1)]),
    ];
    Page::new(title, note, blocks).tabs(links)
}

pub(super) fn competitions(eye: &Eye) -> Page {
    let w = eye.w;
    let mut blocks = Vec::new();
    let home = eye.club.map(|c| eye.nation_of(c));
    let mut nations: Vec<_> = (0..w.nations.len())
        .map(ofm_world::NationId::from_index)
        .collect();
    nations.sort_by_key(|n| (Some(*n) != home, w.nations[n.index()].strength, *n));
    let row = |editions: &[EditionId]| {
        let names = editions.iter().map(|&e| {
            let c = competition_of(w, e);
            Act::open(name_of(w, c.name), Screen::Edition(e))
        });
        Block::Acts(names.collect())
    };
    if let Some(&season) = w.continental_seasons().last() {
        blocks.extend([heading("Continent"), row(w.editions_of_season(season))]);
    }
    let between = international::latest(w);
    if !between.is_empty() {
        let acts =
            (between.into_iter()).map(|e| Act::open(edition_title(w, e), Screen::Edition(e)));
        let mut acts: Vec<Act> = acts.collect();
        let first = home.or_else(|| Some(world_ranking(w, eye.today).first()?.0));
        acts.extend(first.map(|n| Act::open("Classement des nations", Screen::Nation(n))));
        blocks.extend([heading("Sélections"), Block::Acts(acts)]);
    }
    for nation in nations {
        let Some(season) = crate::current_season(w, nation) else {
            continue;
        };
        blocks.push(heading(eye.nation_name(nation)));
        blocks.push(row(w.editions_of_season(season)));
    }
    let coefficients = continental::coefficient_lines(w);
    if coefficients.len() > 1 {
        blocks.extend([
            heading("Coefficients des nations"),
            Block::Listing(coefficients),
        ]);
    }
    Page::new("Compétitions", "Saison en cours", blocks)
}

/// A table of teams, the own club of the reader marked.
pub(super) fn standings(
    eye: &Eye,
    ranking: &Ranking,
    name: &'static str,
    team: &'static str,
) -> Block {
    let mut marked = Vec::new();
    let rows = ranking.rows.iter().enumerate().map(|(i, r)| {
        let team = TeamId(r.team);
        if matches!(eye.w.teams[team.index()].owner, Owner::Club(c) if eye.owns(c)) {
            marked.push(i);
        }
        let diff = i32::from(r.goals_for) - i32::from(r.goals_against);
        vec![
            Cell::count(i as i64 + 1),
            team_cell(eye, team),
            Cell::count(r.played),
            Cell::count(r.won),
            Cell::count(r.drawn),
            Cell::count(r.lost),
            Cell::count(r.goals_for),
            Cell::count(r.goals_against),
            Cell::num(diff, crate::signed(diff)),
            Cell::count(r.points).tone(Tone::Accent),
        ]
    });
    Block::Table(Table {
        name: name.into(),
        rows: rows.collect(),
        columns: vec![
            Column::number("#"),
            Column::text(team),
            Column::number("J").hint("Matchs joués"),
            Column::number("G").hint("Gagnés"),
            Column::number("N").hint("Nuls"),
            Column::number("P").hint("Perdus"),
            Column::number("BP").hint("Buts marqués"),
            Column::number("BC").hint("Buts encaissés"),
            Column::number("Diff"),
            Column::number("Pts"),
        ],
        marked,
    })
}

pub(super) fn edition(eye: &Eye, id: EditionId) -> Page {
    let w = eye.w;
    let c = competition_of(w, id);
    let of_nations = w.seasons[w.editions[id.index()].season.index()].international;
    let mut left = Vec::new();
    match c.kind {
        CompetitionKind::League => {
            let ranking = league_ranking(w, id);
            left.push(standings(eye, &ranking, "table", "Club"));
            left.push(lines(ranking_notes(w, id, &ranking)));
        }
        CompetitionKind::Continental => {
            left.push(Block::Listing(continental::edition_lines(w, id)));
        }
        CompetitionKind::International => left = nation::edition(eye, id),
        _ => {}
    }
    let mut all = w.fixtures_of(id).to_vec();
    all.sort_by_key(|f| (w.fixtures[f.index()].date, *f));
    // what was just played and what comes next, whatever the length of the season
    let next = all.partition_point(|f| w.fixtures[f.index()].score.is_some());
    let around = &all[next.saturating_sub(20)..all.len().min(next + 20)];
    // the page already says which competition: its round is enough
    let row = |f: FixtureId| {
        let mut row = fixture_row(eye, f, None);
        let round = row[1].text.strip_prefix(name_of(w, c.name));
        if let Some(round) = round.and_then(|r| r.strip_prefix(", ")) {
            row[1].text = round.to_owned();
        }
        row
    };
    let table = Table {
        name: "around".into(),
        columns: fixture_columns(),
        rows: around.iter().map(|f| row(*f)).collect(),
        marked: Vec::new(),
    };
    let matches = vec![heading("Matchs"), Block::Table(table)];

    let mut best = Vec::new();
    let mut top = |title: &str,
                   name: &'static str,
                   rows: Vec<&PlayerSeason>,
                   text: &dyn Fn(&PlayerSeason) -> Cell| {
        if rows.is_empty() {
            return;
        }
        let rows = rows.into_iter().map(|s| {
            vec![
                text(s),
                eye.who(s.person),
                team_cell(eye, s.team),
                Cell::count(s.matches),
            ]
        });
        let table = Table {
            name: name.into(),
            columns: vec![
                Column::number(""),
                Column::text("Joueur"),
                Column::text(if of_nations { "Sélection" } else { "Club" }),
                Column::number("Matchs"),
            ],
            rows: rows.collect(),
            marked: Vec::new(),
        };
        best.push(vec![heading(title), Block::Table(table)]);
    };
    top(
        "Buteurs",
        "scorers",
        best_of(w, id, &|s| s.goals.into()),
        &|s| Cell::count(s.goals),
    );
    top(
        "Passeurs",
        "passers",
        best_of(w, id, &|s| s.assists.into()),
        &|s| Cell::count(s.assists),
    );
    let most = (w.player_seasons_in(id).iter())
        .map(|p| w.player_seasons[p.index()].matches)
        .max();
    let enough = most.unwrap_or(0).div_ceil(2).max(1);
    let rated = best_of(w, id, &|s| {
        if s.matches >= enough {
            mean_rating(s)
        } else {
            0
        }
    });
    top("Notes", "ratings", rated, &|s| {
        Cell::num(mean_rating(s), hundredths(mean_rating(s)))
    });

    let mut blocks = if left.is_empty() {
        matches
    } else {
        vec![Block::Columns(vec![left, matches])]
    };
    if !best.is_empty() {
        blocks.push(Block::Columns(best));
    }
    let season = w.editions[id.index()].season;
    let teams = |kind| {
        w.teams_in_edition(id)
            .filter(|t| w.teams[t.index()].kind == kind)
            .count()
    };
    if of_nations {
        let mut same: Vec<_> =
            international::played(w, w.editions[id.index()].competition).collect();
        same.reverse();
        let tabs =
            (same.into_iter().take(6)).map(|e| Act::open(edition_title(w, e), Screen::Edition(e)));
        let note = match teams(TeamKind::National) {
            0 => "Entre deux compétitions".to_owned(),
            n => format!("{n} sélections"),
        };
        return Page::new(edition_title(w, id), note, blocks).tabs(tabs.collect());
    }
    let tabs = (w.editions_of_season(season).iter())
        .map(|&e| Act::open(name_of(w, competition_of(w, e).name), Screen::Edition(e)));
    let note = format!("{} clubs", teams(TeamKind::Senior));
    Page::new(edition_title(w, id), note, blocks).tabs(tabs.collect())
}
