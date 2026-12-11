//! Fictional world generator. Integers only, one random stream per nation and per club.

mod naming;
mod people;

pub use people::{PERSONS_PER_CLUB, SENIOR_SHAPE, STAFF_PER_CLUB, U19_SHAPE};

use std::collections::HashSet;

use ofm_core::{Date, Rng, Stream};

use crate::ids::*;
use crate::model::*;
use crate::world::{Meta, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldSize {
    Demo,
    Standard,
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenParams {
    pub nations: u32,
    pub clubs: u32,
    pub persons: u32,
    pub start: Date,
}

impl GenParams {
    pub fn preset(size: WorldSize) -> GenParams {
        let (nations, clubs, persons) = match size {
            WorldSize::Demo => (1, 24, 5_000),
            WorldSize::Standard => (8, 500, 120_000),
            WorldSize::Full => (40, 6_000, 900_000),
        };
        GenParams {
            nations,
            clubs,
            persons,
            start: Date::from_ymd(2026, 7, 1).expect("valid start date"),
        }
    }
}

/// Even split; the first `clubs % nations` nations get one club more.
pub fn clubs_per_nation(clubs: u32, nations: u32) -> Vec<u32> {
    (0..nations)
        .map(|n| clubs / nations + u32::from(n < clubs % nations))
        .collect()
}

/// Tier 1 first; `ceil(clubs / 20)` tiers, the surplus going to the lowest ones.
pub fn league_sizes(clubs: u32) -> Vec<u32> {
    let tiers = clubs.div_ceil(20);
    (0..tiers)
        .map(|t| clubs / tiers + u32::from(t >= tiers - clubs % tiers))
        .collect()
}

const KIND_NATION: u64 = 1;
const KIND_CLUB: u64 = 2;
const KIND_FREE: u64 = 3;

const CLUB_WORDS: &[&str] = &[
    "FC", "SC", "AC", "Club", "Athletic", "Racing", "Olympic", "City", "Rovers", "Union", "Sport",
    "Town",
];

fn stream(seed: u64, kind: u64, index: usize) -> Rng {
    Rng::substream(seed, Stream::WorldGen, (kind << 32) | index as u64)
}

pub fn generate(params: &GenParams, seed: u64) -> World {
    assert!(params.nations > 0, "generate : il faut au moins une nation");
    assert!(
        params.clubs >= params.nations,
        "generate : il faut au moins un club par nation ({} clubs pour {} nations)",
        params.clubs,
        params.nations
    );
    let in_clubs = u64::from(params.clubs) * u64::from(PERSONS_PER_CLUB);
    assert!(
        u64::from(params.persons) >= in_clubs,
        "generate : {} personnes ne suffisent pas pour {} clubs ({in_clubs} au minimum)",
        params.persons,
        params.clubs
    );
    let mut w = World {
        meta: Meta {
            seed,
            today: params.start,
        },
        ..World::default()
    };

    // Nations first, with their cities, leagues and name pools: foreign players need every pool.
    let mut nation_names = HashSet::new();
    let mut codes = HashSet::new();
    let mut plans = Vec::new();
    let mut pools = Vec::new();
    for (n, &club_count) in clubs_per_nation(params.clubs, params.nations)
        .iter()
        .enumerate()
    {
        let mut rng = stream(seed, KIND_NATION, n);
        let nation = NationId::from_index(n);
        let style = (n % usize::from(naming::STYLE_COUNT)) as u8;
        let name = naming::unique(&mut rng, &mut nation_names, |r| naming::make_name(r, style));
        let code = nation_code(&mut rng, &name, &mut codes);
        w.nations.push(Nation {
            name: w.names.intern(&name),
            code,
            name_style: style,
            // provisional until the generator chooses rules per nation
            profile: 0,
            calendar: 0,
        });

        let first_city = w.cities.len();
        let city_count = add_cities(&mut w, &mut rng, nation, style, club_count);

        let tiers = league_sizes(club_count);
        let first_league = w.competitions.len();
        for t in 1..=tiers.len() {
            w.competitions.push(Competition {
                name: w.names.intern(&format!("{name} Division {t}")),
                nation,
                kind: CompetitionKind::League,
                tier: u8::try_from(t).expect("at most 255 tiers per nation"),
            });
        }
        pools.push(people::NamePool::new(&mut rng, style, &mut w.names));
        plans.push((nation, style, first_city, city_count, first_league, tiers));
    }

    let mut club_index = 0;
    for (nation, style, first_city, city_count, first_league, tiers) in plans {
        let mut club_names = HashSet::new();
        let mut local = 0;
        for (t, &size) in tiers.iter().enumerate() {
            for _ in 0..size {
                // Each city gets one club first, the biggest clubs in the biggest cities;
                // the surplus goes to the biggest cities again (derbies).
                let city = if local < city_count {
                    local
                } else {
                    (local - city_count) % city_count
                };
                let mut rng = stream(seed, KIND_CLUB, club_index);
                let new = NewClub {
                    city: CityId::from_index(first_city + city),
                    league: CompetitionId::from_index(first_league + t),
                    tier: t,
                    tiers: tiers.len(),
                    style,
                };
                let club = add_club(&mut w, &mut rng, &new, &mut club_names);
                let ctx = people::ClubContext {
                    club,
                    nation,
                    tier: t,
                    tiers: tiers.len(),
                    start: params.start,
                    pools: &pools,
                };
                people::add_club_people(&mut w, &mut rng, &ctx);
                local += 1;
                club_index += 1;
            }
        }
    }

    let free = (u64::from(params.persons) - in_clubs) as u32;
    people::add_free_people(&mut w, seed, free, params.start, &pools);
    w.rebuild_indexes();
    w
}

/// Three unique uppercase ASCII letters, taken from the name when free.
fn nation_code(rng: &mut Rng, name: &str, taken: &mut HashSet<[u8; 3]>) -> [u8; 3] {
    let letters: Vec<u8> = name
        .bytes()
        .filter(u8::is_ascii_alphabetic)
        .map(|b| b.to_ascii_uppercase())
        .collect();
    let mut code = match letters[..] {
        [a, b, c, ..] => [a, b, c],
        _ => [b'X'; 3],
    };
    while taken.contains(&code) {
        code = [0; 3].map(|_| b'A' + rng.below(26) as u8);
    }
    taken.insert(code);
    code
}

/// About two cities for three clubs, sorted from the biggest. Returns how many were added.
fn add_cities(w: &mut World, rng: &mut Rng, nation: NationId, style: u8, clubs: u32) -> usize {
    let count = (2 * clubs).div_ceil(3) as usize;
    let top = rng.range(300_000, 2_500_000);
    let mut populations: Vec<u32> = (0..count as i32)
        .map(|k| (top / (k + 1) * rng.range(80, 120) / 100).max(2_000) as u32)
        .collect();
    populations.sort_unstable_by(|a, b| b.cmp(a));
    let mut taken = HashSet::new();
    for population in populations {
        let name = naming::unique(rng, &mut taken, |r| naming::make_name(r, style));
        w.cities.push(City {
            name: w.names.intern(&name),
            nation,
            population,
        });
    }
    count
}

struct NewClub {
    city: CityId,
    league: CompetitionId,
    /// 0 for the first tier.
    tier: usize,
    tiers: usize,
    style: u8,
}

/// Adds a club, its stadium, its senior team (in its league) and its under-19 team.
fn add_club(w: &mut World, rng: &mut Rng, new: &NewClub, taken: &mut HashSet<String>) -> ClubId {
    let city_name = w.names.get(w.cities[new.city.index()].name).to_owned();
    let name = naming::unique(rng, taken, |r| {
        let word = r.pick(CLUB_WORDS);
        if r.below(2) == 0 {
            format!("{city_name} {word}")
        } else {
            format!("{word} {city_name}")
        }
    });
    // Reputation falls by tier; the jitter stays under half a step so tier averages never cross,
    // and under 1 000 so the first tier stays within the 10 000 maximum.
    let step = 8_000 / new.tiers as i32;
    let jitter = (step / 3).min(1_000);
    let reputation = (9_000 - new.tier as i32 * step + rng.range(-jitter, jitter)) as u16;

    let stadium = StadiumId::from_index(w.stadiums.len());
    let stadium_name = format!("{} Park", naming::make_word(rng, new.style, 2));
    w.stadiums.push(Stadium {
        name: w.names.intern(&stadium_name),
        city: new.city,
        capacity: 1_500 + u32::from(reputation) * rng.range(2, 6) as u32,
    });
    let colors = [0; 2].map(|_| [0; 3].map(|_| rng.below(256) as u8));
    let club = ClubId::from_index(w.clubs.len());
    w.clubs.push(Club {
        name: w.names.intern(&name),
        city: new.city,
        stadium,
        reputation,
        colors,
    });
    w.teams.push(Team {
        club,
        kind: TeamKind::Senior,
        league: Some(new.league),
    });
    w.teams.push(Team {
        club,
        kind: TeamKind::Under19,
        league: None,
    });
    club
}

/// Test parameters: many nations, small enough for debug builds.
#[cfg(test)]
pub(crate) fn small_params() -> GenParams {
    GenParams {
        nations: 40,
        clubs: 400,
        persons: 20_000,
        ..GenParams::preset(WorldSize::Demo)
    }
}

#[cfg(test)]
mod tests {
    use super::{small_params as small, *};

    #[test]
    fn presets_match_spec_volumetry() {
        let p = |s| {
            let g = GenParams::preset(s);
            (g.nations, g.clubs, g.persons)
        };
        assert_eq!(p(WorldSize::Demo), (1, 24, 5_000));
        assert_eq!(p(WorldSize::Standard), (8, 500, 120_000));
        assert_eq!(p(WorldSize::Full), (40, 6_000, 900_000));
        assert_eq!(
            GenParams::preset(WorldSize::Demo).start,
            Date::from_ymd(2026, 7, 1).unwrap()
        );
    }

    #[test]
    fn clubs_per_nation_splits_evenly() {
        assert_eq!(clubs_per_nation(500, 8), [63, 63, 63, 63, 62, 62, 62, 62]);
        assert_eq!(clubs_per_nation(24, 1), [24]);
        assert_eq!(clubs_per_nation(6_000, 40), vec![150; 40]);
    }

    #[test]
    fn league_sizes_examples_and_properties() {
        assert_eq!(league_sizes(62), [15, 15, 16, 16]);
        assert_eq!(league_sizes(60), [20, 20, 20]);
        assert_eq!(league_sizes(24), [12, 12]);
        assert_eq!(league_sizes(21), [10, 11]);
        assert_eq!(league_sizes(150), [18, 18, 19, 19, 19, 19, 19, 19]);
        for n in 1..=400 {
            let s = league_sizes(n);
            assert_eq!(s.iter().sum::<u32>(), n);
            assert_eq!(s.len() as u32, n.div_ceil(20));
            assert!(
                s.windows(2).all(|w| w[0] <= w[1] && w[1] - w[0] <= 1),
                "{n}: {s:?}"
            );
        }
    }

    #[test]
    fn skeleton_matches_standard_preset() {
        let w = generate(&GenParams::preset(WorldSize::Standard), 42);
        assert_eq!(
            (
                w.nations.len(),
                w.clubs.len(),
                w.teams.len(),
                w.competitions.len()
            ),
            (8, 500, 1_000, 32)
        );
        for (i, t) in w.teams.iter().enumerate() {
            assert_eq!(t.club.index(), i / 2);
            assert_eq!(t.league.is_some(), t.kind == TeamKind::Senior);
        }
        for (i, c) in w.competitions.iter().enumerate() {
            let in_nation = clubs_per_nation(500, 8)[c.nation.index()];
            let expected = league_sizes(in_nation)[usize::from(c.tier) - 1];
            assert_eq!(
                w.teams_in_league(CompetitionId::from_index(i)).len() as u32,
                expected
            );
        }
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn nation_names_are_unique() {
        let w = generate(&small(), 7);
        let mut names: Vec<&str> = w.nations.iter().map(|n| w.names.get(n.name)).collect();
        let mut codes: Vec<[u8; 3]> = w.nations.iter().map(|n| n.code).collect();
        names.sort_unstable();
        names.dedup();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!((names.len(), codes.len()), (40, 40));
    }

    #[test]
    fn club_names_are_unique_per_nation() {
        let w = generate(&small(), 7);
        let mut seen = std::collections::BTreeSet::new();
        for c in &w.clubs {
            let nation = w.cities[c.city.index()].nation;
            assert!(
                seen.insert((nation, w.names.get(c.name))),
                "doublon : {}",
                w.names.get(c.name)
            );
        }
    }

    #[test]
    fn reputation_decreases_with_tier() {
        let w = generate(&GenParams::preset(WorldSize::Standard), 42);
        for nation in 0..w.nations.len() {
            let avg: Vec<u32> = w
                .competitions
                .iter()
                .enumerate()
                .filter(|(_, c)| c.nation.index() == nation)
                .map(|(i, _)| {
                    let teams = w.teams_in_league(CompetitionId::from_index(i));
                    teams
                        .iter()
                        .map(|t| u32::from(w.clubs[w.teams[t.index()].club.index()].reputation))
                        .sum::<u32>()
                        / teams.len() as u32
                })
                .collect();
            assert!(
                avg.windows(2).all(|p| p[0] > p[1]),
                "nation {nation}: {avg:?}"
            );
        }
    }

    #[test]
    fn same_seed_same_world() {
        assert_eq!(generate(&small(), 42), generate(&small(), 42));
        assert_ne!(generate(&small(), 42), generate(&small(), 43));
    }

    #[test]
    fn worlds_with_few_tiers_are_valid() {
        for clubs in [1, 15, 24, 45] {
            let params = GenParams {
                clubs,
                persons: clubs * PERSONS_PER_CLUB,
                ..GenParams::preset(WorldSize::Demo)
            };
            assert_eq!(generate(&params, 7).validate(), Ok(()), "{clubs} clubs");
        }
    }
}
