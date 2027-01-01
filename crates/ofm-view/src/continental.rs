//! Continental competitions on the command line.

use std::collections::{BTreeMap, BTreeSet};

use ofm_rules::{
    AccessRank, Confederation, ContinentalCompetition, Path, Place, Stage, Via, domestic_berths,
};
use ofm_sim::{
    club_coefficient, exempt_rounds, league_phase_ranking, nation_ranking, nation_values,
    qualifying_season, tie_winner,
};
use ofm_world::{
    CompetitionKind, EditionId, Fixture, NationId, Qualification, Reason, Score, SeasonId, TeamId,
    TeamKind, World,
};

use crate::{
    competition_of, international, market, name_of, ranking_lines, score_text, season_label, short,
    team_name,
};

/// Clubs listed by `coefficients --clubs`.
const TOP_CLUBS: usize = 40;

const NOTHING: &str = "aucune compétition continentale dans ce monde";

pub(crate) fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Q1 => "1er tour préliminaire",
        Stage::Q2 => "2e tour préliminaire",
        Stage::Q3 => "3e tour préliminaire",
        Stage::Playoff => "barrage de qualification",
        Stage::League => "phase de ligue",
        Stage::KnockoutPlayoff => "barrages",
        Stage::Last16 => "8es de finale",
        Stage::Quarter => "quarts de finale",
        Stage::Semi => "demi-finales",
        Stage::Final => "finale",
    }
}

pub(crate) fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

/// "1re", "2e": a nation's rank.
pub(crate) fn rank_text(rank: usize) -> String {
    if rank == 1 {
        "1re".into()
    } else {
        format!("{rank}e")
    }
}

/// "1er", "2e": a club's position.
fn position_text(position: u16) -> String {
    if position == 1 {
        "1er".into()
    } else {
        format!("{position}e")
    }
}

/// Thousandths of a point as "12,345".
fn thousandths(points: u32) -> String {
    format!("{},{:03}", points / 1000, points % 1000)
}

fn nation_code(w: &World, nation: NationId) -> String {
    String::from_utf8_lossy(&w.nations[nation.index()].code).into_owned()
}

/// "Club (ABC)"; a nation by its name alone.
fn club_label(w: &World, team: TeamId) -> String {
    if w.teams[team.index()].nation().is_some() {
        return team_name(w, team);
    }
    let code = nation_code(w, w.nation_of_team(team));
    format!("{} ({code})", team_name(w, team))
}

/// The last continental season, with the rules; the error is a line for a world without them.
fn last_season(w: &World) -> Result<(SeasonId, &Confederation), String> {
    let conf = w.rules.continental.as_ref();
    let last = w.continental_seasons().last();
    Ok((*last.ok_or(NOTHING)?, conf.ok_or(NOTHING)?))
}

/// The continental season being played, with the rules; the error is a line saying why not.
fn playing(w: &World) -> Result<(SeasonId, &Confederation), String> {
    let (season, conf) = last_season(w)?;
    let s = &w.seasons[season.index()];
    if s.closed {
        let year = s.start.ymd().0 + 1;
        let on = short(conf.open.resolve(year).max(w.meta.today));
        return Err(format!(
            "la saison continentale {} s'ouvre le {on}",
            year_label(year)
        ));
    }
    Ok((season, conf))
}

/// Editions of a season with their rules, first competition first; the supercup left out.
fn competitions<'a>(
    w: &'a World,
    season: SeasonId,
    conf: &'a Confederation,
) -> impl Iterator<Item = (EditionId, &'a ContinentalCompetition)> {
    (w.editions_of_season(season).iter())
        .filter(|&&e| competition_of(w, e).kind == CompetitionKind::Continental)
        .map(|&e| {
            let tier = usize::from(competition_of(w, e).tier);
            (e, &conf.competitions[tier - 1])
        })
}

/// The competition of a match, with its round for a continental one.
pub fn round_label(w: &World, f: &Fixture) -> String {
    if let Some(label) = international::round_label(w, f) {
        return label;
    }
    let c = competition_of(w, f.edition);
    let name = name_of(w, c.name);
    let stage = Stage::from_round(f.round).filter(|_| c.kind == CompetitionKind::Continental);
    match (stage, f.leg) {
        (None, _) => name.to_owned(),
        (Some(Stage::League), matchday) => format!("{name}, journée {matchday}"),
        (Some(Stage::Final), _) => format!("{name}, finale"),
        (Some(stage), 1) => format!("{name}, {}, aller", stage_name(stage)),
        (Some(stage), _) => format!("{name}, {}, retour", stage_name(stage)),
    }
}

/// The ties of a round: scores seen from the club named first, then the one going through.
pub(crate) fn tie_lines(w: &World, edition: EditionId, stage: Stage) -> Vec<String> {
    let of_round = || {
        (w.fixtures_of(edition).iter())
            .map(|f| (*f, &w.fixtures[f.index()]))
            .filter(|(_, f)| f.round == stage.round())
    };
    let leg_text = |f: &Fixture, first: TeamId| match &f.score {
        None => format!("le {}", short(f.date)),
        Some(s) if f.home == first => score_text(s),
        Some(s) => {
            let flip = |(a, b)| (b, a);
            score_text(&Score {
                home: s.away,
                away: s.home,
                extra: s.extra.map(flip),
                penalties: s.penalties.map(flip),
            })
        }
    };
    (of_round().filter(|(_, f)| f.leg == 1))
        .map(|(first, f)| {
            let back = of_round().find(|(_, g)| (g.home, g.away) == (f.away, f.home));
            let (ids, tie): (Vec<_>, Vec<_>) = [(first, f)].into_iter().chain(back).unzip();
            let legs: Vec<String> = tie.iter().map(|g| leg_text(g, f.home)).collect();
            let through = match tie.iter().all(|g| g.score.is_some()) {
                true => format!(" → {}", club_label(w, tie_winner(w, &ids))),
                false => String::new(),
            };
            let (home, away) = (club_label(w, f.home), club_label(w, f.away));
            format!("{home} – {away} : {}{through}", legs.join(", "))
        })
        .collect()
}

/// The table of the league phase and the rounds after it; before its draw, the qualifying rounds.
pub fn edition_lines(w: &World, edition: EditionId) -> Vec<String> {
    let ranking = league_phase_ranking(w, edition);
    let drawn = !ranking.rows.is_empty();
    let mut lines = Vec::new();
    if drawn {
        lines = ranking_lines(&ranking, |team| club_label(w, team));
        lines.extend(relaxed_line(w, edition));
    }
    for stage in Stage::ALL {
        if stage == Stage::League || stage.is_qualifying() == drawn {
            continue;
        }
        let ties = tie_lines(w, edition, stage);
        if !ties.is_empty() {
            lines.push(capitalised(stage_name(stage)));
            lines.extend(ties);
        }
    }
    if lines.is_empty() {
        lines.push("(aucun tour tiré)".into());
    }
    lines
}

/// Winners of the continental competitions, season by season.
pub fn honours_lines(w: &World) -> Vec<String> {
    let mut lines = vec!["Coupes continentales".to_owned()];
    for &s in w.continental_seasons() {
        let winners: Vec<String> = (w.editions_of_season(s).iter())
            .filter_map(|&e| {
                let won = (w.outcomes_of(e).iter())
                    .map(|o| &w.outcomes[o.index()])
                    .find(|o| matches!(o.reason, Reason::Won { .. }))?;
                let name = name_of(w, competition_of(w, e).name);
                Some(format!("    {name} : {}", club_label(w, won.team)))
            })
            .collect();
        if winners.is_empty() {
            continue;
        }
        let season = &w.seasons[s.index()];
        let note = if season.synthetic {
            " (saison inventée)"
        } else {
            ""
        };
        lines.push(format!("  Saison {}{note}", season_label(season)));
        lines.extend(winners);
    }
    lines
}

/// "2026-27" for a continental season starting in `year`.
fn year_label(year: i32) -> String {
    format!("{year}-{:02}", (year + 1).rem_euclid(100))
}

/// Nations by coefficient, the season being played included, with the places this ranking gives
/// in the competitions held.
pub fn coefficient_lines(w: &World) -> Vec<String> {
    let (season, conf) = match last_season(w) {
        Ok(last) => last,
        Err(line) => return vec![line],
    };
    let last = w.seasons[season.index()].start.ymd().0;
    let years = last - i32::from(conf.seasons) + 1..=last;
    let held: Vec<u8> = competitions(w, season, conf).map(|(_, c)| c.tier).collect();
    let names: Vec<&str> = w.nations.iter().map(|n| name_of(w, n.name)).collect();
    let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
    let mut header = format!("{:>4} {:<width$}", "Rang", "Nation");
    for year in years {
        header += &format!(" {:>7}", year_label(year));
    }
    let places_in = year_label(last + i32::from(conf.access_delay));
    let mut lines = vec![format!("{header} {:>8}  Places {places_in}", "Total")];
    for (rank, (nation, values)) in (1u8..).zip(nation_values(w, last)) {
        let mut line = format!("{rank:>4} {:<width$}", names[nation.index()]);
        for &value in &values {
            line += &format!(" {:>7}", thousandths(value));
        }
        let access = AccessRank {
            rank,
            cup_rank: rank,
            performance: false,
        };
        let berths = domestic_berths(conf, access);
        let places: Vec<String> = (held.iter())
            .map(|&tier| {
                let here = |b: &&(_, _)| in_tier(b, tier);
                format!("C{tier} {}", berths.iter().filter(here).count())
            })
            .collect();
        let total = thousandths(values.iter().sum());
        lines.push(format!("{line} {total:>8}  {}", places.join(" · ")));
    }
    lines
}

fn in_tier((berth, _): &(ofm_rules::Berth, Place), tier: u8) -> bool {
    berth.competition + 1 == tier
}

/// The best clubs by coefficient at the end of the last closed season, the one draws use.
pub fn club_coefficient_lines(w: &World) -> Vec<String> {
    let season = match last_season(w) {
        Ok((season, _)) => &w.seasons[season.index()],
        Err(line) => return vec![line],
    };
    let last = season.start.ymd().0 - i32::from(!season.closed);
    let mut clubs: Vec<(u32, TeamId)> = (0..w.teams.len())
        .map(TeamId::from_index)
        .filter(|t| w.teams[t.index()].kind == TeamKind::Senior)
        .map(|t| (club_coefficient(w, t, last), t))
        .collect();
    clubs.sort_by_key(|&(points, team)| (std::cmp::Reverse(points), team));
    let mut lines = vec![format!("Rang   Points  Club (fin {})", year_label(last))];
    lines.extend(
        (1..)
            .zip(clubs)
            .take(TOP_CLUBS)
            .map(|(rank, (points, team))| {
                format!(
                    "{rank:>4} {:>8}  {}",
                    thousandths(points),
                    club_label(w, team)
                )
            }),
    );
    lines
}

/// Whether the draw of a league phase had to go beyond two opponents of one nation, or oppose
/// compatriots, for want of nations: read from its matches.
fn relaxed_line(w: &World, edition: EditionId) -> Option<String> {
    let mut met: BTreeMap<(TeamId, NationId), u32> = BTreeMap::new();
    let mut compatriots = 0;
    for f in (w.fixtures_of(edition).iter()).map(|f| &w.fixtures[f.index()]) {
        if f.round != Stage::League.round() {
            continue;
        }
        let (home, away) = (w.nation_of_team(f.home), w.nation_of_team(f.away));
        *met.entry((f.home, away)).or_default() += 1;
        *met.entry((f.away, home)).or_default() += 1;
        compatriots += u32::from(home == away);
    }
    let crowded: BTreeSet<TeamId> = (met.iter().filter(|&(_, &n)| n > 2))
        .map(|(&(team, _), _)| team)
        .collect();
    let mut parts = Vec::new();
    if !crowded.is_empty() {
        parts.push(format!(
            "plus de deux adversaires d'une même nation (clubs concernés : {})",
            crowded.len()
        ));
    }
    if compatriots > 0 {
        parts.push(format!("matchs entre compatriotes : {compatriots}"));
    }
    (!parts.is_empty()).then(|| {
        format!(
            "Tirage assoupli, trop peu de nations : {}",
            parts.join(" ; ")
        )
    })
}

/// The winner of a cup of a season: 0 for the national one, 1 for that of the leagues.
fn cup_winner(w: &World, season: SeasonId, tier: u8) -> Option<TeamId> {
    let cup = (w.editions_of_season(season).iter()).find(|&&e| {
        let c = competition_of(w, e);
        (c.kind, c.tier) == (CompetitionKind::Cup, tier)
    })?;
    let mut outcomes = w.outcomes_of(*cup).iter().map(|o| &w.outcomes[o.index()]);
    Some(
        outcomes
            .find(|o| matches!(o.reason, Reason::Won { .. }))?
            .team,
    )
}

/// Whether the cup of the leagues of a nation gives one of its places.
fn second_cup_counts(w: &World, nation: NationId) -> bool {
    let profile = &w.rules.profiles[usize::from(w.nations[nation.index()].profile)];
    let cup = profile.league_cup.as_ref();
    cup.is_some_and(|cup| cup.continental_place)
}

/// A place goes down the table when the winner of a cup is already better placed, or when a club took
/// the performance spot of the nation instead of its own place.
fn passed_down_text(w: &World, team: TeamId, position: u8, year: i32) -> String {
    let nation = w.nation_of_team(team);
    let season = qualifying_season(w, nation, year);
    let second = second_cup_counts(w, nation);
    let better = |winner: &TeamId| {
        let leagues = season.map_or(&[][..], |s| w.editions_of_season(s));
        let mut outcomes = (leagues.iter())
            .filter(|&&e| {
                let c = competition_of(w, e);
                c.kind == CompetitionKind::League && c.tier == 1
            })
            .flat_map(|&e| w.outcomes_of(e))
            .map(|o| &w.outcomes[o.index()]);
        outcomes.any(|o| o.team == *winner && o.position < position.into())
    };
    let won = |tier| season.and_then(|s| cup_winner(w, s, tier)).filter(better);
    let left = |winner, what: &str| {
        let name = team_name(w, winner);
        format!("place laissée par {name}, vainqueur de {what} et mieux classé")
    };
    let from = match (won(0), won(1).filter(|_| second)) {
        (Some(one), Some(other)) if one == other => {
            let name = team_name(w, one);
            format!("place laissée par {name}, vainqueur des deux coupes et mieux classé")
        }
        (Some(one), Some(other)) => format!(
            "places laissées par {} et {}, vainqueurs des coupes et mieux classés",
            team_name(w, one),
            team_name(w, other)
        ),
        (Some(winner), None) => left(winner, "la coupe"),
        (None, Some(winner)) => left(winner, "la coupe de la ligue"),
        (None, None) => {
            "place laissée par le club qui a pris la place de performance de sa nation".into()
        }
    };
    format!("{} du championnat, {from}", position_text(position.into()))
}

/// Why an entry starts elsewhere than the access list says, if it does.
fn moved_text(
    conf: &Confederation,
    c: &ContinentalCompetition,
    stage: Stage,
    q: &Qualification,
) -> &'static str {
    if matches!(q.via, Via::Titleholder { .. } | Via::Dropped { .. }) {
        return "";
    }
    let access = AccessRank {
        rank: q.nation_rank,
        cup_rank: q.nation_rank,
        performance: true,
    };
    let listed: Vec<Stage> = (domestic_berths(conf, access).iter())
        .filter(|b| in_tier(b, c.tier))
        .map(|(berth, _)| berth.stage)
        .collect();
    if listed.contains(&stage) {
        ""
    } else if stage == Stage::Playoff && listed.contains(&Stage::League) {
        ", descendu de la phase de ligue faute de place"
    } else {
        ", monté par rééquilibrage (place de tenant du titre libérée)"
    }
}

fn via_text(via: Via, conf: &Confederation) -> String {
    let name = |k: u8| &conf.competitions[usize::from(k)].name;
    match via {
        Via::League { position: 1 } => "champion national".into(),
        Via::League { position } => format!("{} du championnat", position_text(position.into())),
        Via::Cup => "vainqueur de la coupe nationale".into(),
        Via::LeagueCup => "vainqueur de la coupe de la ligue".into(),
        Via::PassedDown { .. } => unreachable!("told by passed_down_text"),
        Via::Titleholder { competition } => format!("tenant du titre ({})", name(competition)),
        Via::Performance { position } => format!(
            "{} du championnat, place de performance de sa nation",
            position_text(position.into())
        ),
        Via::Dropped { competition, stage } => format!(
            "éliminé de la compétition {} au {}",
            name(competition),
            stage_name(stage)
        ),
    }
}

/// Why a club plays the continental season, and where; or why it does not.
pub fn qualification_lines(w: &World, team: TeamId) -> Vec<String> {
    let (season, conf) = match playing(w) {
        Ok(playing) => playing,
        Err(line) => return vec![line],
    };
    let label = season_label(&w.seasons[season.index()]);
    let year = w.seasons[season.index()].start.ymd().0;
    let entries: Vec<_> = competitions(w, season, conf)
        .flat_map(|(e, c)| w.entries_of(e).iter().map(move |&entry| (entry, c)))
        .collect();
    let mut lines = Vec::new();
    for &(entry, c) in &entries {
        let row = &w.entries[entry.index()];
        if row.team != team {
            continue;
        }
        let q = w.qualification_of(entry).expect("a continental entry");
        let entered = Stage::from_round(row.round).expect("a stage");
        let exempt = exempt_rounds(w, entry);
        let played = (Stage::ALL.into_iter())
            .find(|s| s.round() >= row.round && !exempt.contains(s))
            .expect("a league phase follows");
        let mut start = stage_name(played).to_owned();
        if !exempt.is_empty() {
            let rounds: Vec<&str> = exempt.iter().map(|&s| stage_name(s)).collect();
            start += &format!(" (exempté : {})", rounds.join(", "));
        }
        let path = match q.path {
            Some(Path::Champions) => ", voie des champions",
            Some(Path::Main) => ", voie principale",
            None => "",
        };
        let via = match q.via {
            Via::PassedDown { position } => passed_down_text(w, team, position, year),
            via => via_text(via, conf),
        };
        lines.push(format!(
            "  {} : {start}{path} — {via}, nation classée {}{}",
            c.name,
            rank_text(q.nation_rank.into()),
            moved_text(conf, c, entered, q)
        ));
    }
    if !lines.is_empty() {
        lines.insert(
            0,
            format!("{} : qualifié pour {label}", club_label(w, team)),
        );
        return lines;
    }
    lines.push(format!(
        "{} : non qualifié pour {label}",
        club_label(w, team)
    ));
    if let Some(parent) = w.parent_of(team) {
        lines.push(format!(
            "  Équipe réserve de {} : elle ne joue ni la coupe ni dans la division de son club, et ne peut pas se qualifier",
            market::club_name(w, parent)
        ));
        return lines;
    }
    let nation = w.nation_of_team(team);
    let ranking = nation_ranking(w, year - i32::from(conf.access_delay));
    let rank = 1 + ranking.iter().position(|&n| n == nation).expect("ranked");
    let standing = qualifying_season(w, nation, year).map(|s| {
        let label = season_label(&w.seasons[s.index()]);
        let league = |e: &&EditionId| competition_of(w, **e).kind == CompetitionKind::League;
        let place = (w.editions_of_season(s).iter().filter(league)).find_map(|&e| {
            let mut outcomes = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
            let position = outcomes.find(|o| o.team == team)?.position;
            let name = name_of(w, competition_of(w, e).name);
            Some(format!("{} de {name}", position_text(position)))
        });
        let place = place.unwrap_or_else(|| "hors de la première division".into());
        format!("{place} en {label}, ")
    });
    lines.push(format!(
        "  {}nation classée {}",
        standing.unwrap_or_default(),
        rank_text(rank)
    ));
    // The places its nation used, and the last one that a league position gave.
    let (mut places, mut lowest) = (Vec::new(), None);
    for (e, c) in competitions(w, season, conf) {
        let mut here: Vec<Via> = (w.entries_of(e).iter())
            .filter(|entry| w.nation_of_team(w.entries[entry.index()].team) == nation)
            .map(|&entry| w.qualification_of(entry).expect("a continental entry").via)
            .filter(|via| !matches!(via, Via::Dropped { .. }))
            .collect();
        here.sort_by_key(|&via| (league_position(via).unwrap_or(u8::MAX), via));
        lowest = lowest.max(here.iter().filter_map(|&via| league_position(via)).max());
        if !here.is_empty() {
            let texts: Vec<String> = (here.iter())
                .map(|&via| match (league_position(via), via) {
                    (Some(position), _) => position_text(position.into()),
                    (None, Via::Cup) => "vainqueur de la coupe".into(),
                    (None, _) => "tenant du titre".into(),
                })
                .collect();
            places.push(format!("{} ({})", c.name, texts.join(", ")));
        }
    }
    if places.is_empty() {
        lines.push("  Aucune place pour cette nation".into());
    } else {
        lines.push(format!("  Places de la nation : {}", places.join(" · ")));
    }
    if let Some(position) = lowest {
        let cups = match second_cup_counts(w, nation) {
            true => "l'une des deux coupes",
            false => "la coupe nationale",
        };
        lines.push(format!(
            "  Il fallait finir {} au moins, ou gagner {cups}",
            position_text(position.into())
        ));
    }
    lines
}

fn league_position(via: Via) -> Option<u8> {
    match via {
        Via::League { position } | Via::PassedDown { position } | Via::Performance { position } => {
            Some(position)
        }
        Via::Cup | Via::LeagueCup | Via::Titleholder { .. } | Via::Dropped { .. } => None,
    }
}

/// The continental season being played: competitions, their size and their next matches.
pub fn info_lines(w: &World) -> Vec<String> {
    let (season, conf) = match playing(w) {
        Ok(playing) => playing,
        Err(line) => return vec![line],
    };
    let label = season_label(&w.seasons[season.index()]);
    let mut lines: Vec<String> = competitions(w, season, conf)
        .map(|(e, c)| {
            let size = w.continental_edition(e).map_or(0, |plan| plan.size);
            let next = (w.fixtures_of(e).iter())
                .map(|f| &w.fixtures[f.index()])
                .filter(|f| f.score.is_none())
                .min_by_key(|f| f.date);
            let next = match next {
                Some(f) => format!("{} le {}", round_label(w, f), short(f.date)),
                None => format!("{}, plus de match prévu", c.name),
            };
            format!("  phase de ligue à {size} : {next}")
        })
        .collect();
    let title = format!("saison continentale {label}");
    if lines.is_empty() {
        return vec![format!("{title} : aucune compétition, trop peu de nations")];
    }
    lines.insert(0, title);
    lines
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::LazyLock;

    use ofm_core::Date;
    use ofm_rules::Via;
    use ofm_sim::{league_phase_ranking, nation_ranking, new_game};
    use ofm_world::generate::PERSONS_PER_CLUB;
    use ofm_world::{EditionId, GenParams, NationId, TeamId, World, WorldSize};

    use super::*;
    use crate::tests::rules;
    use crate::{fixture_lines, name_of, team_name};

    fn world_on(y: i32, m: u8, d: u8) -> World {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        sim.advance_until(Date::from_ymd(y, m, d).unwrap());
        sim.into_world()
    }

    /// The standard world during the league phases.
    static AUTUMN: LazyLock<World> = LazyLock::new(|| world_on(2026, 11, 1));

    fn first_edition(w: &World) -> EditionId {
        w.editions_of_season(*w.continental_seasons().last().unwrap())[0]
    }

    #[test]
    fn table_shows_nations_and_what_separates_level_clubs() {
        let w = &*AUTUMN;
        let e = first_edition(w);
        let lines = edition_lines(w, e);
        let size = usize::from(w.continental_edition(e).unwrap().size);
        assert!(lines[0].starts_with("Pos"));
        let leader = TeamId(league_phase_ranking(w, e).rows[0].team);
        let nation = &w.nations[w.nation_of_team(leader).index()];
        let code = String::from_utf8_lossy(&nation.code);
        assert!(lines[1].contains(&format!("{} ({code})", team_name(w, leader))));
        assert!(lines[size].trim_start().starts_with(&size.to_string()));
        assert!(lines[size + 1..].iter().any(|l| l.contains(" devant ")));
    }

    #[test]
    fn ties_are_listed_with_both_legs_and_the_club_going_through() {
        let w = world_on(2027, 6, 10);
        let lines = edition_lines(&w, first_edition(&w));
        let at = |title: &str| lines.iter().position(|l| l == title).expect(title);
        let (last16, quarters) = (at("8es de finale"), at("Quarts de finale"));
        assert_eq!(quarters - last16, 1 + 8);
        for line in &lines[last16 + 1..quarters] {
            assert!(
                line.contains(" – ") && line.contains(", ") && line.contains(" → "),
                "{line}"
            );
        }
        let last = lines.last().unwrap();
        assert_eq!(lines[lines.len() - 2], "Finale");
        let honours = honours_lines(&w);
        let champion = last.split(" → ").nth(1).unwrap();
        assert!(
            honours.iter().any(|l| l.contains(champion)),
            "{champion} {honours:?}"
        );
        assert!(honours.iter().any(|l| l.contains("Saison 2026-27")));
        assert!(honours.iter().any(|l| l.contains("saison inventée")));
        assert!(
            honours
                .iter()
                .any(|l| l.contains("Supercoupe Continentale : "))
        );
    }

    #[test]
    fn qualifying_rounds_are_listed_before_the_league_phase() {
        let w = world_on(2026, 8, 1);
        let lines = edition_lines(&w, first_edition(&w));
        assert!(lines[0].contains("tour préliminaire"), "{lines:?}");
    }

    #[test]
    fn qualification_explains_every_club() {
        let w = &*AUTUMN;
        let entry = *(w.entries_of(first_edition(w)).iter())
            .find(|&&e| {
                w.qualification_of(e).unwrap().via == Via::League { position: 2 }
                    && w.qualification_of(e).unwrap().nation_rank == 1
            })
            .unwrap();
        let team = w.entries[entry.index()].team;
        let text = qualification_lines(w, team).join("\n");
        assert!(
            text.contains("Coupe des Étoiles : phase de ligue"),
            "{text}"
        );
        assert!(text.contains("2e du championnat"), "{text}");
        assert!(text.contains("nation classée 1re"), "{text}");
        // A club of the same nation without any place.
        let nation = w.nation_of_team(team);
        let league = w.league_at(team, w.meta.today).unwrap();
        let out = (w.teams_in_edition(league))
            .filter(|&t| w.nation_of_team(t) == nation)
            .find(|&t| qualification_lines(w, t)[0].contains("non qualifié"))
            .unwrap();
        let text = qualification_lines(w, out).join("\n");
        for part in [
            "nation classée 1re",
            "en 2025",
            "Places de la nation : ",
            "Il fallait finir ",
        ] {
            assert!(text.contains(part), "{part} : {text}");
        }
        // Every club gets an answer.
        for t in w.teams_in_edition(league) {
            assert!(qualification_lines(w, t).len() >= 2);
        }
    }

    #[test]
    fn qualification_names_the_first_round_a_club_plays() {
        // Four nations do not fill the qualifying rounds: some direct places start lower.
        let params = GenParams {
            nations: 4,
            clubs: 4 * 62,
            persons: 4 * 62 * PERSONS_PER_CLUB,
            ..GenParams::preset(WorldSize::Standard)
        };
        let mut sim = new_game(&params, rules(), 42).unwrap();
        sim.advance_until(Date::from_ymd(2026, 9, 20).unwrap());
        assert!(first_rounds(&AUTUMN).0 > 0);
        assert!(first_rounds(sim.world()).1 > 0);
    }

    /// Checks the round `qualification` names for every club; counts the exempt ones and those
    /// moved down from the league phase.
    fn first_rounds(w: &World) -> (u32, u32) {
        let season = *w.continental_seasons().last().unwrap();
        let conf = w.rules.continental.as_ref().unwrap();
        let (mut exempt, mut moved_down) = (0, 0);
        for (e, c) in competitions(w, season, conf) {
            for &entry in w.entries_of(e) {
                let row = &w.entries[entry.index()];
                let first = (w.fixtures_of(e).iter())
                    .map(|f| &w.fixtures[f.index()])
                    .find(|f| f.home == row.team || f.away == row.team)
                    .unwrap();
                let text = qualification_lines(w, row.team);
                let line = text
                    .iter()
                    .find(|l| l.contains(&format!("  {} : ", c.name)));
                let line = line.unwrap();
                let stage = stage_name(Stage::from_round(first.round).unwrap());
                assert!(line.contains(&format!("{} : {stage}", c.name)), "{line}");
                assert_eq!(line.contains("exempté"), first.round > row.round, "{line}");
                exempt += u32::from(first.round > row.round);
                moved_down += u32::from(line.contains("faute de place"));
            }
        }
        (exempt, moved_down)
    }

    #[test]
    fn a_place_passed_down_says_who_left_it() {
        let w = &*AUTUMN;
        let season = *w.continental_seasons().last().unwrap();
        let mut seen = 0;
        for &e in w.editions_of_season(season) {
            for &entry in w.entries_of(e) {
                if let Some(q) = w.qualification_of(entry)
                    && matches!(q.via, Via::PassedDown { .. })
                {
                    let team = w.entries[entry.index()].team;
                    let nation = w.nation_of_team(team);
                    let from = qualifying_season(w, nation, 2026).unwrap();
                    let winner = cup_winner(w, from, 0).unwrap();
                    let text = qualification_lines(w, team).join("\n");
                    let by_cup = format!("place laissée par {}", team_name(w, winner));
                    assert!(
                        text.contains(&by_cup) || text.contains("place de performance"),
                        "{text}"
                    );
                    seen += 1;
                }
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn a_draw_short_of_nations_says_so() {
        // Eight nations: some clubs meet three clubs of one nation, or a compatriot.
        let w = &*AUTUMN;
        let e = first_edition(w);
        let (mut crowded, mut compatriots) = (BTreeSet::new(), 0);
        for team in w.teams_in_edition(e) {
            let mut met = std::collections::BTreeMap::new();
            for f in w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()]) {
                if f.round == Stage::League.round() && (f.home == team || f.away == team) {
                    let other = if f.home == team { f.away } else { f.home };
                    *met.entry(w.nation_of_team(other)).or_insert(0) += 1;
                }
            }
            compatriots += met.get(&w.nation_of_team(team)).copied().unwrap_or(0);
            if met.values().any(|&n| n > 2) {
                crowded.insert(team);
            }
        }
        assert!(!crowded.is_empty());
        let lines = edition_lines(w, e);
        let line = lines
            .iter()
            .find(|l| l.starts_with("Tirage assoupli"))
            .unwrap();
        assert!(
            line.contains(&format!("clubs concernés : {}", crowded.len())),
            "{line}"
        );
        assert_eq!(line.contains("compatriotes"), compatriots > 0, "{line}");
    }

    #[test]
    fn a_club_that_dropped_shows_both_competitions() {
        let w = &*AUTUMN;
        let second = w.editions_of_season(*w.continental_seasons().last().unwrap())[1];
        let entry = *(w.entries_of(second).iter())
            .find(|&&e| matches!(w.qualification_of(e).unwrap().via, Via::Dropped { .. }))
            .unwrap();
        let text = qualification_lines(w, w.entries[entry.index()].team).join("\n");
        let (up, down) = (
            text.find("Coupe des Étoiles : "),
            text.find("Coupe Continentale : "),
        );
        assert!(up.unwrap() < down.unwrap(), "{text}");
        assert!(
            text.contains("éliminé de la compétition Coupe des Étoiles"),
            "{text}"
        );
    }

    #[test]
    fn coefficients_show_five_seasons_the_total_and_the_places() {
        let w = &*AUTUMN;
        let lines = coefficient_lines(w);
        for year in ["2022-23", "2026-27", "Total", "Places 2028-29"] {
            assert!(lines[0].contains(year), "{}", lines[0]);
        }
        assert_eq!(lines.len(), 1 + 8);
        let best = nation_ranking(w, 2026)[0];
        assert!(lines[1].contains(name_of(w, w.nations[best.index()].name)));
        assert!(lines[1].contains("C1 4 · C2 2"), "{}", lines[1]);
        let clubs = club_coefficient_lines(w);
        assert_eq!(clubs.len(), 1 + 40);
    }

    #[test]
    fn thousandths_are_written_with_a_comma() {
        assert_eq!(thousandths(12_345), "12,345");
        assert_eq!(thousandths(50), "0,050");
    }

    #[test]
    fn calendar_shows_continental_rounds_and_moved_matches() {
        let w = &*AUTUMN;
        let teams: BTreeSet<TeamId> = w.teams_in_edition(first_edition(w)).collect();
        let lines: Vec<String> = teams.iter().flat_map(|&t| fixture_lines(w, t)).collect();
        assert!(
            lines
                .iter()
                .any(|l| l.contains("Coupe des Étoiles, journée 2"))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.contains("tour préliminaire, retour"))
        );
        assert!(lines.iter().any(|l| l.contains("(décalé du ")));
        // On the calendar year, the matches of this year only.
        let calendar_year = (0..8).map(NationId).find(|&n| {
            let seasons = w.seasons_of(n);
            let playing = seasons.iter().find(|s| !w.seasons[s.index()].closed);
            playing.is_some_and(|s| w.seasons[s.index()].start.ymd().1 == 1)
        });
        let team = *(teams.iter())
            .find(|&&t| Some(w.nation_of_team(t)) == calendar_year)
            .unwrap();
        assert!(
            fixture_lines(w, team)
                .iter()
                .all(|l| l.starts_with("2026-"))
        );
    }

    #[test]
    fn info_names_the_season_and_the_next_matches() {
        let text = info_lines(&AUTUMN).join("\n");
        assert!(text.contains("saison continentale 2026-27"), "{text}");
        assert!(text.contains("Coupe des Étoiles"), "{text}");
        assert!(text.contains("journée 4"), "{text}");
        let mut demo = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        demo.advance_day();
        assert!(info_lines(demo.world())[0].contains("aucune compétition"));
    }

    #[test]
    fn a_new_world_answers_before_its_first_continental_season() {
        let w = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let w = w.into_world();
        let opening = "la saison continentale 2026-27 s'ouvre le 01/07/2026";
        assert_eq!(info_lines(&w), [opening]);
        assert_eq!(qualification_lines(&w, TeamId(0)), [opening]);
        assert!(coefficient_lines(&w)[0].contains("2025-26    Total  Places 2027-28"));
        assert!(club_coefficient_lines(&w)[0].contains("2025-26"));
        assert_eq!(edition_lines(&w, first_edition(&w)), ["(aucun tour tiré)"]);
        // Rules without a confederation: a plain answer everywhere.
        let mut rules = rules();
        rules.continental = None;
        let sim = new_game(&GenParams::preset(WorldSize::Demo), rules, 7).unwrap();
        for lines in [
            info_lines(sim.world()),
            qualification_lines(sim.world(), TeamId(0)),
            coefficient_lines(sim.world()),
            club_coefficient_lines(sim.world()),
        ] {
            assert_eq!(lines, [NOTHING]);
        }
    }
}
