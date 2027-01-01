//! The match engine as a whole: reproducible, sane in every situation, explained by its trace.

mod common;

use common::{fixture, rules, team};
use ofm_core::{Rng, mix64};
use ofm_match::{
    Cause, ChallengeEnd, Engine, Event, Kind, MAX_SQUAD, MatchInput, NOBODY, Report, ShotEnd,
    TieInput, Trace, Weather, shot,
};
use ofm_rules::{AilmentKind, MatchRules, RuleSet, Tie};

/// Replays a trace event by event and checks that it could have happened.
fn check(trace: &Trace, input: &MatchInput, rules: &MatchRules) {
    let mut on = [[false; MAX_SQUAD]; 2];
    let mut gone = [[false; MAX_SQUAD]; 2];
    let mut booked = [[false; MAX_SQUAD]; 2];
    let (mut changes, mut stops, mut last_stop) = ([0u8; 2], [0u8; 2], [None::<u16>; 2]);
    for (t, side) in on.iter_mut().enumerate() {
        side[..input.teams[t].players.len().min(11)].fill(true);
    }
    let (mut clock, mut period, mut between) = (0u16, 0u16, true);
    let seat = |p: u8| (usize::from(p) / MAX_SQUAD, usize::from(p) % MAX_SQUAD);
    let mut leaving = None;
    let mut stopped = false;
    for e in trace.events() {
        assert!(
            !stopped || matches!(e.kind, Kind::Leaves | Kind::PeriodEnd),
            "the match is stopped: {e:?}"
        );
        assert!(e.clock >= clock, "the clock goes back: {e:?}");
        clock = e.clock;
        let (t, i) = seat(e.actor);
        let playing = |on: &[[bool; MAX_SQUAD]; 2], p: u8| {
            let (t, i) = seat(p);
            on[t][i]
        };
        match e.kind {
            Kind::PeriodStart => {
                assert_eq!(e.value, period + 1);
                period = e.value;
                between = false;
                continue;
            }
            Kind::PeriodEnd => {
                between = true;
                continue;
            }
            Kind::Abandoned => {
                assert!(on[t].iter().filter(|&&p| p).count() < 7);
                stopped = true;
                continue;
            }
            _ => {}
        }
        if let Kind::Substitution(_) = e.kind {
            assert_eq!(leaving, Some(e.actor), "he leaves, then the other comes on");
            let (_, j) = seat(e.other);
            assert_eq!(t, seat(e.other).0);
            assert!(!on[t][j] && !gone[t][j], "comes on once: {e:?}");
            on[t][j] = true;
            changes[t] += 1;
            if !between && last_stop[t].is_none_or(|c| e.clock - c > 200) {
                stops[t] += 1;
                last_stop[t] = Some(e.clock);
            }
            continue;
        }
        if e.kind == Kind::Leaves {
            assert!(on[t][i], "leaves the pitch he is on: {e:?}");
            on[t][i] = false;
            gone[t][i] = true;
            leaving = Some(e.actor);
            continue;
        }
        // cards and gloves come right before or after a departure
        let actor_out = matches!(e.kind, Kind::TakesGloves | Kind::SecondYellow | Kind::Red);
        assert!(
            actor_out || playing(&on, e.actor),
            "acts off the pitch: {e:?}"
        );
        let other_out = matches!(e.kind, Kind::TakesGloves | Kind::Recovery | Kind::Foul);
        if e.other != NOBODY && !other_out && !matches!(e.kind, Kind::Pass) {
            assert!(playing(&on, e.other), "partner off the pitch: {e:?}");
        }
        assert!(e.chance <= 1000 && e.quality <= 1000, "{e:?}");
        match e.kind {
            Kind::Yellow => {
                assert!(!booked[t][i]);
                booked[t][i] = true;
            }
            Kind::SecondYellow => assert!(booked[t][i]),
            _ => {}
        }
        let count = |t: usize| on[t].iter().filter(|&&p| p).count();
        assert!(count(0) <= 11 && count(1) <= 11);
    }
    let extra = u8::from(period > 2);
    for t in 0..2 {
        assert!(
            changes[t] <= input.squad.substitutions + extra * input.squad.extra_time_substitutions
        );
        assert!(stops[t] <= input.squad.windows + extra * input.squad.extra_time_substitutions);
    }
    consistent(&Report::new(trace, rules), trace);
}

/// The statistics add up with one another and with the trace.
fn consistent(report: &Report, trace: &Trace) {
    let scored = |t: usize| {
        (trace.events().iter())
            .filter(|e| e.kind == Kind::Shot(ShotEnd::Goal) && e.team() == t)
            .count() as u16
    };
    for t in 0..2 {
        let own = &report.players[t * MAX_SQUAD..][..MAX_SQUAD];
        let sum = |f: fn(&ofm_match::PlayerLine) -> u16| own.iter().map(f).sum::<u16>();
        let team = &report.teams[t];
        assert_eq!(sum(|p| p.goals), scored(t));
        assert_eq!(sum(|p| p.shots), team.shots);
        assert_eq!(sum(|p| p.on_target), team.on_target);
        assert_eq!(sum(|p| p.passes), team.passes);
        assert_eq!(sum(|p| p.completed), team.completed);
        assert_eq!(sum(|p| p.fouls), team.fouls);
        assert_eq!(sum(|p| p.offsides), team.offsides);
        assert_eq!(sum(|p| u16::from(p.red)), team.reds);
        assert!(sum(|p| p.assists) <= sum(|p| p.goals));
        assert!(team.completed <= team.passes && team.on_target <= team.shots);
        for p in own.iter().filter(|p| p.played) {
            assert!((100..=1000).contains(&p.rating.total()));
            assert!(p.minutes >= 1 && p.minutes <= 120, "{} minutes", p.minutes);
        }
    }
    // nobody plays on once the match is stopped
    let mut period = 0;
    for e in trace.events() {
        match e.kind {
            Kind::PeriodStart => period = e.value,
            Kind::Abandoned => {
                let (stopped, _) = trace.minute(period, e.clock);
                assert!(report.players.iter().all(|p| p.minutes <= stopped));
            }
            _ => {}
        }
    }
    assert_eq!(report.goals.len() as u16, scored(0) + scored(1));
    if report.abandoned_by.is_none() {
        let (r, e) = (
            report.score.regulation,
            report.score.extra.unwrap_or((0, 0)),
        );
        assert_eq!(
            (u16::from(r.0 + e.0), u16::from(r.1 + e.1)),
            (scored(0), scored(1))
        );
    }
    assert!(report.in_play > 0 && report.in_play < report.length);
}

fn play_all(
    rules: &RuleSet,
    matches: &MatchRules,
    inputs: impl Iterator<Item = MatchInput>,
) -> Vec<Report> {
    let mut engine = Engine::new(matches);
    let _ = rules;
    (inputs)
        .map(|input| {
            let trace = engine.play(&input);
            check(trace, &input, matches);
            Report::new(trace, matches)
        })
        .collect()
}

#[test]
fn a_match_depends_on_its_input_alone() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let inputs: Vec<_> = (0..40).map(|s| fixture(&rules, s, 130, 120)).collect();
    let first: Vec<_> = inputs
        .iter()
        .map(|i| engine.play(i).fingerprint())
        .collect();
    // the same engine in another order, then a new engine
    for (input, print) in inputs.iter().zip(&first).rev() {
        assert_eq!(engine.play(input).fingerprint(), *print);
        assert_eq!(
            Engine::new(&rules.matches).play(input).fingerprint(),
            *print
        );
    }
    let mut distinct = first.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), first.len(), "every seed its match");
}

/// Golden value: any change of the engine or of its data moves it. Update it knowingly.
const ENGINE_FINGERPRINT: u64 = 942_315_196_167_506_400;

#[test]
fn the_engine_plays_the_matches_it_played() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let all = (0..20).fold(0, |all, seed| {
        let input = fixture(&rules, seed, 130, 120);
        mix64(all ^ u64::from(engine.play(&input).fingerprint()))
    });
    assert_eq!(all, ENGINE_FINGERPRINT);
}

#[test]
fn matches_hold_together_whatever_the_teams() {
    let rules = rules();
    let weathers = [Weather::Calm, Weather::Rain, Weather::Wind, Weather::Heat];
    let inputs = (0..300u64).map(|seed| {
        let levels = [[130, 130], [160, 60], [10, 200], [200, 200], [10, 10]][seed as usize % 5];
        let mut input = fixture(&rules, seed, levels[0], levels[1]);
        input.weather = weathers[seed as usize % 4];
        input.stakes = (seed % 4) as u8;
        input.neutral = seed % 3 == 0;
        input.strictness = [-100, 0, 100][seed as usize % 3];
        if seed % 7 == 0 {
            input.teams[0].players.truncate(11); // no bench
            input.teams[1]
                .players
                .iter_mut()
                .for_each(|p| p.condition = 0);
        }
        input
    });
    play_all(&rules, &rules.matches, inputs);
}

#[test]
fn teams_reduced_by_cards_and_injuries_play_on_down_to_seven() {
    let rules = rules();
    let mut harsh = rules.matches.clone();
    harsh.referee.red = 0.25;
    harsh.injury.challenge = 0.1;
    let inputs = (0..200u64).map(|seed| {
        let mut input = fixture(&rules, seed, 130, 130);
        if seed % 2 == 0 {
            input.teams[1].players.truncate(11);
        }
        input
    });
    let reports = play_all(&rules, &harsh, inputs);
    let stopped: Vec<_> = reports
        .iter()
        .filter(|r| r.abandoned_by.is_some())
        .collect();
    assert!(!stopped.is_empty() && stopped.len() < reports.len());
    for r in stopped {
        let (h, a) = r.score.regulation;
        let (loser, winner) = if r.abandoned_by == Some(0) {
            (h, a)
        } else {
            (a, h)
        };
        assert!(
            winner >= loser + 3,
            "a stopped match is lost by three at least: {h}-{a}"
        );
    }
}

/// A foul that hurts the seventh player stops the match: no free kick, no penalty.
#[test]
fn nothing_is_played_once_a_match_is_stopped() {
    let rules = rules();
    let mut harsh = rules.matches.clone();
    harsh.ailments.retain(|a| !a.plays_on);
    harsh.injury.foul = 0.6;
    harsh.referee.red = 0.0;
    let inputs = (0..60u64).map(|seed| {
        let mut input = fixture(&rules, seed, 130, 130);
        input.teams.iter_mut().for_each(|t| t.players.truncate(8));
        input
    });
    let reports = play_all(&rules, &harsh, inputs);
    assert!(reports.iter().filter(|r| r.abandoned_by.is_some()).count() > 50);
}

#[test]
fn an_outfield_player_takes_the_gloves_when_no_goalkeeper_is_left() {
    let rules = rules();
    let mut harsh = rules.matches.clone();
    harsh.referee.foul_in_area = 3.0;
    harsh.referee.red = 0.2;
    harsh.injury.strain = 0.004;
    let mut engine = Engine::new(&harsh);
    let mut gloves = 0;
    for seed in 0..60 {
        let mut input = fixture(&rules, seed, 130, 130);
        input.teams.iter_mut().for_each(|t| t.players.truncate(11));
        let trace = engine.play(&input);
        check(trace, &input, &harsh);
        for (i, e) in trace.events().iter().enumerate() {
            if e.kind == Kind::TakesGloves {
                gloves += 1;
                // from then on he is the goalkeeper of every shot
                let faced = trace.events()[i..]
                    .iter()
                    .take_while(|n| n.kind != Kind::Leaves);
                for n in
                    faced.filter(|n| matches!(n.kind, Kind::Shot(ShotEnd::Goal | ShotEnd::Saved)))
                {
                    assert!(n.team() == e.team() || n.other == e.actor);
                }
            }
        }
    }
    assert!(gloves > 0);
}

#[test]
fn a_team_of_fewer_than_seven_does_not_play() {
    let rules = rules();
    let mut input = fixture(&rules, 1, 130, 130);
    input.teams[1].players.truncate(6);
    let mut engine = Engine::new(&rules.matches);
    let trace = engine.play(&input);
    let report = Report::new(trace, &rules.matches);
    assert_eq!(report.abandoned_by, Some(1));
    assert_eq!(report.score.regulation, (3, 0));
}

/// Injuries of 1 500 matches between players at this risk, with this weak spot.
fn injuries(rules: &RuleSet, risk: u8, weak: Option<u8>) -> Vec<Event> {
    let mut engine = Engine::new(&rules.matches);
    let mut found = Vec::new();
    for seed in 0..1_500 {
        let mut input = fixture(rules, seed, 130, 130);
        for p in input.teams.iter_mut().flat_map(|t| &mut t.players) {
            (p.risk, p.weak) = (risk, weak);
        }
        let hurt = engine.play(&input).events().iter();
        found.extend(hurt.filter(|e| e.kind == Kind::Injury));
    }
    found
}

#[test]
fn fragile_players_are_hurt_more_often_and_weak_spots_give_way_again() {
    let rules = rules();
    let row = |name: &str| {
        let found = rules.matches.ailments.iter().position(|a| a.name == name);
        found.unwrap() as u8
    };
    let thigh = row("élongation à la cuisse");
    let (usual, fragile, weak) = (
        injuries(&rules, 100, None),
        injuries(&rules, 200, None),
        injuries(&rules, 100, Some(thigh)),
    );
    let twice = fragile.len() as f64 / usual.len() as f64;
    assert!((1.75..2.25).contains(&twice), "{twice}");
    assert_eq!(injuries(&rules, 0, None).len(), 0);
    let share = |all: &[Event]| {
        let same = all.iter().filter(|e| e.quality == u16::from(thigh)).count();
        same as f64 / all.len() as f64
    };
    assert!(
        share(&weak) > 1.8 * share(&usual),
        "{} {}",
        share(&weak),
        share(&usual)
    );
    for e in &usual {
        let ailment = &rules.matches.ailments[usize::from(e.quality)];
        assert_ne!(ailment.family, AilmentKind::Wear, "en match");
        assert_eq!(e.flags == 1, ailment.plays_on);
        assert!((ailment.days[0]..=ailment.days[1]).contains(&e.value));
    }
}

#[test]
fn a_tie_goes_on_until_it_is_settled_as_its_rule_says() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let (mut extra, mut shootouts) = (0, 0);
    for seed in 0..400u64 {
        let mut input = fixture(&rules, seed, 130, 130);
        let before = (seed as u32 % 3, seed as u32 / 3 % 3);
        for rule in [
            Tie::ExtraTimeThenPenalties,
            Tie::Penalties,
            Tie::BetterRanked,
            Tie::ExtraTimeThenBetterRanked,
        ] {
            input.tie = Some(TieInput { rule, before });
            let trace = engine.play(&input);
            check(trace, &input, &rules.matches);
            let Report {
                score,
                abandoned_by,
                ..
            } = Report::new(trace, &rules.matches);
            if abandoned_by.is_some() {
                continue;
            }
            let total = |(h, a): (u8, u8)| (before.0 + u32::from(h), before.1 + u32::from(a));
            let (h, a) = total(score.regulation);
            let level = h == a;
            match rule {
                Tie::ExtraTimeThenPenalties => {
                    assert_eq!(score.extra.is_some(), level);
                    let e = score.extra.unwrap_or((0, 0));
                    extra += u32::from(level);
                    let still = level && e.0 == e.1;
                    assert_eq!(score.shootout.is_some(), still);
                }
                Tie::Penalties => {
                    assert!(score.extra.is_none());
                    assert_eq!(score.shootout.is_some(), level);
                }
                Tie::BetterRanked => assert!(score.extra.is_none() && score.shootout.is_none()),
                Tie::ExtraTimeThenBetterRanked => {
                    assert_eq!(score.extra.is_some(), level);
                    assert!(score.shootout.is_none());
                }
                Tie::BetterRankedUnlessLevel => unreachable!("one of the others before the match"),
            }
            if let Some((h, a)) = score.shootout {
                shootouts += 1;
                assert_ne!(h, a);
            }
        }
    }
    assert!(extra > 20 && shootouts > 20, "{extra} {shootouts}");
}

#[test]
fn a_draw_stands_without_a_tie() {
    let rules = rules();
    let inputs = (0..100).map(|s| fixture(&rules, s, 130, 130));
    let reports = play_all(&rules, &rules.matches, inputs);
    assert!(
        reports
            .iter()
            .all(|r| r.score.extra.is_none() && r.score.shootout.is_none())
    );
    assert!(
        reports
            .iter()
            .any(|r| r.score.regulation.0 == r.score.regulation.1)
    );
}

#[test]
fn a_penalty_is_shot_from_the_spot_and_a_goal_is_followed_by_a_kick_off() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let (mut penalties, mut goals) = (0, 0);
    for seed in 0..150 {
        let trace = engine.play(&fixture(&rules, seed, 130, 130));
        let mut live = trace
            .events()
            .iter()
            .filter(|e| !matches!(e.kind, Kind::Substitution(_) | Kind::Leaves | Kind::Injury));
        while let Some(e) = live.next() {
            match e.kind {
                Kind::Penalty => {
                    penalties += 1;
                    let kick = live.next().unwrap();
                    assert!(matches!(kick.kind, Kind::Shot(_)) && kick.flags & shot::PENALTY != 0);
                    assert_eq!(kick.team(), e.team());
                    let spot = if e.team() == 0 { 188 } else { 22 };
                    assert!(
                        kick.from.0.abs_diff(spot) <= 1 && kick.from.1 == 68,
                        "{kick:?}"
                    );
                    if kick.kind == Kind::Shot(ShotEnd::Goal) {
                        goals += 1;
                    }
                }
                Kind::Shot(ShotEnd::Goal) => {
                    let next = live.next().unwrap();
                    assert_eq!(next.kind, Kind::KickOff);
                    assert_ne!(next.team(), e.team());
                }
                _ => {}
            }
        }
    }
    assert!(penalties > 10 && goals > 5 && goals < penalties);
}

/// Mean goals of a team over many matches.
fn goals_for(rules: &RuleSet, change: impl Fn(&mut MatchInput)) -> (f64, f64) {
    let mut engine = Engine::new(&rules.matches);
    let (mut home, mut away) = (0u32, 0u32);
    let count = 400;
    for seed in 0..count {
        let mut input = fixture(rules, seed, 130, 130);
        input.neutral = true;
        change(&mut input);
        let score = Report::new(engine.play(&input), &rules.matches)
            .score
            .regulation;
        home += u32::from(score.0);
        away += u32::from(score.1);
    }
    (
        f64::from(home) / count as f64,
        f64::from(away) / count as f64,
    )
}

#[test]
fn what_should_help_a_team_helps_it() {
    let rules = &rules();
    // each change is measured on the same seeds, on its own thread
    type Change = (&'static str, fn(&mut MatchInput));
    let changes: [Change; 5] = [
        ("égalité", |_| {}),
        ("domicile", |i| i.neutral = false),
        ("fatigue adverse", |i| {
            i.teams[1].players.iter_mut().for_each(|p| p.condition = 40);
        }),
        ("à dix", |i| {
            i.teams[1].players.truncate(11);
            i.teams[1].players.pop();
        }),
        ("hors de leur poste", |i| {
            for p in i.teams[1].players.iter_mut().take(11) {
                p.positions = [2; ofm_rules::Position::COUNT];
            }
        }),
    ];
    let edges: Vec<(&str, f64)> = std::thread::scope(|scope| {
        let runs: Vec<_> = (changes.iter())
            .map(|&(name, change)| (name, scope.spawn(move || goals_for(rules, change))))
            .collect();
        (runs.into_iter())
            .map(|(name, run)| {
                let (home, away) = run.join().unwrap();
                eprintln!("{name} : {home:.2} - {away:.2}");
                (name, home - away)
            })
            .collect()
    });
    assert!(edges[0].1.abs() < 0.25, "teams alike on a neutral ground");
    for (name, edge) in &edges[1..] {
        assert!(*edge > edges[0].1 + 0.15, "{name}");
    }
}

#[test]
fn events_say_what_the_ball_did() {
    let rules = rules();
    let mut rng = Rng::from_seed(5);
    let mut input = fixture(&rules, 5, 130, 130);
    input.teams[0] = team(&rules, &mut rng, 1, 130);
    let mut engine = Engine::new(&rules.matches);
    let trace = engine.play(&input);
    let count = |f: fn(&&Event) -> bool| trace.events().iter().filter(f).count();
    assert!(count(|e| e.kind == Kind::Pass) > 500);
    assert!(count(|e| e.kind == Kind::Challenge(ChallengeEnd::Won)) > 5);
    assert_eq!(
        count(|e| e.kind == Kind::Leaves),
        22 + count(|e| matches!(e.kind, Kind::Substitution(_)))
    );
    assert_eq!(count(|e| e.kind == Kind::PeriodStart), 2);
}

#[test]
fn the_causes_of_a_result_add_up_to_the_goal_difference() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let value = |causes: &[(Cause, f32)], cause: Cause| {
        causes
            .iter()
            .find(|(c, _)| *c == cause)
            .map_or(0.0, |(_, v)| *v)
    };
    for seed in 0..120u64 {
        let mut input = fixture(&rules, seed, 160, 110);
        input.neutral = seed % 2 == 0;
        if seed % 3 == 0 {
            input.teams[1].players.truncate(11);
            input.teams[1].players.pop();
        }
        let trace = engine.play(&input);
        let report = Report::new(trace, &rules.matches);
        let causes = report.causes(&input, &rules.matches);
        let sum: f32 = causes.iter().map(|(_, v)| v).sum();
        let scored = |t: usize| {
            f32::from(
                report.players[t * MAX_SQUAD..][..MAX_SQUAD]
                    .iter()
                    .map(|p| p.goals)
                    .sum::<u16>(),
            )
        };
        assert!((sum - (scored(0) - scored(1))).abs() < 0.01, "{causes:?}");
        assert!(
            causes.windows(2).all(|w| w[0].1.abs() >= w[1].1.abs()),
            "the heaviest first"
        );
        assert!(value(&causes, Cause::Level) > 0.7);
        assert_eq!(value(&causes, Cause::Ground) > 0.0, !input.neutral);
        if seed % 3 == 0 && report.missing[0] == 0.0 {
            assert!(value(&causes, Cause::Numbers) > 1.0);
        }
    }
}

/// Rules at the edges of what is accepted: corner after corner, and the match still ends.
#[test]
fn endless_corners_do_not_break_a_match() {
    let mut rules = rules();
    let m = &mut rules.matches;
    (m.cross.cleared_out, m.cross.corner_delivery, m.cross.claim) = (1.0, 0.01, 0.0);
    (m.challenge.aerial_defender, m.challenge.aerial_foul) = (0.99, 0.0);
    m.shot.blocked_out = 1.0;
    let mut engine = Engine::new(&rules.matches);
    for seed in 0..60 {
        let trace = engine.play(&fixture(&rules, seed, 130, 130));
        let ends = (trace.events().iter()).filter(|e| e.kind == Kind::PeriodEnd);
        assert_eq!(ends.count(), 2);
    }
}

/// Law 11: nobody is offside from a goal kick, a throw-in or a corner; from a free kick, yes.
#[test]
fn a_free_kick_can_be_offside_but_no_other_restart() {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    let (mut from_free_kicks, mut from_others) = (0, 0);
    for seed in 0..400 {
        let trace = engine.play(&fixture(&rules, seed, 130, 130));
        for w in trace.events().windows(3) {
            if w[1].kind == Kind::Pass && w[2].kind == Kind::Offside {
                match w[0].kind {
                    Kind::FreeKick => from_free_kicks += 1,
                    Kind::GoalKick | Kind::ThrowIn | Kind::Corner => from_others += 1,
                    _ => {}
                }
            }
        }
    }
    eprintln!("hors-jeu sur coup franc : {from_free_kicks}");
    assert!(from_free_kicks > 0);
    assert_eq!(from_others, 0);
}
