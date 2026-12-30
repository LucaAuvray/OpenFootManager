//! What a community content brings to a new world. The generator invents whatever is left out.

use ofm_core::Date;
use ofm_rules::{Attr, Position};
use serde::{Deserialize, Serialize};

use crate::model::{Foot, TeamKind};

/// A content a world was made with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackRef {
    pub id: String,
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub packs: Vec<PackRef>,
    /// The first nations of the world: invented ones come after.
    pub nations: Vec<NationContent>,
    /// How many profiles and calendars, at the end of the rules, are kept from invented nations.
    pub own_profiles: usize,
    pub own_calendars: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NationContent {
    pub code: [u8; 3],
    pub name: String,
    pub profile: u16,
    pub calendar: u16,
    /// 1 for the strongest nation of the world.
    pub strength: Option<u8>,
    /// Those its people take; invented when empty.
    pub first_names: Vec<String>,
    pub last_names: Vec<String>,
    pub cup: Option<String>,
    pub supercup: Option<String>,
    /// The top one first.
    pub divisions: Vec<DivisionContent>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DivisionContent {
    pub name: String,
    /// Its size, at least the clubs given.
    pub clubs: u32,
    pub given: Vec<ClubContent>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClubContent {
    pub name: String,
    pub city: Option<String>,
    pub population: Option<u32>,
    pub stadium: Option<String>,
    pub capacity: Option<u32>,
    pub reputation: Option<u16>,
    pub colors: [Option<[u8; 3]>; 2],
    pub players: Vec<PlayerContent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerContent {
    pub first_name: String,
    pub last_name: String,
    pub birth: Date,
    /// The code of a nation; his club's when `None`.
    pub nationality: Option<[u8; 3]>,
    pub team: TeamKind,
    pub position: Position,
    /// How well he knows the other positions, 0 when he does not.
    pub also: [u8; Position::COUNT],
    /// Tenths of a level: his attributes average it.
    pub level: Option<u16>,
    pub potential: Option<u8>,
    pub foot: Option<Foot>,
    pub height_cm: Option<u8>,
    pub weight_kg: Option<u8>,
    /// 0 for the ones to invent.
    pub attrs: [u8; Attr::COUNT],
}
