//! What a player is measured on: positions and attributes.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    Goalkeeper,
    CentreBack,
    FullBack,
    DefensiveMid,
    CentralMid,
    WideMid,
    AttackingMid,
    Winger,
    Striker,
}

impl Position {
    pub const COUNT: usize = 9;
    pub const ALL: [Position; Position::COUNT] = [
        Position::Goalkeeper,
        Position::CentreBack,
        Position::FullBack,
        Position::DefensiveMid,
        Position::CentralMid,
        Position::WideMid,
        Position::AttackingMid,
        Position::Winger,
        Position::Striker,
    ];
}

/// Player attributes, 1 to 20. The goalkeeping family comes last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attr {
    // technical
    FirstTouch,
    Passing,
    Shooting,
    Dribbling,
    Heading,
    Tackling,
    Marking,
    SetPieces,
    // mental
    Aggression,
    Anticipation,
    Composure,
    Concentration,
    Creativity,
    Decisions,
    Determination,
    Leadership,
    Positioning,
    Teamwork,
    // physical
    Acceleration,
    Pace,
    Stamina,
    Strength,
    Jumping,
    Agility,
    Balance,
    // goalkeeping
    ShotStopping,
    Handling,
    HighBalls,
    Sweeping,
}

impl Attr {
    pub const COUNT: usize = 29;
    pub const ALL: [Attr; Attr::COUNT] = [
        Attr::FirstTouch,
        Attr::Passing,
        Attr::Shooting,
        Attr::Dribbling,
        Attr::Heading,
        Attr::Tackling,
        Attr::Marking,
        Attr::SetPieces,
        Attr::Aggression,
        Attr::Anticipation,
        Attr::Composure,
        Attr::Concentration,
        Attr::Creativity,
        Attr::Decisions,
        Attr::Determination,
        Attr::Leadership,
        Attr::Positioning,
        Attr::Teamwork,
        Attr::Acceleration,
        Attr::Pace,
        Attr::Stamina,
        Attr::Strength,
        Attr::Jumping,
        Attr::Agility,
        Attr::Balance,
        Attr::ShotStopping,
        Attr::Handling,
        Attr::HighBalls,
        Attr::Sweeping,
    ];
    pub const GOALKEEPING: [Attr; 4] = [
        Attr::ShotStopping,
        Attr::Handling,
        Attr::HighBalls,
        Attr::Sweeping,
    ];
}
