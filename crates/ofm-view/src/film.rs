//! A match seen from above, frame by frame, from its trace.

use ofm_match::{Event, Kind, MAX_SQUAD, NOBODY, ShotEnd, shot};
use ofm_sim::Replay;
use ofm_world::{Fixture, MatchSheet, World};

use crate::matches::{minute_text, turning_point};
use crate::view::{Film, Frame};
use crate::{name_of, team_name};

/// Size of the pitch, in half-metres.
pub const PITCH: (u8, u8) = (210, 136);

/// Where a place of a formation stands when the ball is at the centre.
fn stand(side: u8, depth: u8, home: bool, keeper: bool) -> (u8, u8) {
    let x = if keeper {
        8
    } else {
        38 + u16::from(depth) * 62 / 100
    };
    let y = u16::from(side) * u16::from(PITCH.1) / 100;
    let (x, y) = (x as u8, y.min(u16::from(PITCH.1)) as u8);
    if home {
        (x, y)
    } else {
        (PITCH.0 - x, PITCH.1 - y)
    }
}

/// `live` is the side of the human who plays it, and the moment he has reached.
pub fn film(
    w: &World,
    f: &Fixture,
    sheet: &MatchSheet,
    again: &Replay,
    live: Option<(usize, u16)>,
) -> Film {
    let periods = (again.trace.events().iter()).filter(|e| e.kind == Kind::PeriodEnd);
    let periods = periods.count() as u16;
    let teams = [f.home, f.away].map(|t| team_name(w, t));
    let club = |t: ofm_world::TeamId| &w.clubs[w.teams[t.index()].club.index()];
    let mut colors = [club(f.home).colors[0], club(f.away).colors[0]];
    let near = |a: [u8; 3], b: [u8; 3]| {
        let gap: u32 = a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(b))).sum();
        gap < 120
    };
    if near(colors[0], colors[1]) {
        colors[1] = club(f.away).colors[1];
    }
    let places = [0, 1].map(|side| {
        let formation = &w.rules.tactics.formations[usize::from(sheet.teams[side].formation)];
        (formation.slots.iter().enumerate())
            .map(|(i, s)| stand(s.side, s.depth, side == 0, i == 0))
            .collect()
    });

    let player = |id: u8| sheet.teams[Event::team_of(id)].players[usize::from(id) % MAX_SQUAD];
    let name = |id: u8| match id {
        NOBODY => String::new(),
        id => name_of(w, w.persons[player(id).index()].last_name).to_owned(),
    };
    let who = |id: u8| format!("{} ({})", name(id), teams[Event::team_of(id)]);
    let (mut period, mut score) = (1, (0, 0));
    let mut frames: Vec<Frame> = Vec::new();
    for e in again.trace.events() {
        if e.kind == Kind::PeriodStart {
            period = e.value;
        }
        if e.actor == NOBODY || e.kind == Kind::Leaves {
            continue;
        }
        let team = e.team();
        let mut big = false;
        let last = e.value == periods;
        let own = live.is_some_and(|(side, _)| side == team);
        let pause = live.is_some()
            && match e.kind {
                Kind::PeriodEnd => !last,
                Kind::Injury => own && e.flags == 0,
                _ => false,
            };
        let text = match e.kind {
            Kind::PeriodEnd => {
                big = true;
                let text = match e.value {
                    1 => "mi-temps",
                    3 => "mi-temps de la prolongation",
                    _ if last => "coup de sifflet final",
                    _ => "fin du temps réglementaire, prolongation",
                };
                Some(text.into())
            }
            Kind::Shot(end) => {
                let odds = (e.chance + 5) / 10;
                big = end == ShotEnd::Goal || odds >= 15;
                let how = if e.flags & shot::PENALTY != 0 {
                    "penalty de"
                } else if e.flags & shot::HEADER != 0 {
                    "tête de"
                } else {
                    "tir de"
                };
                let then = match end {
                    ShotEnd::Goal => {
                        if team == 0 {
                            score.0 += 1;
                        } else {
                            score.1 += 1;
                        }
                        format!("BUT ! {} - {}", score.0, score.1)
                    }
                    ShotEnd::Saved => "arrêté".into(),
                    ShotEnd::Blocked => "contré".into(),
                    ShotEnd::Wide => "à côté".into(),
                    ShotEnd::Woodwork => "sur le montant !".into(),
                };
                Some(format!(
                    "{how} {} : {then} ({odds} % de chances)",
                    who(e.actor)
                ))
            }
            Kind::Penalty => {
                big = true;
                Some(format!("penalty pour {}", teams[team]))
            }
            Kind::Corner => Some(format!("corner pour {}", teams[team])),
            Kind::Offside => Some(format!("hors-jeu de {}", who(e.actor))),
            Kind::ShootoutKick => {
                big = true;
                let end = if e.flags == 1 { "marqué" } else { "manqué" };
                Some(format!("tir au but de {} : {end}", who(e.actor)))
            }
            _ => turning_point(e, &who).inspect(|_| big = e.kind != Kind::Yellow),
        };
        frames.push(Frame {
            clock: e.clock.into(),
            minute: minute_text(again.trace.minute(period, e.clock)),
            from: e.from,
            to: e.to,
            team: team as u8,
            actor: (usize::from(e.actor) % MAX_SQUAD) as u8,
            name: name(e.actor),
            score,
            text,
            big,
            pause,
        });
    }
    // what comes after the next moment left to the coach may still change
    let next = live.and_then(|(_, clock)| {
        let ahead = |f: &Frame| f.pause && f.clock > u32::from(clock);
        frames.iter().position(ahead).map(|at| at + 1)
    });
    let more = next.is_some_and(|next| next < frames.len());
    frames.truncate(next.unwrap_or(frames.len()));
    Film {
        teams,
        colors,
        places,
        frames,
        live: live.map(|(_, clock)| clock),
        more,
    }
}
