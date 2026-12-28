//! Tables saved column by column: values of the same kind, side by side, compress far better than
//! rows do.

use ofm_rules::Attr;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::economy::Account;
use crate::ids::{ClubId, PersonId, TeamId};
use crate::matches::PlayerSeason;
use crate::model::{Contract, Fixture, Person};

/// A row saved field by field: a field of every row, then the next field.
pub(crate) trait Columnar: Sized {
    fn write(rows: &[Self], out: Vec<u8>) -> Vec<u8>;
    /// Reads `count` rows.
    fn read(count: usize, bytes: &[u8]) -> postcard::Result<Vec<Self>>;
}

/// How a field is written, knowing the same field of the row above, and read back.
trait Coding<T> {
    fn pack(above: &T, value: &T) -> T;
    fn unpack(above: &T, packed: T) -> T;
}

/// As it is.
struct Plain;

impl<T: Clone> Coding<T> for Plain {
    fn pack(_: &T, value: &T) -> T {
        value.clone()
    }

    fn unpack(_: &T, packed: T) -> T {
        packed
    }
}

/// The step from the row above: rows written side by side point to neighbours.
struct Step;

macro_rules! step_of_ids {
    ($($id:ident)+) => {$(
        impl Coding<$id> for Step {
            fn pack(above: &$id, value: &$id) -> $id {
                let step = value.0.wrapping_sub(above.0) as i32;
                // the sign goes in the lowest bit: a small step takes a byte either way
                $id(((step << 1) ^ (step >> 31)) as u32)
            }

            fn unpack(above: &$id, packed: $id) -> $id {
                let step = (packed.0 >> 1) ^ (packed.0 & 1).wrapping_neg();
                $id(above.0.wrapping_add(step))
            }
        }
    )+};
}

step_of_ids! { ClubId PersonId TeamId }

/// Each outfield attribute as its distance from the mean of those before it: the attributes of a
/// player are close to his level, whatever this level is. The goalkeeping ones are apart.
struct AroundLevel;

const OUTFIELD: usize = Attr::COUNT - Attr::GOALKEEPING.len();

impl Coding<[u8; Attr::COUNT]> for AroundLevel {
    fn pack(_: &[u8; Attr::COUNT], value: &[u8; Attr::COUNT]) -> [u8; Attr::COUNT] {
        let mut packed = *value;
        let mut sum = u32::from(value[0]);
        for i in 1..OUTFIELD {
            packed[i] = value[i].wrapping_sub((sum / i as u32) as u8);
            sum += u32::from(value[i]);
        }
        packed
    }

    fn unpack(_: &[u8; Attr::COUNT], packed: [u8; Attr::COUNT]) -> [u8; Attr::COUNT] {
        let mut value = packed;
        let mut sum = u32::from(value[0]);
        for (i, v) in value.iter_mut().enumerate().take(OUTFIELD).skip(1) {
            *v = v.wrapping_add((sum / i as u32) as u8);
            sum += u32::from(*v);
        }
        value
    }
}

fn write_column<'a, R, T: Serialize + 'a, C: Coding<T>>(
    rows: &'a [R],
    mut out: Vec<u8>,
    field: impl Fn(&'a R) -> &'a T,
) -> Vec<u8> {
    let mut above = None;
    for row in rows {
        let value = field(row);
        let packed = C::pack(above.unwrap_or(value), value);
        // the first row has no row above: it is written as it is
        let written = if above.is_some() { &packed } else { value };
        out = postcard::to_extend(written, out).expect("serializing to memory cannot fail");
        above = Some(value);
    }
    out
}

fn read_column<T: DeserializeOwned, C: Coding<T>>(
    count: usize,
    bytes: &mut &[u8],
) -> postcard::Result<Vec<T>> {
    let mut column: Vec<T> = Vec::with_capacity(count);
    for _ in 0..count {
        let (value, rest) = postcard::take_from_bytes(bytes)?;
        *bytes = rest;
        column.push(match column.last() {
            Some(above) => C::unpack(above, value),
            None => value,
        });
    }
    Ok(column)
}

macro_rules! coding {
    () => {
        Plain
    };
    ($coding:ident) => {
        $coding
    };
}

/// Fields in the order they are saved, with their coding when it is not `Plain`; one left out does
/// not compile.
macro_rules! columnar {
    ($($row:ident { $($field:ident $(as $coding:ident)?),+ $(,)? })+) => {$(
        impl Columnar for $row {
            fn write(rows: &[Self], out: Vec<u8>) -> Vec<u8> {
                $(let out = write_column::<_, _, coding!($($coding)?)>(rows, out, |row| &row.$field);)+
                out
            }

            fn read(count: usize, mut bytes: &[u8]) -> postcard::Result<Vec<Self>> {
                $(let mut $field =
                    read_column::<_, coding!($($coding)?)>(count, &mut bytes)?.into_iter();)+
                Ok((0..count)
                    .map_while(|_| Some($row { $($field: $field.next()?),+ }))
                    .collect())
            }
        }
    )+};
}

columnar! {
    Person {
        first_name, last_name, birth, nation, role, reputation, foot, height_cm, weight_kg,
        attrs as AroundLevel, positions, potential, energy, played_on, fit_from,
    }
    Contract { person as Step, team, start, end, weekly_wage, kind, fee }
    Fixture { edition, round, leg, date, home, away, venue, score, moved_from }
    Account {
        club as Step, season, opening, expected, commercial, broadcasting, running, wage_budget,
        transfer_budget, lines,
    }
    PlayerSeason {
        person as Step, team as Step, edition, matches, starts, minutes, goals, assists, yellows,
        reds, ratings, detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::sample_player;

    #[test]
    fn extreme_values_come_back_unchanged() {
        let mut people = vec![sample_player(); 4];
        people[0].attrs = [20; Attr::COUNT];
        people[1].attrs = [0; Attr::COUNT];
        people[2].attrs = std::array::from_fn(|i| if i % 2 == 0 { 1 } else { 20 });
        people[3].attrs = [u8::MAX; Attr::COUNT];
        let bytes = Person::write(&people, Vec::new());
        assert_eq!(Person::read(4, &bytes).unwrap(), people);

        let ids = [7, u32::MAX, 0, 1 << 31, 3];
        for (above, value) in ids.iter().zip(&ids[1..]) {
            let (above, value) = (PersonId(*above), PersonId(*value));
            assert_eq!(Step::unpack(&above, Step::pack(&above, &value)), value);
        }
        assert_eq!(Step::pack(&TeamId(9), &TeamId(8)), TeamId(1));
    }
}
