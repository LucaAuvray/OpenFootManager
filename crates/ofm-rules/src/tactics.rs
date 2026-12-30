//! Formations, roles and orders read from `data/tactics.toml`.

use crate::Position;
use crate::rules::{RulesError, ensure};
use serde::{Deserialize, Serialize};

/// Players of a team on the pitch.
pub const ELEVEN: usize = 11;

/// Largest squad of a match: eleven starters and the fifteen substitutes the laws allow.
pub const MAX_SQUAD: usize = 26;

/// What a player does beyond his place, from -2 (much less) to 2 (much more).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tendencies {
    /// Joins the attack.
    pub forward: i8,
    /// Leaves his place.
    pub freedom: i8,
    pub long_shots: i8,
    /// Sticks to the opponent of his zone.
    pub marking: i8,
}

impl Tendencies {
    pub const LIMIT: i8 = 2;

    fn all(self) -> [(&'static str, i8); 4] {
        [
            ("forward", self.forward),
            ("freedom", self.freedom),
            ("long_shots", self.long_shots),
            ("marking", self.marking),
        ]
    }
}

/// Collective orders, from -2 to 2; 0 is the ordinary way to play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Orders {
    /// How far from its goal the team defends.
    pub height: i8,
    pub pressing: i8,
    pub width: i8,
    pub tempo: i8,
    /// From short passing (-2) to long balls (2).
    pub directness: i8,
}

impl Orders {
    pub const LIMIT: i8 = 2;

    pub fn in_range(self) -> bool {
        [
            self.height,
            self.pressing,
            self.width,
            self.tempo,
            self.directness,
        ]
        .iter()
        .all(|o| (-Self::LIMIT..=Self::LIMIT).contains(o))
    }
}

/// What a coach asks for during a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Call {
    /// How his team plays from now on.
    Orders(Orders),
    /// `on` leaves the bench for the place of `off`, the next time the ball is dead: both are
    /// places on the sheet of the match. From then on the coach sees to the changes himself.
    Change { off: u8, on: u8 },
    /// Whether his assistant sees to the changes.
    Assistant(bool),
}

/// A call, and when it was made: it counts after that moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    /// Half-seconds since the kick-off, as in the trace of the match.
    pub clock: u16,
    /// 0 for the home team, 1 for the other.
    pub side: u8,
    pub call: Call,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayingRole {
    pub key: String,
    /// Shown to the player.
    pub name: String,
    #[serde(default)]
    pub tendencies: Tendencies,
}

/// A place in a formation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub position: Position,
    /// Key of a role.
    pub role: String,
    /// From the last line of defenders (0) to the most advanced player (100).
    pub depth: u8,
    /// From the left touchline (0) to the right one (100).
    pub side: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Formation {
    pub name: String,
    /// How many coaches out of the total of all formations believe in this one; the computer's never do at 0.
    #[serde(default)]
    pub popularity: u16,
    /// The goalkeeper first.
    pub slots: Vec<Slot>,
}

/// Most coaches a formation may count.
const MAX_POPULARITY: u16 = 1_000;

/// So many players per position, in the order of `Position::ALL`.
pub type Shape = [u8; Position::COUNT];

/// `keepers`, then `outfield` players shared out by the weight of each position: what is left goes to the largest
/// remainders, the first positions on a tie.
fn share_out(weights: [u32; Position::COUNT], keepers: u8, outfield: u8) -> Shape {
    let total = weights[1..].iter().sum::<u32>().max(1);
    let part = |at: usize| weights[at] * u32::from(outfield);
    let mut shape = std::array::from_fn(|at| (part(at) / total) as u8);
    shape[0] = keepers;
    let left = outfield - shape[1..].iter().sum::<u8>();
    let mut order: Vec<usize> = (1..Position::COUNT).collect();
    order.sort_by_key(|&at| std::cmp::Reverse(part(at) % total));
    for &at in order.iter().take(left.into()) {
        shape[at] += 1;
    }
    shape
}

impl Formation {
    /// Players it starts in each position.
    pub fn places(&self) -> Shape {
        let mut places = [0; Position::COUNT];
        for slot in &self.slots {
            places[slot.position as usize] += 1;
        }
        places
    }

    /// The squad a club wants to play it.
    pub fn squad(&self, keepers: u8, outfield: u8) -> Shape {
        share_out(self.places().map(u32::from), keepers, outfield)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tactics {
    pub roles: Vec<PlayingRole>,
    pub formations: Vec<Formation>,
}

impl Tactics {
    pub fn role(&self, key: &str) -> Option<&PlayingRole> {
        self.roles.iter().find(|r| r.key == key)
    }

    /// Coaches of all formations.
    pub fn popularity(&self) -> u32 {
        (self.formations.iter())
            .map(|f| u32::from(f.popularity))
            .sum()
    }

    /// The formation of the coach of rank `at`, under `popularity`.
    pub fn taste(&self, at: u32) -> usize {
        let mut before = 0;
        let found = self.formations.iter().position(|f| {
            before += u32::from(f.popularity);
            at < before
        });
        found.unwrap_or(0)
    }

    /// So many players spread as all clubs together need them.
    pub fn common_squad(&self, keepers: u8, outfield: u8) -> Shape {
        let mut weights = [0; Position::COUNT];
        for f in &self.formations {
            for (weight, places) in weights.iter_mut().zip(f.places()) {
                *weight += u32::from(f.popularity) * u32::from(places);
            }
        }
        share_out(weights, keepers, outfield)
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        for (i, role) in self.roles.iter().enumerate() {
            let at = |field: &str| format!("roles[{i}].{field}");
            ensure(
                self.roles[..i].iter().all(|r| r.key != role.key),
                &at("key"),
                format!("rôle « {} » en double", role.key),
            )?;
            for (field, value) in role.tendencies.all() {
                ensure(
                    (-Tendencies::LIMIT..=Tendencies::LIMIT).contains(&value),
                    &at(&format!("tendencies.{field}")),
                    format!("{value} : entre -2 et 2"),
                )?;
            }
        }
        // a formation is stored by a match sheet as a byte
        ensure(
            (1..=200).contains(&self.formations.len()),
            "formations",
            "il en faut de 1 à 200",
        )?;
        ensure(
            self.popularity() > 0,
            "formations",
            "popularity : au moins une au-dessus de 0",
        )?;
        for (i, formation) in self.formations.iter().enumerate() {
            ensure(
                formation.popularity <= MAX_POPULARITY,
                &format!("formations[{i}].popularity"),
                format!("au plus {MAX_POPULARITY}"),
            )?;
            let key = format!("formations[{i}].slots");
            ensure(
                formation.slots.len() == ELEVEN,
                &key,
                format!("{} postes : il en faut 11", formation.slots.len()),
            )?;
            for (j, slot) in formation.slots.iter().enumerate() {
                let key = format!("{key}[{j}]");
                ensure(
                    (slot.position == Position::Goalkeeper) == (j == 0),
                    &key,
                    "le gardien, et lui seul, vient en premier",
                )?;
                ensure(
                    slot.depth <= 100 && slot.side <= 100,
                    &key,
                    "depth et side vont de 0 à 100",
                )?;
                ensure(
                    self.role(&slot.role).is_some(),
                    &key,
                    format!("rôle « {} » inconnu", slot.role),
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A goalkeeper, then so many players in each other position.
    fn formation(popularity: u16, outfield: [usize; Position::COUNT - 1]) -> Formation {
        let slot = |position| Slot {
            position,
            role: String::new(),
            depth: 0,
            side: 0,
        };
        let places = Position::ALL[1..].iter().zip(outfield);
        let mut slots = vec![slot(Position::Goalkeeper)];
        slots.extend(places.flat_map(|(&at, n)| (0..n).map(move |_| slot(at))));
        Formation {
            name: String::new(),
            popularity,
            slots,
        }
    }

    #[test]
    fn a_squad_doubles_the_places_of_its_formation() {
        // centre-backs, full-backs, then the midfield, the wings and the attack
        let f = formation(1, [2, 2, 1, 1, 0, 1, 2, 1]);
        assert_eq!(f.places(), [1, 2, 2, 1, 1, 0, 1, 2, 1]);
        assert_eq!(f.squad(3, 20), [3, 4, 4, 2, 2, 0, 2, 4, 2]);
        // what is left goes to the lines with the most places, the first ones on a tie
        assert_eq!(f.squad(3, 22), [3, 5, 5, 2, 2, 0, 2, 4, 2]);
        let back_three = formation(1, [3, 2, 1, 2, 0, 0, 0, 2]);
        assert_eq!(back_three.squad(2, 22), [2, 7, 5, 2, 4, 0, 0, 0, 4]);
    }

    #[test]
    fn what_clubs_need_follows_the_formations_they_play() {
        let mut t = Tactics {
            roles: Vec::new(),
            formations: vec![
                formation(3, [2, 2, 0, 2, 2, 0, 0, 2]),
                formation(1, [2, 2, 1, 1, 0, 1, 2, 1]),
            ],
        };
        // forty places: 8, 8, 1, 7, 6, 1, 2, 7
        assert_eq!(t.common_squad(2, 40), [2, 8, 8, 1, 7, 6, 1, 2, 7]);
        t.formations[0].popularity = 0;
        assert_eq!(t.common_squad(2, 10), [2, 2, 2, 1, 1, 0, 1, 2, 1]);
        assert_eq!(t.taste(0), 1, "no one likes the first");
        t.formations[0].popularity = 3;
        assert_eq!([0, 2, 3].map(|at| t.taste(at)), [0, 0, 1]);
        assert_eq!(t.popularity(), 4);
    }
}
