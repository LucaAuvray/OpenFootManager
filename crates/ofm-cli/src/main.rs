//! `ofm`: headless command line for OpenFootManager.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ofm_rules::RuleSet;
use ofm_world::{GenParams, WorldSize, generate, load, save};

const USAGE: &str = "usage :
  ofm nouveau <fichier> [--taille demo|standard|complet] [--graine <entier>]
  ofm info <fichier>";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    New {
        path: PathBuf,
        size: WorldSize,
        seed: Option<u64>,
    },
    Info {
        path: PathBuf,
    },
}

/// `args` without the program name.
fn parse(args: &[String]) -> Result<Command, String> {
    let (command, rest) = args.split_first().ok_or("commande manquante")?;
    match command.as_str() {
        "nouveau" => {
            let (path, mut options) = rest
                .split_first()
                .filter(|(path, _)| !path.starts_with("--"))
                .ok_or("nouveau : fichier manquant")?;
            let (mut size, mut seed) = (WorldSize::Standard, None);
            while let [name, tail @ ..] = options {
                let value = tail
                    .first()
                    .ok_or_else(|| format!("{name} : valeur manquante"))?;
                match name.as_str() {
                    "--taille" => {
                        size = match value.as_str() {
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
                    other => return Err(format!("option inconnue : {other}")),
                }
                options = &tail[1..];
            }
            Ok(Command::New {
                path: path.into(),
                size,
                seed,
            })
        }
        "info" => match rest {
            [path] => Ok(Command::Info { path: path.into() }),
            [] => Err("info : fichier manquant".into()),
            _ => Err("info : un seul fichier attendu".into()),
        },
        other => Err(format!("commande inconnue : {other}")),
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
        Command::New { path, size, seed } => new_world(&path, size, seed),
        Command::Info { path } => info(&path),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}

fn new_world(path: &Path, size: WorldSize, seed: Option<u64>) -> Result<(), Box<dyn Error>> {
    // shortcut: rules read from ./data (run from the repository root), until `--donnees` exists
    let rules =
        RuleSet::load_dir(Path::new("data")).map_err(|e| format!("règles de data/ : {e}"))?;
    let seed = seed.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    });
    let t = Instant::now();
    let world = generate(&GenParams::preset(size), &rules, seed);
    let generated = t.elapsed();
    println!("graine {seed}");
    println!(
        "{} nations, {} clubs, {} personnes, générés en {generated:.2?}",
        world.nations.len(),
        world.clubs.len(),
        world.persons.len()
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

fn info(path: &Path) -> Result<(), Box<dyn Error>> {
    let t = Instant::now();
    let w = load(path)?;
    let loaded = t.elapsed();
    let (y, m, d) = w.meta.today.ymd();
    println!("graine {}", w.meta.seed);
    println!("date du monde {y:04}-{m:02}-{d:02}");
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
    println!("chargé en {loaded:.2?}");
    Ok(())
}

#[cfg(test)]
mod tests {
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
                seed: Some(42)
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
                seed: None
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
