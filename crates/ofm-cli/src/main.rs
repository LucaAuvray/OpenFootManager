//! `ofm`: headless command line for OpenFootManager.

mod content;
mod host;
mod life;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ofm_core::Date;
use ofm_play::Sharing;
use ofm_sim::Simulation;
use ofm_view::{
    continental, current_season, edition_title, edition_under_way, find_club, find_competition,
    find_nation, find_team, fixture_lines, honours_lines, international, market, matches, name_of,
    person, season_label, table_lines, team_name,
};
use ofm_world::{ClubId, CompetitionKind, GenParams, NationId, World, WorldSize, load, save};

const USAGE: &str = "usage :
  ofm nouveau <fichier> [--taille demo|standard|complet] [--graine <entier>] [--donnees <dossier>]
      [--contenu <dossier ou .ofmpack>]...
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
  ofm recruteurs <fichier>
  ofm suivre|delaisser <fichier> --joueur <nom> [--club <nom>] [--nation <nom>]
  ofm prospecter <fichier> --competition <nom> [--poste GB|DC|LAT|MDF|MC|ML|MO|AIL|BU] [--age <n>]
      [--semaines <n>]
  ofm rappeler <fichier> --mission <n>
  ofm demissionner <fichier>
  ofm heberger <fichier> [--port <n>] [--delai <heures>]
  ofm palmares <fichier> [--nation <nom>]
  ofm coefficients <fichier> [--clubs]
  ofm qualification <fichier> --club <nom> [--nation <nom>]
  ofm selection <fichier> [--nation <nom>]
  ofm info <fichier>
  ofm contenu verifier <dossier ou .ofmpack>... [--donnees <dossier>]
  ofm contenu empaqueter <dossier> <fichier.ofmpack>
  ofm contenu deballer <fichier.ofmpack> <dossier>
  ofm contenu importer <adaptateur.toml> --source <dossier> --vers <dossier> [--donnees <dossier>]
  ofm contenu relever <releve.toml> --vers <contenu> [--donnees <dossier>]
  ofm greffon <fichier> --contenu <dossier ou .ofmpack>... [--ecran <id>] [--argument <texte>]";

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
        /// Community contents, in the order they are laid.
        contents: Vec<PathBuf>,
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
    /// The team of a nation, or the ranking of all of them.
    Nation {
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
    Content(content::Order),
    /// Opens the game to those who are invited.
    Host(PathBuf, Sharing),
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
            let mut contents = Vec::new();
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
                    "--contenu" => contents.push(value.into()),
                    other => return Err(format!("option inconnue : {other}")),
                }
            }
            Ok(Command::New {
                path,
                size,
                seed,
                data,
                contents,
            })
        }
        "contenu" => content::parse(rest).map(Command::Content),
        "greffon" => content::parse_show(rest).map(Command::Content),
        "heberger" => {
            let (path, options) = file_and_options("heberger", rest)?;
            let mut sharing = Sharing::default();
            for (name, value) in options {
                let wrong = || format!("{name} : nombre attendu, pas « {value} »");
                match name {
                    "--port" => {
                        let port = value.parse::<u16>().ok().filter(|p| *p > 0);
                        sharing.port = Some(port.ok_or_else(wrong)?);
                    }
                    "--delai" => {
                        let hours = value.parse::<u32>().map_err(|_| wrong())?;
                        sharing.patience = Duration::from_secs(u64::from(hours) * 3600);
                    }
                    _ => return Err(format!("heberger : option inconnue : {name}")),
                }
            }
            Ok(Command::Host(path, sharing))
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
        "selection" => {
            let (path, options) = file_and_options("selection", rest)?;
            let nation = match options[..] {
                [] => None,
                [("--nation", name)] => Some(name.to_owned()),
                _ => return Err("selection : seule --nation <nom> est permise".into()),
            };
            Ok(Command::Nation { path, nation })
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
            contents,
        } => new_world(&path, size, seed, &data, &contents),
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
        Command::Nation { path, nation } => national_team(&path, nation.as_deref()),
        Command::Info { path } => info(&path),
        Command::Life(path, order) => life::run(&path, &order),
        Command::Content(order) => content::run(&order),
        Command::Host(path, sharing) => host::run(path, sharing),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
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
    contents: &[PathBuf],
) -> Result<(), Box<dyn Error>> {
    let setup = content::setup(contents, data)?;
    let seed = seed.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    });
    let t = Instant::now();
    let sim = setup.new_game(&GenParams::preset(size), seed)?;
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

fn table(path: &Path, competition: Option<&str>) -> Result<(), Box<dyn Error>> {
    let (w, named) = (load(path)?, competition.is_some());
    let kinds = [
        CompetitionKind::League,
        CompetitionKind::SecondStage,
        CompetitionKind::Continental,
        CompetitionKind::International,
    ];
    let competition = find_competition(&w, competition, &kinds)?;
    let edition = edition_under_way(&w, competition)?;
    println!("{}", edition_title(&w, edition));
    let lines = match w.competitions[competition.index()].kind {
        CompetitionKind::International => international::edition_lines(&w, edition),
        CompetitionKind::Continental => continental::edition_lines(&w, edition),
        _ => table_lines(&w, edition),
    };
    for line in lines {
        println!("{line}");
    }
    if !named {
        println!(
            "\nautres championnats, coupes continentales et compétitions de sélections : --competition <nom>"
        );
    }
    Ok(())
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
                CompetitionKind::SecondStage,
                CompetitionKind::Cup,
                CompetitionKind::Continental,
                CompetitionKind::International,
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
        None => w.nations_in_play().collect(),
    };
    if nation.is_none() {
        let nations = international::honours_lines(&w);
        for line in continental::honours_lines(&w).iter().chain(&nations) {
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

/// The team of a nation, or the ranking of all of them.
fn national_team(path: &Path, nation: Option<&str>) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let lines = match nation {
        Some(query) => international::nation_lines(&w, find_nation(&w, query)?),
        None => international::world_ranking_lines(&w),
    };
    lines.iter().for_each(|line| println!("{line}"));
    Ok(())
}

fn info(path: &Path) -> Result<(), Box<dyn Error>> {
    let t = Instant::now();
    let w = load(path)?;
    let loaded = t.elapsed();
    println!("graine {}", w.meta.seed);
    println!("date du monde {}", w.meta.today);
    for p in &w.packs {
        println!("contenu {} {} ({})", p.name, p.version, p.id);
    }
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
    use ofm_rules::RuleSet;

    use super::*;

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
                data: "data".into(),
                contents: Vec::new(),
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
                data: "data".into(),
                contents: Vec::new(),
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
        for nation in [None, Some("Orsk".to_owned())] {
            let option = nation.as_ref().map_or("", |_| "--nation Orsk");
            assert_eq!(
                parse(&args(&format!("selection m.ofm {option}"))),
                Ok(Command::Nation {
                    path: "m.ofm".into(),
                    nation
                })
            );
        }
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
            "selection m.ofm --club Orsk",
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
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
            "heberger",
            "heberger m.ofm --port 0",
            "heberger m.ofm --port 70000",
            "heberger m.ofm --delai -1",
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
        let sharing = Sharing {
            port: Some(4000),
            patience: Duration::from_secs(2 * 3600),
        };
        let host = Command::Host("m.ofm".into(), sharing);
        assert_eq!(
            parse(&args("heberger m.ofm --port 4000 --delai 2")),
            Ok(host)
        );
    }
}
