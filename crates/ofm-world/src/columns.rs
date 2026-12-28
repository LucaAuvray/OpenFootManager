//! Tables saved column by column: values of the same kind, side by side, compress far better than
//! rows do.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::matches::PlayerSeason;
use crate::model::{Contract, Fixture, Person};

/// A row saved field by field: a field of every row, then the next field.
pub(crate) trait Columnar: Sized {
    fn write(rows: &[Self], out: Vec<u8>) -> Vec<u8>;
    /// Reads `count` rows.
    fn read(count: usize, bytes: &[u8]) -> postcard::Result<Vec<Self>>;
}

fn write_column<'a, R, T: Serialize + 'a>(
    rows: &'a [R],
    out: Vec<u8>,
    field: impl Fn(&'a R) -> &'a T,
) -> Vec<u8> {
    rows.iter().fold(out, |out, row| {
        postcard::to_extend(field(row), out).expect("serializing to memory cannot fail")
    })
}

fn read_column<T: DeserializeOwned>(count: usize, bytes: &mut &[u8]) -> postcard::Result<Vec<T>> {
    (0..count)
        .map(|_| {
            let (value, rest) = postcard::take_from_bytes(bytes)?;
            *bytes = rest;
            Ok(value)
        })
        .collect()
}

/// Fields in the order they are saved; one left out does not compile.
macro_rules! columnar {
    ($($row:ident { $($field:ident),+ $(,)? })+) => {$(
        impl Columnar for $row {
            fn write(rows: &[Self], out: Vec<u8>) -> Vec<u8> {
                $(let out = write_column(rows, out, |row| &row.$field);)+
                out
            }

            fn read(count: usize, mut bytes: &[u8]) -> postcard::Result<Vec<Self>> {
                $(let mut $field = read_column(count, &mut bytes)?.into_iter();)+
                Ok((0..count)
                    .map_while(|_| Some($row { $($field: $field.next()?),+ }))
                    .collect())
            }
        }
    )+};
}

columnar! {
    Person {
        first_name, last_name, birth, nation, role, reputation, foot, height_cm, weight_kg, attrs,
        positions, potential, energy, played_on, fit_from,
    }
    Contract { person, team, start, end, weekly_wage }
    Fixture { edition, round, leg, date, home, away, venue, score, moved_from }
    PlayerSeason {
        person, team, edition, matches, starts, minutes, goals, assists, yellows, reds, ratings,
        detail,
    }
}
