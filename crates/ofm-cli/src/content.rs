//! Community contents: checked, packed in one file, unpacked, and made from a foreign base.

use std::error::Error;
use std::path::{Path, PathBuf};

use ofm_content::{Files, Pack, Problem, Setup, archive, assemble, import, read, write_dir};

use crate::file_and_options;

/// Problems shown at once: the first ones often cause the others.
const SHOWN: usize = 50;

#[derive(Debug, PartialEq, Eq)]
pub enum Order {
    /// Several are checked together, over the rules of a folder.
    Check(Vec<PathBuf>, PathBuf),
    Pack(PathBuf, PathBuf),
    Unpack(PathBuf, PathBuf),
    Import {
        adapter: PathBuf,
        source: PathBuf,
        to: PathBuf,
        data: PathBuf,
    },
}

/// The words after `contenu`.
pub fn parse(rest: &[String]) -> Result<Order, String> {
    let (what, rest) = rest
        .split_first()
        .ok_or("contenu : verifier, empaqueter, deballer ou importer attendu")?;
    let two = |what: &str| match rest {
        [from, to] => Ok((from.into(), to.into())),
        _ => Err(format!("contenu {what} : deux chemins attendus")),
    };
    match what.as_str() {
        "verifier" => {
            let paths = rest.iter().take_while(|a| !a.starts_with("--")).count();
            let (paths, options) = rest.split_at(paths);
            let Some((last, others)) = paths.split_last() else {
                return Err("contenu verifier : au moins un contenu attendu".into());
            };
            let last = [std::slice::from_ref(last), options].concat();
            let (last, options) = file_and_options("contenu verifier", &last)?;
            let data = match options[..] {
                [] => "data".into(),
                [("--donnees", data)] => data.into(),
                _ => return Err("contenu verifier : seule --donnees <dossier> est permise".into()),
            };
            let paths = others.iter().map(PathBuf::from).chain([last]).collect();
            Ok(Order::Check(paths, data))
        }
        "empaqueter" => two("empaqueter").map(|(from, to)| Order::Pack(from, to)),
        "deballer" => two("deballer").map(|(from, to)| Order::Unpack(from, to)),
        "importer" => {
            let (adapter, options) = file_and_options("contenu importer", rest)?;
            let (mut source, mut to, mut data) = (None, None, PathBuf::from("data"));
            for (option, value) in options {
                match option {
                    "--source" => source = Some(value.into()),
                    "--vers" => to = Some(value.into()),
                    "--donnees" => data = value.into(),
                    _ => return Err(format!("contenu importer : option inconnue : {option}")),
                }
            }
            Ok(Order::Import {
                adapter,
                source: source.ok_or("contenu importer : --source <dossier> attendu")?,
                to: to.ok_or("contenu importer : --vers <dossier> attendu")?,
                data,
            })
        }
        other => Err(format!("contenu : « {other} » inconnu")),
    }
}

/// The error of a command, one problem a line.
fn told(problems: Vec<Problem>) -> Box<dyn Error> {
    let count = problems.len();
    let mut lines: Vec<String> = (problems.iter().take(SHOWN))
        .map(|p| format!("  {p}"))
        .collect();
    if count > SHOWN {
        lines.push(format!("  … et {} autres", count - SHOWN));
    }
    format!("contenu refusé, {count} problème(s)\n{}", lines.join("\n")).into()
}

pub fn open(paths: &[PathBuf]) -> Result<Vec<Pack>, Box<dyn Error>> {
    let one = |path: &PathBuf| {
        let files = read(path).map_err(|p| told(vec![p]))?;
        Pack::parse(&files).map_err(told)
    };
    paths.iter().map(one).collect()
}

pub fn setup(paths: &[PathBuf], data: &Path) -> Result<Setup, Box<dyn Error>> {
    assemble(data, &open(paths)?).map_err(told)
}

pub fn run(order: &Order) -> Result<(), Box<dyn Error>> {
    match order {
        Order::Check(paths, data) => {
            let packs = open(paths)?;
            assemble(data, &packs).map_err(told)?;
            for p in &packs {
                let m = &p.manifest;
                println!("{} {} ({}) : prêt à jouer", m.name, m.version, m.id);
                let counts = [
                    ("pays", p.nations.len()),
                    ("clubs", p.clubs.len()),
                    ("joueurs", p.players.len()),
                    ("fichiers de règles", p.rules.len()),
                    ("greffons", p.scripts.len()),
                ];
                for (what, count) in counts.into_iter().filter(|c| c.1 > 0) {
                    println!("{count:>8} {what}");
                }
            }
        }
        Order::Pack(from, to) => {
            let files = read(from).map_err(|p| told(vec![p]))?;
            Pack::parse(&files).map_err(told)?;
            let bytes = archive(&files);
            std::fs::write(to, &bytes).map_err(|e| format!("{} : {e}", to.display()))?;
            let kib = bytes.len().div_ceil(1024);
            println!("{} : {} textes, {kib} Kio", to.display(), files.len());
        }
        Order::Unpack(from, to) => {
            let files = read(from).map_err(|p| told(vec![p]))?;
            write_dir(to, &Files::new(), &files).map_err(|p| told(vec![p]))?;
            println!("{} : {} textes", to.display(), files.len());
        }
        Order::Import {
            adapter,
            source,
            to,
            data,
        } => {
            let text = std::fs::read_to_string(adapter)
                .map_err(|e| format!("{} : {e}", adapter.display()))?;
            let made = import(&text, source, data).map_err(told)?;
            write_dir(to, &Files::new(), &made.files).map_err(|p| told(vec![p]))?;
            for p in made.refused.iter().take(SHOWN) {
                println!("écarté : {p}");
            }
            let count = made.refused.len();
            println!(
                "{} : contenu prêt, {count} ligne(s) écartée(s)",
                to.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn repository(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(rel)
    }

    #[test]
    fn parses_the_orders_about_contents() {
        for (line, order) in [
            (
                "verifier a b --donnees d",
                Order::Check(vec!["a".into(), "b".into()], "d".into()),
            ),
            ("verifier a", Order::Check(vec!["a".into()], "data".into())),
            ("empaqueter a b", Order::Pack("a".into(), "b".into())),
            ("deballer b a", Order::Unpack("b".into(), "a".into())),
            (
                "importer a --source s --vers v",
                Order::Import {
                    adapter: "a".into(),
                    source: "s".into(),
                    to: "v".into(),
                    data: "data".into(),
                },
            ),
        ] {
            assert_eq!(parse(&args(line)), Ok(order));
        }
        for line in [
            "",
            "verifier",
            "verifier --donnees d",
            "empaqueter a",
            "importer a --vers v",
            "jeter a",
        ] {
            assert!(parse(&args(line)).is_err(), "{line}");
        }
    }

    #[test]
    fn the_example_is_checked_packed_and_unpacked() {
        let folder = std::env::temp_dir().join(format!("ofm-cli-content-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (example, data) = (repository("examples/orvanie"), repository("data"));
        let (file, back) = (folder.join("o.ofmpack"), folder.join("retour"));
        run(&Order::Pack(example.clone(), file.clone())).unwrap();
        run(&Order::Unpack(file.clone(), back.clone())).unwrap();
        assert_eq!(read(&example).unwrap(), read(&back).unwrap());
        run(&Order::Check(vec![file.clone()], data.clone())).unwrap();
        let twice = run(&Order::Check(vec![example, file], data)).unwrap_err();
        assert!(twice.to_string().contains("deux fois"), "{twice}");
        // over an existing one, nothing is lost
        std::fs::write(back.join("clubs.csv"), "à moi").unwrap();
        run(&Order::Unpack(folder.join("o.ofmpack"), back.clone())).unwrap_err();
        let kept = std::fs::read_to_string(back.join("clubs.csv")).unwrap();
        assert_eq!(kept, "à moi");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
