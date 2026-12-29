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
    /// The goalkeeper first.
    pub slots: Vec<Slot>,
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
        for (i, formation) in self.formations.iter().enumerate() {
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
