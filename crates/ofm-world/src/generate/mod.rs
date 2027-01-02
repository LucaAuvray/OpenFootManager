//! Fictional world generator. Integers only, one random stream per nation and per club.

mod continental;
mod international;
mod naming;
mod people;
mod seasons;

pub(crate) use people::club_spread;
pub use people::{
    Newcomer, PERSONS_PER_CLUB, SENIORS, STAFF_PER_CLUB, UNDER_19S, add_newcomer, add_staff,
};

use std::collections::{HashMap, HashSet};

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{Boundary, RuleSet, pyramid_sizes};

use crate::content::{ClubContent, Content, CountryContent, NationContent};
use crate::economy::{Breach, Penalty, Sanction};
use crate::ids::*;
use crate::life::Seat;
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

const KIND_NATION: u64 = 1;
const KIND_CLUB: u64 = 2;
const KIND_FREE: u64 = 3;
const KIND_RULES: u64 = 4;
const KIND_HISTORY: u64 = 5;
const KIND_STRENGTH: u64 = 6;
const KIND_CONTINENTAL: u64 = 7;

const CLUB_WORDS: &[&str] = &[
    "FC", "SC", "AC", "Club", "Athletic", "Racing", "Olympic", "City", "Rovers", "Union", "Sport",
    "Town",
];

fn stream(seed: u64, kind: u64, index: usize) -> Rng {
    Rng::substream(seed, Stream::WorldGen, (kind << 32) | index as u64)
}

/// A nation under way: its cities are those from `first_city` on, for the clubs without one of theirs.
struct NationPlan<'a> {
    nation: NationId,
    style: u8,
    first_city: usize,
    city_count: usize,
    sizes: Vec<u32>,
    first_year: i32,
    given: Option<&'a NationContent>,
}

/// `rules` must be valid (`RuleSet::validate`); the world keeps a copy.
pub fn generate(params: &GenParams, rules: &RuleSet, seed: u64) -> World {
    generate_with(params, rules, &Content::default(), seed)
}

/// The same with the nations of a content first, in place of as many invented ones. They are all there, even when
/// `params` asks for fewer nations. Countries without a league come last. The content must be sound: `World::validate`
/// refuses the rest.
pub fn generate_with(params: &GenParams, rules: &RuleSet, content: &Content, seed: u64) -> World {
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
        rules: rules.clone(),
        packs: content.packs.clone(),
        ..World::default()
    };
    // Consecutive nations take consecutive profiles and calendars, from random offsets: every
    // profile and calendar is used once there are enough nations.
    let mut rng = stream(seed, KIND_RULES, 0);
    let profiles = rules.profiles.len() - content.own_profiles;
    let calendars = rules.calendars.len() - content.own_calendars;
    let offset_profile = rng.below(profiles as u32) as usize;
    let offset_calendar = rng.below(calendars as u32) as usize;

    let mut sizes: Vec<u32> = clubs_per_nation(params.clubs, params.nations);
    sizes.resize(sizes.len().max(content.nations.len()), 0);
    let claims: Vec<Option<u8>> = content.nations.iter().map(|n| n.strength).collect();
    let strengths = nation_strengths(seed, sizes.len() as u32, &claims);

    let mut by_strength: Vec<&CountryContent> = content.countries.iter().collect();
    by_strength.sort_by_key(|c| c.strength.unwrap_or(u8::MAX)); // stable
    let mut invented: Vec<usize> = (content.nations.len()..sizes.len()).collect();
    invented.sort_by_key(|n| strengths[*n]);
    let mut left = by_strength.into_iter();
    let countries: HashMap<usize, &CountryContent> = invented.into_iter().zip(&mut left).collect();

    // Nations first, with their cities, competitions and name pools: foreign players need every pool.
    let own_names = (content.nations.iter().map(|n| (&n.name, n.code)))
        .chain(content.countries.iter().map(|c| (&c.name, c.code)));
    let mut nation_names = HashSet::new();
    let mut codes = HashSet::new();
    for (name, code) in own_names {
        nation_names.insert(name.clone());
        codes.insert(code);
    }
    let mut plans = Vec::new();
    let mut pools = Vec::new();
    for (n, &club_count) in sizes.iter().enumerate() {
        let given = content.nations.get(n);
        let mut rng = stream(seed, KIND_NATION, n);
        let nation = NationId::from_index(n);
        let style = (n % usize::from(naming::STYLE_COUNT)) as u8;
        let (name, code, profile, calendar) = match given {
            Some(g) => (
                g.name.clone(),
                g.code,
                usize::from(g.profile),
                usize::from(g.calendar),
            ),
            None => {
                let make = |r: &mut Rng| naming::make_name(r, style);
                let name = naming::unique(&mut rng, &mut nation_names, make);
                let code = nation_code(&mut rng, &name, &mut codes);
                let country = countries.get(&n);
                let (name, code) = country.map_or((name, code), |c| (c.name.clone(), c.code));
                let profile = country.and_then(|c| c.profile).map(usize::from);
                let calendar = country.and_then(|c| c.calendar).map(usize::from);
                (
                    name,
                    code,
                    profile.unwrap_or((n + offset_profile) % profiles),
                    calendar.unwrap_or((n + offset_calendar) % calendars),
                )
            }
        };
        w.nations.push(Nation {
            name: w.names.intern(&name),
            code,
            name_style: style,
            profile: u16::try_from(profile).expect("at most 65 536 profiles"),
            calendar: u16::try_from(calendar).expect("at most 65 536 calendars"),
            strength: strengths[n],
            transfers_from: given.and_then(|g| g.transfers_from),
            stadium: None,
        });

        let sizes = match given {
            Some(g) => g.divisions.iter().map(|d| d.clubs).collect(),
            None => pyramid_sizes(club_count, &rules.profiles[profile].pyramid),
        };
        let mut city_names = HashSet::new();
        let mut homeless = sizes.iter().sum::<u32>();
        for club in given.into_iter().flat_map(given_clubs) {
            if let Some(city) = &club.city {
                homeless -= 1;
                city_names.insert(city.clone());
            }
        }
        let first_city = w.cities.len();
        let city_count = add_cities(&mut w, &mut rng, nation, style, homeless, &mut city_names);
        add_competitions(&mut w, nation, &name, profile, sizes.len(), given);
        let invented = people::NamePool::new(&mut rng, style, &mut w.names);
        pools.push(match given {
            Some(g) => invented.or_given(g, &mut w.names),
            None => invented,
        });
        // The first season is the one that contains the start date.
        let season_start = &rules.calendars[calendar].season_start;
        let year = params.start.ymd().0;
        let first_year = year - i32::from(season_start.resolve(year) > params.start);
        plans.push(NationPlan {
            nation,
            style,
            first_city,
            city_count,
            sizes,
            first_year,
            given,
        });
    }

    for country in left {
        w.nations.push(Nation {
            name: w.names.intern(&country.name),
            code: country.code,
            name_style: 0,
            profile: 0,
            calendar: 0,
            strength: country.strength.unwrap_or(u8::MAX),
            transfers_from: None,
            stadium: None,
        });
    }

    let mut club_index = 0;
    let mut divisions = Vec::new();
    for plan in &plans {
        let NationPlan { nation, sizes, .. } = plan;
        let model = &rules.calendars[usize::from(w.nations[nation.index()].calendar)];
        let strength = w.nations[nation.index()].strength;
        let level = &rules.balance.nation_level;
        let mut club_names: HashSet<String> = (plan.given.into_iter())
            .flat_map(given_clubs)
            .map(|c| c.name.clone())
            .collect();
        let mut given_cities = HashMap::new();
        let mut local = 0;
        let mut tiers = Vec::new();
        for (t, &size) in sizes.iter().enumerate() {
            // The whole division first: a club's squad depends on its reputation rank in it.
            let mut clubs = Vec::new();
            let division = plan.given.map(|g| &g.divisions[t].given);
            for i in 0..size as usize {
                let given = division.and_then(|d| d.get(i));
                let mut rng = stream(seed, KIND_CLUB, club_index);
                let city = match given.and_then(|g| Some((g, g.city.as_ref()?))) {
                    Some((club, city)) => *given_cities.entry(city.as_str()).or_insert_with(|| {
                        let population = rng.range(20, 900) as u32 * 1_000;
                        w.cities.push(City {
                            name: w.names.intern(city),
                            nation: *nation,
                            population: club.population.unwrap_or(population),
                        });
                        CityId::from_index(w.cities.len() - 1)
                    }),
                    None => {
                        // Each city gets one club first, the biggest clubs in the biggest cities;
                        // the surplus goes to the biggest cities again (derbies).
                        let city = if local < plan.city_count {
                            local
                        } else {
                            (local - plan.city_count) % plan.city_count
                        };
                        local += 1;
                        CityId::from_index(plan.first_city + city)
                    }
                };
                let new = NewClub {
                    city,
                    tier: t,
                    tiers: sizes.len(),
                    style: plan.style,
                    reputation_offset: level.reputation(strength),
                    given,
                };
                clubs.push((add_club(&mut w, &mut rng, &new, &mut club_names), rng));
                club_index += 1;
            }
            let reputation = |c: &ClubId| w.clubs[c.index()].reputation;
            let ranks: Vec<usize> = (clubs.iter())
                .map(|(c, _)| {
                    let above = |(o, _): &&(ClubId, Rng)| (reputation(o), *o) > (reputation(c), *c);
                    clubs.iter().filter(above).count()
                })
                .collect();
            let mut teams = Vec::new();
            for (i, ((club, mut rng), rank)) in clubs.into_iter().zip(ranks).enumerate() {
                let given = division.and_then(|d| d.get(i));
                teams.push(TeamId::from_index(2 * club.index()));
                let ctx = people::ClubContext {
                    club,
                    nation: *nation,
                    tier: t,
                    tiers: sizes.len(),
                    rank,
                    clubs: size as usize,
                    start: params.start,
                    season_start: model.season_start.resolve(plan.first_year),
                    season_end: model.season_end,
                    first_year: plan.first_year,
                    pools: &pools,
                    nation_level: level.tenths(strength),
                };
                people::add_club_people(&mut w, &mut rng, &ctx, given, content.nations.len());
            }
            tiers.push(teams);
        }
        let given = plan.given.into_iter().flat_map(|g| &g.divisions);
        let given: Vec<(&ClubContent, ClubId)> = (given.zip(&tiers))
            .flat_map(|(division, teams)| division.given.iter().zip(teams))
            .map(|(club, team)| (club, w.teams[team.index()].club()))
            .collect();
        for &(club, id) in &given {
            let parent = given
                .iter()
                .find(|(c, _)| club.reserve_of.as_ref() == Some(&c.name));
            w.clubs[id.index()].parent = parent.map(|p| p.1);
        }
        let grounds =
            (plan.given).map(|g| [&g.stadium, &g.supercup_stadium, &g.league_cup_stadium]);
        let grounds = grounds.unwrap_or([&None; 3]).map(|own| {
            let own = own.as_ref()?;
            let city = *given_cities.entry(own.city.as_str()).or_insert_with(|| {
                w.cities.push(City {
                    name: w.names.intern(&own.city),
                    nation: *nation,
                    population: own.capacity,
                });
                CityId::from_index(w.cities.len() - 1)
            });
            w.stadiums.push(Stadium {
                name: w.names.intern(&own.name),
                city,
                capacity: own.capacity,
            });
            Some(StadiumId::from_index(w.stadiums.len() - 1))
        });
        let [own, supercup, league_cup] = grounds;
        w.nations[nation.index()].stadium = own;
        for c in (w.competitions.iter_mut()).filter(|c| c.nation == Some(*nation)) {
            c.stadium = match (c.kind, c.tier) {
                (CompetitionKind::Supercup, _) => supercup,
                (CompetitionKind::Cup, 1) => league_cup,
                _ => None,
            };
        }
        divisions.push(tiers);
    }

    let free = (u64::from(params.persons) - in_clubs) as u32;
    people::add_free_people(&mut w, seed, free, params.start, &pools);
    w.seats = vec![Seat::default(); w.clubs.len()];
    w.rebuild_indexes();

    for (plan, tiers) in plans.iter().zip(&divisions) {
        let (nation, first_year) = (&plan.nation, plan.first_year);
        let previous = seasons::invent_previous_season(&mut w, seed, plan, first_year - 1, tiers);
        let first = w.open_season(*nation, first_year, tiers, Some(previous));
        w.open_accounts(first);
        let start = w.seasons[first.index()].start;
        for (points, team) in seasons::given(plan, tiers, |c| c.points_deducted) {
            w.sanctions.push(Sanction {
                club: w.teams[team.index()].club(),
                season: first,
                on: start,
                penalty: Penalty::Points(points),
                breach: Breach::Ruled,
            });
        }
        w.meta.today = w.meta.today.min(start);
    }
    people::settle_wages(&mut w);
    let elites: Vec<&[TeamId]> = divisions.iter().map(|tiers| tiers[0].as_slice()).collect();
    let holders: Vec<(u8, TeamId)> = (plans.iter().zip(&divisions))
        .flat_map(|(plan, tiers)| seasons::given(plan, tiers, |c| c.last_continental))
        .collect();
    let best: Vec<NationId> = (plans.iter())
        .filter(|plan| plan.given.is_some_and(|g| g.performance_place))
        .map(|plan| plan.nation)
        .collect();
    continental::invent(&mut w, seed, params.start, &elites, &holders, &best);
    international::add(&mut w);
    w
}

/// The clubs a content gives, the top division first.
fn given_clubs(nation: &NationContent) -> impl Iterator<Item = &ClubContent> {
    nation.divisions.iter().flat_map(|d| &d.given)
}

/// A strength rank for each nation: the ranks 1 to `nations` in random order, but for the first nations, which have
/// the one they claim, or else the next free one.
fn nation_strengths(seed: u64, nations: u32, claims: &[Option<u8>]) -> Vec<u8> {
    let mut rng = stream(seed, KIND_STRENGTH, 0);
    let mut ranks: Vec<u8> = (1..=nations)
        .map(|rank| u8::try_from(rank).unwrap_or(u8::MAX))
        .collect();
    for i in (1..ranks.len()).rev() {
        ranks.swap(i, rng.below(i as u32 + 1) as usize);
    }
    let mut claiming: Vec<(u8, usize)> = (claims.iter().enumerate())
        .filter_map(|(nation, claim)| Some(((*claim)?, nation)))
        .collect();
    claiming.sort_unstable();
    // Each takes the place of the nation that has its rank, unless that one claimed it first.
    for (i, &(claim, nation)) in claiming.iter().enumerate() {
        let settled = |n: usize| claiming[..i].iter().any(|c| c.1 == n);
        let holder = (0..ranks.len()).filter(|n| !settled(*n));
        let distance = |n: &usize| (ranks[*n] < claim, ranks[*n].abs_diff(claim));
        let holder = holder
            .min_by_key(distance)
            .expect("he is not settled himself");
        ranks.swap(holder, nation);
    }
    ranks
}

/// The competitions of a nation, in the order `World::open_season` opens them.
fn add_competitions(
    w: &mut World,
    nation: NationId,
    name: &str,
    profile: usize,
    tiers: usize,
    given: Option<&NationContent>,
) {
    // A play-off sits between its upper division and the next one, when that boundary has one.
    let uppers = |has: fn(&Boundary) -> bool| -> Vec<usize> {
        let all = (1..tiers).filter(|upper| has(w.rules.boundary(profile, upper - 1)));
        all.collect()
    };
    let (playoffs, playouts) = (
        uppers(|b| !b.playoff.is_empty()),
        uppers(|b| !b.playout.is_empty()),
    );
    let groups: Vec<u32> = (0..tiers)
        .map(|t| w.rules.profiles[profile].groups(t))
        .collect();
    let pools: Vec<(usize, String)> = (1..=tiers)
        .filter_map(|t| Some((t, w.rules.profiles[profile].stage_of(t - 1)?)))
        .flat_map(|(t, stage)| stage.pools.iter().map(move |p| (t, p.name.clone())))
        .collect();
    let mut add = |label: String, kind, tier: usize| {
        w.competitions.push(Competition {
            name: w.names.intern(&label),
            nation: Some(nation),
            kind,
            tier: u8::try_from(tier).expect("at most 255 tiers per nation"),
            stadium: None,
        });
    };
    let division = |t: usize| {
        let label = given.map(|g| g.divisions[t - 1].name.clone());
        label.unwrap_or_else(|| format!("{name} Division {t}"))
    };
    for t in 1..=tiers {
        let label = division(t);
        match groups[t - 1] {
            1 => add(label, CompetitionKind::League, t),
            groups => (1..=groups)
                .for_each(|g| add(format!("{label}, groupe {g}"), CompetitionKind::League, t)),
        }
    }
    let cup = given.and_then(|g| g.cup.clone());
    let supercup = given.and_then(|g| g.supercup.clone());
    let league_cup = given.and_then(|g| g.league_cup.clone());
    let second = w.rules.profiles[profile].league_cup.is_some();
    let or = |label: Option<String>, what| label.unwrap_or_else(|| format!("{name} {what}"));
    add(or(cup, "Cup"), CompetitionKind::Cup, 0);
    add(or(supercup, "Super Cup"), CompetitionKind::Supercup, 0);
    if second {
        add(or(league_cup, "League Cup"), CompetitionKind::Cup, 1);
    }
    for upper in playoffs {
        add(
            format!("{name} Play-off {upper}"),
            CompetitionKind::Playoff,
            upper,
        );
    }
    for upper in playouts {
        add(
            format!("{name} Play-out {upper}"),
            CompetitionKind::Playout,
            upper,
        );
    }
    for (t, pool) in pools {
        let label = format!("{}, {pool}", division(t));
        add(label, CompetitionKind::SecondStage, t);
    }
    add(format!("{name} Decider"), CompetitionKind::Decider, 0);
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

/// About two cities for three clubs, sorted from the biggest, with names not `taken`. Returns how many were added.
fn add_cities(
    w: &mut World,
    rng: &mut Rng,
    nation: NationId,
    style: u8,
    clubs: u32,
    taken: &mut HashSet<String>,
) -> usize {
    let count = (2 * clubs).div_ceil(3) as usize;
    let top = rng.range(300_000, 2_500_000);
    let mut populations: Vec<u32> = (0..count as i32)
        .map(|k| (top / (k + 1) * rng.range(80, 120) / 100).max(2_000) as u32)
        .collect();
    populations.sort_unstable_by(|a, b| b.cmp(a));
    for population in populations {
        let name = naming::unique(rng, taken, |r| naming::make_name(r, style));
        w.cities.push(City {
            name: w.names.intern(&name),
            nation,
            population,
        });
    }
    count
}

struct NewClub<'a> {
    city: CityId,
    /// 0 for the first tier.
    tier: usize,
    tiers: usize,
    style: u8,
    /// From the nation's strength, 0 at most.
    reputation_offset: i32,
    given: Option<&'a ClubContent>,
}

/// Adds a club, its stadium, its senior team and its under-19 team.
fn add_club(w: &mut World, rng: &mut Rng, new: &NewClub, taken: &mut HashSet<String>) -> ClubId {
    let city_name = w.names.get(w.cities[new.city.index()].name).to_owned();
    let given = new.given;
    let name = match given {
        Some(g) => g.name.clone(),
        None => naming::unique(rng, taken, |r| {
            let word = r.pick(CLUB_WORDS);
            if r.below(2) == 0 {
                format!("{city_name} {word}")
            } else {
                format!("{word} {city_name}")
            }
        }),
    };
    // Reputation falls by tier; the jitter stays under half a step so tier averages never cross,
    // and under 1 000 so the first tier stays within the 10 000 maximum.
    let step = 8_000 / new.tiers as i32;
    let jitter = (step / 3).min(1_000);
    let reputation = 9_000 - new.tier as i32 * step + rng.range(-jitter, jitter);
    // The lowest clubs of a very weak nation may all reach the floor.
    let reputation = (reputation + new.reputation_offset).max(1) as u16;
    let reputation = given.and_then(|g| g.reputation).unwrap_or(reputation);

    let stadium = StadiumId::from_index(w.stadiums.len());
    let stadium_name = format!("{} Park", naming::make_word(rng, new.style, 2));
    let stadium_name = (given.and_then(|g| g.stadium.as_ref())).unwrap_or(&stadium_name);
    let capacity = 1_500 + u32::from(reputation) * rng.range(2, 6) as u32;
    w.stadiums.push(Stadium {
        name: w.names.intern(stadium_name),
        city: new.city,
        capacity: given.and_then(|g| g.capacity).unwrap_or(capacity),
    });
    let mut colors = [0; 2].map(|_| [0; 3].map(|_| rng.below(256) as u8));
    for (color, own) in colors.iter_mut().zip(given.map_or([None; 2], |g| g.colors)) {
        *color = own.unwrap_or(*color);
    }
    let club = ClubId::from_index(w.clubs.len());
    w.clubs.push(Club {
        name: w.names.intern(&name),
        city: new.city,
        stadium,
        reputation,
        colors,
        region: given.and_then(|g| g.group).unwrap_or(0),
        parent: None,
    });
    w.teams.push(Team {
        owner: Owner::Club(club),
        kind: TeamKind::Senior,
    });
    w.teams.push(Team {
        owner: Owner::Club(club),
        kind: TeamKind::Under19,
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

/// Test helper: the league editions of a nation's first season, top division first.
#[cfg(test)]
pub(crate) fn first_divisions(w: &World, nation: usize) -> Vec<EditionId> {
    let first = w.seasons_of(NationId::from_index(nation))[1];
    w.editions_of_season(first)
        .iter()
        .copied()
        .filter(|e| {
            w.competitions[w.editions[e.index()].competition.index()].kind
                == CompetitionKind::League
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ofm_rules::{SupercupFormat, pyramid_sizes};

    use super::{first_divisions, small_params as small, *};
    use crate::world::test_rules;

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
    fn skeleton_matches_standard_preset() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        assert_eq!(
            (w.nations.len(), w.clubs.len(), w.teams.len()),
            (8, 500, 1_008)
        );
        for (i, t) in w.teams.iter().enumerate() {
            if t.nation().is_none() {
                assert_eq!(t.club().index(), i / 2);
            }
        }
        for (n, nation) in w.nations.iter().enumerate() {
            let profile = usize::from(nation.profile);
            let sizes = pyramid_sizes(
                clubs_per_nation(500, 8)[n],
                &w.rules.profiles[profile].pyramid,
            );
            // divisions, cup, supercup, one play-off per boundary that has one, decider
            let name = w.names.get(nation.name);
            let mut expected: Vec<String> = (1..=sizes.len())
                .map(|t| format!("{name} Division {t}"))
                .collect();
            expected.extend([format!("{name} Cup"), format!("{name} Super Cup")]);
            expected.extend(
                (0..sizes.len() - 1)
                    .filter(|&b| !w.rules.boundary(profile, b).playoff.is_empty())
                    .map(|b| format!("{name} Play-off {}", b + 1)),
            );
            expected.push(format!("{name} Decider"));
            let names: Vec<&str> = w
                .competitions_of(NationId::from_index(n))
                .iter()
                .map(|c| w.names.get(w.competitions[c.index()].name))
                .collect();
            assert_eq!(names, expected);
            let divisions: Vec<u32> = first_divisions(&w, n)
                .iter()
                .map(|e| w.entries_of(*e).len() as u32)
                .collect();
            assert_eq!(divisions, sizes);
        }
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn standard_world_uses_every_calendar_and_profile() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let cals: BTreeSet<u16> = w.nations.iter().map(|n| n.calendar).collect();
        let profs: BTreeSet<u16> = w.nations.iter().map(|n| n.profile).collect();
        assert_eq!((cals.len(), profs.len()), (3, 4));
    }

    #[test]
    fn first_season_contains_start_and_today_is_the_earliest_start() {
        let params = GenParams::preset(WorldSize::Standard);
        let w = generate(&params, &test_rules(), 42);
        let mut earliest = params.start;
        for n in 0..w.nations.len() {
            let nation = NationId::from_index(n);
            let s = w.season_at(nation, params.start).expect("saison en cours");
            assert!(!w.seasons[s.index()].closed);
            earliest = earliest.min(w.seasons[s.index()].start);
        }
        assert_eq!(w.meta.today, earliest);
        assert_eq!(earliest, Date::from_ymd(2026, 1, 1).unwrap());
    }

    #[test]
    fn previous_season_is_synthetic_with_honours() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        for n in 0..w.nations.len() {
            let first = w.seasons_of(NationId::from_index(n))[0];
            let s = &w.seasons[first.index()];
            assert!(s.synthetic && s.closed);
            let positions: Vec<u16> = w
                .editions_of_season(first)
                .iter()
                .flat_map(|e| w.outcomes_of(*e))
                .map(|o| w.outcomes[o.index()].position)
                .collect();
            assert_eq!(positions.iter().filter(|&&p| p == 1).count(), 2); // champion et vainqueur de coupe
            assert!(positions.contains(&4));
        }
    }

    #[test]
    fn previous_season_ranks_the_whole_top_division() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        for n in 0..w.nations.len() {
            let league = first_divisions(&w, n)[0];
            let top: BTreeSet<TeamId> = w.teams_in_edition(league).collect();
            let previous = w.seasons_of(NationId::from_index(n))[0];
            let invented = w.editions_of_season(previous)[0];
            let (positions, teams): (Vec<u16>, BTreeSet<TeamId>) = (w.outcomes_of(invented).iter())
                .map(|o| &w.outcomes[o.index()])
                .map(|o| (o.position, o.team))
                .unzip();
            assert_eq!(positions, (1..=top.len() as u16).collect::<Vec<_>>());
            assert_eq!(teams, top);
        }
    }

    #[test]
    fn invented_champions_are_usually_among_the_most_reputed() {
        let (mut elites, mut top_four) = (0, 0);
        for seed in 0..5 {
            let w = generate(&small(), &test_rules(), seed);
            for n in 0..w.nations.len() {
                let previous = w.seasons_of(NationId::from_index(n))[0];
                let league = w.editions_of_season(previous)[0];
                let reputation = |t: TeamId| w.clubs[w.teams[t.index()].club().index()].reputation;
                let champion = w.outcomes[w.outcomes_of(league)[0].index()].team;
                let above = (w.teams_in_edition(league))
                    .filter(|&t| reputation(t) > reputation(champion))
                    .count();
                elites += 1;
                top_four += usize::from(above < 4);
            }
        }
        // As in played seasons (`calibration_targets_hold`): most, never all.
        assert!(
            top_four * 10 >= elites * 7 && top_four < elites,
            "{top_four}/{elites}"
        );
    }

    #[test]
    fn stronger_nations_have_stronger_and_more_reputed_elites() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let mut strengths: Vec<u8> = w.nations.iter().map(|n| n.strength).collect();
        let elite = |strength: u8| {
            let n = strengths.iter().position(|&s| s == strength).unwrap();
            let teams: Vec<TeamId> = w.teams_in_edition(first_divisions(&w, n)[0]).collect();
            let levels: Vec<u32> = (teams.iter())
                .flat_map(|&t| w.contracts_of_team(t))
                .map(|c| {
                    w.persons[w.contracts[c.index()].person.index()]
                        .level(&w.rules)
                        .into()
                })
                .filter(|&level| level > 0)
                .collect();
            let reputation: u32 = (teams.iter())
                .map(|t| u32::from(w.clubs[w.teams[t.index()].club().index()].reputation))
                .sum();
            (
                levels.iter().sum::<u32>() * 100 / levels.len() as u32,
                reputation / teams.len() as u32,
            )
        };
        let (best, worst) = (elite(1), elite(8));
        assert!(best.0 > worst.0 && best.1 > worst.1, "{best:?} {worst:?}");
        assert!(!strengths.is_sorted()); // drawn, not the order of the nations
        strengths.sort_unstable();
        assert_eq!(strengths, [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn supercup_and_cup_entries_follow_the_profile() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        for (n, nation) in w.nations.iter().enumerate() {
            let profile = &w.rules.profiles[nation.profile as usize];
            let season = w.seasons_of(NationId::from_index(n))[1];
            let by_kind = |k| {
                w.editions_of_season(season)
                    .iter()
                    .copied()
                    .find(|e| w.competitions[w.editions[e.index()].competition.index()].kind == k)
            };
            let expected = match profile.supercup.format {
                SupercupFormat::Two => 2,
                SupercupFormat::Four => 4,
            };
            assert_eq!(
                w.entries_of(by_kind(CompetitionKind::Supercup).unwrap())
                    .len(),
                expected
            );
            let cup = by_kind(CompetitionKind::Cup).unwrap();
            let leagues: usize = w
                .editions_of_season(season)
                .iter()
                .filter(|e| {
                    w.competitions[w.editions[e.index()].competition.index()].kind
                        == CompetitionKind::League
                })
                .map(|e| w.entries_of(*e).len())
                .sum();
            assert_eq!(w.entries_of(cup).len(), leagues);
        }
    }

    #[test]
    fn nation_names_are_unique() {
        let w = generate(&small(), &test_rules(), 7);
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
        let w = generate(&small(), &test_rules(), 7);
        let mut seen = BTreeSet::new();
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
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        for nation in 0..w.nations.len() {
            let avg: Vec<u32> = first_divisions(&w, nation)
                .into_iter()
                .map(|e| {
                    let teams: Vec<TeamId> = w.teams_in_edition(e).collect();
                    teams
                        .iter()
                        .map(|t| u32::from(w.clubs[w.teams[t.index()].club().index()].reputation))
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
        let rules = test_rules();
        assert_eq!(
            generate(&small(), &rules, 42),
            generate(&small(), &rules, 42)
        );
        assert_ne!(
            generate(&small(), &rules, 42),
            generate(&small(), &rules, 43)
        );
    }

    #[test]
    fn worlds_with_few_tiers_are_valid() {
        for clubs in [1, 15, 24, 45] {
            let params = GenParams {
                clubs,
                persons: clubs * PERSONS_PER_CLUB,
                ..GenParams::preset(WorldSize::Demo)
            };
            assert_eq!(
                generate(&params, &test_rules(), 7).validate(),
                Ok(()),
                "{clubs} clubs"
            );
        }
    }
}
