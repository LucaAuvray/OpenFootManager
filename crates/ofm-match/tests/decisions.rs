//! What a coach asks for during a match: it changes what follows, never what was seen.

mod common;

use common::{fixture, rules};
use ofm_match::{Engine, Event, Kind, MAX_SQUAD, MatchInput, SubReason, TieInput, Trace};
use ofm_rules::{Call, Decision, Orders, RuleSet, Tie};

const ALL_OUT: Orders = Orders {
    height: 2,
    pressing: 2,
    width: 1,
    tempo: 2,
    directness: 1,
};

fn asked(input: &MatchInput, clock: u16, side: u8, call: Call) -> MatchInput {
    let mut input = input.clone();
    input.decisions.push(Decision { clock, side, call });
    input
}

fn until(trace: &Trace, clock: u16) -> Vec<Event> {
    let mut out = Vec::new();
    for e in trace.events().iter().take_while(|e| e.clock <= clock) {
        out.push(*e);
        if (e.kind, e.clock) == (Kind::PeriodEnd, clock) {
            break; // the changes of the break are still to come
        }
    }
    out
}

/// Who left and who came on, with the clock, for a side.
fn changes(trace: &Trace, side: usize) -> Vec<(u16, SubReason, u8, u8)> {
    let place = |p: u8| (usize::from(p) % MAX_SQUAD) as u8;
    (trace.events().iter())
        .filter(|e| e.team() == side)
        .filter_map(|e| match e.kind {
            Kind::Substitution(why) => Some((e.clock, why, place(e.actor), place(e.other))),
            _ => None,
        })
        .collect()
}

/// Clock of the end of a period.
fn end_of(trace: &Trace, period: u16) -> u16 {
    let mut ends = trace.events().iter().filter(|e| e.kind == Kind::PeriodEnd);
    ends.find(|e| e.value == period).expect("a period").clock
}

fn made(rules: &RuleSet, count: u64, mut look: impl FnMut(&mut Engine, MatchInput, Trace)) {
    let mut engine = Engine::new(&rules.matches);
    for seed in 0..count {
        let input = fixture(rules, seed, 130, 130);
        let whole = engine.play(&input).clone();
        look(&mut engine, input, whole);
    }
}

#[test]
fn a_decision_leaves_what_came_before_and_changes_what_follows() {
    let rules = rules();
    let (mut moved, mut asked_of) = (0, 0);
    made(&rules, 30, |engine, input, whole| {
        for clock in [0, 1, 700, 3000, end_of(&whole, 1), 8000, 10_500] {
            for call in [
                Call::Orders(ALL_OUT),
                Call::Assistant(false),
                Call::Change { off: 5, on: 13 },
            ] {
                let trace = engine.play(&asked(&input, clock, 1, call)).clone();
                assert_eq!(
                    until(&trace, clock),
                    until(&whole, clock),
                    "{clock} {call:?}"
                );
                if matches!(call, Call::Orders(_)) {
                    asked_of += 1;
                    moved += u32::from(trace != whole);
                }
            }
        }
    });
    assert!(moved * 100 >= asked_of * 95, "{moved} / {asked_of}");
}

#[test]
fn a_change_is_made_when_the_ball_is_next_dead() {
    let rules = rules();
    let mut quick = 0;
    made(&rules, 40, |engine, input, _| {
        let clock = 4000;
        let ask = asked(&input, clock, 0, Call::Change { off: 7, on: 14 });
        let trace = engine.play(&ask);
        let all = changes(trace, 0);
        let hurt = |c: &(u16, SubReason, u8, u8)| c.1 == SubReason::Injury && (c.2, c.3) != (7, 14);
        if all.iter().any(|c| hurt(c) && (c.2 == 7 || c.3 == 14)) {
            return; // one of the two was no longer there to change
        }
        let first = all.iter().find(|c| c.1 != SubReason::Injury);
        let first = first.unwrap_or_else(|| panic!("no change: {all:?}"));
        if (first.2, first.3) != (7, 14) {
            return; // one of the two was hurt first
        }
        assert!(first.0 > clock && first.1 == SubReason::Tactical, "{all:?}");
        quick += u32::from(first.0 < clock + 600);
    });
    assert!(quick >= 34, "{quick}");
}

#[test]
fn a_coach_who_makes_his_changes_makes_them_alone() {
    let rules = rules();
    made(&rules, 30, |engine, input, whole| {
        let chosen = |trace: &Trace, side| {
            let all = changes(trace, side).into_iter();
            all.filter(|c| c.1 == SubReason::Tired).count()
        };
        let alone = engine.play(&asked(&input, 0, 0, Call::Assistant(false)));
        assert_eq!(chosen(alone, 0), 0);
        let one = engine.play(&asked(&input, 1000, 0, Call::Change { off: 9, on: 17 }));
        assert_eq!(chosen(one, 0), 0);
        let again = asked(&input, 0, 0, Call::Assistant(false));
        let again = asked(&again, 3000, 0, Call::Assistant(true));
        let theirs = chosen(engine.play(&again), 1);
        assert!(chosen(&whole, 1) == 0 || theirs > 0);
    });
}

#[test]
fn changes_asked_at_once_take_one_stop_and_never_more_than_the_laws_allow() {
    let rules = rules();
    let mut seen = 0;
    made(&rules, 40, |engine, input, whole| {
        let mut ask = input.clone();
        let calls = [
            (3000, 1, 12),
            (3000, 2, 13),
            (3000, 3, 14),
            (4000, 4, 15),
            (end_of(&whole, 1), 5, 16),
            (6500, 6, 17), // six: the last one stays on the bench
        ];
        for (clock, off, on) in calls {
            ask = asked(&ask, clock, 0, Call::Change { off, on });
        }
        ask.decisions.sort_by_key(|d| d.clock);
        let trace = engine.play_until(&ask, 3900).clone();
        let bench = engine.bench(0);
        let hurt = |t: &Trace| changes(t, 0).iter().any(|c| c.1 == SubReason::Injury);
        let trace_of_all = engine.play(&ask);
        if hurt(trace_of_all) || changes(&trace, 0).len() < 3 {
            return;
        }
        seen += 1;
        assert_eq!((bench.changes, bench.stops), (2, 2));
        assert_eq!(changes(trace_of_all, 0).len(), 5);
    });
    assert!(seen > 20, "{seen}");
}

#[test]
fn a_match_stopped_shows_who_plays_and_what_can_be_changed() {
    let rules = rules();
    made(&rules, 40, |engine, mut input, _| {
        input.tie = Some(TieInput {
            rule: Tie::ExtraTimeThenPenalties,
            before: (0, 0),
        });
        let whole = engine.play(&input).clone();
        let half = end_of(&whole, 1);
        let last = whole.events().last().unwrap().clock;
        for clock in [0, 1, 777, half - 1, half, half + 1, 7000, 9000, last] {
            let part = engine.play_until(&input, clock).clone();
            let seen = until(&whole, clock);
            let stopped = part.events().iter().filter(|e| e.kind != Kind::Leaves);
            let whole_seen = seen.iter().filter(|e| e.kind != Kind::Leaves);
            // at 0, the kick-off has not been given
            assert!(clock == 0 || stopped.eq(whole_seen), "{clock}");
            for side in 0..2 {
                let bench = engine.bench(side);
                let done = changes(&part, side);
                let extra = whole
                    .events()
                    .iter()
                    .any(|e| e.kind == Kind::PeriodStart && e.value == 3)
                    && clock >= end_of(&whole, 2);
                let allowed = input.squad.substitutions
                    + u8::from(extra) * input.squad.extra_time_substitutions;
                assert_eq!(
                    usize::from(bench.changes),
                    usize::from(allowed) - done.len()
                );
                assert_eq!(
                    bench.rest,
                    clock == 0 || clock == half || {
                        let ends = |n| extra && clock == end_of(&whole, n);
                        ends(2) || ends(3)
                    },
                    "{clock}"
                );
                assert_eq!(bench.over, clock == last, "{clock}");
                for (_, _, off, on) in done {
                    assert!(!bench.waiting.contains(&on) && !bench.eleven.contains(&Some(off)));
                }
                let on = bench.eleven.iter().flatten().count();
                assert!((7..=11).contains(&on) || clock == last, "{on}");
                if clock == 0 {
                    let all: Vec<_> = (0..11).map(Some).collect();
                    assert_eq!(bench.eleven.to_vec(), all);
                    assert_eq!(bench.waiting, (11..20).collect::<Vec<u8>>());
                }
            }
        }
    });
}

#[test]
fn nobody_is_gone_before_it_is_seen() {
    let rules = rules();
    let (mut sent_off, mut hurt) = (0, 0);
    made(&rules, 150, |engine, mut input, _| {
        input.strictness = 100;
        let whole = engine.play(&input).clone();
        for e in whole.events() {
            match e.kind {
                Kind::Red | Kind::SecondYellow => sent_off += 1,
                Kind::Injury if e.flags == 0 => hurt += 1,
                _ => continue,
            }
            for clock in [e.clock.saturating_sub(20), e.clock - 1, e.clock] {
                let seen = until(&whole, clock);
                let mut on: Vec<u8> = (0..11).collect();
                for e in seen.iter().filter(|e| e.team() == 0) {
                    let place = |p: u8| (usize::from(p) % MAX_SQUAD) as u8;
                    match e.kind {
                        Kind::Leaves => on.retain(|p| *p != place(e.actor)),
                        Kind::Substitution(_) => on.push(place(e.other)),
                        _ => {}
                    }
                }
                engine.play_until(&input, clock);
                let mut shown: Vec<u8> = engine.bench(0).eleven.into_iter().flatten().collect();
                shown.sort_unstable();
                on.sort_unstable();
                assert_eq!(shown, on, "{clock}: {e:?}");
            }
        }
    });
    assert!(sent_off > 10 && hurt > 20, "{sent_off} {hurt}");
}
