//! A day of matches: referees and weather, the sheets, the matches played side by side, then what
//! they leave in the world, one match after the other in a fixed order.

use std::collections::BTreeSet;

use ofm_core::{Rng, Stream, mix64};
use ofm_match::{
    Bench, Engine, MatchInput, PlayerInput, PlayerLine, Report, TeamInput, TieInput, Trace,
};
use ofm_rules::{
    Call, Confederation, Decision, Discipline, International, MAX_SQUAD, NationProfile, Orders,
    Squad, Stage, Tendencies, Tie, Weather,
};
use ofm_world::{
    Ban, BanReason, CompetitionKind, EditionId, FixtureId, Manager, MatchSheet, NationId, PersonId,
    Score, SeasonId, TeamSheet, World,
};

use crate::knockout::{competition, decisive_leg, in_a_table, last_round};
use crate::life::{Outcome, Refusal, club_of};
use crate::medical::{keep_out, load_at};
use crate::selection::{Pick, next_fixture, orders, pick, same_discipline};
use crate::{finance, in_parallel};

/// Most reputed referees of each nation a continental match can call.
const CONTINENTAL_REFEREES: usize = 4;

/// What the day needs from a match once it is played.
struct Played {
    sheet: MatchSheet,
    report: Report,
    /// Players who served a match of suspension.
    suspended: Vec<PersonId>,
    /// Hundredths of a level between the elevens, home ground included.
    gap: i32,
}

/// Plays the matches of a day on `threads` threads. Each match depends on the world of the
/// morning alone and the results are applied by fixture: the number of threads changes nothing.
pub(crate) fn play(world: &mut World, fixtures: &[FixtureId], threads: usize) -> Vec<Outcome> {
    let referees = appoint(world, fixtures);
    let shared: &World = world;
    let played = in_parallel(
        threads,
        fixtures.len(),
        || Engine::new(&shared.rules.matches),
        |engine, i| play_one(shared, fixtures[i], referees[i], engine),
    );
    let mut outcomes = Vec::with_capacity(played.len());
    for p in played {
        let minutes =
            |t: usize| std::array::from_fn(|i| p.report.players[t * MAX_SQUAD + i].minutes);
        let outcome = Outcome {
            fixture: p.sheet.fixture,
            gap: p.gap,
            minutes: [minutes(0), minutes(1)],
            suspended: p.suspended.clone(),
        };
        apply(world, p);
        // neither money nor moods in a match between nations
        let home = world.fixtures[outcome.fixture.index()].home;
        if world.teams[home.index()].nation().is_none() {
            finance::gate(world, outcome.fixture);
            outcomes.push(outcome);
        }
    }
    // only a match of the day can be under way
    for m in &mut world.managers {
        m.kick_off = None;
    }
    outcomes
}

/// The teams of a match as they come out, the suspensions served and the gap between them.
fn send_out(
    world: &World,
    f: FixtureId,
    referee: Option<PersonId>,
) -> (MatchSheet, Vec<PersonId>, f32) {
    let fx = &world.fixtures[f.index()];
    let bench = squad_rules(world, fx.edition).bench;
    let [home, away] = [fx.home, fx.away].map(|team| pick(world, team, f, bench));
    let rules = &world.rules.matches;
    let ground = if is_neutral(world, f) {
        0.0
    } else {
        rules.coach.ground
    };
    let gap = home.level - away.level + ground;
    let side = |p: &Pick, gap: f32| TeamSheet {
        orders: p.orders.unwrap_or_else(|| orders(gap, rules)),
        ..p.sheet.clone()
    };
    let sheet = MatchSheet {
        fixture: f,
        referee,
        weather: weather(world, f),
        teams: [side(&home, gap), side(&away, -gap)],
        fingerprint: 0,
    };
    let mut suspended = home.suspended;
    suspended.extend(away.suspended);
    let under_way = |m: &Manager| (m.kick_off.as_deref()).filter(|s| s.fixture == f).cloned();
    let sheet = world.managers.iter().find_map(under_way).unwrap_or(sheet);
    (sheet, suspended, gap)
}

fn play_one(world: &World, f: FixtureId, referee: Option<PersonId>, engine: &mut Engine) -> Played {
    let (mut sheet, suspended, gap) = send_out(world, f, referee);
    let trace = engine.play(&match_input(world, &sheet));
    sheet.fingerprint = trace.fingerprint();
    let report = Report::new(trace, &world.rules.matches);
    Played {
        sheet,
        report,
        suspended,
        gap: (gap * 100.0) as i32,
    }
}

/// A match played again from its sheet.
pub struct Replay {
    pub input: MatchInput,
    pub trace: Trace,
    pub report: Report,
    /// The very match that was played: its fingerprint is the one of the sheet.
    pub faithful: bool,
}

impl Replay {
    /// What the player at a place of the sheet of a team did.
    pub fn line(&self, team: usize, place: usize) -> &PlayerLine {
        &self.report.players[team * MAX_SQUAD + place]
    }
}

/// Plays a match again. `None` once its sheet is gone, or before it is played.
pub fn replay(world: &World, fixture: FixtureId) -> Option<Replay> {
    let sheet = world.sheet_of(fixture)?;
    let input = match_input(world, sheet);
    let mut engine = Engine::new(&world.rules.matches);
    let trace = engine.play(&input).clone();
    Some(Replay {
        report: Report::new(&trace, &world.rules.matches),
        faithful: trace.fingerprint() == sheet.fingerprint,
        input,
        trace,
    })
}

/// The match a human plays today, as it goes if he says nothing more: the one the day will play.
pub struct Live {
    /// 0 when his team is at home, 1 otherwise.
    pub side: usize,
    pub sheet: MatchSheet,
    pub replay: Replay,
}

/// A moment of it.
pub struct Moment {
    /// Less the changes asked for already.
    pub bench: Bench,
    /// What was seen by then.
    pub report: Report,
    /// Who leaves for whom, the next time the ball is dead.
    pub pending: Vec<(u8, u8)>,
    pub orders: Orders,
    /// His assistant sees to the changes.
    pub assistant: bool,
}

/// `None` when he has no match to play today, or when another human coaches the other team: they are
/// not there at the same time, so what they asked for before the match counts.
pub fn live(world: &World, manager: usize) -> Option<Live> {
    let today = world.meta.today;
    let team = world.senior_team(club_of(world, manager)?);
    let to_play = |f: FixtureId| {
        let fx = &world.fixtures[f.index()];
        fx.date == today && fx.score.is_none()
    };
    let own = next_fixture(world, team).filter(|f| to_play(*f))?;
    let fx = &world.fixtures[own.index()];
    let clubs = [fx.home, fx.away].map(|t| world.teams[t.index()].club());
    if clubs.iter().all(|c| world.manager_of(*c).is_some()) {
        return None;
    }
    // the referees are shared out among all the matches of the day
    let all = (0..world.fixtures.len()).map(FixtureId::from_index);
    let day: Vec<FixtureId> = all.filter(|f| to_play(*f)).collect();
    let at = day.binary_search(&own).ok()?;
    let (mut sheet, ..) = send_out(world, own, appoint(world, &day)[at]);
    let input = match_input(world, &sheet);
    let trace = Engine::new(&world.rules.matches).play(&input).clone();
    sheet.fingerprint = trace.fingerprint();
    Some(Live {
        side: usize::from(fx.home != team),
        replay: Replay {
            report: Report::new(&trace, &world.rules.matches),
            faithful: true,
            input,
            trace,
        },
        sheet,
    })
}

impl Live {
    pub fn moment(&self, world: &World, clock: u16) -> Moment {
        let rules = &world.rules.matches;
        let mut engine = Engine::new(rules);
        let report = Report::new(engine.play_until(&self.replay.input, clock), rules);
        let mut bench = engine.bench(self.side);
        let mut moment = Moment {
            report,
            pending: Vec::new(),
            orders: self.sheet.teams[self.side].orders,
            assistant: true,
            bench: Bench::default(),
        };
        let own = |d: &&Decision| usize::from(d.side) == self.side && d.clock <= clock;
        for d in self.replay.input.decisions.iter().filter(own) {
            match d.call {
                Call::Orders(orders) => moment.orders = orders,
                Call::Assistant(yes) => moment.assistant = yes,
                Call::Change { off, on } => {
                    moment.assistant = false;
                    if bench.eleven.contains(&Some(off)) && bench.waiting.contains(&on) {
                        moment.pending.push((off, on));
                        bench.waiting.retain(|p| *p != on);
                        bench.changes = bench.changes.saturating_sub(1);
                    }
                }
            }
        }
        moment.bench = bench;
        moment
    }
}

/// A human has kicked off his match of today: only what he decides from the bench counts now.
pub(crate) fn under_way(world: &World, manager: usize) -> bool {
    let club = club_of(world, manager);
    let next = club.and_then(|c| next_fixture(world, world.senior_team(c)));
    next.is_some_and(|f| !world.decisions_of(f).is_empty())
}

/// What a human asks for during his match of today, if it can be done.
pub(crate) fn decide(
    world: &mut World,
    manager: usize,
    clock: u16,
    call: Call,
) -> Result<(), Refusal> {
    let live = live(world, manager).ok_or(Refusal::NoMatch)?;
    let side = live.side as u8;
    let made = &live.replay.input.decisions;
    let now = live.moment(world, clock);
    if now.bench.over || made.iter().any(|d| d.side == side && d.clock > clock) {
        return Err(Refusal::TooLate);
    }
    match call {
        Call::Orders(orders) if !orders.in_range() => return Err(Refusal::BadPlan),
        Call::Change { off, on } => {
            let bench = &now.bench;
            let stop = bench.rest || bench.stops > 0;
            if bench.changes == 0 || !stop {
                return Err(Refusal::NoChange);
            }
            let leaving = now.pending.iter().any(|p| p.0 == off);
            if leaving || !bench.eleven.contains(&Some(off)) || !bench.waiting.contains(&on) {
                return Err(Refusal::BadPlan);
            }
        }
        _ => {}
    }
    let decision = Decision { clock, side, call };
    world.add_decision(live.sheet.fixture, decision);
    let m = &mut world.managers[manager];
    m.kick_off.get_or_insert_with(|| Box::new(live.sheet));
    Ok(())
}

/// Everything the engine reads: from the sheet, from the decisions of the humans, from what never changes once a match is played, and
/// from the attributes the players had that day.
fn match_input(world: &World, sheet: &MatchSheet) -> MatchInput {
    let f = sheet.fixture;
    let fx = &world.fixtures[f.index()];
    let tactics = &world.rules.tactics;
    let team = |t: &TeamSheet| {
        let formation = tactics.formations[usize::from(t.formation)].clone();
        let mut roles = [Tendencies::default(); ofm_rules::ELEVEN];
        for ((role, slot), asked) in roles.iter_mut().zip(&formation.slots).zip(t.roles) {
            let role_of = |r: u8| &tactics.roles[usize::from(r)];
            let own = || tactics.role(&slot.role).expect("checked rules");
            *role = asked.checked_sub(1).map_or_else(own, role_of).tendencies;
        }
        let player = |(i, &p): (usize, &PersonId)| {
            let person = &world.persons[p.index()];
            PlayerInput {
                attrs: world.attrs_on(p, fx.date),
                positions: person.positions,
                height_cm: person.height_cm,
                condition: t.energy[i],
                risk: t.risk[i],
                weak: t.weak[i].checked_sub(1),
                orders: Tendencies::default(),
                drive: t.drive[i],
            }
        };
        TeamInput {
            formation,
            roles,
            orders: t.orders,
            players: t.players().iter().enumerate().map(player).collect(),
            spirit: t.spirit,
        }
    };
    MatchInput {
        seed: Rng::substream(world.meta.seed, Stream::Results, u64::from(f.0)).next_u64(),
        teams: [team(&sheet.teams[0]), team(&sheet.teams[1])],
        neutral: is_neutral(world, f),
        weather: sheet.weather,
        strictness: (sheet.referee).map_or(0, |r| strictness(world.meta.seed, r)),
        stakes: stakes(world, f),
        tie: decisive_leg(world, f).map(|(rule, before)| TieInput { rule, before }),
        squad: squad_rules(world, fx.edition),
        decisions: world.decisions_of(f).iter().map(|d| d.1).collect(),
    }
}

pub(crate) fn is_neutral(world: &World, f: FixtureId) -> bool {
    let fx = &world.fixtures[f.index()];
    match world.teams[fx.home.index()].nation() {
        Some(nation) => world.nation_of_stadium(fx.venue) != nation,
        None => fx.venue != world.home_stadium(fx.home),
    }
}

/// Rules of the competition: those of its nation, of the confederation, or of the matches between nations.
fn rules_of<T>(
    world: &World,
    edition: EditionId,
    national: impl Fn(&NationProfile) -> T,
    continental: impl Fn(&Confederation) -> T,
    international: impl Fn(&International) -> T,
) -> T {
    let (c, rules) = (competition(world, edition), &world.rules);
    match c.nation {
        Some(n) => {
            let profile = world.nations[n.index()].profile;
            national(&rules.profiles[usize::from(profile)])
        }
        None if c.kind.is_international() => {
            international(rules.international.as_ref().expect("their rules"))
        }
        None => continental(rules.continental.as_ref().expect("a confederation")),
    }
}

pub(crate) fn squad_rules(world: &World, edition: EditionId) -> Squad {
    rules_of(
        world,
        edition,
        NationProfile::squad,
        Confederation::squad,
        International::squad,
    )
}

/// 3 for a final, 2 for a semi-final, 1 for the other ties and the continental league phase.
fn stakes(world: &World, f: FixtureId) -> u8 {
    let fx = &world.fixtures[f.index()];
    match last_round(world, fx.edition).map(|last| last.saturating_sub(fx.round)) {
        None => 0,
        Some(0) => 3,
        Some(1) => 2,
        Some(_) => 1,
    }
}

/// The same sky over a city all day.
fn weather(world: &World, f: FixtureId) -> Weather {
    let fx = &world.fixtures[f.index()];
    let city = world.stadiums[fx.venue.index()].city;
    let key = u64::from(city.0) << 20 | (fx.date.days() as u64 & 0xF_FFFF);
    let mut rng = Rng::substream(world.meta.seed, Stream::Weather, key & ((1 << 48) - 1));
    let (_, month, _) = fx.date.ymd();
    world
        .rules
        .matches
        .weather
        .pick(month, rng.below(100) as u8)
}

/// How strict a referee is, all his career: from -100 to 100, most of them near 0.
fn strictness(seed: u64, referee: PersonId) -> i8 {
    let mut rng = Rng::substream(seed, Stream::Referees, u64::from(referee.0));
    (rng.range(-50, 50) + rng.range(-50, 50)) as i8
}

/// A referee per match, never two matches for one on the same day: from a third nation for a
/// continental match, from the nation otherwise, the most reputed for the best divisions.
fn appoint(world: &World, fixtures: &[FixtureId]) -> Vec<Option<PersonId>> {
    let mut out = vec![None; fixtures.len()];
    let Some(&first) = fixtures.first() else {
        return out;
    };
    let day = world.fixtures[first.index()].date.days();
    let by_reputation = |nation: NationId| {
        let mut all = world.referees_of(nation).to_vec();
        all.sort_by_key(|p| std::cmp::Reverse(world.persons[p.index()].reputation));
        all
    };
    let turn =
        |key: u32| mix64(world.meta.seed ^ mix64(u64::from(key) << 32 | day as u64)) as usize;

    let mut national: Vec<Vec<usize>> = vec![Vec::new(); world.nations.len()];
    let mut continental = Vec::new();
    for (i, f) in fixtures.iter().enumerate() {
        match competition(world, world.fixtures[f.index()].edition).nation {
            Some(n) => national[n.index()].push(i),
            None => continental.push(i),
        }
    }
    let mut busy = BTreeSet::new();
    if !continental.is_empty() {
        let pool: Vec<(NationId, PersonId)> = (0..world.nations.len())
            .map(NationId::from_index)
            .flat_map(|n| {
                let best = by_reputation(n).into_iter().take(CONTINENTAL_REFEREES);
                best.map(move |p| (n, p))
            })
            .collect();
        for &i in &continental {
            let fx = &world.fixtures[fixtures[i].index()];
            let homes = [fx.home, fx.away].map(|t| world.nation_of_team(t));
            let start = turn(fixtures[i].0) % pool.len().max(1);
            out[i] = (pool[start..].iter().chain(&pool[..start]))
                .find(|(n, p)| !homes.contains(n) && !busy.contains(p))
                .map(|&(_, p)| p);
            busy.extend(out[i]);
        }
    }
    for (n, mut matches) in national.into_iter().enumerate() {
        if matches.is_empty() {
            continue;
        }
        let mut referees = by_reputation(NationId::from_index(n));
        referees.retain(|p| !busy.contains(p));
        matches.sort_by_key(|&i| {
            let edition = world.fixtures[fixtures[i].index()].edition;
            (competition(world, edition).tier, i)
        });
        // each match draws in its own share of the list
        let share = (referees.len() / matches.len()).max(1);
        for (rank, i) in matches.into_iter().enumerate() {
            let at = rank * share + turn(fixtures[i].0) % share;
            out[i] = referees.get(at).copied();
        }
    }
    out
}

/// Writes a match in the world: score, sheet, suspensions served, then each player's line.
fn apply(world: &mut World, played: Played) {
    let Played {
        sheet,
        report,
        suspended,
        ..
    } = played;
    let f = sheet.fixture;
    let (home, away) = report.score.regulation;
    let fx = &mut world.fixtures[f.index()];
    fx.score = Some(Score {
        home,
        away,
        extra: report.score.extra,
        penalties: report.score.shootout,
    });
    let (on, edition, teams) = (fx.date, fx.edition, [fx.home, fx.away]);
    for p in suspended {
        serve(world, p, f);
    }
    let discipline = rules_of(
        world,
        edition,
        NationProfile::discipline,
        Confederation::discipline,
        International::discipline,
    );
    let mut rng = Rng::substream(world.meta.seed, Stream::Discipline, u64::from(f.0));
    for (t, team) in sheet.teams.iter().enumerate() {
        for (i, &person) in team.players().iter().enumerate() {
            let line = &report.players[t * MAX_SQUAD + i];
            if !line.played {
                continue;
            }
            let row = world.open_player_season(person, teams[t], edition);
            let kept_out = i == 0 && line.conceded == 0 && line.minutes >= 90;
            add_line(world, row.index(), line, kept_out);
            let load = &world.rules.development.load;
            let p = &mut world.persons[person.index()];
            p.load = load_at(p, on, load).saturating_add(line.minutes * 100 / 90);
            (p.energy, p.played_on) = (line.energy.min(1_000), on);
            if line.injury > 0 {
                keep_out(p, on, line.ailment.into(), line.injury);
            }
            book(world, row.index(), f, line, discipline, &mut rng);
        }
    }
    world.add_sheet(sheet);
}

fn add_line(world: &mut World, row: usize, line: &PlayerLine, clean_sheet: bool) {
    let r = &mut world.player_seasons[row];
    r.matches += 1;
    r.starts += u16::from(line.started);
    r.minutes += line.minutes;
    r.goals += line.goals;
    r.assists += line.assists;
    r.yellows += u16::from(line.yellow);
    r.reds += u16::from(line.red);
    r.ratings += line.rating.total() as u32;
    let d = r.detail.get_or_insert_default();
    d.expected += line.expected;
    d.shots += line.shots;
    d.on_target += line.on_target;
    d.passes += line.passes;
    d.completed += line.completed;
    d.key_passes += line.key_passes;
    d.dribbles += line.dribbles;
    d.tackles += line.tackles;
    d.interceptions += line.interceptions;
    d.fouls += line.fouls;
    d.offsides += line.offsides;
    d.saves += line.saves;
    d.conceded += line.conceded;
    d.clean_sheets += u16::from(clean_sheet);
}

/// Cautions of a continental season, or of a competition between nations, are wiped before the league phase and
/// after the quarter-finals.
fn caution_phase(world: &World, f: FixtureId) -> u8 {
    let fx = &world.fixtures[f.index()];
    let kind = competition(world, fx.edition).kind;
    if !matches!(
        kind,
        CompetitionKind::Continental | CompetitionKind::International
    ) {
        return 0;
    }
    match Stage::from_round(fx.round) {
        Some(s) if s.is_qualifying() => 0,
        Some(Stage::Semi | Stage::Final) => 2,
        _ => 1,
    }
}

/// The cards of a player in a match: cautions add up to a suspension, a dismissal is one.
fn book(
    world: &mut World,
    row: usize,
    f: FixtureId,
    line: &PlayerLine,
    rules: Discipline,
    rng: &mut Rng,
) {
    if !line.yellow && !line.red {
        return;
    }
    let phase = caution_phase(world, f);
    // a friendly keeps nobody out
    let played_in = world.fixtures[f.index()].edition;
    let friendly = competition(world, played_in).kind == CompetitionKind::Friendly;
    let r = &mut world.player_seasons[row];
    let (team, edition) = (r.team, r.edition);
    let (person, d) = (r.person, r.detail.get_or_insert_default());
    if d.caution_phase != phase {
        (d.caution_phase, d.cautions) = (phase, 0);
    }
    let mut bans = Vec::new();
    // two yellow cards in a match make a dismissal, not cautions
    if line.yellow && !line.second_yellow {
        d.cautions += 1;
        if rules.suspends(d.cautions) {
            bans.push((1, BanReason::Cautions(d.cautions)));
        }
    }
    if line.second_yellow {
        bans.push((rules.second_yellow, BanReason::SecondYellow));
    } else if line.red {
        let [least, most] = rules.red.map(i32::from);
        bans.push((rng.range(least, most) as u8, BanReason::Red));
    }
    for (matches, reason) in bans.into_iter().filter(|(m, _)| *m > 0 && !friendly) {
        world.add_ban(Ban {
            person,
            fixture: f,
            matches,
            reason,
        });
    }
    if in_a_table(world, f) {
        let [caution, dismissal] = rules.points.map(u16::from);
        let alone = line.yellow && !line.second_yellow;
        let cost = caution * u16::from(alone) + dismissal * u16::from(line.red);
        let mut entries = world.entries_of(edition).iter();
        if let Some(&own) = entries.find(|e| world.entries[e.index()].team == team) {
            world.entries[own.index()].cards += cost;
        }
    }
}

/// `person` misses the match `f`: one match less of the oldest suspension it counts for.
fn serve(world: &mut World, person: PersonId, f: FixtureId) {
    let first = world.bans.partition_point(|b| b.person < person);
    let found = (first..world.bans.len())
        .take_while(|&i| world.bans[i].person == person)
        .find(|&i| same_discipline(world, world.bans[i].fixture, f));
    if let Some(i) = found {
        world.bans[i].matches -= 1;
        if world.bans[i].matches == 0 {
            world.bans.remove(i);
        }
    }
}

/// A season is over: of its players, only the history is kept.
pub(crate) fn archive(world: &mut World, season: SeasonId) {
    for e in world.editions_of_season(season).to_vec() {
        for row in world.player_seasons_in(e).to_vec() {
            let row = &mut world.player_seasons[row.index()];
            row.detail = None;
            // the mean, in hundredths, is all that history keeps of the ratings
            let matches = u32::from(row.matches.max(1));
            row.ratings = (row.ratings + matches / 2) / matches * matches;
        }
    }
    world.sort_player_seasons(season);
}

/// Scores drawn by lot, without players: see `Simulation::with_drawn_scores`.
pub(crate) fn draw_scores(world: &mut World, fixtures: &[FixtureId]) {
    for &f in fixtures {
        let mut rng = Rng::substream(world.meta.seed, Stream::Results, u64::from(f.0));
        let mut score = Score {
            home: rng.below(4) as u8,
            away: rng.below(4) as u8,
            extra: None,
            penalties: None,
        };
        let level = decisive_leg(world, f).is_some_and(|(tie, (h, a))| {
            tie != Tie::BetterRanked && h + u32::from(score.home) == a + u32::from(score.away)
        });
        if level {
            let home = rng.below(2) as u8;
            score.penalties = Some((4 + home, 5 - home));
        }
        world.fixtures[f.index()].score = Some(score);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{forty_qualified, rules};
    use crate::{Intent, Refusal, Simulation, new_game};
    use ofm_core::Date;
    use ofm_rules::Orders;
    use ofm_world::{ClubId, GenParams, Role, WorldSize, from_bytes, to_bytes};
    use std::collections::BTreeMap;

    fn game() -> Simulation {
        new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap()
    }

    #[test]
    fn the_number_of_threads_changes_nothing() {
        let run = |threads| {
            let mut sim = game().with_threads(threads);
            sim.advance_until(Date::from_ymd(2026, 11, 15).unwrap());
            to_bytes(sim.world())
        };
        let alone = run(1);
        assert_eq!(alone, run(3));
        assert_eq!(alone, run(64));
    }

    fn say(sim: &mut Simulation, clock: u16, call: Call) -> Result<(), Refusal> {
        let decide = Intent::Decide { clock, call };
        sim.submit(0, decide).map(|_| ())
    }

    const ALL_OUT: Orders = Orders {
        height: 2,
        pressing: 2,
        width: 1,
        tempo: 2,
        directness: 1,
    };

    #[test]
    fn the_match_shown_is_the_one_that_counts() {
        let mut sim = game();
        sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
        let (mut played, mut turned) = (0, 0);
        while played < 14 {
            let Some(first) = live(sim.world(), 0) else {
                sim.advance_day();
                continue;
            };
            let fixture = first.sheet.fixture;
            let mut shown = first.replay.trace.fingerprint();
            if played % 2 == 1 {
                say(&mut sim, 2000, Call::Orders(ALL_OUT)).unwrap();
                let then = live(sim.world(), 0).unwrap();
                let now = then.moment(sim.world(), 5000);
                assert_eq!(now.orders, ALL_OUT);
                // someone may have been sent off
                let off = now.bench.eleven[6..].iter().flatten().next_back();
                let off = *off.unwrap();
                let on = now.bench.waiting[1];
                say(&mut sim, 5000, Call::Change { off, on }).unwrap();
                shown = live(sim.world(), 0).unwrap().replay.trace.fingerprint();
                turned += u32::from(shown != first.replay.trace.fingerprint());
                // a game closed in the middle of a match goes on with the same one
                sim = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
                assert_eq!(
                    live(sim.world(), 0).unwrap().replay.trace.fingerprint(),
                    shown
                );
            }
            sim.advance_day();
            let w = sim.world();
            assert_eq!(w.sheet_of(fixture).unwrap().fingerprint, shown, "{played}");
            assert!(replay(w, fixture).unwrap().faithful);
            assert_eq!(w.validate(), Ok(()));
            played += 1;
        }
        assert_eq!(turned, 7);
    }

    /// Other humans go on with their day while he is on his bench.
    #[test]
    fn a_match_under_way_stays_the_same_whatever_happens_around_it() {
        let mut sim = game();
        sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        while live(sim.world(), 0).is_none() {
            sim.advance_day();
        }
        say(&mut sim, 0, Call::Assistant(true)).unwrap();
        let before = live(sim.world(), 0).unwrap();
        let shown = before.replay.trace.fingerprint();
        let tomorrow = sim.world().meta.today.add_days(1);
        for team in &before.sheet.teams {
            for p in &team.players()[2..5] {
                sim.world.persons[p.index()].fit_from = tomorrow;
            }
        }
        let now = |sim: &Simulation| live(sim.world(), 0).unwrap().replay.trace.fingerprint();
        assert_eq!(now(&sim), shown);
        sim = Simulation::new(from_bytes(&to_bytes(sim.world())).unwrap());
        assert_eq!(now(&sim), shown);
        sim.advance_day();
        let w = sim.world();
        let sheet = w.sheet_of(before.sheet.fixture).unwrap();
        assert_eq!(sheet.fingerprint, shown);
        assert!(w.managers[0].kick_off.is_none());
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn two_humans_meet_without_a_bench() {
        let mut sim = game();
        let w = sim.world();
        let first = next_fixture(w, w.senior_team(ClubId(3))).unwrap();
        let fx = &w.fixtures[first.index()];
        let (day, clubs) = (
            fx.date,
            [fx.home, fx.away].map(|t| w.teams[t.index()].club()),
        );
        for club in clubs {
            sim.take_charge(club, ("Ada", "Lune"), None).unwrap();
        }
        sim.advance_until(day);
        let bench = |m| live(sim.world(), m).is_some();
        assert!(!bench(0) && !bench(1));
        let kick_off = say(&mut sim, 0, Call::Assistant(true));
        assert_eq!(kick_off, Err(Refusal::NoMatch));
        assert!(sim.submit(0, Intent::Line(None)).is_ok());
        sim.advance_day();
        assert!(sim.world().fixtures[first.index()].score.is_some());
    }

    #[test]
    fn a_coach_decides_from_the_bench_and_nothing_else_until_the_whistle() {
        let mut sim = game();
        sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
        sim.advance_day(); // he starts the day after
        assert_eq!(
            say(&mut sim, 0, Call::Assistant(true)),
            Err(Refusal::NoMatch)
        );
        while live(sim.world(), 0).is_none() {
            sim.advance_day();
        }
        assert!(sim.submit(0, Intent::Line(None)).is_ok());
        say(&mut sim, 1000, Call::Assistant(false)).unwrap();
        assert_eq!(sim.submit(0, Intent::Line(None)), Err(Refusal::Playing));
        assert_eq!(sim.submit(0, Intent::Resign), Err(Refusal::Playing));
        let club = sim.take_charge(ClubId(5), ("Ada", "Lune"), Some(0));
        assert_eq!(club, Err(Refusal::Playing));
        // time does not go back
        let mut wild = ALL_OUT;
        assert_eq!(
            say(&mut sim, 999, Call::Orders(wild)),
            Err(Refusal::TooLate)
        );
        wild.tempo = 3;
        assert_eq!(
            say(&mut sim, 1000, Call::Orders(wild)),
            Err(Refusal::BadPlan)
        );

        let moment = |sim: &Simulation, clock| {
            let w = sim.world();
            live(w, 0).unwrap().moment(w, clock)
        };
        let now = moment(&sim, 1000);
        assert!(!now.assistant && now.pending.is_empty());
        let (most, eleven) = (now.bench.changes, now.bench.eleven.map(Option::unwrap));
        let waiting = now.bench.waiting.clone();
        let change = |off, on| Call::Change { off, on };
        for wrong in [
            change(waiting[0], waiting[1]),
            change(eleven[3], eleven[4]),
            change(eleven[3], 200),
        ] {
            assert_eq!(say(&mut sim, 1000, wrong), Err(Refusal::BadPlan));
        }
        for i in 0..usize::from(most) {
            say(&mut sim, 1000, change(eleven[i + 1], waiting[i])).unwrap();
            // who is about to leave or come on is no longer free
            let again = change(eleven[i + 1], waiting[i + 1]);
            assert!(say(&mut sim, 1000, again).is_err());
        }
        let now = moment(&sim, 1000);
        assert_eq!(
            (now.pending.len(), now.bench.changes),
            (usize::from(most), 0)
        );
        let more = change(eleven[9], waiting[usize::from(most)]);
        assert_eq!(say(&mut sim, 1000, more), Err(Refusal::NoChange));
        assert_eq!(
            say(&mut sim, u16::MAX, Call::Assistant(true)),
            Err(Refusal::TooLate)
        );
        sim.advance_day();
        assert!(sim.submit(0, Intent::Line(None)).is_ok());
    }

    #[test]
    fn a_sheet_plays_the_same_match_again() {
        let mut sim = game();
        sim.advance_until(Date::from_ymd(2026, 11, 15).unwrap());
        let w = sim.world();
        assert!(w.sheets.len() > 20);
        for sheet in &w.sheets {
            let again = replay(w, sheet.fixture).unwrap();
            assert!(again.faithful, "{:?}", sheet.fixture);
            assert!(sheet.referee.is_some());
            let score = w.fixtures[sheet.fixture.index()].score.unwrap();
            assert_eq!(again.report.score.regulation, (score.home, score.away));
            assert_eq!(again.report.score.extra, score.extra);
            assert_eq!(again.report.score.shootout, score.penalties);
        }
        let mut other = w.clone();
        let f = w.sheets[0].fixture;
        other.sheets[0].teams[0].orders.tempo = 2;
        assert!(!replay(&other, f).unwrap().faithful);
        let unplayed = (w.fixtures.iter()).position(|f| f.score.is_none()).unwrap();
        assert!(replay(w, FixtureId::from_index(unplayed)).is_none());
    }

    #[test]
    fn sheets_are_kept_as_long_as_the_rules_say() {
        let mut sim = game();
        sim.advance_until(Date::from_ymd(2026, 11, 15).unwrap());
        let w = sim.world();
        let first = w
            .meta
            .today
            .add_days(-i32::from(w.rules.defaults.match_sheet_days));
        for (i, f) in w.fixtures.iter().enumerate() {
            let kept = w.sheet_of(FixtureId::from_index(i)).is_some();
            assert_eq!(kept, f.score.is_some() && f.date >= first, "{}", f.date);
        }
    }

    #[test]
    fn player_rows_add_up_to_the_scores_and_seasons_become_history() {
        let mut sim = game();
        sim.advance_seasons(1);
        let w = sim.world();
        let mut goals = vec![0u32; w.editions.len()];
        let mut starts = vec![0u32; w.editions.len()];
        for r in &w.player_seasons {
            goals[r.edition.index()] += u32::from(r.goals);
            starts[r.edition.index()] += u32::from(r.starts);
            assert!(
                r.starts <= r.matches && r.minutes <= r.matches * 130,
                "{r:?}"
            );
            let season = &w.seasons[w.editions[r.edition.index()].season.index()];
            assert_eq!(r.detail.is_none(), season.closed);
        }
        let mut scored = vec![0u32; w.editions.len()];
        let mut matches = vec![0u32; w.editions.len()];
        for f in &w.fixtures {
            if let Some(s) = f.score {
                let (h, a) = s.total();
                scored[f.edition.index()] += u32::from(h) + u32::from(a);
                matches[f.edition.index()] += 1;
            }
        }
        assert_eq!(goals, scored);
        let closed: Vec<_> = (w.player_seasons.iter())
            .filter(|r| r.detail.is_none())
            .map(|r| {
                let season = w.editions[r.edition.index()].season;
                (season, r.team, r.person, r.edition)
            })
            .collect();
        for season in (0..w.seasons.len()).map(SeasonId::from_index) {
            let rows = closed.iter().filter(|r| r.0 == season);
            assert!(rows.is_sorted(), "une saison close est rangée");
        }
        assert!(starts.iter().zip(&matches).all(|(s, m)| *s == m * 22));
        assert_eq!(w.validate(), Ok(()));
    }

    /// Day after day: no player hurt or suspended on a sheet, and each suspension is served.
    #[test]
    fn injuries_and_suspensions_keep_players_out() {
        let mut sim = game();
        let (mut hurt, mut banned) = (0, 0);
        for _ in 0..150 {
            let before = sim.world().clone();
            let day = before.meta.today;
            sim.advance_day();
            let w = sim.world();
            let sheets = (w.sheets.iter()).filter(|s| w.fixtures[s.fixture.index()].date == day);
            for s in sheets {
                for p in s.teams.iter().flat_map(TeamSheet::players) {
                    assert!(before.persons[p.index()].fit_from <= day);
                    let counts = |b: &Ban| same_discipline(w, b.fixture, s.fixture);
                    assert!(!before.bans_of(*p).iter().any(counts));
                }
                let fx = &w.fixtures[s.fixture.index()];
                for team in [fx.home, fx.away] {
                    for p in before.squad_at(team, day) {
                        hurt += u32::from(before.persons[p.index()].fit_from > day);
                        let left = |w: &World| -> u32 {
                            (w.bans_of(p).iter())
                                .filter(|b| w.fixtures[b.fixture.index()].date < day)
                                .filter(|b| same_discipline(w, b.fixture, s.fixture))
                                .map(|b| u32::from(b.matches))
                                .sum()
                        };
                        let owed = left(&before);
                        assert_eq!(left(w), owed.saturating_sub(1));
                        banned += owed.min(1);
                    }
                }
            }
        }
        eprintln!("{hurt} absences sur blessure, {banned} sur suspension");
        assert!(hurt > 20 && banned > 5);
    }

    fn cards(yellow: bool, second_yellow: bool, red: bool) -> PlayerLine {
        PlayerLine {
            played: true,
            yellow,
            second_yellow,
            red,
            ..PlayerLine::default()
        }
    }

    #[test]
    fn cards_cost_what_the_rules_say() {
        let mut w = game().into_world();
        w.bans.clear();
        let f = FixtureId(0);
        let fx = &w.fixtures[0];
        let (home, edition) = (fx.home, fx.edition);
        let person = pick(&w, home, f, 9).sheet.players[3];
        let row = w.open_player_season(person, home, edition).index();
        w.player_seasons[row].detail = Some(Default::default());
        let rules = w.rules.defaults.discipline;
        let mut rng = Rng::from_seed(1);
        let mut show = |w: &mut World, line: PlayerLine| -> Vec<(u8, BanReason)> {
            w.bans.clear();
            book(w, row, f, &line, rules, &mut rng);
            w.bans_of(person)
                .iter()
                .map(|b| (b.matches, b.reason))
                .collect()
        };
        for n in 1..=10 {
            let bans = show(&mut w, cards(true, false, false));
            let suspended = n == 5 || n == 10;
            let expected = if suspended {
                vec![(1, BanReason::Cautions(n))]
            } else {
                vec![]
            };
            assert_eq!(bans, expected, "carton {n}");
        }
        // two yellow cards: one match, and neither counts as a caution
        assert_eq!(
            show(&mut w, cards(true, true, true)),
            [(1, BanReason::SecondYellow)]
        );
        assert_eq!(w.player_seasons[row].detail.unwrap().cautions, 10);
        for _ in 0..50 {
            let bans = show(&mut w, cards(false, false, true));
            assert_eq!(bans.len(), 1);
            assert!((1..=3).contains(&bans[0].0) && bans[0].1 == BanReason::Red);
        }
    }

    #[test]
    fn only_the_last_rounds_are_a_semi_final_and_a_final() {
        let sim = forty_qualified();
        let mut w = sim.world().clone();
        let mut of = |kind: CompetitionKind, last: u8| -> Vec<u8> {
            let edition = (0..w.editions.len())
                .map(EditionId::from_index)
                .filter(|e| competition(&w, *e).kind == kind)
                .find(|e| !w.fixtures_of(*e).is_empty())
                .unwrap();
            let last = match kind {
                CompetitionKind::Cup => crate::knockout::cup_round_dates(&w, edition).len() as u8,
                _ => last,
            };
            let f = w.fixtures_of(edition)[0];
            // the only tie of its round, whatever the round
            (1..=last)
                .rev()
                .map(|round| {
                    w.fixtures[f.index()].round = round;
                    stakes(&w, f)
                })
                .collect()
        };
        for kind in [CompetitionKind::Cup, CompetitionKind::Continental] {
            let all = of(kind, Stage::Final.round());
            assert!(all.len() > 3 && all.starts_with(&[3, 2, 1]), "{all:?}");
            assert!(all[2..].iter().all(|&s| s == 1), "{all:?}");
        }
        assert_eq!(of(CompetitionKind::League, 1), [0]);
    }

    #[test]
    fn card_points_add_up_over_the_matches_of_a_table_only() {
        let sim = forty_qualified();
        let mut w = sim.world().clone();
        let mut rng = Rng::from_seed(1);
        let edition = (0..w.editions.len())
            .map(EditionId::from_index)
            .filter(|e| competition(&w, *e).kind == CompetitionKind::Continental)
            .find(|e| !w.fixtures_of(*e).is_empty())
            .unwrap();
        let f = w.fixtures_of(edition)[0];
        let team = w.fixtures[f.index()].home;
        let person = pick(&w, team, f, 9).sheet.players[3];
        let row = w.open_player_season(person, team, edition).index();
        let rules = w.rules.continental.as_ref().unwrap().discipline();
        let mut show = |stage: Stage, line: PlayerLine| {
            w.fixtures[f.index()].round = stage.round();
            book(&mut w, row, f, &line, rules, &mut rng);
            let mut entries = w.entries_of(edition).iter().map(|e| &w.entries[e.index()]);
            entries.find(|e| e.team == team).unwrap().cards
        };
        assert_eq!(show(Stage::Q1, cards(true, false, false)), 0);
        assert_eq!(show(Stage::League, cards(true, false, false)), 1);
        assert_eq!(show(Stage::League, cards(false, false, true)), 4);
        // two yellow cards are a dismissal, a yellow one before a straight red counts too
        assert_eq!(show(Stage::League, cards(true, true, true)), 7);
        assert_eq!(show(Stage::League, cards(true, false, true)), 11);
        assert_eq!(show(Stage::Last16, cards(false, false, true)), 11);
    }

    #[test]
    fn continental_cautions_are_wiped_twice() {
        let sim = forty_qualified();
        let mut w = sim.world().clone();
        let edition = (0..w.editions.len())
            .map(EditionId::from_index)
            .filter(|e| competition(&w, *e).kind == CompetitionKind::Continental)
            .find(|e| !w.fixtures_of(*e).is_empty())
            .unwrap();
        let rules = w.rules.continental.as_ref().unwrap().discipline();
        let f = w.fixtures_of(edition)[0];
        let team = w.fixtures[f.index()].home;
        let person = pick(&w, team, f, 9).sheet.players[3];
        w.bans.clear();
        let row = w.open_player_season(person, team, edition).index();
        w.player_seasons[row].detail = Some(Default::default());
        let mut rng = Rng::from_seed(1);
        let mut yellow = |w: &mut World, stage: Stage| {
            w.fixtures[f.index()].round = stage.round();
            book(w, row, f, &cards(true, false, false), rules, &mut rng);
            (w.player_seasons[row].detail.unwrap().cautions, w.bans.len())
        };
        assert_eq!(yellow(&mut w, Stage::Q2), (1, 0));
        assert_eq!(yellow(&mut w, Stage::Playoff), (2, 0));
        for (n, bans) in [(1, 0), (2, 0), (3, 0), (4, 1), (5, 1)] {
            assert_eq!(yellow(&mut w, Stage::League), (n, bans));
        }
        assert_eq!(yellow(&mut w, Stage::Quarter), (6, 2));
        assert_eq!(yellow(&mut w, Stage::Semi), (1, 2));
        assert_eq!(yellow(&mut w, Stage::Final), (2, 2));
    }

    #[test]
    fn a_referee_has_one_match_a_day_and_no_stake_in_a_continental_one() {
        let sim = forty_qualified();
        let mut w = sim.world().clone();
        for p in w.persons.iter_mut().filter(|p| p.is_staff()) {
            p.skill = 0;
            p.role = Role::Referee; // this world has no one outside its clubs
        }
        w.rebuild_indexes();
        let mut by_day: BTreeMap<Date, Vec<FixtureId>> = BTreeMap::new();
        for (i, f) in w.fixtures.iter().enumerate() {
            let day = by_day.entry(f.date).or_default();
            day.push(FixtureId::from_index(i));
        }
        let mut continental = 0;
        for (day, fixtures) in &by_day {
            let referees = appoint(&w, fixtures);
            let mut busy = BTreeSet::new();
            for (f, referee) in fixtures.iter().zip(referees) {
                let referee = referee.expect("assez d'arbitres");
                assert!(busy.insert(referee), "deux matchs le {day}");
                let fx = &w.fixtures[f.index()];
                let nation = w.persons[referee.index()].nation;
                let homes = [fx.home, fx.away].map(|t| w.nation_of_team(t));
                if competition(&w, fx.edition).nation.is_none() {
                    assert!(!homes.contains(&nation));
                    continental += 1;
                } else {
                    assert_eq!(nation, homes[0]);
                }
            }
        }
        assert!(continental > 50, "{continental}");
    }

    #[test]
    fn referees_differ_and_keep_their_ways() {
        let all: Vec<i8> = (0..500).map(|p| strictness(42, PersonId(p))).collect();
        assert_eq!(all[7], strictness(42, PersonId(7)));
        assert!(all.iter().any(|s| *s > 60) && all.iter().any(|s| *s < -60));
        let mean = all.iter().map(|s| i32::from(*s)).sum::<i32>() / 500;
        assert!(mean.abs() < 10, "{mean}");
    }
}
