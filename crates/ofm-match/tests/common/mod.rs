//! Teams and mass simulation for the tests and the `measure` example.
#![allow(dead_code)] // each test binary uses its share

use std::path::Path;

use ofm_core::Rng;
use ofm_match::{
    Engine, Kind, MatchInput, PlayerInput, Report, ShotEnd, SubReason, TeamInput, Trace, Weather,
    pass, shot,
};
use ofm_rules::{Attr, ELEVEN, Orders, Position, RuleSet, Tendencies};

pub fn rules() -> RuleSet {
    RuleSet::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .expect("shipped rules load")
}

/// A player around a level, made for his position as the world generator makes them.
pub fn player(rules: &RuleSet, rng: &mut Rng, position: Position, tenths: i32) -> PlayerInput {
    let made_for = &rules.matches.positions;
    let keeper = position == Position::Goalkeeper;
    let own = (tenths + rng.range(-15, 15)) * 100 + 500;
    let mut attrs = [0; Attr::COUNT];
    for a in Attr::ALL {
        let value = match (keeper, Attr::GOALKEEPING.contains(&a)) {
            (false, true) => rng.range(1, 5),
            (true, false) => own.div_euclid(1_000) - 4 + rng.range(-3, 3),
            _ => (own + made_for.apart(position, a)).div_euclid(1_000) + rng.range(-3, 3),
        };
        attrs[a as usize] = value.clamp(1, 20) as u8;
    }
    let mut positions = [0; Position::COUNT];
    positions[position as usize] = 20;
    PlayerInput {
        attrs,
        positions,
        height_cm: (i32::from(made_for.height[position as usize]) + rng.range(-9, 9)) as u8,
        condition: 100,
        risk: 100,
        weak: None,
        orders: Tendencies::default(),
        drive: 0,
    }
}

/// Eleven players in their positions and a bench of nine, a goalkeeper among them.
pub fn team(rules: &RuleSet, rng: &mut Rng, formation: usize, tenths: i32) -> TeamInput {
    let formation = rules.tactics.formations[formation].clone();
    let roles: [Tendencies; ELEVEN] = std::array::from_fn(|i| {
        rules
            .tactics
            .role(&formation.slots[i].role)
            .unwrap()
            .tendencies
    });
    let bench = [
        Position::Goalkeeper,
        Position::CentreBack,
        Position::FullBack,
        Position::DefensiveMid,
        Position::CentralMid,
        Position::WideMid,
        Position::Winger,
        Position::Striker,
        Position::Striker,
    ];
    let starters = formation.slots.iter().map(|s| (s.position, tenths));
    let players = starters
        .chain(bench.map(|p| (p, tenths - 10)))
        .collect::<Vec<_>>();
    TeamInput {
        roles,
        orders: Orders::default(),
        players: (players.into_iter())
            .map(|(p, level)| player(rules, rng, p, level))
            .collect(),
        formation,
        spirit: 0,
    }
}

/// A match of the seed: levels in tenths, formations picked by the seed.
pub fn fixture(rules: &RuleSet, seed: u64, home: i32, away: i32) -> MatchInput {
    let mut rng = Rng::from_seed(ofm_core::mix64(seed ^ 0x5EED));
    let count = rules.tactics.formations.len() as u32;
    let (a, b) = (rng.below(count) as usize, rng.below(count) as usize);
    MatchInput {
        seed,
        teams: [
            team(rules, &mut rng, a, home),
            team(rules, &mut rng, b, away),
        ],
        neutral: false,
        weather: Weather::Calm,
        strictness: rng.range(-100, 100) as i8,
        stakes: 0,
        tie: None,
        squad: rules.defaults.squad,
        decisions: Vec::new(),
    }
}

/// Totals over many matches.
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub matches: f64,
    pub sums: Vec<(&'static str, f64)>,
}

impl Totals {
    pub fn add(&mut self, name: &'static str, value: f64) {
        match self.sums.iter_mut().find(|(n, _)| *n == name) {
            Some((_, sum)) => *sum += value,
            None => self.sums.push((name, value)),
        }
    }

    pub fn merge(&mut self, other: Totals) {
        self.matches += other.matches;
        for (name, value) in other.sums {
            self.add(name, value);
        }
    }

    pub fn sum(&self, name: &str) -> f64 {
        self.sums
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0.0, |(_, v)| *v)
    }

    pub fn mean(&self, name: &str) -> f64 {
        self.sum(name) / self.matches
    }

    pub fn share(&self, part: &str, whole: &str) -> f64 {
        self.sum(part) / self.sum(whole)
    }

    pub fn record(&mut self, input: &MatchInput, trace: &Trace, report: &Report) {
        self.matches += 1.0;
        let (h, a) = report.score.regulation;
        self.add("goals", f64::from(h + a));
        self.add("home goals", f64::from(h));
        self.add("home wins", f64::from(u8::from(h > a)));
        self.add("draws", f64::from(u8::from(h == a)));
        self.add("away wins", f64::from(u8::from(h < a)));
        for (i, t) in report.teams.iter().enumerate() {
            let own = |home, away| if i == 0 { home } else { away };
            self.add("shots", t.shots.into());
            self.add(own("home shots", "away shots"), t.shots.into());
            self.add("on target", t.on_target.into());
            self.add("blocked", t.blocked.into());
            self.add("woodwork", t.woodwork.into());
            self.add("expected", f64::from(t.expected) / 1000.0);
            self.add(
                own("home expected", "away expected"),
                f64::from(t.expected) / 1000.0,
            );
            self.add("passes", t.passes.into());
            self.add(own("home passes", "away passes"), t.passes.into());
            self.add("completed", t.completed.into());
            self.add(own("home completed", "away completed"), t.completed.into());
            self.add("crosses", t.crosses.into());
            self.add("corners", t.corners.into());
            self.add("throw-ins", t.throw_ins.into());
            self.add("goal kicks", t.goal_kicks.into());
            self.add("free kicks", t.free_kicks.into());
            self.add("penalties", t.penalties.into());
            self.add("fouls", t.fouls.into());
            self.add(own("home fouls", "away fouls"), t.fouls.into());
            self.add("offsides", t.offsides.into());
            self.add(own("home offsides", "away offsides"), t.offsides.into());
            self.add("yellows", t.yellows.into());
            self.add("reds", t.reds.into());
            self.add("changes", t.substitutions.into());
            self.add("injuries", t.injuries.into());
        }
        self.add("in play", f64::from(report.in_play) / 120.0);
        self.add("length", f64::from(report.length) / 120.0);
        self.add("events", trace.events().len() as f64);
        for slot in input.teams.iter().flat_map(|t| &t.formation.slots[1..]) {
            match slot.position {
                Position::CentreBack => self.add("centre-back places", 1.0),
                Position::FullBack => self.add("full-back places", 1.0),
                _ => self.add("other places", 1.0),
            }
        }
        for g in &report.goals {
            let scorer = usize::from(g.scorer);
            let side = &input.teams[scorer / ofm_match::MAX_SQUAD];
            let own = side.players[scorer % ofm_match::MAX_SQUAD].positions;
            self.add(
                match Position::ALL.into_iter().find(|p| own[*p as usize] == 20) {
                    Some(Position::Striker) => "goals of strikers",
                    Some(Position::CentreBack | Position::FullBack) => "goals of defenders",
                    Some(Position::Winger | Position::WideMid) => "goals of wide players",
                    _ => "goals of midfielders",
                },
                1.0,
            );
            self.add("second half goals", f64::from(u8::from(g.period == 2)));
            let flag = |f: u8| f64::from(u8::from(g.flags & f != 0));
            self.add("headed goals", flag(shot::HEADER));
            self.add("penalty goals", flag(shot::PENALTY));
            self.add("set piece goals", flag(shot::SET_PIECE | shot::FREE_KICK));
            self.add(
                "assisted",
                f64::from(u8::from(g.assist != ofm_match::NOBODY)),
            );
        }
        for (i, line) in report.players.iter().enumerate().filter(|(_, l)| l.played) {
            let own = |home, away| if i < ofm_match::MAX_SQUAD { home } else { away };
            self.add("lines", 1.0);
            self.add("ratings", f64::from(line.rating.total()) / 100.0);
            self.add("tackles", line.tackles.into());
            self.add(own("home tackles", "away tackles"), line.tackles.into());
            self.add("dribbles", line.dribbles.into());
            self.add("interceptions", line.interceptions.into());
            self.add(
                own("home interceptions", "away interceptions"),
                line.interceptions.into(),
            );
            self.add("recoveries", line.recoveries.into());
            self.add("clearances", line.clearances.into());
            self.add("aerials", line.aerials_won.into());
            self.add("miscontrols", line.miscontrols.into());
            if line.started && i % ofm_match::MAX_SQUAD != 0 {
                self.add("starters", 1.0);
                let own = &input.teams[i / ofm_match::MAX_SQUAD].players[i % ofm_match::MAX_SQUAD];
                let own = (Position::ALL.into_iter()).find(|p| own.positions[*p as usize] == 20);
                let names = match own {
                    Some(Position::Striker) => ("strikers", "booked strikers", "striker fouls"),
                    Some(Position::CentreBack) => {
                        ("centre-backs", "booked centre-backs", "centre-back fouls")
                    }
                    _ => ("other starters", "booked others", "other fouls"),
                };
                self.add(names.0, 1.0);
                self.add(names.1, f64::from(u8::from(line.yellow)));
                self.add(names.2, line.fouls.into());
                self.add("starter minutes", line.minutes.into());
            }
            if line.started && line.minutes >= 90 {
                self.add("full games", 1.0);
                self.add("energy left", f64::from(line.energy) / 1000.0);
                self.add(own("home full", "away full"), 1.0);
                self.add(
                    own("home energy", "away energy"),
                    f64::from(line.energy) / 1000.0,
                );
                if i % ofm_match::MAX_SQUAD != 0 {
                    self.add("runners", 1.0);
                    self.add("kilometres", f64::from(line.metres) / 1000.0);
                }
            }
        }
        let first_half = (trace.events().iter())
            .find(|e| e.kind == Kind::PeriodStart && e.value == 2)
            .map_or(0, |e| e.clock);
        for e in trace.events() {
            let chosen = matches!(e.kind, Kind::Substitution(r) if r != SubReason::Injury);
            let (team, i) = (
                usize::from(e.actor) / ofm_match::MAX_SQUAD,
                usize::from(e.actor) % ofm_match::MAX_SQUAD,
            );
            if chosen && i >= ELEVEN {
                self.add("substitutes taken off", 1.0);
            } else if chosen {
                self.add("starters taken off", 1.0);
                let (minute, _) = trace.minute(1 + u16::from(e.clock > first_half), e.clock);
                self.add("minutes of changes", minute.into());
                match input.teams[team].formation.slots[i].position {
                    Position::CentreBack => self.add("centre-backs taken off", 1.0),
                    Position::FullBack => self.add("full-backs taken off", 1.0),
                    _ => self.add("others taken off", 1.0),
                }
            }
        }
        // from a pass to the next one by its receiver: the flight, then the time on the ball
        for w in trace.events().windows(2) {
            let (given, next) = (w[0], w[1]);
            let links = given.kind == Kind::Pass && next.kind == Kind::Pass;
            if links && given.team() == 0 && next.actor == given.other {
                self.add("home links", 1.0);
                self.add(
                    "home link seconds",
                    f64::from(next.clock - given.clock) / 2.0,
                );
            }
        }
        for e in trace.events() {
            let own = |home, away| if e.team() == 0 { home } else { away };
            let seen = |x: u8| f64::from(if e.team() == 0 { x } else { 210 - x.min(210) }) / 2.0;
            match e.kind {
                Kind::Pass => {
                    let (dx, dy) = (
                        f64::from(e.to.0) - f64::from(e.from.0),
                        f64::from(e.to.1) - f64::from(e.from.1),
                    );
                    let length = (dx * dx + dy * dy).sqrt() / 2.0;
                    self.add("pass metres", length);
                    self.add(own("home pass metres", "away pass metres"), length);
                    self.add("expected completion", f64::from(e.chance) / 1000.0);
                    if e.flags & pass::HIGH != 0 && e.flags & pass::CROSS == 0 {
                        self.add("high passes", 1.0);
                    }
                    if e.flags & pass::CROSS != 0 {
                        self.add(own("home crosses", "away crosses"), 1.0);
                    }
                    if e.flags & pass::THROUGH != 0 {
                        self.add("through balls", 1.0);
                    }
                }
                Kind::Shot(end) => {
                    let (dx, dy) = (105.0 - seen(e.from.0), f64::from(e.from.1) / 2.0 - 34.0);
                    let away = (dx * dx + dy * dy).sqrt();
                    self.add("shot metres", away);
                    if away > 18.0 && e.flags & shot::FREE_KICK == 0 {
                        self.add("long shots", 1.0);
                        self.add(own("home long shots", "away long shots"), 1.0);
                    }
                    if e.flags & shot::HEADER != 0 {
                        self.add("headers", 1.0);
                    }
                    if e.flags & shot::PENALTY != 0 {
                        self.add("penalty shots", 1.0);
                        self.add("penalties in", f64::from(u8::from(end == ShotEnd::Goal)));
                    }
                }
                Kind::Substitution(SubReason::Tired) if e.clock <= first_half => {
                    self.add("half-time changes", 1.0);
                }
                Kind::Recovery | Kind::Interception | Kind::Challenge(_) => {
                    self.add(own("home wins of the ball", "away wins of the ball"), 1.0);
                    self.add(own("home win metres", "away win metres"), seen(e.from.0));
                    if seen(e.from.0) > 60.0 {
                        self.add(own("home high wins", "away high wins"), 1.0);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Plays `count` matches made by `make` from their seed, on all cores.
pub fn mass(rules: &RuleSet, count: u64, make: impl Fn(u64) -> MatchInput + Sync) -> Totals {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()) as u64;
    let make = &make;
    let parts: Vec<Totals> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mut engine = Engine::new(&rules.matches);
                    let mut totals = Totals::default();
                    for seed in (t..count).step_by(threads as usize) {
                        let input = make(seed);
                        let trace = engine.play(&input);
                        let report = Report::new(trace, &rules.matches);
                        totals.record(&input, trace, &report);
                    }
                    totals
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut all = Totals::default();
    for part in parts {
        all.merge(part);
    }
    all
}
