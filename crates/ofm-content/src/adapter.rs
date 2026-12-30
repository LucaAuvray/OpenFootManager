//! A foreign base read through an adapter: a text that says which column each value of a content comes from.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Component, Path};

use serde::Deserialize;

use crate::files::Files;
use crate::pack::{CLUB_COLUMNS, CLUBS, FORMAT, Manifest, NationFile, PLAYERS, player_columns};
use crate::table::{self, Records};
use crate::{Pack, Problem, assemble};

const ADAPTER: &str = "adaptateur";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Adapter {
    format: u16,
    pack: Made,
    #[serde(default)]
    nations: Vec<NationFile>,
    clubs: Option<Section>,
    players: Option<Section>,
}

/// The manifest of the content it makes, whose format is the current one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Made {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    authors: Vec<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    license: String,
}

/// A file of the base and what its rows become.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    file: String,
    /// Found in the header when absent.
    separator: Option<String>,
    #[serde(default)]
    encoding: Encoding,
    /// The rows to take: all when absent.
    only: Option<Only>,
    /// By column of the content.
    columns: BTreeMap<String, Source>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Encoding {
    #[default]
    Utf8,
    Latin1,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Only {
    column: String,
    values: BTreeSet<String>,
}

/// Where a value comes from: a constant, or a column then what is made of it, in the order of the fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    value: Option<String>,
    column: Option<String>,
    lookup: Option<Lookup>,
    part: Option<Part>,
    #[serde(default)]
    values: BTreeMap<String, String>,
    /// For what `values` does not have; without it, the row is refused.
    other: Option<String>,
    date: Option<String>,
    from: Option<[f64; 2]>,
    to: Option<[f64; 2]>,
}

/// The value is a key of another file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    file: String,
    column: String,
    give: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    /// The first word.
    First,
    /// What comes after it.
    Rest,
}

/// What came out of a base.
#[derive(Clone, Debug, Default)]
pub struct Import {
    pub files: Files,
    /// The rows left out, by their place in the base.
    pub refused: Vec<Problem>,
}

/// Rows of a content, each with its line in the base.
#[derive(Default)]
struct Rows {
    file: String,
    columns: Vec<String>,
    rows: Vec<(usize, Vec<String>)>,
}

/// Reads the files of `folder` as `adapter` says. Rows that cannot be right in a content are left out and told; an adapter
/// that makes no sense is refused.
pub fn import(adapter: &str, folder: &Path, data: &Path) -> Result<Import, Vec<Problem>> {
    let refuse = |say: String| vec![Problem::new(ADAPTER, say)];
    let a: Adapter = toml::from_str(adapter).map_err(|e| refuse(e.to_string()))?;
    if a.format != FORMAT {
        let say = format!("format {} : ce jeu lit le format {FORMAT}", a.format);
        return Err(refuse(say));
    }
    let base = Base { folder, a: &a };
    let mut refused = Vec::new();
    let mut read = |section: &Option<Section>, known: Vec<String>| match section {
        Some(s) => base.rows(s, &known, &mut refused),
        None => Ok(Rows::default()),
    };
    let own = CLUB_COLUMNS.map(str::to_owned).to_vec();
    let mut clubs = read(&a.clubs, own).map_err(|p| vec![p])?;
    let mut players = read(&a.players, player_columns()).map_err(|p| vec![p])?;

    let mut made = Pack {
        manifest: Manifest {
            format: FORMAT,
            id: a.pack.id.clone(),
            name: a.pack.name.clone(),
            version: a.pack.version.clone(),
            authors: a.pack.authors.clone(),
            description: a.pack.description.clone(),
            license: a.pack.license.clone(),
            api: None,
        },
        ..Pack::default()
    };
    for n in &a.nations {
        let file = format!("nations/{}.toml", n.code.to_lowercase());
        made.nations.push((file, n.clone()));
    }
    // The content is checked as any other; the rows it complains of go, until it is sound: without a club, its players go too.
    loop {
        let mut files = made.files();
        for (file, rows) in [(CLUBS, &clubs), (PLAYERS, &players)] {
            if !rows.rows.is_empty() {
                files.insert(file.into(), rows.text());
            }
        }
        let problems = match Pack::parse(&files) {
            Ok(pack) => assemble(data, &[pack]).err().unwrap_or_default(),
            Err(problems) => problems,
        };
        if problems.is_empty() {
            refused.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
            return Ok(Import { files, refused });
        }
        let (mut out, mut others) = (0, Vec::new());
        for p in problems {
            let rows = match p.file.as_str() {
                CLUBS => &mut clubs,
                PLAYERS => &mut players,
                _ => {
                    others.push(p);
                    continue;
                }
            };
            // line 1 is the header
            let Some(i) = p.line.and_then(|l| l.checked_sub(2)) else {
                others.push(p);
                continue;
            };
            let (line, row) = &mut rows.rows[i];
            row.clear(); // a row may be wrong twice
            out += 1;
            refused.push(Problem::new(&rows.file, p.text).at(*line));
        }
        if !others.is_empty() || out == 0 {
            return Err(others);
        }
        for rows in [&mut clubs, &mut players] {
            rows.rows.retain(|(_, row)| !row.is_empty());
        }
    }
}

impl Rows {
    fn text(&self) -> String {
        let columns: Vec<&str> = self.columns.iter().map(String::as_str).collect();
        table::write(&columns, self.rows.iter().map(|(_, row)| row.clone()))
    }
}

struct Base<'a> {
    folder: &'a Path,
    a: &'a Adapter,
}

/// Prepared once for all the rows.
struct Ready<'a> {
    source: &'a Source,
    /// The column of its file.
    at: Option<usize>,
    lookup: Option<HashMap<String, String>>,
    decimals: usize,
}

impl Base<'_> {
    /// A file of the base, read as the section that uses it says.
    fn open(&self, file: &str) -> Result<Records, Problem> {
        let path = Path::new(file);
        if !(path.components()).all(|c| matches!(c, Component::Normal(_))) {
            let say = format!("« {file} » : il faut un fichier du dossier de la base");
            return Err(Problem::new(ADAPTER, say));
        }
        let bytes =
            fs::read(self.folder.join(path)).map_err(|e| Problem::new(file, e.to_string()))?;
        let sections = [&self.a.clubs, &self.a.players].into_iter().flatten();
        let section = sections.into_iter().find(|s| s.file == file);
        let text = match section.map_or(Encoding::Utf8, |s| s.encoding) {
            Encoding::Latin1 => bytes.iter().map(|&b| char::from(b)).collect(),
            Encoding::Utf8 => String::from_utf8(bytes).map_err(|_| {
                let say = "ce texte n'est pas en UTF-8 : essayer encoding = \"latin1\"";
                Problem::new(file, say)
            })?,
        };
        let separator = match section.and_then(|s| s.separator.as_deref()) {
            None => None,
            Some(s) => match s.as_bytes() {
                [one] => Some(*one),
                _ => {
                    let say = format!("separator « {s} » : il faut un seul caractère");
                    return Err(Problem::new(ADAPTER, say));
                }
            },
        };
        table::records(&text, separator).map_err(|(line, say)| {
            let p = Problem::new(file, say);
            match line {
                Some(line) => p.at(line),
                None => p,
            }
        })
    }

    fn rows(
        &self,
        section: &Section,
        known: &[String],
        refused: &mut Vec<Problem>,
    ) -> Result<Rows, Problem> {
        let records = self.open(&section.file)?;
        let column = |name: &str| place(&records, &section.file, name);
        let only = match &section.only {
            Some(only) => Some((column(&only.column)?, &only.values)),
            None => None,
        };
        let mut ready = Vec::new();
        if let Some(name) = section.columns.keys().find(|c| !known.contains(c)) {
            let say = format!("colonne {name} inconnue (connues : {})", known.join(", "));
            return Err(Problem::new(ADAPTER, say));
        }
        // in the order of the content, whatever that of the adapter
        let columns = || {
            known
                .iter()
                .filter_map(|c| section.columns.get_key_value(c))
        };
        for (name, source) in columns() {
            let wrong = |say: String| Problem::new(ADAPTER, format!("{name} : {say}"));
            if source.value.is_some() == source.column.is_some() {
                return Err(wrong("il faut value ou column".into()));
            }
            if source.from.is_some() != source.to.is_some()
                || source.from.is_some_and(|[a, b]| a == b)
            {
                return Err(wrong(
                    "from et to vont ensemble, chacun de deux nombres".into(),
                ));
            }
            if let Some(pattern) = &source.date
                && (parts(pattern).is_none())
            {
                let say = format!("date « {pattern} » : il faut YYYY, MM et DD une fois");
                return Err(wrong(say));
            }
            let lookup = match &source.lookup {
                Some(l) => {
                    let other = self.open(&l.file)?;
                    let key = place(&other, &l.file, &l.column)?;
                    let give = place(&other, &l.file, &l.give)?;
                    let pair = |(_, r): &(usize, csv::StringRecord)| {
                        Some((r.get(key)?.to_owned(), r.get(give)?.to_owned()))
                    };
                    Some(other.rows.iter().filter_map(pair).collect())
                }
                None => None,
            };
            ready.push(Ready {
                source,
                at: source.column.as_deref().map(column).transpose()?,
                lookup,
                decimals: usize::from(name == "level"),
            });
        }
        let names: Vec<&String> = columns().map(|(name, _)| name).collect();
        let mut rows = Vec::new();
        for (line, record) in &records.rows {
            let taken = |(at, values): &(usize, &BTreeSet<String>)| {
                record.get(*at).is_some_and(|v| values.contains(v))
            };
            if only.as_ref().is_some_and(|only| !taken(only)) {
                continue;
            }
            let values: Result<Vec<String>, String> = (ready.iter().zip(&names))
                .map(|(r, name)| r.of(record).map_err(|say| format!("{name}, {say}")))
                .collect();
            match values {
                Ok(values) => rows.push((*line, values)),
                Err(say) => refused.push(Problem::new(&section.file, say).at(*line)),
            }
        }
        Ok(Rows {
            file: section.file.clone(),
            columns: names.into_iter().cloned().collect(),
            rows,
        })
    }
}

fn place(records: &Records, file: &str, name: &str) -> Result<usize, Problem> {
    let at = records.columns.iter().position(|c| c == name);
    at.ok_or_else(|| {
        let all = records.columns.join(", ");
        let say = format!("{file} n'a pas de colonne « {name} » (colonnes : {all})");
        Problem::new(ADAPTER, say)
    })
}

impl Ready<'_> {
    fn of(&self, record: &csv::StringRecord) -> Result<String, String> {
        let s = self.source;
        if let Some(value) = &s.value {
            return Ok(value.clone());
        }
        let raw = self.at.and_then(|at| record.get(at)).unwrap_or_default();
        let mut value = raw;
        if let Some(found) = &self.lookup {
            value = found.get(raw).map_or("", String::as_str);
        }
        match s.part {
            Some(Part::First) => value = value.split_whitespace().next().unwrap_or_default(),
            Some(Part::Rest) => {
                value = value
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, rest)| rest.trim());
            }
            None => {}
        }
        if !s.values.is_empty() {
            let found = s.values.get(value).or(s.other.as_ref());
            value = found.ok_or_else(|| format!("« {value} » n'a pas de correspondance"))?;
        }
        if value.is_empty() {
            return Ok(String::new());
        }
        if let Some(pattern) = &s.date {
            let day = day(value, pattern);
            return day.ok_or_else(|| format!("« {value} » n'est pas une date {pattern}"));
        }
        if let (Some([low, high]), Some([from, to])) = (s.from, s.to) {
            let number: f64 = (value.replace(',', ".").parse())
                .map_err(|_| format!("« {value} » n'est pas un nombre"))?;
            let share = ((number - low) / (high - low)).clamp(0.0, 1.0);
            return Ok(format!("{:.*}", self.decimals, from + share * (to - from)));
        }
        Ok(value.to_owned())
    }
}

/// Where the year, the month and the day are in a pattern such as DD/MM/YYYY.
fn parts(pattern: &str) -> Option<[usize; 3]> {
    let find = |part: &str| (pattern.matches(part).count() == 1).then(|| pattern.find(part))?;
    Some([find("YYYY")?, find("MM")?, find("DD")?])
}

/// The date in our form, when it is one.
fn day(text: &str, pattern: &str) -> Option<String> {
    let [y, m, d] = parts(pattern)?;
    if text.len() != pattern.len() || !text.is_ascii() {
        return None;
    }
    let digits = |at: usize, len: usize| &text[at..at + len];
    let iso = format!("{}-{}-{}", digits(y, 4), digits(m, 2), digits(d, 2));
    table::date(&iso).map(|_| iso)
}
