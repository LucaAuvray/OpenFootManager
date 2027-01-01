//! From one season to the next: the oldest of the academies turn professional or leave, new boys
//! come in, old players without a club stop.

use std::cmp::Reverse;

use ofm_core::{Rng, Stream};
use ofm_rules::Position;
use ofm_world::generate::{Newcomer, UNDER_19S, add_newcomer};
use ofm_world::{
    ClubId, Contract, ContractId, ContractKind, EditionId, NationId, PersonId, SeasonId, TeamKind,
    World, share,
};

use crate::Simulation;
use crate::development::outlook;
use crate::market::{
    ClubSquad, LEAST_WAGE, MATCH_SQUAD, change_wages, contract_end, cut, last_age, sign,
};
use crate::plan::{leagues, tier_of};

/// Age at which a player leaves the academy.
pub(crate) const LEAVES_ACADEMY: i32 = 19;
/// Ages of those who join it, and the seasons they sign for.
const NEWCOMERS: (i32, i32) = (15, 16);
/// Tenths of a level a boy must be thought able to reach above his club's: for a place to fill, and
/// for one more player.
const HOPE: (i32, i32) = (10, 20);
const FIRST_CONTRACT: i32 = 3;
/// First wage of a professional from the academy, in thousandths of that of a signing.
const FIRST_WAGE: i64 = 600;
/// Days without a club after which a player gives up: in his last years, then before.
const GIVES_UP: [i32; 2] = [180, 730];
/// Years before his last one from which nobody waits for long.
const LAST_YEARS: i32 = 4;
/// One player out of so many who have never signed gives up each time, twice a year: no one knows since when he waits.
const NEVER_SIGNED: u32 = 4;

/// The clubs of a nation go from a season to the next, already open: wages follow the division,
/// then each academy is renewed.
pub(crate) fn turn_over(sim: &mut Simulation, before: SeasonId, next: SeasonId) {
    let nation = sim.world.season_nation(next);
    let divisions = |w: &World, season: SeasonId| {
        let mut of: Vec<(ClubId, usize)> = Vec::new();
        for league in leagues(w, season) {
            let division = tier_of(w, league);
            of.extend(w.clubs_in(league).map(|c| (c, division)));
        }
        of.sort_unstable();
        of
    };
    let (old, new) = (divisions(&sim.world, before), divisions(&sim.world, next));
    let rules = &sim.world.rules.finance;
    let (cut, raise) = (
        i64::from(rules.relegation_cut),
        i64::from(rules.promotion_raise),
    );
    for (&(club, from), &(_, to)) in old.iter().zip(&new) {
        match to.cmp(&from) {
            std::cmp::Ordering::Greater => change_wages(sim, club, -cut),
            std::cmp::Ordering::Less => change_wages(sim, club, raise),
            std::cmp::Ordering::Equal => {}
        }
    }
    sim.world.open_accounts(next);
    let namesakes: Vec<PersonId> = (new.iter())
        .flat_map(|&(club, _)| sim.world.contracts_of_team(sim.world.senior_team(club)))
        .map(|c| sim.world.contracts[c.index()].person)
        .filter(|p| sim.world.persons[p.index()].nation == nation)
        .collect();
    for league in leagues(&sim.world, next) {
        for club in sim.world.clubs_in(league).collect::<Vec<_>>() {
            leave_academy(sim, club, nation);
            join_academy(sim, club, nation, league, &namesakes);
        }
    }
    sim.scouts = None;
}

/// The players of the academy who are too old for it turn professional when the club has a place
/// for them or hopes they will grow; the others leave.
fn leave_academy(sim: &mut Simulation, club: ClubId, nation: NationId) {
    let w = &sim.world;
    let (today, rules) = (w.meta.today, &w.rules.market);
    let start = today.add_days(1);
    let mut youths: Vec<(Reverse<i32>, Reverse<i32>, ContractId)> = Vec::new();
    let mut younger = Vec::new();
    for &id in w.contracts_of_team(w.team_of_kind(club, TeamKind::Under19)) {
        let c = &w.contracts[id.index()];
        // a player still on loan abroad waits for the next season
        if c.end < today || w.loan_of(c.person, start).is_some() {
            continue;
        }
        let p = &w.persons[c.person.index()];
        if p.birth.age_on(start) >= LEAVES_ACADEMY {
            let hope = outlook(w, c.person, today);
            youths.push((Reverse(hope), Reverse(p.ability(&w.rules)), id));
        } else if c.end == today && w.next_contract(c.person, today).is_none() {
            younger.push(id);
        }
    }
    youths.sort_unstable();
    let longer = contract_end(w, nation, start, 2);
    let full = rules.full_squad();
    for id in younger {
        cut(sim, id, longer);
    }
    for (_, _, id) in youths {
        let w = &sim.world;
        let person = w.contracts[id.index()].person;
        let signed = w.next_contract(person, today).is_some();
        let p = &w.persons[person.index()];
        let squad = ClubSquad::new(w, club, start);
        let missing = squad.lacks(w, person);
        let hope = outlook(w, person, today) - squad.target;
        let short = squad.members.len() < MATCH_SQUAD;
        let wage = share(squad.wage(w, p.ability(&w.rules)), FIRST_WAGE).max(LEAST_WAGE);
        let kept = !signed
            && ((missing && (short || hope >= HOPE.0))
                || (hope >= HOPE.1 && wage <= squad.room(w)))
            && squad.members.len() < full
            && squad.can_register(w, person, start);
        if sim.world.contracts[id.index()].end > today {
            cut(sim, id, today);
        }
        // shortcut: he never turns his own club down; to change once agents exist
        if kept {
            let c = Contract {
                person,
                team: sim.world.senior_team(club),
                start,
                end: contract_end(&sim.world, nation, start, FIRST_CONTRACT),
                weekly_wage: wage as u32,
                kind: ContractKind::Permanent,
                fee: 0,
            };
            sign(sim, c);
        }
    }
}

/// Fills the academy, position by position, with boys of about its level.
fn join_academy(
    sim: &mut Simulation,
    club: ClubId,
    nation: NationId,
    league: EditionId,
    namesakes: &[PersonId],
) {
    let w = &sim.world;
    let start = w.meta.today.add_days(1);
    let team = w.team_of_kind(club, TeamKind::Under19);
    let mut have = [0u8; Position::COUNT];
    for p in w.squad_at(team, start) {
        have[w.persons[p.index()].best_position() as usize] += 1;
    }
    let level = w.club_level(league, club);
    let end = contract_end(w, nation, start, FIRST_CONTRACT);
    let key = 1 << 40 | u64::from(club.0) << 16 | start.ymd().0 as u64;
    let mut rng = Rng::substream(w.meta.seed, Stream::Generation, key);
    let shape = w.rules.tactics.common_squad(UNDER_19S.0, UNDER_19S.1);
    for position in Position::ALL {
        for _ in have[position as usize]..shape[position as usize] {
            let w = &mut sim.world;
            let new = Newcomer {
                nation,
                position,
                level,
                ages: NEWCOMERS,
            };
            let person = add_newcomer(w, &mut rng, namesakes, &new, start);
            let ability = i64::from(w.persons[person.index()].ability(&w.rules));
            let wage = (w.rules.market.wage.at(ability) / 4).max(LEAST_WAGE) as u32;
            sign(
                sim,
                Contract {
                    person,
                    team,
                    start,
                    end,
                    weekly_wage: wage,
                    kind: ContractKind::Permanent,
                    fee: 0,
                },
            );
        }
    }
}

/// Whether a player who has never signed stops waiting today.
fn gives_up(w: &World, person: PersonId) -> bool {
    let key = 1 << 47 | (w.meta.today.days() as u64) << 26 | u64::from(person.0);
    Rng::substream(w.meta.seed, Stream::Generation, key).below(NEVER_SIGNED) == 0
}

/// Players without a club who are too old, or have waited too long, stop; their attributes are
/// no longer needed, once the sheets of their last matches are gone.
pub(crate) fn retire(sim: &mut Simulation) {
    let w = &mut sim.world;
    let today = w.meta.today;
    let played = today.add_days(-i32::from(w.rules.defaults.match_sheet_days));
    // shortcut: reads every person, twice a year; about ten milliseconds in the full world
    let stop: Vec<PersonId> = (0..w.persons.len())
        .map(PersonId::from_index)
        .filter(|&id| {
            let p = &w.persons[id.index()];
            if !p.is_player() || p.played_on >= played {
                return false;
            }
            let end = (w.contracts_of_person(id).iter())
                .map(|c| w.contracts[c.index()].end)
                .max();
            let left = last_age(w, id) - p.birth.age_on(today);
            match end {
                Some(end) if end >= today => false,
                Some(end) => {
                    let waits = GIVES_UP[usize::from(left > LAST_YEARS)];
                    left <= 0 || today.days() - end.days() >= waits
                }
                None => left <= 0 || gives_up(w, id),
            }
        })
        .collect();
    for id in stop {
        w.retire(id);
    }
    sim.scouts = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_game;
    use crate::test_support::{current_season, demo, rules};
    use ofm_core::Date;
    use ofm_world::{GenParams, Role, WorldSize};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    #[test]
    fn a_new_season_finds_every_academy_full_of_boys() {
        let params = GenParams::preset(WorldSize::Demo);
        let mut sim = new_game(&params, rules(), 5).unwrap();
        let first = sim.world.persons.len();
        let end = sim.world.seasons[current_season(&sim).index()].end;
        sim.advance_until(end.add_days(1));
        let w = sim.world();
        let today = w.meta.today;
        let age = |p: PersonId| w.persons[p.index()].birth.age_on(today);
        for c in (0..w.clubs.len()).map(ClubId::from_index) {
            let mut have = [0; Position::COUNT];
            for p in w.squad_at(w.team_of_kind(c, TeamKind::Under19), today) {
                have[w.persons[p.index()].best_position() as usize] += 1;
                assert!((15..LEAVES_ACADEMY).contains(&age(p)), "{c:?} {}", age(p));
            }
            let shape = w.rules.tactics.common_squad(UNDER_19S.0, UNDER_19S.1);
            assert!(have.iter().zip(shape).all(|(have, least)| *have >= least));
            let seniors: Vec<PersonId> = w.squad_at(w.senior_team(c), today).collect();
            assert!(
                (seniors.iter()).all(|p| w.persons[p.index()].role != Role::Retired),
                "un retraité sous contrat"
            );
        }
        // a few boys a club come in, and no other player is created
        let new = (first..w.persons.len()).map(PersonId::from_index);
        let boys: Vec<PersonId> = new.filter(|p| w.persons[p.index()].is_player()).collect();
        assert!((24..10 * 24).contains(&boys.len()), "{}", boys.len());
        assert!(boys.into_iter().all(|p| age(p) <= 16));
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn players_without_a_club_stop_when_they_are_old_or_have_waited_too_long() {
        let mut w = demo();
        w.meta.today = d(2028, 7, 31);
        let mut free = (0..w.persons.len())
            .map(PersonId::from_index)
            .filter(|p| w.persons[p.index()].is_player() && w.contracts_of_person(*p).is_empty());
        let old = free.next().unwrap();
        // two years without a club at 21, one year at 29, still under contract at 40; then a year and a month, both two
        // years before the end of their career
        let mut ended = |club: u32, birth: Date, end: Date| {
            let team = w.contracts_of_team(w.senior_team(ClubId(club)));
            let plays =
                |id: &&ContractId| w.persons[w.contracts[id.index()].person.index()].is_player();
            let id = *team.iter().find(plays).unwrap();
            let person = w.contracts[id.index()].person;
            w.contracts[id.index()].end = end;
            w.persons[person.index()].birth = birth;
            person
        };
        let waited = ended(0, d(2007, 1, 1), d(2026, 6, 30));
        let waiting = ended(1, d(1999, 1, 1), d(2027, 7, 31));
        let playing = ended(2, d(1988, 1, 1), d(2029, 6, 30));
        let veteran = ended(3, d(1994, 1, 1), d(2027, 7, 31));
        let released = ended(4, d(1994, 1, 1), d(2028, 6, 30));
        w.persons[old.index()].birth = d(1987, 1, 1);
        for p in [veteran, released] {
            w.persons[p.index()].birth = d(2028 - last_age(&w, p) + 2, 1, 1);
        }
        let mut sim = Simulation::new(w);
        retire(&mut sim);
        let role = |p: PersonId| sim.world.persons[p.index()].role;
        for p in [old, waited, veteran] {
            assert_eq!(role(p), Role::Retired);
        }
        for p in [waiting, playing, released] {
            assert_ne!(role(p), Role::Retired);
        }
    }

    #[test]
    fn those_who_never_signed_give_up_little_by_little() {
        let mut w = demo();
        let free: Vec<PersonId> = (0..w.persons.len())
            .map(PersonId::from_index)
            .filter(|p| w.persons[p.index()].is_player() && w.contracts_of_person(*p).is_empty())
            .collect();
        for p in &free {
            w.persons[p.index()].birth = d(2004, 1, 1);
        }
        let mut sim = Simulation::new(w);
        let mut left = |day| {
            sim.world.meta.today = day;
            retire(&mut sim);
            let plays = |p: &&PersonId| sim.world.persons[p.index()].is_player();
            100 * free.iter().filter(plays).count() / free.len()
        };
        let days = [
            d(2027, 1, 31),
            d(2027, 7, 31),
            d(2028, 1, 31),
            d(2028, 7, 31),
        ];
        let [first, _, _, last] = days.map(&mut left);
        assert!((70..=80).contains(&first), "{first} %");
        assert!((26..=37).contains(&last), "{last} %");
    }
}
