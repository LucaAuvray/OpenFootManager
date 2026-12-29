//! Every order changes the way a team plays, in the direction it says.

mod common;

use common::{Totals, fixture, mass, rules};
use ofm_match::{Engine, Event, Kind, MatchInput, shot};
use ofm_rules::Orders;

const MATCHES: u64 = 240;

/// The same matches with a low and a high order of the home team.
fn both(set: impl Fn(&mut Orders, i8) + Sync) -> [Totals; 2] {
    let rules = rules();
    [-2, 2].map(|level| {
        mass(&rules, MATCHES, |seed| {
            let mut input = fixture(&rules, seed, 130, 130);
            set(&mut input.teams[0].orders, level);
            input
        })
    })
}

fn rises(name: &str, [low, high]: &[Totals; 2], by: f64, figure: impl Fn(&Totals) -> f64) {
    let (low, high) = (figure(low), figure(high));
    eprintln!("{name} : {low:.3} puis {high:.3}");
    assert!(high > low * by, "{name} : {low:.3} puis {high:.3}");
}

#[test]
fn a_high_line_wins_the_ball_higher_and_catches_forwards_offside() {
    let t = both(|o, level| o.height = level);
    rises("hors-jeu adverses", &t, 1.3, |t| t.mean("away offsides"));
    rises("ballons gagnés à", &t, 1.05, |t| {
        t.share("home win metres", "home wins of the ball")
    });
}

#[test]
fn pressing_wins_balls_near_the_opposing_goal_and_tires() {
    let t = both(|o, level| o.pressing = level);
    rises("ballons gagnés haut", &t, 1.1, |t| {
        t.mean("home high wins")
    });
    rises("énergie dépensée", &t, 1.02, |t| {
        1.0 - t.share("home energy", "home full")
    });
}

#[test]
fn width_brings_crosses() {
    let t = both(|o, level| o.width = level);
    rises("centres", &t, 1.1, |t| t.mean("home crosses"));
}

#[test]
fn a_high_tempo_shortens_the_time_on_the_ball() {
    let t = both(|o, level| o.tempo = level);
    // low tempo against high: the time falls, so its inverse rises
    rises("passes par seconde de possession", &t, 1.1, |t| {
        t.share("home links", "home link seconds")
    });
}

#[test]
fn direct_play_lengthens_the_passes() {
    let t = both(|o, level| o.directness = level);
    rises("longueur des passes", &t, 1.07, |t| {
        t.share("home pass metres", "home passes")
    });
}

/// Mean of `figure` over the events of the home player in slot `slot`, and how many events a match
/// gives it, for a low and a high level of a personal order.
fn personal(
    slot: usize,
    set: impl Fn(&mut MatchInput, i8),
    figure: impl Fn(&Event) -> Option<f64>,
) -> [(f64, f64); 2] {
    let rules = rules();
    let mut engine = Engine::new(&rules.matches);
    [-2, 2].map(|level| {
        let (mut sum, mut count) = (0.0, 0.0);
        for seed in 0..MATCHES {
            let mut input = fixture(&rules, seed, 130, 130);
            set(&mut input, level);
            let trace = engine.play(&input);
            for value in (trace.events().iter())
                .filter(|e| usize::from(e.actor) == slot)
                .filter_map(&figure)
            {
                sum += value;
                count += 1.0;
            }
        }
        (sum / count, count / MATCHES as f64)
    })
}

#[test]
fn personal_orders_move_a_player_and_change_his_choices() {
    // the second player of every formation is a defender, the last one a forward
    let [(back, _), (up, _)] = personal(
        1,
        |i, level| i.teams[0].players[1].orders.forward = level,
        |e| (e.kind == Kind::Pass).then(|| f64::from(e.from.0) / 2.0),
    );
    eprintln!("position moyenne du défenseur : {back:.1} puis {up:.1}");
    assert!(up > back + 2.0);

    let far = |e: &Event| {
        let long = 210 - e.from.0.min(210) > 36;
        matches!(e.kind, Kind::Shot(_))
            .then_some(f64::from(u8::from(long && e.flags & shot::FREE_KICK == 0)))
    };
    let [(few, _), (many, _)] = personal(
        10,
        |i, level| i.teams[0].players[10].orders.long_shots = level,
        far,
    );
    eprintln!("part de tirs lointains : {few:.3} puis {many:.3}");
    assert!(many > few * 1.2);

    let ran = |e: &Event| (e.kind == Kind::Leaves).then(|| f64::from(e.quality) * 10.0);
    let [(tied, _), (free, _)] = personal(
        2,
        |i, level| i.teams[0].players[2].orders.freedom = level,
        ran,
    );
    eprintln!("mètres parcourus : {tied:.0} puis {free:.0}");
    assert!(free > tied * 1.01);
}

/// The price: markers drawn out of the block leave room behind them.
#[test]
fn tight_marking_leaves_the_other_team_fewer_passes() {
    let rules = rules();
    let t = [2, -2].map(|level| {
        mass(&rules, 2_000, |seed| {
            let mut input = fixture(&rules, seed, 130, 130);
            for p in &mut input.teams[0].players {
                p.orders.marking = level;
            }
            input
        })
    });
    rises("passes adverses réussies", &t, 1.008, |t| {
        t.mean("away completed")
    });
}

/// Every order has its price: between equals, none makes the winner by itself.
#[test]
fn no_order_is_a_free_win() {
    type Set = fn(&mut Orders, i8);
    let orders: [(&str, Set); 5] = [
        ("hauteur", |o, l| o.height = l),
        ("pressing", |o, l| o.pressing = l),
        ("largeur", |o, l| o.width = l),
        ("rythme", |o, l| o.tempo = l),
        ("jeu direct", |o, l| o.directness = l),
    ];
    let rules = rules();
    let points = |set: Set, level: i8| {
        let t = mass(&rules, 1_500, |seed| {
            let mut input = fixture(&rules, seed, 130, 130);
            input.neutral = true;
            set(&mut input.teams[0].orders, level);
            input
        });
        3.0 * t.mean("home wins") + t.mean("draws")
    };
    let neutral = points(|_, _| {}, 0);
    let mut free = Vec::new();
    for (name, set) in orders {
        for level in [-2, 2] {
            let gain = points(set, level) - neutral;
            eprintln!("{name} {level:+} : {gain:+.2} point par match");
            if gain.abs() > 0.35 {
                free.push(format!("{name} {level:+} : {gain:+.2}"));
            }
        }
    }
    assert!(free.is_empty(), "{free:?}");
}

/// Points a match of the home team, over the same matches with and without `set`.
fn points_lost(set: impl Fn(&mut MatchInput) + Sync) -> f64 {
    let rules = rules();
    let of = |changed: bool| {
        let t = mass(&rules, 2 * MATCHES, |seed| {
            let mut input = fixture(&rules, seed, 130, 130);
            if changed {
                set(&mut input);
            }
            input
        });
        3.0 * t.mean("home wins") + t.mean("draws")
    };
    of(false) - of(true)
}

#[test]
fn a_team_that_plays_against_its_coach_loses_points() {
    let lost = points_lost(|input| {
        input.teams[0].spirit = -50;
        for p in &mut input.teams[0].players {
            p.drive = -2;
        }
    });
    eprintln!("vestiaire perdu : {lost:.2} point par match");
    assert!((0.15..=0.8).contains(&lost), "{lost:.2}");
}
