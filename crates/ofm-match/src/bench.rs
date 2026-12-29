//! Changes, injuries, sendings-off, and who fills the hole.

use ofm_rules::Position;

use crate::MAX_SQUAD;
use crate::engine::{ALL, Ball, Engine, SIDE, SLOTS, Status, side_of};
use crate::input::MatchInput;
use crate::trace::{Kind, NOBODY, SubReason};

/// A substitute worse than this in goal is not a goalkeeper.
const KEEPER_LEVEL: f32 = 5.0;

impl Engine {
    /// Best player on the bench for a position, with his level.
    fn best_on_bench(&self, team: usize, position: Position) -> Option<(usize, f32)> {
        let mut best = None;
        for i in 0..MAX_SQUAD {
            if self.s.status[team][i] != Status::Bench {
                continue;
            }
            let level = self.s.levels[team][i][position as usize];
            if best.is_none_or(|(_, l)| level > l) {
                best = Some((i, level));
            }
        }
        best
    }

    fn may_change(&self, team: usize, free_stop: bool) -> bool {
        self.s.changes_left[team] > 0 && (free_stop || self.s.stops_left[team] > 0)
    }

    /// Squad member `i` replaces the player in place `p`.
    fn change(&mut self, input: &MatchInput, p: usize, i: usize, reason: SubReason) {
        let team = side_of(p);
        let mut e = self.event(Kind::Substitution(reason), p, None);
        e.other = (team * MAX_SQUAD + i) as u8;
        let (x, y) = (self.s.x[p], self.s.y[p]);
        self.leave(p);
        self.push(e);
        self.enter(input, p, i);
        (self.s.x[p], self.s.y[p]) = (x, y);
        (self.s.to_x[p], self.s.to_y[p]) = (x, y);
        self.s.changes_left[team] -= 1;
        self.s.stoppage += self.rules.clock.substitution;
        self.pause(self.rules.clock.substitution);
    }

    /// Planned changes of both teams, the ball being dead.
    pub(crate) fn stoppage_changes(&mut self, input: &MatchInput) {
        let minute = self.minute();
        for team in 0..2 {
            if minute >= self.s.next_change[team] {
                self.planned_changes(input, team, false);
            }
        }
    }

    /// Replaces the players a fresh team-mate would better, up to two at a time.
    pub(crate) fn planned_changes(&mut self, input: &MatchInput, team: usize, free_stop: bool) {
        if !self.may_change(team, free_stop) {
            return;
        }
        if !free_stop {
            self.s.next_change[team] =
                self.minute() + self.rules.bench.spacing * self.play.between(0.7, 1.3);
        }
        // the last stop takes all the changes left
        let last_stop = !free_stop && self.s.stops_left[team] == 1;
        let most = if last_stop { 3 } else { 2 };
        let bar = if free_stop {
            self.rules.bench.half_time_gain
        } else {
            self.rules.bench.gain
        };
        let mut made = 0;
        while made < most && self.s.changes_left[team] > 0 {
            let mut best = None;
            for p in team * SIDE + 1..team * SIDE + SLOTS {
                if !self.s.on[p] || self.s.position[p] == Position::Goalkeeper {
                    continue;
                }
                let who = usize::from(self.s.who[p]) % MAX_SQUAD;
                if who >= SLOTS {
                    continue; // he came on: no planned change takes him off again
                }
                let position = self.s.position[p] as usize;
                let level = self.s.levels[team][who][position];
                let now = level * self.s.form[p] / self.s.fit[p].max(0.01);
                // a booked player is worth a little less: he may be sent off
                let now = if self.booked(p) { now * 0.97 } else { now };
                if let Some((i, fresh)) = self.best_on_bench(team, self.s.position[p]) {
                    let reluctance = match self.s.position[p] {
                        Position::CentreBack => self.rules.bench.centre_back,
                        Position::FullBack => self.rules.bench.full_back,
                        _ => 0.0,
                    };
                    let gain = fresh / now.max(0.1) - 1.0 - reluctance;
                    if gain > bar && best.is_none_or(|(g, _, _)| gain > g) {
                        best = Some((gain, p, i));
                    }
                }
            }
            let Some((_, p, i)) = best else { break };
            self.change(input, p, i, SubReason::Tired);
            made += 1;
        }
        if made > 0 && !free_stop {
            self.s.stops_left[team] -= 1;
        }
    }

    /// Strains without contact, minute after minute.
    pub(crate) fn strains(&mut self, input: &MatchInput) {
        let r = self.rules.injury;
        for p in 0..ALL {
            if !self.s.on[p] {
                continue;
            }
            let odds = r.strain * (1.0 + r.strain_tired * (1.0 - self.s.energy[p]));
            if self.injury.happens(odds) {
                self.hurt(input, p);
            }
        }
    }

    /// `p` is hurt: he plays on, is replaced, or leaves his team a man short.
    pub(crate) fn hurt(&mut self, input: &MatchInput, p: usize) {
        if !self.s.on[p] || self.s.abandoned {
            return;
        }
        let total: u32 = self
            .rules
            .severities
            .iter()
            .map(|s| u32::from(s.weight))
            .sum();
        let mut draw = self.injury.below(total);
        let mut severity = self.rules.severities[0];
        for s in &self.rules.severities {
            severity = *s;
            if draw < u32::from(s.weight) {
                break;
            }
            draw -= u32::from(s.weight);
        }
        let spread = u32::from(severity.max_days - severity.min_days) + 1;
        let days = severity.min_days + self.injury.below(spread) as u16;
        let mut e = self.event(Kind::Injury, p, None);
        e.value = days;
        e.flags = u8::from(severity.plays_on);
        self.push(e);
        if severity.plays_on {
            self.s.sound[p] *= 1.0 - self.rules.injury.handicap;
            self.refresh(p);
            return;
        }
        self.s.stoppage += self.rules.clock.injury;
        self.pause(self.rules.clock.injury);
        let team = side_of(p);
        if self.may_change(team, false)
            && let Some((i, _)) = self.best_on_bench(team, self.s.position[p])
        {
            self.change(input, p, i, SubReason::Injury);
            self.s.stops_left[team] -= 1;
            return;
        }
        let had_ball = self.s.carrier == p && matches!(self.s.ball, Ball::Held);
        self.leave(p);
        self.fill_hole(input, p);
        if had_ball {
            let (x, y) = (self.s.ball_x, self.s.ball_y);
            self.drop_ball(p, x, y);
        }
    }

    pub(crate) fn send_off(&mut self, input: &MatchInput, p: usize) {
        let team = side_of(p);
        self.leave(p);
        if p == team * SIDE && self.may_change(team, false) {
            // a substitute goalkeeper comes on for an outfield player
            if let Some((i, _)) = self
                .best_on_bench(team, Position::Goalkeeper)
                .filter(|&(_, level)| level >= KEEPER_LEVEL)
            {
                let out = self.most_advanced(team);
                self.change(input, out, i, SubReason::Tactical);
                self.s.stops_left[team] -= 1;
                self.shift_player(input, out, p);
                self.after_departure(input, team);
                return;
            }
        }
        self.fill_hole(input, p);
    }

    /// Place `p` is empty and nobody comes on: someone takes the gloves, or a forward drops back.
    fn fill_hole(&mut self, input: &MatchInput, p: usize) {
        let team = side_of(p);
        if p == team * SIDE {
            let position = Position::Goalkeeper as usize;
            let mut best = None;
            for q in p + 1..p + SLOTS {
                if self.s.on[q] {
                    let who = usize::from(self.s.who[q]) % MAX_SQUAD;
                    let level = self.s.levels[team][who][position];
                    if best.is_none_or(|(l, _)| level > l) {
                        best = Some((level, q));
                    }
                }
            }
            if let Some((_, q)) = best {
                self.shift_player(input, q, p);
                self.note(Kind::TakesGloves, p, None);
                self.fill_hole(input, q);
                return;
            }
        } else {
            self.cover(input, p);
        }
        self.after_departure(input, team);
    }

    /// Outfield place `p` is empty: the second most advanced player drops back into a defensive
    /// one, the most advanced takes that of a lone forward.
    pub(crate) fn cover(&mut self, input: &MatchInput, p: usize) {
        let team = side_of(p);
        let first = self.most_advanced(team);
        let second = self.best_of(
            team,
            |engine, q| {
                if q == first { -1.0 } else { engine.s.depth[q] }
            },
        );
        if !self.s.on[first] || !self.s.on[second] || first == second {
            return;
        }
        let depth = |q: usize| self.s.depth[q];
        if depth(p) < 0.5 && depth(second) > 0.5 {
            self.shift_player(input, second, p);
        } else if depth(p) > 0.8 && depth(first) <= 0.8 {
            self.shift_player(input, first, p);
        }
    }

    fn after_departure(&mut self, input: &MatchInput, team: usize) {
        self.check_numbers();
        if !self.s.abandoned {
            self.adapt(input, team);
            self.adapt(input, 1 - team);
        }
    }

    fn most_advanced(&self, team: usize) -> usize {
        self.best_of(team, |engine, p| engine.s.depth[p])
    }

    /// Moves a player from place `from` to the empty place `to`, his state unchanged.
    fn shift_player(&mut self, input: &MatchInput, from: usize, to: usize) {
        let team = side_of(from);
        let i = usize::from(self.s.who[from]) % MAX_SQUAD;
        let s = &self.s;
        let (energy, metres, load) = (s.energy[from], s.metres[from], s.load[from]);
        let sound = s.sound[from];
        let (x, y) = (s.x[from], s.y[from]);
        self.enter(input, to, i);
        self.s.energy[to] = energy;
        self.s.metres[to] = metres;
        self.s.load[to] = load;
        self.s.sound[to] = sound;
        self.refresh(to);
        (self.s.x[to], self.s.y[to]) = (x, y);
        (self.s.to_x[to], self.s.to_y[to]) = (x, y);
        self.empty(from);
        debug_assert!(self.s.status[team][i] == Status::Playing && self.s.who[from] == NOBODY);
        if self.s.carrier == from {
            self.s.carrier = to;
        }
        if self.s.last_touch == from {
            self.s.last_touch = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{PlayerInput, TeamInput, Weather};
    use ofm_rules::{Attr, ELEVEN, Orders, RuleSet, Tendencies};

    fn level_teams(rules: &RuleSet) -> MatchInput {
        let formation = rules.tactics.formations[0].clone();
        let players = (formation.slots.iter())
            .map(|slot| {
                let mut positions = [0; Position::COUNT];
                positions[slot.position as usize] = 20;
                PlayerInput {
                    attrs: [12; Attr::COUNT],
                    positions,
                    height_cm: 180,
                    condition: 100,
                    orders: Tendencies::default(),
                }
            })
            .collect();
        let team = TeamInput {
            formation,
            roles: [Tendencies::default(); ELEVEN],
            orders: Orders::default(),
            players,
        };
        MatchInput {
            seed: 1,
            teams: [team.clone(), team],
            neutral: true,
            weather: Weather::Calm,
            strictness: 0,
            stakes: 0,
            tie: None,
            squad: rules.defaults.squad,
        }
    }

    #[test]
    fn a_player_who_plays_on_hurt_stays_hurt_in_another_place() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut rules = RuleSet::load_dir(&data).unwrap();
        rules.matches.severities.retain(|s| s.plays_on);
        let input = level_teams(&rules);
        let mut engine = Engine::new(&rules.matches);
        engine.set_up(&input);
        let (from, to) = (SLOTS - 1, SLOTS - 2);
        engine.leave(to);
        engine.hurt(&input, from);
        let share = |engine: &Engine, p: usize| engine.s.form[p] / engine.s.fit[p];
        let hurt = share(&engine, from);
        engine.shift_player(&input, from, to);
        assert!(hurt < 1.0 && share(&engine, to) == hurt, "{hurt}");
    }
}
