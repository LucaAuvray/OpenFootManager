//! Names, labels and tables as text, and how a name typed by hand is found.

use std::collections::BTreeMap;

use ofm_core::{Weekday, mix64};
use ofm_rules::{Criterion, Ranking, Separator};
use ofm_sim::{head_start, league_ranking};
use ofm_world::{
    ClubId, CompetitionId, CompetitionKind, EditionId, FixtureId, NationId, Outcome, Owner,
    Penalty, Reason, Score, Season, SeasonId, TeamId, TeamKind, World,
};

use crate::international::nation_name;
use crate::{continental, international};

/// The one item named `query`: a single exact match (case ignored) wins, else a single partial
/// match; several exact matches (same name in two nations) are ambiguous.
pub fn find_by_name<T: Copy>(
    items: impl Iterator<Item = (T, String)>,
    query: &str,
) -> Result<T, String> {
    find_labelled(items.map(|(item, name)| (item, name.clone(), name)), query)
}

/// `find_by_name` over `(item, name, label)`: an ambiguity lists the labels.
pub fn find_labelled<T: Copy>(
    items: impl Iterator<Item = (T, String, String)>,
    query: &str,
) -> Result<T, String> {
    let wanted = query.to_lowercase();
    let (mut exact, mut partial) = (Vec::new(), Vec::new());
    for (item, name, label) in items {
        let lower = name.to_lowercase();
        if lower == wanted {
            exact.push((item, label));
        } else if lower.contains(&wanted) {
            partial.push((item, label));
        }
    }
    let candidates = if exact.is_empty() { partial } else { exact };
    match candidates[..] {
        [(item, _)] => Ok(item),
        [] => Err(format!("aucun résultat pour « {query} »")),
        _ => {
            let mut names: Vec<&str> = candidates.iter().map(|(_, n)| n.as_str()).collect();
            names.sort_unstable();
            let more = if names.len() > 10 { ", …" } else { "" };
            names.truncate(10);
            Err(format!(
                "« {query} » est ambigu : {}{more}",
                names.join(", ")
            ))
        }
    }
}

/// "2026-27" for a season over two years, "2026" for a calendar year.
pub fn season_label(season: &Season) -> String {
    let (first, last) = (season.start.ymd().0, season.end.ymd().0);
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{:02}", last.rem_euclid(100))
    }
}

pub fn name_of(w: &World, name: ofm_world::NameId) -> &str {
    w.names.get(name)
}

pub fn team_name(w: &World, team: TeamId) -> String {
    let name = match w.teams[team.index()].owner {
        Owner::Club(c) => name_of(w, w.clubs[c.index()].name),
        Owner::Nation(n) => nation_name(w, n),
    };
    match w.teams[team.index()].kind {
        TeamKind::Senior | TeamKind::National => name.to_owned(),
        TeamKind::Under19 => format!("{name} (U19)"),
    }
}

/// The colours a team plays in.
pub(crate) fn colors_of(w: &World, team: TeamId) -> [[u8; 3]; 2] {
    match w.teams[team.index()].owner {
        Owner::Club(c) => w.clubs[c.index()].colors,
        Owner::Nation(n) => {
            // no one gave a nation its colours: always the same for its name
            let [a, b, c] = w.nations[n.index()].code;
            let drawn = mix64(u64::from_le_bytes([a, b, c, 0, 0, 0, 0, 0]));
            [0, 24].map(|at| [0, 8, 16].map(|i| (drawn >> (at + i)) as u8))
        }
    }
}

/// The season being played: the nation's first one not closed.
pub fn current_season(w: &World, nation: NationId) -> Option<SeasonId> {
    w.seasons_of(nation)
        .iter()
        .copied()
        .find(|s| !w.seasons[s.index()].closed)
}

pub fn competition_of(w: &World, edition: EditionId) -> &ofm_world::Competition {
    &w.competitions[w.editions[edition.index()].competition.index()]
}

pub fn signed(value: i32) -> String {
    format!("{value:+}")
}

/// Why `upper` ranks above `lower` although they have the same points.
pub fn separator_text(by: Separator, (a, b): (i32, i32)) -> String {
    let (label, show_sign) = match by {
        Separator::Decider => return "match d'appui".into(),
        Separator::Lots => return "tirage au sort".into(),
        Separator::Criterion(c) => match c {
            Criterion::GoalDifference => ("différence de buts", true),
            Criterion::GoalsFor => ("buts marqués", false),
            Criterion::HeadToHeadPoints => ("confrontations directes, points", false),
            Criterion::HeadToHeadGoalDifference => {
                ("confrontations directes, différence de buts", true)
            }
            Criterion::HeadToHeadGoalsFor => ("confrontations directes, buts marqués", false),
            Criterion::HeadToHeadAwayGoals => {
                ("confrontations directes, buts marqués à l'extérieur", false)
            }
            Criterion::Wins => ("victoires", false),
            Criterion::AwayWins => ("victoires à l'extérieur", false),
            Criterion::AwayGoalsFor => ("buts marqués à l'extérieur", false),
            Criterion::OpponentsPoints => ("points des adversaires", false),
            Criterion::OpponentsGoalDifference => ("différence de buts des adversaires", true),
            Criterion::OpponentsGoalsFor => ("buts des adversaires", false),
            // the fewer the better: compared below zero
            Criterion::Discipline => {
                return format!("points de cartons ({} contre {})", -a, -b);
            }
            Criterion::Coefficient => ("coefficient", false),
        },
    };
    if show_sign {
        format!("{label} ({} contre {})", signed(a), signed(b))
    } else {
        format!("{label} ({a} contre {b})")
    }
}

/// The league table as the league closes on it, and the points withdrawn.
pub fn table_lines(w: &World, edition: EditionId) -> Vec<String> {
    let mut lines = ranking_lines(&league_ranking(w, edition), |team| team_name(w, team));
    lines.extend(withdrawn(w, edition));
    lines
}

/// The points withdrawn from the clubs of a league, or those the clubs of a pool started with.
fn withdrawn(w: &World, edition: EditionId) -> Vec<String> {
    if competition_of(w, edition).kind == CompetitionKind::SecondStage {
        let given: Vec<String> = (head_start(w, edition).into_iter())
            .map(|(team, points)| format!("{} {points}", team_name(w, team)))
            .collect();
        let line = (!given.is_empty()).then(|| format!("Points de départ : {}", given.join(", ")));
        return line.into_iter().collect();
    }
    let mut lines = Vec::new();
    let season = w.editions[edition.index()].season;
    for s in w.sanctions.iter().filter(|s| s.season == season) {
        let team = w.senior_team(s.club);
        if let Penalty::Points(points) = s.penalty
            && w.teams_in_edition(edition).any(|t| t == team)
        {
            lines.push(format!("{} : {points} points retirés", team_name(w, team)));
        }
    }
    lines
}

/// One line per team, then one per tie-break.
pub fn ranking_lines(ranking: &Ranking, name: impl Fn(TeamId) -> String) -> Vec<String> {
    let names: Vec<String> = ranking.rows.iter().map(|r| name(TeamId(r.team))).collect();
    let width = names
        .iter()
        .map(|n| n.chars().count())
        .max()
        .unwrap_or(0)
        .max("Équipe".chars().count());
    let mut lines = vec![format!(
        "{:>3} {:<width$} {:>2} {:>2} {:>2} {:>2} {:>3} {:>3} {:>4} {:>3}",
        "Pos", "Équipe", "J", "G", "N", "P", "BP", "BC", "Diff", "Pts"
    )];
    for (i, (row, name)) in ranking.rows.iter().zip(&names).enumerate() {
        let diff = i32::from(row.goals_for) - i32::from(row.goals_against);
        lines.push(format!(
            "{:>3} {name:<width$} {:>2} {:>2} {:>2} {:>2} {:>3} {:>3} {:>4} {:>3}",
            i + 1,
            row.played,
            row.won,
            row.drawn,
            row.lost,
            row.goals_for,
            row.goals_against,
            signed(diff),
            row.points
        ));
    }
    if ranking.rows.iter().all(|r| r.played == 0) {
        lines.push("(aucun match joué)".into()); // every pair would be settled by lots
        return lines;
    }
    lines.extend(split_lines(ranking, &names));
    lines
}

/// Why clubs level on points rank as they do.
fn split_lines(ranking: &Ranking, names: &[String]) -> Vec<String> {
    (ranking.splits.iter())
        .map(|split| {
            format!(
                "{} devant {} : {}",
                names[split.upper],
                names[split.upper + 1],
                separator_text(split.by, split.values)
            )
        })
        .collect()
}

/// What a league table does not say by itself: points withdrawn and tie-breaks.
pub(crate) fn ranking_notes(w: &World, edition: EditionId, ranking: &Ranking) -> Vec<String> {
    let mut lines = withdrawn(w, edition);
    if ranking.rows.iter().any(|r| r.played > 0) {
        let names: Vec<String> = (ranking.rows.iter())
            .map(|r| team_name(w, TeamId(r.team)))
            .collect();
        lines.extend(split_lines(ranking, &names));
    }
    lines
}

pub fn weekday_text(day: Weekday) -> &'static str {
    ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."][usize::from(day.index())]
}

/// "2-1", "2-2 a.p. t.a.b. 4-3".
pub fn score_text(s: &Score) -> String {
    let (h, a) = s.total();
    let mut text = format!("{h}-{a}");
    if s.extra.is_some() {
        text.push_str(" a.p.");
    }
    if let Some((ph, pa)) = s.penalties {
        text.push_str(&format!(" t.a.b. {ph}-{pa}"));
    }
    text
}

/// The team's matches during its nation's current season, by date, the continental ones included.
pub fn season_fixtures(w: &World, team: TeamId) -> Vec<FixtureId> {
    let Some(season) = current_season(w, w.nation_of_team(team)) else {
        return Vec::new();
    };
    let dates = w.seasons[season.index()].start..=w.seasons[season.index()].end;
    let mut all: Vec<FixtureId> = (w.fixtures_of_team(team).iter().copied())
        .filter(|f| {
            let fx = &w.fixtures[f.index()];
            let of = w.editions[fx.edition.index()].season;
            let continental = w.seasons[of.index()].nation.is_none();
            of == season || continental && dates.contains(&fx.date)
        })
        .collect();
    all.sort_by_key(|f| (w.fixtures[f.index()].date, *f));
    all
}

/// `season_fixtures`, with their competition and score.
pub fn fixture_lines(w: &World, team: TeamId) -> Vec<String> {
    match_lines(w, &season_fixtures(w, team))
}

pub(crate) fn match_lines(w: &World, matches: &[FixtureId]) -> Vec<String> {
    let rows: Vec<_> = (matches.iter())
        .map(|&f| {
            let fx = &w.fixtures[f.index()];
            let mut score = (fx.score.as_ref()).map_or_else(|| "—".to_owned(), score_text);
            if let Some(first) = fx.moved_from {
                let weekday = weekday_text(first.weekday());
                score.push_str(&format!(" (décalé du {weekday} {first})"));
            }
            (
                (fx.date, f),
                format!("{} {}", fx.date, weekday_text(fx.date.weekday())),
                continental::round_label(w, fx),
                team_name(w, fx.home),
                team_name(w, fx.away),
                score,
            )
        })
        .collect();
    let width = |pick: fn(&(_, String, String, String, String, String)) -> usize| {
        rows.iter().map(pick).max().unwrap_or(0)
    };
    let (cw, hw, aw) = (
        width(|r| r.2.chars().count()),
        width(|r| r.3.chars().count()),
        width(|r| r.4.chars().count()),
    );
    rows.iter()
        .map(|(_, date, comp, home, away, score)| {
            format!("{date}  {comp:<cw$}  {home:>hw$} – {away:<aw$}  {score}")
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// Winner of the edition of `kind` and `tier` of a season, if there is one.
pub fn winner(w: &World, season: SeasonId, kind: CompetitionKind, tier: u8) -> Option<String> {
    let edition = w.editions_of_season(season).iter().copied().find(|&e| {
        let c = competition_of(w, e);
        (c.kind, c.tier) == (kind, tier)
    })?;
    let first = |o: &&Outcome| match kind {
        CompetitionKind::League => o.position == 1,
        _ => matches!(o.reason, Reason::Won { .. }),
    };
    let outcome = w
        .outcomes_of(edition)
        .iter()
        .map(|o| &w.outcomes[o.index()])
        .find(first)?;
    Some(team_name(w, outcome.team))
}

/// Teams that changed division between a season and the nation's next one, by destination:
/// (promoted, relegated). A promoted team goes to a lower tier number.
pub fn movements(
    w: &World,
    season: SeasonId,
) -> (BTreeMap<u8, Vec<String>>, BTreeMap<u8, Vec<String>>) {
    let (mut up, mut down) = (BTreeMap::new(), BTreeMap::new());
    let nation = w.season_nation(season);
    let seasons = w.seasons_of(nation);
    let Some(next) = seasons
        .iter()
        .position(|&s| s == season)
        .and_then(|i| seasons.get(i + 1))
    else {
        return (up, down);
    };
    let on = w.seasons[next.index()].start;
    for &e in w.editions_of_season(season) {
        let c = competition_of(w, e);
        if c.kind != CompetitionKind::League {
            continue;
        }
        for team in w.teams_in_edition(e) {
            let Some(to) = w.league_at(team, on).map(|to| competition_of(w, to).tier) else {
                continue;
            };
            let moves = match to.cmp(&c.tier) {
                std::cmp::Ordering::Less => &mut up,
                std::cmp::Ordering::Greater => &mut down,
                std::cmp::Ordering::Equal => continue,
            };
            moves
                .entry(to)
                .or_insert_with(Vec::new)
                .push(team_name(w, team));
        }
    }
    (up, down)
}

/// Honours of a nation, season by season: champion, cup, supercup, promotions and relegations.
pub fn honours_lines(w: &World, nation: NationId) -> Vec<String> {
    let mut lines = vec![name_of(w, w.nations[nation.index()].name).to_owned()];
    let profile = &w.rules.profiles[usize::from(w.nations[nation.index()].profile)];
    let apart = profile.league_cup.as_ref().and_then(|cup| cup.division);
    let second = apart.map_or("Coupe de la ligue".to_owned(), |d| {
        format!("Coupe de la division {d}")
    });
    for &s in w.seasons_of(nation) {
        let season = &w.seasons[s.index()];
        if !season.closed {
            continue;
        }
        let note = if season.synthetic {
            " (saison inventée)"
        } else {
            ""
        };
        lines.push(format!("  Saison {}{note}", season_label(season)));
        for (label, kind, tier) in [
            ("Champion", CompetitionKind::League, 1),
            ("Coupe", CompetitionKind::Cup, 0),
            (&second, CompetitionKind::Cup, 1),
            ("Supercoupe", CompetitionKind::Supercup, 0),
        ] {
            if let Some(team) = winner(w, s, kind, tier) {
                lines.push(format!("    {label} : {team}"));
            }
        }
        let (up, down) = movements(w, s);
        for (label, moves) in [("Montées", up), ("Descentes", down)] {
            for (tier, teams) in moves {
                lines.push(format!(
                    "    {label} en division {tier} : {}",
                    teams.join(", ")
                ));
            }
        }
    }
    lines
}

/// The competition of one of these `kinds` named `query`, the first top division without a name.
pub fn find_competition(
    w: &World,
    query: Option<&str>,
    kinds: &[CompetitionKind],
) -> Result<CompetitionId, String> {
    let ids = || (0..w.competitions.len()).map(CompetitionId::from_index);
    let of = |c: CompetitionId| &w.competitions[c.index()];
    match query {
        Some(query) => find_by_name(
            ids()
                .filter(|&c| kinds.contains(&of(c).kind))
                .map(|c| (c, name_of(w, of(c).name).to_owned())),
            query,
        ),
        None => ids()
            .find(|&c| of(c).kind == CompetitionKind::League && of(c).tier == 1)
            .ok_or_else(|| "aucun championnat dans ce monde".into()),
    }
}

/// The edition of a competition for the season under way.
pub fn edition_under_way(w: &World, competition: CompetitionId) -> Result<EditionId, String> {
    let c = &w.competitions[competition.index()];
    let season = match c.nation {
        Some(nation) => current_season(w, nation),
        None if c.kind == CompetitionKind::International => {
            let last = w.editions_of_competition(competition).last();
            return last
                .copied()
                .ok_or_else(|| "cette compétition n'a pas encore commencé".into());
        }
        None => w.continental_seasons().last().copied(),
    }
    .ok_or("aucune saison en cours")?;
    w.edition_of(competition, season)
        .ok_or_else(|| "cette compétition ne se joue pas cette saison".into())
}

/// "Name — saison 2026-27"; "Name 2028" between nations.
pub fn edition_title(w: &World, edition: EditionId) -> String {
    if let Some(title) = international::title(w, edition) {
        return title;
    }
    let season = w.editions[edition.index()].season;
    let name = name_of(w, competition_of(w, edition).name);
    format!(
        "{name} — saison {}",
        season_label(&w.seasons[season.index()])
    )
}

pub fn find_nation(w: &World, query: &str) -> Result<NationId, String> {
    find_by_name(
        (w.nations.iter().enumerate())
            .map(|(i, n)| (NationId::from_index(i), name_of(w, n.name).to_owned())),
        query,
    )
}

/// The club named `query`, among those of `nation` when given; an ambiguity names each nation.
pub fn find_club(w: &World, query: &str, nation: Option<&str>) -> Result<ClubId, String> {
    let nation = nation.map(|n| find_nation(w, n)).transpose()?;
    let of = |c: &ofm_world::Club| w.cities[c.city.index()].nation;
    find_labelled(
        (w.clubs.iter().enumerate())
            .filter(|(_, c)| nation.is_none_or(|n| of(c) == n))
            .map(|(i, c)| {
                let name = name_of(w, c.name);
                let label = format!("{name} ({})", name_of(w, w.nations[of(c).index()].name));
                (ClubId::from_index(i), name.to_owned(), label)
            }),
        query,
    )
}

/// The first team of the club named `query` (`find_club`).
pub fn find_team(w: &World, query: &str, nation: Option<&str>) -> Result<TeamId, String> {
    let club = find_club(w, query, nation)?;
    let teams = w.teams_of_club(club).iter().copied();
    (teams.into_iter())
        .find(|t| w.teams[t.index()].kind == TeamKind::Senior)
        .ok_or_else(|| "ce club n'a pas d'équipe première".into())
}

#[cfg(test)]
mod tests {
    use ofm_core::Date;
    use ofm_world::{GenParams, WorldSize};

    use super::*;
    use crate::tests::rules;

    #[test]
    fn find_by_name_cases() {
        let items = || {
            [
                (1, "Orsk FC".to_string()),
                (2, "Orsk Rovers".to_string()),
                (3, "Étoile Varn".to_string()),
            ]
            .into_iter()
        };
        assert_eq!(find_by_name(items(), "orsk fc"), Ok(1));
        assert_eq!(find_by_name(items(), "étoile"), Ok(3));
        let ambiguous = find_by_name(items(), "Orsk").unwrap_err();
        assert_eq!(ambiguous, "« Orsk » est ambigu : Orsk FC, Orsk Rovers");
        assert_eq!(
            find_by_name(items(), "Zzz").unwrap_err(),
            "aucun résultat pour « Zzz »"
        );
        let many = (0..30).map(|i| (i, format!("Club {i:02}")));
        assert_eq!(
            find_by_name(many, "club").unwrap_err().matches(',').count(),
            10
        );
    }

    #[test]
    fn find_by_name_refuses_two_identical_names() {
        let twins = || [(1, "Orsk FC".to_string()), (2, "orsk fc".to_string())].into_iter();
        assert!(
            find_by_name(twins(), "Orsk FC")
                .unwrap_err()
                .contains("ambigu")
        );
        // an exact match still beats longer names that merely contain it
        let nested = [(1, "Orsk".to_string()), (2, "Orsk Rovers".to_string())].into_iter();
        assert_eq!(find_by_name(nested, "orsk"), Ok(1));
    }

    #[test]
    fn homonymous_clubs_show_their_nation_and_are_told_apart() {
        let params = GenParams {
            nations: 2,
            ..GenParams::preset(WorldSize::Demo)
        };
        let mut w = ofm_world::generate(&params, &rules(), 7);
        let nation_of = |w: &World, c: usize| w.cities[w.clubs[c].city.index()].nation;
        let other = (1..w.clubs.len())
            .find(|&c| nation_of(&w, c) != nation_of(&w, 0))
            .unwrap();
        w.clubs[other].name = w.clubs[0].name;
        let club = name_of(&w, w.clubs[0].name).to_owned();
        let nation = |c| name_of(&w, w.nations[nation_of(&w, c).index()].name).to_owned();
        let mut listed = [
            format!("{club} ({})", nation(0)),
            format!("{club} ({})", nation(other)),
        ];
        listed.sort_unstable();
        assert_eq!(
            find_club(&w, &club, None),
            Err(format!("« {club} » est ambigu : {}", listed.join(", ")))
        );
        assert_eq!(
            find_club(&w, &club, Some(&nation(other))),
            Ok(ofm_world::ClubId::from_index(other))
        );
        assert_eq!(
            find_club(&w, &club, Some("Zzz")),
            Err("aucun résultat pour « Zzz »".to_owned())
        );
    }

    #[test]
    fn formatting_on_a_demo_season() {
        let mut sim = ofm_sim::new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_seasons(1);
        let w = sim.world();
        let season = w.seasons_of(NationId(0))[1]; // [0] is the invented season
        let top = w.editions_of_season(season)[0]; // open_season creates the top division first
        let lines = table_lines(w, top);
        assert!(lines[0].starts_with("Pos"));
        assert!(lines.len() > w.entries_of(top).len());
        let honours = honours_lines(w, NationId(0));
        assert!(honours.iter().any(|l| l.contains("saison inventée")));
        assert!(honours.iter().any(|l| l.contains("Montées")));
        let team = w.teams_in_edition(top).next().unwrap();
        assert!(
            fixture_lines(w, team)
                .iter()
                .any(|l| l.contains("sam.") || l.contains("dim."))
        );
    }

    #[test]
    fn season_labels() {
        let d = |y, m, day| Date::from_ymd(y, m, day).unwrap();
        let mut season = Season {
            nation: Some(NationId(0)),
            start: d(2026, 8, 1),
            end: d(2027, 5, 30),
            closed: false,
            international: false,
            synthetic: false,
        };
        assert_eq!(season_label(&season), "2026-27");
        season.end = d(2026, 12, 20);
        assert_eq!(season_label(&season), "2026");
        (season.start, season.end) = (d(2099, 8, 1), d(2100, 5, 30));
        assert_eq!(season_label(&season), "2099-00");
    }
}
