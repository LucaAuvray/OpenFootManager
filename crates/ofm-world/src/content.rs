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
    /// Where people come from besides: the invented nations take these names, the strongest first, and those left enter
    /// the world without a league.
    pub countries: Vec<CountryContent>,
    /// How many profiles and calendars, at the end of the rules, are kept from invented nations.
    pub own_profiles: usize,
    pub own_calendars: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountryContent {
    pub code: [u8; 3],
    pub name: String,
    /// 1 for the strongest nation of the world.
    pub strength: Option<u8>,
    /// Its profile and its calendar in the rules, drawn without them.
    pub profile: Option<u16>,
    pub calendar: Option<u16>,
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
    /// The name of its second cup, if its profile has one.
    pub league_cup: Option<String>,
    /// That of its finals and of its team: no club plays there.
    pub stadium: Option<StadiumContent>,
    /// Those of two of its cups, when they are played elsewhere.
    pub supercup_stadium: Option<StadiumContent>,
    pub league_cup_stadium: Option<StadiumContent>,
    /// Its squads already are those of this day: its clubs trade no player before.
    pub transfers_from: Option<Date>,
    /// Its clubs had one of the best continental seasons: its league has one more place in the first one.
    pub performance_place: bool,
    /// The top one first.
    pub divisions: Vec<DivisionContent>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StadiumContent {
    pub name: String,
    pub city: String,
    pub capacity: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DivisionContent {
    pub name: String,
    /// Its size, at least the clubs given.
    pub clubs: u32,
    pub given: Vec<ClubContent>,
    /// All the matches of the first season, once every club is given; planned by the game when empty.
    pub fixtures: Vec<FixtureContent>,
}

/// A match between two of the clubs given of a division, by their places among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixtureContent {
    /// 1 for the first one.
    pub round: u8,
    pub date: Date,
    pub home: usize,
    pub away: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClubContent {
    pub name: String,
    pub city: Option<String>,
    pub population: Option<u32>,
    pub stadium: Option<String>,
    pub capacity: Option<u32>,
    pub reputation: Option<u16>,
    pub colors: [Option<[u8; 3]>; 2],
    pub coach: Option<CoachContent>,
    /// Its place in the top division the season before.
    pub last_season: Option<u8>,
    /// 1 if it won the last cup, 2 if it lost the final.
    pub last_cup: Option<u8>,
    /// The same of the cup of the leagues.
    pub last_league_cup: Option<u8>,
    /// The continental competition it won last season, 1 for the first one.
    pub last_continental: Option<u8>,
    /// Its number in the bracket of the first national cup, for a nation whose cup has one.
    pub cup_rank: Option<u8>,
    /// Points withdrawn from it in the first season.
    pub points_deducted: Option<u8>,
    /// Its group in a division of several, or the one it would play in; 1 for the first.
    pub group: Option<u8>,
    /// The club of the nation whose reserve team it is.
    pub reserve_of: Option<String>,
    pub players: Vec<PlayerContent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoachContent {
    /// Empty when one name is enough.
    pub first_name: String,
    pub last_name: String,
    pub birth: Option<Date>,
    /// As that of a player.
    pub nationality: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerContent {
    /// Empty when one name is enough.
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
    /// The year his contract ends in, with a season.
    pub contract: Option<u16>,
    pub foot: Option<Foot>,
    pub height_cm: Option<u8>,
    pub weight_kg: Option<u8>,
    /// 0 for the ones to invent.
    pub attrs: [u8; Attr::COUNT],
}
