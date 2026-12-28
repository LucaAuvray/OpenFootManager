//! The team-mates a carrier may serve, weighed all at once: loops over plain arrays, which the
//! compiler turns into vector instructions. This is where a match spends most of its time.

use crate::engine::{Engine, LENGTH, MIDDLE, SIDE, WIDTH, odds_of};

/// By slot of the carrier's team; `ceiling` is `f32::MIN` for a team-mate out of reach.
pub(crate) struct Receivers {
    /// Where each will be when the ball arrives, a second from now.
    pub aim_x: [f32; SIDE],
    pub aim_y: [f32; SIDE],
    pub length: [f32; SIDE],
    /// Metres of advance the pass brings.
    pub gain: [f32; SIDE],
    /// Worth of having the ball there, and of losing it there.
    pub worth: [f32; SIDE],
    pub lost: [f32; SIDE],
    /// Metres to the nearest opponent.
    pub rival: [f32; SIDE],
    pub tamed: [f32; SIDE],
    /// Odds of a pass on the ground well given and tamed, opponents on the way aside.
    pub odds: [f32; SIDE],
    /// The best such a pass could look: an opponent on the way only lowers it.
    pub ceiling: [f32; SIDE],
}

/// Shortest and longest passes; a goalkeeper is not served from farther than the last one.
const SHORTEST: f32 = 4.0;
const LONGEST: f32 = 65.0;
const LONGEST_TO_KEEPER: f32 = 40.0;
/// Longest pass on the ground.
const GROUND: f32 = 42.0;

impl Engine {
    /// `noise`: how wrong the carrier `c` may be about the worth of an option.
    pub(crate) fn receivers(&self, c: usize, noise: f32) -> Receivers {
        let (s, r, choice) = (&self.s, &self.rules.pass, &self.rules.choice);
        let team = c / SIDE;
        let base = team * SIDE;
        let (from_x, from_y) = (s.x[c], s.y[c]);
        // the pitch as the team sees it
        let (turn, far_x, far_y) = if team == 0 {
            (1.0, 0.0, 0.0)
        } else {
            (-1.0, LENGTH, WIDTH)
        };
        let direct = choice.direct_step * s.plan[team].directness;
        let (weight, flatten) = (self.rules.duel.skill_weight, self.rules.duel.flatten);
        let gap = |d: f32| d * weight / (1.0 + flatten * d.abs());
        let given = r.ease + gap(self.skill(c, |s| s.pass) - 10.0)
            - if s.from_restart {
                0.0
            } else {
                r.ease_pressure * s.pressure
            };
        let nearness = 1.0 / (choice.value_radius * choice.value_radius);
        let value = |x: f32, y: f32| {
            let (dx, dy) = (LENGTH - x, y - MIDDLE);
            let along = x / LENGTH;
            choice.value_base
                + choice.value_advance * along * along
                + choice.value_goal / (1.0 + (dx * dx + dy * dy) * nearness)
        };

        let mut m = Receivers {
            aim_x: [0.0; SIDE],
            aim_y: [0.0; SIDE],
            length: [0.0; SIDE],
            gain: [0.0; SIDE],
            worth: [0.0; SIDE],
            lost: [0.0; SIDE],
            rival: [0.0; SIDE],
            tamed: [0.0; SIDE],
            odds: [0.0; SIDE],
            ceiling: [0.0; SIDE],
        };
        let side = |all: &[f32; crate::engine::ALL]| -> [f32; SIDE] {
            all[base..base + SIDE].try_into().expect("one side")
        };
        let (x, y, to_x, to_y) = (side(&s.x), side(&s.y), side(&s.to_x), side(&s.to_y));
        let (speed, control) = (side(&s.speed), side(&s.control));
        for j in 0..SIDE {
            let (mx, my) = (to_x[j] - x[j], to_y[j] - y[j]);
            let far = (mx * mx + my * my).sqrt() + 1e-3;
            let lead = speed[j].min(far) / far;
            m.aim_x[j] = x[j] + mx * lead;
            m.aim_y[j] = y[j] + my * lead;
        }
        let mut squares = [f32::MAX; SIDE];
        let rivals = (1 - team) * SIDE;
        for q in rivals..rivals + SIDE {
            let (qx, qy) = (s.x[q], s.y[q]);
            for (j, square) in squares.iter_mut().enumerate() {
                let (dx, dy) = (m.aim_x[j] - qx, m.aim_y[j] - qy);
                let d = dx * dx + dy * dy;
                *square = if d < *square { d } else { *square };
            }
        }
        for j in 0..SIDE {
            let rival = squares[j].sqrt();
            let (dx, dy) = (m.aim_x[j] - from_x, m.aim_y[j] - from_y);
            let length = (dx * dx + dy * dy).sqrt();
            let gain = dx * turn;
            let (ax, ay) = (far_x + turn * m.aim_x[j], far_y + turn * m.aim_y[j]);
            let step = (1.0 + direct * (gain / 25.0).clamp(-1.0, 1.5)).max(0.1);
            // a place with an opponent on his back is worth less
            let room = 1.0 - choice.crowded * (1.0 - rival / 6.0).max(0.0);
            let worth = value(ax, ay) * step * room;
            let lost = value(LENGTH - ax, WIDTH - ay) * choice.caution;
            let pressed = r.control_pressure * ((4.0 - rival) / 3.0).clamp(0.0, 1.0);
            let tamed = odds_of((r.control + gap(control[j] - 10.0) - pressed) * s.weather.control);
            let odds = odds_of(given - r.ease_per_metre * length) * tamed;
            let best = odds * worth - (1.0 - odds) * lost;
            m.length[j] = length;
            m.gain[j] = gain;
            m.worth[j] = worth;
            m.lost[j] = lost;
            m.rival[j] = rival;
            m.tamed[j] = tamed;
            m.odds[j] = odds;
            let served = (SHORTEST..=GROUND).contains(&length);
            m.ceiling[j] = if served {
                best + best.abs() * noise
            } else {
                f32::MIN
            };
        }
        let own = c - base;
        if m.length[0] > LONGEST_TO_KEEPER {
            m.ceiling[0] = f32::MIN;
            m.length[0] = f32::MAX;
        }
        m.ceiling[own] = f32::MIN;
        m.length[own] = 0.0;
        m
    }

    /// Whether a high ball can reach a team-mate this far.
    pub(crate) fn in_the_air(length: f32) -> bool {
        length > 28.0 && length <= LONGEST
    }
}
