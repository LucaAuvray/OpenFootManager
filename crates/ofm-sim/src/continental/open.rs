//! Opening of a continental season: who qualifies, the plan of each competition, its editions.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ofm_core::{Rng, Stream};
use ofm_rules::{
    AccessRank, Allocated, Berth, CompetitionPlan, Confederation, Filled, Path, Stage, Via,
    Winners, access_rank, allocate, continental_season, plan_all, supercup_day,
};
use ofm_world::{
    CompetitionId, CompetitionKind, ContinentalEdition, Edition, EditionId, Entry, NationId,
    Qualification, Season, SeasonId, StadiumId, TeamId, World,
};

use super::coefficient::close;
use super::{club_coefficient, confederation, nation_ranking, nation_season_value, winner};
use crate::knockout::{add_match, competition};
use crate::{Due, Simulation};

/// The final is played in one of this many biggest stadiums.
const FINAL_VENUES: usize = 10;

/// Closes the continental season before, opens the one starting in `year` and schedules the next
/// opening.
pub(crate) fn open(sim: &mut Simulation, year: i32) {
    if let Some(&last) = sim.world.continental_seasons().last()
        && !sim.world.seasons[last.index()].closed
    {
        close(&mut sim.world, last);
    }
    let conf = confederation(&sim.world).clone();
    let holders = titleholders(&sim.world);
    let (berths, vacated) = qualified(&sim.world, &conf, year, &holders);
    let plans = plan_all(&conf, &filled(&conf, &berths, vacated));

    let (start, end) = continental_season(year);
    let season = sim.world.add_season(Season {
        nation: None,
        start,
        end,
        closed: false,
        international: false,
        synthetic: false,
    });
    for id in sim.world.continental_competitions().to_vec() {
        let c = &sim.world.competitions[id.index()];
        if c.kind == CompetitionKind::Continental {
            let k = usize::from(c.tier) - 1;
            if plans[k].held {
                let entrants = (berths.iter())
                    .filter(|(a, _)| usize::from(a.berth.competition) == k)
                    .copied()
                    .collect();
                open_competition(&mut sim.world, id, season, entrants, &plans[k], year);
            }
        } else if plans[0].held {
            open_supercup(sim, id, season, &holders);
        }
    }
    // The first rounds are drawn at once: their clubs are known.
    for (_, edition, stage) in super::draws(&sim.world) {
        super::draw(sim, edition, stage);
    }
    let next = conf.open.resolve(year + 1);
    sim.agenda.push(next, Due::ContinentalOpen(year + 1));
}

/// The winner of each competition last season, with the competition's index in the rules.
fn titleholders(w: &World) -> Vec<(u8, TeamId)> {
    let last = w.continental_seasons().last();
    (last.map_or(&[][..], |&s| w.editions_of_season(s)).iter())
        .filter(|&&e| competition(w, e).kind == CompetitionKind::Continental)
        .filter_map(|&e| Some((competition(w, e).tier - 1, winner(w, e)?)))
        .collect()
}

/// Every club with a national or titleholder berth and the access rank of its nation, and the
/// competitions whose titleholder berth is freed.
fn qualified(
    w: &World,
    conf: &Confederation,
    year: i32,
    holders: &[(u8, TeamId)],
) -> (Vec<(Allocated, u8)>, Vec<u8>) {
    let ranking = nation_ranking(w, year - i32::from(conf.access_delay));
    // The nations with the best last season get one more place each.
    let spots: u8 = conf.access.iter().filter_map(|l| l.performance).sum();
    let mut best = ranking.clone();
    best.sort_by_key(|&n| Reverse(nation_season_value(w, n, year - 1)));
    best.truncate(usize::from(spots));

    let pass = |freed: &[u8]| {
        let (mut berths, mut vacated) = (Vec::new(), Vec::new());
        for (rank, &nation) in (1..).zip(&ranking) {
            let own: Vec<(u8, u32)> = (holders.iter())
                .filter(|(_, t)| w.nation_of_team(*t) == nation)
                .map(|&(k, t)| (k, t.0))
                .collect();
            let access: AccessRank = access_rank(conf, rank, best.contains(&nation), freed);
            let (table, winners) = last_finished(w, nation, year);
            let (allocated, mut unused) = allocate(conf, access, &table, winners, &own);
            berths.extend(allocated.into_iter().map(|a| (a, rank)));
            vacated.append(&mut unused);
        }
        vacated.sort_unstable();
        (berths, vacated)
    };
    let (berths, vacated) = pass(&[]);
    if vacated.is_empty() {
        return (berths, vacated);
    }
    // A freed berth may move the cup winners of other nations up: read the list again. The
    // holders keep the league places that freed it.
    let (berths, again) = pass(&vacated);
    debug_assert_eq!(again, vacated);
    (berths, vacated)
}

fn edition_of(w: &World, season: SeasonId, kind: CompetitionKind, tier: u8) -> Option<EditionId> {
    (w.editions_of_season(season).iter().copied())
        .find(|&e| (competition(w, e).kind, competition(w, e).tier) == (kind, tier))
}

/// Editions of the top division and the cup of a national season.
fn league_and_cup(w: &World, season: SeasonId) -> Option<(EditionId, EditionId)> {
    Some((
        edition_of(w, season, CompetitionKind::League, 1)?,
        edition_of(w, season, CompetitionKind::Cup, 0)?,
    ))
}

/// The season that gives a nation its places in the continental season starting in `year`: its
/// last one whose top division and cup were over at the opening.
pub fn qualifying_season(w: &World, nation: NationId, year: i32) -> Option<SeasonId> {
    let opening = confederation(w).open.resolve(year);
    (w.seasons_of(nation).iter().rev().copied()).find(|&s| {
        league_and_cup(w, s).is_some_and(|(league, cup)| {
            let matches = w.fixtures_of(league).iter().chain(w.fixtures_of(cup));
            let ranked = w.outcomes_of(league).len();
            ranked > 0
                && ranked == w.entries_of(league).len()
                && winner(w, cup).is_some()
                && matches
                    .map(|f| w.fixtures[f.index()].date)
                    .all(|day| day < opening)
        })
    })
}

/// Top division by final position and winners of the cups of the season a nation qualifies by.
fn last_finished(w: &World, nation: NationId, year: i32) -> (Vec<u32>, Winners) {
    let Some(season) = qualifying_season(w, nation, year) else {
        return Default::default();
    };
    let (league, cup) = league_and_cup(w, season).expect("checked by `qualifying_season`");
    let profile = usize::from(w.nations[nation.index()].profile);
    let second = w.rules.profiles[profile].league_cup.as_ref();
    let league_cup = (second.filter(|cup| cup.continental_place))
        .and_then(|_| edition_of(w, season, CompetitionKind::Cup, 1));
    let mut table: Vec<(u16, u32)> = (w.outcomes_of(league).iter())
        .map(|o| &w.outcomes[o.index()])
        .map(|o| (o.position, o.team.0))
        .collect();
    table.sort_unstable();
    let table = table.into_iter().map(|(_, team)| team).collect();
    let won = |cup: EditionId| winner(w, cup).map(|team| team.0);
    let winners = Winners {
        cup: won(cup),
        league_cup: league_cup.and_then(won),
    };
    (table, winners)
}

fn filled(conf: &Confederation, berths: &[(Allocated, u8)], vacated: Vec<u8>) -> Filled {
    let mut filled = Filled {
        berths: BTreeMap::new(),
        movable: vec![0; conf.competitions.len()],
        vacated,
    };
    for (a, _) in berths {
        *filled.berths.entry(a.berth).or_insert(0) += 1;
        if movable(a) {
            filled.movable[usize::from(a.berth.competition)] += 1;
        }
    }
    filled
}

/// A national place in the league phase: its club starts in the play-off round when a small
/// world leaves no room.
fn movable(a: &Allocated) -> bool {
    a.berth.stage == Stage::League && !matches!(a.via, Via::Titleholder { .. })
}

fn open_competition(
    w: &mut World,
    id: CompetitionId,
    season: SeasonId,
    mut entrants: Vec<(Allocated, u8)>,
    plan: &CompetitionPlan,
    year: i32,
) {
    // Worst coefficients first: they are the ones that move down.
    entrants.sort_by_key(|(a, rank)| {
        let team = TeamId(a.team);
        (
            club_coefficient(w, team, year - 1),
            Reverse(*rank),
            Reverse(team),
        )
    });
    let last = (entrants.iter_mut()).filter(|(a, _)| movable(a));
    for (a, _) in last.take(plan.moved_down as usize) {
        a.berth = Berth {
            stage: Stage::Playoff,
            path: Some(Path::Main),
            ..a.berth
        };
    }
    let edition = w.add_edition(Edition {
        competition: id,
        season,
    });
    for (a, rank) in entrants.into_iter().rev() {
        let entry = w.add_entry(Entry {
            team: TeamId(a.team),
            edition,
            round: a.berth.stage.round(),
            seed: u16::from(rank),
            cards: 0,
        });
        w.add_qualification(Qualification {
            entry,
            path: a.berth.path,
            via: a.via,
            nation_rank: rank,
        });
    }
    let final_venue = draw_venue(w, edition);
    w.add_continental_edition(ContinentalEdition {
        edition,
        final_venue,
        size: u16::try_from(plan.size).expect("at most a league phase"),
        stages: plan.stages.clone(),
    });
}

/// The holders of the first two competitions meet; no match when one of them is missing or won
/// both.
fn open_supercup(
    sim: &mut Simulation,
    id: CompetitionId,
    season: SeasonId,
    holders: &[(u8, TeamId)],
) {
    let holder = |k: u8| holders.iter().find(|h| h.0 == k).map(|h| h.1);
    let (Some(first), Some(second)) = (holder(0), holder(1)) else {
        return;
    };
    if first == second {
        return;
    }
    let w = &mut sim.world;
    let edition = w.add_edition(Edition {
        competition: id,
        season,
    });
    for (seed, team) in (1..).zip([first, second]) {
        w.add_entry(Entry {
            team,
            edition,
            round: 1,
            seed,
            cards: 0,
        });
    }
    let final_venue = draw_venue(w, edition);
    w.add_continental_edition(ContinentalEdition {
        edition,
        final_venue,
        size: 0,
        stages: Vec::new(),
    });
    let year = w.seasons[season.index()].start.ymd().0;
    let day = supercup_day(confederation(w), year);
    add_match(sim, edition, (1, 1), day, (first, second), final_venue);
}

/// One of the biggest stadiums, never in the nation of the competition's previous final.
fn draw_venue(w: &World, edition: EditionId) -> StadiumId {
    let nation = |s: StadiumId| w.cities[w.stadiums[s.index()].city.index()].nation;
    let competition = w.editions[edition.index()].competition;
    let last = (w.editions_of_competition(competition).iter().rev())
        .find_map(|&e| w.continental_edition(e))
        .map(|c| nation(c.final_venue));
    let mut stadiums: Vec<StadiumId> = (0..w.stadiums.len())
        .map(StadiumId::from_index)
        .filter(|&s| Some(nation(s)) != last)
        .collect();
    stadiums.sort_by_key(|&s| (Reverse(w.stadiums[s.index()].capacity), s));
    stadiums.truncate(FINAL_VENUES);
    let key = (1 << 32) | u64::from(edition.0);
    let mut rng = Rng::substream(w.meta.seed, Stream::Draw, key);
    *rng.pick(&stadiums)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ofm_core::Date;
    use ofm_rules::{Stage, Via};
    use ofm_world::generate::PERSONS_PER_CLUB;
    use ofm_world::{
        CompetitionKind, EditionId, GenParams, NationId, SeasonId, TeamId, World, WorldSize,
    };

    use super::qualifying_season;
    use crate::knockout::competition;
    use crate::test_support::{demo, rules};
    use crate::{NewGameError, Simulation, new_game};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    fn standard() -> Simulation {
        new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap()
    }

    fn last_season(w: &World) -> SeasonId {
        *w.continental_seasons().last().unwrap()
    }

    /// Editions of the three competitions of a season, without the supercup.
    fn competitions(w: &World, season: SeasonId) -> Vec<EditionId> {
        (w.editions_of_season(season).iter().copied())
            .filter(|&e| competition(w, e).kind == CompetitionKind::Continental)
            .collect()
    }

    #[test]
    fn standard_world_opens_reduced_competitions() {
        let sim = standard();
        let w = sim.world();
        let season = last_season(w);
        let s = &w.seasons[season.index()];
        assert_eq!((s.start, s.end), (d(2026, 7, 1), d(2027, 6, 30)));
        assert!(!s.closed && !s.synthetic);
        let editions = competitions(w, season);
        let plans: Vec<_> = (editions.iter())
            .map(|&e| {
                (
                    competition(w, e).tier,
                    w.continental_edition(e).unwrap().size,
                )
            })
            .collect();
        // Eight nations fill neither the first two league phases nor the third competition.
        let [(1, first), (2, second)] = plans[..] else {
            panic!("{plans:?}");
        };
        assert!((24..36).contains(&first) && first % 4 == 0, "{first}");
        assert!((12..36).contains(&second) && second % 4 == 0, "{second}");
        let mut seen = BTreeSet::new();
        for &e in &editions {
            for &entry in w.entries_of(e) {
                let row = &w.entries[entry.index()];
                let q = w.qualification_of(entry).unwrap();
                let nation = &w.nation_of_team(row.team);
                assert!(seen.insert(row.team), "un club dans deux compétitions");
                assert!((1..=8).contains(&q.nation_rank) && nation.index() < 8);
                assert_eq!(q.path.is_none(), row.round == Stage::League.round());
            }
        }
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn supercup_opposes_the_last_two_winners_on_neutral_ground() {
        let sim = standard();
        let w = sim.world();
        let [before, now] = w.continental_seasons() else {
            panic!("deux saisons continentales");
        };
        let holders: Vec<TeamId> = (competitions(w, *before).into_iter().take(2))
            .map(|e| w.teams_in_edition(e).next().unwrap())
            .collect();
        let supercup = *(w.editions_of_season(*now).iter())
            .find(|&&e| competition(w, e).kind == CompetitionKind::ContinentalSupercup)
            .unwrap();
        let [f] = w.fixtures_of(supercup) else {
            panic!("un seul match");
        };
        let f = &w.fixtures[f.index()];
        assert_eq!([f.home, f.away], holders[..]);
        assert_eq!(f.date, d(2026, 8, 12));
        assert_eq!(
            f.venue,
            w.continental_edition(supercup).unwrap().final_venue
        );
    }

    #[test]
    fn best_nations_get_their_places_and_the_titleholders_theirs() {
        let sim = standard();
        let w = sim.world();
        let season = last_season(w);
        let first = competitions(w, season)[0];
        let vias = |rank: u8| -> Vec<Via> {
            let mut v: Vec<Via> = (w.entries_of(first).iter())
                .map(|&e| w.qualification_of(e).unwrap())
                .filter(|q| q.nation_rank == rank)
                .map(|q| q.via)
                .collect();
            v.sort();
            v
        };
        for rank in 1..=4 {
            for position in 1..=4 {
                // The champion to the fourth, unless one of them is worth a better berth.
                assert!(
                    vias(rank).contains(&Via::League { position }),
                    "{rank} {position}"
                );
            }
        }
        let spots = (1..=8)
            .flat_map(vias)
            .filter(|v| matches!(v, Via::Performance { .. }))
            .count();
        assert_eq!(spots, 2);
    }

    #[test]
    fn calendar_year_nation_qualifies_from_its_last_finished_season() {
        let sim = standard();
        let w = sim.world();
        let season = last_season(w);
        let mut checked = 0;
        for n in (0..w.nations.len()).map(NationId::from_index) {
            let [previous, current, ..] = w.seasons_of(n) else {
                panic!("deux saisons au moins");
            };
            if w.seasons[current.index()].start.ymd().1 != 1 {
                continue; // not on the calendar year
            }
            let league = w.editions_of_season(*previous)[0];
            let champion = (w.outcomes_of(league).iter())
                .map(|o| &w.outcomes[o.index()])
                .find(|o| o.position == 1)
                .unwrap()
                .team;
            let entered = competitions(w, season)[0];
            assert!(w.teams_in_edition(entered).any(|t| t == champion));
            checked += 1;
        }
        assert!(checked > 0);
    }

    #[test]
    fn the_qualifying_season_stays_the_same_once_the_next_one_is_over() {
        let mut sim = standard();
        let qualifying = |w: &World| -> Vec<SeasonId> {
            let nations = (0..w.nations.len()).map(NationId::from_index);
            nations
                .map(|n| qualifying_season(w, n, 2026).unwrap())
                .collect()
        };
        let at_opening = qualifying(sim.world());
        assert!(
            at_opening
                .iter()
                .all(|s| sim.world().seasons[s.index()].synthetic)
        );
        sim.advance_until(d(2027, 1, 10)); // the calendar years are over
        let w = sim.world();
        assert_eq!(qualifying(w), at_opening);
        let next = |n| qualifying_season(w, NationId(n), 2027).unwrap();
        assert!((0..8).any(|n| next(n) != at_opening[n as usize]));
    }

    #[test]
    fn more_nations_than_ranks_is_refused() {
        let params = GenParams {
            nations: 56,
            clubs: 56,
            persons: 56 * PERSONS_PER_CLUB,
            ..GenParams::preset(WorldSize::Demo)
        };
        let e = new_game(&params, rules(), 1).err().unwrap();
        assert!(matches!(e, NewGameError::Rules(_)));
        assert!(e.to_string().contains("au plus 55 nations"), "{e}");
    }

    #[test]
    fn opening_before_the_last_final_is_refused() {
        let mut rules = rules();
        rules.continental.as_mut().unwrap().open.month = 5;
        let e = new_game(&GenParams::preset(WorldSize::Demo), rules, 1)
            .err()
            .unwrap();
        assert!(e.to_string().contains("ouverture"), "{e}");
    }

    #[test]
    fn no_continental_rules_means_no_continental_play() {
        let mut rules = rules();
        rules.continental = None;
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules, 42).unwrap();
        sim.advance_seasons(1);
        assert!(sim.world().continental_seasons().is_empty());
    }

    #[test]
    fn a_lone_nation_has_no_continental_competition() {
        let sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 42).unwrap();
        let mut sim = sim;
        sim.advance_until(d(2026, 7, 2));
        let w = sim.world();
        assert_eq!(w.continental_seasons().len(), 2); // the invented one, and an empty one
        assert!(w.editions_of_season(last_season(w)).is_empty());
    }

    #[test]
    fn rebuilt_agenda_includes_continental_dues() {
        let mut sim = standard();
        for day in [d(2026, 7, 2), d(2026, 7, 20)] {
            sim.advance_until(day);
            assert_eq!(Simulation::new(sim.world().clone()).agenda, sim.agenda);
        }
        // Before the opening too.
        let sim = Simulation::new(demo());
        let next = sim.agenda.next_day().unwrap();
        assert_eq!(next, sim.world().meta.today);
    }
}
