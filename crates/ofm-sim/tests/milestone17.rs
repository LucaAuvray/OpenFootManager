//! Exit criterion of milestone 17: a nation whose lower divisions have dates of their own, with a cup of the leagues its
//! clubs enter by their continental season, a national cup full from a round on and a ground of its own.

use std::collections::BTreeMap;
use std::path::Path;

use ofm_core::{Date, Weekday};
use ofm_rules::{CupFill, FullRound, RuleSet, Via, cup_fill};
use ofm_sim::{FEASIBILITY_SEASONS, Simulation, check_feasibility, new_game_with};
use ofm_world::content::{Content, DivisionContent, NationContent, StadiumContent};
use ofm_world::generate::PERSONS_PER_CLUB;
use ofm_world::{
    Competition, CompetitionKind, EditionId, Fixture, GenParams, NationId, Reason, SeasonId,
    TeamId, World, WorldSize, from_bytes, to_bytes,
};

const SIZES: [u32; 5] = [20, 24, 24, 24, 24];
const HOME: NationId = NationId(0);

/// The dates of August and those of the spring move together: they keep their distance, whatever the year.
const CALENDAR: &str = include_str!("two-speeds/calendar.toml");

const PROFILE: &str = include_str!("two-speeds/profile.toml");

fn rules_with(profile: &str) -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let layer = vec![
        ("calendars/two-speeds.toml".to_owned(), CALENDAR.to_owned()),
        ("nations/five-tiers.toml".to_owned(), profile.to_owned()),
    ];
    RuleSet::load_layers(&data, &[layer]).unwrap()
}

/// The places of its profile and of its calendar.
fn places(rules: &RuleSet) -> (usize, usize) {
    let profile = rules.profiles.iter().position(|p| p.name == "five-tiers");
    let calendar = rules.calendars.iter().position(|c| c.name == "two-speeds");
    (profile.unwrap(), calendar.unwrap())
}

fn game(seed: u64) -> Simulation {
    let rules = rules_with(PROFILE);
    let (profile, calendar) = places(&rules);
    let division = |(i, clubs): (usize, u32)| DivisionContent {
        name: format!("Division {}", i + 1),
        clubs,
        given: Vec::new(),
        fixtures: Vec::new(),
    };
    let nation = NationContent {
        code: *b"ORV",
        name: "Orvanie".into(),
        profile: profile as u16,
        calendar: calendar as u16,
        strength: Some(1),
        first_names: Vec::new(),
        last_names: Vec::new(),
        cup: None,
        supercup: None,
        league_cup: Some("Coupe des Ligues".into()),
        stadium: Some(StadiumContent {
            name: "Stade du Phare".into(),
            city: "Port-Orvan".into(),
            capacity: 20_000,
        }),
        supercup_stadium: None,
        league_cup_stadium: None,
        transfers_from: None,
        performance_place: true,
        divisions: SIZES.into_iter().enumerate().map(division).collect(),
    };
    let content = Content {
        nations: vec![nation],
        own_profiles: 1,
        own_calendars: 1,
        ..Content::default()
    };
    // enough nations for the three continental competitions
    let clubs = 39 * 24 + SIZES.iter().sum::<u32>();
    let params = GenParams {
        nations: 40,
        clubs,
        persons: clubs * PERSONS_PER_CLUB,
        ..GenParams::preset(WorldSize::Full)
    };
    new_game_with(&params, rules, &content, seed).unwrap()
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_ymd(y, m, day).unwrap()
}

fn competition(w: &World, e: EditionId) -> &Competition {
    &w.competitions[w.editions[e.index()].competition.index()]
}

fn editions(w: &World, season: SeasonId, kind: CompetitionKind, tier: u8) -> EditionId {
    let of = |e: &&EditionId| {
        let c = competition(w, **e);
        (c.kind, c.tier) == (kind, tier)
    };
    *w.editions_of_season(season).iter().find(of).unwrap()
}

fn fixtures(w: &World, e: EditionId) -> impl Iterator<Item = &Fixture> {
    w.fixtures_of(e).iter().map(|f| &w.fixtures[f.index()])
}

fn first_date(f: &Fixture) -> Date {
    f.moved_from.unwrap_or(f.date)
}

/// The clubs of the nation in the continental season starting in `year`.
fn engaged(w: &World, year: i32) -> BTreeMap<TeamId, Via> {
    let season = *(w.continental_seasons().iter())
        .find(|s| w.seasons[s.index()].start.ymd().0 == year)
        .unwrap();
    let competitions = w.editions_of_season(season).iter();
    let ranked = competitions.filter(|e| competition(w, **e).kind == CompetitionKind::Continental);
    let mut engaged = BTreeMap::new();
    for &entry in ranked.flat_map(|e| w.entries_of(*e)) {
        let team = w.entries[entry.index()].team;
        let via = w.qualification_of(entry).unwrap().via;
        if w.nation_of_team(team) == HOME && !matches!(via, Via::Dropped { .. }) {
            engaged.insert(team, via);
        }
    }
    engaged
}

#[test]
fn three_seasons_run_by_their_own_rules() {
    let run = || {
        let mut sim = game(42).with_drawn_scores();
        sim.advance_until(d(2029, 7, 2));
        sim.into_world()
    };
    let (w, again) = std::thread::scope(|s| {
        let other = s.spawn(run);
        (run(), other.join().unwrap())
    });
    assert!(to_bytes(&w) == to_bytes(&again), "même graine, même monde");
    let ground = w.national_stadium(HOME);
    assert_eq!(
        w.names.get(w.stadiums[ground.index()].name),
        "Stade du Phare"
    );
    let mut by_the_cup = 0;
    for year in 2026..2029 {
        let season = w.season_at(HOME, d(year, 9, 1)).unwrap();
        assert!(w.seasons[season.index()].closed);
        let engaged = engaged(&w, year);

        // the divisions play all their rounds between their own dates
        let mut ends = Vec::new();
        for (tier, clubs) in (1..).zip(SIZES) {
            let league = editions(&w, season, CompetitionKind::League, tier);
            assert_eq!(fixtures(&w, league).count() as u32, clubs * (clubs - 1));
            let days = || fixtures(&w, league).map(first_date);
            let (first, last) = (days().min().unwrap(), days().max().unwrap());
            let (from, to) = if tier == 1 {
                (d(year, 8, 17), d(year + 1, 5, 30))
            } else {
                (d(year, 8, 11), d(year + 1, 5, 1))
            };
            assert!(
                from <= first && last <= to,
                "division {tier} : {first} – {last}"
            );
            if tier > 1 {
                // Saturdays, Tuesdays and the two holidays
                let evenings = days().filter(|day| day.weekday() == Weekday::Tue).count();
                assert!(
                    evenings > 100,
                    "division {tier} : {evenings} matchs en semaine"
                );
            }
            ends.push(last);
        }
        // the play-offs of the lower divisions are over when the top one ends
        for tier in 1..=4 {
            let playoff = editions(&w, season, CompetitionKind::Playoff, tier);
            let last = fixtures(&w, playoff).last().unwrap();
            assert!(
                last.date < ends[0],
                "barrage {tier} : {} après {}",
                last.date,
                ends[0]
            );
            assert_eq!(last.venue, ground);
            let clubs = w.teams_in_edition(playoff).count();
            assert_eq!(clubs, [6, 4, 4, 6][usize::from(tier) - 1]);
        }

        // the national cup: 72 clubs, eight of them exempted, then 64
        let cup = editions(&w, season, CompetitionKind::Cup, 0);
        assert_eq!(w.entries_of(cup).len(), 116);
        let rounds = |e: EditionId, r: u8| fixtures(&w, e).filter(move |f| f.round == r);
        let counts: Vec<usize> = (1..=9).map(|r| rounds(cup, r).count()).collect();
        assert_eq!(counts, [32, 20, 32, 16, 8, 4, 2, 1, 0]);
        assert!(
            rounds(cup, 7)
                .chain(rounds(cup, 8))
                .all(|f| f.venue == ground)
        );
        assert!(rounds(cup, 6).all(|f| f.venue == w.home_stadium(f.home)));

        // the cup of the leagues: 32 clubs at the round of the continental ones, whatever their number
        let cup = editions(&w, season, CompetitionKind::Cup, 1);
        assert_eq!(w.entries_of(cup).len(), 92);
        let entry = |t: TeamId| {
            let of = w.entries_of(cup).iter().map(|e| &w.entries[e.index()]);
            of.clone().find(|e| e.team == t).map(|e| e.round)
        };
        let inside: Vec<TeamId> = (engaged.keys().copied())
            .filter(|t| entry(*t).is_some())
            .collect();
        // drawn scores even the nations out: this one goes down the ranking
        let least = if year == 2026 { 7 } else { 1 };
        assert!(inside.len() >= least, "{} clubs engagés", inside.len());
        assert!(inside.iter().all(|t| entry(*t) == Some(4)));
        let top = editions(&w, season, CompetitionKind::League, 1);
        let elite = w
            .teams_in_edition(top)
            .filter(|t| engaged.contains_key(t))
            .count() as u32;
        let others = inside.len() as u32 - elite;
        let full = FullRound {
            round: 4,
            clubs: 32,
        };
        let fill = cup_fill(&[0, 72 - others, 20 - elite, elite + others], full).unwrap();
        let CupFill { byes, preliminary } = fill;
        let first = (72 - others - preliminary / 2 - byes) / 2;
        let counts: Vec<u32> = (1..=8).map(|r| rounds(cup, r).count() as u32).collect();
        assert_eq!(counts[0..2], [preliminary / 2, first]);
        // two legs in the semi-finals
        assert_eq!(counts[3..], [16, 8, 4, 4, 1]);
        for f in rounds(cup, 4) {
            assert!(!(inside.contains(&f.home) && inside.contains(&f.away)));
        }
        for f in rounds(cup, 7).filter(|f| f.leg == 1) {
            let back = rounds(cup, 7).find(|g| (g.home, g.away, g.leg) == (f.away, f.home, 2));
            assert!(back.unwrap().date.days() - f.date.days() >= 14);
        }
        assert!(rounds(cup, 8).all(|f| f.venue == ground));
        assert_eq!(w.outcomes_of(cup).len(), 92);
        let won = (w.outcomes_of(cup).iter())
            .map(|o| &w.outcomes[o.index()])
            .find(|o| matches!(o.reason, Reason::Won { .. }))
            .unwrap()
            .team;

        // its winner plays the next continental season, by it or by a better place
        if let Some(next) = (year < 2028).then(|| self::engaged(&w, year + 1)) {
            let by_it = next.values().filter(|v| **v == Via::LeagueCup).count();
            assert!(next.contains_key(&won) && by_it <= 1);
            assert_eq!(by_it == 1, next[&won] == Via::LeagueCup);
            by_the_cup += by_it;
        }
    }
    assert!(
        by_the_cup > 0,
        "aucune place donnée par la coupe de la ligue"
    );
    // every club rests three days, two when a club of the second division goes on in Europe
    let mut short = 0;
    let mut days: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
    for f in &w.fixtures {
        days.entry(f.home).or_default().push(f.date);
        days.entry(f.away).or_default().push(f.date);
    }
    for (team, days) in &mut days {
        days.sort_unstable();
        for pair in days.windows(2) {
            let rest = pair[1].days() - pair[0].days();
            assert!(rest >= 2, "{team:?} : {pair:?}");
            short += usize::from(rest == 2);
        }
    }
    assert!(short < 20, "{short} fois deux jours de repos");
}

/// The clubs of the cup of the leagues enter at its first draw: a game saved before takes the same ones.
#[test]
fn a_game_saved_before_the_first_draw_goes_on_the_same() {
    let end = d(2026, 9, 20);
    let mut straight = game(7).with_drawn_scores();
    straight.advance_until(end);
    let mut saved = game(7).with_drawn_scores();
    saved.advance_until(d(2026, 7, 10));
    let w = saved.world();
    let season = w.season_at(HOME, d(2026, 7, 10)).unwrap();
    let cup = editions(w, season, CompetitionKind::Cup, 1);
    assert!(w.entries_of(cup).is_empty());
    let mut again = Simulation::new(from_bytes(&to_bytes(w)).unwrap()).with_drawn_scores();
    again.advance_until(end);
    assert_eq!(again.world().entries_of(cup).len(), 92);
    assert!(to_bytes(again.world()) == to_bytes(straight.world()));
}

#[test]
fn what_cannot_be_played_is_refused() {
    let refusal = |profile: &str, sizes: &[u32]| {
        let rules = rules_with(profile);
        let (at, calendar) = places(&rules);
        check_feasibility(&rules, at, calendar, sizes, 2026, FEASIBILITY_SEASONS)
    };
    assert_eq!(refusal(PROFILE, &SIZES), Ok(()));
    // too few clubs to fill the round of 32
    let e = refusal(PROFILE, &[20, 20, 10, 10, 30]).unwrap_err();
    assert!(e.contains("coupe de la ligue"), "{e}");
    // a seat of the top division, whose league is not over when the play-off is played
    let profile = PROFILE.replace("\r\n", "\n"); // as git may have written it
    let (before, after) = profile.split_once("[[boundaries]]\n").unwrap();
    let (_, after) = after.split_once("[[boundaries]]\n").unwrap();
    let upper = format!(
        "{before}[[boundaries]]\ndown = 2\nup = 2\nplayoff = [{{ seats = [{{ side = \"upper\", rank = -3 }}, \
         {{ side = \"lower\", rank = 3 }}], legs = 1 }}]\n[[boundaries]]\n{after}"
    );
    let e = refusal(&upper, &SIZES).unwrap_err();
    assert!(
        e.contains("divisions 1 et 2") && e.contains("avant la fin"),
        "{e}"
    );
}
