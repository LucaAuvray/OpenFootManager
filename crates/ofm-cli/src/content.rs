//! Community contents: checked, packed in one file, unpacked, and made from a foreign base.

use std::error::Error;
use std::path::{Path, PathBuf};

use ofm_content::{
    Files, Pack, Plugins, Problem, Setup, archive, assemble, import, read, write_dir,
};

use ofm_gather::gather;
use ofm_sim::Simulation;
use ofm_view::person::level_text;
use ofm_view::view;
use ofm_view::view::{Block, Screen};
use ofm_world::load;

use crate::file_and_options;

/// Problems shown at once: the first ones often cause the others.
const SHOWN: usize = 50;

#[derive(Debug, PartialEq, Eq)]
pub enum Order {
    /// Several are checked together, over the rules of a folder.
    Check(Vec<PathBuf>, PathBuf),
    Pack(PathBuf, PathBuf),
    Unpack(PathBuf, PathBuf),
    /// What the scripts of contents show of a game: their list, or a screen.
    Show {
        game: PathBuf,
        contents: Vec<PathBuf>,
        screen: Option<String>,
        arg: String,
    },
    Import {
        adapter: PathBuf,
        source: PathBuf,
        to: PathBuf,
        data: PathBuf,
    },
    /// Players and matches from free sources, for the content at `to`.
    Gather {
        survey: PathBuf,
        to: PathBuf,
        data: PathBuf,
    },
}

/// The words after `contenu`.
pub fn parse(rest: &[String]) -> Result<Order, String> {
    let (what, rest) = rest
        .split_first()
        .ok_or("contenu : verifier, empaqueter, deballer, importer ou relever attendu")?;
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
        "empaqueter" => {
            let (from, to): (PathBuf, PathBuf) = two("empaqueter")?;
            // a slip of the hand never writes over a game
            if to.extension().is_none_or(|e| e != "ofmpack") {
                return Err("contenu empaqueter : le fichier produit finit par .ofmpack".into());
            }
            Ok(Order::Pack(from, to))
        }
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
        "relever" => {
            let (survey, options) = file_and_options("contenu relever", rest)?;
            let (mut to, mut data) = (None, PathBuf::from("data"));
            for (option, value) in options {
                match option {
                    "--vers" => to = Some(value.into()),
                    "--donnees" => data = value.into(),
                    _ => return Err(format!("contenu relever : option inconnue : {option}")),
                }
            }
            Ok(Order::Gather {
                survey,
                to: to.ok_or("contenu relever : --vers <contenu> attendu")?,
                data,
            })
        }
        other => Err(format!("contenu : « {other} » inconnu")),
    }
}

/// The words after `greffon`.
pub fn parse_show(rest: &[String]) -> Result<Order, String> {
    let (game, options) = file_and_options("greffon", rest)?;
    let (mut contents, mut screen, mut arg) = (Vec::new(), None, String::new());
    for (option, value) in options {
        match option {
            "--contenu" => contents.push(value.into()),
            "--ecran" => screen = Some(value.to_owned()),
            "--argument" => arg = value.to_owned(),
            _ => return Err(format!("greffon : option inconnue : {option}")),
        }
    }
    if contents.is_empty() {
        return Err("greffon : --contenu <dossier ou .ofmpack> attendu".into());
    }
    Ok(Order::Show {
        game,
        contents,
        screen,
        arg,
    })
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
                    ("matchs", p.fixtures.len()),
                    ("pays d'origine", p.countries.len()),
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
        Order::Show {
            game,
            contents,
            screen,
            arg,
        } => {
            let world = load(game).map_err(|e| format!("{} : {e}", game.display()))?;
            let mut plugins = Plugins::load(&open(contents)?);
            let mut sim = Simulation::new(world);
            let manager = (!sim.world().managers.is_empty()).then_some(0);
            let menu = plugins.menu();
            let Some(asked) = screen else {
                for (title, screen) in &menu {
                    if let Screen::Plugin { pack, id, .. } = screen {
                        println!("--ecran {id} : {title} ({pack})");
                    }
                }
                let mut feed = view(sim.world(), manager, &Screen::News(None));
                plugins.comment(&mut sim, manager, &mut feed);
                println!("\nActualités, commentaires des greffons compris");
                print!("{}", plain(&feed.blocks));
                return Ok(());
            };
            let found = menu.into_iter().find_map(|(_, screen)| match screen {
                Screen::Plugin { pack, id, .. } if id == *asked => Some(Screen::Plugin {
                    pack,
                    id,
                    arg: arg.clone(),
                }),
                _ => None,
            });
            let found =
                found.ok_or_else(|| format!("aucun écran « {asked} » dans ces contenus"))?;
            let shown = plugins.view(&mut sim, manager, &found);
            println!("{} — {}", shown.title, shown.note);
            print!("{}", plain(&shown.blocks));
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
        Order::Gather { survey, to, data } => {
            let tell = |what: &str| eprintln!("{what}");
            let mut made = gather(survey, to, data, &tell).map_err(told)?;
            made.clubs.sort_by_key(|c| std::cmp::Reverse(c.level));
            for c in &made.clubs {
                let level = level_text(c.level as i32);
                println!("{level:>5} {:<28} {} joueurs", c.name, c.players);
            }
            made.unknown_leagues.sort_by_key(|l| std::cmp::Reverse(l.1));
            for (league, seasons) in made.unknown_leagues.iter().take(SHOWN) {
                println!("sans niveau : {league} ({seasons} saisons)");
            }
            if !made.left_out.is_empty() {
                let (count, names) = (made.left_out.len(), made.left_out.join(", "));
                println!(
                    "laissés de côté, sans page ou sans date de naissance ({count}) : {names}"
                );
            }
            for warning in &made.warnings {
                println!("à revoir : {warning}");
            }
            println!(
                "{} : {} joueurs, {} matchs",
                to.display(),
                made.players,
                made.fixtures
            );
        }
    }
    Ok(())
}

/// The blocks a script can make, as text.
fn plain(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Heading(text) => out += &format!("\n{text}\n"),
            Block::Lines(cells) => cells.iter().for_each(|c| out += &format!("  {}\n", c.text)),
            Block::Bars(bars) => bars
                .iter()
                .for_each(|b| out += &format!("  {} : {} sur {}\n", b.label, b.text, b.max)),
            Block::Table(t) => {
                let titles = t.columns.iter().map(|c| c.title.as_ref()).collect();
                let rows = (t.rows.iter()).map(|r| r.iter().map(|c| c.text.as_str()).collect());
                let all: Vec<Vec<&str>> = std::iter::once(titles).chain(rows).collect();
                let wide = |i: usize| all.iter().map(|r| r[i].chars().count()).max().unwrap_or(0);
                let widths: Vec<usize> = (0..t.columns.len()).map(wide).collect();
                for row in &all {
                    for ((text, width), column) in row.iter().zip(&widths).zip(&t.columns) {
                        out += &if column.number {
                            format!("  {text:>width$}")
                        } else {
                            format!("  {text:<width$}")
                        };
                    }
                    out.truncate(out.trim_end().len());
                    out.push('\n');
                }
            }
            Block::Columns(sides) => sides.iter().for_each(|side| out += &plain(side)),
            _ => {}
        }
    }
    out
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
            (
                "empaqueter a b.ofmpack",
                Order::Pack("a".into(), "b.ofmpack".into()),
            ),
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
        let gather = Order::Gather {
            survey: "r.toml".into(),
            to: "v".into(),
            data: "d".into(),
        };
        let line = "relever r.toml --vers v --donnees d";
        assert_eq!(parse(&args(line)), Ok(gather));
        for line in [
            "",
            "relever r.toml",
            "relever r.toml --vers v --taille 3",
            "verifier",
            "verifier --donnees d",
            "empaqueter a",
            "empaqueter a partie.ofm",
            "importer a --vers v",
            "jeter a",
        ] {
            assert!(parse(&args(line)).is_err(), "{line}");
        }
    }

    #[test]
    fn parses_what_a_script_shows() {
        let show = Order::Show {
            game: "m.ofm".into(),
            contents: vec!["a".into()],
            screen: Some("s".into()),
            arg: "3".into(),
        };
        let line = "m.ofm --contenu a --ecran s --argument 3";
        assert_eq!(parse_show(&args(line)), Ok(show));
        for line in [
            "",
            "m.ofm",
            "m.ofm --ecran s",
            "m.ofm --contenu a --taille 3",
        ] {
            assert!(parse_show(&args(line)).is_err(), "{line}");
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
