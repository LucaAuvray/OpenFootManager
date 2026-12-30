//! Rows of a CSV file, read value by value: each wrong one is told with its place.

use std::fmt::Display;
use std::ops::RangeInclusive;

use ofm_core::Date;
use serde::Serialize;
use serde::de::value::{Error as Unknown, StrDeserializer};
use serde::de::{DeserializeOwned, IntoDeserializer};

use crate::Problem;

/// The separator is the one of the header; a tab, a comma or, in some countries, a semicolon.
fn separator(text: &str) -> u8 {
    let header = text.lines().next().unwrap_or_default();
    let count = |c: &u8| header.bytes().filter(|b| b == c).count();
    *b"\t;,"
        .iter()
        .max_by_key(|c| count(c))
        .expect("there are three")
}

pub(crate) struct Records {
    pub columns: Vec<String>,
    /// Each with its line.
    pub rows: Vec<(usize, csv::StringRecord)>,
}

/// Fails with the line, when it is known, and the reason.
pub(crate) fn records(
    text: &str,
    delimiter: Option<u8>,
) -> Result<Records, (Option<usize>, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // the reader counts a line too few after any other end of line
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter.unwrap_or_else(|| separator(&text)))
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(text.as_bytes());
    let fail = |e: csv::Error| (e.position().map(|p| p.line() as usize), e.to_string());
    let columns = reader.headers().map_err(fail)?;
    let columns = columns.iter().map(str::to_owned).collect();
    let mut rows = Vec::new();
    for record in reader.into_records() {
        let record = record.map_err(fail)?;
        let line = record.position().map_or(0, |p| p.line() as usize);
        rows.push((line, record));
    }
    Ok(Records { columns, rows })
}

/// Reads each row of a file with `each`, when its columns are known and the needed ones are there.
pub(crate) fn read<T>(
    file: &str,
    text: &str,
    known: &[&str],
    needed: &[&str],
    problems: &mut Vec<Problem>,
    mut each: impl FnMut(&mut Row) -> T,
) -> Vec<T> {
    let Records { columns, rows } = match records(text, None) {
        Ok(found) => found,
        Err((line, say)) => {
            let problem = Problem::new(file, say);
            problems.push(match line {
                Some(line) => problem.at(line),
                None => problem,
            });
            return Vec::new();
        }
    };
    let header = |say: String| Problem::new(file, say).at(1);
    for (i, c) in columns.iter().enumerate() {
        if !known.contains(&c.as_str()) {
            let say = format!("colonne inconnue « {c} » (connues : {})", known.join(", "));
            problems.push(header(say));
        } else if columns[..i].contains(c) {
            problems.push(header(format!("colonne « {c} » en double")));
        }
    }
    let missing: Vec<&str> = (needed.iter().copied())
        .filter(|n| columns.iter().all(|c| c != n))
        .collect();
    if !missing.is_empty() {
        problems.push(header(format!(
            "colonne manquante : {}",
            missing.join(", ")
        )));
        return Vec::new();
    }
    let read = |(line, record): (usize, csv::StringRecord)| {
        if record.len() != columns.len() {
            let say = format!("{} valeurs pour {} colonnes", record.len(), columns.len());
            problems.push(Problem::new(file, say).at(line));
            return None;
        }
        Some(each(&mut Row {
            file,
            line,
            columns: &columns,
            record: &record,
            problems,
        }))
    };
    rows.into_iter().filter_map(read).collect()
}

pub(crate) struct Row<'a> {
    file: &'a str,
    pub line: usize,
    columns: &'a [String],
    record: &'a csv::StringRecord,
    problems: &'a mut Vec<Problem>,
}

impl<'a> Row<'a> {
    fn wrong(&mut self, column: &str, value: &str, expected: impl Display) {
        let say = format!("colonne {column}, « {value} » : il faut {expected}");
        self.problems
            .push(Problem::new(self.file, say).at(self.line));
    }

    /// `None` when the column is absent or empty.
    pub fn text(&self, column: &str) -> Option<&'a str> {
        let i = self.columns.iter().position(|c| c == column)?;
        self.record.get(i).filter(|v| !v.is_empty())
    }

    /// A value that must be there; an empty text once it is told missing.
    pub fn needed(&mut self, column: &str) -> &'a str {
        self.text(column).unwrap_or_else(|| {
            let say = format!("colonne {column} : valeur manquante");
            self.problems
                .push(Problem::new(self.file, say).at(self.line));
            ""
        })
    }

    pub fn name(&mut self, column: &str) -> Option<String> {
        let name = self.text(column)?;
        if !is_name(name) {
            self.wrong(column, name, NAME);
        }
        Some(name.to_owned())
    }

    pub fn number<T: TryFrom<i64> + Display + Copy + Into<i64>>(
        &mut self,
        column: &str,
        range: RangeInclusive<T>,
    ) -> Option<T> {
        let text = self.text(column)?;
        let within: RangeInclusive<i64> = (*range.start()).into()..=(*range.end()).into();
        let value = text.parse::<i64>().ok().filter(|v| within.contains(v));
        let value = value.and_then(|v| T::try_from(v).ok());
        if value.is_none() {
            let expected = format!("un nombre de {} à {}", range.start(), range.end());
            self.wrong(column, text, expected);
        }
        value
    }

    /// One decimal at most, in tenths: "14.5" or "14,5".
    pub fn tenths(&mut self, column: &str, range: RangeInclusive<u16>) -> Option<u16> {
        let text = self.text(column)?;
        let value = tenths(text).filter(|v| range.contains(v));
        if value.is_none() {
            let (low, high) = (range.start() / 10, range.end() / 10);
            let expected = format!("un nombre de {low} à {high}, avec une décimale au plus");
            self.wrong(column, text, expected);
        }
        value
    }

    pub fn read<T>(
        &mut self,
        column: &str,
        expected: impl Display,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        let text = self.text(column)?;
        let value = parse(text);
        if value.is_none() {
            self.wrong(column, text, expected);
        }
        value
    }
}

pub(crate) const NAME: &str = "60 lettres au plus, sur une ligne";

pub(crate) fn is_name(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= 60 && !text.chars().any(char::is_control)
}

pub(crate) fn tenths(text: &str) -> Option<u16> {
    let (whole, decimal) = text.split_once(['.', ',']).unwrap_or((text, "0"));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || decimal.len() != 1 || !digits(decimal) {
        return None;
    }
    let whole: u16 = whole.parse().ok()?;
    whole.checked_mul(10)?.checked_add(decimal.parse().ok()?)
}

/// `AAAA-MM-JJ`.
pub(crate) fn date(text: &str) -> Option<Date> {
    let mut parts = text.splitn(3, '-').map(|p| p.parse::<u16>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    Date::from_ymd(y.into(), m.try_into().ok()?, d.try_into().ok()?)
}

/// `#1a2b3c`.
pub(crate) fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok();
    Some([part(0)?, part(1)?, part(2)?])
}

/// Three capital letters.
pub(crate) fn code(text: &str) -> Option<[u8; 3]> {
    let code: [u8; 3] = text.as_bytes().try_into().ok()?;
    code.iter().all(u8::is_ascii_uppercase).then_some(code)
}

/// A value by the name it has in the rules.
pub(crate) fn named<T: DeserializeOwned>(name: &str) -> Option<T> {
    let from: StrDeserializer<Unknown> = name.into_deserializer();
    T::deserialize(from).ok()
}

pub(crate) fn name_of<T: Serialize>(value: &T) -> String {
    let name = toml::Value::try_from(value).ok();
    let name = name.as_ref().and_then(toml::Value::as_str);
    name.expect("a value without fields has a name").to_owned()
}

/// The text of a CSV file.
pub(crate) fn write(columns: &[&str], rows: impl Iterator<Item = Vec<String>>) -> String {
    let mut out = csv::Writer::from_writer(Vec::new());
    let memory = "writing to memory cannot fail";
    out.write_record(columns).expect(memory);
    for row in rows {
        out.write_record(row).expect(memory);
    }
    String::from_utf8(out.into_inner().expect(memory)).expect("made of texts")
}
