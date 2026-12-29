//! Statistics, ratings and goals of a match, read from its trace and nothing else.

use ofm_rules::{ELEVEN, MAX_SQUAD, MatchRules};

use crate::input::{MatchInput, felt_gap};
use crate::trace::{ChallengeEnd, Event, Kind, NOBODY, ShotEnd, Trace, pass, shot};

/// Players of both squads: the index of a player in a trace is his index here.
pub const PLAYERS: usize = 2 * MAX_SQUAD;

/// The four parts of a rating, in hundredths of a point above or below `base`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rating {
    pub base: i32,
    /// Goals, assists, chances created, dribbles, crosses.
    pub attack: i32,
    /// Balls won, duels, saves, goals conceded.
    pub defence: i32,
    /// Fouls, cards, offsides.
    pub discipline: i32,
    /// Passing and finishing better, or worse, than expected.
    pub efficiency: i32,
}

impl Rating {
    /// From 1 to 10, in hundredths.
    pub fn total(&self) -> i32 {
        (self.base + self.attack + self.defence + self.discipline + self.efficiency)
            .clamp(100, 1000)
    }
}

/// What a player did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerLine {
    pub played: bool,
    pub started: bool,
    pub minutes: u16,
    pub goals: u16,
    pub assists: u16,
    pub shots: u16,
    pub on_target: u16,
    /// Odds of a goal of his shots, in thousandths.
    pub expected: u32,
    pub passes: u16,
    pub completed: u16,
    /// Odds of completion of his passes, in thousandths.
    pub expected_passes: u32,
    pub key_passes: u16,
    pub crosses: u16,
    pub crosses_met: u16,
    pub dribbles: u16,
    pub tackles: u16,
    pub beaten: u16,
    pub interceptions: u16,
    pub recoveries: u16,
    pub clearances: u16,
    pub aerials_won: u16,
    pub aerials_lost: u16,
    pub miscontrols: u16,
    pub fouls: u16,
    pub fouled: u16,
    pub offsides: u16,
    pub yellow: bool,
    /// Sent off, straight or after a second yellow card.
    pub red: bool,
    pub second_yellow: bool,
    /// Goalkeeper: shots stopped, goals conceded, odds of the shots on target he faced.
    pub saves: u16,
    pub conceded: u16,
    pub faced: u32,
    /// Energy left, in thousandths.
    pub energy: u16,
    pub metres: u32,
    /// Days out after an injury, and its row in the rules.
    pub injury: u16,
    pub ailment: u8,
    pub rating: Rating,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TeamLine {
    pub shots: u16,
    pub on_target: u16,
    pub blocked: u16,
    pub woodwork: u16,
    /// Odds of a goal of its shots, in thousandths.
    pub expected: u32,
    pub passes: u16,
    pub completed: u16,
    pub crosses: u16,
    pub corners: u16,
    pub throw_ins: u16,
    pub goal_kicks: u16,
    pub free_kicks: u16,
    pub penalties: u16,
    pub fouls: u16,
    pub offsides: u16,
    pub yellows: u16,
    pub reds: u16,
    pub substitutions: u16,
    pub injuries: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub regulation: (u8, u8),
    pub extra: Option<(u8, u8)>,
    pub shootout: Option<(u8, u8)>,
}

/// How a goal came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub period: u16,
    /// Minute, and minutes of stoppage time beyond it.
    pub minute: (u16, u16),
    pub scorer: u8,
    /// `NOBODY` without an assist.
    pub assist: u8,
    /// Flags of the shot.
    pub flags: u8,
    /// Metres from the goal.
    pub distance: u8,
    /// Odds for average players, then for these, in thousandths.
    pub quality: u16,
    pub chance: u16,
    /// How the scoring team got the ball.
    pub origin: Kind,
    /// Passes completed since then.
    pub passes: u16,
    /// Goals of both teams once it is scored.
    pub score: (u8, u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub score: Score,
    /// The team that could not finish the match, which loses it.
    pub abandoned_by: Option<usize>,
    pub teams: [TeamLine; 2],
    pub players: [PlayerLine; PLAYERS],
    pub goals: Vec<Goal>,
    /// Players each team missed after a sending-off or an injury, one for a whole match.
    pub missing: [f32; 2],
    /// Half-seconds with the ball in play, and in all.
    pub in_play: u32,
    pub length: u32,
}

/// Why a team scored more than the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The better eleven.
    Level,
    /// Playing at home.
    Ground,
    /// Players missing after a red card or an injury.
    Numbers,
    /// Chances created beyond what the three causes above explain.
    Play,
    /// Goals scored beyond the odds of the chances.
    Finishing,
}

/// Half-seconds of a match without stoppage time.
const NINETY: f32 = 10_800.0;

/// The possession under way.
#[derive(Clone, Copy)]
struct Move {
    team: usize,
    origin: Kind,
    passes: u16,
    /// Last pass completed: giver and receiver.
    last: (u8, u8),
}

impl Report {
    pub fn new(trace: &Trace, rules: &MatchRules) -> Report {
        let mut report = Report {
            score: Score::default(),
            abandoned_by: None,
            teams: [TeamLine::default(); 2],
            players: [PlayerLine::default(); PLAYERS],
            goals: Vec::new(),
            missing: [0.0; 2],
            in_play: 0,
            length: 0,
        };
        report.read(trace);
        report.count_missing(trace);
        report.rate(rules);
        report
    }

    fn read(&mut self, trace: &Trace) {
        let mut goals = [[0u8; 2]; 3]; // regulation, extra time, shoot-out
        let (mut period, mut kicks) = (0u16, false);
        let mut entered = [None::<u16>; PLAYERS];
        let (mut dead, mut live) = (0u32, 0u16);
        let mut under_way = Move {
            team: 0,
            origin: Kind::KickOff,
            passes: 0,
            last: (NOBODY, NOBODY),
        };
        let last_whistle = (trace.events().iter().rev())
            .find(|e| e.kind == Kind::PeriodEnd)
            .map_or(u16::MAX, |e| e.clock);
        let stopped = (trace.events().iter())
            .find(|e| e.kind == Kind::Abandoned)
            .map(|e| e.clock);
        let last_minute = |period: u16| [90, 90, 90, 120, 120][usize::from(period)];
        for e in trace.events() {
            let actor = usize::from(e.actor);
            let team = e.team();
            match e.kind {
                Kind::PeriodStart => {
                    period = e.value;
                    live = e.clock;
                    continue;
                }
                Kind::PeriodEnd => continue,
                Kind::Abandoned => {
                    self.abandoned_by = Some(team);
                    continue;
                }
                Kind::Leaves => {
                    let line = &mut self.players[actor];
                    line.played = true;
                    line.energy = e.value;
                    line.metres += u32::from(e.quality) * 10;
                    let from = entered[actor].take();
                    line.started |= from.is_none() && line.minutes == 0;
                    let end = match stopped {
                        Some(clock) => trace.minute(period, e.clock.min(clock)).0,
                        None if e.clock >= last_whistle => last_minute(period),
                        None => trace.minute(period, e.clock).0,
                    };
                    line.minutes += end.saturating_sub(from.unwrap_or(0)).max(1);
                    continue;
                }
                _ => {}
            }
            if matches!(
                e.kind,
                Kind::KickOff
                    | Kind::ThrowIn
                    | Kind::GoalKick
                    | Kind::Corner
                    | Kind::FreeKick
                    | Kind::Penalty
            ) {
                dead += u32::from(e.clock.saturating_sub(live));
                under_way = Move {
                    team,
                    origin: e.kind,
                    passes: 0,
                    last: (NOBODY, NOBODY),
                };
            }
            if !matches!(
                e.kind,
                Kind::Substitution(_)
                    | Kind::Yellow
                    | Kind::SecondYellow
                    | Kind::Red
                    | Kind::Injury
            ) {
                live = e.clock;
            }
            self.count(e, &mut under_way);
            match e.kind {
                Kind::Shot(ShotEnd::Goal) => {
                    goals[usize::from(period > 2)][team] += 1;
                    let total = |t: usize| goals[0][t] + goals[1][t];
                    let assisted = under_way.last.1 == e.actor && e.flags & shot::PENALTY == 0;
                    let assist = if assisted { under_way.last.0 } else { NOBODY };
                    if assisted {
                        self.players[usize::from(assist)].assists += 1;
                    }
                    self.goals.push(Goal {
                        period,
                        minute: trace.minute(period, e.clock),
                        scorer: e.actor,
                        assist,
                        flags: e.flags,
                        distance: metres_to_goal(e),
                        quality: e.quality,
                        chance: e.chance,
                        origin: under_way.origin,
                        passes: under_way.passes,
                        score: (total(0), total(1)),
                    });
                }
                Kind::Shot(_) => under_way.last = (NOBODY, NOBODY),
                Kind::Substitution(_) => {
                    entered[usize::from(e.other)] = Some(trace.minute(period, e.clock).0);
                }
                Kind::ShootoutKick => {
                    kicks = true;
                    goals[2][team] += u8::from(e.flags == 1);
                }
                _ => {}
            }
        }
        let pair = |g: [u8; 2]| (g[0], g[1]);
        self.score = Score {
            regulation: pair(goals[0]),
            extra: (period > 2).then(|| pair(goals[1])),
            shootout: kicks.then(|| pair(goals[2])),
        };
        if let Some(loser) = self.abandoned_by {
            self.award(loser);
        }
        self.length = trace.events().last().map_or(0, |e| u32::from(e.clock));
        self.in_play = self.length.saturating_sub(dead);
    }

    fn count_missing(&mut self, trace: &Trace) {
        let end = trace.events().last().map_or(0, |e| e.clock);
        let mut change = |e: &Event, players: f32| {
            self.missing[e.team()] += players * f32::from(end - e.clock) / NINETY;
        };
        for e in trace.events() {
            match e.kind {
                Kind::Leaves => change(e, 1.0),
                Kind::Substitution(_) => change(e, -1.0),
                _ => {}
            }
        }
    }

    /// What made the goal difference, the heaviest cause first, in goals for the home team.
    pub fn causes(&self, input: &MatchInput, rules: &MatchRules) -> [(Cause, f32); 5] {
        let r = &rules.explain;
        let level = |t: usize| input.teams[t].level(rules);
        let absent =
            |t: usize| self.missing[t] + ELEVEN.saturating_sub(input.teams[t].players.len()) as f32;
        let scored = |t: usize| -> u16 {
            let own = &self.players[t * MAX_SQUAD..][..MAX_SQUAD];
            own.iter().map(|p| p.goals).sum()
        };
        let chances = (self.teams[0].expected as f32 - self.teams[1].expected as f32) / 1000.0;
        let goals = f32::from(scored(0)) - f32::from(scored(1));
        let by_level = felt_gap(level(0) - level(1), rules) * r.level;
        let ground = if input.neutral { 0.0 } else { r.ground };
        let numbers = (absent(1) - absent(0)) * r.missing;
        let mut causes = [
            (Cause::Level, by_level),
            (Cause::Ground, ground),
            (Cause::Numbers, numbers),
            (Cause::Play, chances - by_level - ground - numbers),
            (Cause::Finishing, goals - chances),
        ];
        causes.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        causes
    }

    /// A team that cannot finish loses 0-3, or by the score if it is worse.
    fn award(&mut self, loser: usize) {
        let (h, a) = self.score.regulation;
        let (own, theirs) = if loser == 0 { (h, a) } else { (a, h) };
        if theirs < own.saturating_add(3) {
            self.score.regulation = if loser == 0 { (0, 3) } else { (3, 0) };
        }
        self.score.extra = None;
        self.score.shootout = None;
    }

    fn count(&mut self, e: &Event, under_way: &mut Move) {
        let team = e.team();
        let actor = usize::from(e.actor);
        let other = usize::from(e.other);
        let side = &mut self.teams[team];
        let line = &mut self.players[actor];
        let mut takes = |team: usize| {
            if under_way.team != team {
                *under_way = Move {
                    team,
                    origin: e.kind,
                    passes: 0,
                    last: (NOBODY, NOBODY),
                };
            }
        };
        match e.kind {
            Kind::ThrowIn => side.throw_ins += 1,
            Kind::GoalKick => side.goal_kicks += 1,
            Kind::Corner => side.corners += 1,
            Kind::FreeKick => side.free_kicks += 1,
            Kind::Penalty => side.penalties += 1,
            Kind::Pass => {
                let complete = e.flags & pass::COMPLETE != 0;
                side.passes += 1;
                line.passes += 1;
                line.expected_passes += u32::from(e.chance);
                if e.flags & pass::CROSS != 0 {
                    side.crosses += 1;
                    line.crosses += 1;
                    line.crosses_met += u16::from(complete);
                }
                if complete {
                    side.completed += 1;
                    line.completed += 1;
                    takes(team);
                    under_way.passes += 1;
                    under_way.last = (e.actor, e.other);
                }
            }
            Kind::Interception => {
                line.interceptions += 1;
                takes(team);
            }
            Kind::Aerial => {
                line.aerials_won += 1;
                self.players[other].aerials_lost += 1;
                takes(team);
            }
            Kind::Recovery => {
                if e.other == NOBODY || Event::team_of(e.other) != team {
                    line.recoveries += 1;
                }
                takes(team);
            }
            Kind::Clearance => line.clearances += 1,
            Kind::Miscontrol => line.miscontrols += 1,
            Kind::Challenge(end) => match end {
                ChallengeEnd::Won | ChallengeEnd::Loose => {
                    line.tackles += 1;
                    if end == ChallengeEnd::Won {
                        takes(team);
                    }
                }
                ChallengeEnd::Beaten => {
                    line.beaten += 1;
                    self.players[other].dribbles += 1;
                }
                ChallengeEnd::Foul => {}
            },
            Kind::Shot(end) => {
                side.shots += 1;
                line.shots += 1;
                side.expected += u32::from(e.quality);
                line.expected += u32::from(e.quality);
                let on_target = matches!(end, ShotEnd::Goal | ShotEnd::Saved);
                side.on_target += u16::from(on_target);
                line.on_target += u16::from(on_target);
                line.goals += u16::from(end == ShotEnd::Goal);
                side.blocked += u16::from(end == ShotEnd::Blocked);
                side.woodwork += u16::from(end == ShotEnd::Woodwork);
                if under_way.last.1 == e.actor {
                    self.players[usize::from(under_way.last.0)].key_passes += 1;
                }
                if on_target && e.other != NOBODY {
                    let keeper = &mut self.players[other];
                    keeper.saves += u16::from(end == ShotEnd::Saved);
                    keeper.conceded += u16::from(end == ShotEnd::Goal);
                    // a shot on target is far likelier to go in than the average shot
                    keeper.faced += (u32::from(e.quality) * 5 / 2).min(900);
                }
            }
            Kind::Foul => {
                side.fouls += 1;
                line.fouls += 1;
                self.players[other].fouled += 1;
            }
            Kind::Yellow => {
                side.yellows += 1;
                line.yellow = true;
            }
            Kind::SecondYellow | Kind::Red => {
                side.reds += 1;
                line.red = true;
                line.second_yellow = e.kind == Kind::SecondYellow;
            }
            Kind::Offside => {
                side.offsides += 1;
                line.offsides += 1;
            }
            Kind::Injury => {
                side.injuries += 1;
                if e.value > line.injury {
                    (line.injury, line.ailment) = (e.value, e.quality as u8);
                }
            }
            Kind::Substitution(_) => side.substitutions += 1,
            _ => {}
        }
    }

    fn rate(&mut self, rules: &MatchRules) {
        let r = &rules.rating;
        let hundredths = |points: f32| (points * 100.0) as i32;
        let conceded = |team: usize| {
            let count = |s: &(u8, u8)| u16::from(if team == 0 { s.1 } else { s.0 });
            count(&self.score.regulation) + self.score.extra.as_ref().map_or(0, count)
        };
        let conceded = [conceded(0), conceded(1)];
        for (i, line) in self.players.iter_mut().enumerate() {
            if !line.played {
                continue;
            }
            let n = f32::from;
            let attack = n(line.goals) * r.goal
                + n(line.assists) * r.assist
                + n(line.key_passes) * r.key_pass
                + n(line.on_target) * r.shot_on_target
                + n(line.dribbles) * r.dribble
                + n(line.crosses_met) * r.cross;
            let share = f32::from(line.minutes.min(90)) / 90.0;
            let let_in = conceded[i / MAX_SQUAD];
            let keeper = line.saves + line.conceded > 0;
            let mut defence = n(line.tackles) * r.tackle
                + n(line.interceptions) * r.interception
                + (n(line.aerials_won) - n(line.aerials_lost)) * r.aerial
                + n(line.recoveries) * r.recovery
                + n(line.clearances) * r.clearance
                - n(line.beaten) * r.beaten
                - n(let_in) * r.conceded * share;
            if let_in == 0 {
                defence += r.clean_sheet * share;
            }
            if keeper {
                defence += (line.faced as f32 / 1000.0 - n(line.conceded)) * r.prevented;
            }
            let discipline = -(n(line.fouls) * r.foul
                + n(line.offsides) * r.offside
                + if line.yellow { r.yellow } else { 0.0 }
                + if line.red { r.red } else { 0.0 });
            let efficiency = (n(line.completed) - line.expected_passes as f32 / 1000.0) * r.pass
                + (n(line.goals) - line.expected as f32 / 1000.0) * r.finishing
                - n(line.miscontrols) * r.pass;
            line.rating = Rating {
                base: hundredths(r.base),
                attack: hundredths(attack),
                defence: hundredths(defence),
                discipline: hundredths(discipline),
                efficiency: hundredths(efficiency),
            };
        }
    }
}

fn metres_to_goal(e: &Event) -> u8 {
    let goal = if e.team() == 0 { 105.0 } else { 0.0 };
    let (dx, dy) = (
        f32::from(e.from.0) / 2.0 - goal,
        f32::from(e.from.1) / 2.0 - 34.0,
    );
    (dx * dx + dy * dy).sqrt() as u8
}
