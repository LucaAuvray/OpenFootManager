//! The match loop: half-second ticks while the ball is in play, dead time skipped. Only `+ - * /`,
//! comparisons and square roots on `f32`, which give the same bits on every platform.

use ofm_core::{Rng, mix64};
use ofm_rules::{
    ELEVEN, MAX_SQUAD, MatchRules, Orders, Position, Skills, Tie, Weather, WeatherEffect,
};

use crate::input::{MatchInput, TeamInput, aptitude, familiarity_factor, felt_gap};
use crate::trace::{Event, Kind, NOBODY, Trace};

/// Places per side: eleven slots, and one always empty so that a side fills whole SIMD lanes.
pub(crate) const SIDE: usize = 12;
pub(crate) const ALL: usize = 2 * SIDE;
pub(crate) const SLOTS: usize = 11;
pub(crate) const LENGTH: f32 = 105.0;
pub(crate) const WIDTH: f32 = 68.0;
pub(crate) const MIDDLE: f32 = WIDTH / 2.0;
/// Seconds per tick.
pub(crate) const TICK: f32 = 0.5;
pub(crate) const TICKS_PER_MINUTE: u32 = 120;
/// Where an empty slot waits: too far to weigh on anything.
const AWAY: f32 = -10_000.0;
const MIN_PLAYERS: usize = 7;

pub(crate) const PENALTY_AREA: f32 = 16.5;
pub(crate) const AREA_HALF_WIDTH: f32 = 20.15;

/// A random source read as numbers between 0 and 1.
#[derive(Clone, Debug)]
pub(crate) struct Dice(Rng);

impl Dice {
    fn new(seed: u64, stream: u64) -> Dice {
        Dice(Rng::from_seed(mix64(seed ^ mix64(stream))))
    }

    pub fn unit(&mut self) -> f32 {
        // 24 bits: exact in an f32
        (self.0.next_u64() >> 40) as f32 / 16_777_216.0
    }

    pub fn happens(&mut self, odds: f32) -> bool {
        self.unit() < odds
    }

    pub fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    pub fn below(&mut self, n: u32) -> u32 {
        self.0.below(n)
    }
}

/// Grows like the exponential, with products only.
pub(crate) fn grow(z: f32) -> f32 {
    let t = (1.0 + z / 8.0).max(0.05);
    let t2 = t * t;
    let t4 = t2 * t2;
    t4 * t4
}

/// Odds from log-odds.
pub(crate) fn odds_of(z: f32) -> f32 {
    let g = grow(z);
    g / (1.0 + g)
}

/// `base` odds moved by `z` in log-odds.
pub(crate) fn shift(base: f32, z: f32) -> f32 {
    let g = base * grow(z);
    g / (1.0 - base + g)
}

pub(crate) fn permille(odds: f32) -> u16 {
    // what may happen never reads as impossible
    ((odds.clamp(0.0, 1.0) * 1000.0) as u16).max(u16::from(odds > 0.0))
}

pub(crate) fn distance(dx: f32, dy: f32) -> f32 {
    (dx * dx + dy * dy).sqrt()
}

/// A place seen by a team that attacks towards x = 105; its own inverse.
pub(crate) fn seen_by(team: usize, x: f32, y: f32) -> (f32, f32) {
    if team == 0 {
        (x, y)
    } else {
        (LENGTH - x, WIDTH - y)
    }
}

pub(crate) fn side_of(p: usize) -> usize {
    p / SIDE
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Flight {
    pub from: usize,
    pub to: usize,
    /// Opponent who cuts it, if any.
    pub cut_by: Option<usize>,
    pub start: (f32, f32),
    pub end: (f32, f32),
    pub since: u32,
    pub until: u32,
    /// Well given: a missed pass lands off target.
    pub well_given: bool,
    pub offside: bool,
    pub flags: u8,
    pub chance: f32,
    /// Odds that `cut_by` had.
    pub cut_chance: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ball {
    /// At the feet of `carrier`.
    Held,
    Flight(Flight),
    Loose,
}

/// How a team plays right now: its orders, moved by the score.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Plan {
    pub height: f32,
    pub pressing: f32,
    pub width: f32,
    pub tempo: f32,
    pub directness: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    Absent,
    Bench,
    Playing,
    Gone,
}

/// Arrays by place on the pitch: `SIDE * team + slot`.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub x: [f32; ALL],
    pub y: [f32; ALL],
    pub to_x: [f32; ALL],
    pub to_y: [f32; ALL],
    pub speed: [f32; ALL],
    pub top: [f32; ALL],
    pub burst: [f32; ALL],
    /// Share of his top speed the player is willing to use now.
    pub effort: [f32; ALL],
    /// Metres run since the last count of energy, sprints weighted.
    pub load: [f32; ALL],
    pub metres: [f32; ALL],
    pub energy: [f32; ALL],
    /// Share of his skills the player has now.
    pub form: [f32; ALL],
    pub fit: [f32; ALL],
    /// Share of his skills a player hurt on the pitch keeps.
    pub sound: [f32; ALL],
    /// Risk of injury, against the usual one, and the ailment that may come back.
    pub risk: [f32; ALL],
    pub weak: [Option<u8>; ALL],
    pub reach: [f32; ALL],
    /// First touch, as it is now.
    pub control: [f32; ALL],
    pub skills: [Skills; ALL],
    pub on: [bool; ALL],
    /// Index in the squads: `MAX_SQUAD * team + player`.
    pub who: [u8; ALL],
    pub position: [Position; ALL],
    pub depth: [f32; ALL],
    pub side: [f32; ALL],
    pub forward: [f32; ALL],
    pub freedom: [f32; ALL],
    pub long_shots: [f32; ALL],
    pub marking: [f32; ALL],
    pub stray_x: [f32; ALL],
    pub stray_y: [f32; ALL],
    pub running: [f32; ALL],
    /// Tick until which the player is out of the action.
    pub busy: [u32; ALL],
    pub man: [u8; ALL],

    pub status: [[Status; MAX_SQUAD]; 2],
    /// Fitness of each squad member for each position.
    pub levels: [[[f32; Position::COUNT]; MAX_SQUAD]; 2],
    pub booked: [[bool; MAX_SQUAD]; 2],
    pub changes_left: [u8; 2],
    pub stops_left: [u8; 2],
    pub next_change: [f32; 2],
    /// The coach sees to the changes himself.
    pub own_bench: [bool; 2],
    pub orders: [Orders; 2],
    /// Decisions taken up; for the changes, those made or missed by each team.
    pub heard: usize,
    pub asked: [usize; 2],
    pub plan: [Plan; 2],
    pub edge: [f32; 2],
    /// Off neutral ground.
    pub home: bool,
    pub goals: [u32; 2],

    pub clock: u32,
    /// Where the match stops; it is over when it ended before, and at rest between two periods.
    pub until: u32,
    pub over: bool,
    pub rest: bool,
    pub period: u16,
    pub period_start: u32,
    /// Seconds of stoppages this period.
    pub stoppage: f32,
    pub ball: Ball,
    pub ball_x: f32,
    pub ball_y: f32,
    pub carrier: usize,
    pub team: usize,
    pub last_touch: usize,
    pub decide_at: u32,
    pub strains_at: u32,
    /// How play is about to start again, the ball at the feet of the taker: nobody challenges him.
    pub restart: Option<Kind>,
    pub pressure: f32,
    /// The opponent nearest to the carrier.
    pub marker: usize,
    pub weather: WeatherEffect,
    pub strictness: f32,
    pub stakes: f32,
    pub abandoned: bool,
}

impl State {
    fn new() -> State {
        State {
            x: [AWAY; ALL],
            y: [AWAY; ALL],
            to_x: [AWAY; ALL],
            to_y: [AWAY; ALL],
            speed: [0.0; ALL],
            top: [0.0; ALL],
            burst: [0.0; ALL],
            effort: [0.0; ALL],
            load: [0.0; ALL],
            metres: [0.0; ALL],
            energy: [0.0; ALL],
            form: [0.0; ALL],
            fit: [0.0; ALL],
            sound: [1.0; ALL],
            risk: [1.0; ALL],
            weak: [None; ALL],
            reach: [0.0; ALL],
            control: [0.0; ALL],
            skills: [Skills::default(); ALL],
            on: [false; ALL],
            who: [NOBODY; ALL],
            position: [Position::Goalkeeper; ALL],
            depth: [0.0; ALL],
            side: [0.0; ALL],
            forward: [0.0; ALL],
            freedom: [0.0; ALL],
            long_shots: [0.0; ALL],
            marking: [0.0; ALL],
            stray_x: [0.0; ALL],
            stray_y: [0.0; ALL],
            running: [0.0; ALL],
            busy: [0; ALL],
            man: [NOBODY; ALL],
            status: [[Status::Absent; MAX_SQUAD]; 2],
            levels: [[[0.0; Position::COUNT]; MAX_SQUAD]; 2],
            booked: [[false; MAX_SQUAD]; 2],
            changes_left: [0; 2],
            stops_left: [0; 2],
            next_change: [0.0; 2],
            own_bench: [false; 2],
            orders: [Orders::default(); 2],
            heard: 0,
            asked: [0; 2],
            plan: [Plan::default(); 2],
            edge: [0.0; 2],
            home: false,
            goals: [0; 2],
            clock: 0,
            until: u32::MAX,
            over: false,
            rest: false,
            period: 0,
            period_start: 0,
            stoppage: 0.0,
            ball: Ball::Loose,
            ball_x: LENGTH / 2.0,
            ball_y: MIDDLE,
            carrier: 0,
            team: 0,
            last_touch: 0,
            decide_at: 0,
            strains_at: 0,
            restart: None,
            pressure: 0.0,
            marker: 0,
            weather: WeatherEffect::default(),
            strictness: 0.0,
            stakes: 0.0,
            abandoned: false,
        }
    }
}

/// What a team can still change, where the match was stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bench {
    /// Who holds each place of the formation, by his place on the sheet.
    pub eleven: [Option<u8>; ELEVEN],
    pub waiting: Vec<u8>,
    pub changes: u8,
    pub stops: u8,
    /// Between two periods: a change takes no stop.
    pub rest: bool,
    pub over: bool,
}

/// Plays matches one after the other in the same buffers: nothing is allocated during a match.
pub struct Engine {
    pub(crate) rules: MatchRules,
    pub(crate) trace: Trace,
    pub(crate) s: State,
    /// Decisions, passes, movement.
    pub(crate) play: Dice,
    pub(crate) duel: Dice,
    pub(crate) referee: Dice,
    pub(crate) injury: Dice,
}

impl Engine {
    pub fn new(rules: &MatchRules) -> Engine {
        Engine {
            rules: rules.clone(),
            trace: Trace {
                events: Vec::with_capacity(Trace::CAPACITY),
                nominal_ends: [0; 4],
            },
            s: State::new(),
            play: Dice::new(0, 1),
            duel: Dice::new(0, 2),
            referee: Dice::new(0, 3),
            injury: Dice::new(0, 4),
        }
    }

    /// Plays the whole match. The trace depends on `input` and the rules only.
    pub fn play(&mut self, input: &MatchInput) -> &Trace {
        self.run(input, u32::MAX);
        &self.trace
    }

    /// The same match stopped at `clock`: what was seen by then, and how the players in place are.
    pub fn play_until(&mut self, input: &MatchInput, clock: u16) -> &Trace {
        self.run(input, clock.into());
        &self.trace
    }

    fn run(&mut self, input: &MatchInput, until: u32) {
        self.set_up(input);
        self.s.until = until;
        self.s.over = self.whole(input);
        let events = &mut self.trace.events;
        // a step may go beyond: that was not seen
        while events.last().is_some_and(|e| u32::from(e.clock) > until) {
            events.pop();
            self.s.over = false;
        }
        let between = events.last().is_none_or(|e| e.kind == Kind::PeriodEnd);
        self.s.rest = between && !self.s.over;
        for p in 0..ALL {
            if self.s.on[p] {
                self.record_leaving(p);
            }
        }
    }

    /// Plays the periods; false when stopped on the way.
    fn whole(&mut self, input: &MatchInput) -> bool {
        let first = self.play.below(2) as usize;
        if !self.period(input, 1, 45, first) {
            return self.s.abandoned;
        }
        self.half_time(input);
        if !self.period(input, 2, 45, 1 - first) {
            return self.s.abandoned;
        }
        if let Some(tie) = input.tie {
            if tie.rule == Tie::ExtraTimeThenPenalties && self.level(input) {
                for team in 0..2 {
                    // one more change and one more stop, as the laws allow
                    self.s.changes_left[team] += input.squad.extra_time_substitutions;
                    self.s.stops_left[team] += input.squad.extra_time_substitutions;
                }
                self.half_time(input);
                if !self.period(input, 3, 15, first) {
                    return self.s.abandoned;
                }
                self.half_time(input);
                if !self.period(input, 4, 15, 1 - first) {
                    return self.s.abandoned;
                }
            }
            if tie.rule != Tie::BetterRanked && self.level(input) {
                self.shootout();
            }
        }
        true
    }

    /// The team as the last match left it.
    pub fn bench(&self, team: usize) -> Bench {
        let s = &self.s;
        let waiting = s.status[team].iter().enumerate();
        Bench {
            eleven: std::array::from_fn(|slot| {
                let p = team * SIDE + slot;
                s.on[p].then(|| s.who[p] % MAX_SQUAD as u8)
            }),
            waiting: (waiting.filter(|(_, status)| **status == Status::Bench))
                .map(|(i, _)| i as u8)
                .collect(),
            changes: s.changes_left[team],
            stops: s.stops_left[team],
            rest: s.rest,
            over: s.over,
        }
    }

    /// Level on aggregate, in a match that was not abandoned.
    fn level(&self, input: &MatchInput) -> bool {
        let (h, a) = input.tie.map_or((0, 0), |t| t.before);
        !self.s.abandoned && h + self.s.goals[0] == a + self.s.goals[1]
    }

    /// Goals ahead of the opponent, over the whole tie.
    pub(crate) fn lead(&self, input: &MatchInput, team: usize) -> i32 {
        let (h, a) = input.tie.map_or((0, 0), |t| t.before);
        let lead = (h + self.s.goals[0]) as i32 - (a + self.s.goals[1]) as i32;
        if team == 0 { lead } else { -lead }
    }

    pub(crate) fn set_up(&mut self, input: &MatchInput) {
        self.trace.events.clear();
        self.trace.nominal_ends = [0; 4];
        self.play = Dice::new(input.seed, 1);
        self.duel = Dice::new(input.seed, 2);
        self.referee = Dice::new(input.seed, 3);
        self.injury = Dice::new(input.seed, 4);
        self.s = State::new();
        let calm = WeatherEffect {
            control: 1.0,
            long_pass: 1.0,
            ..WeatherEffect::default()
        };
        self.s.weather = match input.weather {
            Weather::Calm => calm,
            Weather::Rain => self.rules.weather.rain,
            Weather::Wind => self.rules.weather.wind,
            Weather::Heat => self.rules.weather.heat,
        };
        self.s.strictness = f32::from(input.strictness.clamp(-100, 100)) / 100.0;
        self.s.stakes = f32::from(input.stakes.min(3));
        self.s.home = !input.neutral;
        if self.s.home {
            self.s.edge[0] = self.rules.duel.home_edge;
        }
        let gap = input.teams[0].level(&self.rules) - input.teams[1].level(&self.rules);
        let lost = (gap - felt_gap(gap, &self.rules)) / 2.0;
        self.s.edge[0] -= lost;
        self.s.edge[1] += lost;
        for (team, side) in input.teams.iter().enumerate() {
            self.s.edge[team] += f32::from(side.spirit) / 100.0;
            self.set_up_team(input, team, side);
        }
        self.check_numbers();
    }

    fn set_up_team(&mut self, input: &MatchInput, team: usize, side: &TeamInput) {
        for (i, p) in side.players.iter().take(MAX_SQUAD).enumerate() {
            self.s.status[team][i] = Status::Bench;
            for position in Position::ALL {
                self.s.levels[team][i][position as usize] =
                    aptitude(&p.attrs, &p.positions, position, &self.rules);
            }
        }
        self.s.orders[team] = side.orders;
        self.s.changes_left[team] = input.squad.substitutions;
        self.s.stops_left[team] = input.squad.windows;
        self.s.next_change[team] = self.rules.bench.first_minute + self.play.between(-4.0, 6.0);
        for slot in 0..SLOTS {
            let p = team * SIDE + slot;
            let place = &side.formation.slots[slot];
            self.s.position[p] = place.position;
            self.s.depth[p] = f32::from(place.depth) / 100.0;
            self.s.side[p] = f32::from(place.side) / 100.0;
            if slot < side.players.len() {
                self.enter(input, p, slot);
            }
        }
        for p in team * SIDE + 1..team * SIDE + SLOTS {
            if !self.s.on[p] {
                self.cover(input, p);
            }
        }
        self.adapt(input, team);
    }

    /// Puts squad member `i` in place `p`.
    pub(crate) fn enter(&mut self, input: &MatchInput, p: usize, i: usize) {
        let team = side_of(p);
        let side = &input.teams[team];
        let player = &side.players[i];
        let role = side.roles[p % SIDE];
        let s = &mut self.s;
        s.status[team][i] = Status::Playing;
        s.on[p] = true;
        s.who[p] = (team * MAX_SQUAD + i) as u8;
        s.skills[p] = self.rules.skills.of(&player.attrs);
        // ten centimetres are worth a point and a half in the air
        s.skills[p].aerial += (f32::from(player.height_cm) - 180.0) * 0.15;
        s.fit[p] = familiarity_factor(player.positions[s.position[p] as usize], &self.rules)
            * (1.0 + f32::from(player.drive) / 100.0);
        s.sound[p] = 1.0;
        s.risk[p] = f32::from(player.risk) / 100.0;
        s.weak[p] = player.weak;
        s.energy[p] = f32::from(player.condition.min(100)) / 100.0;
        s.metres[p] = 0.0;
        s.load[p] = 0.0;
        s.busy[p] = 0;
        s.man[p] = NOBODY;
        let sum = |a: i8, b: i8| f32::from(a.saturating_add(b).clamp(-3, 3));
        s.forward[p] = sum(role.forward, player.orders.forward);
        s.freedom[p] = sum(role.freedom, player.orders.freedom);
        s.long_shots[p] = sum(role.long_shots, player.orders.long_shots);
        s.marking[p] = sum(role.marking, player.orders.marking);
        self.refresh(p);
        let (x, y) = seen_by(team, 20.0 + 25.0 * self.s.depth[p], WIDTH * self.s.side[p]);
        self.s.x[p] = x;
        self.s.y[p] = y;
    }

    /// Empties place `p`.
    pub(crate) fn leave(&mut self, p: usize) {
        self.record_leaving(p);
        let s = &mut self.s;
        s.status[side_of(p)][usize::from(s.who[p]) % MAX_SQUAD] = Status::Gone;
        self.empty(p);
    }

    pub(crate) fn empty(&mut self, p: usize) {
        let s = &mut self.s;
        s.on[p] = false;
        s.who[p] = NOBODY;
        s.x[p] = AWAY;
        s.y[p] = AWAY;
        s.to_x[p] = AWAY;
        s.to_y[p] = AWAY;
        s.speed[p] = 0.0;
        s.top[p] = 0.0;
        s.reach[p] = 0.0;
    }

    fn record_leaving(&mut self, p: usize) {
        let (energy, metres) = (self.s.energy[p], self.s.metres[p]);
        let mut e = self.event(Kind::Leaves, p, None);
        e.value = permille(energy);
        e.quality = (metres / 10.0) as u16;
        self.push(e);
    }

    /// What energy leaves of a player's skills and speed.
    pub(crate) fn refresh(&mut self, p: usize) {
        let (s, r) = (&mut self.s, &self.rules);
        let skills = &s.skills[p];
        let tired = (1.0 - s.energy[p]) * (1.5 - skills.grit / 20.0);
        s.form[p] = s.fit[p] * s.sound[p] * (1.0 - (r.duel.fatigue_loss * tired).min(0.9));
        let legs = 1.0 - (0.5 * r.duel.fatigue_loss * tired).min(0.5);
        s.top[p] = (r.movement.speed_base + r.movement.speed_per_point * skills.speed) * legs;
        s.burst[p] = r.movement.burst_base + r.movement.burst_per_point * skills.burst;
        s.reach[p] = 1.0
            + (skills.intercept * s.form[p] + s.edge[side_of(p)] - 10.0)
                * 0.5
                * r.duel.skill_weight;
        s.reach[p] = s.reach[p].max(0.2);
        s.control[p] = skills.control * s.form[p] + s.edge[side_of(p)];
    }

    /// A skill as it is now: energy, position and home ground included.
    pub(crate) fn skill(&self, p: usize, pick: impl Fn(&Skills) -> f32) -> f32 {
        pick(&self.s.skills[p]) * self.s.form[p] + self.s.edge[side_of(p)]
    }

    /// Log-odds of a gap in skill.
    pub(crate) fn gap(&self, a: f32, b: f32) -> f32 {
        (a - b) * self.rules.duel.skill_weight
    }

    pub(crate) fn event(&self, kind: Kind, actor: usize, other: Option<usize>) -> Event {
        let s = &self.s;
        let from = place(s.x[actor], s.y[actor]);
        Event {
            clock: s.clock.min(u32::from(u16::MAX)) as u16,
            kind,
            flags: 0,
            actor: s.who[actor],
            other: other.map_or(NOBODY, |o| s.who[o]),
            from,
            to: from,
            chance: 0,
            quality: 0,
            value: 0,
        }
    }

    pub(crate) fn push(&mut self, e: Event) {
        self.trace.events.push(e);
    }

    pub(crate) fn note(&mut self, kind: Kind, actor: usize, other: Option<usize>) {
        let e = self.event(kind, actor, other);
        self.push(e);
    }

    /// A line about the match rather than a player, carried by the first name of a squad.
    pub(crate) fn note_match(&mut self, kind: Kind, team: usize, value: u16) {
        let e = Event {
            clock: self.s.clock.min(u32::from(u16::MAX)) as u16,
            kind,
            flags: 0,
            actor: (team * MAX_SQUAD) as u8,
            other: NOBODY,
            from: place(self.s.ball_x, self.s.ball_y),
            to: place(self.s.ball_x, self.s.ball_y),
            chance: 0,
            quality: 0,
            value,
        };
        self.push(e);
    }

    /// Stops the match when a team is down to six (law 3).
    pub(crate) fn check_numbers(&mut self) {
        for team in 0..2 {
            let players = self.s.on[team * SIDE..][..SLOTS].iter().filter(|&&on| on);
            if players.count() < MIN_PLAYERS && !self.s.abandoned {
                self.s.abandoned = true;
                self.note_match(Kind::Abandoned, team, 0);
            }
        }
    }

    /// Minute of play, stoppage time counted from the nominal end.
    pub(crate) fn minute(&self) -> f32 {
        const STARTS: [f32; 5] = [0.0, 0.0, 45.0, 90.0, 105.0];
        STARTS[usize::from(self.s.period)]
            + (self.s.clock - self.s.period_start) as f32 / TICKS_PER_MINUTE as f32
    }

    /// False when the match is stopped before the end of the period.
    fn period(&mut self, input: &MatchInput, number: u16, minutes: u32, first: usize) -> bool {
        if self.s.abandoned || self.s.clock >= self.s.until {
            return false;
        }
        self.s.period = number;
        self.s.period_start = self.s.clock;
        self.s.stoppage = 0.0;
        let nominal = self.s.clock + minutes * TICKS_PER_MINUTE;
        self.trace.nominal_ends[usize::from(number) - 1] = nominal.min(65_535) as u16;
        self.note_match(Kind::PeriodStart, 0, number);
        self.kick_off(input, first);
        let mut end = None;
        while !self.s.abandoned {
            if self.s.clock >= self.s.until {
                return false;
            }
            self.step(input);
            if self.s.clock < nominal {
                continue;
            }
            let end = *end.get_or_insert_with(|| {
                let c = &self.rules.clock;
                let seconds = c.added_base + c.added_share * self.s.stoppage;
                // a referee gives whole minutes
                nominal + (seconds / 60.0 + 0.5) as u32 * TICKS_PER_MINUTE
            });
            // the last attack is left to finish, for twenty seconds at most
            if self.s.clock >= end && (!self.attack_under_way() || self.s.clock > end + 40) {
                break;
            }
        }
        self.note_match(Kind::PeriodEnd, 0, number);
        !self.s.abandoned
    }

    fn attack_under_way(&self) -> bool {
        let (x, _) = seen_by(self.s.team, self.s.ball_x, self.s.ball_y);
        x > 75.0
    }

    fn half_time(&mut self, input: &MatchInput) {
        if self.s.abandoned || self.s.clock >= self.s.until {
            return;
        }
        let after = self.s.clock + 1;
        self.hear(input, after);
        for p in 0..ALL {
            if self.s.on[p] {
                let rest = self.rules.movement.half_time_rest;
                self.s.energy[p] = (self.s.energy[p] + rest).min(1.0);
                self.refresh(p);
            }
        }
        for team in 0..2 {
            self.asked_changes(input, team, true, after);
            self.planned_changes(input, team, true);
            self.adapt(input, team);
        }
    }

    fn step(&mut self, input: &MatchInput) {
        self.s.clock += 1;
        let clock = self.s.clock;
        self.hear(input, clock);
        let team = (clock & 1) as usize;
        if clock & 2 == 0 {
            self.shape(team);
        }
        self.chase(team);
        self.advance();
        self.ball_step(input);
        if clock.is_multiple_of(10) {
            self.look_around(((clock / 10) & 1) as usize);
        }
        if clock.is_multiple_of(4) && self.s.team != ((clock / 4) & 1) as usize {
            self.pick_men(1 - self.s.team);
        }
        if clock.is_multiple_of(20) {
            self.spend_energy();
        }
        // never while a pass is in the air: its giver and receiver must still be there
        if clock >= self.s.strains_at && !matches!(self.s.ball, Ball::Flight(_)) {
            self.s.strains_at = clock + TICKS_PER_MINUTE;
            self.strains(input);
        }
        if clock.is_multiple_of(5 * TICKS_PER_MINUTE) {
            self.adapt(input, 0);
            self.adapt(input, 1);
        }
    }

    fn spend_energy(&mut self) {
        let effort = 1.0 + self.s.weather.effort;
        for p in 0..ALL {
            if !self.s.on[p] {
                continue;
            }
            let stamina = 0.5 + self.s.skills[p].stamina / 20.0;
            let r = &self.rules.movement;
            let pressing = 1.0 + r.press_cost * self.s.plan[side_of(p)].pressing;
            let cost = self.s.load[p] / 1000.0 * r.energy_per_km * effort * pressing;
            self.s.energy[p] = (self.s.energy[p] - cost / stamina).max(0.05);
            self.s.load[p] = 0.0;
            self.refresh(p);
        }
    }

    /// Moves the orders with the score, the time left and the players left.
    pub(crate) fn adapt(&mut self, input: &MatchInput, team: usize) {
        let orders = self.s.orders[team];
        let lead = self.lead(input, team);
        let minute = self.minute();
        let chase = self.rules.bench.chase_minute;
        let mut push = 0.0f32;
        if minute >= chase {
            let late = if minute >= chase + 18.0 { 2.0 } else { 1.0 };
            push = match lead {
                ..=-1 => late,
                0 => 0.0,
                1 => 1.0 - late,
                _ => -1.0,
            };
        }
        let count = |t: usize| {
            self.s.on[t * SIDE..][..SLOTS]
                .iter()
                .filter(|&&on| on)
                .count()
        };
        let (own, theirs) = (count(team) as f32, count(1 - team) as f32);
        // well ahead, a team manages its lead
        if lead >= 3 {
            push = push.min(-1.5);
        }
        push *= self.rules.bench.chase_push;
        push += ((own - theirs) * 0.5).clamp(-1.0, 0.5);
        let step = |order: i8, moved: f32| (f32::from(order.clamp(-2, 2)) + moved).clamp(-3.0, 3.0);
        self.s.plan[team] = Plan {
            height: step(orders.height, push),
            pressing: step(orders.pressing, push * 0.5),
            width: step(orders.width, 0.0),
            tempo: step(orders.tempo, push * 0.5),
            directness: step(orders.directness, push.max(0.0) * 0.5),
        };
    }

    /// Player of `team` nearest to a place, with his distance.
    pub(crate) fn nearest(&self, team: usize, x: f32, y: f32, skip: Option<usize>) -> (usize, f32) {
        let base = team * SIDE;
        let mut squares = [0.0f32; SIDE];
        for (i, square) in squares.iter_mut().enumerate() {
            let (dx, dy) = (self.s.x[base + i] - x, self.s.y[base + i] - y);
            *square = dx * dx + dy * dy;
        }
        if let Some(p) = skip.filter(|&p| side_of(p) == team) {
            squares[p - base] = f32::MAX;
        }
        let mut best = 0;
        for i in 1..SIDE {
            if squares[i] < squares[best] {
                best = i;
            }
        }
        (base + best, squares[best].sqrt())
    }
}

/// Half-metres on the pitch.
pub(crate) fn place(x: f32, y: f32) -> (u8, u8) {
    (
        (x.clamp(0.0, LENGTH) * 2.0) as u8,
        (y.clamp(0.0, WIDTH) * 2.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_is_positive_and_increasing() {
        assert_eq!(grow(0.0), 1.0);
        let mut last = 0.0;
        for i in -70..70 {
            let g = grow(i as f32 / 10.0);
            assert!(g > last, "{i}");
            last = g;
        }
        assert!((shift(0.3, 0.0) - 0.3).abs() < 1e-6);
        assert!(shift(0.3, 1.0) > 0.3 && shift(0.3, -1.0) < 0.3);
        assert!(shift(0.3, 50.0) < 1.0 && shift(0.3, -50.0) > 0.0);
        assert!((odds_of(0.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_place_seen_by_the_away_team_is_turned_round() {
        assert_eq!(seen_by(0, 10.0, 8.0), (10.0, 8.0));
        assert_eq!(seen_by(1, 10.0, 8.0), (95.0, 60.0));
        let (x, y) = seen_by(1, 10.0, 8.0);
        assert_eq!(seen_by(1, x, y), (10.0, 8.0));
    }
}
