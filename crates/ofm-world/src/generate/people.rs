//! Players, staff, people outside clubs and their contracts.

use ofm_core::{Date, Rng};
use ofm_rules::{Attr, DateRule, Position};

use super::{KIND_FREE, naming, stream};
use crate::economy::{division_level, share};
use crate::ids::*;
use crate::model::*;
use crate::names::Names;
use crate::world::World;

/// Players per position, in the order of `Position::ALL`.
pub const SENIOR_SHAPE: [u8; Position::COUNT] = [3, 4, 4, 2, 3, 2, 2, 2, 3];
pub const U19_SHAPE: [u8; Position::COUNT] = [2, 3, 3, 1, 2, 2, 1, 2, 2];
pub const STAFF_PER_CLUB: u32 = 4;
pub const PERSONS_PER_CLUB: u32 = 47;

const fn total(shape: &[u8; Position::COUNT]) -> u32 {
    let (mut i, mut sum) = (0, 0);
    while i < shape.len() {
        sum += shape[i] as u32;
        i += 1;
    }
    sum
}

const _: () =
    assert!(total(&SENIOR_SHAPE) + total(&U19_SHAPE) + STAFF_PER_CLUB == PERSONS_PER_CLUB);

const FIRST_NAMES_PER_NATION: usize = 150;
const LAST_NAMES_PER_NATION: usize = 600;
const FREE_BATCH: u32 = 1_024;

/// Interned first and last names in a nation's style, shared by all its people.
pub(crate) struct NamePool {
    first: Vec<NameId>,
    last: Vec<NameId>,
}

impl NamePool {
    pub(crate) fn new(rng: &mut Rng, style: u8, names: &mut Names) -> NamePool {
        let first = (0..FIRST_NAMES_PER_NATION)
            .map(|_| names.intern(&naming::make_word(rng, style, 2)))
            .collect();
        let last = (0..LAST_NAMES_PER_NATION)
            .map(|_| names.intern(&naming::make_name(rng, style)))
            .collect();
        NamePool { first, last }
    }

    fn draw(&self, rng: &mut Rng) -> (NameId, NameId) {
        (*rng.pick(&self.first), *rng.pick(&self.last))
    }
}

pub(crate) struct ClubContext<'a> {
    pub club: ClubId,
    pub nation: NationId,
    /// 0 for the first tier.
    pub tier: usize,
    pub tiers: usize,
    /// 0 for the most reputed club of its division, which holds `clubs` clubs; between equal
    /// reputations, the larger club id ranks first.
    pub rank: usize,
    pub clubs: usize,
    /// Ages are reckoned on this date.
    pub start: Date,
    /// Contracts start with the nation's first season, which starts in `first_year`, and end
    /// with one of its seasons.
    pub season_start: Date,
    pub season_end: DateRule,
    pub first_year: i32,
    pub pools: &'a [NamePool],
    /// Tenths of a level added to every club of the nation.
    pub nation_level: i32,
}

// shortcut: these balance levers stay in code, like the division base, until the generator gets
// its own data file or becomes moddable.
/// The most reputed club of a division sits this many tenths of a level above the division's
/// base, the least reputed as many below, the others evenly between by reputation rank.
const CLUB_SPREAD_TENTHS: i32 = 12;
/// A player's own quality, applied to all his attributes, lies up to this many tenths of a
/// level either side of his club's.
const PLAYER_SPREAD_TENTHS: i32 = 15;
/// Under-19 squads sit this many levels below their senior club.
const U19_GAP: i32 = 5;
/// How much more or less than that, in levels, a boy gains when he becomes a senior player.
const GROWTH_SPREAD: i32 = 2;

/// The club's level in tenths: its division's base, moved by its nation and by its reputation
/// rank.
fn club_level_tenths(ctx: &ClubContext) -> i32 {
    let base = division_level(ctx.tier, ctx.tiers) + ctx.nation_level;
    base + club_spread(ctx.rank, ctx.clubs)
}

/// What the reputation rank of a club in its division adds to its level, in tenths.
pub(crate) fn club_spread(rank: usize, clubs: usize) -> i32 {
    let (rank, last) = (rank as i32, clubs as i32 - 1);
    (CLUB_SPREAD_TENTHS * (last - 2 * rank))
        .checked_div(last)
        .unwrap_or(0)
}

/// Who joins an academy: his nation, his position, the level of the club in tenths, his age.
pub struct Newcomer {
    pub nation: NationId,
    pub position: Position,
    pub level: i32,
    pub ages: (i32, i32),
}

/// Adds a boy to the world, as the generator would have. His names are those of two of
/// `namesakes`.
pub fn add_newcomer(
    w: &mut World,
    rng: &mut Rng,
    namesakes: &[PersonId],
    new: &Newcomer,
    on: Date,
) -> PersonId {
    let name = |rng: &mut Rng| &w.persons[rng.pick(namesakes).index()];
    let names = (name(rng).first_name, name(rng).last_name);
    let mut p = person(rng, names, new.nation, Role::Player, new.ages, on);
    let own = new.level - U19_GAP * 10 + rng.range(-PLAYER_SPREAD_TENTHS, PLAYER_SPREAD_TENTHS);
    fill_player(&mut p, rng, new.position, (own + 5).div_euclid(10));
    w.add_person(p)
}

/// Senior squad, under-19 squad and staff of one club, each with a contract.
pub(crate) fn add_club_people(w: &mut World, rng: &mut Rng, ctx: &ClubContext) {
    let senior = TeamId::from_index(2 * ctx.club.index());
    let u19 = TeamId::from_index(2 * ctx.club.index() + 1);
    let club_level = club_level_tenths(ctx);
    let squads = [
        (senior, SENIOR_SHAPE, club_level, (17, 35), 5),
        (u19, U19_SHAPE, club_level - U19_GAP * 10, (15, 18), 3),
    ];
    for (team, shape, squad_level, ages, max_years) in squads {
        for (&position, &count) in Position::ALL.iter().zip(&shape) {
            for _ in 0..count {
                let nation = club_nationality(rng, ctx);
                let names = ctx.pools[nation.index()].draw(rng);
                let mut p = person(rng, names, nation, Role::Player, ages, ctx.start);
                let own = squad_level + rng.range(-PLAYER_SPREAD_TENTHS, PLAYER_SPREAD_TENTHS);
                fill_player(&mut p, rng, position, (own + 5).div_euclid(10));
                let mut wage = w.rules.market.wage.at(i64::from(p.ability()));
                if team == u19 {
                    wage /= 4;
                }
                wage = share(wage, rng.range(850, 1_150));
                sign(w, rng, p, team, max_years, wage, ctx);
            }
        }
    }
    for _ in 0..STAFF_PER_CLUB {
        let nation = club_nationality(rng, ctx);
        let names = ctx.pools[nation.index()].draw(rng);
        let p = person(rng, names, nation, Role::Staff, (30, 65), ctx.start);
        let of_a_player = w.rules.market.wage.at(i64::from(club_level));
        let wage = share(of_a_player, rng.range(80, 400));
        sign(w, rng, p, senior, 5, wage, ctx);
    }
}

/// Referees, journalists, agents, officials, then free players without a contract.
pub(crate) fn add_free_people(
    w: &mut World,
    seed: u64,
    count: u32,
    start: Date,
    pools: &[NamePool],
) {
    let groups = [
        (Role::Referee, count * 2 / 100, (25, 50)),
        (Role::Journalist, count * 25 / 1000, (25, 65)),
        (Role::Agent, count * 2 / 100, (25, 65)),
        (Role::Official, count * 25 / 1000, (25, 65)),
    ];
    let others: u32 = groups.iter().map(|g| g.1).sum();
    let groups = groups
        .into_iter()
        .chain([(Role::Player, count - others, (17, 36))]);
    let mut rng = Rng::from_seed(0);
    let mut i = 0;
    for (role, n, ages) in groups {
        for _ in 0..n {
            if i % FREE_BATCH == 0 {
                rng = stream(seed, KIND_FREE, (i / FREE_BATCH) as usize);
            }
            let nation = NationId(rng.below(pools.len() as u32));
            let names = pools[nation.index()].draw(&mut rng);
            let mut p = person(&mut rng, names, nation, role, ages, start);
            if role == Role::Player {
                let base = rng.range(3, 12);
                let position = *rng.pick(&Position::ALL);
                fill_player(&mut p, &mut rng, position, base);
            }
            w.persons.push(p);
            i += 1;
        }
    }
}

/// Share of the wage budget a new game starts with.
const OPENING_WAGES: i64 = 950;
/// Nobody works for less, a week.
const LEAST_WAGE: i64 = 20;

/// Brings the wages of each club, signed at the reference of the market, to its budget: at equal
/// ability, a rich club pays more.
pub(crate) fn settle_wages(w: &mut World) {
    let mut bills = vec![0i64; w.clubs.len()];
    for c in &w.contracts {
        bills[w.teams[c.team.index()].club.index()] += i64::from(c.weekly_wage);
    }
    for i in 0..w.contracts.len() {
        let club = w.club_of(ContractId::from_index(i));
        let budget = share(w.account(club).wage_budget, OPENING_WAGES);
        let c = &mut w.contracts[i];
        let wage = i64::from(c.weekly_wage) * budget / bills[club.index()].max(1);
        c.weekly_wage = wage.max(LEAST_WAGE) as u32;
    }
}

/// The club's nation in most cases, any nation otherwise.
fn club_nationality(rng: &mut Rng, ctx: &ClubContext) -> NationId {
    if rng.below(100) < 85 {
        ctx.nation
    } else {
        NationId(rng.below(ctx.pools.len() as u32))
    }
}

/// A person with player data at zero.
fn person(
    rng: &mut Rng,
    (first_name, last_name): (NameId, NameId),
    nation: NationId,
    role: Role,
    (youngest, oldest): (i32, i32),
    start: Date,
) -> Person {
    let age = rng.range(youngest, oldest);
    Person {
        first_name,
        last_name,
        birth: birth_for_age(rng, start, age),
        nation,
        role,
        reputation: rng.below(3_000) as u16,
        foot: Foot::Right,
        height_cm: 0,
        weight_kg: 0,
        attrs: [0; Attr::COUNT],
        positions: [0; Position::COUNT],
        potential: 0,
        energy: 1_000,
        played_on: Date::default(),
        fit_from: Date::default(),
    }
}

/// A birth date that makes the person exactly `age` years old on `start`.
fn birth_for_age(rng: &mut Rng, start: Date, age: i32) -> Date {
    let (y, m, d) = start.ymd();
    let same_day = |years: i32| {
        Date::from_ymd(y - years, m, d)
            .or_else(|| Date::from_ymd(y - years, m, d - 1)) // 29 February
            .expect("valid birth date")
    };
    let latest = same_day(age);
    let earliest = same_day(age + 1).add_days(1);
    earliest.add_days(rng.below((latest.days() - earliest.days() + 1) as u32) as i32)
}

/// Fills the player data around `base`, the expected level: at most 20, down to 0 or -1 for the
/// under-19s of the weakest clubs; every attribute is clamped to 1..=20.
fn fill_player(p: &mut Person, rng: &mut Rng, position: Position, base: i32) {
    let keeper = position == Position::Goalkeeper;
    for a in Attr::ALL {
        let value = match (keeper, Attr::GOALKEEPING.contains(&a)) {
            (false, true) => rng.range(1, 5),
            (true, false) => base - 4 + rng.range(-3, 3),
            _ => base + rng.range(-3, 3),
        };
        p.attrs[a as usize] = value.clamp(1, 20) as u8;
    }
    p.positions[position as usize] = 20;
    if !keeper {
        for _ in 0..rng.below(3) {
            let other = *rng.pick(&Position::ALL[1..]);
            if other != position {
                p.positions[other as usize] = rng.range(5, 15) as u8;
            }
        }
    }
    p.foot = match rng.below(100) {
        0..70 => Foot::Right,
        70..95 => Foot::Left,
        _ => Foot::Both,
    };
    let height = if keeper {
        rng.range(185, 200)
    } else {
        rng.range(165, 195)
    };
    p.height_cm = height as u8;
    p.weight_kg = (height - 105 + rng.range(-6, 10)) as u8;
    let level = p.level();
    p.potential = rng.range(i32::from(level), 20) as u8;
    p.reputation = u16::from(level) * 400 + rng.below(400) as u16;
}

/// A boy of an academy becomes a senior player: he makes up what separates an academy from its
/// club, more or less, without going over his potential.
pub fn grow_up(p: &mut Person, rng: &mut Rng) {
    let left = i32::from(p.potential) - i32::from(p.level());
    let gain = (U19_GAP + rng.range(-GROWTH_SPREAD, GROWTH_SPREAD)).clamp(0, left.max(0));
    let keeper = p.best_position() == Position::Goalkeeper;
    for a in Attr::ALL {
        if keeper || !Attr::GOALKEEPING.contains(&a) {
            let value = &mut p.attrs[a as usize];
            *value = (i32::from(*value) + gain).min(20) as u8;
        }
    }
    p.reputation += gain as u16 * 400;
}

/// Adds the person with a contract from the start of the nation's first season to the end of
/// that season or of one of the next `max_years - 1`.
fn sign(
    w: &mut World,
    rng: &mut Rng,
    p: Person,
    team: TeamId,
    max_years: i32,
    wage: i64,
    ctx: &ClubContext,
) {
    let person = PersonId::from_index(w.persons.len());
    w.persons.push(p);
    let years = rng.range(1, max_years);
    w.contracts.push(Contract {
        person,
        team,
        start: ctx.season_start,
        end: ctx.season_end.resolve(ctx.first_year + years - 1),
        weekly_wage: wage.max(1) as u32,
        kind: ContractKind::Permanent,
        fee: 0,
    });
}

#[cfg(test)]
mod tests {
    use crate::generate::{first_divisions, small_params as small, *};
    use crate::world::test_rules;
    use ofm_rules::{Attr, Position};

    #[test]
    fn club_level_spreads_evenly_by_reputation_rank() {
        use super::{CLUB_SPREAD_TENTHS as SPREAD, ClubContext, club_level_tenths};
        let level = |tier, tiers, rank, clubs| {
            let start = Date::from_ymd(2026, 7, 1).unwrap();
            club_level_tenths(&ClubContext {
                club: ClubId(0),
                nation: NationId(0),
                tier,
                tiers,
                rank,
                clubs,
                start,
                season_start: start,
                season_end: ofm_rules::DateRule::default(),
                first_year: 2026,
                pools: &[],
                nation_level: 0,
            })
        };
        assert_eq!(level(0, 4, 0, 20), 140 + SPREAD);
        assert_eq!(level(0, 4, 19, 20), 140 - SPREAD);
        assert_eq!(level(1, 4, 0, 1), 120, "un club seul reste à la base");
        for tiers in [9, 10] {
            let bases: Vec<i32> = (0..tiers).map(|tier| level(tier, tiers, 0, 1)).collect();
            assert!(bases.windows(2).all(|p| p[0] > p[1]), "{bases:?}");
        }
        let levels: Vec<i32> = (0..18).map(|rank| level(2, 4, rank, 18)).collect();
        assert!(levels.windows(2).all(|p| p[0] >= p[1]), "{levels:?}");
        for (rank, l) in levels.iter().enumerate() {
            assert_eq!(l - 100, 100 - levels[17 - rank], "symétrie, rang {rank}");
        }
    }

    #[test]
    fn standard_world_has_exact_volumetry() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let count = |r| w.persons.iter().filter(|p| p.role == r).count();
        assert_eq!(w.persons.len(), 120_000);
        assert_eq!(count(Role::Player), 109_316);
        assert_eq!(count(Role::Staff), 2_000);
        assert_eq!(count(Role::Referee), 1_930);
        assert_eq!(count(Role::Journalist), 2_412);
        assert_eq!(count(Role::Agent), 1_930);
        assert_eq!(count(Role::Official), 2_412);
        assert_eq!(w.contracts.len(), 23_500);
        assert!(
            w.names.len() < w.persons.len(),
            "les noms doivent être internés"
        );
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn squads_have_the_pinned_shape() {
        let w = generate(&small(), &test_rules(), 7);
        let start = small().start;
        for (i, team) in w.teams.iter().enumerate() {
            let mut shape = [0u8; Position::COUNT];
            for p in w.squad_at(TeamId::from_index(i), start) {
                let p = &w.persons[p.index()];
                if p.role == Role::Player {
                    shape[p.best_position() as usize] += 1;
                }
            }
            let expected = if team.kind == TeamKind::Senior {
                SENIOR_SHAPE
            } else {
                U19_SHAPE
            };
            assert_eq!(shape, expected, "équipe {i}");
        }
    }

    #[test]
    fn ages_fit_roles() {
        let w = generate(&small(), &test_rules(), 7);
        let start = small().start;
        let mut kind_of = vec![None; w.persons.len()];
        for c in &w.contracts {
            kind_of[c.person.index()] = Some(w.teams[c.team.index()].kind);
        }
        for (i, p) in w.persons.iter().enumerate() {
            let age = p.birth.age_on(start);
            let ok = match (p.role, kind_of[i]) {
                (Role::Player, Some(TeamKind::Senior)) => (17..=35).contains(&age),
                (Role::Player, Some(TeamKind::Under19)) => (15..=18).contains(&age),
                (Role::Player, None) => (17..=36).contains(&age),
                (Role::Staff, _) => (30..=65).contains(&age),
                (Role::Referee, _) => (25..=50).contains(&age),
                _ => (25..=65).contains(&age),
            };
            assert!(ok, "personne {i} ({:?}) a {age} ans", p.role);
        }
    }

    #[test]
    fn players_are_coherent() {
        let w = generate(&small(), &test_rules(), 7);
        for p in w.persons.iter().filter(|p| p.role == Role::Player) {
            assert_eq!(p.positions[p.best_position() as usize], 20);
            assert!((p.level()..=20).contains(&p.potential));
            if p.best_position() != Position::Goalkeeper {
                assert!(Attr::GOALKEEPING.iter().all(|a| p.attr(*a) <= 5));
            }
        }
    }

    #[test]
    fn contracts_follow_the_nation_season() {
        let w = generate(&small(), &test_rules(), 7);
        for c in &w.contracts {
            let nation = w.nation_of_team(c.team);
            let first = &w.seasons[w.seasons_of(nation)[1].index()];
            let model = &w.rules.calendars[usize::from(w.nations[nation.index()].calendar)];
            let first_year = first.start.ymd().0;
            let max = if w.teams[c.team.index()].kind == TeamKind::Senior {
                5
            } else {
                3
            };
            assert_eq!(c.start, first.start);
            assert!(
                (first_year..first_year + max).any(|y| model.season_end.resolve(y) == c.end),
                "{:?}",
                c.end.ymd()
            );
            assert!(c.weekly_wage > 0);
        }
    }

    #[test]
    fn level_wages_and_nationality_follow_the_club() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let is_player = |c: &Contract| w.persons[c.person.index()].role == Role::Player;
        let club_nation = |c: &Contract| {
            w.cities[w.clubs[w.teams[c.team.index()].club.index()].city.index()].nation
        };
        let players = w.contracts.iter().filter(|c| is_player(c)).count();
        let local = w
            .contracts
            .iter()
            .filter(|c| is_player(c) && w.persons[c.person.index()].nation == club_nation(c))
            .count();
        assert!(local * 10 >= players * 7, "{local}/{players}");

        let average = |league: EditionId| {
            let (mut level, mut wage, mut n) = (0u64, 0u64, 0u64);
            for team in w.teams_in_edition(league) {
                for c in w
                    .contracts_of_team(team)
                    .iter()
                    .map(|c| &w.contracts[c.index()])
                    .filter(|c| is_player(c))
                {
                    level += u64::from(w.persons[c.person.index()].level());
                    wage += u64::from(c.weekly_wage);
                    n += 1;
                }
            }
            (level / n, wage / n)
        };
        for nation in 0..w.nations.len() {
            let leagues = first_divisions(&w, nation);
            let (top, bottom) = (average(leagues[0]), average(*leagues.last().unwrap()));
            assert!(
                top.0 > bottom.0 && top.1 > bottom.1,
                "nation {nation} : {top:?} contre {bottom:?}"
            );
        }
    }
}
