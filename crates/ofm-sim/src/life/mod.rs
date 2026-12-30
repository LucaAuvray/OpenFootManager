//! What happens off the pitch: the dressing room, the board and the fans after each match, the
//! coaches who come and go, and what a human coach says and does.

mod board;
mod coaches;
mod intent;
mod mood;
mod press;
mod talks;

use std::collections::BTreeMap;

use ofm_core::Date;
use ofm_rules::MAX_SQUAD;
use ofm_world::{
    BoardMarks, Cause, ClubId, EditionId, Exit, FixtureId, NEUTRAL, PersonId, SeasonId, World,
};

pub use board::{BoardView, Demand, No, Standing};
pub use intent::{Intent, Reaction, Refusal};
pub use mood::{Climate, Mind, MoodReasons, TrustReasons};
pub use press::Echo;
pub use talks::{Heard, Meeting, Say, Tell};

pub(crate) use coaches::{Coaches, contract_ends, give_up, hire, searches};
pub(crate) use intent::club_of;
pub(crate) use mood::{Group, drive};
pub(crate) use press::ONE_SIDED;
pub(crate) use talks::{feel, join};

use crate::{Simulation, in_parallel, plan};
use board::Verdict;
use mood::approach;
use talks::{Act, Settled};

/// Days without a match after which a squad is looked at all the same.
const QUIET: i32 = 14;
/// Days a departure is remembered.
const YEAR: i32 = 365;
/// Points of mood a player of a lost dressing room bears less before he asks to go.
const FED_UP: u8 = 8;

/// What a match leaves besides its sheet.
pub(crate) struct Outcome {
    pub fixture: FixtureId,
    /// Hundredths of a level between the home eleven and the other, home ground included.
    pub gap: i32,
    pub minutes: [[u16; MAX_SQUAD]; 2],
    pub suspended: Vec<PersonId>,
}

/// What becomes of a squad, its coach and its board.
struct Step {
    club: ClubId,
    /// Mood and trust of each player.
    minds: Vec<(PersonId, u8, u8)>,
    promises: Vec<(PersonId, Vec<Settled>)>,
    /// Players who ask to go, and those who change their mind.
    leaving: Vec<PersonId>,
    staying: Vec<PersonId>,
    act: Option<Act>,
    verdict: Verdict,
}

/// The side a club played today.
#[derive(Clone, Copy)]
struct Played<'a> {
    outcome: &'a Outcome,
    side: usize,
}

/// A club looks at itself, after a match or not.
fn consider(w: &World, club: ClubId, standing: Option<Standing>, played: Option<Played>) -> Step {
    let (rules, today) = (&w.rules.life, w.meta.today);
    let group = Group::new(w, club, today);
    let minds: Vec<Mind> = (0..group.mates.len()).map(|i| group.mind(w, i)).collect();
    let coach = w.head_coach(club, today).map(|(p, _)| p);
    let human = w.manager_of(club).is_some();
    let lost = mood::climate(w, group.support(w)) == Climate::Lost;
    let mut step = Step {
        club,
        minds: Vec::with_capacity(minds.len()),
        promises: Vec::new(),
        leaving: Vec::new(),
        staying: Vec::new(),
        act: None,
        verdict: Verdict::Keep,
    };
    for (m, member) in minds.iter().zip(&group.squad.members) {
        let p = &w.persons[m.person.index()];
        let mood = approach(p.mood, m.mood_target, rules.mood.step);
        let trust = approach(p.trust, m.trust_target, rules.trust.step);
        step.minds.push((m.person, mood, trust));
        let [asks, gives_up] = rules.mood.leave;
        let asks = asks + if lost { FED_UP } else { 0 };
        if w.has_episode(m.person, Cause::WantsAway) {
            if mood > gives_up {
                step.staying.push(m.person);
            }
        } else if mood < asks && !member.borrowed {
            step.leaving.push(m.person);
        }
        let promises = w.promises_of(m.person);
        if let (Some(Played { outcome, side }), false) = (played, promises.is_empty()) {
            let sheet = w.sheet_of(outcome.fixture).expect("just played");
            let place = (sheet.teams[side].players().iter()).position(|p| *p == m.person);
            let minutes = place.map_or(0, |i| outcome.minutes[side][i]);
            let could = p.fit_from <= today && !outcome.suspended.contains(&m.person);
            let settled = (promises.iter())
                .map(|p| {
                    if Some(p.coach) == coach {
                        talks::settle(w, p, today, minutes, could)
                    } else {
                        Settled::Void
                    }
                })
                .collect();
            step.promises.push((m.person, settled));
        }
    }
    if played.is_some() && coach.is_some() {
        let marks: BoardMarks = board::marks(w, &group, standing);
        step.verdict = board::judge(w, club, marks.confidence());
        if !human {
            step.act = talks::react(w, &group, &minds);
        }
    }
    step
}

/// Points of a match for each side, in hundredths, then what was expected of them.
fn surprises(w: &World, o: &Outcome) -> [i32; 2] {
    let score = (w.fixtures[o.fixture.index()].score).expect("just played");
    let points = match score.home.cmp(&score.away) {
        std::cmp::Ordering::Greater => [300, 0],
        std::cmp::Ordering::Equal => [100, 100],
        std::cmp::Ordering::Less => [0, 300],
    };
    [
        points[0] - board::expected(w, o.gap),
        points[1] - board::expected(w, -o.gap),
    ]
}

/// The seat of a coach after a match worth `surprise` hundredths of a point more than expected.
fn shake(w: &mut World, club: ClubId, surprise: i32) {
    let today = w.meta.today;
    let coach = w.head_coach(club, today).map(|(p, _)| p);
    let rules = &w.rules.life;
    let (kept, credit_kept) = (rules.board.kept.into(), rules.board.credit_kept.into());
    let fans = rules.fans;
    let fame = i32::from(rules.coaches.fame);
    let part = |value: i32, kept: i32| value * kept / 1_000;
    let seat = &mut w.seats[club.index()];
    seat.form = (part(seat.form.into(), kept) + surprise).clamp(-2_000, 2_000) as i16;
    seat.credit = part(seat.credit.into(), credit_kept) as i8;
    let neutral = i32::from(NEUTRAL);
    // in hundredths of a point, then rounded towards the usual mood
    let away = (i32::from(seat.fans) - neutral) * i32::from(fans.kept) / 10
        + surprise * i32::from(fans.result) / 100;
    seat.fans = (neutral + away / 100).clamp(0, 100) as u8;
    let Some(coach) = coach else { return };
    seat.matches = seat.matches.saturating_add(1);
    if let Some(n) = &mut seat.notice {
        n.left = n.left.saturating_sub(1);
    }
    let p = &mut w.persons[coach.index()];
    p.reputation = (i32::from(p.reputation) + fame * surprise / 100).clamp(1, 10_000) as u16;
}

/// The matches of the day are played: every club that took part draws its conclusions.
pub(crate) fn after_matches(sim: &mut Simulation, outcomes: &[Outcome]) {
    let mut played: Vec<(ClubId, Played)> = Vec::with_capacity(2 * outcomes.len());
    for outcome in outcomes {
        let w = &mut sim.world;
        let f = &w.fixtures[outcome.fixture.index()];
        let clubs = [f.home, f.away].map(|t| w.teams[t.index()].club());
        let score = f.score.expect("just played");
        let points = match score.home.cmp(&score.away) {
            std::cmp::Ordering::Greater => [3, 0],
            std::cmp::Ordering::Equal => [1, 1],
            std::cmp::Ordering::Less => [0, 3],
        };
        let surprises = surprises(w, outcome);
        for side in 0..2 {
            shake(w, clubs[side], surprises[side]);
            if let Some(n) = &mut w.seats[clubs[side].index()].notice {
                n.won += points[side];
            }
            played.push((clubs[side], Played { outcome, side }));
        }
    }
    let w = &sim.world;
    let mut leagues: Vec<EditionId> = (played.iter())
        .filter_map(|(club, _)| w.league_at(w.senior_team(*club), w.meta.today))
        .collect();
    leagues.sort_unstable();
    leagues.dedup();
    let tables: BTreeMap<ClubId, Standing> = in_parallel(
        sim.threads,
        leagues.len(),
        || (),
        |(), i| board::standings(w, leagues[i]),
    )
    .into_iter()
    .flatten()
    .collect();
    let steps = in_parallel(
        sim.threads,
        played.len(),
        || (),
        |(), i| {
            let (club, played) = played[i];
            consider(w, club, tables.get(&club).copied(), Some(played))
        },
    );
    for step in steps {
        apply(sim, step);
    }
    for (club, played) in played {
        press::convene(&mut sim.world, club, played.outcome.fixture, played.side);
    }
    let w = &sim.world;
    let mut seasons: Vec<SeasonId> = (outcomes.iter())
        .map(|o| w.editions[w.fixtures[o.fixture.index()].edition.index()].season)
        .filter(|&s| w.seasons[s.index()].nation.is_some())
        .filter(|&s| {
            let done = |e: &EditionId| w.outcomes_of(*e).len() == w.entries_of(*e).len();
            w.editions_of_season(s).iter().all(done)
        })
        .collect();
    seasons.sort_unstable();
    seasons.dedup();
    for season in seasons {
        season_over(sim, season);
    }
}

fn apply(sim: &mut Simulation, step: Step) {
    let (w, club) = (&mut sim.world, step.club);
    let today = w.meta.today;
    for (person, mood, trust) in step.minds {
        let p = &mut w.persons[person.index()];
        (p.mood, p.trust) = (mood, trust);
    }
    for (person, settled) in step.promises {
        talks::write_down(w, person, &settled);
    }
    for person in step.leaving {
        w.add_episode(ofm_world::Episode {
            person,
            on: today,
            cause: Cause::WantsAway,
            by: 0,
        });
    }
    for person in step.staying {
        w.drop_episodes(person, Cause::WantsAway);
    }
    match step.act {
        Some(Act::Talk(person, what)) => {
            talks::say(sim, club, person, what);
        }
        Some(Act::Gather(what)) => {
            talks::tell(sim, club, what);
        }
        None => {}
    }
    let relief = sim.world.rules.life.board.relief;
    let seat = &mut sim.world.seats[club.index()];
    match step.verdict {
        Verdict::Keep => {}
        Verdict::Warn(notice) => seat.notice = Some(notice),
        Verdict::Saved => {
            seat.notice = None;
            seat.credit = seat.credit.saturating_add(relief);
        }
        Verdict::Sack => coaches::leave(sim, club, Exit::Sacked),
    }
}

/// Every four weeks: the squads that do not play live on, and what no longer matters is forgotten.
pub(crate) fn review(sim: &mut Simulation) {
    let w = &sim.world;
    let today = w.meta.today;
    let idle = |club: &ClubId| {
        let last = (w.fixtures_of_team(w.senior_team(*club)).iter().rev())
            .map(|f| &w.fixtures[f.index()])
            .find(|f| f.score.is_some());
        last.is_none_or(|f| today.days() - f.date.days() > QUIET)
    };
    let clubs: Vec<ClubId> = (0..w.clubs.len())
        .map(ClubId::from_index)
        .filter(idle)
        .collect();
    let steps = in_parallel(
        sim.threads,
        clubs.len(),
        || (),
        |(), i| consider(w, clubs[i], None, None),
    );
    for step in steps {
        apply(sim, step);
    }
    forget(&mut sim.world, today);
}

fn forget(w: &mut World, today: Date) {
    let memory = i32::from(w.rules.life.words.memory);
    let mut episodes = std::mem::take(&mut w.episodes);
    episodes.retain(|e| {
        let here = w.owner_contract(e.person, today).is_some();
        here && (e.cause.lasts() || today.days() - e.on.days() < memory)
    });
    w.episodes = episodes;
    let mut promises = std::mem::take(&mut w.promises);
    promises.retain(|p| {
        let club = |c: Option<ofm_world::ContractId>| c.map(|c| w.club_of(c));
        let his = w
            .loan_of(p.person, today)
            .or_else(|| w.owner_contract(p.person, today));
        let coached = (w.contracts_of_person(p.coach).last().copied())
            .filter(|c| w.contracts[c.index()].end >= today);
        his.is_some() && club(his) == club(coached)
    });
    w.promises = promises;
    w.departures.retain(|d| today.days() - d.on.days() < YEAR);
}

/// The last match of a nation has been played: its boards draw their conclusions.
fn season_over(sim: &mut Simulation, season: SeasonId) {
    let w = &sim.world;
    let clubs: Vec<ClubId> = (plan::leagues(w, season).into_iter())
        .flat_map(|league| w.clubs_in(league).collect::<Vec<_>>())
        .collect();
    let end = w.seasons[season.index()].end;
    coaches::season_over(sim, &clubs, end);
}

/// Everything the players of a club have in mind, the most influential first, what the group thinks
/// of its coach from 0 to 100, and what this comes to.
#[derive(Clone, Debug)]
pub struct DressingRoom {
    pub minds: Vec<Mind>,
    pub support: u8,
    pub climate: Climate,
}

pub fn dressing_room(w: &World, club: ClubId) -> DressingRoom {
    let group = Group::new(w, club, w.meta.today);
    let mut minds: Vec<Mind> = (0..group.mates.len()).map(|i| group.mind(w, i)).collect();
    minds.sort_by_key(|m| (std::cmp::Reverse(m.influence), m.person));
    let support = group.support(w);
    DressingRoom {
        minds,
        support: support as u8,
        climate: mood::climate(w, support),
    }
}

/// What a senior player has in mind; `None` without a club or in an academy.
pub fn mind(w: &World, person: PersonId) -> Option<Mind> {
    let today = w.meta.today;
    let contract = (w.loan_of(person, today)).or_else(|| w.owner_contract(person, today))?;
    let group = Group::new(w, w.club_of(contract), today);
    let i = group.mates.iter().position(|m| m.person == person)?;
    Some(group.mind(w, i))
}

/// How the board of a club sees its coach today.
pub fn board_view(w: &World, club: ClubId) -> BoardView {
    board::view(w, club)
}
