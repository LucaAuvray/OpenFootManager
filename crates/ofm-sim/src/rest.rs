//! Rest between matches: when a new match leaves a team too few days, matches move.

use ofm_core::Date;
use ofm_rules::{Stage, blocked_ranges, leg_days};
use ofm_world::{CompetitionKind, EditionId, FixtureId, World};

use crate::knockout::{competition, cup_draws, cup_round_dates, is_playoff};
use crate::plan::{national_continental_weeks, specials};
use crate::stages;
use crate::{Due, Simulation};

/// Days a national match may move from its first date, nearest first.
const SHIFTS: [i32; 7] = [0, 1, -1, 2, -2, 3, -3];
/// And those of the cup of the leagues, spread over two weeks when its clubs play a continental match in the first one.
const LATE_SHIFTS: [i32; 3] = [7, 6, 8];
/// Matches that may move besides the first one, to make room for it.
const MAX_CHAIN: usize = 4;
/// A fixture is dated less than this many days after it is created, and fixtures are created in
/// order: once one is this much older than a day, so are all the earlier ones.
const OLD_DAYS: i32 = 400;

/// Moves matches until the teams of the fixtures of `new` rest `min_rest_days` between any two
/// matches. A national match moves first, up to three days; a continental one may only change to
/// another day of its matchday, when the national calendar leaves no other choice. A national
/// match that no nearby day can hold is postponed. When nothing else is left, the teams of a match rest one day less.
pub(crate) fn ensure_rest(sim: &mut Simulation, new: &[FixtureId]) {
    for &f in new {
        let mut rest = i32::from(sim.world.rules.defaults.min_rest_days);
        loop {
            let w = &sim.world;
            let Some(&other) = close_to(w, f, date(w, &[], f), &[], rest).first() else {
                break;
            };
            let Some(moves) = make_room(w, f, other, rest) else {
                let least = i32::from(w.rules.defaults.min_rest_days) - 1;
                assert!(rest > least.max(1), "{}", impossible(w, f, other));
                rest -= 1;
                continue;
            };
            for (moved, day) in moves {
                let due = Due::Fixture(moved);
                assert!(
                    sim.agenda
                        .remove(sim.world.fixtures[moved.index()].date, &due)
                );
                sim.world.move_fixture(moved, day);
                sim.agenda.push(day, due);
            }
        }
    }
}

/// The fewest moves that separate `new` and `other`, matches of one team too close to each other; `None` when no day is
/// left at `rest` days from the others.
fn make_room(
    w: &World,
    new: FixtureId,
    other: FixtureId,
    rest: i32,
) -> Option<Vec<(FixtureId, Date)>> {
    let continental = |f: FixtureId| {
        let kind = competition(w, w.fixtures[f.index()].edition).kind;
        kind.is_continental()
    };
    let mut first = [other, new];
    first.sort_by_key(|&f| continental(f)); // stable: the older match first
    for reach in [
        Reach::Near,
        Reach::Postponed,
        Reach::Reserved,
        Reach::PostponedReserved,
    ] {
        for chain in 0..=MAX_CHAIN {
            for f in first {
                let mut moves = Vec::new();
                if place(w, f, chain, (reach, rest), &mut moves) {
                    return Some(moves);
                }
            }
        }
    }
    None
}

fn impossible(w: &World, new: FixtureId, other: FixtureId) -> String {
    let label = |f: FixtureId| {
        let f = &w.fixtures[f.index()];
        let club =
            |t: ofm_world::TeamId| w.names.get(w.clubs[w.teams[t.index()].club().index()].name);
        let name = w.names.get(competition(w, f.edition).name);
        format!("{} – {} ({name}, {})", club(f.home), club(f.away), f.date)
    };
    format!("repos impossible entre {} et {}", label(other), label(new))
}

/// Where a day is looked for, in the order tried.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// Around the first date, off the days reserved for cup rounds and play-offs to come.
    Near,
    /// Later in the season, for a national match: the first day free for both teams.
    Postponed,
    /// Around the first date, reserved days included.
    Reserved,
    /// Later in the season, reserved days included.
    PostponedReserved,
}

/// Finds a day for `f` clear of every other match of its teams, moving up to `chain` of them.
/// Matches in `moves` stay on their new day. Leaves `moves` as it was on failure. `how`: where to look, days of rest.
fn place(
    w: &World,
    f: FixtureId,
    chain: usize,
    how: (Reach, i32),
    moves: &mut Vec<(FixtureId, Date)>,
) -> bool {
    if w.fixtures[f.index()].date <= w.meta.today {
        return false; // played, or being played
    }
    for day in days(w, f, how) {
        let close = close_to(w, f, day, moves, how.1);
        if close.len() > chain || close.iter().any(|c| moves.iter().any(|(m, _)| m == c)) {
            continue;
        }
        let mark = moves.len();
        moves.push((f, day));
        let left = chain - close.len();
        let done = close
            .iter()
            .all(|&c| moves.iter().any(|(m, _)| *m == c) || place(w, c, left, how, moves));
        if done {
            return true;
        }
        moves.truncate(mark);
    }
    false
}

fn date(w: &World, moves: &[(FixtureId, Date)], f: FixtureId) -> Date {
    let moved = moves.iter().find(|(m, _)| *m == f);
    moved.map_or(w.fixtures[f.index()].date, |&(_, day)| day)
}

/// The other matches of the teams of `f` that leave less than `rest` days around `day`, or
/// the other leg of its tie when `day` would put them out of order.
fn close_to(
    w: &World,
    f: FixtureId,
    day: Date,
    moves: &[(FixtureId, Date)],
    rest: i32,
) -> Vec<FixtureId> {
    let fx = &w.fixtures[f.index()];
    let mut close = Vec::new();
    for team in [fx.home, fx.away] {
        let recent = (w.fixtures_of_team(team).iter().rev())
            .take_while(|g| day.days() - w.fixtures[g.index()].date.days() < OLD_DAYS);
        for &g in recent {
            let gap = date(w, moves, g).days() - day.days();
            let other = &w.fixtures[g.index()];
            let same_tie = (other.edition, other.round) == (fx.edition, fx.round)
                && (other.home, other.away) == (fx.away, fx.home);
            let reversed = same_tie && (other.leg > fx.leg) != (gap > 0);
            if g != f && (gap.abs() < rest || reversed) && !close.contains(&g) {
                close.push(g);
            }
        }
    }
    close
}

/// The days a national competition never plays on: those its calendar blocks, and the continental weeks. These are open to
/// the cup of the leagues and to the divisions with dates of their own, and the national cup plays in those of its rounds.
fn closed_days(w: &World, edition: EditionId) -> Vec<(Date, Date)> {
    let season = w.editions[edition.index()].season;
    let s = &w.seasons[season.index()];
    let nation = &w.nations[w.season_nation(season).index()];
    let model = &w.rules.calendars[usize::from(nation.calendar)];
    let c = competition(w, edition);
    let tier = match c.kind {
        CompetitionKind::League | CompetitionKind::SecondStage | CompetitionKind::Playout => {
            usize::from(c.tier) - 1
        }
        CompetitionKind::Playoff => usize::from(c.tier),
        _ => 0,
    };
    let own = model.division(tier);
    let mut closed = blocked_ranges(&own, &w.rules.defaults, s.start.ymd().0);
    let league_cup = c.kind == CompetitionKind::Cup && c.tier > 0;
    if !league_cup && !model.is_lower(tier) {
        let mut weeks = national_continental_weeks(&w.rules, s.start, s.end);
        if c.kind == CompetitionKind::Cup {
            let rounds = cup_round_dates(w, edition);
            weeks.retain(|(a, b)| !rounds.iter().any(|day| (a..=b).contains(&day)));
        }
        closed.extend(weeks);
    }
    closed
}

/// The first day from `day` on that a national competition may play on.
pub(crate) fn open_day(w: &World, edition: EditionId, mut day: Date) -> Date {
    let closed = closed_days(w, edition);
    while let Some(&(_, end)) = closed.iter().find(|&&(a, b)| (a..=b).contains(&day)) {
        day = end.add_days(1);
    }
    day
}

/// Days `f` may be played on, the preferred one first.
fn days(w: &World, f: FixtureId, (reach, rest): (Reach, i32)) -> Vec<Date> {
    let fx = &w.fixtures[f.index()];
    let c = competition(w, fx.edition);
    let id = w.editions[fx.edition.index()].season;
    let season = &w.seasons[id.index()];
    if c.kind == CompetitionKind::ContinentalSupercup {
        return vec![fx.date];
    }
    let postponed = matches!(reach, Reach::Postponed | Reach::PostponedReserved);
    if c.kind == CompetitionKind::Continental {
        if postponed {
            return Vec::new();
        }
        let conf = w.rules.continental.as_ref().expect("checked on load");
        let stage = Stage::from_round(fx.round).expect("a continental round is a stage");
        let rules = &conf.competitions[usize::from(c.tier) - 1];
        let year = season.start.ymd().0;
        let days = leg_days(rules, stage, usize::from(fx.leg) - 1, year);
        let others = days.into_iter().map(|(day, _)| day);
        return std::iter::once(fx.date)
            .chain(others.filter(|&day| day != fx.date && day > w.meta.today))
            .collect();
    }
    let taken = closed_days(w, fx.edition);
    let first = fx.moved_from.unwrap_or(fx.date);
    let (mut kept, mut last) = (Vec::new(), season.end);
    match c.kind {
        // A cup round is over before the next one is drawn.
        CompetitionKind::Cup => {
            if let Some(draw) = cup_draws(w, fx.edition).get(usize::from(fx.round)) {
                last = draw.add_days(-1);
            }
        }
        // The table is final after the last round; that of a first stage says who plays in the second one.
        CompetitionKind::League | CompetitionKind::SecondStage
            if postponed || c.kind == CompetitionKind::League && stages::goes_on(w, fx.edition) =>
        {
            let rounds = w.fixtures_of(fx.edition).iter();
            let planned = rounds.map(|g| &w.fixtures[g.index()]);
            let end = planned.map(|g| g.moved_from.unwrap_or(g.date)).max();
            last = end.expect("a league has matches");
        }
        _ => {}
    }
    // The play-offs wait for a postponed decider or play-off match (`knockout::playoff_round`).
    let followed = c.kind == CompetitionKind::Decider || is_playoff(c.kind);
    let ignored = matches!(reach, Reach::Reserved | Reach::PostponedReserved)
        || c.kind == CompetitionKind::Supercup
        || followed && postponed;
    if !ignored {
        let tier = match c.kind {
            CompetitionKind::League | CompetitionKind::SecondStage => usize::from(c.tier) - 1,
            _ => 0,
        };
        kept = specials(w, id, tier);
        kept.retain(|&day| day != first);
    }
    let free = |day: Date| {
        day > w.meta.today
            && (season.start..=last).contains(&day)
            && !taken.iter().any(|&(a, b)| (a..=b).contains(&day))
            && kept.iter().all(|k| (k.days() - day.days()).abs() >= rest)
    };
    if postponed {
        return (first.days() + 1..=last.days())
            .map(Date::from_days)
            .filter(|&day| free(day))
            .collect();
    }
    let late = c.kind == CompetitionKind::Cup && c.tier > 0;
    (SHIFTS.iter())
        .chain(LATE_SHIFTS.iter().filter(|_| late))
        .map(|&shift| first.add_days(shift))
        .filter(|&day| day == first || free(day))
        .filter(|&day| day > w.meta.today)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use ofm_core::{Date, Rng, Weekday};
    use ofm_rules::{Stage, blocked_ranges, leg_days};
    use ofm_world::{
        CompetitionId, CompetitionKind, Edition, EditionId, Fixture, FixtureId, GenParams,
        NationId, Reason, Season, TeamId, World, WorldSize,
    };

    use super::ensure_rest;
    use crate::knockout::{add_match, competition};
    use crate::plan::national_continental_weeks;
    use crate::test_support::rules;
    use crate::{Simulation, new_game};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// The demo world with the 2026-27 editions of the three continental competitions and their supercup, empty, in
    /// a closed season: the engine draws nothing in them.
    fn demo_with_editions() -> (Simulation, Vec<EditionId>) {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 42).unwrap();
        let w = &mut sim.world;
        let season = w.add_season(Season {
            nation: None,
            start: d(2026, 7, 1),
            end: d(2027, 6, 30),
            closed: true,
            international: false,
            synthetic: false,
        });
        let editions = (w.continental_competitions().to_vec().into_iter())
            .take(4)
            .map(|competition| {
                w.add_edition(Edition {
                    competition,
                    season,
                })
            })
            .collect();
        (Simulation::new(sim.world), editions) // the next opening is a year later
    }

    /// The under-19 team of `team`'s club: a stand-in for a foreign opponent, with no match.
    fn foreign(team: TeamId) -> TeamId {
        TeamId(team.0 + 1)
    }

    /// Plays `team` at home in a continental edition, and returns the match.
    fn continental(
        sim: &mut Simulation,
        edition: EditionId,
        (stage, leg): (Stage, u8),
        date: Date,
        team: TeamId,
    ) -> FixtureId {
        let venue = sim.world.home_stadium(team);
        let pair = (team, foreign(team));
        add_match(sim, edition, (stage.round(), leg), date, pair, venue);
        FixtureId(sim.world.fixtures.len() as u32 - 1)
    }

    fn league_matches(w: &World) -> Vec<FixtureId> {
        (0..w.fixtures.len() as u32)
            .map(FixtureId)
            .filter(|f| {
                competition(w, w.fixtures[f.index()].edition).kind == CompetitionKind::League
            })
            .collect()
    }

    /// Every team rests three days between two matches, and every national match stays in its
    /// season, off the blocked days and off the continental weeks.
    fn assert_legal(w: &World) {
        let mut days: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
        for f in &w.fixtures {
            days.entry(f.home).or_default().push(f.date);
            days.entry(f.away).or_default().push(f.date);
        }
        for (team, days) in &mut days {
            days.sort_unstable();
            let close = days.windows(2).find(|p| p[1].days() - p[0].days() < 3);
            assert_eq!(close, None, "{team:?}");
        }
        for f in (w.fixtures.iter()).filter(|f| competition(w, f.edition).nation.is_some()) {
            let id = w.editions[f.edition.index()].season;
            let season = &w.seasons[id.index()];
            let calendar = w.nations[w.season_nation(id).index()].calendar;
            let model = &w.rules.calendars[usize::from(calendar)];
            assert!(season.start <= f.date && f.date <= season.end, "{f:?}");
            let blocked = blocked_ranges(model, &w.rules.defaults, season.start.ymd().0);
            let weeks = national_continental_weeks(&w.rules, season.start, season.end);
            let taken =
                |ranges: &[(Date, Date)]| ranges.iter().any(|&(a, b)| a <= f.date && f.date <= b);
            assert!(!taken(&blocked) && !taken(&weeks), "{f:?}");
        }
    }

    #[test]
    fn a_league_match_moves_away_from_a_continental_one() {
        let (mut sim, editions) = demo_with_editions();
        // The Saturday after a Thursday of league phase, in the third competition.
        let (thursday, saturday) = (d(2026, 12, 10), d(2026, 12, 12));
        let w = &sim.world;
        let matches: Vec<FixtureId> = (league_matches(w).into_iter())
            .filter(|f| (w.fixtures[f.index()].date.days() - saturday.days()).abs() <= 6)
            .collect();
        let league = *(matches.iter())
            .find(|f| w.fixtures[f.index()].date.weekday() == Weekday::Sat)
            .expect("un match de championnat le samedi");
        let first = w.fixtures[league.index()].date;
        let team = w.fixtures[league.index()].home;
        let day = first.add_days(thursday.days() - saturday.days());
        continental(&mut sim, editions[2], (Stage::League, 5), day, team);
        let f = &sim.world.fixtures[league.index()];
        assert_eq!((f.date, f.moved_from), (first.add_days(1), Some(first)));
        assert_eq!(Simulation::new(sim.world.clone()).agenda, sim.agenda);
    }

    /// One club on Thursday, its next league opponent on the Tuesday after: no day of the weekend
    /// leaves three days to both, so the Tuesday match goes to the Wednesday of its matchday.
    #[test]
    fn a_continental_match_changes_day_when_the_weekend_cannot_hold() {
        let (mut sim, editions) = demo_with_editions();
        let conf = sim.world.rules.continental.clone().unwrap();
        // Two consecutive weeks of matches around a weekend of league.
        let stages = [Stage::Playoff, Stage::KnockoutPlayoff, Stage::Last16];
        let (stage, thursday, league) = (stages.into_iter())
            .find_map(|stage| {
                let thursday = leg_days(&conf.competitions[1], stage, 0, 2026)[0].0;
                let w = &sim.world;
                let league = league_matches(w).into_iter().find(|f| {
                    let days = w.fixtures[f.index()].date.days() - thursday.days();
                    (1..=3).contains(&days)
                });
                Some((stage, thursday, league?))
            })
            .expect("un week-end de championnat entre deux semaines continentales");
        let f = &sim.world.fixtures[league.index()];
        let (home, away) = (f.home, f.away);
        continental(&mut sim, editions[1], (stage, 1), thursday, home);
        let tuesday = thursday.add_days(5);
        let second = continental(&mut sim, editions[0], (stage, 2), tuesday, away);
        let date = |f: FixtureId| sim.world.fixtures[f.index()].date;
        assert_eq!(date(league), thursday.add_days(3));
        assert_eq!(date(second), tuesday.add_days(1));
        assert_eq!(Simulation::new(sim.world.clone()).agenda, sim.agenda);
    }

    /// The last league match between two matches that never move: no day is three days from both.
    #[test]
    fn two_days_of_rest_are_the_last_resort() {
        let (mut sim, editions) = demo_with_editions();
        let w = &sim.world;
        let all = league_matches(w).into_iter();
        let last = all.max_by_key(|f| w.fixtures[f.index()].date).unwrap();
        let (day, team) = (w.fixtures[last.index()].date, w.fixtures[last.index()].home);
        let supercup = |sim: &mut Simulation, day| {
            continental(sim, editions[3], (Stage::Final, 1), day, team);
        };
        supercup(&mut sim, day.add_days(3));
        assert_eq!(sim.world.fixtures[last.index()].date, day);
        supercup(&mut sim, day.add_days(-2));
        assert_eq!(sim.world.fixtures[last.index()].date, day);
        assert_eq!(Simulation::new(sim.world.clone()).agenda, sim.agenda);
    }

    /// League matches three days apart on both sides of a continental one: making room nearby
    /// would move them all, so the match is played later in the season.
    #[test]
    fn a_league_match_is_postponed_when_every_nearby_day_is_taken() {
        let (mut sim, editions) = demo_with_editions();
        let conf = sim.world.rules.continental.clone().unwrap();
        let thursday = leg_days(&conf.competitions[1], Stage::League, 4, 2026)[0].0;
        let team = sim.world.fixtures[league_matches(&sim.world)[0].index()].home;
        let mut league: Vec<FixtureId> = (league_matches(&sim.world).into_iter())
            .filter(|f| {
                let f = &sim.world.fixtures[f.index()];
                [f.home, f.away].contains(&team) && f.date > thursday.add_days(-6)
            })
            .collect();
        league.sort_by_key(|f| sim.world.fixtures[f.index()].date);
        let end = sim.world.fixtures[league.last().unwrap().index()].date;
        for (f, shift) in league.iter().zip([-3, 1, 4, 7, 10, 13, 16]) {
            sim.world.fixtures[f.index()].date = thursday.add_days(shift);
        }
        let mut sim = Simulation::new(sim.world);
        continental(&mut sim, editions[1], (Stage::League, 5), thursday, team);
        let w = &sim.world;
        let moved: Vec<FixtureId> = (0..w.fixtures.len() as u32)
            .map(FixtureId)
            .filter(|f| w.fixtures[f.index()].moved_from.is_some())
            .collect();
        assert_eq!(moved, [league[1]]);
        let f = &w.fixtures[league[1].index()];
        assert!(f.date > thursday.add_days(4) && f.date < end, "{}", f.date);
        for &g in [f.home, f.away].iter().flat_map(|&t| w.fixtures_of_team(t)) {
            let gap = w.fixtures[g.index()].date.days() - f.date.days();
            assert!(g == league[1] || gap.abs() >= 3);
        }
        assert_eq!(Simulation::new(sim.world.clone()).agenda, sim.agenda);
    }

    /// A continental evening that cannot move, on every day around the play-offs of every shipped
    /// format: its legs and rounds follow one another and the season still ends.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "mesuré en --release")]
    fn play_offs_wait_for_a_continental_final() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        let supercup = (0..sim.world.competitions.len())
            .map(CompetitionId::from_index)
            .find(|c| {
                sim.world.competitions[c.index()].kind == CompetitionKind::ContinentalSupercup
            })
            .unwrap();
        // This season stands for the real one: no other continental match is played.
        let season = sim.world.add_season(Season {
            nation: None,
            start: d(2026, 7, 1),
            end: d(2027, 6, 30),
            closed: true,
            international: false,
            synthetic: false,
        });
        let evening = sim.world.add_edition(Edition {
            competition: supercup,
            season,
        });
        let mut before = Simulation::new(sim.world);
        before.advance_until(d(2027, 5, 10));
        let playoffs = |w: &World| -> Vec<EditionId> {
            (0..w.editions.len())
                .map(EditionId::from_index)
                .filter(|&e| competition(w, e).kind == CompetitionKind::Playoff)
                .filter(|&e| !w.fixtures_of(e).is_empty())
                .filter(|&e| w.seasons[w.editions[e.index()].season.index()].closed)
                .collect()
        };
        let mut reference = Simulation::new(before.world.clone());
        reference.advance_until(d(2027, 7, 1));
        let w = &reference.world;
        let profiles: BTreeSet<u16> = (playoffs(w).iter())
            .map(|&e| w.season_nation(w.editions[e.index()].season))
            .map(|n| w.nations[n.index()].profile)
            .collect();
        assert_eq!(profiles.len(), w.rules.profiles.len());
        for shift in 0..20 {
            let day = d(2027, 5, 16).add_days(shift);
            let mut sim = Simulation::new(before.world.clone());
            for e in playoffs(&reference.world) {
                let teams: Vec<TeamId> = reference.world.teams_in_edition(e).collect();
                let team = teams[shift as usize % teams.len()];
                continental(&mut sim, evening, (Stage::Final, 1), day, team);
            }
            sim.advance_until(d(2027, 7, 1));
            let w = &sim.world;
            assert_legal(w);
            let finished = playoffs(w);
            assert_eq!(finished.len(), playoffs(&reference.world).len());
            for e in finished {
                let mut won = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
                assert!(won.any(|o| matches!(o.reason, Reason::Won { .. })));
                let matches = || w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()]);
                for f in matches() {
                    let teams = [f.home, f.away];
                    let earlier = |g: &&Fixture| {
                        teams.contains(&g.home) && (g.round, g.leg) < (f.round, f.leg)
                    };
                    assert!(matches().filter(earlier).all(|g| g.date < f.date), "{f:?}");
                }
            }
            assert_eq!(Simulation::new(sim.world.clone()).agenda, sim.agenda);
        }
    }

    /// A full league phase for eight clubs of one nation, on random days of their matchdays.
    #[test]
    fn a_whole_autumn_of_continental_matches_leaves_every_team_rested() {
        for seed in 0..10 {
            let (mut sim, editions) = demo_with_editions();
            let conf = sim.world.rules.continental.clone().unwrap();
            let mut rng = Rng::from_seed(seed);
            let first = sim.world.season_at(NationId(0), d(2026, 9, 1)).unwrap();
            let top = sim.world.editions_of_season(first)[0];
            let mut clubs: Vec<TeamId> = sim.world.teams_in_edition(top).collect();
            for i in 0..8 {
                let k = i + rng.below((clubs.len() - i) as u32) as usize;
                clubs.swap(i, k);
                // Four clubs in the first competition, two in each other.
                let tier = [0, 0, 0, 0, 1, 1, 2, 2][i];
                let c = &conf.competitions[tier];
                for matchday in 1..=c.league_phase.matchdays() {
                    let days = leg_days(c, Stage::League, usize::from(matchday) - 1, 2026);
                    let (day, _) = *rng.pick(&days);
                    let leg = (Stage::League, matchday);
                    continental(&mut sim, editions[tier], leg, day, clubs[i]);
                }
            }
            assert_legal(&sim.world);
            let w = &sim.world;
            assert!(w.fixtures.iter().any(|f| f.moved_from.is_some()));
            // The national cup is drawn among the moved matches, then the season goes on.
            sim.advance_until(d(2026, 12, 20));
            assert_legal(&sim.world);
        }
    }

    #[test]
    #[should_panic(expected = "repos impossible")]
    fn two_continental_matches_the_same_day_are_an_engine_defect() {
        let (mut sim, editions) = demo_with_editions();
        let day = d(2026, 10, 15);
        continental(&mut sim, editions[1], (Stage::League, 2), day, TeamId(0));
        continental(&mut sim, editions[1], (Stage::League, 2), day, TeamId(0));
    }

    #[test]
    fn nothing_moves_without_a_conflict() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 42).unwrap();
        let all: Vec<FixtureId> = (0..sim.world.fixtures.len() as u32)
            .map(FixtureId)
            .collect();
        let before = sim.world.fixtures.clone();
        ensure_rest(&mut sim, &all);
        assert_eq!(sim.world.fixtures, before);
    }
}
