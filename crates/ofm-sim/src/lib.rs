//! The simulation: a world plus the agenda derived from its tables. A simulated day pops only
//! that day's due items.

mod continental;
mod control;
mod development;
mod finance;
mod generation;
mod international;
mod knockout;
mod league;
mod life;
mod market;
mod matchday;
mod medical;
mod news;
mod plan;
mod rest;
mod scouting;
mod season;
mod selection;
mod stages;
mod training;

use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{mem, thread};

use ofm_core::{Agenda, Date};
use ofm_rules::{RuleSet, RulesError, Stage, check_continental};
use ofm_world::content::Content;
use ofm_world::generate::generate_with;
use ofm_world::{ClubId, ContractId, EditionId, FixtureId, GenParams, SeasonId, World};

pub use continental::{
    SeasonPoints, club_coefficient, exempt_rounds, league_phase_ranking, nation_coefficient,
    nation_ranking, nation_season_value, nation_values, qualifying_season, season_points,
};
pub use development::{Progress, outlook, progress, training_week};
pub use international::{
    has_retired, nations_divisions, nations_groups, nations_host, nations_table, nations_winner,
    on_duty, rules_of as nations_rules, world_ranking,
};
pub use knockout::tie_winner;
pub use league::league_ranking;
pub use life::{
    BoardView, Climate, Demand, DressingRoom, Echo, Heard, Intent, Meeting, Mind, MoodReasons, No,
    Reaction, Refusal, Say, Standing, Tell, TrustReasons, board_view, dressing_room, mind,
};
pub use market::{
    Barrier, Proposal, Quote, Reply, Status, Way, believed_value, extension, places, quote,
    release_cost, transfer_window, value as player_value,
};
pub use matchday::{Live, Moment, Replay, live, replay};
pub use medical::{Character, character, expected_return, injury_risk, load_at};
pub use news::{News, Why, news, stops};
pub use plan::{
    FEASIBILITY_SEASONS, check_feasibility, check_reserves, national_continental_weeks,
};
pub use scouting::{Judge, Judgement, Means, means};
pub use selection::{LineUp, Missing, energy_at, line_up, next_fixture, team_strength};
pub use stages::{crowns, head_start, table_of};
pub use training::{next_week, week_plan};

/// Why a game could not be created.
#[derive(Debug)]
pub enum NewGameError {
    Rules(RulesError),
    /// A nation whose rules cannot hold its seasons: its profile, calendar model and name.
    Nation {
        profile: String,
        calendar: String,
        nation: String,
        problem: String,
    },
}

impl fmt::Display for NewGameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NewGameError::Rules(e) => write!(f, "règles invalides : {e}"),
            NewGameError::Nation {
                profile,
                calendar,
                nation,
                problem,
            } => write!(
                f,
                "nations/{profile}.toml et calendars/{calendar}.toml, nation {nation} : {problem}"
            ),
        }
    }
}

impl std::error::Error for NewGameError {}

/// Validates the rules, generates the world, refuses any nation whose calendar cannot hold its
/// seasons (`plan::FEASIBILITY_SEASONS`: every season to come), plans the first seasons and
/// plays up to `params.start`: nations on the calendar year start the game mid-season.
pub fn new_game(params: &GenParams, rules: RuleSet, seed: u64) -> Result<Simulation, NewGameError> {
    new_game_with(params, rules, &Content::default(), seed)
}

/// The same with a community content.
pub fn new_game_with(
    params: &GenParams,
    rules: RuleSet,
    content: &Content,
    seed: u64,
) -> Result<Simulation, NewGameError> {
    rules.validate().map_err(NewGameError::Rules)?;
    let nations = params.nations.max(content.nations.len() as u32);
    check_confederation(nations, params.start, &rules).map_err(|problem| {
        NewGameError::Rules(RulesError {
            file: "continental/confederation.toml".to_owned(),
            key: String::new(),
            problem,
        })
    })?;
    let mut world = generate_with(params, &rules, content, seed);
    international::invent(&mut world);
    let first_seasons: Vec<SeasonId> = (0..world.seasons.len())
        .map(SeasonId::from_index)
        .filter(|s| !world.seasons[s.index()].closed)
        .collect();
    for &s in &first_seasons {
        let season = &world.seasons[s.index()];
        let nation_id = world.season_nation(s);
        let nation = &world.nations[nation_id.index()];
        let (profile, calendar) = (usize::from(nation.profile), usize::from(nation.calendar));
        let sizes = plan::division_sizes(&world, s);
        let leagues = plan::leagues(&world, s).into_iter();
        let reserves = (leagues.flat_map(|e| world.clubs_in(e)))
            .filter(|c| world.clubs[c.index()].parent.is_some())
            .count();
        check_feasibility(
            &rules,
            profile,
            calendar,
            &sizes,
            season.start.ymd().0,
            plan::FEASIBILITY_SEASONS,
        )
        .and_then(|()| check_reserves(&rules, profile, &sizes, reserves as u32))
        .map_err(|problem| NewGameError::Nation {
            profile: rules.profiles[profile].name.clone(),
            calendar: rules.calendars[calendar].name.clone(),
            nation: world.names.get(nation.name).to_owned(),
            problem,
        })?;
    }
    let mut sim = Simulation::new(world);
    for s in first_seasons {
        let nation = sim.world.season_nation(s);
        plan::plan_season(&mut sim, s, content.nations.get(nation.index()));
    }
    sim.advance_until(params.start);
    Ok(sim)
}

/// Refuses a world with more nations than the access list has ranks, and continental dates that
/// do not hold over `plan::FEASIBILITY_SEASONS`.
fn check_confederation(nations: u32, start: Date, rules: &RuleSet) -> Result<(), String> {
    let Some(conf) = &rules.continental else {
        return Ok(());
    };
    if nations > u32::from(conf.ranks) {
        return Err(format!(
            "la confédération décrit {0} rangs : au plus {0} nations",
            conf.ranks
        ));
    }
    let first = start.ymd().0;
    check_continental(conf, &rules.defaults, first, plan::FEASIBILITY_SEASONS)
}

/// Something due on a day. Variant order is the processing order within a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Due {
    /// The opening of the continental season starting in this year.
    ContinentalOpen(i32),
    /// The draw of a cup or continental round.
    Draw(EditionId, u8),
    Fixture(FixtureId),
    /// The last day of a month: wages, bills and the money due.
    Payday,
    ContractEnd(ContractId),
    /// The last day of a season: the next one is opened.
    SeasonEnd(SeasonId),
    /// Every four weeks: players grow and decline.
    Review,
    /// A club without a coach finds one.
    Hire(ClubId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayReport {
    pub date: Date,
    pub fixtures: u32,
    pub seasons_closed: Vec<SeasonId>,
}

/// `work(state, i)` for every `i` below `count`, on `threads` threads: the results in order,
/// whatever their number.
pub(crate) fn in_parallel<S, T: Send>(
    threads: usize,
    count: usize,
    state: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, usize) -> T + Sync,
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let run = || {
        let (mut state, mut done) = (state(), Vec::new());
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= count {
                return done;
            }
            done.push((i, work(&mut state, i)));
        }
    };
    let threads = threads.min(count);
    let mut done = if threads <= 1 {
        run()
    } else {
        thread::scope(|scope| {
            let workers: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
            (workers.into_iter())
                .flat_map(|w| w.join().expect("a worker does not panic"))
                .collect()
        })
    };
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, result)| result).collect()
}

pub struct Simulation {
    pub(crate) world: World,
    pub(crate) agenda: Agenda<Due>,
    threads: usize,
    drawn_scores: bool,
    /// Players to search in, built when the market needs it.
    scouts: Option<market::Scouting>,
    /// Coaches to choose among, built when a club needs one.
    coaches: Option<life::Coaches>,
}

impl Simulation {
    /// Rebuilds the agenda from the tables: it is never saved.
    pub fn new(world: World) -> Simulation {
        let mut agenda = Agenda::default();
        for (i, f) in world.fixtures.iter().enumerate() {
            if f.score.is_none() {
                agenda.push(f.date, Due::Fixture(FixtureId::from_index(i)));
            }
        }
        for (on, due) in
            (knockout::pending_draws(&world).into_iter()).chain(continental::pending(&world))
        {
            agenda.push(on, due);
        }
        for (i, c) in world.contracts.iter().enumerate() {
            if c.end >= world.meta.today {
                agenda.push(c.end, Due::ContractEnd(ContractId::from_index(i)));
            }
        }
        agenda.push(finance::month_end(world.meta.today), Due::Payday);
        agenda.push(development::next_review(world.meta.today), Due::Review);
        for (on, due) in life::searches(&world) {
            agenda.push(on, due);
        }
        for (i, s) in world.seasons.iter().enumerate() {
            // a continental season is closed by the opening of the next one
            if !s.closed && s.nation.is_some() {
                agenda.push(s.end, Due::SeasonEnd(SeasonId::from_index(i)));
            }
        }
        Simulation {
            world,
            agenda,
            threads: thread::available_parallelism().map_or(1, usize::from),
            drawn_scores: false,
            scouts: None,
            coaches: None,
        }
    }

    /// Plays the matches of a day on `threads` threads, one per processor by default. The world
    /// is the same whatever their number.
    pub fn with_threads(mut self, threads: usize) -> Simulation {
        self.threads = threads.max(1);
        self
    }

    /// Draws the scores by lot instead of playing the matches, with neither market nor money: for
    /// the tests of the calendar over dozens of seasons.
    #[doc(hidden)]
    pub fn with_drawn_scores(mut self) -> Simulation {
        self.drawn_scores = true;
        self
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    /// Lends the world to code that keeps what it is given, such as a script engine. Nothing can change meanwhile; a reader
    /// that keeps it past the call only costs a copy.
    pub fn lend<R>(&mut self, read: impl FnOnce(&Rc<World>) -> R) -> R {
        let world = Rc::new(mem::take(&mut self.world));
        let out = read(&world);
        self.world = Rc::unwrap_or_clone(world);
        out
    }

    pub fn into_world(self) -> World {
        self.world
    }

    pub fn advance_day(&mut self) -> DayReport {
        let today = self.world.meta.today;
        international::morning(self, self.drawn_scores);
        let mut report = DayReport {
            date: today,
            fixtures: 0,
            seasons_closed: Vec::new(),
        };
        let (mut matches, mut played) = (Vec::new(), Vec::new());
        let mut progressed = false;
        for due in self.agenda.take_day(today) {
            if !progressed && due > Due::Fixture(FixtureId(u32::MAX)) {
                played = mem::take(&mut matches);
                self.play(&played);
                progressed = true;
            }
            match due {
                Due::ContinentalOpen(year) => continental::open(self, year),
                Due::Draw(e, round) => match Stage::from_round(round) {
                    Some(stage) if continental::is_competition(&self.world, e) => {
                        continental::draw(self, e, stage);
                    }
                    _ => knockout::draw(self, e, round),
                },
                Due::Fixture(f) => matches.push(f),
                Due::Payday => {
                    if !self.drawn_scores {
                        finance::payday(&mut self.world);
                        market::month(self);
                        match today.ymd().1 {
                            1 | 7 => {
                                generation::retire(self);
                                life::give_up(self);
                            }
                            _ => {}
                        }
                    }
                    let next = finance::month_end(today.add_days(1));
                    self.agenda.push(next, Due::Payday);
                }
                Due::ContractEnd(c) if self.drawn_scores => self.renew(c),
                Due::ContractEnd(c) => market::contract_ends(self, c),
                Due::SeasonEnd(s) => {
                    season::close_season(self, s);
                    report.seasons_closed.push(s);
                }
                Due::Review => {
                    if !self.drawn_scores {
                        development::review(self);
                        life::review(self);
                    }
                    let next = development::next_review(today.add_days(1));
                    self.agenda.push(next, Due::Review);
                }
                Due::Hire(club) => life::hire(self, club),
            }
        }
        if !progressed {
            played = matches;
            self.play(&played);
        }
        report.fixtures = played.len() as u32;
        if !self.drawn_scores {
            medical::train(self, &played);
            medical::admit(&mut self.world);
            market::day(self);
            scouting::week(&mut self.world);
        }
        let kept = i32::from(self.world.rules.defaults.match_sheet_days);
        self.world.forget_sheets_before(today.add_days(1 - kept));
        self.world.meta.today = today.add_days(1);
        report
    }

    /// Simulates days while `today < date`; returns how many.
    pub fn advance_until(&mut self, date: Date) -> u32 {
        let mut days = 0;
        while self.world.meta.today < date {
            self.advance_day();
            days += 1;
        }
        days
    }

    /// Simulates days until each nation has closed `n` more seasons; returns how many.
    pub fn advance_seasons(&mut self, n: u32) -> u32 {
        // an unreachable close would loop forever: every nation needs an open season still to end
        let mut left = vec![0; self.world.nations.len()];
        for nation in self.world.nations_in_play() {
            left[nation.index()] = n;
            let open = self.world.seasons_of(nation).iter().any(|s| {
                let s = &self.world.seasons[s.index()];
                !s.closed && s.end >= self.world.meta.today
            });
            assert!(
                open,
                "{} : aucune saison en cours à clore (saison close ou terminée avant {})",
                self.world
                    .names
                    .get(self.world.nations[nation.index()].name),
                self.world.meta.today
            );
        }
        let mut days = 0;
        while left.iter().any(|&l| l > 0) {
            for s in self.advance_day().seasons_closed {
                if let Some(nation) = self.world.seasons[s.index()].nation {
                    let l = &mut left[nation.index()];
                    *l = l.saturating_sub(1);
                }
            }
            days += 1;
        }
        days
    }

    /// Plays the matches of the day, then the closings they trigger, then what clubs make of them.
    fn play(&mut self, matches: &[FixtureId]) {
        let outcomes = if self.drawn_scores {
            matchday::draw_scores(&mut self.world, matches);
            Vec::new()
        } else {
            matchday::play(&mut self.world, matches, self.threads)
        };
        let touched = (matches.iter())
            .map(|f| self.world.fixtures[f.index()].edition)
            .collect();
        self.progress(&touched);
        life::after_matches(self, &outcomes);
    }

    /// Reacts to the day's results, edition by edition: league closings and deciders, knockout
    /// rounds, continental rounds; then the continental draws this makes possible.
    fn progress(&mut self, touched: &BTreeSet<EditionId>) {
        for &e in touched {
            league::progress(self, e);
            knockout::progress(self, e);
            continental::progress(self, e);
            international::progress(self, e);
        }
        if touched
            .iter()
            .any(|&e| continental::is_competition(&self.world, e))
        {
            continental::schedule_draws(self);
        }
    }

    // shortcut: the staff but the coach sign again without a word, until their market exists; so does
    // everyone when scores are drawn by lot
    fn renew(&mut self, c: ContractId) {
        let years = i32::from(self.world.rules.balance.renewal_years);
        let contract = &mut self.world.contracts[c.index()];
        let (y, m, d) = contract.end.ymd();
        // a 29 February falls back to the 28th
        let end = Date::from_ymd(y + years, m, d)
            .or_else(|| Date::from_ymd(y + years, m, 28))
            .expect("renewed date in range");
        contract.end = end;
        self.agenda.push(end, Due::ContractEnd(c));
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use ofm_rules::RuleSet;
    use ofm_world::{CompetitionKind, GenParams, NationId, WorldSize, generate};

    pub fn rules() -> RuleSet {
        RuleSet::load_dir(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../data"
        )))
        .expect("repository rules load")
    }

    pub fn demo() -> World {
        generate(&GenParams::preset(WorldSize::Demo), &rules(), 7)
    }

    /// Forty nations with the smallest elites that fill the continental competitions, once the
    /// play-off round is over. Shared: building it takes a while in debug.
    pub fn forty_qualified() -> Simulation {
        static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
            let clubs = 960;
            let params = GenParams {
                nations: 40,
                clubs,
                persons: clubs * ofm_world::generate::PERSONS_PER_CLUB,
                ..GenParams::preset(WorldSize::Full)
            };
            let mut sim = new_game(&params, rules(), 42).unwrap();
            sim.advance_until(Date::from_ymd(2026, 8, 28).unwrap());
            sim.into_world()
        });
        Simulation::new(WORLD.clone())
    }

    /// The same world once the three league phases are over.
    pub fn forty_ranked() -> Simulation {
        static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
            let mut sim = forty_qualified();
            sim.advance_until(Date::from_ymd(2027, 1, 29).unwrap());
            sim.into_world()
        });
        Simulation::new(WORLD.clone())
    }

    /// The same world once the three finals are played, before the next opening.
    pub fn forty_finished() -> Simulation {
        static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
            let mut sim = forty_ranked();
            sim.advance_until(Date::from_ymd(2027, 6, 6).unwrap());
            sim.into_world()
        });
        Simulation::new(WORLD.clone())
    }

    /// The last season of nation 0 that is not closed.
    pub fn current_season(sim: &Simulation) -> SeasonId {
        let w = sim.world();
        *w.seasons_of(NationId(0))
            .iter()
            .rfind(|s| !w.seasons[s.index()].closed)
            .expect("an open season")
    }

    pub fn edition_of_kind(w: &World, season: SeasonId, kind: CompetitionKind) -> EditionId {
        *w.editions_of_season(season)
            .iter()
            .find(|e| w.competitions[w.editions[e.index()].competition.index()].kind == kind)
            .expect("an edition of this kind")
    }

    /// League editions of the season, by division.
    #[allow(dead_code)] // used by the tests of the next tasks
    pub fn leagues_of(w: &World, season: SeasonId) -> Vec<EditionId> {
        let comp = |e: &EditionId| &w.competitions[w.editions[e.index()].competition.index()];
        let mut v: Vec<EditionId> = w
            .editions_of_season(season)
            .iter()
            .copied()
            .filter(|e| comp(e).kind == CompetitionKind::League)
            .collect();
        v.sort_by_key(|e| comp(e).tier);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use ofm_world::{Contract, Fixture, Job, NationId, Role, TeamId};

    #[test]
    fn a_fixture_is_played_on_its_day() {
        let mut w = demo();
        let today = w.meta.today;
        let season = w.season_at(NationId(0), today).unwrap();
        let e = w.editions_of_season(season)[0];
        let teams: Vec<TeamId> = w.teams_in_edition(e).take(2).collect();
        let f = w.add_fixture(Fixture {
            edition: e,
            round: 1,
            leg: 1,
            date: today,
            home: teams[0],
            away: teams[1],
            venue: w.home_stadium(teams[0]),
            score: None,
            moved_from: None,
        });
        let mut sim = Simulation::new(w);
        assert_eq!(sim.advance_day().fixtures, 1);
        assert!(sim.world().fixtures[f.index()].score.is_some());
        assert_eq!(sim.world().validate(), Ok(()));
    }

    #[test]
    fn at_the_end_of_a_contract_the_staff_stay_and_a_player_is_free() {
        let mut w = demo();
        let today = w.meta.today;
        let of = |staff: bool| {
            // the board judges the coach: see `life`
            let role = |c: &Contract| w.persons[c.person.index()].role;
            w.contracts
                .iter()
                .position(|c| match role(c) {
                    Role::Staff(job) => staff && job != Job::HeadCoach,
                    _ => !staff,
                })
                .unwrap()
        };
        let (staff, player) = (of(true), of(false));
        w.contracts[staff].end = today;
        w.contracts[player].end = today;
        let person = w.contracts[player].person;
        // or another club could sign him the same day
        w.persons[person.index()].attrs = [1; ofm_world::Attr::COUNT];
        w.persons[person.index()].potential = 1;
        let mut sim = Simulation::new(w);
        sim.advance_day();
        let w = sim.world();
        assert_eq!(
            w.contracts[staff].end.ymd().0,
            today.ymd().0 + i32::from(rules().balance.renewal_years)
        );
        assert_eq!(w.contracts[player].end, today);
        assert_eq!(w.owner_contract(person, w.meta.today), None);
    }

    #[test]
    fn rebuilt_agenda_equals_live_agenda() {
        let mut w = demo();
        let today = w.meta.today;
        w.contracts[0].end = today.add_days(3);
        let season = w.season_at(NationId(0), today).unwrap();
        let e = w.editions_of_season(season)[0];
        let teams: Vec<TeamId> = w.teams_in_edition(e).take(2).collect();
        let mut fixture = |days| {
            let venue = w.home_stadium(teams[0]);
            w.add_fixture(Fixture {
                edition: e,
                round: 1,
                leg: 1,
                date: today.add_days(days),
                home: teams[0],
                away: teams[1],
                venue,
                score: None,
                moved_from: None,
            })
        };
        let (early, late) = (fixture(2), fixture(10));
        let mut sim = Simulation::new(w);
        for _ in 0..5 {
            sim.advance_day();
        }
        assert!(sim.world().fixtures[early.index()].score.is_some());
        assert!(sim.world().fixtures[late.index()].score.is_none());
        let rebuilt = Simulation::new(sim.world().clone());
        assert_eq!(rebuilt.agenda, sim.agenda);
    }

    #[test]
    #[should_panic(expected = "aucune saison en cours")]
    fn advancing_seasons_refuses_a_nation_without_an_open_season() {
        let mut w = demo();
        for s in &mut w.seasons {
            s.closed = true;
        }
        Simulation::new(w).advance_seasons(1);
    }

    #[test]
    #[should_panic(expected = "aucune saison en cours")]
    fn advancing_seasons_refuses_a_season_already_over() {
        let mut w = demo();
        w.meta.today = w.seasons.iter().map(|s| s.end).max().unwrap().add_days(1);
        Simulation::new(w).advance_seasons(1);
    }

    #[test]
    fn advance_until_counts_days_and_helpers_find_the_open_season() {
        let mut sim = Simulation::new(demo());
        let today = sim.world().meta.today;
        assert_eq!(sim.advance_until(today.add_days(3)), 3);
        assert_eq!(sim.advance_until(today), 0);
        let season = current_season(&sim);
        assert!(!leagues_of(sim.world(), season).is_empty());
        let _ = edition_of_kind(sim.world(), season, ofm_world::CompetitionKind::Cup);
    }
}
