//! Competitions between nations, in words.

use std::cmp::Reverse;

use ofm_rules::{NationsFormat, Ranking, Stage};
use ofm_sim::{
    has_retired, nations_divisions, nations_groups, nations_host, nations_rules, nations_table,
    nations_winner, world_ranking,
};
use ofm_world::{
    CallUp, CompetitionId, CompetitionKind, EditionId, Fixture, FixtureId, NationId, Outcome,
    PersonId, Reason, TeamId, World,
};

use crate::continental::{capitalised, rank_text, stage_name, tie_lines};
use crate::market::club_name;
use crate::matches::{person_name, position_text};
use crate::{
    competition_of, edition_title, match_lines, name_of, ranking_lines, season_label, short,
    team_name,
};

const NOTHING: &str = "aucune compétition de sélections dans ce monde";

pub fn nation_name(w: &World, nation: NationId) -> &str {
    name_of(w, w.nations[nation.index()].name)
}

/// "Championnat des Nations 2028", after the year of its final tournament; "Série des Nations 2026-27".
pub(crate) fn title(w: &World, edition: EditionId) -> Option<String> {
    let c = competition_of(w, edition);
    if !matches!(
        c.kind,
        CompetitionKind::International | CompetitionKind::Friendly
    ) {
        return None;
    }
    let season = &w.seasons[w.editions[edition.index()].season.index()];
    let tournament =
        nations_rules(w, edition).is_some_and(|c| c.format == NationsFormat::Qualified);
    let when = if tournament {
        season.end.ymd().0.to_string()
    } else {
        season_label(season)
    };
    Some(format!("{} {when}", name_of(w, c.name)))
}

fn stage_text(stage: Stage) -> &'static str {
    match stage {
        Stage::Q1 => "éliminatoires",
        Stage::Playoff => "barrages",
        Stage::League => "groupes",
        _ => stage_name(stage),
    }
}

/// The competition of a match between nations with its round.
pub(crate) fn round_label(w: &World, f: &Fixture) -> Option<String> {
    let rules = nations_rules(w, f.edition)?;
    let name = name_of(w, competition_of(w, f.edition).name);
    let stage = Stage::from_round(f.round)?;
    let legs = rules.stage(stage).map_or(1, |s| s.legs.len());
    let of = format!("{name}, {}", stage_text(stage));
    Some(match (stage, f.leg) {
        (Stage::Q1 | Stage::League, day) => format!("{of}, journée {day}"),
        (_, 1) if legs > 1 => format!("{of}, aller"),
        _ if legs > 1 => format!("{of}, retour"),
        _ => of,
    })
}

/// The tables of an edition with their title, those of the last round of groups first.
pub(crate) fn groups(w: &World, edition: EditionId) -> Vec<(String, Ranking)> {
    let Some(rules) = nations_rules(w, edition) else {
        return Vec::new();
    };
    let letter = |i: usize| char::from(b'A' + i as u8);
    let mut all = Vec::new();
    if rules.format == NationsFormat::Divisions {
        let divisions = nations_divisions(w, edition);
        let several = divisions.len() > 1;
        for (d, of) in divisions.iter().enumerate() {
            for (g, group) in of.iter().enumerate() {
                let title = match several {
                    true => format!("Division {}, groupe {}", d + 1, letter(g)),
                    false => format!("Groupe {}", letter(g)),
                };
                all.push((title, nations_table(w, edition, Stage::League, group)));
            }
        }
        return all;
    }
    for (stage, before) in [
        (Stage::League, "Groupe"),
        (Stage::Q1, "Éliminatoires, groupe"),
    ] {
        let drawn = nations_groups(w, edition, stage);
        // before its draw, the host waits alone for the final tournament
        for (g, group) in drawn.iter().filter(|g| g.len() > 1).enumerate() {
            let title = format!("{before} {}", letter(g));
            all.push((title, nations_table(w, edition, stage, group)));
        }
    }
    all
}

/// The knockout rounds drawn so far, the last one first, with a line per tie.
pub(crate) fn rounds(w: &World, edition: EditionId) -> Vec<(String, Vec<String>)> {
    let ties = |stage| (capitalised(stage_text(stage)), tie_lines(w, edition, stage));
    ([Stage::Final, Stage::Semi, Stage::Quarter, Stage::Playoff]
        .map(ties)
        .into_iter())
    .filter(|(_, lines)| !lines.is_empty())
    .collect()
}

pub fn edition_lines(w: &World, edition: EditionId) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(host) = nations_host(w, edition) {
        lines.push(format!("Pays hôte : {}", team_name(w, host)));
    }
    for (title, ties) in rounds(w, edition) {
        lines.push(title);
        lines.extend(ties.into_iter().map(|t| format!("  {t}")));
    }
    for (title, ranking) in groups(w, edition) {
        lines.push(title);
        lines.extend(ranking_lines(&ranking, |team| team_name(w, team)));
    }
    lines
}

/// The editions of a competition, without the one invented for the past of the players.
pub(crate) fn played(w: &World, c: CompetitionId) -> impl Iterator<Item = EditionId> {
    let real = |e: &EditionId| !w.seasons[w.editions[e.index()].season.index()].synthetic;
    w.editions_of_competition(c).iter().copied().filter(real)
}

/// The last edition of each competition between nations, friendlies last.
pub(crate) fn latest(w: &World) -> Vec<EditionId> {
    let mut all: Vec<EditionId> = (0..w.competitions.len())
        .map(CompetitionId::from_index)
        .filter(|c| {
            let kind = w.competitions[c.index()].kind;
            matches!(
                kind,
                CompetitionKind::International | CompetitionKind::Friendly
            )
        })
        .filter_map(|c| played(w, c).last())
        .collect();
    all.sort_by_key(|e| Reverse(competition_of(w, *e).tier));
    all
}

/// Rank from 1 and points of a nation.
pub(crate) fn standing(w: &World, nation: NationId) -> Option<(usize, i32)> {
    let all = world_ranking(w, w.meta.today);
    let at = all.iter().position(|(n, _)| *n == nation)?;
    Some((at + 1, all[at].1))
}

pub fn world_ranking_lines(w: &World) -> Vec<String> {
    let all = world_ranking(w, w.meta.today);
    if all.is_empty() {
        return vec![NOTHING.into()];
    }
    let mut lines = vec!["Rang  Points  Sélection".to_owned()];
    lines.extend(
        (1..)
            .zip(all)
            .map(|(rank, (n, points))| format!("{rank:>4}  {points:>6}  {}", nation_name(w, n))),
    );
    lines
}

/// The last list of a nation, by position, then the most capped first.
pub(crate) fn squad(w: &World, nation: NationId) -> Vec<CallUp> {
    let team = w.national_team(nation);
    let of_team = w.call_ups.iter().filter(|c| Some(c.team) == team);
    let mut all: Vec<CallUp> = of_team.copied().collect();
    let at = |p: PersonId| w.persons[p.index()].best_position();
    all.sort_by_key(|c| (at(c.person), Reverse(w.caps_of(c.person)), c.person));
    all
}

/// "du 21/09/2026 au 12/10/2026": when the players of a list were called and the last of them leaves.
pub(crate) fn window_text(squad: &[CallUp]) -> Option<String> {
    let from = squad.iter().map(|c| c.from).min()?;
    let until = squad.iter().map(|c| c.until).max()?;
    Some(format!("du {} au {}", short(from), short(until)))
}

/// "12 sélections, 3 buts".
pub(crate) fn caps_text((caps, goals): (u16, u16)) -> String {
    let plural = |n: u16| if n > 1 { "s" } else { "" };
    format!(
        "{caps} sélection{}, {goals} but{}",
        plural(caps),
        plural(goals)
    )
}

/// What a player did for his nation; `None` if he never played for it.
pub(crate) fn career_text(w: &World, person: PersonId) -> Option<String> {
    let caps = w.caps_of(person);
    let nation = w.persons[person.index()].nation;
    let over = if has_retired(w, person, w.meta.today) {
        ", retraite internationale"
    } else {
        ""
    };
    let text = || format!("{} : {}{over}", nation_name(w, nation), caps_text(caps));
    (caps.0 > 0).then(text)
}

/// What a nation played within the year, and what it is going to play.
pub(crate) fn matches_of(w: &World, team: TeamId) -> Vec<FixtureId> {
    let since = w.meta.today.add_days(-365);
    let date = |f: &FixtureId| w.fixtures[f.index()].date;
    let mut all = w.fixtures_of_team(team).to_vec();
    all.retain(|f| date(f) >= since);
    all.sort_by_key(|f| (date(f), *f));
    all
}

/// How an edition ended for a nation.
pub(crate) fn outcome_text(o: &Outcome) -> String {
    match o.reason {
        Reason::Won { .. } => "vainqueur".into(),
        Reason::Promoted { .. } => "monte de division".into(),
        Reason::Relegated { .. } => "descend de division".into(),
        Reason::Eliminated { .. } if o.position == 2 => "finaliste".into(),
        Reason::Eliminated { round, .. } => {
            let stage = Stage::from_round(round).map_or("tournoi", stage_text);
            format!("éliminé, {stage}")
        }
        _ => "reste dans sa division".into(),
    }
}

/// The editions a nation took part in, the last one first, with how they ended.
pub(crate) fn past(w: &World, nation: NationId) -> Vec<(EditionId, String)> {
    let team = w.national_team(nation);
    let own = w.outcomes.iter().filter(|o| Some(o.team) == team);
    let mut all: Vec<_> = own.map(|o| (o.edition, outcome_text(o))).collect();
    all.sort_by_key(|(e, _)| Reverse(*e));
    all
}

pub fn nation_lines(w: &World, nation: NationId) -> Vec<String> {
    let (Some(team), Some((rank, points))) = (w.national_team(nation), standing(w, nation)) else {
        return vec![NOTHING.into()];
    };
    let mut lines = vec![format!(
        "{} — {} au classement des nations, {points} points",
        nation_name(w, nation),
        rank_text(rank)
    )];
    let squad = squad(w, nation);
    if let Some(when) = window_text(&squad) {
        lines.push(format!("Sélectionnés {when}"));
        for c in &squad {
            let p = &w.persons[c.person.index()];
            let club =
                (w.club_on(c.person, w.meta.today)).map_or("sans club", |club| club_name(w, club));
            lines.push(format!(
                "  {:<3}  {}, {} ans, {club} : {}",
                position_text(p.best_position()),
                person_name(w, c.person),
                p.birth.age_on(w.meta.today),
                caps_text(w.caps_of(c.person))
            ));
        }
    }
    lines.push("Matchs".into());
    let matches = match_lines(w, &matches_of(w, team));
    lines.extend(matches.into_iter().map(|l| format!("  {l}")));
    let past = past(w, nation);
    if !past.is_empty() {
        lines.push("Compétitions".into());
    }
    lines.extend((past.into_iter()).map(|(e, text)| format!("  {} : {text}", edition_title(w, e))));
    lines
}

/// Winners of the competitions between nations, the oldest edition first; empty before the first one.
pub fn honours_lines(w: &World) -> Vec<String> {
    let mut lines = vec!["Sélections".to_owned()];
    let editions = (w.international_seasons().iter()).flat_map(|s| w.editions_of_season(*s));
    lines.extend(editions.filter_map(|&e| {
        let winner = nations_winner(w, e)?;
        Some(format!(
            "  {} : {}",
            edition_title(w, e),
            nation_name(w, winner)
        ))
    }));
    if lines.len() == 1 {
        lines.clear();
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use ofm_core::Date;
    use ofm_rules::Story;
    use ofm_sim::{Simulation, new_game, news};
    use ofm_world::{FixtureId, GenParams, WorldSize};

    use super::*;
    use crate::continental;
    use crate::matches::absence;
    use crate::news::news_text;
    use crate::tests::rules;
    use crate::view::{Block, Cell, Screen, View};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// Eight nations of twelve clubs.
    fn start() -> Simulation {
        let params = GenParams {
            nations: 8,
            clubs: 96,
            persons: 96 * ofm_world::generate::PERSONS_PER_CLUB,
            ..GenParams::preset(WorldSize::Demo)
        };
        new_game(&params, rules(), 11).unwrap()
    }

    /// In the middle of the first window. Shared: it takes a while.
    fn autumn() -> &'static World {
        static WORLD: LazyLock<World> = LazyLock::new(|| {
            let mut sim = start();
            sim.advance_until(d(2026, 9, 28));
            sim.into_world()
        });
        &WORLD
    }

    fn look(w: &World, screen: Screen) -> View {
        crate::view(w, None, &screen)
    }

    fn says(v: &View, text: &str) -> bool {
        let has = |c: &Cell| c.text.contains(text);
        v.each().iter().any(|b| match b {
            Block::Table(t) => t.rows.iter().flatten().any(has),
            Block::Lines(l) => l.iter().any(has),
            Block::Facts(f) => f.iter().any(|(_, c)| has(c)),
            _ => false,
        })
    }

    #[test]
    fn a_match_between_nations_says_its_round() {
        let w = autumn();
        let team = w.national_team(NationId(0)).unwrap();
        let first = w
            .fixtures_of_team(team)
            .iter()
            .map(|f| &w.fixtures[f.index()]);
        let first = first.min_by_key(|f| f.date).unwrap();
        let label = continental::round_label(w, first);
        assert_eq!(label, "Série des Nations, groupes, journée 1");
        assert_eq!(edition_title(w, first.edition), "Série des Nations 2026-27");
        let lines = edition_lines(w, first.edition);
        assert!(lines.contains(&"Groupe A".to_owned()), "{lines:?}");
        assert!(lines.contains(&"Groupe B".to_owned()), "{lines:?}");
    }

    #[test]
    fn a_nation_has_its_page_and_its_lines() {
        let w = autumn();
        for n in (0..8).map(NationId) {
            let lines = nation_lines(w, n);
            assert!(lines[0].contains("au classement des nations"), "{lines:?}");
            let players = lines.iter().filter(|l| l.contains(" sélection")).count();
            assert_eq!(players, 26);
            let v = look(w, Screen::Nation(n));
            assert_eq!(v.title, nation_name(w, n));
            let person = squad(w, n)[0].person;
            assert!(says(&v, &person_name(w, person)));
        }
        let ranking = world_ranking_lines(w);
        assert_eq!(ranking.len(), 9);
    }

    #[test]
    fn whoever_is_with_his_nation_is_said_to_be() {
        let w = autumn();
        // one who misses his club for no other reason
        let (c, until) = (w.call_ups.iter())
            .map(|c| (c, format!("en sélection jusqu'au {}", short(c.until))))
            .find(|(c, until)| absence(w, c.person) == *until)
            .expect("a player away with his nation");
        let club = w.club_on(c.person, w.meta.today).unwrap();
        assert!(says(&look(w, Screen::Squad(club)), &until));
        let v = look(w, Screen::Player(c.person));
        assert!(says(&v, &until));
        let told = news(w, club);
        let gone = told.iter().find(|n| n.story == Story::CalledUp).unwrap();
        let text = news_text(w, gone);
        assert!(
            !text.contains(['{', '}', '—']) && text.ends_with('.'),
            "{text}"
        );
        assert_eq!(crate::news::news_screen(gone), Screen::Squad(club));
    }

    /// Whatever leads to a team leads to a nation too.
    #[test]
    fn every_page_about_nations_opens() {
        let w = autumn();
        let last = latest(w);
        assert_eq!(last.len(), 1); // the league by divisions; no friendly before it
        let v = look(w, Screen::Competitions);
        let links = v.links();
        assert!(links.contains(&Screen::Edition(last[0])));
        assert!(links.iter().any(|s| matches!(s, Screen::Nation(_))));
        for e in last {
            let v = look(w, Screen::Edition(e));
            assert!(v.title.contains("2026"), "{}", v.title);
        }
        let e = latest(w)[0];
        assert!(says(
            &look(w, Screen::Edition(e)),
            nation_name(w, NationId(7))
        ));
        let played = |f: &&FixtureId| w.fixtures[f.index()].score.is_some();
        for f in w.fixtures_of(e).iter().filter(played) {
            let v = look(w, Screen::Match(*f));
            assert!(v.each().iter().any(|b| matches!(b, Block::Film(_))));
        }
    }

    /// From the first window to the draw of the next tournament.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "slow without optimisations")]
    fn a_whole_edition_is_told_to_its_end() {
        let mut sim = start();
        sim.advance_until(d(2027, 6, 16));
        let w = sim.world();
        let e = latest(w)[0];
        let winner = nations_winner(w, e).expect("over");
        let lines = edition_lines(w, e);
        for title in ["Finale", "Demi-finales"] {
            assert!(lines.contains(&title.to_owned()), "{lines:?}");
        }
        let after = |title| {
            lines
                .iter()
                .skip_while(move |l| *l != title)
                .nth(1)
                .unwrap()
        };
        let through = format!("→ {}", nation_name(w, winner));
        assert!(after("Finale").ends_with(&through), "{lines:?}");
        let title = format!("  Série des Nations 2026-27 : {}", nation_name(w, winner));
        assert!(honours_lines(w).contains(&title));
        assert_eq!(past(w, winner)[0], (e, "vainqueur".to_owned()));
        let told = news(w, ofm_world::ClubId(0));
        let won = told
            .iter()
            .find(|n| n.story == Story::NationTrophy)
            .unwrap();
        let text = news_text(w, won);
        assert!(text.contains(nation_name(w, winner)), "{text}");
        assert!(text.contains("Série des Nations 2026-27"), "{text}");

        sim.advance_until(d(2027, 7, 3));
        let w = sim.world();
        let e = latest(w)[0];
        assert_eq!(edition_title(w, e), "Championnat des Nations 2028");
        let host = team_name(w, nations_host(w, e).unwrap());
        let lines = edition_lines(w, e);
        assert_eq!(lines[0], format!("Pays hôte : {host}"));
        assert!(lines.contains(&"Éliminatoires, groupe A".to_owned()));
        look(w, Screen::Edition(e));
    }
}
