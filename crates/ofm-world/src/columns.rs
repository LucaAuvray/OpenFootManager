//! Tables saved column by column: values of the same kind, side by side, compress far better than
//! rows do.

use ofm_core::Date;
use ofm_rules::{Attr, Position};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::economy::Account;
use crate::ids::{ClubId, EditionId, NameId, PersonId, StadiumId, TeamId};
use crate::matches::{Change, PlayerSeason};
use crate::model::{Contract, Fixture, Person};

/// A row saved field by field: a field of every row, then the next field.
pub(crate) trait Columnar: Sized {
    fn write(rows: &[Self], out: Vec<u8>) -> Vec<u8>;
    /// Reads `count` rows.
    fn read(count: usize, bytes: &[u8]) -> postcard::Result<Vec<Self>>;
}

/// How a field of every row is written, and read back.
trait Coding<T> {
    fn write(column: impl Iterator<Item = T>, out: Vec<u8>) -> Vec<u8>;
    /// Takes `count` values off `bytes`.
    fn read(count: usize, bytes: &mut &[u8]) -> postcard::Result<Vec<T>>;
}

/// One after the other, as they are.
struct Plain;

impl<T: Serialize + DeserializeOwned> Coding<T> for Plain {
    fn write(column: impl Iterator<Item = T>, out: Vec<u8>) -> Vec<u8> {
        column.fold(out, |out, value| {
            postcard::to_extend(&value, out).expect("serializing to memory cannot fail")
        })
    }

    fn read(count: usize, bytes: &mut &[u8]) -> postcard::Result<Vec<T>> {
        let mut column = Vec::with_capacity(count);
        for _ in 0..count {
            let (value, rest) = postcard::take_from_bytes(bytes)?;
            *bytes = rest;
            column.push(value);
        }
        Ok(column)
    }
}

/// A field that is one number of `BYTES` bytes.
trait Number: Copy {
    const BYTES: usize;
    fn bits(self) -> u32;
    fn from_bits(bits: u32) -> Self;
}

macro_rules! numbers {
    ($($id:ident)+) => {$(
        impl Number for $id {
            const BYTES: usize = 4;

            fn bits(self) -> u32 {
                self.0
            }

            fn from_bits(bits: u32) -> $id {
                $id(bits)
            }
        }
    )+};
}

numbers! { ClubId EditionId NameId PersonId TeamId }

impl Number for Date {
    const BYTES: usize = 4;

    fn bits(self) -> u32 {
        self.days() as u32
    }

    fn from_bits(bits: u32) -> Date {
        Date::from_days(bits as i32)
    }
}

impl Number for u16 {
    const BYTES: usize = 2;

    fn bits(self) -> u32 {
        self.into()
    }

    fn from_bits(bits: u32) -> u16 {
        bits as u16
    }
}

impl Number for u32 {
    const BYTES: usize = 4;

    fn bits(self) -> u32 {
        self
    }

    fn from_bits(bits: u32) -> u32 {
        bits
    }
}

/// The step from the row above: rows written side by side point to neighbours.
struct Step;

impl<T: Number> Coding<T> for Step {
    fn write(column: impl Iterator<Item = T>, out: Vec<u8>) -> Vec<u8> {
        let mut above = 0;
        let steps = column.map(|value| step(std::mem::replace(&mut above, value.bits()), above));
        Plain::write(steps, out)
    }

    fn read(count: usize, bytes: &mut &[u8]) -> postcard::Result<Vec<T>> {
        let mut above = 0;
        let steps: Vec<u32> = Plain::read(count, bytes)?;
        let value = |step| {
            above = after(above, step);
            T::from_bits(above)
        };
        Ok(steps.into_iter().map(value).collect())
    }
}

/// From one number to another; the sign goes in the lowest bit: a small step takes a byte either
/// way.
fn step(from: u32, to: u32) -> u32 {
    let step = to.wrapping_sub(from) as i32;
    ((step << 1) ^ (step >> 31)) as u32
}

/// The number a `step` leads to.
fn after(from: u32, step: u32) -> u32 {
    from.wrapping_add((step >> 1) ^ (step & 1).wrapping_neg())
}

/// The lowest byte of every number, then the next one: when numbers are spread over a range, the
/// high bytes are nearly always the same and take no room.
struct Bytes;

impl<T: Number> Coding<T> for Bytes {
    fn write(column: impl Iterator<Item = T>, mut out: Vec<u8>) -> Vec<u8> {
        let column: Vec<u32> = column.map(T::bits).collect();
        for byte in 0..T::BYTES {
            out.extend(column.iter().map(|bits| (bits >> (8 * byte)) as u8));
        }
        out
    }

    fn read(count: usize, bytes: &mut &[u8]) -> postcard::Result<Vec<T>> {
        let size = count.checked_mul(T::BYTES);
        let (column, rest) = size
            .and_then(|size| bytes.split_at_checked(size))
            .ok_or(postcard::Error::DeserializeUnexpectedEnd)?;
        *bytes = rest;
        let byte = |i, byte| u32::from(column[byte * count + i]) << (8 * byte);
        let bits = |i| (0..T::BYTES).map(|b| byte(i, b)).sum();
        Ok((0..count).map(|i| T::from_bits(bits(i))).collect())
    }
}

/// Fields that follow from others of their row, replaced by what is not known from those.
trait Related: Clone {
    fn pack(&self) -> Self {
        self.clone()
    }

    fn unpack(self) -> Self {
        self
    }
}

impl Related for Contract {}
impl Related for Change {}
impl Related for Account {}

const OUTFIELD: usize = Attr::COUNT - Attr::GOALKEEPING.len();

/// What separates a height from a weight, more or less.
const BUILD: u8 = 105;

/// Plain mean of the attributes a goalkeeper needs, or of those the others do, in tenths: near his level, and known
/// without the rules.
fn rough_level(p: &Person) -> i32 {
    let (outfield, keeping) = p.attrs.split_at(OUTFIELD);
    let used = if p.best_position() == Position::Goalkeeper {
        keeping
    } else {
        outfield
    };
    used.iter().map(|&a| i32::from(a)).sum::<i32>() * 10 / used.len() as i32
}

impl Related for Person {
    /// Each outfield attribute becomes its distance from the mean of those before it: the
    /// attributes of a player are close to his level, whatever this level is. The goalkeeping ones
    /// are apart.
    fn pack(&self) -> Person {
        let mut attrs = self.attrs;
        let mut sum = u32::from(attrs[0]);
        for (i, a) in attrs.iter_mut().enumerate().take(OUTFIELD).skip(1) {
            let value = std::mem::replace(a, a.wrapping_sub((sum / i as u32) as u8));
            sum += u32::from(value);
        }
        Person {
            attrs,
            reputation: (self.reputation).wrapping_sub((rough_level(self) * 40) as u16),
            potential: (self.potential).wrapping_sub((rough_level(self) / 10) as u8),
            weight_kg: self
                .weight_kg
                .wrapping_sub(self.height_cm.wrapping_sub(BUILD)),
            ..self.clone()
        }
    }

    fn unpack(mut self) -> Person {
        let mut sum = u32::from(self.attrs[0]);
        for (i, a) in self.attrs.iter_mut().enumerate().take(OUTFIELD).skip(1) {
            *a = a.wrapping_add((sum / i as u32) as u8);
            sum += u32::from(*a);
        }
        let level = rough_level(&self);
        self.reputation = self.reputation.wrapping_add((level * 40) as u16);
        self.potential = self.potential.wrapping_add((level / 10) as u8);
        self.weight_kg = (self.weight_kg).wrapping_add(self.height_cm.wrapping_sub(BUILD));
        self
    }
}

/// Mean rating a `PlayerSeason` is measured from, in hundredths.
const RATING: u32 = 650;

/// Minutes of a player who started `starts` of his matches, more or less.
fn usual_minutes(matches: u16, starts: u16) -> u16 {
    let came_on = matches.wrapping_sub(starts);
    starts
        .wrapping_mul(90)
        .wrapping_add(came_on.wrapping_mul(20))
}

impl Related for PlayerSeason {
    fn pack(&self) -> PlayerSeason {
        let mean = self.ratings / u32::from(self.matches.max(1));
        // seasons that are over have a whole mean, the others their sum
        let whole = mean * u32::from(self.matches) == self.ratings;
        let more = (self.minutes).wrapping_sub(usual_minutes(self.matches, self.starts)) as i16;
        PlayerSeason {
            starts: self.matches.wrapping_sub(self.starts),
            minutes: ((more << 1) ^ (more >> 15)) as u16, // the sign in the lowest bit
            ratings: if whole {
                step(RATING, mean) << 1
            } else {
                self.ratings << 1 | 1
            },
            ..self.clone()
        }
    }

    fn unpack(self) -> PlayerSeason {
        let starts = self.matches.wrapping_sub(self.starts);
        let more = (self.minutes >> 1) ^ (self.minutes & 1).wrapping_neg();
        PlayerSeason {
            starts,
            minutes: usual_minutes(self.matches, starts).wrapping_add(more),
            ratings: match self.ratings {
                sum if sum & 1 == 1 => sum >> 1,
                mean => after(RATING, mean >> 1).wrapping_mul(self.matches.into()),
            },
            ..self
        }
    }
}

impl Related for Fixture {
    fn pack(&self) -> Fixture {
        Fixture {
            away: TeamId(step(self.home.0, self.away.0)),
            venue: StadiumId(step(own_ground(self.home), self.venue.0)),
            ..self.clone()
        }
    }

    fn unpack(self) -> Fixture {
        Fixture {
            away: TeamId(after(self.home.0, self.away.0)),
            venue: StadiumId(after(own_ground(self.home), self.venue.0)),
            ..self
        }
    }
}

/// The stadium a team most likely plays in: worlds are generated with one for each club, and two
/// teams a club.
fn own_ground(team: TeamId) -> u32 {
    team.0 / 2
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
                let rows: Vec<Self> = rows.iter().map(Related::pack).collect();
                $(let out = <coding!($($coding)?)>::write(
                    rows.iter().map(|row| row.$field.clone()),
                    out,
                );)+
                out
            }

            fn read(count: usize, mut bytes: &[u8]) -> postcard::Result<Vec<Self>> {
                $(let mut $field =
                    <coding!($($coding)?)>::read(count, &mut bytes)?.into_iter();)+
                Ok((0..count)
                    .map_while(|_| Some($row { $($field: $field.next()?),+ }.unpack()))
                    .collect())
            }
        }
    )+};
}

columnar! {
    Person {
        first_name as Bytes, last_name as Bytes, birth as Bytes, nation, role, reputation as Bytes,
        skill, foot, height_cm, weight_kg, attrs, positions, potential, energy, played_on, load,
        fit_from, ailment, mood, trust,
    }
    Contract { person as Step, team, start, end, weekly_wage, kind, fee }
    Fixture { edition, round, leg, date, home as Bytes, away as Bytes, venue, score, moved_from }
    Account {
        club as Step, season, opening, expected, commercial, broadcasting, running, wage_budget,
        transfer_budget, lines,
    }
    Change { on as Step, person as Step, attr, by }
    PlayerSeason {
        person as Step, team as Step, edition as Step, matches, starts, minutes as Bytes, goals,
        assists, yellows, reds, ratings as Bytes, detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::sample_player;

    #[test]
    fn fields_that_follow_from_others_come_back_unchanged() {
        let season = |matches: u16, starts, minutes, ratings| PlayerSeason {
            person: PersonId(5),
            team: TeamId(8),
            edition: EditionId(3),
            matches,
            starts,
            minutes,
            goals: 2,
            assists: 1,
            yellows: 0,
            reds: 0,
            ratings,
            detail: None,
        };
        let rows = vec![
            season(30, 28, 2_500, 30 * 712),
            season(30, 0, 200, 30 * 712 + 1),
            season(1, 1, 90, 0),
            season(0, 0, 0, 0),
            season(0, 3, 7, 55),
            season(u16::MAX, u16::MAX, u16::MAX, 65_535_000),
        ];
        let bytes = PlayerSeason::write(&rows, Vec::new());
        assert_eq!(PlayerSeason::read(rows.len(), &bytes).unwrap(), rows);
        // a season over: the mean only
        assert_eq!(rows[0].pack().ratings, 62 << 2);
        // twenty minutes each time he came on
        let usual = season(30, 28, 28 * 90 + 2 * 20, 0);
        assert_eq!(usual.pack().minutes, 0);
        assert_eq!(rows[0].pack().minutes, 2 * 60 - 1, "une heure de moins");

        let game = |home, away, venue| Fixture {
            edition: EditionId(1),
            round: 1,
            leg: 1,
            date: Date::from_days(20_000),
            home: TeamId(home),
            away: TeamId(away),
            venue: StadiumId(venue),
            score: None,
            moved_from: None,
        };
        let rows = vec![game(8, 2, 4), game(2, 8, 900), game(u32::MAX, 0, 0)];
        let bytes = Fixture::write(&rows, Vec::new());
        assert_eq!(Fixture::read(rows.len(), &bytes).unwrap(), rows);
        assert_eq!(rows[0].pack().venue, StadiumId(0));
    }

    #[test]
    fn extreme_values_come_back_unchanged() {
        let mut people = vec![sample_player(); 4];
        people[0].attrs = [20; Attr::COUNT];
        people[1].attrs = [0; Attr::COUNT];
        people[2].attrs = std::array::from_fn(|i| if i % 2 == 0 { 1 } else { 20 });
        people[3].attrs = [u8::MAX; Attr::COUNT];
        people[1].reputation = 0;
        people[2].reputation = u16::MAX;
        (people[1].potential, people[2].potential) = (0, u8::MAX);
        (people[1].height_cm, people[1].weight_kg) = (0, 0);
        (people[2].height_cm, people[2].weight_kg) = (u8::MAX, 1);
        let bytes = Person::write(&people, Vec::new());
        assert_eq!(Person::read(4, &bytes).unwrap(), people);

        // nothing to write for a player worth what he is known for, at the top of his game
        people[0].reputation = 200 * 40;
        people[0].potential = 20;
        let packed = people[0].pack();
        assert_eq!((packed.reputation, packed.potential), (0, 0));

        let ids = [7, u32::MAX, 0, 1 << 31, 3].map(PersonId);
        fn coded<C: Coding<PersonId>>(ids: &[PersonId]) -> Vec<PersonId> {
            let bytes = C::write(ids.iter().copied(), Vec::new());
            assert!(C::read(ids.len() + 1, &mut &bytes[..]).is_err());
            C::read(ids.len(), &mut &bytes[..]).unwrap()
        }
        assert_eq!(coded::<Step>(&ids), ids);
        assert_eq!(coded::<Bytes>(&ids), ids);
        assert_eq!(coded::<Plain>(&ids), ids);
        assert_eq!((step(9, 8), step(8, 9)), (1, 2));
    }
}
