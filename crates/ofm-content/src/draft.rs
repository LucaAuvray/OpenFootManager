//! A content being edited: what a form can show, and the texts it becomes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::files::{Files, read, write_dir};
use crate::pack::{CLUB_COLUMNS, CLUBS, FORMAT, MANIFEST, PLAYER_COLUMNS, PLAYERS};
use crate::table::{self, Records};
use crate::{Manifest, NationFile, Pack, Problem, assemble};

/// The rows of a CSV file as they are written: whatever is wrong in them stays, to be put right.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Sheet {
    fn new(columns: &[&str]) -> Sheet {
        Sheet {
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
            rows: Vec::new(),
        }
    }

    fn parse(file: &str, text: &str) -> Result<Sheet, Problem> {
        let Records { columns, rows } =
            table::records(text, None).map_err(|(line, say)| match line {
                Some(line) => Problem::new(file, say).at(line),
                None => Problem::new(file, say),
            })?;
        let own = |(_, r): (usize, csv::StringRecord)| r.iter().map(str::to_owned).collect();
        Ok(Sheet {
            columns,
            rows: rows.into_iter().map(own).collect(),
        })
    }

    fn text(&self) -> String {
        let columns: Vec<&str> = self.columns.iter().map(String::as_str).collect();
        table::write(&columns, self.rows.iter().cloned())
    }

    fn at(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == column)
    }

    /// Empty when the column or the value is absent.
    pub fn get(&self, row: usize, column: &str) -> &str {
        let value = self.at(column).and_then(|at| self.rows[row].get(at));
        value.map_or("", String::as_str)
    }

    pub fn set(&mut self, row: usize, column: &str, value: &str) {
        let at = self.at(column).unwrap_or_else(|| {
            self.columns.push(column.to_owned());
            for row in &mut self.rows {
                row.push(String::new());
            }
            self.columns.len() - 1
        });
        let row = &mut self.rows[row];
        if row.len() <= at {
            row.resize(at + 1, String::new());
        }
        row[at] = value.to_owned();
    }

    /// A new empty row, the last one.
    pub fn add(&mut self) -> usize {
        self.rows.push(vec![String::new(); self.columns.len()]);
        self.rows.len() - 1
    }
}

#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub manifest: Manifest,
    /// By file.
    pub nations: Vec<(String, NationFile)>,
    pub clubs: Sheet,
    pub players: Sheet,
    /// By path in the content.
    pub rules: Vec<(String, String)>,
    pub scripts: Vec<(String, String)>,
    /// Files it does not know, left as they are.
    others: Files,
    /// The texts on the disk.
    saved: Files,
}

impl Draft {
    pub fn new(name: &str) -> Draft {
        Draft {
            manifest: Manifest {
                format: FORMAT,
                id: plain(name),
                name: name.to_owned(),
                version: "1.0".into(),
                ..Manifest::default()
            },
            clubs: Sheet::new(&CLUB_COLUMNS),
            players: Sheet::new(&PLAYER_COLUMNS),
            ..Draft::default()
        }
    }

    /// Refuses texts a form cannot show; wrong values are told by `check`.
    pub fn open(files: Files) -> Result<Draft, Vec<Problem>> {
        let mut draft = Draft::new("");
        let mut problems = Vec::new();
        let mut keep = |problem: Problem| problems.push(problem);
        let missing = Problem::new(MANIFEST, "fichier absent");
        if !files.contains_key(MANIFEST) {
            keep(missing);
        }
        for (file, text) in &files {
            let folder = file.split_once('/').map_or("", |(folder, _)| folder);
            match (file.as_str(), folder) {
                (MANIFEST, _) => match toml::from_str(text) {
                    Ok(manifest) => draft.manifest = manifest,
                    Err(e) => keep(Problem::new(file, e.to_string())),
                },
                (CLUBS, _) => match Sheet::parse(file, text) {
                    Ok(sheet) => draft.clubs = sheet,
                    Err(problem) => keep(problem),
                },
                (PLAYERS, _) => match Sheet::parse(file, text) {
                    Ok(sheet) => draft.players = sheet,
                    Err(problem) => keep(problem),
                },
                (_, "nations") => match toml::from_str(text) {
                    Ok(nation) => draft.nations.push((file.clone(), nation)),
                    Err(e) => keep(Problem::new(file, e.to_string())),
                },
                (_, "rules") => draft.rules.push((file.clone(), text.clone())),
                (_, "scripts") => draft.scripts.push((file.clone(), text.clone())),
                _ => {
                    draft.others.insert(file.clone(), text.clone());
                }
            }
        }
        draft.saved = files;
        if problems.is_empty() {
            Ok(draft)
        } else {
            Err(problems)
        }
    }

    /// The texts it becomes. A file that says the same as on the disk keeps its text, comments and all.
    pub fn files(&self) -> Files {
        let mut manifest = self.manifest.clone();
        manifest.authors.retain(|a| !a.trim().is_empty());
        let mut files = self.others.clone();
        let mut put = |file: &str, same: &dyn Fn(&str) -> bool, text: &dyn Fn() -> String| {
            let saved = self.saved.get(file).filter(|saved| same(saved));
            files.insert(file.to_owned(), saved.cloned().unwrap_or_else(text));
        };
        let toml = |text: Result<String, toml::ser::Error>| text.expect("plain values");
        put(
            MANIFEST,
            &|saved| toml::from_str(saved).is_ok_and(|m: Manifest| m == manifest),
            &|| toml(toml::to_string(&manifest)),
        );
        for (file, nation) in &self.nations {
            let mut nation = nation.clone();
            // lines left empty in a list of names
            nation.first_names.retain(|n| !n.trim().is_empty());
            nation.last_names.retain(|n| !n.trim().is_empty());
            put(
                file,
                &|saved| toml::from_str(saved).is_ok_and(|n: NationFile| n == nation),
                &|| toml(toml::to_string(&nation)),
            );
        }
        for (file, sheet) in [(CLUBS, &self.clubs), (PLAYERS, &self.players)] {
            if !sheet.rows.is_empty() {
                let same = |saved: &str| Sheet::parse(file, saved).is_ok_and(|s| s == *sheet);
                put(file, &same, &|| sheet.text());
            }
        }
        let texts = self.rules.iter().chain(&self.scripts);
        for (file, text) in texts.filter(|(_, text)| !text.trim().is_empty()) {
            files.insert(file.clone(), text.clone());
        }
        files
    }

    pub fn is_saved(&self) -> bool {
        self.files() == self.saved
    }

    /// Everything that keeps it from being played over the rules of `data`.
    pub fn check(&self, data: &Path) -> Vec<Problem> {
        match Pack::parse(&self.files()) {
            Ok(pack) => assemble(data, &[pack]).err().unwrap_or_default(),
            Err(problems) => problems,
        }
    }

    pub fn save(&mut self, folder: &Path) -> Result<(), Problem> {
        let files = self.files();
        write_dir(folder, &self.saved, &files)?;
        self.saved = files;
        Ok(())
    }
}

/// An identifier made of a name: "Côte d'Écume" gives "cote-d-ecume".
pub fn plain(name: &str) -> String {
    let letter = |c: char| match c {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ÿ' | 'ý' => 'y',
        c if c.is_ascii_alphanumeric() => c,
        _ => '-',
    };
    let text: String = name.to_lowercase().chars().map(letter).collect();
    let words: Vec<&str> = text.split('-').filter(|w| !w.is_empty()).collect();
    let mut id = words.join("-");
    id.truncate(40); // only ASCII is left
    match id.trim_end_matches('-') {
        "" => "contenu".into(),
        id => id.into(),
    }
}

/// A content found in a folder.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub pack: Result<Pack, Vec<Problem>>,
}

/// The contents right under `folder`, those that are folders first: they are the ones being written.
pub fn find(folder: &Path) -> Vec<Found> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|e| e.path()).collect();
    paths.retain(|p| {
        p.join(MANIFEST).is_file() || p.is_file() && p.extension().is_some_and(|e| e == "ofmpack")
    });
    paths.sort_by_key(|p| (p.is_file(), p.clone()));
    let open = |path: PathBuf| Found {
        pack: read(&path)
            .map_err(|p| vec![p])
            .and_then(|files| Pack::parse(&files)),
        path,
    };
    paths.into_iter().map(open).collect()
}

/// Those a game can be played with, and those with mistakes. Of two with the same id, the first: a content unpacked beside
/// its file is still one content.
pub fn installed(folder: &Path) -> Vec<Found> {
    let mut found = find(folder);
    let mut known = BTreeSet::new();
    found.retain(|f| {
        let id = f.pack.as_ref().map(|p| p.manifest.id.clone());
        id.is_err() || id.is_ok_and(|id| known.insert(id))
    });
    found
}
