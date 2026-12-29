//! From one season to the next: the oldest of the academies turn professional or leave, new boys
//! come in, old players without a club stop.

use std::cmp::Reverse;

use ofm_core::{Rng, Stream};
use ofm_rules::Position;
use ofm_world::generate::{Newcomer, U19_SHAPE, add_newcomer, grow_up};
use ofm_world::{
    ClauseKind, ClubId, Contract, ContractId, ContractKind, EditionId, NationId, PersonId,
    SeasonId, TeamKind, World, share,
};

use crate::Simulation;
use crate::market::{
    ClubSquad, LEAST_WAGE, change_wages, contract_end, cut, last_age, sign, value,
};
use crate::plan::leagues;

/// Age at which a player leaves the academy.
pub(crate) const LEAVES_ACADEMY: i32 = 19;
/// Ages of those who join it, and the seasons they sign for.
const NEWCOMERS: (i32, i32) = (15, 16);
const FIRST_CONTRACT: i32 = 3;
/// First wage of a professional from the academy, in thousandths of that of a signing.
const FIRST_WAGE: i64 = 600;
/// Days without a club after which a player gives up, from an age.
const GIVES_UP: (i32, i32) = (730, 28);

/// The clubs of a nation go from a season to the next, already open: wages follow the division,
/// then each academy is renewed.
pub(crate) fn turn_over(sim: &mut Simulation, before: SeasonId, next: SeasonId) {
    let nation = sim.world.season_nation(next);
    let divisions = |w: &World, season: SeasonId| {
        let mut of: Vec<(ClubId, usize)> = (leagues(w, season).into_iter().enumerate())
            .flat_map(|(d, league)| w.clubs_in(league).map(move |c| (c, d)).collect::<Vec<_>>())
            .collect();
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
    let mut youths: Vec<(Reverse<u8>, Reverse<i32>, ContractId)> = Vec::new();
    let mut younger = Vec::new();
    for &id in w.contracts_of_team(w.team_of_kind(club, TeamKind::Under19)) {
        let c = &w.contracts[id.index()];
        // a player still on loan abroad waits for the next season
        if c.end < today || w.loan_of(c.person, start).is_some() {
            continue;
        }
        let p = &w.persons[c.person.index()];
        if p.birth.age_on(start) >= LEAVES_ACADEMY {
            youths.push((Reverse(p.potential), Reverse(p.ability()), id));
        } else if c.end == today && w.next_contract(c.person, today).is_none() {
            younger.push(id);
        }
    }
    youths.sort_unstable();
    let longer = contract_end(w, nation, start, 2);
    let (depth, full) = (rules.depth, rules.full_squad());
    for id in younger {
        cut(sim, id, longer);
    }
    for (_, _, id) in youths {
        let w = &sim.world;
        let person = w.contracts[id.index()].person;
        let signed = w.next_contract(person, today).is_some();
        let p = &w.persons[person.index()];
        let squad = ClubSquad::new(w, club, start);
        let position = p.best_position();
        let missing = squad.at(position).len() < usize::from(depth[position as usize]);
        let hope = i32::from(p.potential) * 10 >= squad.target + 10;
        let wage = share(squad.wage(w, p.ability()), FIRST_WAGE).max(LEAST_WAGE);
        let kept = !signed
            && (missing || (hope && wage <= squad.room(w)))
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
    for position in Position::ALL {
        let wanted = U19_SHAPE[position as usize];
        for _ in have[position as usize]..wanted {
            let w = &mut sim.world;
            let new = Newcomer {
                nation,
                position,
                level,
                ages: NEWCOMERS,
            };
            let person = add_newcomer(w, &mut rng, namesakes, &new, start);
            let ability = i64::from(w.persons[person.index()].ability());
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

/// Once a year, the players who are now of age to leave their academy reach their senior level,
/// wherever they play.
// shortcut: a career grows in one step, until progression exists (milestone 4). The sheets of
// their last matches go: played again, they would not give the same match.
pub(crate) fn grow(sim: &mut Simulation) {
    let w = &mut sim.world;
    let tomorrow = w.meta.today.add_days(1);
    let trained = |id: PersonId| {
        (w.contracts_of_person(id).iter())
            .any(|c| w.teams[w.contracts[c.index()].team.index()].kind == TeamKind::Under19)
    };
    let grown: Vec<PersonId> = (0..w.persons.len())
        .map(PersonId::from_index)
        .filter(|&id| {
            let p = &w.persons[id.index()];
            p.is_player() && p.birth.age_on(tomorrow) == LEAVES_ACADEMY && trained(id)
        })
        .collect();
    let mut worth = Vec::with_capacity(grown.len());
    for &id in &grown {
        let key = 1 << 41 | u64::from(id.0);
        let mut rng = Rng::substream(w.meta.seed, Stream::Generation, key);
        let before = value(w, id, w.meta.today).max(1);
        grow_up(&mut w.persons[id.index()], &mut rng);
        worth.push((before, value(w, id, w.meta.today)));
    }
    // the prices agreed for a boy would give the grown player away; one that has to be paid is
    // never agreed for a boy, and stays as it is
    for c in &mut w.clauses {
        let person = w.contracts[c.contract.index()].person;
        let (Ok(i), ClauseKind::Release(a) | ClauseKind::Option(a)) =
            (grown.binary_search(&person), &mut c.kind)
        else {
            continue;
        };
        *a = (i64::from(*a) * worth[i].1 / worth[i].0).min(u32::MAX.into()) as u32;
    }
    let changed = |p: &PersonId| grown.binary_search(p).is_ok();
    (w.sheets).retain(|s| !s.teams.iter().any(|t| t.players().iter().any(changed)));
    sim.scouts = None;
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
            let age = p.birth.age_on(today);
            if age < GIVES_UP.1 {
                return false;
            }
            let end = (w.contracts_of_person(id).iter())
                .map(|c| w.contracts[c.index()].end)
                .max();
            match end {
                Some(end) if end >= today => false,
                Some(end) if today.days() - end.days() >= GIVES_UP.0 => true,
                _ => age >= last_age(w, id),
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
            for position in Position::ALL {
                assert!(have[position as usize] >= U19_SHAPE[position as usize]);
            }
            let seniors: Vec<PersonId> = w.squad_at(w.senior_team(c), today).collect();
            assert!(
                (seniors.iter()).all(|p| w.persons[p.index()].role != Role::Retired),
                "un retraité sous contrat"
            );
        }
        // a few boys a club come in, and no one else is created
        let boys = w.persons.len() - first;
        assert!((24..10 * 24).contains(&boys), "{boys}");
        assert!((first..w.persons.len()).all(|i| age(PersonId::from_index(i)) <= 16));
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn a_boy_grows_once_up_to_his_potential() {
        let mut w = demo();
        w.meta.today = d(2027, 6, 30);
        let boys: Vec<PersonId> = (w
            .contracts_of_team(w.team_of_kind(ClubId(0), TeamKind::Under19)))
        .iter()
        .map(|c| w.contracts[c.index()].person)
        .collect();
        for (i, p) in boys.iter().enumerate() {
            let p = &mut w.persons[p.index()];
            p.birth = d(if i < 8 { 2008 } else { 2009 }, 7, 1);
            p.potential = if i == 0 { p.level() } else { 20 };
        }
        let before: Vec<i32> = w.persons.iter().map(|p| p.ability()).collect();
        // the clauses signed as a boy follow what he is worth
        let contract = w.owner_contract(boys[1], w.meta.today).unwrap();
        let worth = value(&w, boys[1], w.meta.today);
        w.add_clause(contract, ClauseKind::Release(3 * worth as u32));
        w.add_clause(contract, ClauseKind::Obligation(1_000));
        let mut sim = Simulation::new(w);
        grow(&mut sim);
        let grown = value(&sim.world, boys[1], sim.world.meta.today);
        let clause = sim.world.clauses_of(contract)[0].kind;
        assert!(grown > 2 * worth);
        let bound = sim.world.clauses_of(contract)[1].kind;
        assert_eq!(bound, ClauseKind::Obligation(1_000), "un prix convenu");
        assert_eq!(clause, ClauseKind::Release(3 * grown as u32));
        let gain = |i: usize| {
            let at = boys[i].index();
            sim.world.persons[at].ability() - before[at]
        };
        assert_eq!(gain(0), 0, "déjà à son potentiel");
        assert!(
            (1..8).all(|i| gain(i) >= 20),
            "{:?}",
            (1..8).map(gain).collect::<Vec<_>>()
        );
        assert!((8..boys.len()).all(|i| gain(i) == 0), "encore trop jeunes");
    }

    #[test]
    fn players_without_a_club_stop_when_they_are_old_or_have_waited_too_long() {
        let mut w = demo();
        w.meta.today = d(2028, 7, 31);
        let mut free = (0..w.persons.len())
            .map(PersonId::from_index)
            .filter(|p| w.persons[p.index()].is_player() && w.contracts_of_person(*p).is_empty());
        let (old, young) = (free.next().unwrap(), free.next().unwrap());
        // two years without a club at 29, one year at 29, still under contract at 40
        let mut ended = |club: u32, birth: Date, end: Date| {
            let id = w.contracts_of_team(w.senior_team(ClubId(club)))[4];
            let person = w.contracts[id.index()].person;
            w.contracts[id.index()].end = end;
            w.persons[person.index()].birth = birth;
            person
        };
        let waited = ended(0, d(1999, 1, 1), d(2026, 6, 30));
        let waiting = ended(1, d(1999, 1, 1), d(2027, 7, 31));
        let playing = ended(2, d(1988, 1, 1), d(2029, 6, 30));
        w.persons[old.index()].birth = d(1987, 1, 1);
        w.persons[young.index()].birth = d(2004, 1, 1);
        let mut sim = Simulation::new(w);
        retire(&mut sim);
        let role = |p: PersonId| sim.world.persons[p.index()].role;
        assert_eq!((role(old), role(waited)), (Role::Retired, Role::Retired));
        for p in [young, waiting, playing] {
            assert_ne!(role(p), Role::Retired);
        }
    }
}
