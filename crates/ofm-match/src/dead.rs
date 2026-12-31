//! Shots, fouls and everything that stops the ball: restarts, set pieces, cards.

use ofm_rules::InjuryCause;

use crate::MAX_SQUAD;
use crate::engine::{
    ALL, Ball, Engine, LENGTH, MIDDLE, SIDE, SLOTS, WIDTH, distance, permille, place, seen_by,
    shift, side_of,
};
use crate::input::MatchInput;
use crate::trace::{Kind, ShotEnd, pass, shot};

/// Distance of the penalty spot.
const SPOT: f32 = 11.0;
/// Metres per second walked while the ball is dead.
const WALK: f32 = 0.8;

impl Engine {
    /// Odds of a goal for an average shooter against an average goalkeeper.
    pub(crate) fn shot_quality(
        &self,
        x: f32,
        y: f32,
        header: bool,
        pressure: f32,
        crowd: f32,
    ) -> f32 {
        let r = &self.rules.shot;
        let (dx, dy) = (LENGTH - x, y - MIDDLE);
        // width of the goal in the shooter's view
        let view = (7.32 * dx.max(0.3) / (dx * dx + dy * dy + 1.0)).min(2.5);
        let cube = view * view * view;
        let open = cube / (cube + r.spread);
        let kind = if header { r.header } else { 1.0 };
        let way = (1.0 - r.block * crowd).max(0.1);
        open * kind * way * (1.0 - r.pressure * pressure)
    }

    /// `p` shoots from a place seen by his team.
    pub(crate) fn shoot(&mut self, input: &MatchInput, p: usize, x: f32, y: f32, flags: u8) {
        let r = self.rules.shot;
        let team = side_of(p);
        let keeper = (1 - team) * SIDE;
        let header = flags & shot::HEADER != 0;
        let (quality, crowd, skill) = if flags & shot::PENALTY != 0 {
            (r.penalty, 0.0, self.skill(p, |s| s.penalty))
        } else if flags & shot::FREE_KICK != 0 {
            (r.free_kick, 1.2, self.skill(p, |s| s.set_piece))
        } else {
            let crowd = self.crowd(team, x, y).min(3.0);
            let pressure = if header {
                0.3
            } else {
                let marks = self.skill(self.s.marker, |s| s.mark) - self.skill(p, |s| s.shield);
                self.s.pressure * (1.0 + self.rules.duel.marking * marks).clamp(0.4, 1.6)
            };
            let skill = if header {
                self.skill(p, |s| s.header)
            } else {
                self.skill(p, |s| s.shot)
            };
            (
                self.shot_quality(x, y, header, pressure, crowd),
                crowd,
                skill,
            )
        };
        let chance = if self.s.on[keeper] {
            shift(quality, self.gap(skill, self.skill(keeper, |s| s.stop)))
        } else {
            0.95
        };
        let mut e = self.event(Kind::Shot(ShotEnd::Goal), p, Some(keeper));
        let (sx, sy) = seen_by(team, x, y);
        e.from = place(sx, sy);
        e.flags = flags;
        e.quality = permille(quality);
        e.chance = permille(chance);
        let mouth = |engine: &mut Engine, half: f32| {
            let (gx, gy) = seen_by(team, LENGTH, MIDDLE + engine.play.between(-half, half));
            place(gx, gy)
        };
        self.s.last_touch = p;

        if self.play.happens(chance) {
            e.to = mouth(self, 3.5);
            self.push(e);
            self.s.goals[team] += 1;
            self.s.stoppage += self.rules.clock.goal * 0.5;
            self.pause(self.rules.clock.goal);
            self.adapt(input, 0);
            self.adapt(input, 1);
            self.kick_off(input, 1 - team);
            return;
        }
        let blocked = if header { 0.5 } else { 1.0 } * (r.block * crowd).min(0.8);
        if self.play.happens(blocked) {
            let (q, _) = self.nearest(1 - team, sx, sy, Some(keeper));
            e.kind = Kind::Shot(ShotEnd::Blocked);
            e.other = self.s.who[q];
            e.to = place(self.s.x[q], self.s.y[q]);
            self.push(e);
            if self.duel.happens(r.blocked_out) {
                self.behind(input, q);
            } else {
                let (dx, dy) = (self.play.between(-9.0, 3.0), self.play.between(-8.0, 8.0));
                let (bx, by) = seen_by(team, x + dx, y + dy);
                self.drop_ball(q, bx, by);
            }
            return;
        }
        let aim = shift(r.on_target, self.gap(skill, 10.0));
        if self.s.on[keeper] && self.play.happens(aim) {
            e.kind = Kind::Shot(ShotEnd::Saved);
            e.to = mouth(self, 3.5);
            self.push(e);
            let held = shift(r.held, self.gap(self.skill(keeper, |s| s.hold), 10.0));
            if self.duel.happens(held) {
                self.gain(keeper);
            } else if self.duel.happens(r.parried_out) {
                self.behind(input, keeper);
            } else {
                self.rebound(team, keeper);
            }
            return;
        }
        if self.play.happens(r.woodwork) {
            e.kind = Kind::Shot(ShotEnd::Woodwork);
            e.to = mouth(self, 3.6);
            self.push(e);
            self.rebound(team, p);
            return;
        }
        e.kind = Kind::Shot(ShotEnd::Wide);
        e.to = mouth(self, 12.0);
        self.push(e);
        let (gx, gy) = seen_by(1 - team, 5.5, MIDDLE);
        self.restart(input, Kind::GoalKick, 1 - team, gx, gy);
    }

    /// The ball comes back into play in front of the goal attacked by `team`.
    fn rebound(&mut self, team: usize, by: usize) {
        let x = LENGTH - self.play.between(4.0, 16.0);
        let y = MIDDLE + self.play.between(-12.0, 12.0);
        let (x, y) = seen_by(team, x, y);
        self.drop_ball(by, x, y);
    }

    /// `by` sends the ball behind his own goal line.
    fn behind(&mut self, input: &MatchInput, by: usize) {
        let y = if self.play.happens(0.5) { 20.0 } else { 48.0 };
        let (x, y) = seen_by(side_of(by), -1.0, y);
        self.over_the_border(input, by, x, y);
    }

    /// The ball leaves the pitch, last touched by `by`; `x, y` may lie outside.
    pub(crate) fn over_the_border(&mut self, input: &MatchInput, by: usize, x: f32, y: f32) {
        let team = side_of(by);
        self.s.last_touch = by;
        // which border is the nearest, for a ball still inside
        let behind = x.min(LENGTH - x);
        let aside = y.min(WIDTH - y);
        if behind < aside {
            let defending = usize::from(x > LENGTH / 2.0);
            if team == defending {
                let (cx, cy) = (
                    if defending == 0 { 0.5 } else { LENGTH - 0.5 },
                    if y < MIDDLE { 0.5 } else { WIDTH - 0.5 },
                );
                self.restart(input, Kind::Corner, 1 - team, cx, cy);
            } else {
                let (gx, gy) = seen_by(defending, 5.5, MIDDLE);
                self.restart(input, Kind::GoalKick, defending, gx, gy);
            }
        } else {
            let x = x.clamp(1.0, LENGTH - 1.0);
            let y = if y < MIDDLE { 0.0 } else { WIDTH };
            self.restart(input, Kind::ThrowIn, 1 - team, x, y);
        }
    }

    pub(crate) fn booked(&self, p: usize) -> bool {
        self.s.booked[side_of(p)][usize::from(self.s.who[p]) % MAX_SQUAD]
    }

    /// Odds that a challenge by `d` on `c` is a foul; `edge`: log-odds of the tackler's skill.
    pub(crate) fn foul_odds(&self, d: usize, c: usize, edge: f32) -> f32 {
        let r = &self.rules.referee;
        let lean = if side_of(d) == 0 {
            -r.home_lean
        } else {
            r.home_lean
        };
        let lean = if self.s.home { lean } else { 0.0 };
        let area = if self.in_own_area(side_of(d), self.s.x[c], self.s.y[c]) {
            r.foul_in_area
        } else {
            1.0
        };
        let temper = (1.0 + r.aggression * (self.s.skills[d].aggression - 10.0)).max(0.2);
        let match_day = (1.0 + r.strictness * self.s.strictness) * (1.0 + r.stakes * self.s.stakes);
        shift(r.foul, -0.5 * edge) * area * temper * match_day * (1.0 + lean)
    }

    /// `d` fouls `c`: injury, card, then the free kick or the penalty.
    pub(crate) fn foul(&mut self, input: &MatchInput, d: usize, c: usize) {
        let team = side_of(c);
        let (x, y) = (
            self.s.x[c].clamp(1.0, LENGTH - 1.0),
            self.s.y[c].clamp(1.0, WIDTH - 1.0),
        );
        let penalty = self.in_own_area(1 - team, x, y);
        self.note(Kind::Foul, d, Some(c));
        self.card(input, d, penalty);
        if (self.injury).happens(self.rules.injury.foul * self.s.risk[c]) {
            self.hurt(input, c, InjuryCause::Contact);
        }
        if self.s.abandoned {
            return;
        }
        if penalty {
            self.penalty(input, team);
        } else {
            self.restart(input, Kind::FreeKick, team, x, y);
        }
    }

    fn card(&mut self, input: &MatchInput, d: usize, penalty: bool) {
        let r = self.rules.referee;
        let strict = 1.0 + r.strictness * self.s.strictness;
        let temper = (1.0 + r.aggression * (self.s.skills[d].aggression - 10.0)).max(0.2);
        let booked = self.booked(d);
        let severe = if penalty { 1.5 } else { 1.0 };
        if self.referee.happens(r.red * strict * temper * severe) {
            self.note(Kind::Red, d, None);
            self.s.stoppage += self.rules.clock.card * 2.0;
            self.pause(self.rules.clock.card * 2.0);
            self.send_off(input, d);
            return;
        }
        let care = if booked { 1.0 - r.booked_care } else { 1.0 };
        if self
            .referee
            .happens(r.yellow * strict * temper * severe * care)
        {
            self.s.stoppage += self.rules.clock.card;
            self.pause(self.rules.clock.card);
            if booked {
                self.note(Kind::SecondYellow, d, None);
                self.send_off(input, d);
            } else {
                self.note(Kind::Yellow, d, None);
                let who = usize::from(self.s.who[d]) % MAX_SQUAD;
                self.s.booked[side_of(d)][who] = true;
            }
        }
    }

    /// Lets dead time go by; players catch their breath.
    pub(crate) fn pause(&mut self, seconds: f32) {
        for p in 0..ALL {
            if self.s.on[p] {
                self.s.metres[p] += seconds * WALK;
            }
        }
        self.s.clock += (seconds * 2.0) as u32;
    }

    pub(crate) fn kick_off(&mut self, input: &MatchInput, team: usize) {
        self.stoppage_changes(input);
        self.s.team = team;
        self.s.ball = Ball::Held;
        self.s.restart = Some(Kind::KickOff);
        self.s.ball_x = LENGTH / 2.0;
        self.s.ball_y = MIDDLE;
        self.place_team(0);
        self.place_team(1);
        for p in 0..ALL {
            if self.s.on[p] {
                // everyone in his own half
                let (x, y) = seen_by(side_of(p), self.s.to_x[p], self.s.to_y[p]);
                let (x, y) = seen_by(side_of(p), x.min(LENGTH / 2.0 - 1.0), y);
                self.settle(p, x, y);
            }
        }
        let (taker, _) = self.nearest(team, LENGTH / 2.0, MIDDLE, Some(team * SIDE));
        self.take(Kind::KickOff, taker, LENGTH / 2.0, MIDDLE);
    }

    fn settle(&mut self, p: usize, x: f32, y: f32) {
        self.s.x[p] = x;
        self.s.y[p] = y;
        self.s.speed[p] = 0.0;
        self.s.busy[p] = 0;
    }

    /// `p` has the ball for a restart.
    fn take(&mut self, kind: Kind, p: usize, x: f32, y: f32) {
        self.settle(p, x, y);
        self.s.to_x[p] = x;
        self.s.to_y[p] = y;
        self.gain(p);
        self.s.restart = Some(kind);
        self.s.pressure = 0.0;
        self.s.decide_at = self.s.clock + 1;
        self.note(kind, p, None);
    }

    /// Restarts play for `team` at a place of the pitch.
    pub(crate) fn restart(&mut self, input: &MatchInput, kind: Kind, team: usize, x: f32, y: f32) {
        let clock = self.rules.clock;
        let seconds = match kind {
            Kind::ThrowIn => clock.throw_in,
            Kind::GoalKick => clock.goal_kick,
            Kind::Corner => clock.corner,
            _ => clock.free_kick,
        };
        let haste = self.play.between(0.7, 1.3);
        self.pause(seconds * haste);
        self.stoppage_changes(input);
        self.s.team = team;
        self.s.ball = Ball::Held;
        self.s.restart = Some(kind);
        self.s.ball_x = x;
        self.s.ball_y = y;
        // time enough to get back into place, for most
        self.place_team(0);
        self.place_team(1);
        let back = (seconds / 20.0).min(1.0);
        for p in 0..ALL {
            if self.s.on[p] {
                let px = self.s.x[p] + (self.s.to_x[p] - self.s.x[p]) * back;
                let py = self.s.y[p] + (self.s.to_y[p] - self.s.y[p]) * back;
                self.settle(p, px, py);
            }
        }
        let keeper = team * SIDE;
        let taker = match kind {
            Kind::GoalKick if self.s.on[keeper] => keeper,
            Kind::Corner => self.best_taker(team),
            Kind::FreeKick => {
                let (sx, sy) = seen_by(team, x, y);
                if sx > 65.0 {
                    let taker = self.best_taker(team);
                    if self.free_kick_near_goal(input, taker, (x, y), (sx, sy)) {
                        return;
                    }
                    taker
                } else {
                    self.nearest(team, x, y, None).0
                }
            }
            _ => self.nearest(team, x, y, Some(keeper)).0,
        };
        self.take(kind, taker, x, y);
    }

    /// The taker sends the corner in. The match loop calls it, not the restart: a corner may give
    /// another, without end when the rules say so.
    pub(crate) fn corner(&mut self, input: &MatchInput, taker: usize) {
        self.s.restart = None;
        self.crowd_the_area(side_of(taker), taker);
        self.cross(input, taker, pass::SET_PIECE);
    }

    /// A free kick within reach of the goal: a shot, or a ball into the area. False when it is
    /// played short.
    fn free_kick_near_goal(
        &mut self,
        input: &MatchInput,
        taker: usize,
        (x, y): (f32, f32),
        (sx, sy): (f32, f32),
    ) -> bool {
        let to_goal = distance(LENGTH - sx, sy - MIDDLE);
        let central = (sy - MIDDLE).abs() < 14.0;
        let direct = central && to_goal < self.rules.shot.free_kick_range;
        if direct && self.play.happens(self.rules.shot.free_kick_direct) {
            self.take(Kind::FreeKick, taker, x, y);
            self.s.restart = None;
            self.shoot(input, taker, sx, sy, shot::FREE_KICK);
            return true;
        }
        if sx > 70.0 && self.play.happens(self.rules.cross.free_kick) {
            self.take(Kind::FreeKick, taker, x, y);
            self.crowd_the_area(self.s.team, taker);
            self.s.restart = None;
            self.cross(input, taker, pass::SET_PIECE);
            return true;
        }
        false
    }

    fn best_taker(&self, team: usize) -> usize {
        self.best_of(team, |engine, p| engine.skill(p, |s| s.set_piece))
    }

    /// Outfield player of a team with the highest mark; the first one on a tie.
    pub(crate) fn best_of(&self, team: usize, mark: impl Fn(&Engine, usize) -> f32) -> usize {
        let mut best = (f32::MIN, team * SIDE);
        for p in team * SIDE + 1..team * SIDE + SLOTS {
            if self.s.on[p] {
                let m = mark(self, p);
                if m > best.0 {
                    best = (m, p);
                }
            }
        }
        best.1
    }

    /// Places both teams for a ball sent into the area attacked by `team`.
    fn crowd_the_area(&mut self, team: usize, taker: usize) {
        for side in 0..2 {
            let mut order = [usize::MAX; SLOTS];
            let mut n = 0;
            for p in side * SIDE + 1..side * SIDE + SLOTS {
                if self.s.on[p] && p != taker {
                    // insertion by strength in the air, best first
                    let mark = self.skill(p, |s| s.aerial);
                    let mut i = n;
                    while i > 0 && self.skill(order[i - 1], |s| s.aerial) < mark {
                        order[i] = order[i - 1];
                        i -= 1;
                    }
                    order[i] = p;
                    n += 1;
                }
            }
            let attacking = side == team;
            for (rank, &p) in order[..n].iter().enumerate() {
                let (x, y) = match (attacking, rank) {
                    (true, 0..=4) => (
                        LENGTH - self.play.between(5.0, 13.0),
                        MIDDLE + self.play.between(-8.0, 8.0),
                    ),
                    (true, 5..=6) => (84.0, MIDDLE + self.play.between(-12.0, 12.0)),
                    (true, _) => (52.0, MIDDLE + self.play.between(-12.0, 12.0)),
                    (false, 0..=7) => (
                        LENGTH - self.play.between(3.0, 13.0),
                        MIDDLE + self.play.between(-9.0, 9.0),
                    ),
                    (false, _) => (72.0, MIDDLE + self.play.between(-15.0, 15.0)),
                };
                let (x, y) = seen_by(team, x, y);
                self.settle(p, x, y);
            }
        }
    }

    fn penalty(&mut self, input: &MatchInput, team: usize) {
        self.s.stoppage += self.rules.clock.penalty * 0.5;
        self.pause(self.rules.clock.penalty);
        self.stoppage_changes(input);
        let taker = self.best_of(team, |engine, p| engine.skill(p, |s| s.penalty));
        let (x, y) = seen_by(team, LENGTH - SPOT, MIDDLE);
        self.take(Kind::Penalty, taker, x, y);
        self.s.restart = None;
        self.shoot(input, taker, LENGTH - SPOT, MIDDLE, shot::PENALTY);
    }

    /// Five kicks each, then sudden death; every player on the pitch kicks before one kicks again.
    pub(crate) fn shootout(&mut self) {
        let mut order = [[0usize; SLOTS]; 2];
        let mut kickers = [0usize; 2];
        for team in 0..2 {
            for p in team * SIDE..team * SIDE + SLOTS {
                if self.s.on[p] {
                    let mark = self.skill(p, |s| s.penalty);
                    let mut i = kickers[team];
                    while i > 0 && self.skill(order[team][i - 1], |s| s.penalty) < mark {
                        order[team][i] = order[team][i - 1];
                        i -= 1;
                    }
                    order[team][i] = p;
                    kickers[team] += 1;
                }
            }
        }
        // the larger team leaves out its worst kickers, as the laws ask
        let count = kickers[0].min(kickers[1]);
        let first = self.play.below(2) as usize;
        let mut scored = [0u32; 2];
        // sudden death ends long before: a hundred pairs of level kicks do not happen
        for pair in 0..100u32 {
            for team in [first, 1 - first] {
                let p = order[team][pair as usize % count];
                let keeper = (1 - team) * SIDE;
                let edge = self.gap(self.skill(p, |s| s.penalty), self.skill(keeper, |s| s.stop));
                let odds = shift(self.rules.shot.penalty, edge);
                let goal = self.play.happens(odds);
                self.s.clock += 60;
                let mut e = self.event(Kind::ShootoutKick, p, Some(keeper));
                e.flags = u8::from(goal);
                e.chance = permille(odds);
                e.quality = permille(self.rules.shot.penalty);
                self.push(e);
                scored[team] += u32::from(goal);
                let left = |t: usize| {
                    let taken = pair + u32::from(t == team || t == first);
                    5u32.saturating_sub(taken)
                };
                if pair < 5 && (scored[0] > scored[1] + left(1) || scored[1] > scored[0] + left(0))
                {
                    return;
                }
            }
            if pair >= 4 && scored[0] != scored[1] {
                return;
            }
        }
        // a fair coin after a hundred pairs: the last kick stands for it
        let winner = self.play.below(2) as usize;
        let mut e = self.event(Kind::ShootoutKick, order[winner][0], None);
        e.flags = 1;
        self.push(e);
    }
}
