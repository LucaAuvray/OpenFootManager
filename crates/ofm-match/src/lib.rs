//! The match engine: a match is a pure function of its `MatchInput` and leaves a `Trace`.

mod ball;
mod bench;
mod dead;
mod engine;
mod input;
mod movement;
mod receivers;
mod report;
mod trace;

pub use engine::{Bench, Engine};
pub use input::{MatchInput, PlayerInput, TeamInput, TieInput, aptitude, familiarity_factor};
pub use ofm_rules::{MAX_SQUAD, Weather};
pub use report::{Cause, Goal, PLAYERS, PlayerLine, Rating, Report, Score, TeamLine};
pub use trace::{ChallengeEnd, Event, Kind, NOBODY, ShotEnd, SubReason, Trace, pass, shot};
