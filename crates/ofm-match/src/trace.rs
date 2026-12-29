//! What a match leaves behind: a list of events, the only source of statistics, ratings, texts
//! and replays.

use ofm_core::mix64;

use crate::MAX_SQUAD;

/// No player.
pub const NOBODY: u8 = u8::MAX;

/// How a pass was given: `Event::flags` of `Pass`.
pub mod pass {
    pub const COMPLETE: u8 = 1;
    pub const HIGH: u8 = 2;
    pub const CROSS: u8 = 4;
    pub const THROUGH: u8 = 8;
    pub const SET_PIECE: u8 = 16;
}

/// How a shot was taken: `Event::flags` of `Shot`.
pub mod shot {
    pub const HEADER: u8 = 1;
    pub const PENALTY: u8 = 2;
    pub const FREE_KICK: u8 = 4;
    /// From a corner, or a free kick put into the area.
    pub const SET_PIECE: u8 = 8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum ShotEnd {
    Goal,
    /// Stopped by the goalkeeper, who is `other`.
    Saved,
    /// Stopped by a defender, who is `other`.
    Blocked,
    Wide,
    Woodwork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum ChallengeEnd {
    /// The carrier goes past.
    Beaten,
    Won,
    /// The ball runs loose.
    Loose,
    Foul,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum SubReason {
    Injury,
    Tired,
    /// To chase or protect the score, or to fill a hole.
    Tactical,
}

/// `actor` acts, `other` is his partner or opponent. The comments give the other fields used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `value`: 1 to 4.
    PeriodStart,
    /// `value`: 1 to 4.
    PeriodEnd,
    KickOff,
    ThrowIn,
    GoalKick,
    Corner,
    FreeKick,
    /// A penalty is awarded; the kick is a `Shot`.
    Penalty,
    /// To `other`; `flags`, `chance` of completion.
    Pass,
    /// `actor` cuts a pass of `other`; `chance` of doing so.
    Interception,
    /// `actor` heads the ball before `other`; `chance` of doing so.
    Aerial,
    /// `actor` picks up a loose ball last played by a team-mate or an opponent (`other`).
    Recovery,
    Clearance,
    /// `actor` loses the ball at the first touch.
    Miscontrol,
    /// `actor` challenges the carrier `other`; `chance` of winning the ball.
    Challenge(ChallengeEnd),
    /// `flags`, `quality`: odds of a goal for an average shooter and goalkeeper, `chance`: for these.
    Shot(ShotEnd),
    /// `actor` fouls `other`.
    Foul,
    Yellow,
    SecondYellow,
    Red,
    Offside,
    /// `actor` is hurt; `value`: days out, `flags`: 1 when he plays on, `quality`: row of the
    /// ailment in the rules.
    Injury,
    /// `actor` leaves, `other` comes on.
    Substitution(SubReason),
    /// `actor` takes the gloves from `other`, who left the pitch.
    TakesGloves,
    /// A kick of the shoot-out against `other`; `flags`: 1 when scored.
    ShootoutKick,
    /// The team of `actor` has fewer than seven players: the match stops.
    Abandoned,
    /// State of `actor` when he leaves the pitch: `value`: energy in thousandths,
    /// `quality`: metres run, in tens.
    Leaves,
}

/// Places are absolute, in half-metres: the home team attacks towards x = 210.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// Half-seconds since the kick-off, stoppages included, half-times excluded.
    pub clock: u16,
    pub kind: Kind,
    pub flags: u8,
    pub actor: u8,
    pub other: u8,
    pub from: (u8, u8),
    pub to: (u8, u8),
    /// Odds of the action, in thousandths.
    pub chance: u16,
    pub quality: u16,
    pub value: u16,
}

impl Event {
    /// Team of a player of the trace: 0 home, 1 away.
    pub fn team_of(player: u8) -> usize {
        usize::from(player) / MAX_SQUAD
    }

    pub fn team(&self) -> usize {
        Event::team_of(self.actor)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    pub(crate) events: Vec<Event>,
    /// Nominal end of each period played, in half-seconds: beyond it, stoppage time.
    pub(crate) nominal_ends: [u16; 4],
}

impl Trace {
    /// Far above the longest match, so that recording never allocates.
    pub(crate) const CAPACITY: usize = 8192;

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// A fingerprint of the whole match: equal fingerprints mean the same match.
    pub fn fingerprint(&self) -> u32 {
        let mut h = 0u64;
        for e in &self.events {
            let kind = match e.kind {
                Kind::Challenge(end) => 100 + end as u64,
                Kind::Shot(end) => 110 + end as u64,
                Kind::Substitution(reason) => 120 + reason as u64,
                plain => plain_code(plain),
            };
            let who = u64::from(e.actor) | u64::from(e.other) << 8 | u64::from(e.flags) << 16;
            let place = u64::from(e.from.0)
                | u64::from(e.from.1) << 8
                | u64::from(e.to.0) << 16
                | u64::from(e.to.1) << 24;
            let odds = u64::from(e.chance) | u64::from(e.quality) << 16 | u64::from(e.value) << 32;
            h = mix64(h ^ (u64::from(e.clock) | kind << 16 | who << 32));
            h = mix64(h ^ place ^ odds << 12);
        }
        (h ^ (h >> 32)) as u32
    }

    /// Minute shown for an event, and minutes of stoppage time beyond it.
    pub fn minute(&self, period: u16, clock: u16) -> (u16, u16) {
        const NOMINAL: [u16; 4] = [45, 90, 105, 120];
        let i = usize::from(period.clamp(1, 4)) - 1;
        let end = self.nominal_ends[i];
        if clock >= end {
            (NOMINAL[i], (clock - end) / 120 + 1)
        } else {
            (NOMINAL[i] - (end - clock - 1) / 120, 0)
        }
    }
}

/// Order of the plain kinds in `Kind`; those with data are handled by the caller.
fn plain_code(kind: Kind) -> u64 {
    match kind {
        Kind::PeriodStart => 0,
        Kind::PeriodEnd => 1,
        Kind::KickOff => 2,
        Kind::ThrowIn => 3,
        Kind::GoalKick => 4,
        Kind::Corner => 5,
        Kind::FreeKick => 6,
        Kind::Penalty => 7,
        Kind::Pass => 8,
        Kind::Interception => 9,
        Kind::Aerial => 10,
        Kind::Recovery => 11,
        Kind::Clearance => 12,
        Kind::Miscontrol => 13,
        Kind::Foul => 14,
        Kind::Yellow => 15,
        Kind::SecondYellow => 16,
        Kind::Red => 17,
        Kind::Offside => 18,
        Kind::Injury => 19,
        Kind::TakesGloves => 20,
        Kind::ShootoutKick => 21,
        Kind::Abandoned => 22,
        Kind::Leaves => 23,
        Kind::Challenge(_) | Kind::Shot(_) | Kind::Substitution(_) => u64::MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(clock: u16) -> Event {
        Event {
            clock,
            kind: Kind::Pass,
            flags: pass::COMPLETE,
            actor: 3,
            other: 30,
            from: (10, 20),
            to: (30, 40),
            chance: 900,
            quality: 0,
            value: 0,
        }
    }

    #[test]
    fn an_event_stays_small() {
        assert!(size_of::<Event>() <= 20, "{}", size_of::<Event>());
    }

    #[test]
    fn every_field_counts_in_the_fingerprint() {
        let print = |e: Event| {
            let trace = Trace {
                events: vec![event(1), e],
                ..Trace::default()
            };
            trace.fingerprint()
        };
        let base = event(2);
        let mut prints = vec![print(base)];
        for change in [
            (|e| e.clock += 1) as fn(&mut Event),
            |e| e.kind = Kind::Shot(ShotEnd::Goal),
            |e| e.kind = Kind::Shot(ShotEnd::Saved),
            |e| e.flags = 0,
            |e| e.actor = 4,
            |e| e.other = NOBODY,
            |e| e.from.0 = 11,
            |e| e.from.1 = 21,
            |e| e.to.0 = 31,
            |e| e.to.1 = 41,
            |e| e.chance = 901,
            |e| e.quality = 1,
            |e| e.value = 1,
        ] {
            let mut e = base;
            change(&mut e);
            prints.push(print(e));
        }
        let distinct = prints.len();
        prints.sort_unstable();
        prints.dedup();
        assert_eq!(prints.len(), distinct);
    }

    #[test]
    fn minutes_count_from_one_and_name_stoppage_time() {
        let trace = Trace {
            events: Vec::new(),
            nominal_ends: [5400, 11_000, 0, 0],
        };
        assert_eq!(trace.minute(1, 0), (1, 0));
        assert_eq!(trace.minute(1, 119), (1, 0));
        assert_eq!(trace.minute(1, 120), (2, 0));
        assert_eq!(trace.minute(1, 5399), (45, 0));
        assert_eq!(trace.minute(1, 5400), (45, 1));
        assert_eq!(trace.minute(2, 11_000 - 5400), (46, 0));
        assert_eq!(trace.minute(2, 11_250), (90, 3));
    }
}
