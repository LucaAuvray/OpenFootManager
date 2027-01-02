use ofm_core::Date;
use ofm_rules::{Attr, Position, RuleSet};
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
    /// Its clubs came with their squads of this day: they trade no player before.
    pub transfers_from: Option<Date>,
    /// The ground of its finals and of its team, that of no club; else the biggest one of its clubs.
    pub stadium: Option<StadiumId>,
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
    /// The group it plays in when its division has several, 1 for the first; 0 for any.
    pub region: u8,
    /// The club whose reserve team it is. It never plays in the cups, nor in the same division unless it is the last.
    pub parent: Option<ClubId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TeamKind {
    Senior,
    Under19,
    National,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Owner {
    Club(ClubId),
    Nation(NationId),
}

/// League membership is dated: see `World::league_at`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub owner: Owner,
    pub kind: TeamKind,
}

impl Team {
    /// Panics for the team of a nation.
    #[track_caller]
    pub fn club(&self) -> ClubId {
        match self.owner {
            Owner::Club(club) => club,
            Owner::Nation(_) => panic!("the team of a nation has no club"),
        }
    }

    pub fn nation(&self) -> Option<NationId> {
        match self.owner {
            Owner::Club(_) => None,
            Owner::Nation(nation) => Some(nation),
        }
    }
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
    /// Between nations.
    International,
    /// The matches nations play for nothing.
    Friendly,
    /// A play-off between clubs of the upper division: the losers go down.
    Playout,
    /// The league of one pool of a division played in two stages, once its groups are over.
    SecondStage,
}

impl CompetitionKind {
    pub fn is_international(self) -> bool {
        matches!(
            self,
            CompetitionKind::International | CompetitionKind::Friendly
        )
    }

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
    /// `None` for a continental competition, or between nations.
    pub nation: Option<NationId>,
    pub kind: CompetitionKind,
    /// Division (1 = top) for a league, top division involved for a play-off, order in the rules for a
    /// continental competition or one between nations, 1 for the cup of the leagues, 0 otherwise.
    pub tier: u8,
    /// Where its matches on neutral ground are played: on the national one when `None`.
    pub stadium: Option<StadiumId>,
}

/// One national season; rows are kept forever, so past seasons stay queryable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Season {
    /// `None` for a continental season, or one between nations.
    pub nation: Option<NationId>,
    pub start: Date,
    pub end: Date,
    pub closed: bool,
    /// Of a competition between nations: it holds a single edition.
    pub international: bool,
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
    /// Points of its cards in the matches of the table: a tie-breaker.
    pub cards: u16,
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
    Staff(Job),
    Referee,
    Official,
    Journalist,
    Agent,
    /// A former player: his attributes are gone.
    Retired,
}

/// What a member of the staff does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Job {
    /// Technique and mind of the senior squad.
    HeadCoach,
    /// Its bodies, and how they bear the work.
    FitnessCoach,
    /// The academy.
    YouthCoach,
    Doctor,
    /// What the club knows of the players of the others.
    HeadScout,
}

impl Job {
    pub const ALL: [Job; 5] = [
        Job::HeadCoach,
        Job::FitnessCoach,
        Job::YouthCoach,
        Job::Doctor,
        Job::HeadScout,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Foot {
    Right,
    Left,
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub first_name: NameId,
    pub last_name: NameId,
    pub birth: Date,
    pub nation: NationId,
    pub role: Role,
    pub reputation: u16,
    /// Of the staff, 1 to 20 like an attribute; 0 for the other roles.
    pub skill: u8,
    // player data, zero for the other roles
    pub foot: Foot,
    pub height_cm: u8,
    pub weight_kg: u8,
    pub attrs: [u8; Attr::COUNT],
    pub positions: [u8; Position::COUNT],
    pub potential: u8,
    /// Energy left by his last match, in thousandths, and its date: the rest comes back day by day.
    pub energy: u16,
    pub played_on: Date,
    /// How the matches of the last weeks weighed on him that day, in hundredths of a match.
    pub load: u16,
    /// First day he can play again after an injury.
    pub fit_from: Date,
    /// That injury: its row in the rules plus one, 0 once it is forgotten.
    pub ailment: u8,
    /// Of a player, from 0 to 100: how happy he is at his club, and what he thinks of his coach.
    pub mood: u8,
    pub trust: u8,
}

impl Person {
    pub fn attr(&self, a: Attr) -> u8 {
        self.attrs[a as usize]
    }

    /// Reputation of a player whose ability everybody knows.
    pub fn deserved_reputation(&self, rules: &RuleSet) -> u16 {
        (self.ability(rules) * 40) as u16
    }

    pub fn is_staff(&self) -> bool {
        matches!(self.role, Role::Staff(_))
    }

    /// Row in the rules of the injury he has or is just back from.
    pub fn last_ailment(&self) -> Option<usize> {
        usize::from(self.ailment).checked_sub(1)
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

    pub fn is_player(&self) -> bool {
        self.role == Role::Player
    }

    /// Mean of his attributes, each as much as his best position needs it, in whole levels.
    pub fn level(&self, rules: &RuleSet) -> u8 {
        (self.ability(rules) / 10) as u8
    }

    /// The same, in tenths of a level.
    pub fn ability(&self, rules: &RuleSet) -> i32 {
        let positions = &rules.matches.positions;
        positions.level(&self.attrs, self.best_position())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contract {
    pub person: PersonId,
    pub team: TeamId,
    pub start: Date,
    pub end: Date,
    /// Of a loan: the part the borrower pays, out of the wage of the owner's contract.
    pub weekly_wage: u32,
    pub kind: ContractKind,
    /// Paid to sign him.
    pub fee: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContractKind {
    #[default]
    Permanent,
    /// Runs along the contract of the club that owns the player.
    Loan,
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
        skill: 0,
        foot: Foot::Right,
        height_cm: 180,
        weight_kg: 75,
        attrs: [10; Attr::COUNT],
        positions: [0; Position::COUNT],
        potential: 15,
        energy: 1_000,
        played_on: Date::default(),
        load: 0,
        fit_from: Date::default(),
        ailment: 0,
        mood: crate::NEUTRAL,
        trust: crate::NEUTRAL,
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
        let rules = crate::world::test_rules();
        let mut p = sample_player();
        p.attrs = [10; Attr::COUNT];
        for a in Attr::GOALKEEPING {
            p.attrs[a as usize] = 18;
        }
        p.positions[Position::Striker as usize] = 20;
        assert_eq!(p.level(&rules), 10);
        p.positions[Position::Goalkeeper as usize] = 20;
        assert_eq!(p.level(&rules), 18);
    }
}
