//! Where players stand and how they get there.

use crate::engine::{
    ALL, Ball, Engine, LENGTH, MIDDLE, SIDE, SLOTS, TICK, WIDTH, distance, seen_by,
};
use crate::trace::NOBODY;

impl Engine {
    /// One tick of running towards everyone's target.
    pub(crate) fn advance(&mut self) {
        let s = &mut self.s;
        let sprint = self.rules.movement.sprint_cost;
        for p in 0..ALL {
            let (dx, dy) = (s.to_x[p] - s.x[p], s.to_y[p] - s.y[p]);
            let d = (dx * dx + dy * dy).sqrt();
            let top = s.top[p] * s.effort[p];
            let speed = (d / TICK).min(top).min(s.speed[p] + s.burst[p] * TICK);
            let step = speed * TICK;
            let share = step / (d + 1e-6);
            s.x[p] += dx * share;
            s.y[p] += dy * share;
            s.speed[p] = speed;
            let pace = speed / (s.top[p] + 1e-6);
            s.load[p] += step * (1.0 + sprint * pace * pace);
            s.metres[p] += step;
        }
    }

    /// New strays, runs and marking for one team, every ten seconds.
    pub(crate) fn look_around(&mut self, team: usize) {
        let r = self.rules.shape;
        let base = team * SIDE;
        for p in base + 1..base + SLOTS {
            if !self.s.on[p] {
                continue;
            }
            let roam = (r.roam + r.roam_step * self.s.freedom[p]).max(0.0);
            self.s.stray_x[p] = self.play.between(-roam, roam);
            self.s.stray_y[p] = self.play.between(-roam, roam);
            let willing = r.run_odds
                * self.s.depth[p]
                * (0.5 + self.s.skills[p].support / 20.0)
                * (1.0 + 0.25 * self.s.forward[p]);
            self.s.running[p] = if self.play.happens(willing) {
                r.run_length
            } else {
                0.0
            };
        }
    }

    /// Everyone picks the opponent nearest to his place, those near the goal first; no two
    /// players the same.
    pub(crate) fn pick_men(&mut self, team: usize) {
        let radius = self.rules.shape.mark_radius;
        let base = (1 - team) * SIDE;
        let mut taken = [false; SIDE];
        for slot in 1..SLOTS {
            let p = team * SIDE + slot;
            let mut best = (radius, NOBODY);
            for (i, taken) in taken.iter().enumerate().take(SLOTS).skip(1) {
                let q = base + i;
                let d = distance(self.s.x[q] - self.s.to_x[p], self.s.y[q] - self.s.to_y[p]);
                if !taken && d < best.0 {
                    best = (d, q as u8);
                }
            }
            if self.s.on[p] && best.1 != NOBODY {
                taken[usize::from(best.1) - base] = true;
            }
            self.s.man[p] = best.1;
        }
    }

    /// Offside line of the attacking `team`, as it sees the pitch.
    pub(crate) fn offside_line(&self, team: usize) -> f32 {
        let base = (1 - team) * SIDE;
        let (mut last, mut second) = (0.0f32, 0.0f32);
        for q in base..base + SLOTS {
            if !self.s.on[q] {
                continue;
            }
            let (x, _) = seen_by(team, self.s.x[q], self.s.y[q]);
            if x > last {
                second = last;
                last = x;
            } else if x > second {
                second = x;
            }
        }
        let (ball, _) = seen_by(team, self.s.ball_x, self.s.ball_y);
        second.max(ball).max(LENGTH / 2.0)
    }

    /// Everyone's place in the shape of his team, with or without the ball.
    pub(crate) fn shape(&mut self, team: usize) {
        if team == self.s.team {
            self.place_attack(team);
        } else {
            self.place_defence(team);
        }
        self.place_keeper(team);
    }

    /// Sets the target of every player of a team.
    pub(crate) fn place_team(&mut self, team: usize) {
        self.shape(team);
        self.chase(team);
    }

    fn place_attack(&mut self, team: usize) {
        let r = &self.rules.shape;
        let cruise = self.rules.movement.cruise;
        let line = self.offside_line(team);
        let s = &mut self.s;
        let (bx, by) = seen_by(team, s.ball_x, s.ball_y);
        let plan = s.plan[team];
        let back = (bx * r.attack_follow + r.attack_base).clamp(14.0, 62.0);
        let width = WIDTH * (r.attack_width + r.width_step * plan.width);
        let dribbler = matches!(s.ball, Ball::Held) && s.restart.is_none();
        let slide = (by - MIDDLE) * r.slide_attack;
        // the ball in the last third: midfielders and wingers make for the area
        let last_third = ((bx - 58.0) / 18.0).clamp(0.0, 1.0) * r.arrival;
        for p in team * SIDE + 1..team * SIDE + SLOTS {
            // the carrier goes where he decided to
            if !s.on[p] || (dribbler && p == s.carrier) {
                continue;
            }
            let mut x = back
                + s.depth[p] * r.attack_length
                + s.forward[p] * r.forward_step * (bx / LENGTH)
                + s.stray_x[p]
                + s.running[p];
            let mut y = MIDDLE + (s.side[p] - 0.5) * width + slide + s.stray_y[p];
            // a team-mate near enough offers himself
            let (dx, dy) = (bx - x, by - y);
            let d = distance(dx, dy);
            if d > 12.0 && d < 40.0 {
                let pull = r.support_pull * (1.0 - 12.0 / d) * (1.0 - s.depth[p] * 0.5);
                x += dx * pull;
                y += dy * pull;
            }
            let called = last_third * ((s.depth[p] - 0.25) / 0.25).clamp(0.0, 1.0);
            let spot = if s.running[p] > 0.0 {
                94.0
            } else {
                78.0 + 14.0 * s.depth[p]
            };
            x += (spot - x).max(0.0) * called;
            y += (MIDDLE + (s.side[p] - 0.5) * 20.0 - y) * called;
            let timing = r.offside_error * (1.3 - s.skills[p].support / 20.0);
            let onside = line - r.offside_margin + s.stray_x[p] / (r.roam + 0.1) * timing;
            x = x.min(onside).clamp(2.0, LENGTH - 4.0);
            y = y.clamp(2.0, WIDTH - 2.0);
            let (x, y) = seen_by(team, x, y);
            s.to_x[p] = x;
            s.to_y[p] = y;
            s.effort[p] = if s.running[p] > 0.0 { 0.95 } else { cruise };
        }
    }

    fn place_defence(&mut self, team: usize) {
        let r = &self.rules.shape;
        let cruise = self.rules.movement.cruise;
        let s = &mut self.s;
        let (bx, by) = seen_by(team, s.ball_x, s.ball_y);
        let plan = s.plan[team];
        let back = (bx * r.defend_follow + r.defend_base + plan.height * r.height_step)
            .min(bx - 1.0)
            .clamp(5.0, 58.0);
        let width = WIDTH * r.defend_width;
        // the nearer the goal, the tighter the block
        let length = r.defend_length * (0.55 + 0.45 * (bx / 50.0).min(1.0));
        let slide = (by - MIDDLE) * r.slide_defend;
        for p in team * SIDE + 1..team * SIDE + SLOTS {
            if !s.on[p] {
                continue;
            }
            let man = s.man[p];
            let followed = man != NOBODY && s.on[usize::from(man)];
            let sure = if followed {
                r.lapse_step * (s.skills[p].mark - s.skills[usize::from(man)].support)
            } else {
                0.0
            };
            let loose = r.lapse * (1.0 - sure).clamp(0.1, 3.0);
            let mut x = back
                + s.depth[p] * length * (1.0 + r.tired_stretch * (1.0 - s.energy[p]))
                + s.forward[p].min(0.0) * r.forward_step * 0.5
                + s.stray_x[p] * loose;
            let mut y = MIDDLE + (s.side[p] - 0.5) * width + slide + s.stray_y[p] * loose;
            if followed {
                let (mx, my) = seen_by(team, s.x[usize::from(man)], s.y[usize::from(man)]);
                let reach = r.mark_radius * (1.0 + r.mark_step * s.marking[p]);
                let near = distance(mx - x, my - y) < reach;
                // no one follows his man behind the last line
                if near && mx > back - 3.0 {
                    let danger = r.mark_danger * (1.0 - mx / 50.0).max(0.0);
                    let pull = (r.mark_pull
                        + danger
                        + r.mark_step * s.marking[p]
                        + (s.skills[p].mark - 10.0) * 0.02)
                        .clamp(0.0, 0.95);
                    x += (mx - 1.5 - x) * pull;
                    y += (my + (MIDDLE - my) * 0.08 - y) * pull;
                }
            }
            let (x, y) = seen_by(team, x.clamp(2.0, LENGTH - 2.0), y.clamp(2.0, WIDTH - 2.0));
            s.to_x[p] = x;
            s.to_y[p] = y;
            // out of place, he sprints back
            let away = distance(x - s.x[p], y - s.y[p]);
            s.effort[p] = cruise + (1.0 - cruise) * (away / 12.0).min(1.0);
        }
    }

    fn place_keeper(&mut self, team: usize) {
        let s = &mut self.s;
        let p = team * SIDE;
        let (bx, by) = seen_by(team, s.ball_x, s.ball_y);
        let rush = s.skills[p].rush / 20.0;
        let x = 2.0 + (bx * 0.12 * (0.6 + rush)).min(16.0);
        let y = MIDDLE + (by - MIDDLE) * 0.12;
        (s.to_x[p], s.to_y[p]) = seen_by(team, x, y);
        s.effort[p] = 0.8;
    }

    /// Sends the nearest players to the ball: on the carrier, under a pass, on a loose ball.
    pub(crate) fn chase(&mut self, team: usize) {
        let r = &self.rules.shape;
        let (x, y) = (self.s.ball_x, self.s.ball_y);
        match self.s.ball {
            Ball::Held if team == self.s.team => {}
            Ball::Held => {
                if self.s.restart.is_some() {
                    return;
                }
                let plan = self.s.plan[team];
                let (seen, _) = seen_by(team, x, y);
                // near its goal a team always comes out
                let radius = if seen < 35.0 {
                    f32::MAX
                } else {
                    r.press_radius + r.press_step * plan.pressing
                };
                let goal = seen_by(team, 0.0, MIDDLE);
                let (first, d) = self.nearest(team, x, y, Some(team * SIDE));
                if d < radius && self.s.on[first] {
                    // goal side of where the carrier is heading
                    let c = self.s.carrier;
                    let (dx, dy) = (self.s.to_x[c] - x, self.s.to_y[c] - y);
                    let ahead = self.s.speed[c] * 0.6 / (distance(dx, dy) + 0.1);
                    let (ax, ay) = (x + dx * ahead.min(1.0), y + dy * ahead.min(1.0));
                    let (gx, gy) = (goal.0 - ax, goal.1 - ay);
                    let side = 1.0 / (distance(gx, gy) + 0.1);
                    self.s.to_x[first] = ax + gx * side;
                    self.s.to_y[first] = ay + gy * side;
                    self.s.effort[first] = 1.0;
                }
                if plan.pressing > -1.0 || seen < 35.0 {
                    // a second player covers, between the carrier and the goal
                    let (cx, cy) = (x + (goal.0 - x) * 0.12, y + (goal.1 - y) * 0.12);
                    let mut best = (radius * (0.6 + 0.1 * plan.pressing), None);
                    for p in team * SIDE + 1..team * SIDE + SLOTS {
                        if p == first || !self.s.on[p] {
                            continue;
                        }
                        let d = distance(self.s.x[p] - cx, self.s.y[p] - cy);
                        if d < best.0 {
                            best = (d, Some(p));
                        }
                    }
                    if let Some(p) = best.1 {
                        self.s.to_x[p] = cx;
                        self.s.to_y[p] = cy;
                        self.s.effort[p] = 0.9;
                    }
                }
            }
            Ball::Flight(f) => {
                let chaser = if team == self.s.team {
                    f.to
                } else {
                    match f.cut_by {
                        Some(p) => p,
                        None => self.nearest(team, f.end.0, f.end.1, Some(team * SIDE)).0,
                    }
                };
                if self.s.on[chaser] {
                    self.s.to_x[chaser] = f.end.0;
                    self.s.to_y[chaser] = f.end.1;
                    self.s.effort[chaser] = 1.0;
                }
            }
            Ball::Loose => {
                let (p, _) = self.nearest(team, x, y, None);
                if self.s.on[p] {
                    self.s.to_x[p] = x;
                    self.s.to_y[p] = y;
                    self.s.effort[p] = 1.0;
                }
            }
        }
    }
}
