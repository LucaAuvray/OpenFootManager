//! What a script gives back, read as the blocks of a screen. Every number and every link is checked: the window draws
//! them without asking.

use ofm_core::Date;
use ofm_view::view::{Bar, Block, Cell, Column, Screen, Table, Tone};
use ofm_world::{ClubId, EditionId, FixtureId, PersonId, World};
use rhai::{Array, Dynamic, Map};

use crate::plugins::Told;

const BLOCKS: usize = 100;
/// Rows of a table, lines of a text, bars.
const ROWS: usize = 2_000;
const COLUMNS: usize = 30;
/// Columns of blocks, side by side.
const SIDES: usize = 4;
const LETTERS: usize = 1_000;

const LINKS: [&str; 5] = ["player", "club", "game", "competition", "screen"];

type Read<T> = Result<T, String>;

/// A map with no other key than these.
pub(crate) fn fields(value: Dynamic, what: &str, known: &[&str]) -> Read<Map> {
    let kind = value.type_name();
    let Some(map) = value.try_cast::<Map>() else {
        return Err(format!("{what} : il faut #{{ … }}, pas {kind}"));
    };
    match map.keys().find(|k| !known.contains(&k.as_str())) {
        Some(key) => {
            let known = known.join(", ");
            Err(format!(
                "{what} : clé « {key} » inconnue (connues : {known})"
            ))
        }
        None => Ok(map),
    }
}

/// A text, a number or a yes or no, as a text on one line.
pub(crate) fn text_of(value: &Dynamic) -> Read<String> {
    let text = if value.is_unit() {
        String::new()
    } else if let Ok(n) = value.as_int() {
        n.to_string().replace('-', "−")
    } else if let Ok(yes) = value.as_bool() {
        if yes { "oui" } else { "non" }.into()
    } else if let Ok(text) = value.as_immutable_string_ref() {
        text.replace(char::is_control, " ")
    } else {
        let kind = value.type_name();
        return Err(format!("il faut un texte ou un nombre, pas {kind}"));
    };
    match text.char_indices().nth(LETTERS) {
        Some(_) => Err(format!("texte trop long : {LETTERS} lettres au plus")),
        None => Ok(text),
    }
}

fn number(value: Option<Dynamic>, what: &str) -> Read<i64> {
    let found = value.and_then(|v| v.as_int().ok());
    found.ok_or_else(|| format!("{what} : il faut un nombre"))
}

fn tone(name: &str) -> Read<Tone> {
    const TONES: [(&str, Tone); 6] = [
        ("plain", Tone::Plain),
        ("good", Tone::Good),
        ("fair", Tone::Fair),
        ("bad", Tone::Bad),
        ("muted", Tone::Muted),
        ("accent", Tone::Accent),
    ];
    let found = TONES.iter().find(|t| t.0 == name);
    found.map(|t| t.1).ok_or_else(|| {
        let all = TONES.map(|t| t.0).join(", ");
        format!("tone « {name} » : il faut l'un de {all}")
    })
}

fn list(value: Dynamic, what: &str, most: usize) -> Read<Array> {
    let kind = value.type_name();
    let list = value.into_array();
    let list = list.map_err(|_| format!("{what} : il faut une liste, pas {kind}"))?;
    if list.len() > most {
        return Err(format!("{what} : {} éléments, {most} au plus", list.len()));
    }
    Ok(list)
}

/// What is in the world, from a number of a script.
pub(crate) fn known(number: i64, len: usize, what: &str) -> Read<usize> {
    let at = usize::try_from(number).ok().filter(|n| *n < len);
    at.ok_or_else(|| format!("{what} {number}"))
}

pub(crate) fn person(w: &World, number: i64) -> Read<PersonId> {
    known(number, w.persons.len(), "aucun joueur").map(PersonId::from_index)
}

pub(crate) fn club(w: &World, number: i64) -> Read<ClubId> {
    known(number, w.clubs.len(), "aucun club").map(ClubId::from_index)
}

pub(crate) fn edition(w: &World, number: i64) -> Read<EditionId> {
    known(number, w.editions.len(), "aucune compétition").map(EditionId::from_index)
}

pub(crate) struct Reader<'a> {
    w: &'a World,
    pack: &'a str,
    screen: &'a str,
}

impl<'a> Reader<'a> {
    pub fn new(w: &'a World, pack: &'a str, screen: &'a str) -> Reader<'a> {
        Reader { w, pack, screen }
    }

    pub fn blocks(&self, value: Dynamic) -> Read<Vec<Block>> {
        if !value.is_array() {
            let kind = value.type_name();
            return Err(format!(
                "screen() doit rendre une liste de blocs, pas {kind}"
            ));
        }
        self.each(value, "", true)
    }

    fn each(&self, value: Dynamic, under: &str, top: bool) -> Read<Vec<Block>> {
        let all = list(value, "blocs", BLOCKS)?.into_iter().enumerate();
        let read = |(i, block)| {
            let at = format!("bloc {under}{}", i + 1);
            let made = self.block(block, &at, top);
            made.map_err(|say| {
                if say.starts_with("bloc") {
                    say
                } else {
                    format!("{at}, {say}")
                }
            })
        };
        all.map(read).collect()
    }

    fn block(&self, value: Dynamic, at: &str, top: bool) -> Read<Block> {
        const KINDS: [&str; 5] = ["heading", "lines", "table", "bars", "columns"];
        let map = fields(value, at, &KINDS[..KINDS.len() - usize::from(!top)])?;
        let mut keys = map.into_iter();
        let (Some((kind, value)), None) = (keys.next(), keys.next()) else {
            return Err(format!(
                "{at} : il faut une seule clé, l'une de {}",
                KINDS.join(", ")
            ));
        };
        match kind.as_str() {
            "heading" => text_of(&value).map(Block::Heading),
            "lines" => {
                let cells = list(value, "lines", ROWS)?.into_iter();
                cells
                    .map(|c| self.cell(c))
                    .collect::<Read<_>>()
                    .map(Block::Lines)
            }
            "table" => self.table(value, at).map(Block::Table),
            "bars" => {
                let bars = list(value, "bars", ROWS)?.into_iter();
                bars.map(bar).collect::<Read<_>>().map(Block::Bars)
            }
            _ => {
                let sides = list(value, "columns", SIDES)?.into_iter().enumerate();
                let at = at.trim_start_matches("bloc ");
                let read = |(i, side)| self.each(side, &format!("{at}.{}.", i + 1), false);
                sides.map(read).collect::<Read<_>>().map(Block::Columns)
            }
        }
    }

    fn table(&self, value: Dynamic, at: &str) -> Read<Table> {
        let mut map = fields(value, "table", &["columns", "rows", "marked"])?;
        let mut take = |key: &str, most| {
            let value = map.remove(key).unwrap_or_else(|| Array::new().into());
            list(value, key, most)
        };
        let columns = take("columns", COLUMNS)?.into_iter().map(column);
        let columns: Vec<Column> = columns.collect::<Read<_>>()?;
        if columns.is_empty() {
            return Err("table : il faut au moins une colonne".into());
        }
        let row = |(i, row): (usize, Dynamic)| {
            let what = format!("ligne {}", i + 1);
            let cells = list(row, &what, usize::MAX)?;
            if cells.len() != columns.len() {
                let (n, of) = (cells.len(), columns.len());
                let s = if n > 1 { "s" } else { "" };
                return Err(format!("{what} : {n} case{s} pour {of} colonnes"));
            }
            let cells = cells.into_iter().map(|c| self.cell(c));
            cells
                .collect::<Read<_>>()
                .map_err(|say| format!("{what}, {say}"))
        };
        let rows = take("rows", ROWS)?.into_iter().enumerate().map(row);
        let rows: Vec<Vec<Cell>> = rows.collect::<Read<_>>()?;
        let marked = take("marked", ROWS)?.into_iter().map(|m| {
            let at = number(Some(m), "marked")?;
            known(at, rows.len(), "marked : pas de ligne")
        });
        Ok(Table {
            // its own among the screens and the blocks: the order he sorted it by is kept
            name: format!("{}/{}/{at}", self.pack, self.screen).into(),
            marked: marked.collect::<Read<_>>()?,
            columns,
            rows,
        })
    }

    fn cell(&self, value: Dynamic) -> Read<Cell> {
        if !value.is_map() {
            let key = value.as_int().ok();
            return Ok(Cell {
                key,
                ..Cell::new(text_of(&value)?)
            });
        }
        let known = [&["text", "key", "tone", "hint", "arg"][..], &LINKS].concat();
        let mut map = fields(value, "case", &known)?;
        let text = map.remove("text").unwrap_or_default();
        let key = match map.remove("key").filter(|k| !k.is_unit()) {
            Some(key) => Some(number(Some(key), "key")?),
            None => text.as_int().ok(),
        };
        Ok(Cell {
            text: text_of(&text)?,
            key,
            tone: self.tone(&mut map)?,
            hint: map
                .remove("hint")
                .map_or(Ok(String::new()), |h| text_of(&h))?,
            open: self.link(&mut map)?,
        })
    }

    fn tone(&self, map: &mut Map) -> Read<Tone> {
        match map.remove("tone") {
            Some(name) => tone(&text_of(&name)?),
            None => Ok(Tone::Plain),
        }
    }

    /// Where a cell leads; an absent club or player leads nowhere.
    fn link(&self, map: &mut Map) -> Read<Option<Screen>> {
        let arg = map
            .remove("arg")
            .map_or(Ok(String::new()), |a| text_of(&a))?;
        let mut found = None;
        for key in LINKS {
            let Some(to) = map.remove(key).filter(|to| !to.is_unit()) else {
                continue;
            };
            if found.is_some() {
                return Err("une case ne mène qu'à un endroit".into());
            }
            let w = self.w;
            let id = || number(Some(to.clone()), key);
            found = Some(match key {
                "player" => Screen::Player(person(w, id()?)?),
                "club" => Screen::Club(club(w, id()?)?),
                "game" => {
                    let at = known(id()?, w.fixtures.len(), "aucun match")?;
                    Screen::Match(FixtureId::from_index(at))
                }
                "competition" => Screen::Edition(edition(w, id()?)?),
                _ => Screen::Plugin {
                    pack: self.pack.to_owned(),
                    id: text_of(&to)?,
                    arg: arg.clone(),
                },
            });
        }
        Ok(found)
    }

    /// A comment: nothing, a text, or a text with what goes with it.
    pub fn told(&self, value: Dynamic, on: Date) -> Read<Option<Told>> {
        if value.is_unit() {
            return Ok(None);
        }
        let mut told = Told {
            on,
            text: String::new(),
            tone: Tone::Plain,
            open: None,
            stop: false,
        };
        if value.is_map() {
            let known = [&["text", "tone", "stop", "arg"][..], &LINKS].concat();
            let mut map = fields(value, "on_event()", &known)?;
            told.text = text_of(&map.remove("text").unwrap_or_default())?;
            told.tone = self.tone(&mut map)?;
            told.stop = (map.remove("stop")).is_some_and(|s| s.as_bool().unwrap_or(false));
            told.open = self.link(&mut map)?;
        } else {
            told.text = text_of(&value)?;
        }
        Ok(Some(told).filter(|t| !t.text.is_empty()))
    }
}

fn column(value: Dynamic) -> Read<Column> {
    if !value.is_map() {
        return text_of(&value).map(Column::text);
    }
    let mut map = fields(value, "colonne", &["title", "number", "hint"])?;
    let mut text = |key: &str| map.remove(key).map_or(Ok(String::new()), |t| text_of(&t));
    let column = Column::text(text("title")?).hint(text("hint")?);
    let number = (map.remove("number")).is_some_and(|n| n.as_bool().unwrap_or(false));
    Ok(Column { number, ..column })
}

fn bar(value: Dynamic) -> Read<Bar> {
    let mut map = fields(
        value,
        "barre",
        &["label", "value", "max", "text", "tone", "hint"],
    )?;
    let max = number(map.remove("max"), "max")?;
    let max = i32::try_from(max).ok().filter(|m| *m > 0);
    let max = max.ok_or("max : il faut un nombre d'au moins 1")?;
    let value = number(map.remove("value"), "value")?.clamp(0, max.into()) as i32;
    let mut text = |key: &str| map.remove(key).map(|t| text_of(&t)).transpose();
    Ok(Bar {
        label: text("label")?.unwrap_or_default(),
        text: text("text")?.unwrap_or_else(|| value.to_string()),
        tone: text("tone")?.map_or(Ok(Tone::Plain), |t| tone(&t))?,
        hint: text("hint")?.unwrap_or_default(),
        value,
        sure: value,
        max,
    })
}
