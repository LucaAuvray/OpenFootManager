//! `ofm`: headless command line for OpenFootManager.

mod continental;
mod life;
mod market;
mod matches;
mod person;

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ofm_core::{Date, Weekday};
use ofm_rules::{Criterion, Ranking, RuleSet, Separator};
use ofm_sim::{Simulation, league_ranking};
use ofm_world::{
    ClubId, CompetitionId, CompetitionKind, EditionId, GenParams, NationId, Outcome, Penalty,
    Reason, Score, Season, SeasonId, TeamId, TeamKind, World, WorldSize, load, save,
};

const USAGE: &str = "usage :
  ofm nouveau <fichier> [--taille demo|standard|complet] [--graine <entier>] [--donnees <dossier>]
  ofm simuler <fichier> [--jours <n> | --jusqu-au <AAAA-MM-JJ> | --saisons <n>]
  ofm classement <fichier> [--competition <nom>]
  ofm calendrier <fichier> --club <nom> [--nation <nom>]
  ofm match <fichier> --club <nom> [--nation <nom>] [--date <AAAA-MM-JJ>]
  ofm joueurs <fichier> [--competition <nom> | --club <nom> [--nation <nom>]]
  ofm joueur <fichier> --nom <nom> [--club <nom>] [--nation <nom>]
  ofm effectif <fichier> --club <nom> [--nation <nom>]
  ofm transferts <fichier> [--club <nom>] [--nation <nom>]
  ofm finances <fichier> --club <nom> [--nation <nom>]
  ofm diriger <fichier> --club <nom> [--nation <nom>] [--nom <prénom nom>]
  ofm vestiaire <fichier> [--club <nom> [--nation <nom>]]
  ofm direction <fichier> [--club <nom> [--nation <nom>]]
  ofm parler <fichier> --joueur <nom>
      --dire feliciter|critiquer|rassurer|promettre-du-temps|promettre-un-depart
  ofm reunion <fichier> --ton calme|encourager|exiger
  ofm ecarter|reintegrer <fichier> --joueur <nom>
  ofm presse <fichier> [--question <n> --reponse <n>]
  ofm demander <fichier> --objet transferts|salaires|temps
  ofm demissionner <fichier>
  ofm palmares <fichier> [--nation <nom>]
  ofm coefficients <fichier> [--clubs]
  ofm qualification <fichier> --club <nom> [--nation <nom>]
  ofm info <fichier>";

/// How far `simuler` goes.
#[derive(Debug, PartialEq, Eq)]
enum Span {
    Days(u32),
    /// Up to and including this day.
    Until(Date),
    /// Until every nation has closed this many more seasons.
    Seasons(u32),
}

/// Whose statistics `joueurs` shows.
#[derive(Debug, PartialEq, Eq)]
enum Players {
    /// The best of a competition, the first league by default.
    Competition(Option<String>),
    /// Club, nation.
    Club(String, Option<String>),
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    New {
        path: PathBuf,
        size: WorldSize,
        seed: Option<u64>,
        data: PathBuf,
    },
    Simulate {
        path: PathBuf,
        span: Span,
    },
    Table {
        path: PathBuf,
        competition: Option<String>,
    },
    Fixtures {
        path: PathBuf,
        club: String,
        /// Tells apart clubs of the same name in different nations.
        nation: Option<String>,
    },
    Match {
        path: PathBuf,
        club: String,
        nation: Option<String>,
        /// The last match played when absent.
        date: Option<Date>,
    },
    Players {
        path: PathBuf,
        of: Players,
    },
    /// One player.
    Player {
        path: PathBuf,
        name: String,
        /// Those of his club, to tell him apart from others of the same name.
        club: Option<String>,
        nation: Option<String>,
    },
    /// Players under contract.
    Squad {
        path: PathBuf,
        club: String,
        nation: Option<String>,
    },
    Transfers {
        path: PathBuf,
        /// The largest fees when absent.
        club: Option<String>,
        nation: Option<String>,
    },
    Finances {
        path: PathBuf,
        club: String,
        nation: Option<String>,
    },
    Honours {
        path: PathBuf,
        nation: Option<String>,
    },
    Coefficients {
        path: PathBuf,
        /// The best clubs rather than the nations.
        clubs: bool,
    },
    Qualification {
        path: PathBuf,
        club: String,
        nation: Option<String>,
    },
    Info {
        path: PathBuf,
    },
    /// What the human coach reads, says and asks.
    Life(PathBuf, life::Order),
}

/// `--name value` pairs, in order.
type Options<'a> = Vec<(&'a str, &'a str)>;

/// `<file> [--name value]...`: the file and the options as (name, value) pairs.
fn file_and_options<'a>(
    command: &str,
    rest: &'a [String],
) -> Result<(PathBuf, Options<'a>), String> {
    let (path, mut tail) = rest
        .split_first()
        .filter(|(path, _)| !path.starts_with("--"))
        .ok_or_else(|| format!("{command} : fichier manquant"))?;
    let mut options = Vec::new();
    while let [name, after @ ..] = tail {
        let (value, after) = after
            .split_first()
            .ok_or_else(|| format!("{name} : valeur manquante"))?;
        options.push((name.as_str(), value.as_str()));
        tail = after;
    }
    Ok((path.into(), options))
}

/// `--club <name>`, with `--nation <name>` before or after it if any.
fn club_and_nation(command: &str, options: &Options) -> Result<(String, Option<String>), String> {
    match options[..] {
        [("--club", club)] => Ok((club.to_owned(), None)),
        [("--club", club), ("--nation", nation)] | [("--nation", nation), ("--club", club)] => {
            Ok((club.to_owned(), Some(nation.to_owned())))
        }
        _ => Err(format!(
            "{command} : --club <nom> attendu, --nation <nom> permise"
        )),
    }
}

fn count(name: &str, value: &str) -> Result<u32, String> {
    value
        .parse()
        .map_err(|_| format!("{name} : entier positif attendu, pas « {value} »"))
}

/// `AAAA-MM-JJ`.
fn parse_date(value: &str) -> Option<Date> {
    let mut parts = value.splitn(3, '-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    Date::from_ymd(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

fn day(name: &str, value: &str) -> Result<Date, String> {
    parse_date(value).ok_or_else(|| format!("{name} : date AAAA-MM-JJ attendue, pas « {value} »"))
}

/// `args` without the program name.
fn parse(args: &[String]) -> Result<Command, String> {
    let (command, rest) = args.split_first().ok_or("commande manquante")?;
    match command.as_str() {
        "nouveau" => {
            let (path, options) = file_and_options("nouveau", rest)?;
            let (mut size, mut seed, mut data) = (WorldSize::Standard, None, PathBuf::from("data"));
            for (name, value) in options {
                match name {
                    "--taille" => {
                        size = match value {
                            "demo" => WorldSize::Demo,
                            "standard" => WorldSize::Standard,
                            "complet" => WorldSize::Full,
                            other => {
                                return Err(format!(
                                    "taille inconnue : {other} (demo, standard ou complet)"
                                ));
                            }
                        }
                    }
                    "--graine" => {
                        let parsed = value.parse().map_err(|_| {
                            format!("graine invalide : {value} (entier positif attendu)")
                        })?;
                        seed = Some(parsed);
                    }
                    "--donnees" => data = value.into(),
                    other => return Err(format!("option inconnue : {other}")),
                }
            }
            Ok(Command::New {
                path,
                size,
                seed,
                data,
            })
        }
        "simuler" => {
            let (path, options) = file_and_options("simuler", rest)?;
            let span = match options[..] {
                [] => Span::Days(1),
                [("--jours", n)] => Span::Days(count("--jours", n)?),
                [("--jusqu-au", date)] => Span::Until(day("--jusqu-au", date)?),
                [("--saisons", n)] => match count("--saisons", n)? {
                    0 => return Err("--saisons : au moins une saison".into()),
                    n => Span::Seasons(n),
                },
                [(other, _)] => return Err(format!("option inconnue : {other}")),
                _ => {
                    return Err("simuler : --jours, --jusqu-au et --saisons s'excluent".into());
                }
            };
            Ok(Command::Simulate { path, span })
        }
        "classement" => {
            let (path, options) = file_and_options("classement", rest)?;
            let competition = match options[..] {
                [] => None,
                [("--competition", name)] => Some(name.to_owned()),
                _ => return Err("classement : seule --competition <nom> est permise".into()),
            };
            Ok(Command::Table { path, competition })
        }
        "calendrier" => {
            let (path, options) = file_and_options("calendrier", rest)?;
            let (club, nation) = club_and_nation("calendrier", &options)?;
            Ok(Command::Fixtures { path, club, nation })
        }
        "match" => {
            let (path, mut options) = file_and_options("match", rest)?;
            let date = match options.iter().position(|(name, _)| *name == "--date") {
                Some(i) => Some(day("--date", options.remove(i).1)?),
                None => None,
            };
            let (club, nation) = club_and_nation("match", &options)?;
            Ok(Command::Match {
                path,
                club,
                nation,
                date,
            })
        }
        "joueurs" => {
            let (path, options) = file_and_options("joueurs", rest)?;
            let of = match options[..] {
                [] => Players::Competition(None),
                [("--competition", name)] => Players::Competition(Some(name.to_owned())),
                _ => {
                    let (club, nation) = club_and_nation("joueurs", &options)?;
                    Players::Club(club, nation)
                }
            };
            Ok(Command::Players { path, of })
        }
        "joueur" => {
            let (path, options) = file_and_options("joueur", rest)?;
            let (mut name, mut club, mut nation) = (None, None, None);
            for (option, value) in options {
                let to = match option {
                    "--nom" => &mut name,
                    "--club" => &mut club,
                    "--nation" => &mut nation,
                    other => return Err(format!("option inconnue : {other}")),
                };
                *to = Some(value.to_owned());
            }
            let name = name.ok_or("joueur : --nom <nom> attendu")?;
            Ok(Command::Player {
                path,
                name,
                club,
                nation,
            })
        }
        "effectif" => {
            let (path, options) = file_and_options("effectif", rest)?;
            let (club, nation) = club_and_nation("effectif", &options)?;
            Ok(Command::Squad { path, club, nation })
        }
        "transferts" => {
            let (path, options) = file_and_options("transferts", rest)?;
            let (club, nation) = match options[..] {
                [] => (None, None),
                [("--nation", nation)] => (None, Some(nation.to_owned())),
                _ => {
                    let (club, nation) = club_and_nation("transferts", &options)?;
                    (Some(club), nation)
                }
            };
            Ok(Command::Transfers { path, club, nation })
        }
        "finances" => {
            let (path, options) = file_and_options("finances", rest)?;
            let (club, nation) = club_and_nation("finances", &options)?;
            Ok(Command::Finances { path, club, nation })
        }
        "qualification" => {
            let (path, options) = file_and_options("qualification", rest)?;
            let (club, nation) = club_and_nation("qualification", &options)?;
            Ok(Command::Qualification { path, club, nation })
        }
        "coefficients" => {
            let (flags, files): (Vec<&String>, _) = rest.iter().partition(|a| a.starts_with("--"));
            match (&files[..], &flags[..]) {
                ([path], []) => Ok(Command::Coefficients {
                    path: path.into(),
                    clubs: false,
                }),
                ([path], [flag]) if *flag == "--clubs" => Ok(Command::Coefficients {
                    path: path.into(),
                    clubs: true,
                }),
                _ => Err("coefficients : un fichier attendu, seule --clubs est permise".into()),
            }
        }
        "palmares" => {
            let (path, options) = file_and_options("palmares", rest)?;
            let nation = match options[..] {
                [] => None,
                [("--nation", name)] => Some(name.to_owned()),
                _ => return Err("palmares : seule --nation <nom> est permise".into()),
            };
            Ok(Command::Honours { path, nation })
        }
        "info" => match rest {
            [path] => Ok(Command::Info { path: path.into() }),
            [] => Err("info : fichier manquant".into()),
            _ => Err("info : un seul fichier attendu".into()),
        },
        other => match life::parse(other, rest) {
            Some(parsed) => parsed.map(|(path, order)| Command::Life(path, order)),
            None => Err(format!("commande inconnue : {other}")),
        },
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match parse(&args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match command {
        Command::New {
            path,
            size,
            seed,
            data,
        } => new_world(&path, size, seed, &data),
        Command::Simulate { path, span } => simulate(&path, span),
        Command::Table { path, competition } => table(&path, competition.as_deref()),
        Command::Fixtures { path, club, nation } => fixtures(&path, &club, nation.as_deref()),
        Command::Match {
            path,
            club,
            nation,
            date,
        } => show_match(&path, &club, nation.as_deref(), date),
        Command::Players { path, of } => players(&path, &of),
        Command::Player {
            path,
            name,
            club,
            nation,
        } => player(&path, &name, club.as_deref(), nation.as_deref()),
        Command::Squad { path, club, nation } => {
            of_club(&path, &club, nation.as_deref(), market::contract_lines)
        }
        Command::Transfers {
            path,
            club: Some(club),
            nation,
        } => of_club(&path, &club, nation.as_deref(), market::transfer_lines),
        Command::Transfers {
            path,
            club: None,
            nation,
        } => top_transfers(&path, nation.as_deref()),
        Command::Finances { path, club, nation } => {
            of_club(&path, &club, nation.as_deref(), market::account_lines)
        }
        Command::Honours { path, nation } => honours(&path, nation.as_deref()),
        Command::Coefficients { path, clubs } => coefficients(&path, clubs),
        Command::Qualification { path, club, nation } => {
            qualification(&path, &club, nation.as_deref())
        }
        Command::Info { path } => info(&path),
        Command::Life(path, order) => life::run(&path, &order),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}

/// The one item named `query`: a single exact match (case ignored) wins, else a single partial
/// match; several exact matches (same name in two nations) are ambiguous.
fn find_by_name<T: Copy>(
    items: impl Iterator<Item = (T, String)>,
    query: &str,
) -> Result<T, String> {
    find_labelled(items.map(|(item, name)| (item, name.clone(), name)), query)
}

/// `find_by_name` over `(item, name, label)`: an ambiguity lists the labels.
fn find_labelled<T: Copy>(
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
fn season_label(season: &Season) -> String {
    let (first, last) = (season.start.ymd().0, season.end.ymd().0);
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{:02}", last.rem_euclid(100))
    }
}

fn name_of(w: &World, name: ofm_world::NameId) -> &str {
    w.names.get(name)
}

fn team_name(w: &World, team: TeamId) -> String {
    let t = &w.teams[team.index()];
    let club = name_of(w, w.clubs[t.club.index()].name);
    match t.kind {
        TeamKind::Senior => club.to_owned(),
        TeamKind::Under19 => format!("{club} (U19)"),
    }
}

/// The season being played: the nation's first one not closed.
fn current_season(w: &World, nation: NationId) -> Option<SeasonId> {
    w.seasons_of(nation)
        .iter()
        .copied()
        .find(|s| !w.seasons[s.index()].closed)
}

fn competition_of(w: &World, edition: EditionId) -> &ofm_world::Competition {
    &w.competitions[w.editions[edition.index()].competition.index()]
}

fn signed(value: i32) -> String {
    format!("{value:+}")
}

/// Why `upper` ranks above `lower` although they have the same points.
fn separator_text(by: Separator, (a, b): (i32, i32)) -> String {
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
fn table_lines(w: &World, edition: EditionId) -> Vec<String> {
    let mut lines = ranking_lines(&league_ranking(w, edition), |team| team_name(w, team));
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
fn ranking_lines(ranking: &Ranking, name: impl Fn(TeamId) -> String) -> Vec<String> {
    let names: Vec<String> = ranking.rows.iter().map(|r| name(TeamId(r.team))).collect();
    let width = names
        .iter()
        .map(|n| n.chars().count())
        .max()
        .unwrap_or(0)
        .max("Club".len());
    let mut lines = vec![format!(
        "{:>3} {:<width$} {:>2} {:>2} {:>2} {:>2} {:>3} {:>3} {:>4} {:>3}",
        "Pos", "Club", "J", "G", "N", "P", "BP", "BC", "Diff", "Pts"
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
    for split in &ranking.splits {
        lines.push(format!(
            "{} devant {} : {}",
            names[split.upper],
            names[split.upper + 1],
            separator_text(split.by, split.values)
        ));
    }
    lines
}

fn weekday_text(day: Weekday) -> &'static str {
    ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."][usize::from(day.index())]
}

/// "2-1", "2-2 a.p. t.a.b. 4-3".
fn score_text(s: &Score) -> String {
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
fn fixture_lines(w: &World, team: TeamId) -> Vec<String> {
    let Some(season) = current_season(w, w.nation_of_team(team)) else {
        return Vec::new();
    };
    let dates = w.seasons[season.index()].start..=w.seasons[season.index()].end;
    let mut rows: Vec<_> = (w.fixtures_of_team(team).iter())
        .map(|&f| (f, &w.fixtures[f.index()]))
        .filter(|(_, fx)| {
            let of = w.editions[fx.edition.index()].season;
            let continental = w.seasons[of.index()].nation.is_none();
            of == season || continental && dates.contains(&fx.date)
        })
        .map(|(f, fx)| {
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
    rows.sort_by_key(|r| r.0);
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

/// Winner of the edition of `kind` (top division for a league) of a season, if there is one.
fn winner(w: &World, season: SeasonId, kind: CompetitionKind) -> Option<String> {
    let edition = w.editions_of_season(season).iter().copied().find(|&e| {
        let c = competition_of(w, e);
        c.kind == kind && (kind != CompetitionKind::League || c.tier == 1)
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
fn movements(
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
fn honours_lines(w: &World, nation: NationId) -> Vec<String> {
    let mut lines = vec![name_of(w, w.nations[nation.index()].name).to_owned()];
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
        for (label, kind) in [
            ("Champion", CompetitionKind::League),
            ("Coupe", CompetitionKind::Cup),
            ("Supercoupe", CompetitionKind::Supercup),
        ] {
            if let Some(team) = winner(w, s, kind) {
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

/// Played fixtures and closed seasons: what `simuler` reports the difference of.
fn progress(w: &World) -> (usize, usize) {
    (
        w.fixtures.iter().filter(|f| f.score.is_some()).count(),
        w.seasons.iter().filter(|s| s.closed).count(),
    )
}

fn new_world(
    path: &Path,
    size: WorldSize,
    seed: Option<u64>,
    data: &Path,
) -> Result<(), Box<dyn Error>> {
    let rules =
        RuleSet::load_dir(data).map_err(|e| format!("règles de {} : {e}", data.display()))?;
    let seed = seed.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    });
    let t = Instant::now();
    let sim = ofm_sim::new_game(&GenParams::preset(size), rules, seed)?;
    let created = t.elapsed();
    let world = sim.into_world();
    println!("graine {seed}");
    println!(
        "{} nations, {} clubs, {} personnes, créés en {created:.2?}",
        world.nations.len(),
        world.clubs.len(),
        world.persons.len()
    );
    println!(
        "date du monde {}, {} matchs déjà joués",
        world.meta.today,
        progress(&world).0
    );
    let t = Instant::now();
    save(&world, path)?;
    let saved = t.elapsed();
    let bytes = std::fs::metadata(path)?.len();
    println!(
        "{} : {:.1} Mo, sauvegardé en {saved:.2?}",
        path.display(),
        bytes as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

fn simulate(path: &Path, span: Span) -> Result<(), Box<dyn Error>> {
    let world = load(path)?;
    let from = world.meta.today;
    if let Span::Until(date) = span
        && date < from
    {
        return Err(format!("le {date} est déjà passé : le monde est au {from}").into());
    }
    let before = progress(&world);
    let mut sim = Simulation::new(world);
    let t = Instant::now();
    match span {
        Span::Days(n) => (0..n).for_each(|_| {
            sim.advance_day();
        }),
        Span::Until(date) => {
            sim.advance_until(date.add_days(1));
        }
        Span::Seasons(n) => {
            sim.advance_seasons(n);
        }
    }
    let elapsed = t.elapsed();
    let world = sim.into_world();
    save(&world, path)?;
    let after = progress(&world);
    println!(
        "{} jours simulés, {} matchs, {} saisons closes, en {elapsed:.2?}",
        world.meta.today.days() - from.days(),
        after.0 - before.0,
        after.1 - before.1
    );
    println!("date du monde {}", world.meta.today);
    Ok(())
}

/// The competition of one of these `kinds` named `query`, the first top division without a name.
fn find_competition(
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
fn edition_under_way(w: &World, competition: CompetitionId) -> Result<EditionId, String> {
    let season = match w.competitions[competition.index()].nation {
        Some(nation) => current_season(w, nation),
        None => w.continental_seasons().last().copied(),
    }
    .ok_or("aucune saison en cours")?;
    w.edition_of(competition, season)
        .ok_or_else(|| "cette compétition ne se joue pas cette saison".into())
}

/// "Name — saison 2026-27".
fn edition_title(w: &World, edition: EditionId) -> String {
    let season = w.editions[edition.index()].season;
    let name = name_of(w, competition_of(w, edition).name);
    format!(
        "{name} — saison {}",
        season_label(&w.seasons[season.index()])
    )
}

fn table(path: &Path, competition: Option<&str>) -> Result<(), Box<dyn Error>> {
    let (w, named) = (load(path)?, competition.is_some());
    let kinds = [CompetitionKind::League, CompetitionKind::Continental];
    let competition = find_competition(&w, competition, &kinds)?;
    let edition = edition_under_way(&w, competition)?;
    println!("{}", edition_title(&w, edition));
    let lines = match w.competitions[competition.index()].nation {
        Some(_) => table_lines(&w, edition),
        None => continental::edition_lines(&w, edition),
    };
    for line in lines {
        println!("{line}");
    }
    if !named {
        println!("\nautres championnats et coupes continentales : --competition <nom>");
    }
    Ok(())
}

fn find_nation(w: &World, query: &str) -> Result<NationId, String> {
    find_by_name(
        (w.nations.iter().enumerate())
            .map(|(i, n)| (NationId::from_index(i), name_of(w, n.name).to_owned())),
        query,
    )
}

/// The club named `query`, among those of `nation` when given; an ambiguity names each nation.
fn find_club(w: &World, query: &str, nation: Option<&str>) -> Result<ClubId, String> {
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
fn find_team(w: &World, query: &str, nation: Option<&str>) -> Result<TeamId, String> {
    let club = find_club(w, query, nation)?;
    let teams = w.teams_of_club(club).iter().copied();
    (teams.into_iter())
        .find(|t| w.teams[t.index()].kind == TeamKind::Senior)
        .ok_or_else(|| "ce club n'a pas d'équipe première".into())
}

fn coefficients(path: &Path, clubs: bool) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let lines = match clubs {
        true => continental::club_coefficient_lines(&w),
        false => continental::coefficient_lines(&w),
    };
    lines.iter().for_each(|line| println!("{line}"));
    Ok(())
}

fn qualification(path: &Path, club: &str, nation: Option<&str>) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let team = find_team(&w, club, nation)?;
    for line in continental::qualification_lines(&w, team) {
        println!("{line}");
    }
    Ok(())
}

fn fixtures(path: &Path, club: &str, nation: Option<&str>) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let team = find_team(&w, club, nation)?;
    let season = current_season(&w, w.nation_of_team(team)).ok_or("aucune saison en cours")?;
    println!(
        "{} — saison {}",
        team_name(&w, team),
        season_label(&w.seasons[season.index()])
    );
    for line in fixture_lines(&w, team) {
        println!("{line}");
    }
    println!("\nbuts, statistiques et explication d'un match : ofm match, --date <AAAA-MM-JJ>");
    Ok(())
}

fn show_match(
    path: &Path,
    club: &str,
    nation: Option<&str>,
    date: Option<Date>,
) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let fixture = matches::find_match(&w, find_team(&w, club, nation)?, date)?;
    for line in matches::match_lines(&w, fixture) {
        println!("{line}");
    }
    Ok(())
}

fn players(path: &Path, of: &Players) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let lines = match of {
        Players::Club(club, nation) => {
            matches::squad_lines(&w, find_team(&w, club, nation.as_deref())?)
        }
        Players::Competition(name) => {
            let kinds = [
                CompetitionKind::League,
                CompetitionKind::Cup,
                CompetitionKind::Continental,
            ];
            let competition = find_competition(&w, name.as_deref(), &kinds)?;
            matches::ranking_lines(&w, edition_under_way(&w, competition)?)
        }
    };
    lines.iter().for_each(|line| println!("{line}"));
    Ok(())
}

fn player(
    path: &Path,
    name: &str,
    club: Option<&str>,
    nation: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let club = club.map(|c| find_club(&w, c, nation)).transpose()?;
    let nation = nation.map(|n| find_nation(&w, n)).transpose()?;
    for line in person::player_lines(&w, person::find_player(&w, name, club, nation)?) {
        println!("{line}");
    }
    Ok(())
}

/// Prints what `lines` says of the club named `club`.
fn of_club(
    path: &Path,
    club: &str,
    nation: Option<&str>,
    lines: fn(&World, ClubId) -> Vec<String>,
) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let club = find_club(&w, club, nation)?;
    lines(&w, club).iter().for_each(|line| println!("{line}"));
    Ok(())
}

fn top_transfers(path: &Path, nation: Option<&str>) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let nation = nation.map(|n| find_nation(&w, n)).transpose()?;
    for line in market::top_lines(&w, nation) {
        println!("{line}");
    }
    Ok(())
}

fn honours(path: &Path, nation: Option<&str>) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let nations: Vec<NationId> = match nation {
        Some(query) => vec![find_nation(&w, query)?],
        None => (0..w.nations.len()).map(NationId::from_index).collect(),
    };
    if nation.is_none() {
        for line in continental::honours_lines(&w) {
            println!("{line}");
        }
    }
    for (i, n) in nations.into_iter().enumerate() {
        if i > 0 || nation.is_none() {
            println!();
        }
        for line in honours_lines(&w, n) {
            println!("{line}");
        }
    }
    Ok(())
}

fn info(path: &Path) -> Result<(), Box<dyn Error>> {
    let t = Instant::now();
    let w = load(path)?;
    let loaded = t.elapsed();
    println!("graine {}", w.meta.seed);
    println!("date du monde {}", w.meta.today);
    let tables = [
        ("noms", w.names.len()),
        ("nations", w.nations.len()),
        ("villes", w.cities.len()),
        ("stades", w.stadiums.len()),
        ("clubs", w.clubs.len()),
        ("équipes", w.teams.len()),
        ("compétitions", w.competitions.len()),
        ("personnes", w.persons.len()),
        ("contrats", w.contracts.len()),
    ];
    for (table, rows) in tables {
        println!("{rows:>8} {table}");
    }
    for (i, n) in w.nations.iter().enumerate() {
        if let Some(s) = current_season(&w, NationId::from_index(i)) {
            let s = &w.seasons[s.index()];
            println!(
                "{} : saison {} ({} → {})",
                name_of(&w, n.name),
                season_label(s),
                s.start,
                s.end
            );
        }
    }
    for line in continental::info_lines(&w) {
        println!("{line}");
    }
    println!("chargé en {loaded:.2?}");
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ofm_world::{NationId, Season};

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_new_with_options() {
        assert_eq!(
            parse(&args("nouveau monde.ofm --taille demo --graine 42")),
            Ok(Command::New {
                path: "monde.ofm".into(),
                size: WorldSize::Demo,
                seed: Some(42),
                data: "data".into()
            })
        );
    }

    #[test]
    fn new_defaults_to_standard_without_seed() {
        assert_eq!(
            parse(&args("nouveau m.ofm")),
            Ok(Command::New {
                path: "m.ofm".into(),
                size: WorldSize::Standard,
                seed: None,
                data: "data".into()
            })
        );
    }

    #[test]
    fn parses_info() {
        assert_eq!(
            parse(&args("info m.ofm")),
            Ok(Command::Info {
                path: "m.ofm".into()
            })
        );
    }

    pub(crate) fn rules() -> RuleSet {
        RuleSet::load_dir(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../data"
        )))
        .expect("repository rules load")
    }

    #[test]
    fn parses_new_commands() {
        assert_eq!(
            parse(&args("simuler m.ofm --saisons 2")),
            Ok(Command::Simulate {
                path: "m.ofm".into(),
                span: Span::Seasons(2)
            })
        );
        assert_eq!(
            parse(&args("simuler m.ofm")),
            Ok(Command::Simulate {
                path: "m.ofm".into(),
                span: Span::Days(1)
            })
        );
        assert_eq!(
            parse(&args("simuler m.ofm --jusqu-au 2027-05-01")),
            Ok(Command::Simulate {
                path: "m.ofm".into(),
                span: Span::Until(Date::from_ymd(2027, 5, 1).unwrap())
            })
        );
        assert_eq!(
            parse(&args("calendrier m.ofm --club Orsk")),
            Ok(Command::Fixtures {
                path: "m.ofm".into(),
                club: "Orsk".into(),
                nation: None
            })
        );
        for line in [
            "calendrier m.ofm --club Orsk --nation Vellaria",
            "calendrier m.ofm --nation Vellaria --club Orsk",
        ] {
            assert_eq!(
                parse(&args(line)),
                Ok(Command::Fixtures {
                    path: "m.ofm".into(),
                    club: "Orsk".into(),
                    nation: Some("Vellaria".into())
                }),
                "{line}"
            );
        }
        assert_eq!(
            parse(&args("classement m.ofm")),
            Ok(Command::Table {
                path: "m.ofm".into(),
                competition: None
            })
        );
        assert_eq!(
            parse(&args("coefficients m.ofm --clubs")),
            Ok(Command::Coefficients {
                path: "m.ofm".into(),
                clubs: true
            })
        );
        assert_eq!(
            parse(&args("coefficients m.ofm")),
            Ok(Command::Coefficients {
                path: "m.ofm".into(),
                clubs: false
            })
        );
        assert_eq!(
            parse(&args("qualification m.ofm --club Orsk --nation Vellaria")),
            Ok(Command::Qualification {
                path: "m.ofm".into(),
                club: "Orsk".into(),
                nation: Some("Vellaria".into())
            })
        );
        assert_eq!(
            parse(&args(
                "match m.ofm --date 2026-11-28 --club Orsk --nation Vellaria"
            )),
            Ok(Command::Match {
                path: "m.ofm".into(),
                club: "Orsk".into(),
                nation: Some("Vellaria".into()),
                date: Date::from_ymd(2026, 11, 28),
            })
        );
        let transfers = |club: Option<&str>, nation: Option<&str>| {
            Ok(Command::Transfers {
                path: "m.ofm".into(),
                club: club.map(String::from),
                nation: nation.map(String::from),
            })
        };
        for (line, club, nation) in [
            ("transferts m.ofm", None, None),
            ("transferts m.ofm --nation Vellaria", None, Some("Vellaria")),
            ("transferts m.ofm --club Orsk", Some("Orsk"), None),
        ] {
            assert_eq!(parse(&args(line)), transfers(club, nation), "{line}");
        }
        assert!(parse(&args("transferts m.ofm --date 2026-11-28")).is_err());
        assert!(parse(&args("finances m.ofm")).is_err());
        assert_eq!(
            parse(&args("joueur m.ofm --club Orsk --nom Vel")),
            Ok(Command::Player {
                path: "m.ofm".into(),
                name: "Vel".into(),
                club: Some("Orsk".into()),
                nation: None
            })
        );
        assert!(parse(&args("joueur m.ofm --club Orsk")).is_err());
        assert_eq!(
            parse(&args("effectif m.ofm --club Orsk")),
            Ok(Command::Squad {
                path: "m.ofm".into(),
                club: "Orsk".into(),
                nation: None
            })
        );
        assert_eq!(
            parse(&args("joueurs m.ofm --competition Coupe")),
            Ok(Command::Players {
                path: "m.ofm".into(),
                of: Players::Competition(Some("Coupe".into())),
            })
        );
        assert_eq!(
            parse(&args("joueurs m.ofm --club Orsk")),
            Ok(Command::Players {
                path: "m.ofm".into(),
                of: Players::Club("Orsk".into(), None),
            })
        );
        assert_eq!(
            parse(&args("palmares m.ofm --nation Orsk")),
            Ok(Command::Honours {
                path: "m.ofm".into(),
                nation: Some("Orsk".into())
            })
        );
        assert_eq!(
            parse(&args("nouveau m.ofm --donnees mods"))
                .map(|c| matches!(c, Command::New { data, .. } if data == Path::new("mods"))),
            Ok(true)
        );
    }

    #[test]
    fn rejects_bad_new_commands() {
        for bad in [
            "match m.ofm",
            "match m.ofm --club Orsk --date 2027-02-30",
            "joueurs",
            "joueurs m.ofm --club Orsk --competition Coupe",
            "joueurs m.ofm --nation Vellaria",
            "simuler",
            "simuler m.ofm --jours 2 --saisons 1",
            "simuler m.ofm --jusqu-au 2027-02-30",
            "simuler m.ofm --saisons 0",
            "simuler m.ofm --jours x",
            "calendrier m.ofm",
            "qualification m.ofm",
            "coefficients m.ofm --club Orsk",
            "calendrier m.ofm --nation Vellaria",
            "calendrier m.ofm --club Orsk --saison 2",
            "classement",
            "palmares m.ofm --nation",
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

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
    fn simulate_until_plays_the_given_day_and_refuses_the_past() {
        let path = std::env::temp_dir().join(format!("ofm-cli-test-{}.ofm", std::process::id()));
        let sim = ofm_sim::new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let today = sim.world().meta.today;
        save(sim.world(), &path).unwrap();
        assert!(simulate(&path, Span::Until(today.add_days(-1))).is_err());
        assert_eq!(load(&path).unwrap().meta.today, today); // nothing saved
        simulate(&path, Span::Until(today.add_days(2))).unwrap();
        assert_eq!(load(&path).unwrap().meta.today, today.add_days(3));
        std::fs::remove_file(&path).unwrap();
    }
    #[test]
    fn season_labels() {
        let d = |y, m, day| Date::from_ymd(y, m, day).unwrap();
        let mut season = Season {
            nation: Some(NationId(0)),
            start: d(2026, 8, 1),
            end: d(2027, 5, 30),
            closed: false,
            synthetic: false,
        };
        assert_eq!(season_label(&season), "2026-27");
        season.end = d(2026, 12, 20);
        assert_eq!(season_label(&season), "2026");
        (season.start, season.end) = (d(2099, 8, 1), d(2100, 5, 30));
        assert_eq!(season_label(&season), "2099-00");
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            "",
            "nouveau",
            "info",
            "simuler",
            "nouveau m.ofm --taille geante",
            "nouveau m.ofm --graine abc",
            "nouveau m.ofm --graine",
            "nouveau m.ofm --inconnu 1",
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
