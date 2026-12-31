//! The ball in play: the carrier's choice, passes, first touches, challenges, loose balls.

use ofm_rules::InjuryCause;

use crate::engine::{
    AREA_HALF_WIDTH, Ball, Engine, Flight, LENGTH, MIDDLE, PENALTY_AREA, SIDE, SLOTS, TICK, WIDTH,
    distance, odds_of, permille, place, seen_by, shift, side_of,
};
use crate::input::MatchInput;
use crate::trace::{ChallengeEnd, Kind, pass, shot};

/// What a carrier can do.
#[derive(Clone, Copy, Debug)]
enum Action {
    Shoot,
    Pass {
        to: usize,
        aim: (f32, f32),
        flags: u8,
        /// Odds that the pass is well given and tamed, opponents aside.
        odds: f32,
        /// Odds of completion.
        chance: f32,
    },
    Carry((f32, f32)),
    Cross,
    Clear,
}

/// Opponents on the way of a pass.
struct Lane {
    /// Odds that each opponent cuts it.
    risks: [f32; SIDE],
    /// Share of the way at which he does.
    at: [f32; SIDE],
}

impl Lane {
    fn open(&self) -> f32 {
        self.risks
            .iter()
            .fold(1.0, |open, risk| open * (1.0 - risk))
    }
}

/// Metres from the touchline within which a ball easily runs out.
const TOUCH: f32 = 18.0;

impl Engine {
    pub(crate) fn ball_step(&mut self, input: &MatchInput) {
        match self.s.ball {
            Ball::Held => self.held(input),
            Ball::Flight(f) => {
                if self.s.clock >= f.until {
                    self.arrive(input, f);
                } else {
                    let share = (self.s.clock - f.since) as f32 / (f.until - f.since) as f32;
                    self.s.ball_x = f.start.0 + (f.end.0 - f.start.0) * share;
                    self.s.ball_y = f.start.1 + (f.end.1 - f.start.1) * share;
                }
            }
            Ball::Loose => self.loose(),
        }
    }

    /// The ball is now at the feet of `p`.
    pub(crate) fn gain(&mut self, p: usize) {
        let s = &mut self.s;
        s.ball = Ball::Held;
        s.carrier = p;
        s.team = side_of(p);
        s.last_touch = p;
        s.ball_x = s.x[p].clamp(0.0, LENGTH);
        s.ball_y = s.y[p].clamp(0.0, WIDTH);
        s.restart = None;
        self.look_again(p);
    }

    /// Sets when the carrier decides next: sooner under pressure and with a high tempo.
    fn look_again(&mut self, p: usize) {
        let c = &self.rules.choice;
        let tempo = 1.0 - c.tempo_step * self.s.plan[side_of(p)].tempo;
        let hurry = 1.0 - 0.4 * self.s.pressure;
        let ticks = c.look_ticks * tempo * hurry * self.play.between(0.5, 1.5);
        // alone in front of the goalkeeper, he does not wait for the defenders
        let alone = seen_by(side_of(p), self.s.x[p], 0.0).0 > self.last_defender(side_of(p));
        let ticks = if alone { 1.0 } else { ticks };
        self.s.decide_at = self.s.clock + (ticks + 0.5).max(1.0) as u32;
    }

    /// How far up the last outfield opponent of `team` stands, as it sees the pitch, half-way line
    /// at least: beyond, only the goalkeeper is left.
    fn last_defender(&self, team: usize) -> f32 {
        let base = (1 - team) * SIDE;
        let mut last = LENGTH / 2.0;
        for q in base + 1..base + SLOTS {
            if self.s.on[q] {
                last = last.max(seen_by(team, self.s.x[q], 0.0).0);
            }
        }
        last
    }

    /// The ball runs loose around a place, last touched by `by`.
    pub(crate) fn drop_ball(&mut self, by: usize, x: f32, y: f32) {
        self.s.ball = Ball::Loose;
        self.s.last_touch = by;
        self.s.ball_x = x.clamp(0.5, LENGTH - 0.5);
        self.s.ball_y = y.clamp(0.5, WIDTH - 0.5);
    }

    fn held(&mut self, input: &MatchInput) {
        let c = self.s.carrier;
        let (x, y) = (self.s.x[c], self.s.y[c]);
        (self.s.ball_x, self.s.ball_y) = (x, y);
        if let Some(kind) = self.s.restart {
            if self.s.clock < self.s.decide_at {
                return;
            }
            if kind == Kind::Corner {
                self.corner(input, c);
            } else {
                self.decide(input, c);
            }
            return;
        }
        let team = side_of(c);
        let base = (1 - team) * SIDE;
        let (mut rival, mut near) = (base, f32::MAX);
        for q in base..base + SLOTS {
            if self.s.busy[q] <= self.s.clock {
                let d = distance(self.s.x[q] - x, self.s.y[q] - y);
                if d < near {
                    (rival, near) = (q, d);
                }
            }
        }
        self.s.pressure = ((5.0 - near) / 4.0).clamp(0.0, 1.0);
        self.s.marker = rival;
        let in_hands = c.is_multiple_of(SIDE) && seen_by(team, x, y).0 < PENALTY_AREA;
        // an opponent set in his way holds the carrier up: he must beat him to run on
        let (rx, ry) = (self.s.x[rival] - x, self.s.y[rival] - y);
        let ahead = rx * (self.s.to_x[c] - x) + ry * (self.s.to_y[c] - y) > 0.0;
        let faced = ahead && near < self.rules.challenge.hold_up;
        let run = if seen_by(team, x, y).0 > self.last_defender(team) {
            self.rules.movement.clear_run
        } else {
            self.rules.movement.with_ball
        };
        self.s.effort[c] = run * if faced { 0.3 } else { 1.0 };
        if near < self.rules.challenge.range && !in_hands && self.challenge(input, rival, c, faced)
        {
            return;
        }
        if self.s.clock >= self.s.decide_at {
            self.decide(input, c);
        }
    }

    /// `d` may challenge the carrier; true when the carrier no longer has the ball.
    fn challenge(&mut self, input: &MatchInput, d: usize, c: usize, faced: bool) -> bool {
        let r = self.rules.challenge;
        let ref_rules = self.rules.referee;
        let booked = self.booked(d);
        let care = if booked {
            1.0 - ref_rules.booked_care
        } else {
            1.0
        };
        let aggression = self.s.skills[d].aggression - 10.0;
        let pressing = self.s.plan[side_of(d)].pressing;
        let duty = 1.0 - (1.0 - r.forwards) * self.s.depth[d];
        let willing = r.rate
            * (1.0 + r.rate_step * pressing)
            * (1.0 + ref_rules.aggression * 0.5 * aggression)
            * care
            * duty
            * duty
            * if faced { r.take_on } else { 1.0 };
        self.s.busy[d] = self.s.clock + 2;
        if !self.duel.happens(willing) {
            return false;
        }
        let tackle = self.skill(d, |s| s.tackle);
        let keep = self.skill(c, |s| s.dribble.max(s.shield));
        let edge = self.gap(tackle, keep);
        let win = shift(r.win, edge);
        let mut e = self.event(Kind::Challenge(ChallengeEnd::Beaten), d, Some(c));
        e.chance = permille(win);
        // the carrier is hurt more often than the tackler
        let (his, own) = (0.7 * self.s.risk[c], 0.3 * self.s.risk[d]);
        let hurt = (self.injury).happens(self.rules.injury.challenge * (his + own));
        let foul = self.foul_odds(d, c, edge) * care.max(0.6);
        if self.referee.happens(foul) {
            e.kind = Kind::Challenge(ChallengeEnd::Foul);
            self.push(e);
            self.foul(input, d, c);
            return true;
        }
        let mut lost = true;
        if self.duel.happens(win) {
            if self.duel.happens(r.loose) {
                e.kind = Kind::Challenge(ChallengeEnd::Loose);
                self.push(e);
                let (x, y) = (self.s.x[c], self.s.y[c]);
                if self.duel.happens(r.out) && self.near_border(x, y) {
                    self.over_the_border(input, d, x, y);
                } else {
                    let (dx, dy) = (self.play.between(-4.0, 4.0), self.play.between(-4.0, 4.0));
                    self.drop_ball(d, x + dx, y + dy);
                }
            } else {
                e.kind = Kind::Challenge(ChallengeEnd::Won);
                self.push(e);
                self.gain(d);
            }
        } else {
            self.push(e);
            self.s.busy[d] = self.s.clock + r.beaten_ticks as u32;
            lost = false;
        }
        if hurt {
            let carrier = self.injury.happens(his / (his + own));
            self.hurt(input, if carrier { c } else { d }, InjuryCause::Contact);
            // nothing more is played once a team is too short of players
            lost |= self.s.abandoned || !matches!(self.s.ball, Ball::Held) || self.s.carrier != c;
        }
        lost
    }

    fn near_border(&self, x: f32, y: f32) -> bool {
        y < TOUCH || y > WIDTH - TOUCH || !(8.0..=LENGTH - 8.0).contains(&x)
    }

    /// Value of having the ball at a place, seen by the team that has it.
    pub(crate) fn value(&self, x: f32, y: f32) -> f32 {
        let c = &self.rules.choice;
        let (dx, dy) = (LENGTH - x, y - MIDDLE);
        let near = (dx * dx + dy * dy) / (c.value_radius * c.value_radius);
        let along = x / LENGTH;
        c.value_base + c.value_advance * along * along + c.value_goal / (1.0 + near)
    }

    /// Those who may cut a pass of `c`.
    fn lane(&self, c: usize, from: (f32, f32), to: (f32, f32), speed: f32) -> Lane {
        let r = &self.rules.pass;
        let s = &self.s;
        let base = (1 - side_of(c)) * SIDE;
        let given = self.skill(c, |s| s.pass);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let square = dx * dx + dy * dy + 1e-3;
        let time = square.sqrt() / speed;
        let mut lane = Lane {
            risks: [0.0; SIDE],
            at: [0.0; SIDE],
        };
        for k in 0..SIDE {
            let (px, py) = (s.x[base + k] - from.0, s.y[base + k] - from.1);
            let at = ((px * dx + py * dy) / square).clamp(0.0, 1.0);
            let (ex, ey) = (px - at * dx, py - at * dy);
            let d = (ex * ex + ey * ey).sqrt();
            // half a second to react
            let reach = (r.reach + r.reach_speed * (at * time - 0.5).max(0.0)) * s.reach[base + k];
            let read = self.skill(base + k, |s| s.intercept) - given;
            let cut = r.cut * (1.0 + r.precision * read).clamp(0.4, 1.6);
            lane.risks[k] = (((reach - d) / (reach + 0.5)).clamp(0.0, 1.0) * cut).min(1.0);
            lane.at[k] = at;
        }
        lane
    }

    /// Odds that a pass of this length is well given, opponents aside.
    fn given(&self, c: usize, length: f32, high: bool) -> f32 {
        let r = &self.rules.pass;
        let skill = self.gap(self.skill(c, |s| s.pass), 10.0);
        let pressed = if self.s.restart.is_some() {
            0.0
        } else {
            r.ease_pressure * self.s.pressure
        };
        let z = if high {
            (r.long_ease - r.long_ease_per_metre * length) * self.s.weather.long_pass
        } else {
            r.ease - r.ease_per_metre * length
        };
        odds_of(z + skill - pressed)
    }

    /// Odds of a clean first touch with the nearest opponent `rival` metres away.
    fn tamed(&self, p: usize, rival: f32) -> f32 {
        let r = &self.rules.pass;
        let skill = self.gap(self.skill(p, |s| s.control), 10.0);
        let pressed = r.control_pressure * ((4.0 - rival) / 3.0).clamp(0.0, 1.0);
        odds_of((r.control + skill - pressed) * self.s.weather.control)
    }

    /// Defenders between a place and the goal: 1 for one man right in the way.
    pub(crate) fn crowd(&self, team: usize, x: f32, y: f32) -> f32 {
        let base = (1 - team) * SIDE;
        let (dx, dy) = (LENGTH - x, MIDDLE - y);
        let square = dx * dx + dy * dy + 1e-3;
        let mut crowd = 0.0;
        for q in base + 1..base + SLOTS {
            let (qx, qy) = seen_by(team, self.s.x[q], self.s.y[q]);
            let (px, py) = (qx - x, qy - y);
            let at = (px * dx + py * dy) / square;
            if at > 0.0 && at < 1.0 {
                let away = distance(px - at * dx, py - at * dy);
                // the goal fills more of the view, hence of the way, close to it
                let width = 1.0 + 1.5 * at;
                crowd += (1.0 - away / width).max(0.0);
            }
        }
        crowd
    }

    fn decide(&mut self, input: &MatchInput, c: usize) {
        let action = self.choose(c);
        let restart = self.s.restart.take();
        match action {
            Action::Shoot => {
                let (x, y) = seen_by(side_of(c), self.s.x[c], self.s.y[c]);
                self.shoot(input, c, x, y, 0);
            }
            Action::Pass {
                to,
                aim,
                flags,
                odds,
                chance,
            } => self.give(c, to, aim, flags, odds, chance, restart),
            Action::Carry(aim) => {
                self.s.to_x[c] = aim.0;
                self.s.to_y[c] = aim.1;
                self.s.effort[c] = self.rules.movement.with_ball;
                let tempo = 1.0 - self.rules.choice.tempo_step * self.s.plan[side_of(c)].tempo;
                let run = (2 + self.play.below(3)) as f32 * tempo;
                self.s.decide_at = self.s.clock + (run + 0.5).max(1.0) as u32;
            }
            Action::Cross => self.cross(input, c, 0),
            Action::Clear => {
                self.note(Kind::Clearance, c, None);
                let (x, y) = seen_by(side_of(c), self.s.x[c], self.s.y[c]);
                let far = self.rules.pass.clearance * self.play.between(0.5, 1.2);
                let wide = self.play.between(-40.0, 40.0);
                self.send_away(input, c, x + far, y + wide);
            }
        }
    }

    /// Kicks the ball to a place seen by the kicker's team, in play or out of it.
    pub(crate) fn send_away(&mut self, input: &MatchInput, by: usize, x: f32, y: f32) {
        let (x, y) = seen_by(side_of(by), x, y);
        if (0.0..=LENGTH).contains(&x) && (0.0..=WIDTH).contains(&y) {
            self.drop_ball(by, x, y);
        } else {
            self.over_the_border(input, by, x, y);
        }
    }

    fn choose(&mut self, c: usize) -> Action {
        let rules = self.rules.choice;
        let team = side_of(c);
        let keeper = c.is_multiple_of(SIDE);
        let restart = self.s.restart.is_some();
        let from = (self.s.x[c], self.s.y[c]);
        let (x, y) = seen_by(team, from.0, from.1);
        let plan = self.s.plan[team];
        let judgement = self.skill(c, |s| s.choose);
        let vision = self.skill(c, |s| s.vision) / 20.0;
        let hurry = 1.0 + rules.tempo_noise * plan.tempo;
        let noise = (rules.noise - rules.noise_step * (judgement - 10.0)).max(0.02) * hurry;
        let mut best = (f32::MIN, Action::Clear);
        let mut offer = |engine: &mut Engine, worth: f32, action: Action| {
            let seen = worth + worth.abs() * noise * engine.play.between(-1.0, 1.0);
            if seen > best.0 {
                best = (seen, action);
            }
            best.0
        };
        let mut floor = f32::MIN;
        let last = self.last_defender(team);
        // worth of having the ball there, with nobody but the goalkeeper ahead if it is so
        let ahead_of_all = |worth: f32, x: f32| {
            let clear = rules.clear_run * ((x - last) / 4.0).clamp(0.0, 1.0);
            worth.max(clear)
        };

        let to_goal = distance(LENGTH - x, y - MIDDLE);
        if !keeper && !restart && to_goal < rules.shot_range {
            let crowd = self.crowd(team, x, y);
            let quality = self.shot_quality(x, y, false, self.s.pressure, crowd);
            let mut worth = quality * rules.shot_bias;
            if to_goal > 18.0 {
                worth *= (1.0 + rules.long_shot_step * self.s.long_shots[c]).max(0.1);
            }
            floor = offer(self, worth, Action::Shoot);
        }

        // weighed first: they set the bar for the passes
        if !keeper && !restart {
            for turn in [-0.7f32, 0.0, 0.7] {
                // forwards, or aslant, a little towards the goal near it
                let inwards = (MIDDLE - y) * 0.02 * (x / LENGTH);
                let (dx, dy) = (1.0 - turn.abs() * 0.5, turn + inwards);
                let reach = 7.0 / distance(dx, dy);
                let (ax, ay) = (x + dx * reach, y + dy * reach);
                if ax > LENGTH - 1.0 || !(1.0..=WIDTH - 1.0).contains(&ay) {
                    continue;
                }
                let aim = seen_by(team, ax, ay);
                let half = ((from.0 + aim.0) / 2.0, (from.1 + aim.1) / 2.0);
                let space = self.nearest(1 - team, half.0, half.1, None).1;
                let dribble = self.gap(self.skill(c, |s| s.dribble), 10.0);
                let keep = shift(
                    (rules.carry_odds + rules.carry_space * space).clamp(0.05, 0.97),
                    dribble,
                );
                let room = 1.0 - rules.crowded * (1.0 - space / 6.0).max(0.0);
                let worth = keep * ahead_of_all(self.value(ax, ay), ax) * room
                    - (1.0 - keep) * self.value(LENGTH - ax, WIDTH - ay) * rules.caution;
                floor = offer(self, worth * rules.carry_bias, Action::Carry(aim));
            }
        }
        let m = self.receivers(c, noise);
        let base = team * SIDE;
        // the best looking first: once the ceiling is under the bar, no other can win
        let mut left = m.ceiling;
        loop {
            let mut j = 0;
            for i in 1..SIDE {
                if left[i] > left[j] {
                    j = i;
                }
            }
            if left[j] <= floor {
                break;
            }
            left[j] = f32::MIN;
            let (aim, lost) = ((m.aim_x[j], m.aim_y[j]), m.lost[j]);
            let speed = self.pass_speed(m.length[j]);
            let chance = m.odds[j] * self.lane(c, from, aim, speed).open();
            let pass = Action::Pass {
                to: base + j,
                aim,
                flags: 0,
                odds: m.odds[j],
                chance,
            };
            floor = offer(self, chance * m.worth[j] - (1.0 - chance) * lost, pass);
            let ahead = self.rules.pass.through_lead;
            let (ax, ay) = seen_by(team, aim.0, aim.1);
            if self.s.running[base + j] > 0.0
                && m.gain[j] > 0.0
                && ax + ahead < LENGTH - 6.0
                && self.play.happens(vision)
            {
                let j = base + j;
                let aim = seen_by(team, ax + ahead, ay);
                let length = distance(aim.0 - from.0, aim.1 - from.1);
                let time =
                    distance(aim.0 - self.s.x[j], aim.1 - self.s.y[j]) / (self.s.top[j] + 0.1);
                let (q, gap) = self.nearest(1 - team, aim.0, aim.1, None);
                let race = shift(0.5, (gap / (self.s.top[q] + 0.1) - time) * 2.0);
                let odds = self.given(c, length, false) * race;
                let speed = self.pass_speed(length);
                let chance = odds * self.lane(c, from, aim, speed).open();
                let direct = 1.0 + rules.direct_step * plan.directness * (length / 25.0).min(1.5);
                let worth = ahead_of_all(self.value(ax + ahead, ay), ax + ahead) * direct.max(0.1);
                let pass = Action::Pass {
                    to: j,
                    aim,
                    flags: pass::THROUGH,
                    odds,
                    chance,
                };
                floor = offer(self, chance * worth - (1.0 - chance) * lost, pass);
            }
        }
        let bias = (rules.long_bias + rules.direct_step * plan.directness).max(0.05);
        for j in 0..SLOTS {
            if !Engine::in_the_air(m.length[j]) {
                continue;
            }
            let odds = self.given(c, m.length[j], true);
            let worth =
                |chance: f32| (chance * m.worth[j] - (1.0 - chance) * m.lost[j] * 0.6) * bias;
            let ceiling = worth(odds);
            if ceiling + ceiling.abs() * noise <= floor {
                continue;
            }
            let to = base + j;
            let contest = if m.rival[j] < 4.0 {
                1.0 - shift(
                    self.rules.challenge.aerial_defender,
                    -self.gap(self.skill(to, |s| s.aerial), 10.0),
                )
            } else {
                m.tamed[j]
            };
            let chance = odds * contest;
            let pass = Action::Pass {
                to,
                aim: (m.aim_x[j], m.aim_y[j]),
                flags: pass::HIGH,
                odds,
                chance,
            };
            floor = offer(self, worth(chance), pass);
        }
        if restart {
            return best.1;
        }

        if !keeper && x > 74.0 && (y - MIDDLE).abs() > 15.0 {
            let mut targets = 0.0;
            for j in team * SIDE + 1..team * SIDE + SLOTS {
                let (jx, jy) = seen_by(team, self.s.x[j], self.s.y[j]);
                if j != c && jx > 86.0 && (jy - MIDDLE).abs() < 16.0 {
                    targets += 1.0;
                }
            }
            if targets > 0.0 {
                let worth = rules.cross_value * (1.0 + 0.25 * targets);
                floor = offer(self, worth, Action::Cross);
            }
        }
        // under pressure near his goal, anywhere is better than here
        if x < 30.0 && self.s.pressure > 0.4 {
            offer(self, -rules.clear_cost * x / 30.0, Action::Clear);
        } else if floor == f32::MIN {
            return Action::Clear;
        }
        best.1
    }

    fn pass_speed(&self, length: f32) -> f32 {
        self.rules.pass.speed_base + self.rules.pass.speed_per_metre * length
    }

    #[allow(clippy::too_many_arguments)] // the fields of `Action::Pass`, and where it comes from
    fn give(
        &mut self,
        c: usize,
        to: usize,
        aim: (f32, f32),
        flags: u8,
        odds: f32,
        chance: f32,
        restart: Option<Kind>,
    ) {
        let team = side_of(c);
        let start = (self.s.x[c], self.s.y[c]);
        let length = distance(aim.0 - start.0, aim.1 - start.1);
        let high = flags & pass::HIGH != 0;
        let speed = if high {
            self.rules.pass.long_speed
        } else {
            self.pass_speed(length)
        };
        let (receiver, _) = seen_by(team, self.s.x[to], self.s.y[to]);
        // law 11 spares these three, not the free kick
        let spared = matches!(restart, Some(Kind::GoalKick | Kind::ThrowIn | Kind::Corner));
        let offside = !spared && receiver > self.offside_line(team) + 0.1;
        let mut cut = None;
        if !high {
            let lane = self.lane(c, start, aim, speed);
            for k in 0..SIDE {
                if self.duel.happens(lane.risks[k]) && cut.is_none_or(|(at, _, _)| lane.at[k] < at)
                {
                    cut = Some((lane.at[k], (1 - team) * SIDE + k, lane.risks[k]));
                }
            }
        }
        let mut end = aim;
        let well_given = self.play.happens(odds);
        if let Some((at, _, _)) = cut {
            end = (
                start.0 + (aim.0 - start.0) * at,
                start.1 + (aim.1 - start.1) * at,
            );
        } else if !well_given {
            let error = 2.0 + length * self.rules.pass.error;
            end.0 += self.play.between(-error, error);
            end.1 += self.play.between(-error, error);
            // along the touchline, a poor pass often runs out
            let near = end.1.min(WIDTH - end.1);
            if near < TOUCH && self.play.happens(self.rules.pass.out) {
                end.1 = if end.1 < MIDDLE { -0.5 } else { WIDTH + 0.5 };
            }
        }
        let ticks = (distance(end.0 - start.0, end.1 - start.1) / speed / TICK + 0.5) as u32;
        self.s.ball = Ball::Flight(Flight {
            from: c,
            to,
            cut_by: cut.map(|(_, q, _)| q),
            start,
            end,
            since: self.s.clock,
            until: self.s.clock + ticks.max(1),
            well_given,
            offside,
            flags,
            chance,
            cut_chance: cut.map_or(0.0, |(_, _, risk)| risk),
        });
    }

    fn arrive(&mut self, input: &MatchInput, f: Flight) {
        let team = side_of(f.from);
        let mut e = self.event(Kind::Pass, f.from, Some(f.to));
        e.flags = f.flags;
        e.from = place(f.start.0, f.start.1);
        e.to = place(f.end.0, f.end.1);
        e.chance = permille(f.chance);
        self.s.last_touch = f.from;
        if !self.s.on[f.to] {
            // the receiver left the pitch meanwhile
            self.push(e);
            self.drop_ball(f.from, f.end.0, f.end.1);
            return;
        }
        if f.offside && f.cut_by.is_none() && f.well_given {
            self.push(e);
            self.note(Kind::Offside, f.to, None);
            let (x, y) = (self.s.x[f.to], self.s.y[f.to]);
            self.restart(input, Kind::FreeKick, 1 - team, x, y);
            return;
        }
        if let Some(q) = f.cut_by.filter(|&q| self.s.on[q]) {
            self.push(e);
            (self.s.x[q], self.s.y[q]) = f.end;
            let mut cut = self.event(Kind::Interception, q, Some(f.from));
            cut.chance = permille(f.cut_chance);
            self.push(cut);
            if self.duel.happens(self.rules.challenge.out) && self.near_border(f.end.0, f.end.1) {
                self.over_the_border(input, q, f.end.0, f.end.1);
            } else {
                self.gain(q);
            }
            return;
        }
        if !(0.0..=LENGTH).contains(&f.end.0) || !(0.0..=WIDTH).contains(&f.end.1) {
            self.push(e);
            self.over_the_border(input, f.from, f.end.0, f.end.1);
            return;
        }
        if !f.well_given {
            self.push(e);
            self.drop_ball(f.from, f.end.0, f.end.1);
            return;
        }
        (self.s.ball_x, self.s.ball_y) = f.end;
        if f.flags & pass::HIGH != 0 {
            let (rival, near) = self.nearest(1 - team, f.end.0, f.end.1, None);
            if near < self.rules.challenge.aerial_range && rival % SIDE != 0 {
                self.aerial(input, f, e, rival);
                return;
            }
            // a high ball in space still has to be tamed
            let tamed = self.tamed(f.to, near);
            if !self.duel.happens(tamed) {
                self.push(e);
                self.miscontrol(f.to);
                return;
            }
        }
        e.flags |= pass::COMPLETE;
        self.push(e);
        // he meets the ball: his run ends where it lands, a stride away at most
        self.meet(f.to, f.end);
        self.gain(f.to);
    }

    /// Brings the receiver to the ball: he ran for it while it was in the air.
    fn meet(&mut self, p: usize, (x, y): (f32, f32)) {
        self.s.x[p] = x;
        self.s.y[p] = y;
    }

    fn miscontrol(&mut self, p: usize) {
        self.note(Kind::Miscontrol, p, None);
        let (x, y) = (self.s.ball_x, self.s.ball_y);
        let (dx, dy) = (self.play.between(-3.5, 3.5), self.play.between(-3.5, 3.5));
        self.drop_ball(p, x + dx, y + dy);
    }

    /// A high ball disputed in the open.
    fn aerial(&mut self, input: &MatchInput, f: Flight, mut e: crate::trace::Event, rival: usize) {
        let jump = |engine: &Engine, p: usize| engine.skill(p, |s| s.aerial);
        let edge = self.gap(jump(self, rival), jump(self, f.to));
        let defended = shift(self.rules.challenge.aerial_defender, edge);
        if self.referee.happens(self.rules.challenge.aerial_foul) {
            self.push(e);
            let (offender, victim) = if self.referee.happens(0.5) {
                (rival, f.to)
            } else {
                (f.to, rival)
            };
            self.foul(input, offender, victim);
            return;
        }
        let (winner, loser, odds) = if self.duel.happens(defended) {
            (rival, f.to, defended)
        } else {
            (f.to, rival, 1.0 - defended)
        };
        if winner == f.to {
            e.flags |= pass::COMPLETE;
        }
        self.push(e);
        self.meet(winner, f.end);
        let mut won = self.event(Kind::Aerial, winner, Some(loser));
        won.chance = permille(odds);
        self.push(won);
        if self.duel.happens(self.rules.challenge.aerial_kept) {
            self.gain(winner);
        } else {
            // headed on, more or less the right way
            let (x, y) = seen_by(side_of(winner), f.end.0, f.end.1);
            let on = self.play.between(2.0, 14.0);
            let wide = self.play.between(-9.0, 9.0);
            self.send_away(input, winner, x + on, y + wide);
        }
    }

    fn loose(&mut self) {
        let (x, y) = (self.s.ball_x, self.s.ball_y);
        let (h, dh) = self.nearest(0, x, y, None);
        let (a, da) = self.nearest(1, x, y, None);
        const PICK: f32 = 1.5;
        let first = if dh <= PICK && da <= PICK {
            let quick = |engine: &Engine, p: usize| engine.skill(p, |s| 0.5 * (s.burst + s.shield));
            let odds = shift(0.5, self.gap(quick(self, h), quick(self, a)));
            if self.duel.happens(odds) { h } else { a }
        } else if dh <= PICK {
            h
        } else if da <= PICK {
            a
        } else {
            return;
        };
        let last = self.s.last_touch;
        let last = Some(last).filter(|&l| self.s.on[l] && l != first);
        self.note(Kind::Recovery, first, last);
        self.gain(first);
    }

    pub(crate) fn in_own_area(&self, team: usize, x: f32, y: f32) -> bool {
        let (x, y) = seen_by(team, x, y);
        x < PENALTY_AREA && (y - MIDDLE).abs() < AREA_HALF_WIDTH
    }

    pub(crate) fn cross(&mut self, input: &MatchInput, c: usize, set_piece: u8) {
        let r = self.rules.cross;
        let team = side_of(c);
        let skill = if set_piece == 0 {
            self.skill(c, |s| s.pass)
        } else {
            self.skill(c, |s| s.set_piece)
        };
        let base = if set_piece == 0 {
            r.delivery
        } else {
            r.corner_delivery
        };
        let pressed = if set_piece == 0 { self.s.pressure } else { 0.0 };
        let delivered = shift(base, self.gap(skill, 10.0) - pressed) * self.s.weather.long_pass;
        let mut e = self.event(Kind::Pass, c, None);
        e.flags = pass::HIGH | pass::CROSS | set_piece;
        let depth = self.play.between(r.near, r.far);
        let wide = self.play.between(-7.0, 7.0);
        let spot = (LENGTH - depth, MIDDLE + wide);
        let (ax, ay) = seen_by(team, spot.0, spot.1);
        e.to = place(ax, ay);
        e.chance = permille(delivered);
        self.s.last_touch = c;
        self.s.clock += 2; // in the air
        if !self.play.happens(delivered) {
            self.push(e);
            let (q, _) = self.nearest(1 - team, ax, ay, Some((1 - team) * SIDE));
            if self.duel.happens(r.cleared_out) {
                let (x, y) = (if team == 0 { LENGTH + 1.0 } else { -1.0 }, self.s.y[c]);
                self.over_the_border(input, q, x, y);
            } else {
                self.note(Kind::Clearance, q, None);
                self.cleared(input, q);
            }
            return;
        }
        let keeper = (1 - team) * SIDE;
        let claim = shift(r.claim, self.gap(self.skill(keeper, |s| s.claim), 10.0));
        if self.s.on[keeper] && self.duel.happens(claim) {
            self.push(e);
            let mut caught = self.event(Kind::Interception, keeper, Some(c));
            caught.chance = permille(claim);
            self.push(caught);
            self.gain(keeper);
            return;
        }
        let Some(attacker) = self.header_of(team, c, set_piece != 0) else {
            self.push(e);
            self.drop_ball(c, ax, ay);
            return;
        };
        let defender = self
            .header_of(1 - team, usize::MAX, set_piece != 0)
            .unwrap_or(keeper);
        e.other = self.s.who[attacker];
        let jump = |engine: &Engine, p: usize| engine.skill(p, |s| s.aerial);
        let edge = self.gap(jump(self, defender), jump(self, attacker));
        let defended = shift(self.rules.challenge.aerial_defender, edge);
        if self.referee.happens(self.rules.challenge.aerial_foul) {
            // a push by an attacker, nearly always
            self.push(e);
            let (offender, victim) = if self.referee.happens(0.9) {
                (attacker, defender)
            } else {
                (defender, attacker)
            };
            self.foul(input, offender, victim);
            return;
        }
        self.meet(attacker, (ax, ay));
        if self.duel.happens(defended) {
            self.push(e);
            self.meet(defender, (ax, ay));
            let mut won = self.event(Kind::Aerial, defender, Some(attacker));
            won.chance = permille(defended);
            self.push(won);
            self.note(Kind::Clearance, defender, None);
            if self.duel.happens(r.cleared_out) {
                let y = self.s.y[defender];
                let x = if team == 0 { LENGTH + 1.0 } else { -1.0 };
                self.over_the_border(input, defender, x, y);
            } else {
                self.cleared(input, defender);
            }
            return;
        }
        e.flags |= pass::COMPLETE;
        self.push(e);
        let mut won = self.event(Kind::Aerial, attacker, Some(defender));
        won.chance = permille(1.0 - defended);
        self.push(won);
        let from = if set_piece == 0 { 0 } else { shot::SET_PIECE };
        self.shoot(input, attacker, spot.0, spot.1, shot::HEADER | from);
    }

    /// A clearance from the area: the ball drops around its edge or beyond.
    fn cleared(&mut self, input: &MatchInput, by: usize) {
        let (x, y) = seen_by(side_of(by), self.s.x[by], self.s.y[by]);
        let far = self.play.between(10.0, 32.0);
        let wide = self.play.between(-22.0, 22.0);
        self.send_away(input, by, x + far, y + wide);
    }

    /// Who goes for a ball in the area: the better he heads it the likelier. In open play only
    /// the players already around count.
    fn header_of(&mut self, team: usize, taker: usize, set_piece: bool) -> Option<usize> {
        let mut weights = [0.0f32; SIDE];
        let mut total = 0.0;
        for (slot, weight) in weights.iter_mut().enumerate().take(SLOTS).skip(1) {
            let p = team * SIDE + slot;
            if !self.s.on[p] || p == taker {
                continue;
            }
            // the area under attack, seen by the attackers
            let attackers = if taker == usize::MAX { 1 - team } else { team };
            let (x, y) = seen_by(attackers, self.s.x[p], self.s.y[p]);
            if !set_piece && (x < 82.0 || (y - MIDDLE).abs() > 20.0) {
                continue;
            }
            let aerial = self.skill(p, |s| s.aerial).max(1.0);
            *weight = aerial * aerial * aerial;
            total += *weight;
        }
        let mut draw = self.play.unit() * total;
        let mut chosen = None;
        for (slot, &w) in weights.iter().enumerate() {
            if w > 0.0 {
                chosen = Some(team * SIDE + slot);
                draw -= w;
                if draw < 0.0 {
                    break;
                }
            }
        }
        chosen
    }
}
