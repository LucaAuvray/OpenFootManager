use std::collections::{BTreeMap, BTreeSet};

use ofm_core::Date;
use ofm_rules::{NationsFormat, Stage};
use ofm_world::{
    CompetitionKind, EditionId, Fixture, GenParams, NationId, Reason, TeamId, World, WorldSize,
};

use super::*;
use crate::knockout::competition;
use crate::new_game;
use crate::test_support::rules;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

fn params(nations: u32) -> GenParams {
    let clubs = nations * 12;
    GenParams {
        nations,
        clubs,
        persons: clubs * ofm_world::generate::PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Demo)
    }
}

/// A world whose scores are drawn by lot, eight years on.
fn eight_years(nations: u32) -> World {
    let mut sim = new_game(&params(nations), rules(), 11)
        .unwrap()
        .with_drawn_scores();
    sim.world.payments.clear(); // no one pays when scores are drawn by lot
    sim.advance_until(d(2034, 7, 20));
    sim.into_world()
}

fn editions(w: &World) -> Vec<EditionId> {
    (w.international_seasons().iter())
        .flat_map(|s| w.editions_of_season(*s))
        .copied()
        .collect()
}

fn fixtures(w: &World, e: EditionId) -> Vec<&Fixture> {
    let ids = w.fixtures_of(e).iter();
    ids.map(|f| &w.fixtures[f.index()]).collect()
}

/// `least`: matches of a nation in a year, at least.
fn check(w: &World, nations: usize, least: usize) {
    assert_eq!(w.validate(), Ok(()));
    let mut held: Vec<(&str, i32)> = Vec::new();
    let mut by_team: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
    for e in editions(w) {
        for f in fixtures(w, e) {
            by_team.entry(f.home).or_default().push(f.date);
            by_team.entry(f.away).or_default().push(f.date);
            let stage = Stage::from_round(f.round).unwrap();
            let finals = rules_of(w, e).is_some_and(|c| c.in_finals(stage));
            let windows = &w.rules.defaults.international_windows;
            let year = f.date.ymd().0;
            let inside = windows.iter().any(|i| {
                let (from, until) = i.resolve(year);
                (from..=until).contains(&f.date)
            });
            assert!(finals || inside, "{} hors fenêtre", f.date);
        }
        let Some(c) = rules_of(w, e) else { continue };
        held.push((&c.key, start_of(w, e)));
        check_edition(w, e, c, nations);
    }
    held.sort_by_key(|h| h.1);
    assert_eq!(
        held,
        [
            ("divisions", 2026),
            ("championship", 2027),
            ("divisions", 2028),
            ("world", 2029),
            ("divisions", 2030),
            ("championship", 2031),
            ("divisions", 2032),
            ("world", 2033),
        ]
    );
    assert_eq!(by_team.len(), nations);
    for (team, mut days) in by_team {
        days.sort_unstable();
        let rest = |two: &[Date]| two[1].days() - two[0].days() >= 3;
        assert!(days.windows(2).all(rest), "repos de {team:?}");
        for year in 2027..2034 {
            let played = days.iter().filter(|on| on.ymd().0 == year).count();
            assert!(
                (least..=17).contains(&played),
                "{team:?} : {played} en {year}"
            );
        }
        let mean = days.len() / 8;
        assert!(
            (least.max(6)..=13).contains(&mean),
            "{team:?} : {mean} par an"
        );
    }
}

fn check_edition(w: &World, e: EditionId, c: &NationsCompetition, nations: usize) {
    let season = w.editions[e.index()].season;
    assert!(w.seasons[season.index()].closed);
    assert_eq!(w.outcomes_of(e).len(), nations);
    assert_eq!(w.entries_of(e).len(), nations);
    let outcomes = || w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]);
    let champion = outcomes().find(|o| o.position == 1).unwrap();
    assert!(matches!(champion.reason, Reason::Won { .. }));
    assert_eq!(nations_winner(w, e), Some(w.nation_of_team(champion.team)));
    let first = c.stages[0].stage;
    for group in nations_groups(w, e, first) {
        assert!(group.len() <= 4);
        for &team in &group {
            let own = |f: &&Fixture| f.round == first.round() && [f.home, f.away].contains(&team);
            assert_eq!(
                fixtures(w, e).into_iter().filter(own).count(),
                2 * (group.len() - 1)
            );
        }
    }
    let host = nations_host(w, e).unwrap();
    let last = [Stage::Semi.round(), Stage::Final.round()];
    let finals =
        |f: &&Fixture| last.contains(&f.round) || c.in_finals(Stage::from_round(f.round).unwrap());
    let tournament: Vec<&Fixture> = fixtures(w, e).into_iter().filter(finals).collect();
    let taking_part: BTreeSet<TeamId> = tournament.iter().flat_map(|f| [f.home, f.away]).collect();
    for f in &tournament {
        assert_eq!(w.nation_of_stadium(f.venue), w.nation_of_team(host));
        assert_ne!(f.away, host, "le pays hôte reçoit");
    }
    let places = w.rules.international.as_ref().unwrap().places(nations);
    match c.format {
        NationsFormat::Divisions => assert_eq!(taking_part.len(), 4),
        NationsFormat::Qualified => {
            assert_eq!(taking_part.len(), places);
            assert!(taking_part.contains(&host));
        }
    }
}

#[test]
fn every_edition_is_played_in_a_small_world() {
    check(&eight_years(8), 8, 8);
}

#[test]
fn every_edition_is_played_in_a_world_of_odd_sizes() {
    // a nation alone in the last division finds no opponent while the others play for theirs
    for (nations, least) in [(9, 2), (17, 2), (22, 6)] {
        check(&eight_years(nations), nations as usize, least);
    }
}

#[test]
fn every_edition_is_played_in_a_world_of_forty_nations() {
    let w = eight_years(40);
    // knocked out early, a nation has friendlies only, and may find no opponent for one of them
    check(&w, 40, 7);
    // as in real life: groups of four, the ten winners and five play-offs for the fifteen places
    let e = (editions(&w).into_iter())
        .find(|e| rules_of(&w, *e).is_some_and(|c| c.key == "championship"))
        .unwrap();
    assert_eq!(nations_groups(&w, e, Stage::Q1).len(), 10);
    assert_eq!(nations_groups(&w, e, Stage::League).len(), 4);
    let of = |stage: Stage| {
        fixtures(&w, e)
            .iter()
            .filter(|f| f.round == stage.round())
            .count()
    };
    assert_eq!(
        [
            Stage::Playoff,
            Stage::League,
            Stage::Quarter,
            Stage::Semi,
            Stage::Final
        ]
        .map(of),
        [10, 24, 4, 2, 1]
    );
}

/// Those who win a group go up, the last ones go down, and the next edition follows.
#[test]
fn divisions_exchange_their_nations() {
    let w = eight_years(40);
    let all: Vec<EditionId> = (editions(&w).into_iter())
        .filter(|e| rules_of(&w, *e).is_some_and(|c| c.key == "divisions"))
        .collect();
    let level = |e: EditionId| -> BTreeMap<TeamId, u16> {
        (w.entries_of(e).iter())
            .map(|r| &w.entries[r.index()])
            .map(|r| (r.team, r.seed))
            .collect()
    };
    for two in all.windows(2) {
        let (before, after) = (level(two[0]), level(two[1]));
        let sizes = |d| after.values().filter(|l| **l == d).count();
        assert_eq!([1, 2, 3].map(sizes), [16, 16, 8]);
        let (mut up, mut down) = (0, 0);
        for o in w.outcomes_of(two[0]).iter().map(|o| &w.outcomes[o.index()]) {
            let moved = i32::from(after[&o.team]) - i32::from(before[&o.team]);
            let told = match o.reason {
                Reason::Promoted { .. } => -1,
                Reason::Relegated { .. } => 1,
                _ => 0,
            };
            assert_eq!(moved, told);
            up += usize::from(told == -1);
            down += usize::from(told == 1);
        }
        assert_eq!((up, down), (6, 6)); // four between the first two, two between the others
        for groups in &nations_divisions(&w, two[0])[..2] {
            assert_eq!(groups.len(), 4);
        }
    }
}

#[test]
fn hosts_change_from_a_tournament_to_the_next() {
    let w = eight_years(22);
    let hosts: Vec<TeamId> = (editions(&w).into_iter())
        .filter(|e| rules_of(&w, *e).is_some_and(|c| c.format == NationsFormat::Qualified))
        .filter_map(|e| nations_host(&w, e))
        .collect();
    let unique: BTreeSet<&TeamId> = hosts.iter().collect();
    assert_eq!((hosts.len(), unique.len()), (4, 4));
}

/// Points only change hands, and a win against a stronger nation is worth more.
#[test]
fn the_ranking_follows_the_results() {
    let mut w = eight_years(8);
    let start = d(2026, 7, 1);
    let first = world_ranking(&w, start);
    let strength = |n: &NationId| w.nations[n.index()].strength;
    assert!(
        first
            .windows(2)
            .all(|t| strength(&t[0].0) <= strength(&t[1].0))
    );
    assert_eq!((first[0].1, first[1].1), (1_840, 1_829));
    let end = world_ranking(&w, w.meta.today);
    let sum = |r: &[(NationId, i32)]| r.iter().map(|n| n.1).sum::<i32>();
    assert!((sum(&first) - sum(&end)).abs() <= 8, "arrondis");
    assert_ne!(first, end);
    // the first match of all
    let e = editions(&w)[1];
    let f = *w
        .fixtures_of(e)
        .iter()
        .min_by_key(|f| (w.fixtures[f.index()].date, **f))
        .unwrap();
    let after = w.fixtures[f.index()].date.add_days(1);
    let mut gains = |home: u8, away: u8| {
        for other in w.fixtures_of(e).to_vec() {
            let kept = other == f;
            w.fixtures[other.index()].score = kept.then_some(ofm_world::Score {
                home,
                away,
                extra: None,
                penalties: None,
            });
        }
        let nation = w.nation_of_team(w.fixtures[f.index()].home);
        let of = |on| {
            world_ranking(&w, on)
                .iter()
                .find(|n| n.0 == nation)
                .unwrap()
                .1
        };
        of(after) - of(start)
    };
    let (win, draw, defeat) = (gains(1, 0), gains(2, 2), gains(0, 3));
    assert!(win > draw && draw > defeat && win - defeat == 14 || win - defeat == 13);
}

#[test]
fn a_world_too_small_holds_nothing_between_nations() {
    let mut sim = new_game(&params(7), rules(), 11)
        .unwrap()
        .with_drawn_scores();
    sim.advance_until(d(2027, 7, 20));
    let w = sim.world();
    assert!(w.international_seasons().is_empty() && w.call_ups.is_empty());
    assert!(world_ranking(w, w.meta.today).is_empty());
    let of_nations = |f: &Fixture| competition(w, f.edition).kind.is_international();
    assert!(!w.fixtures.iter().any(of_nations));
    let kinds = |k| w.competitions.iter().filter(|c| c.kind == k).count();
    assert_eq!(kinds(CompetitionKind::Friendly), 0);
}

/// Eight nations on the second day of their first window: the players are gone. Shared: it takes a while.
fn first_window() -> Simulation {
    static WORLD: std::sync::LazyLock<World> = std::sync::LazyLock::new(|| {
        let mut sim = new_game(&params(8), rules(), 11).unwrap();
        sim.advance_until(d(2026, 9, 22));
        sim.into_world()
    });
    Simulation::new(WORLD.clone())
}

#[test]
fn a_nation_calls_up_twenty_six_fit_players_for_the_window() {
    let sim = first_window();
    let w = sim.world();
    let (first, today) = (d(2026, 9, 21), w.meta.today);
    assert_eq!(w.call_ups.len(), 8 * 26);
    for n in (0..8).map(NationId) {
        let team = w.national_team(n).unwrap();
        let squad: Vec<_> = w.squad_at(team, today).collect();
        assert_eq!(squad.len(), 26);
        let keepers = squad.iter().map(|p| &w.persons[p.index()]);
        let keepers = keepers.filter(|p| p.best_position() == ofm_rules::Position::Goalkeeper);
        assert_eq!(keepers.count(), 3);
        for &p in &squad {
            let c = w.call_up_of(p).unwrap();
            assert_eq!((w.persons[p.index()].nation, c.from), (n, first));
            assert!(!has_retired(w, p, first));
            // until his last match of the window
            let last = (w.fixtures_of_team(team).iter())
                .map(|f| w.fixtures[f.index()].date)
                .filter(|on| *on <= d(2026, 10, 6))
                .max();
            assert_eq!((Some(c.until), on_duty(w, p, today)), (last, last));
        }
        // the best of the country are there, unless they are hurt
        let level = |p: &ofm_world::PersonId| w.persons[p.index()].ability(&w.rules);
        let called = squad.iter().map(level).sum::<i32>() / 26;
        let mut all: Vec<i32> = (w.persons.iter())
            .filter(|p| p.is_player() && p.nation == n)
            .map(|p| p.ability(&w.rules))
            .collect();
        all.sort_unstable_by_key(|a| std::cmp::Reverse(*a));
        let best = all[..26].iter().sum::<i32>() / 26;
        assert!(called > best - 12, "{called} pour {best}");
    }
}

/// Every sheet of the window: a player with his nation is on none of his club, and the other way round.
#[test]
fn nobody_plays_for_his_club_and_his_nation_at_once() {
    let mut sim = first_window();
    let away: Vec<_> = sim.world().call_ups.iter().map(|c| c.person).collect();
    let caps = |w: &World| away.iter().map(|p| u32::from(w.caps_of(*p).0)).sum::<u32>();
    let before = caps(sim.world());
    let mut seen = 0;
    while sim.world().meta.today < d(2026, 10, 12) {
        sim.advance_day();
        let w = sim.world();
        for s in &w.sheets {
            let f = &w.fixtures[s.fixture.index()];
            if f.date != w.meta.today.add_days(-1) {
                continue;
            }
            for (team, t) in [f.home, f.away].into_iter().zip(&s.teams) {
                let of_nation = w.teams[team.index()].nation().is_some();
                seen += usize::from(of_nation);
                // the hurt and the suspended leave the list shorter by the end
                assert!(!of_nation || (20..=23).contains(&t.count), "{}", t.count);
                for p in t.players() {
                    let with = w.away_with(*p, f.date);
                    assert_eq!(with, of_nation.then_some(team));
                }
            }
        }
    }
    assert_eq!(seen, 8 * 4); // four matches each
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    let played = caps(w) - before;
    assert!((8 * 4 * 11..=8 * 4 * 16).contains(&played), "{played}");
    // the moods and the money of the clubs are not concerned
    let team = w.national_team(NationId(0)).unwrap();
    let players: Vec<_> = w.call_ups.iter().filter(|c| c.team == team).collect();
    assert!(
        players
            .iter()
            .all(|c| on_duty(w, c.person, w.meta.today).is_none())
    );
}

#[test]
fn a_human_is_told_who_is_with_his_nation() {
    let sim = first_window();
    let mut w = sim.into_world();
    let today = w.meta.today;
    let away = w.call_ups[0].person;
    let club = w.club_on(away, today).expect("an international has a club");
    let team = w.senior_team(club);
    // a match of the club that very day, as in a nation that does not stop
    let f = crate::next_fixture(&w, team).unwrap();
    w.move_fixture(f, today);
    let (coach, _) = w.head_coach(club, today).unwrap();
    let mut manager = ofm_world::Manager::new(coach);
    let mut plan = ofm_world::Plan::default();
    plan.players[0] = Some(away);
    manager.plan = Some(plan);
    w.managers.push(manager);
    let line_up = crate::line_up(&w, club).unwrap();
    assert!(line_up.missing.contains(&(away, crate::Missing::Called)));
    assert!(!line_up.sheet.players().contains(&away));
}

/// A suspension of the matches between nations is served in them, at home if need be; never in a friendly
/// nor in a match of his club.
#[test]
fn a_suspension_with_his_nation_is_served_with_it() {
    let sim = first_window();
    let mut w = sim.into_world();
    let on = |f: ofm_world::FixtureId| w.fixtures[f.index()].date;
    let team = w.national_team(NationId(0)).unwrap();
    let next = crate::next_fixture(&w, team).unwrap();
    let kind = competition(&w, w.fixtures[next.index()].edition).kind;
    assert_eq!(kind, CompetitionKind::International);
    let person = w.squad_at(team, on(next)).next().unwrap();
    let at_home = (0..w.persons.len())
        .map(ofm_world::PersonId::from_index)
        .filter(|p| w.persons[p.index()].is_player())
        .filter(|p| w.persons[p.index()].nation == NationId(0) && w.call_up_of(*p).is_none())
        .min_by_key(|p| w.persons[p.index()].ability(&w.rules))
        .unwrap();
    for person in [person, at_home] {
        w.add_ban(ofm_world::Ban {
            person,
            fixture: next,
            matches: 1,
            reason: ofm_world::BanReason::Red,
        });
    }
    let owner = w.owner_contract(person, w.meta.today).unwrap();
    let club = w.senior_team(w.club_of(owner));
    let his = crate::next_fixture(&w, club).unwrap();
    assert!(
        !crate::selection::pick(&w, club, his, 9)
            .suspended
            .contains(&person)
    );
    let mut sim = Simulation::new(w);
    while sim.world().fixtures[next.index()].score.is_none() {
        assert_eq!(sim.world().bans_of(person).len(), 1);
        sim.advance_day();
    }
    let w = sim.world();
    let sheet = w.sheet_of(next).unwrap();
    assert!(sheet.teams.iter().all(|t| !t.players().contains(&person)));
    let left = |p| w.bans_of(p).iter().filter(|b| b.fixture == next).count();
    assert_eq!((left(person), left(at_home)), (0, 0));
}

#[test]
fn internationals_stop_one_after_the_other_from_thirty_one() {
    let sim = first_window();
    let w = sim.world();
    let players = || (0..w.persons.len()).map(ofm_world::PersonId::from_index);
    let share = |age: i32, on: Date| {
        let of_age = players().filter(|p| w.persons[p.index()].birth.age_on(on) == age);
        let all: Vec<bool> = of_age.map(|p| has_retired(w, p, on)).collect();
        all.iter().filter(|r| **r).count() * 100 / all.len()
    };
    let on = d(2026, 9, 1);
    assert_eq!(share(29, on), 0);
    let shares = [32, 34, 36].map(|age| share(age, on));
    assert!(
        shares.is_sorted() && shares[0] > 3 && shares[2] > 45 && shares[2] < 90,
        "{shares:?}"
    );
    // for good
    let later = d(2030, 9, 1);
    assert!(players().all(|p| !has_retired(w, p, on) || has_retired(w, p, later)));
}

/// The internationals of a new world have the caps of their age.
#[test]
fn a_new_world_has_a_past() {
    let sim = new_game(&params(8), rules(), 11).unwrap();
    let w = sim.world();
    let age = |p: ofm_world::PersonId| w.persons[p.index()].birth.age_on(w.meta.today);
    let mut capped = [0; 8];
    for p in (0..w.persons.len()).map(ofm_world::PersonId::from_index) {
        let (caps, goals) = w.caps_of(p);
        if caps > 0 {
            capped[w.persons[p.index()].nation.index()] += 1;
            assert!(goals <= caps && age(p) > 21);
            assert!(
                i32::from(caps) <= 9 * (age(p) - 21),
                "{caps} à {} ans",
                age(p)
            );
        }
    }
    assert!(capped.iter().all(|n| (25..=40).contains(n)), "{capped:?}");
}

/// Before any match, the nations rank by the level of their players.
#[test]
fn the_first_ranking_puts_the_best_players_first() {
    let sim = new_game(&params(22), rules(), 11).unwrap();
    let w = sim.world();
    let level = |n: NationId| {
        let of = w.persons.iter().filter(|p| p.is_player() && p.nation == n);
        let mut all: Vec<i32> = of.map(|p| p.ability(&w.rules)).collect();
        all.sort_unstable_by_key(|a| std::cmp::Reverse(*a));
        all[..26].iter().sum::<i32>() / 26
    };
    let levels: Vec<i32> = (world_ranking(w, w.meta.today).iter())
        .map(|(n, _)| level(*n))
        .collect();
    let mean = |of: &[i32]| of.iter().sum::<i32>() / of.len() as i32;
    assert!(mean(&levels[..7]) > mean(&levels[15..]) + 5, "{levels:?}");
}
