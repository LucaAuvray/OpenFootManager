//! Players, staff, people outside clubs and their contracts.

use ofm_core::{Date, Rng, mix64};
use ofm_rules::{Attr, DateRule, Family, Position, RuleSet};

use super::{KIND_FREE, naming, stream};
use crate::content::{ClubContent, CoachContent, NationContent, PlayerContent};
use crate::economy::{division_level, share};
use crate::ids::*;
use crate::life::NEUTRAL;
use crate::model::*;
use crate::names::Names;
use crate::world::World;

/// Goalkeepers and other players of a new squad: the seniors in the positions of the formation of the club, the
/// under-19s in those all clubs need.
pub const SENIORS: (u8, u8) = (3, 22);
pub const UNDER_19S: (u8, u8) = (2, 16);
pub const STAFF_PER_CLUB: u32 = Job::ALL.len() as u32;
pub const PERSONS_PER_CLUB: u32 = 48;

const _: () = {
    let players = SENIORS.0 + SENIORS.1 + UNDER_19S.0 + UNDER_19S.1;
    assert!(players as u32 + STAFF_PER_CLUB == PERSONS_PER_CLUB);
};

/// With as many senior players given, a club has nobody invented but the goalkeepers it lacks.
const WHOLE_SQUAD: usize = 18;
/// No club goes through a season with fewer.
const GOALKEEPERS: usize = 2;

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

    /// With the names a content gives, where it does.
    pub(crate) fn or_given(mut self, nation: &NationContent, names: &mut Names) -> NamePool {
        for (own, given) in [
            (&mut self.first, &nation.first_names),
            (&mut self.last, &nation.last_names),
        ] {
            if !given.is_empty() {
                *own = given.iter().map(|n| names.intern(n)).collect();
            }
        }
        self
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
const CLUB_SPREAD_TENTHS: i32 = 16;
/// A player's own quality, applied to all his attributes, lies up to this many tenths of a
/// level either side of his club's.
const PLAYER_SPREAD_TENTHS: i32 = 15;
/// How far from the level of the club its staff may be, in levels.
const STAFF_SPREAD: i32 = 4;
/// How far from the reputation of the club that of its staff may be.
const COACH_FAME: i32 = 1_000;
/// Positions a player may know beside his own: those next to it on the pitch.
const NEIGHBOURS: [&[Position]; Position::COUNT] = {
    use Position::*;
    [
        &[],
        &[FullBack, DefensiveMid],
        &[CentreBack, WideMid],
        &[CentreBack, CentralMid],
        &[DefensiveMid, AttackingMid],
        &[FullBack, Winger],
        &[CentralMid, Winger, Striker],
        &[WideMid, AttackingMid, Striker],
        &[AttackingMid, Winger],
    ]
};
/// Points of reputation in a level of a coach without a club.
const FAME_PER_LEVEL: i32 = 480;
/// Ages of a professional squad, and out of how many players each one is found.
const SENIOR_AGES: [(i32, u32); 20] = [
    (17, 5),
    (18, 20),
    (19, 40),
    (20, 58),
    (21, 72),
    (22, 82),
    (23, 88),
    (24, 90),
    (25, 88),
    (26, 84),
    (27, 78),
    (28, 70),
    (29, 62),
    (30, 52),
    (31, 42),
    (32, 32),
    (33, 22),
    (34, 13),
    (35, 7),
    (36, 3),
];
/// Tenths of a level between a player and his club, by age: a squad is strongest in its prime.
const LEVEL_BY_AGE: [(i32, i32); 7] = [
    (15, -65),
    (17, -40),
    (19, -20),
    (22, 0),
    (27, 6),
    (31, 0),
    (36, -12),
];
/// Tenths of a level a player may still gain, by age, and how far from it he may be.
const ROOM_BY_AGE: [(i32, i32); 5] = [(15, 55), (17, 45), (19, 30), (22, 18), (25, 13)];
const ROOM_SPREAD: i32 = 500; // thousandths of it
/// Tenths of a level between the mind of a player and the rest of him, by age. His body is ahead
/// when his mind is behind, and the other way round: his ability is the same.
const MIND_BY_AGE: [(i32, i32); 5] = [(15, -14), (20, -8), (27, 0), (34, 9), (36, 10)];

/// Between the points of a table by age, the last ones going on on both sides.
fn by_age(table: &[(i32, i32)], age: i32) -> i32 {
    let after = table.partition_point(|p| p.0 <= age);
    if after == 0 || after == table.len() {
        return table[after.saturating_sub(1)].1;
    }
    let ((x0, y0), (x1, y1)) = (table[after - 1], table[after]);
    y0 + (y1 - y0) * (age - x0) / (x1 - x0)
}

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
    let age = rng.range(new.ages.0, new.ages.1);
    let mut p = person(rng, names, new.nation, Role::Player, age, on);
    let own = new.level + rng.range(-PLAYER_SPREAD_TENTHS, PLAYER_SPREAD_TENTHS);
    fill_player(&mut p, &w.rules, rng, new.position, own, age);
    w.add_person(p)
}

/// Adds a member of a staff to the world: his job, his skill and his reputation. His names are those of
/// two `namesakes`.
pub fn add_staff(
    w: &mut World,
    rng: &mut Rng,
    namesakes: [PersonId; 2],
    nation: NationId,
    (job, skill, reputation): (Job, u8, u16),
    ages: (i32, i32),
    on: Date,
) -> PersonId {
    let [first, last] = namesakes.map(|p| &w.persons[p.index()]);
    let names = (first.first_name, last.last_name);
    let age = rng.range(ages.0, ages.1);
    let mut p = person(rng, names, nation, Role::Staff(job), age, on);
    (p.skill, p.reputation) = (skill, reputation.min(10_000));
    w.add_person(p)
}

/// Senior squad, under-19 squad and staff of one club, each with a contract. A player of a content takes the place of
/// an invented one at his position, unless they are a whole squad; the first `own_nations` nations come from contents.
pub(crate) fn add_club_people(
    w: &mut World,
    rng: &mut Rng,
    ctx: &ClubContext,
    club: Option<&ClubContent>,
    own_nations: usize,
) {
    let given = club.map_or(&[][..], |c| &c.players);
    let senior = TeamId::from_index(2 * ctx.club.index());
    let u19 = TeamId::from_index(2 * ctx.club.index() + 1);
    let club_level = club_level_tenths(ctx);
    // the head coach comes first: the squad is his
    let coach = PersonId::from_index(w.persons.len());
    let given_coach = club.and_then(|c| c.coach.as_ref());
    add_club_staff(w, rng, ctx, senior, club_level, (given_coach, own_nations));
    let tactics = &w.rules.tactics;
    let system = &tactics.formations[w.taste_of(coach)];
    let longest = w.rules.market.years_by_level.at(club_level.into()) as i32;
    let squads = [
        (senior, system.squad(SENIORS.0, SENIORS.1), longest),
        (u19, tactics.common_squad(UNDER_19S.0, UNDER_19S.1), 3),
    ];
    // the oldest an invented player of a reserve team may be
    let profile = usize::from(w.nations[ctx.nation.index()].profile);
    let young = (club.and_then(|c| c.reserve_of.as_ref()))
        .and(w.rules.profiles[profile].registration().reserves)
        .map(|own| own.free_age.into());
    for (team, shape, max_years) in squads {
        let kind = w.teams[team.index()].kind;
        let whole =
            team == senior && given.iter().filter(|p| p.team == kind).count() >= WHOLE_SQUAD;
        for player in given.iter().filter(|p| p.team == kind) {
            let nation = nation_of(w, player.nationality, ctx, own_nations);
            let p = given_player(w, rng, player, nation, club_level, ctx.start);
            let wage = first_wage(w, rng, &p, team == u19);
            sign(w, rng, p, team, max_years, wage, ctx);
            if let Some(year) = player.contract {
                let last = w.contracts.last_mut().expect("just signed");
                last.end = end_of(ctx, year.into());
            }
        }
        for (&position, &count) in Position::ALL.iter().zip(&shape) {
            let there = |p: &&PlayerContent| p.team == kind && p.position == position;
            let there = given.iter().filter(there).count();
            let wanted = match position {
                _ if !whole => count.into(),
                Position::Goalkeeper => GOALKEEPERS,
                _ => 0,
            };
            for _ in there..wanted {
                let nation = club_nationality(rng, ctx);
                let names = ctx.pools[nation.index()].draw(rng);
                let age = match young {
                    _ if team == u19 => rng.range(15, 18),
                    Some(oldest) => rng.range(18, oldest),
                    None => senior_age(rng),
                };
                let mut p = person(rng, names, nation, Role::Player, age, ctx.start);
                let mut own = club_level + rng.range(-PLAYER_SPREAD_TENTHS, PLAYER_SPREAD_TENTHS);
                if young.is_some() && team == senior {
                    // as good as the others of its division, young as they are
                    own -= by_age(&LEVEL_BY_AGE, age);
                }
                fill_player(&mut p, &w.rules, rng, position, own, age);
                let wage = first_wage(w, rng, &p, team == u19);
                sign(w, rng, p, team, max_years, wage, ctx);
            }
        }
    }
}

fn add_club_staff(
    w: &mut World,
    rng: &mut Rng,
    ctx: &ClubContext,
    senior: TeamId,
    club_level: i32,
    (coach, own_nations): (Option<&CoachContent>, usize),
) {
    for job in Job::ALL {
        let nation = club_nationality(rng, ctx);
        let names = ctx.pools[nation.index()].draw(rng);
        let age = rng.range(30, 65);
        let mut p = person(rng, names, nation, Role::Staff(job), age, ctx.start);
        if let Some(c) = coach.filter(|_| job == Job::HeadCoach) {
            p.first_name = w.names.intern(&c.first_name);
            p.last_name = w.names.intern(&c.last_name);
            p.birth = c.birth.unwrap_or(p.birth);
            p.nation = nation_of(w, c.nationality, ctx, own_nations);
        }
        let skill = (club_level + 5).div_euclid(10) + rng.range(-STAFF_SPREAD, STAFF_SPREAD);
        p.skill = skill.clamp(1, 20) as u8;
        // as well known as his club, more or less
        let known = i32::from(w.clubs[ctx.club.index()].reputation);
        p.reputation = (known + rng.range(-COACH_FAME, COACH_FAME)).clamp(1, 10_000) as u16;
        let of_a_player = w.rules.market.wage.at(i64::from(club_level));
        let wage = share(of_a_player, rng.range(80, 400));
        sign(w, rng, p, senior, 5, wage, ctx);
    }
}

fn first_wage(w: &World, rng: &mut Rng, p: &Person, young: bool) -> i64 {
    let mut wage = w.rules.market.wage.at(i64::from(p.ability(&w.rules)));
    if young {
        wage /= 4;
    }
    share(wage, rng.range(850, 1_150))
}

/// The nation of someone from a content. A code no nation has always leads to the same invented one; without any, he is
/// from the nation of his club.
fn nation_of(w: &World, code: Option<[u8; 3]>, ctx: &ClubContext, own_nations: usize) -> NationId {
    let Some(code) = code else {
        return ctx.nation;
    };
    if let Some(n) = w.nations.iter().position(|n| n.code == code) {
        return NationId::from_index(n);
    }
    let invented = (w.nations.len() - own_nations) as u64;
    let drawn = mix64(u64::from(u32::from_be_bytes([
        0, code[0], code[1], code[2],
    ])));
    match drawn.checked_rem(invented) {
        Some(n) => NationId::from_index(own_nations + n as usize),
        None => ctx.nation,
    }
}

/// What a content says of a player, the rest drawn as for a player of his club.
fn given_player(
    w: &mut World,
    rng: &mut Rng,
    given: &PlayerContent,
    nation: NationId,
    club_level: i32,
    start: Date,
) -> Person {
    let names = [&given.first_name, &given.last_name].map(|n| w.names.intern(n));
    let age = given.birth.age_on(start);
    let mut p = person(rng, names.into(), nation, Role::Player, age, start);
    p.birth = given.birth;
    let drawn = club_level + rng.range(-PLAYER_SPREAD_TENTHS, PLAYER_SPREAD_TENTHS);
    let level = given.level.map(i32::from);
    let own = level.map_or(drawn, |l| l - by_age(&LEVEL_BY_AGE, age));
    fill_player(&mut p, &w.rules, rng, given.position, own, age);
    for (at, &known) in given.also.iter().enumerate() {
        if known > 0 && at != given.position as usize {
            p.positions[at] = known;
        }
    }
    for (value, &own) in p.attrs.iter_mut().zip(&given.attrs) {
        if own > 0 {
            *value = own;
        }
    }
    if let Some(level) = level {
        settle_level(&mut p, &w.rules, &given.attrs, level, 0);
    }
    p.foot = given.foot.unwrap_or(p.foot);
    let drawn = p.height_cm;
    p.height_cm = given.height_cm.unwrap_or(drawn);
    // as heavy for his height as the one drawn
    let weight = i32::from(p.weight_kg) + i32::from(p.height_cm) - i32::from(drawn);
    p.weight_kg = given.weight_kg.unwrap_or(weight as u8);
    p.potential = given
        .potential
        .unwrap_or(p.potential)
        .max(p.level(&w.rules));
    p.reputation = p.deserved_reputation(&w.rules);
    p
}

/// Moves the attributes that count for him and were not given, one point each in turn from the `first`, until his
/// ability is `level`, in tenths, or can go no further.
fn settle_level(
    p: &mut Person,
    rules: &RuleSet,
    given: &[u8; Attr::COUNT],
    level: i32,
    first: usize,
) {
    let (positions, at) = (&rules.matches.positions, p.best_position());
    let (sum, all) = positions.weigh(&p.attrs, at);
    // the middle of what rounds down to that level
    let mut left = (2 * level + 1) * all as i32 / 20 - sum as i32;
    let step = left.signum();
    loop {
        let before = left;
        for i in (first..Attr::COUNT).chain(0..first) {
            let need = i32::from(positions.needs(at)[i]);
            let moved = i32::from(p.attrs[i]) + step;
            let useful = given[i] == 0 && (1..=left.abs()).contains(&need);
            if useful && (1..=20).contains(&moved) {
                p.attrs[i] = moved as u8;
                left -= step * need;
            }
        }
        if left == before {
            return;
        }
    }
}

/// Referees, journalists, agents, officials, coaches and players without a contract.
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
        (
            Role::Staff(Job::HeadCoach),
            (count * 4 / 1000).max(count.min(2)),
            (36, 62),
        ),
    ];
    let others: u32 = groups.iter().map(|g| g.1).sum();
    let groups = groups
        .into_iter()
        .chain([(Role::Player, count - others, (0, 0))]);
    // players without a club play where clubs need some, more or less
    let wanted = w.rules.tactics.common_squad(8, 92);
    let positions: Vec<Position> = (Position::ALL.into_iter().zip(wanted))
        .flat_map(|(at, n)| std::iter::repeat_n(at, n.into()))
        .collect();
    let mut rng = Rng::from_seed(0);
    let mut i = 0;
    for (role, n, ages) in groups {
        for _ in 0..n {
            if i % FREE_BATCH == 0 {
                rng = stream(seed, KIND_FREE, (i / FREE_BATCH) as usize);
            }
            let nation = NationId(rng.below(pools.len() as u32));
            let names = pools[nation.index()].draw(&mut rng);
            let age = match role {
                Role::Player => senior_age(&mut rng),
                _ => rng.range(ages.0, ages.1),
            };
            let mut p = person(&mut rng, names, nation, role, age, start);
            if role == Role::Player {
                let level = rng.range(25, 125);
                let position = *rng.pick(&positions);
                fill_player(&mut p, &w.rules, &mut rng, position, level, age);
            } else if p.is_staff() {
                let skill = rng.range(4, 17);
                p.skill = skill as u8;
                p.reputation = (skill * FAME_PER_LEVEL + rng.range(-COACH_FAME, COACH_FAME))
                    .clamp(1, 10_000) as u16;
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
        bills[w.teams[c.team.index()].club().index()] += i64::from(c.weekly_wage);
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

fn senior_age(rng: &mut Rng) -> i32 {
    let all: u32 = SENIOR_AGES.iter().map(|a| a.1).sum();
    let mut draw = rng.below(all);
    for (age, weight) in SENIOR_AGES {
        if draw < weight {
            return age;
        }
        draw -= weight;
    }
    unreachable!("the draw is below the sum of the weights")
}

/// A person with player data at zero.
fn person(
    rng: &mut Rng,
    (first_name, last_name): (NameId, NameId),
    nation: NationId,
    role: Role,
    age: i32,
    start: Date,
) -> Person {
    Person {
        first_name,
        last_name,
        birth: birth_for_age(rng, start, age),
        nation,
        role,
        reputation: rng.below(3_000) as u16,
        skill: 0,
        foot: Foot::Right,
        height_cm: 0,
        weight_kg: 0,
        attrs: [0; Attr::COUNT],
        positions: [0; Position::COUNT],
        potential: 0,
        energy: 1_000,
        played_on: Date::default(),
        load: 0,
        fit_from: Date::default(),
        ailment: 0,
        mood: NEUTRAL,
        trust: NEUTRAL,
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

/// Fills the player data for a player of `age` whose club, or worth in his prime, is at `level`, in tenths: strong where
/// his position asks for it, weak where it does not; every attribute is clamped to 1..=20.
fn fill_player(
    p: &mut Person,
    rules: &RuleSet,
    rng: &mut Rng,
    position: Position,
    level: i32,
    age: i32,
) {
    let positions = &rules.matches.positions;
    let keeper = position == Position::Goalkeeper;
    let own = level + by_age(&LEVEL_BY_AGE, age);
    let mind = by_age(&MIND_BY_AGE, age);
    let part = |family| positions.share(position, family).0 as i32;
    let body = -mind * part(Family::Mental) / part(Family::Physical).max(1);
    for (family, shift) in [
        (Family::Technical, 0),
        (Family::Mental, mind),
        (Family::Physical, body),
        (Family::Goalkeeping, 0),
    ] {
        for &a in family.attrs() {
            let value = match (keeper, family == Family::Goalkeeping) {
                (false, true) => rng.range(1, 5),
                (keeper, keeping) => {
                    let apart = if keeper && !keeping {
                        -4_000
                    } else {
                        positions.apart(position, a)
                    };
                    // rounded at random
                    let level = (own + shift) * 100 + apart + rng.range(0, 999);
                    level.div_euclid(1_000) + rng.range(-3, 3)
                }
            };
            p.attrs[a as usize] = value.clamp(1, 20) as u8;
        }
    }
    p.positions[position as usize] = 20;
    let first = rng.below(Attr::COUNT as u32) as usize;
    settle_level(p, rules, &[0; Attr::COUNT], own, first);
    if !keeper {
        for _ in 0..rng.below(3) {
            let other = *rng.pick(NEIGHBOURS[position as usize]);
            p.positions[other as usize] = rng.range(5, 15) as u8;
        }
    }
    p.foot = match rng.below(100) {
        0..70 => Foot::Right,
        70..95 => Foot::Left,
        _ => Foot::Both,
    };
    // most are near the usual height of their position
    let height =
        i32::from(positions.height[position as usize]) + rng.range(-6, 6) + rng.range(-6, 6);
    p.height_cm = height as u8;
    p.weight_kg = (height - 105 + rng.range(-6, 10)) as u8;
    let room = by_age(&ROOM_BY_AGE, age);
    let room = share(room.into(), 1_000 + rng.range(-ROOM_SPREAD, ROOM_SPREAD)) as i32;
    // whole levels, rounded at random too
    p.potential = ((p.ability(rules) + room + rng.range(0, 9)) / 10).clamp(1, 20) as u8;
    p.reputation = p.deserved_reputation(rules);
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

/// The end of the season that ends in a year, the first one at least.
fn end_of(ctx: &ClubContext, year: i32) -> Date {
    let same = ctx.season_end.resolve(year);
    let end = if same.ymd().0 > year {
        ctx.season_end.resolve(year - 1)
    } else {
        same
    };
    end.max(ctx.season_end.resolve(ctx.first_year))
}

#[cfg(test)]
mod tests {
    use super::{fill_player, person};
    use crate::generate::{first_divisions, small_params as small, *};
    use crate::world::test_rules;
    use ofm_rules::{Attr, Family, Position};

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
        assert_eq!(count(Role::Player), 108_476);
        assert_eq!(w.persons.iter().filter(|p| p.is_staff()).count(), 2_884);
        assert_eq!(count(Role::Referee), 1_920);
        assert_eq!(count(Role::Journalist), 2_400);
        assert_eq!(count(Role::Agent), 1_920);
        assert_eq!(count(Role::Official), 2_400);
        assert_eq!(w.contracts.len(), 24_000);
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
            if team.nation().is_some() {
                continue; // called up later
            }
            let mut shape = [0u8; Position::COUNT];
            for p in w.squad_at(TeamId::from_index(i), start) {
                let p = &w.persons[p.index()];
                if p.role == Role::Player {
                    shape[p.best_position() as usize] += 1;
                }
            }
            let tactics = &w.rules.tactics;
            let expected = if team.kind == TeamKind::Senior {
                tactics.formations[w.system_of(team.club(), start)].squad(3, 22)
            } else {
                tactics.common_squad(2, 16)
            };
            assert_eq!(shape, expected, "équipe {i}");
        }
        let systems = (0..w.clubs.len()).map(|c| w.system_of(ClubId::from_index(c), start));
        let systems: std::collections::BTreeSet<usize> = systems.collect();
        assert!(systems.len() > 2, "{systems:?}");
    }

    /// The level of a keeper is the mean of four attributes, that of the others of many more.
    #[test]
    fn keepers_are_no_more_often_the_best_players_than_the_others() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let players = w.persons.iter().filter(|p| p.is_player());
        let mut all: Vec<(i32, bool)> = players
            .map(|p| {
                (
                    p.ability(&w.rules),
                    p.best_position() == Position::Goalkeeper,
                )
            })
            .collect();
        all.sort_unstable_by_key(|p| std::cmp::Reverse(p.0));
        let best = 1_000 * all[..320].iter().filter(|p| p.1).count() / 320;
        // three of the 25 players of a squad
        assert!((90..150).contains(&best), "{best} ‰");
    }

    /// Mean of a figure over the seniors of each position, less that of their squad: not all clubs play the same way.
    fn by_position(w: &World, figure: impl Fn(&Person) -> i32) -> [f64; Position::COUNT] {
        let mut sums = [(0.0, 0.0); Position::COUNT];
        for c in (0..w.clubs.len()).map(ClubId::from_index) {
            let squad: Vec<(Position, f64)> = (w.squad_at(w.senior_team(c), w.meta.today))
                .map(|p| &w.persons[p.index()])
                .filter(|p| p.is_player())
                .map(|p| (p.best_position(), f64::from(figure(p))))
                .collect();
            let mean = squad.iter().map(|p| p.1).sum::<f64>() / squad.len() as f64;
            for (at, value) in squad {
                let of = &mut sums[at as usize];
                *of = (of.0 + value - mean, of.1 + 1.0);
            }
        }
        sums.map(|(sum, count)| sum / count)
    }

    #[test]
    fn players_are_made_for_their_position_and_worth_the_same() {
        use Position::*;
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let ability = by_position(&w, |p| p.ability(&w.rules));
        for level in ability {
            assert!(level.abs() < 2.0, "{ability:?}");
        }
        let better = |a: Attr, this: Position, that: Position| {
            let of = by_position(&w, |p| p.attr(a).into());
            of[this as usize] - of[that as usize]
        };
        for a in [Attr::Tackling, Attr::Marking] {
            assert!(better(a, CentreBack, Striker) > 4.0, "{a:?}");
        }
        assert!(better(Attr::Shooting, Striker, CentreBack) > 4.0);
        assert!(better(Attr::Pace, Winger, CentreBack) > 2.5);
        assert!(better(Attr::Stamina, FullBack, CentreBack) > 2.0);
        assert!(better(Attr::Creativity, AttackingMid, DefensiveMid) > 3.0);
        let height = by_position(&w, |p| p.height_cm.into());
        let usual = w.rules.matches.positions.height.map(f64::from);
        for at in Position::ALL {
            let gap = (height[at as usize] - height[0]) - (usual[at as usize] - usual[0]);
            assert!(gap.abs() < 1.5, "{height:?}");
        }
    }

    #[test]
    fn a_player_has_the_very_level_he_was_drawn_with() {
        let rules = test_rules();
        let mut rng = Rng::from_seed(3);
        for position in Position::ALL {
            for level in [45, 88, 131, 172] {
                let names = (NameId(0), NameId(0));
                let start = Date::from_ymd(2026, 7, 1).unwrap();
                let mut p = person(&mut rng, names, NationId(0), Role::Player, 31, start);
                fill_player(&mut p, &rules, &mut rng, position, level, 31);
                assert_eq!(p.ability(&rules), level, "{position:?}");
            }
        }
    }

    #[test]
    fn a_second_position_is_next_to_the_first() {
        use Position::*;
        let w = generate(&small(), &test_rules(), 7);
        let mut versatile = 0;
        for p in w.persons.iter().filter(|p| p.role == Role::Player) {
            let known = |at: Position| p.positions[at as usize] > 0;
            let first = p.best_position();
            versatile += u32::from(Position::ALL.into_iter().any(|at| at != first && known(at)));
            let far = match first {
                Goalkeeper => &Position::ALL[1..],
                CentreBack => &[
                    Goalkeeper,
                    CentralMid,
                    WideMid,
                    AttackingMid,
                    Winger,
                    Striker,
                ][..],
                CentralMid => &[Goalkeeper, CentreBack, FullBack, Winger, Striker][..],
                Striker => &[Goalkeeper, CentreBack, FullBack, DefensiveMid, CentralMid][..],
                _ => &[Goalkeeper][..],
            };
            assert!(
                !far.iter().any(|&at| known(at)),
                "{first:?} : {:?}",
                p.positions
            );
        }
        let players = w.persons.iter().filter(|p| p.role == Role::Player).count() as u32;
        assert!((40..80).contains(&(versatile * 100 / players)));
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
                (Role::Player, Some(TeamKind::Senior)) => (17..=36).contains(&age),
                (Role::Player, Some(TeamKind::Under19)) => (15..=18).contains(&age),
                (Role::Player, None) => (17..=36).contains(&age),
                (Role::Staff(_), _) => (30..=65).contains(&age),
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
            assert!((p.level(&w.rules)..=20).contains(&p.potential));
            if p.best_position() != Position::Goalkeeper {
                assert!(Attr::GOALKEEPING.iter().all(|a| p.attr(*a) <= 5));
            }
        }
    }

    #[test]
    fn a_squad_has_the_ages_of_a_real_one() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let start = GenParams::preset(WorldSize::Standard).start;
        let seniors: Vec<(i32, &Person)> = (0..w.clubs.len())
            .flat_map(|c| w.squad_at(w.senior_team(ClubId::from_index(c)), start))
            .map(|p| &w.persons[p.index()])
            .filter(|p| p.is_player())
            .map(|p| (p.birth.age_on(start), p))
            .collect();
        let mean = |values: &mut dyn Iterator<Item = i32>| {
            let all: Vec<i32> = values.collect();
            f64::from(all.iter().sum::<i32>()) / all.len() as f64
        };
        let age = mean(&mut seniors.iter().map(|(a, _)| *a));
        assert!((25.0..27.0).contains(&age), "{age:.1} ans");
        let between = |from: i32, to: i32| {
            (seniors.iter())
                .filter(move |(a, _)| (from..=to).contains(a))
                .map(|(_, p)| *p)
        };
        let ability = |from, to| mean(&mut between(from, to).map(|p| p.ability(&w.rules)));
        // the young and the old are behind those in their prime
        assert!(ability(18, 19) + 12.0 < ability(25, 29));
        assert!(ability(34, 36) + 5.0 < ability(25, 29));
        let room = |from, to| {
            mean(&mut between(from, to).map(|p| i32::from(p.potential) * 10 - p.ability(&w.rules)))
        };
        assert!(room(17, 19) > 20.0, "{}", room(17, 19));
        // most players stop short of their potential
        assert!(
            room(29, 36) < 16.0 && room(29, 36) * 2.0 < room(17, 19),
            "{}",
            room(29, 36)
        );
        // the body first, the mind last
        let lead = |from, to| {
            mean(
                &mut between(from, to).filter(|p| p.positions[0] == 0).map(|p| {
                    let of = |f: Family| -> i32 {
                        let sum: i32 = f.attrs().iter().map(|a| i32::from(p.attr(*a))).sum();
                        sum * 10 / f.attrs().len() as i32
                    };
                    of(Family::Physical) - of(Family::Mental)
                }),
            )
        };
        assert!(lead(18, 20) > 10.0 && lead(33, 36) < -8.0);
    }

    #[test]
    fn a_club_has_one_of_each_job_and_a_large_one_better_ones() {
        let w = generate(&small(), &test_rules(), 7);
        let mut skills = Vec::new();
        for c in (0..w.clubs.len()).map(ClubId::from_index) {
            let staff: Vec<&Person> = (w.contracts_of_team(w.senior_team(c)).iter())
                .map(|id| &w.persons[w.contracts[id.index()].person.index()])
                .filter(|p| p.is_staff())
                .collect();
            let jobs: Vec<Role> = staff.iter().map(|p| p.role).collect();
            assert_eq!(jobs, Job::ALL.map(Role::Staff));
            let sum: i32 = staff.iter().map(|p| i32::from(p.skill)).sum();
            skills.push((w.clubs[c.index()].reputation, sum));
        }
        skills.sort_unstable();
        let half = skills.len() / 2;
        let sum = |s: &[(u16, i32)]| s.iter().map(|s| s.1).sum::<i32>();
        assert!(sum(&skills[half..]) > sum(&skills[..half]) + half as i32);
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
    fn a_small_club_does_not_sign_for_five_years() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let leagues = first_divisions(&w, 0);
        // seasons covered by the longest contract of a player, first and last divisions
        let [top, bottom] = [leagues[0], *leagues.last().unwrap()].map(|league| {
            (w.teams_in_edition(league))
                .flat_map(|t| w.contracts_of_team(t))
                .map(|c| &w.contracts[c.index()])
                .filter(|c| w.persons[c.person.index()].is_player())
                .map(|c| (c.end.days() - c.start.days() + 180) / 365)
                .max()
                .unwrap()
        });
        assert!(top >= 3 && bottom <= 2, "{top} et {bottom}");
    }

    #[test]
    fn level_wages_and_nationality_follow_the_club() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
        let is_player = |c: &Contract| w.persons[c.person.index()].role == Role::Player;
        let club_nation = |c: &Contract| {
            w.cities[w.clubs[w.teams[c.team.index()].club().index()].city.index()].nation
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
                    level += u64::from(w.persons[c.person.index()].level(&w.rules));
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
