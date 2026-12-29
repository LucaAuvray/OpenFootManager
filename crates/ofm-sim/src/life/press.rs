//! The press conferences of a human coach: what he is asked, and what his answers do.

use ofm_core::Rng;
use ofm_rules::Context;
use ofm_world::{Cause, ClubId, Conference, FixtureId, PersonId, QUESTIONS, Question, World};

use super::mood::{Climate, Group, climate};
use super::talks::{Draw, draws, feel, shift};

/// Recent results, in hundredths of a point more or less than expected, that make a run.
const RUN: i16 = 280;
/// Goals between two teams from which a match is one-sided.
pub(crate) const ONE_SIDED: i32 = 3;
/// Injured players from which the press counts them.
const MANY_HURT: usize = 5;

/// After a match of a human's team, the press asks him up to three questions; those he did not
/// answer after the last one are dropped.
pub(crate) fn convene(w: &mut World, club: ClubId, fixture: FixtureId, side: usize) {
    if let Some(manager) = w.manager_of(club) {
        let contexts = contexts(w, club, fixture, side);
        gather(w, manager, club, Some(fixture), &contexts);
    }
}

/// The press meets a coach who has just taken charge.
pub(crate) fn welcome(w: &mut World, manager: usize, club: ClubId) {
    gather(w, manager, club, None, &[(Context::Arrival, None)]);
}

/// What there is to ask about, the most pressing first.
fn contexts(
    w: &World,
    club: ClubId,
    fixture: FixtureId,
    side: usize,
) -> Vec<(Context, Option<PersonId>)> {
    let today = w.meta.today;
    let seat = w.seat(club);
    let group = Group::new(w, club, today);
    let score = w.fixtures[fixture.index()].score.expect("just played");
    let goals = [i32::from(score.home), i32::from(score.away)];
    let margin = goals[side] - goals[1 - side];
    let hurt = (group.mates.iter())
        .filter(|m| w.persons[m.person.index()].fit_from > today)
        .count();
    // the one the press knows best among those who are unhappy, or who want to leave
    let best_known = |of: &dyn Fn(PersonId) -> bool| {
        let known = |p: &PersonId| (w.persons[p.index()].reputation, std::cmp::Reverse(*p));
        (group.mates.iter().map(|m| m.person))
            .filter(|p| of(*p))
            .max_by_key(known)
    };
    let unhappy = best_known(&|p| w.persons[p.index()].mood < w.rules.life.mood.leave[1] - 7);
    let leaving = best_known(&|p| w.has_episode(p, Cause::WantsAway));
    let mut out = Vec::new();
    let mut add = |when: bool, context, about| {
        if when {
            out.push((context, about));
        }
    };
    add(seat.notice.is_some(), Context::Notice, None);
    let lost = climate(w, group.support(w)) == Climate::Lost;
    add(lost, Context::LostGroup, None);
    add(margin >= ONE_SIDED, Context::BigWin, None);
    add(margin <= -ONE_SIDED, Context::HeavyDefeat, None);
    add(leaving.is_some(), Context::Rumour, leaving);
    add(unhappy.is_some(), Context::Unhappy, unhappy);
    add(seat.form <= -RUN, Context::BadRun, None);
    add(seat.form >= RUN, Context::GoodRun, None);
    add(hurt >= MANY_HURT, Context::Injuries, None);
    let result = match margin {
        ..0 => Context::Defeat,
        0 => Context::Draw,
        _ => Context::Win,
    };
    add(margin.abs() < ONE_SIDED, result, None);
    out
}

fn gather(
    w: &mut World,
    manager: usize,
    club: ClubId,
    fixture: Option<FixtureId>,
    contexts: &[(Context, Option<PersonId>)],
) {
    let mut rng = draws(w, Draw::Press, club.0, w.meta.today);
    let mut questions = [None; QUESTIONS];
    // the match itself always comes up
    let last = contexts.len() - 1;
    let count = (1 + rng.below(QUESTIONS as u32) as usize).min(contexts.len());
    for (place, question) in questions.iter_mut().enumerate().take(count) {
        let at = if place + 1 == count { last } else { place };
        let (context, about) = contexts[at];
        let number = choose(w, manager, context, &mut rng);
        let q = Question {
            context,
            number,
            about,
            answer: None,
        };
        let asked = &mut w.managers[manager].asked;
        asked.rotate_right(1);
        asked[0] = q.key();
        *question = Some(q);
    }
    w.managers[manager].press = Some(Conference { fixture, questions });
}

/// A question of a topic he was not asked lately; the one he heard the longest ago otherwise.
fn choose(w: &World, manager: usize, context: Context, rng: &mut Rng) -> u8 {
    let count = w.rules.press.topic(context).questions.len();
    let asked = &w.managers[manager].asked;
    let heard = |number: u8| {
        let key = Question {
            context,
            number,
            about: None,
            answer: None,
        }
        .key();
        asked.iter().position(|a| *a == key)
    };
    let new: Vec<u8> = (0..count as u8).filter(|&n| heard(n).is_none()).collect();
    if new.is_empty() {
        let oldest = (0..count as u8).max_by_key(|&n| heard(n));
        return oldest.expect("a topic holds questions");
    }
    *rng.pick(&new)
}

/// What an answer did, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Echo {
    pub squad: i8,
    pub player: Option<(PersonId, i8)>,
    pub board: i8,
    pub fans: i8,
}

/// The coach answers question `at` of the conference with the reply `reply` of its topic.
pub(crate) fn answer(w: &mut World, manager: usize, club: ClubId, at: usize, reply: u8) -> Echo {
    let press = w.managers[manager].press.as_mut().expect("a conference");
    let q = press.questions[at].as_mut().expect("a question");
    q.answer = Some(reply);
    let (context, about) = (q.context, q.about);
    let topic = w.rules.press.topic(context);
    let tone = w.rules.press.tone(&topic.replies[usize::from(reply)]);
    let squad: Vec<PersonId> = (w.squad_at(w.senior_team(club), w.meta.today))
        .filter(|p| w.persons[p.index()].is_player())
        .collect();
    // he may have left since
    let about = about.filter(|p| squad.contains(p));
    for person in squad {
        shift(w, person, 0, tone.squad.into());
    }
    if let Some(person) = about
        && tone.player != 0
    {
        feel(w, person, Cause::Press, tone.player);
    }
    let seat = &mut w.seats[club.index()];
    seat.credit = seat.credit.saturating_add(tone.board).clamp(-50, 50);
    seat.fans = (i32::from(seat.fans) + i32::from(tone.fans)).clamp(0, 100) as u8;
    Echo {
        squad: tone.squad,
        player: about.map(|p| (p, tone.player)),
        board: tone.board,
        fans: tone.fans,
    }
}
