//! A match told and explained, and the statistics of the players.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ofm_core::Date;
use ofm_match::{Cause, Event, Goal, Kind, MAX_SQUAD, NOBODY, PlayerLine, Report, Weather, shot};
use ofm_rules::Position;
use ofm_sim::{Replay, energy_at, expected_return, replay};
use ofm_world::{
    BanReason, EditionId, Fixture, FixtureId, MatchSheet, PersonId, PlayerSeason, TeamId,
    TeamSheet, World,
};

use crate::{continental, edition_title, name_of, score_text, short, team_name, weekday_text};

/// Players listed in each ranking of a competition.
const TOP: usize = 10;

pub fn person_name(w: &World, person: PersonId) -> String {
    let p = &w.persons[person.index()];
    let name = format!("{} {}", name_of(w, p.first_name), name_of(w, p.last_name));
    name.trim_start().to_owned() // some have a single name
}

/// The last match played by `team`, or the one of `date`.
pub fn find_match(w: &World, team: TeamId, date: Option<Date>) -> Result<FixtureId, String> {
    let played = (w.fixtures_of_team(team).iter().copied())
        .filter(|f| w.fixtures[f.index()].score.is_some());
    let on = |f: &FixtureId| w.fixtures[f.index()].date;
    match date {
        Some(date) => (played.into_iter())
            .find(|f| on(f) == date)
            .ok_or_else(|| format!("ce club n'a pas joué le {date}")),
        None => (played.max_by_key(on)).ok_or_else(|| "ce club n'a pas encore joué".into()),
    }
}

pub fn position_text(position: Position) -> &'static str {
    match position {
        Position::Goalkeeper => "GB",
        Position::CentreBack => "DC",
        Position::FullBack => "LAT",
        Position::DefensiveMid => "MDF",
        Position::CentralMid => "MC",
        Position::WideMid => "ML",
        Position::AttackingMid => "MO",
        Position::Winger => "AIL",
        Position::Striker => "BU",
    }
}

/// Hundredths as "6,85".
pub fn hundredths(n: i32) -> String {
    format!("{},{:02}", n / 100, n % 100)
}

/// "+0,85", "−1,20".
fn signed(value: f64) -> String {
    let sign = if value < 0.0 { '−' } else { '+' };
    format!("{sign}{:.2}", value.abs()).replace('.', ",")
}

fn percent(part: u16, all: u16) -> String {
    match all {
        0 => "—".into(),
        _ => format!("{} %", u32::from(part) * 100 / u32::from(all)),
    }
}

/// "67'", "90+3'".
pub(crate) fn minute_text((minute, beyond): (u16, u16)) -> String {
    match beyond {
        0 => format!("{minute}'"),
        _ => format!("{minute}+{beyond}'"),
    }
}

/// How the scoring team got the ball, after "venue de".
fn origin_text(origin: Kind) -> &'static str {
    match origin {
        Kind::KickOff => "de l'engagement",
        Kind::ThrowIn => "d'une touche",
        Kind::GoalKick => "d'une sortie de but",
        Kind::Corner => "d'un corner",
        Kind::FreeKick => "d'un coup franc",
        Kind::Penalty => "d'un penalty",
        Kind::Interception => "d'une interception",
        Kind::Challenge(_) => "d'un tacle",
        Kind::Aerial => "d'un duel aérien",
        _ => "d'un ballon récupéré",
    }
}

fn goal_text(goal: &Goal, who: &impl Fn(u8) -> String) -> String {
    let (h, a) = goal.score;
    let mut text = format!(
        "{:>6}  {h}-{a}  {}",
        minute_text(goal.minute),
        who(goal.scorer)
    );
    if goal.assist != NOBODY {
        text.push_str(&format!(", passe de {}", who(goal.assist)));
    }
    let manner = if goal.flags & shot::PENALTY != 0 {
        "penalty"
    } else if goal.flags & shot::FREE_KICK != 0 {
        "coup franc direct"
    } else if goal.flags & shot::HEADER != 0 {
        "tête"
    } else {
        "tir"
    };
    text.push_str(&format!(
        " : {manner} à {} m, {} % de chances",
        goal.distance,
        (goal.chance + 5) / 10
    ));
    if goal.flags & (shot::PENALTY | shot::FREE_KICK) == 0 {
        let passes = match goal.passes {
            0 => String::new(),
            1 => "une passe, ".into(),
            n => format!("{n} passes, "),
        };
        text.push_str(&format!(
            " ; {passes}action venue {}",
            origin_text(goal.origin)
        ));
    }
    text
}

/// Changes, cards and injuries, in order.
pub(crate) fn turning_point(e: &Event, who: &impl Fn(u8) -> String) -> Option<String> {
    Some(match e.kind {
        Kind::Yellow => format!("carton jaune, {}", who(e.actor)),
        Kind::SecondYellow => format!("second jaune, expulsion, {}", who(e.actor)),
        Kind::Red => format!("carton rouge, {}", who(e.actor)),
        Kind::Injury if e.flags == 1 => format!("{} touché, continue", who(e.actor)),
        Kind::Injury => format!("{} blessé ({} jours)", who(e.actor), e.value),
        Kind::Substitution(_) => format!("{} remplace {}", who(e.other), who(e.actor)),
        Kind::TakesGloves => format!("{} prend les gants", who(e.actor)),
        Kind::Abandoned => "moins de sept joueurs : match arrêté".into(),
        _ => return None,
    })
}

fn cause_text(cause: Cause) -> &'static str {
    match cause {
        Cause::Level => "écart de niveau entre les deux onze",
        Cause::Ground => "avantage du terrain",
        Cause::Numbers => "joueurs en moins après une expulsion ou une blessure",
        Cause::Play => "occasions créées au-delà de ce que ces causes expliquent",
        Cause::Finishing => "réussite devant le but, au-delà des chances de chaque tir",
    }
}

pub(crate) fn weather_text(weather: Weather) -> &'static str {
    match weather {
        Weather::Calm => "temps calme",
        Weather::Rain => "pluie",
        Weather::Wind => "vent",
        Weather::Heat => "forte chaleur",
    }
}

/// Everything about a match played: goals, causes of the result, statistics, players.
pub fn match_lines(w: &World, fixture: FixtureId) -> Vec<String> {
    let fx = &w.fixtures[fixture.index()];
    let score = (fx.score.as_ref()).map_or_else(|| "—".into(), score_text);
    let title = format!(
        "{} {score} {}",
        team_name(w, fx.home),
        team_name(w, fx.away)
    );
    let mut place = format!(
        "{} — {} {}",
        continental::round_label(w, fx),
        weekday_text(fx.date.weekday()),
        fx.date
    );
    let (Some(sheet), Some(again)) = (w.sheet_of(fixture), replay(w, fixture)) else {
        let gone = format!(
            "le détail d'un match est gardé {} jours",
            w.rules.defaults.match_sheet_days
        );
        return vec![title, place, gone];
    };
    if let Some(referee) = sheet.referee {
        place.push_str(&format!(" — arbitre : {}", person_name(w, referee)));
    }
    place.push_str(&format!(", {}", weather_text(sheet.weather)));
    let same = if again.faithful {
        format!("rejoué à l'identique (empreinte {:08x})", sheet.fingerprint)
    } else {
        "attention : le match rejoué diffère de celui qui a compté".into()
    };
    let mut lines = vec![title, place, same];
    lines.extend(story_lines(w, fx, sheet, &again));
    lines.extend(cause_lines(w, fx, &again));
    lines.extend(figure_lines(&again.report));
    for team in 0..2 {
        lines.extend(team_lines(w, fx, sheet, &again.report, team));
    }
    lines
}

fn story_lines(w: &World, fx: &Fixture, sheet: &MatchSheet, again: &Replay) -> Vec<String> {
    let who = |player: u8| {
        let (team, i) = (Event::team_of(player), usize::from(player) % MAX_SQUAD);
        let name = person_name(w, sheet.teams[team].players[i]);
        format!("{name} ({})", team_name(w, [fx.home, fx.away][team]))
    };
    let mut lines = vec![String::new(), "Buts".into()];
    match again.report.goals[..] {
        [] => lines.push("  aucun".into()),
        ref goals => lines.extend(goals.iter().map(|g| goal_text(g, &who))),
    }
    lines.extend(shootout_lines(again, &who));
    lines.extend([String::new(), "Faits de match".into()]);
    let mut period = 1;
    for e in again.trace.events() {
        if e.kind == Kind::PeriodStart {
            period = e.value;
        }
        if let Some(text) = turning_point(e, &who) {
            let minute = minute_text(again.trace.minute(period, e.clock));
            lines.push(format!("{minute:>6}  {text}"));
        }
    }
    lines
}

/// Goals, kicks of a shoot-out and facts of a match, for a screen.
pub(crate) fn story(w: &World, fx: &Fixture, sheet: &MatchSheet, again: &Replay) -> Vec<String> {
    let mut lines = story_lines(w, fx, sheet, again);
    lines.retain(|l| !l.is_empty());
    lines
}

/// The shoot-out, kick by kick, with the running score; nothing without one.
fn shootout_lines(again: &Replay, who: &impl Fn(u8) -> String) -> Vec<String> {
    let mut scored = [0u8; 2];
    let kicks: Vec<String> = (again.trace.events().iter())
        .filter(|e| e.kind == Kind::ShootoutKick)
        .map(|e| {
            scored[Event::team_of(e.actor)] += u8::from(e.flags == 1);
            let end = if e.flags == 1 { "marqué" } else { "manqué" };
            format!("  {}-{}  {} : {end}", scored[0], scored[1], who(e.actor))
        })
        .collect();
    if kicks.is_empty() {
        return kicks;
    }
    let title = [String::new(), "Tirs au but".into()];
    title.into_iter().chain(kicks).collect()
}

/// What made the goal difference, from the heaviest cause to the lightest.
fn cause_lines(w: &World, fx: &Fixture, again: &Replay) -> Vec<String> {
    let title = format!(
        "Pourquoi ce résultat (en buts, + pour {}, − pour {})",
        team_name(w, fx.home),
        team_name(w, fx.away)
    );
    let causes = (whys(w, again).into_iter())
        .map(|(goals, text)| format!("  {}  {text}", signed(f64::from(goals))));
    [String::new(), title].into_iter().chain(causes).collect()
}

/// The causes of the goal difference, seen from the home team, the heaviest first.
pub(crate) fn whys(w: &World, again: &Replay) -> Vec<(f32, &'static str)> {
    let causes = again.report.causes(&again.input, &w.rules.matches);
    causes
        .map(|(cause, goals)| (goals, cause_text(cause)))
        .into()
}

fn figure_lines(report: &Report) -> Vec<String> {
    let rows = figures(report).map(|(name, h, a)| format!("  {h:>6}  {name:^16}  {a}"));
    [String::new(), "Statistiques".to_owned()]
        .into_iter()
        .chain(rows)
        .collect()
}

/// Each figure of a match, for the home team and the other.
pub(crate) fn figures(report: &Report) -> [(&'static str, String, String); 11] {
    let [h, a] = &report.teams;
    let expected = |n: u32| hundredths((n as i32 + 5) / 10);
    let possession = {
        let all = (h.passes + a.passes).max(1);
        let home = u32::from(h.passes) * 100 / u32::from(all);
        (format!("{home} %"), format!("{} %", 100 - home))
    };
    let count = |h: u16, a: u16| (h.to_string(), a.to_string());
    [
        ("tirs", count(h.shots, a.shots)),
        ("tirs cadrés", count(h.on_target, a.on_target)),
        (
            "buts attendus",
            (expected(h.expected), expected(a.expected)),
        ),
        ("part des passes", possession),
        (
            "passes réussies",
            (
                percent(h.completed, h.passes),
                percent(a.completed, a.passes),
            ),
        ),
        ("corners", count(h.corners, a.corners)),
        ("centres", count(h.crosses, a.crosses)),
        ("fautes", count(h.fouls, a.fouls)),
        ("hors-jeu", count(h.offsides, a.offsides)),
        ("cartons jaunes", count(h.yellows, a.yellows)),
        ("cartons rouges", count(h.reds, a.reds)),
    ]
    .map(|(name, (h, a))| (name, h, a))
}

/// Where a player of a sheet played, or plays best when he came on.
pub(crate) fn slot_position(w: &World, side: &TeamSheet, i: usize) -> Position {
    let formation = &w.rules.tactics.formations[usize::from(side.formation)];
    (formation.slots.get(i)).map_or_else(
        || w.persons[side.players[i].index()].best_position(),
        |slot| slot.position,
    )
}

/// The players of a team who played, with what made their ratings.
fn team_lines(
    w: &World,
    fx: &Fixture,
    sheet: &MatchSheet,
    report: &Report,
    team: usize,
) -> Vec<String> {
    let side = &sheet.teams[team];
    let formation = &w.rules.tactics.formations[usize::from(side.formation)];
    let name = team_name(w, [fx.home, fx.away][team]).to_uppercase();
    let mut lines = vec![String::new(), format!("{name}  {}", formation.name)];
    let played = (side.players().iter().enumerate())
        .map(|(i, &p)| (i, p, &report.players[team * MAX_SQUAD + i]))
        .filter(|(_, _, line)| line.played);
    let rows: Vec<_> = played
        .map(|(i, p, line)| {
            (
                position_text(slot_position(w, side, i)),
                person_name(w, p),
                line,
            )
        })
        .collect();
    let width = rows.iter().map(|r| r.1.chars().count()).max().unwrap_or(0);
    lines.push(format!(
        "  {:<3}  {:<width$}  {:>4}  {:>5}  {:>7}  {:>7}  {:>10}  {:>10}",
        "", "", "min", "note", "attaque", "défense", "discipline", "efficacité"
    ));
    for (position, name, line) in rows {
        let r = &line.rating;
        let part = |n: i32| signed(f64::from(n) / 100.0);
        let row = format!(
            "  {position:<3}  {name:<width$}  {:>4}  {:>5}  {:>7}  {:>7}  {:>10}  {:>10}  {}",
            format!("{}'", line.minutes),
            hundredths(r.total()),
            part(r.attack),
            part(r.defence),
            part(r.discipline),
            part(r.efficiency),
            deeds(line)
        );
        lines.push(row.trim_end().to_owned());
    }
    lines
}

/// "2 buts, 1 passe décisive, jaune".
pub(crate) fn deeds(line: &PlayerLine) -> String {
    let count = |n: u16, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    [
        count(line.goals, "but", "buts"),
        count(line.assists, "passe décisive", "passes décisives"),
        count(line.saves, "arrêt", "arrêts"),
        line.yellow.then(|| "jaune".into()),
        line.red.then(|| "rouge".into()),
        (line.injury > 0).then(|| format!("blessé {} jours", line.injury)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

pub(crate) fn mean_rating(s: &PlayerSeason) -> i32 {
    s.ratings as i32 / i32::from(s.matches.max(1))
}

/// The ten best players of an edition by a figure above zero; level, the one who needed fewer
/// minutes comes first.
pub(crate) fn best_of<'a>(
    w: &'a World,
    edition: EditionId,
    key: &dyn Fn(&PlayerSeason) -> i32,
) -> Vec<&'a PlayerSeason> {
    let rows = (w.player_seasons_in(edition).iter()).map(|id| &w.player_seasons[id.index()]);
    let mut best: Vec<&PlayerSeason> = rows.filter(|s| key(s) > 0).collect();
    best.sort_by_key(|s| (Reverse(key(s)), s.minutes, s.person));
    best.truncate(TOP);
    best
}

/// The best scorers, passers and ratings of an edition.
pub fn ranking_lines(w: &World, edition: EditionId) -> Vec<String> {
    let rows = (w.player_seasons_in(edition).iter()).map(|id| &w.player_seasons[id.index()]);
    let most = rows.map(|s| s.matches).max().unwrap_or(0);
    let mut lines = vec![edition_title(w, edition)];
    let mut table = |title: String, key: &dyn Fn(&PlayerSeason) -> i32, text: fn(i32) -> String| {
        let best = best_of(w, edition, key);
        lines.extend([String::new(), title]);
        if best.is_empty() {
            lines.push("  aucun".into());
        }
        for s in best {
            lines.push(format!(
                "  {:>5}  {} ({}), {} matchs, {} min",
                text(key(s)),
                person_name(w, s.person),
                team_name(w, s.team),
                s.matches,
                s.minutes
            ));
        }
    };
    table("Buteurs".into(), &|s| i32::from(s.goals), |n| n.to_string());
    table("Passeurs".into(), &|s| i32::from(s.assists), |n| {
        n.to_string()
    });
    let enough = most.div_ceil(2).max(1);
    table(
        format!("Meilleures notes (au moins {enough} matchs)"),
        &|s| {
            if s.matches >= enough {
                mean_rating(s)
            } else {
                0
            }
        },
        hundredths,
    );
    lines
}

/// The squad today: form, absences, and the season under way, all competitions together.
pub fn squad_lines(w: &World, team: TeamId) -> Vec<String> {
    let today = w.meta.today;
    let mut rows = BTreeMap::new();
    for p in w.squad_at(team, today) {
        let person = &w.persons[p.index()];
        if person.role != ofm_world::Role::Player {
            continue;
        }
        let sum = season_sums(w, team, p);
        rows.insert((person.best_position(), Reverse(sum[1]), p), sum);
    }
    let name_width = (rows.keys())
        .map(|k| person_name(w, k.2).chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = vec![
        team_name(w, team),
        format!(
            "  {:<3}  {:<name_width$}  matchs    min  buts  passes  jaunes   note  forme",
            "", ""
        ),
    ];
    for ((position, _, p), [matches, minutes, goals, assists, yellows, ratings]) in rows {
        let rating = match matches {
            0 => "—".into(),
            n => hundredths((ratings / n) as i32),
        };
        let form = energy_at(&w.persons[p.index()], today, &w.rules) / 10;
        let row = format!(
            "  {:<3}  {:<name_width$}  {matches:>6}  {minutes:>5}  {goals:>4}  {assists:>6}  \
             {yellows:>6}  {rating:>5}  {form:>3} %  {}",
            position_text(position),
            person_name(w, p),
            absence(w, p)
        );
        lines.push(row.trim_end().to_owned());
    }
    lines
}

/// Matches, minutes, goals, assists, yellow cards and sum of ratings of a player with a team, all
/// competitions of the season under way together.
pub(crate) fn season_sums(w: &World, team: TeamId, person: PersonId) -> [u32; 6] {
    let mut sum = [0; 6];
    for id in w.player_seasons_of(person) {
        let s = &w.player_seasons[id.index()];
        let season = w.editions[s.edition.index()].season;
        if s.team != team || w.seasons[season.index()].closed {
            continue;
        }
        let own = [
            s.matches.into(),
            s.minutes.into(),
            s.goals.into(),
            s.assists.into(),
            s.yellows.into(),
            s.ratings,
        ];
        sum.iter_mut().zip(own).for_each(|(sum, n)| *sum += n);
    }
    sum
}

pub(crate) fn ban_text(reason: BanReason) -> String {
    match reason {
        BanReason::Cautions(n) => format!("{n} jaunes"),
        BanReason::SecondYellow => "second jaune".into(),
        BanReason::Red => "carton rouge".into(),
    }
}

/// Why a player cannot play today, if so.
pub fn absence(w: &World, p: PersonId) -> String {
    let hurt = expected_return(w, p).map(|back| {
        let ailment = w.persons[p.index()].last_ailment();
        let name = ailment.map_or("blessé", |row| &w.rules.matches.ailments[row].name);
        format!("{name}, retour vers le {}", short(back))
    });
    let bans = w.bans_of(p).iter().map(|b| {
        let plural = if b.matches > 1 { "s" } else { "" };
        let reason = ban_text(b.reason);
        let edition = w.fixtures[b.fixture.index()].edition;
        let competition = name_of(w, crate::competition_of(w, edition).name);
        format!(
            "suspendu {} match{plural} ({reason}, {competition})",
            b.matches
        )
    });
    let away = w
        .call_up_of(p)
        .filter(|_| w.away_with(p, w.meta.today).is_some());
    let away = away.map(|c| format!("en sélection jusqu'au {}", short(c.until)));
    let all = hurt.into_iter().chain(bans).chain(away);
    all.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::rules;
    use crate::{score_text, team_name};
    use ofm_sim::{new_game, replay};
    use ofm_world::{Ban, BanReason, GenParams, PersonId, WorldSize};

    /// A demo world two months into its season.
    fn autumn() -> World {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let day = sim.world().meta.today.add_days(80);
        sim.advance_until(day);
        sim.into_world()
    }

    fn played(w: &World) -> impl Iterator<Item = FixtureId> + '_ {
        (0..w.fixtures.len())
            .map(FixtureId::from_index)
            .filter(|&f| w.sheet_of(f).is_some())
    }

    fn section<'a>(lines: &'a [String], title: &str) -> Vec<&'a str> {
        lines
            .iter()
            .skip_while(|l| !l.starts_with(title))
            .skip(1)
            .take_while(|l| !l.is_empty())
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn a_match_is_told_and_explained() {
        let w = autumn();
        let fixture = played(&w)
            .find(|&f| replay(&w, f).unwrap().report.goals.len() >= 3)
            .unwrap();
        let fx = &w.fixtures[fixture.index()];
        let lines = match_lines(&w, fixture);
        let score = score_text(fx.score.as_ref().unwrap());
        let title = format!(
            "{} {score} {}",
            team_name(&w, fx.home),
            team_name(&w, fx.away)
        );
        assert_eq!(lines[0], title);
        assert!(lines.iter().any(|l| l.contains("rejoué à l'identique")));

        let goals = replay(&w, fixture).unwrap().report.goals;
        assert_eq!(section(&lines, "Buts").len(), goals.len());
        // the causes add up to the goal difference
        let causes = section(&lines, "Pourquoi");
        assert_eq!(causes.len(), 5);
        let sum: f64 = causes
            .iter()
            .map(|l| {
                let figure = l.split_whitespace().next().unwrap();
                figure
                    .replace(',', ".")
                    .replace('−', "-")
                    .parse::<f64>()
                    .unwrap()
            })
            .sum();
        let (h, a) = fx.score.as_ref().unwrap().total();
        assert!(
            (sum - (f64::from(h) - f64::from(a))).abs() < 0.05,
            "{causes:?}"
        );

        let sheet = w.sheet_of(fixture).unwrap();
        for (team, side) in [fx.home, fx.away].into_iter().zip(&sheet.teams) {
            let players = section(&lines, &team_name(&w, team).to_uppercase());
            assert!(players.len() >= 11, "{players:?}");
            for &p in &side.players()[..11] {
                let name = person_name(&w, p);
                assert!(players.iter().any(|l| l.contains(&name)), "{name}");
            }
        }
    }

    #[test]
    fn a_shootout_is_told_kick_by_kick() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let settled = |w: &World| {
            let mut kept = played(w);
            kept.find(|f| {
                (w.fixtures[f.index()].score.as_ref())
                    .unwrap()
                    .penalties
                    .is_some()
            })
        };
        let fixture = loop {
            let next = sim.world().meta.today.add_days(20);
            sim.advance_until(next);
            if let Some(fixture) = settled(sim.world()) {
                break fixture;
            }
        };
        let w = sim.into_world();
        let (home, away) = (w.fixtures[fixture.index()].score.as_ref())
            .and_then(|s| s.penalties)
            .unwrap();
        let lines = match_lines(&w, fixture);
        let kicks = section(&lines, "Tirs au but");
        let scored = kicks.iter().filter(|l| l.ends_with("marqué")).count();
        assert_eq!(scored, usize::from(home) + usize::from(away));
        assert!(
            kicks
                .iter()
                .all(|l| l.ends_with("marqué") || l.ends_with("manqué"))
        );
        let last = kicks.last().unwrap().trim_start();
        assert!(last.starts_with(&format!("{home}-{away}  ")), "{last}");
    }

    #[test]
    fn an_old_match_keeps_its_score_only() {
        let mut w = autumn();
        let fixture = played(&w).next().unwrap();
        w.forget_sheets_before(w.meta.today);
        let lines = match_lines(&w, fixture);
        assert!(lines[0].contains('-'));
        assert!(lines.last().unwrap().contains("30 jours"));
    }

    #[test]
    fn a_match_is_found_by_its_date() {
        let w = autumn();
        let first = played(&w).next().unwrap();
        let (team, date) = (
            w.fixtures[first.index()].home,
            w.fixtures[first.index()].date,
        );
        assert_eq!(find_match(&w, team, Some(date)), Ok(first));
        let last = find_match(&w, team, None).unwrap();
        assert!(w.fixtures[last.index()].date > date);
        assert!(find_match(&w, team, Some(w.meta.today.add_days(400))).is_err());
    }

    #[test]
    fn players_are_ranked_by_goals_assists_and_ratings() {
        let w = autumn();
        let edition = w.fixtures[played(&w).next().unwrap().index()].edition;
        let lines = ranking_lines(&w, edition);
        let best = (w.player_seasons_in(edition).iter())
            .map(|id| &w.player_seasons[id.index()])
            .max_by_key(|s| s.goals)
            .unwrap();
        let scorers = section(&lines, "Buteurs");
        let first: u16 = scorers[0]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(first, best.goals);
        assert!(!section(&lines, "Passeurs").is_empty());
        assert!(!section(&lines, "Meilleures notes").is_empty());
    }

    #[test]
    fn a_squad_shows_who_is_missing() {
        let mut w = autumn();
        let fixture = played(&w).next().unwrap();
        let team = w.fixtures[fixture.index()].home;
        let players: Vec<PersonId> = w.sheet_of(fixture).unwrap().teams[0].players()[..2].to_vec();
        let hurt = &mut w.persons[players[0].index()];
        (hurt.fit_from, hurt.ailment) = (w.meta.today.add_days(12), 0);
        let back = expected_return(&w, players[0]).unwrap();
        w.add_ban(Ban {
            person: players[1],
            fixture,
            matches: 2,
            reason: BanReason::Red,
        });
        let lines = squad_lines(&w, team);
        let of = |p| {
            let name = person_name(&w, p);
            lines.iter().find(|l| l.contains(&name)).unwrap().as_str()
        };
        assert!(of(players[0]).contains(&format!("blessé, retour vers le {}", short(back))));
        assert!(of(players[1]).contains("suspendu 2 matchs"));
    }
}
