use ofm_core::Date;
use serde::{Deserialize, Serialize};

use crate::ids::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nation {
    pub name: NameId,
    pub code: [u8; 3],
    pub name_style: u8,
    /// Index into the profiles of `World::rules`.
    pub profile: u16,
    /// Index into the calendars of `World::rules`.
    pub calendar: u16,
    /// 1 for the strongest nation of the world.
    pub strength: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct City {
    pub name: NameId,
    pub nation: NationId,
    pub population: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stadium {
    pub name: NameId,
    pub city: CityId,
    pub capacity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Club {
    pub name: NameId,
    pub city: CityId,
    pub stadium: StadiumId,
    pub reputation: u16,
    pub colors: [[u8; 3]; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TeamKind {
    Senior,
    Under19,
}

/// League membership is dated: see `World::league_at`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub club: ClubId,
    pub kind: TeamKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompetitionKind {
    League,
    Cup,
    Supercup,
    Playoff,
    Decider,
    /// A league phase between qualifying rounds and a bracket, for clubs of every nation.
    Continental,
    /// One match between the winners of the first two continental competitions.
    ContinentalSupercup,
}

impl CompetitionKind {
    pub fn is_continental(self) -> bool {
        matches!(
            self,
            CompetitionKind::Continental | CompetitionKind::ContinentalSupercup
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Competition {
    pub name: NameId,
    /// `None` for a continental competition.
    pub nation: Option<NationId>,
    pub kind: CompetitionKind,
    /// Division (1 = top) for a league, top division involved for a play-off, 0 otherwise.
    pub tier: u8,
}

/// One national season; rows are kept forever, so past seasons stay queryable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Season {
    /// `None` for a continental season.
    pub nation: Option<NationId>,
    pub start: Date,
    pub end: Date,
    pub closed: bool,
    /// Generated history rather than simulated play.
    pub synthetic: bool,
}

/// A competition played during a season.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edition {
    pub competition: CompetitionId,
    pub season: SeasonId,
}

/// A team's participation in an edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub team: TeamId,
    pub edition: EditionId,
    /// Round of entry: 1 in a league.
    pub round: u8,
    /// Lower is better placed; the 1-based division in a cup.
    pub seed: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub home: u8,
    pub away: u8,
    /// Goals scored during extra time only.
    pub extra: Option<(u8, u8)>,
    pub penalties: Option<(u8, u8)>,
}

impl Score {
    /// Regulation time plus extra time.
    pub fn total(&self) -> (u8, u8) {
        let (h, a) = self.extra.unwrap_or((0, 0));
        (self.home.saturating_add(h), self.away.saturating_add(a))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fixture {
    pub edition: EditionId,
    pub round: u8,
    pub leg: u8,
    pub date: Date,
    pub home: TeamId,
    pub away: TeamId,
    pub venue: StadiumId,
    /// Present exactly when `date` is before `Meta::today`.
    pub score: Option<Score>,
    /// First date of a match moved to give its teams enough rest.
    pub moved_from: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Stay,
    Promoted {
        places: u8,
    },
    Relegated {
        places: u8,
    },
    PlayoffSpot,
    Won {
        fixture: Option<FixtureId>,
    },
    Eliminated {
        round: u8,
        fixture: Option<FixtureId>,
    },
}

/// A team's result in an edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub team: TeamId,
    pub edition: EditionId,
    /// Rank in a league; in a knockout 1 winner, 2 finalist, 0 otherwise.
    pub position: u16,
    pub reason: Reason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Player,
    Staff,
    Referee,
    Official,
    Journalist,
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Foot {
    Right,
    Left,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub first_name: NameId,
    pub last_name: NameId,
    pub birth: Date,
    pub nation: NationId,
    pub role: Role,
    pub reputation: u16,
    // player data, zero for the other roles
    pub foot: Foot,
    pub height_cm: u8,
    pub weight_kg: u8,
    pub attrs: [u8; Attr::COUNT],
    pub positions: [u8; Position::COUNT],
    pub potential: u8,
}

impl Person {
    pub fn attr(&self, a: Attr) -> u8 {
        self.attrs[a as usize]
    }

    /// Highest familiarity; on a tie, the first one in `Position::ALL`.
    pub fn best_position(&self) -> Position {
        let mut best = 0;
        for i in 1..Position::COUNT {
            if self.positions[i] > self.positions[best] {
                best = i;
            }
        }
        Position::ALL[best]
    }

    /// Floor of the mean of the goalkeeping attributes for a goalkeeper, of the other 25 otherwise.
    pub fn level(&self) -> u8 {
        let (outfield, keeping) = self.attrs.split_at(Attr::COUNT - Attr::GOALKEEPING.len());
        let used = if self.best_position() == Position::Goalkeeper {
            keeping
        } else {
            outfield
        };
        (used.iter().map(|&a| u32::from(a)).sum::<u32>() / used.len() as u32) as u8
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contract {
    pub person: PersonId,
    pub team: TeamId,
    pub start: Date,
    pub end: Date,
    pub weekly_wage: u32,
}

/// Test helper: a player with every attribute at 10 and no familiarity.
#[cfg(test)]
pub(crate) fn sample_player() -> Person {
    Person {
        first_name: NameId(0),
        last_name: NameId(0),
        birth: Date::from_ymd(2000, 1, 1).unwrap(),
        nation: NationId(0),
        role: Role::Player,
        reputation: 1_000,
        foot: Foot::Right,
        height_cm: 180,
        weight_kg: 75,
        attrs: [10; Attr::COUNT],
        positions: [0; Position::COUNT],
        potential: 15,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_position_prefers_highest_familiarity_then_list_order() {
        let mut p = sample_player();
        p.positions[Position::Striker as usize] = 18;
        p.positions[Position::Winger as usize] = 18;
        assert_eq!(p.best_position(), Position::Winger);
    }

    #[test]
    fn level_uses_goalkeeping_attributes_for_goalkeepers() {
        let mut p = sample_player();
        p.attrs = [10; Attr::COUNT];
        for a in Attr::GOALKEEPING {
            p.attrs[a as usize] = 18;
        }
        p.positions[Position::Striker as usize] = 20;
        assert_eq!(p.level(), 10);
        p.positions[Position::Goalkeeper as usize] = 20;
        assert_eq!(p.level(), 18);
    }
}
