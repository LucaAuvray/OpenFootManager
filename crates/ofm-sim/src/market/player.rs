//! What a player is worth, how long he plays, and his answer to an offer.

use ofm_core::{Date, Rng, Stream};
use ofm_rules::Position;
use ofm_world::{Cause, ClubId, ContractKind, Marks, NationId, PersonId, World, share};

use super::squad::Status;
use super::trades;
use crate::development::outlook;
use crate::scouting::Judgement;

/// Ages at which players without a contract stop, and what a goalkeeper adds.
const LAST_AGES: (i32, i32) = (34, 38);
const KEEPER_EXTRA: i32 = 2;
/// Last age of a promising player.
pub(super) const HOPE: i32 = 22;

/// Price of a player between clubs that have no reason to hurry.
pub fn value(w: &World, person: PersonId, on: Date) -> i64 {
    let ability = w.persons[person.index()].ability(&w.rules);
    price(w, person, on, ability, outlook(w, person, on))
}

/// The same for a club that is not sure of him.
pub fn believed_value(w: &World, person: PersonId, j: &Judgement) -> i64 {
    price(w, person, w.meta.today, j.level, j.potential)
}

fn price(w: &World, person: PersonId, on: Date, ability: i32, potential: i32) -> i64 {
    let (p, rules) = (&w.persons[person.index()], &w.rules.market);
    let age = i64::from(p.birth.age_on(on));
    let ability = i64::from(ability);
    let hope = i64::from(potential) - ability;
    let level = ability + share(hope, rules.promise.at(age));
    let left = w.owner_contract(person, on).map_or(0, |c| {
        i64::from(w.contracts[c.index()].end.days() - on.days())
    });
    let best = share(rules.value.at(level), rules.value_by_age.at(age));
    share(best, rules.value_by_days.at(left))
}

/// Weekly wage of his level, before what his club can pay.
pub(crate) fn reference_wage(w: &World, person: PersonId) -> i64 {
    let ability = w.persons[person.index()].ability(&w.rules);
    w.rules.market.wage.at(i64::from(ability))
}

/// The age at which a player signs no other contract: his own, all his career.
pub(crate) fn last_age(w: &World, person: PersonId) -> i32 {
    let mut rng = Rng::substream(w.meta.seed, Stream::Generation, u64::from(person.0));
    let keeper = w.persons[person.index()].best_position() == Position::Goalkeeper;
    rng.range(LAST_AGES.0, LAST_AGES.1) + if keeper { KEEPER_EXTRA } else { 0 }
}

/// Seasons a contract signed today and starting on `start` may cover; 0 for a player about to stop.
pub(crate) fn seasons_offered(w: &World, person: PersonId, start: Date) -> i32 {
    let birth = w.persons[person.index()].birth;
    let age = birth.age_on(start);
    let most = w.rules.market.years.at(i64::from(age)) as i32;
    let legal = if birth.age_on(w.meta.today) < 18 {
        3
    } else {
        5
    };
    most.min(legal).min(last_age(w, person) - age).max(0)
}

/// Seasons a club signs a player for, out of the most it could: long for those it builds its team on, a season
/// or two for the others.
pub(crate) fn length(most: i32, builds_on: bool, rng: &mut Rng) -> i32 {
    let most = if builds_on { most } else { (most + 1) / 2 };
    (most - rng.below(2) as i32).max(1)
}

/// What a club puts on the table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Offer {
    pub club: ClubId,
    /// `None` on loan: his wage does not change.
    pub wage: Option<i64>,
    /// His place in the squad.
    pub place: Status,
}

/// The least weekly wage he has in mind.
pub(crate) fn expected_wage(w: &World, person: PersonId, on: Date, staying: bool) -> i64 {
    let rules = &w.rules.market.answer;
    let reference = reference_wage(w, person);
    let wage = w
        .owner_contract(person, on)
        .map(|c| i64::from(w.contracts[c.index()].weekly_wage));
    let expected = match wage {
        // a player who grows old does not hold out for what he used to earn
        Some(now) if staying => now
            .min(share(reference, 1_000 + 2 * i64::from(rules.raise)))
            .max(share(reference, rules.free)),
        Some(now) => share(now, 1_000 + i64::from(rules.raise)).max(share(reference, rules.free)),
        None => {
            let since = (w.contracts_of_person(person).iter())
                .map(|c| w.contracts[c.index()].end)
                .max();
            let months = since.map_or(i64::MAX, |end| i64::from(on.days() - end.days()) / 30);
            let fall = months.saturating_mul(i64::from(rules.free_step));
            let least = i64::from(rules.free_least);
            share(reference, (i64::from(rules.free_first) - fall).max(least))
        }
    };
    expected.max(1)
}

/// His answer: he signs when the marks add up to 0 or more. `present` is his club and his place
/// there; the same club as the offer when he is asked to stay, and then `level` is that of the
/// squad, in tenths.
pub(crate) fn answer(
    w: &World,
    person: PersonId,
    present: Option<(ClubId, Status)>,
    offer: Offer,
    level: i32,
    on: Date,
) -> Marks {
    let (rules, p) = (&w.rules.market.answer, &w.persons[person.index()]);
    let staying = present.is_some_and(|(club, _)| club == offer.club);
    let country = |club: ClubId| -> NationId { w.nation_of_team(w.senior_team(club)) };
    let fame = |club: ClubId| i32::from(w.clubs[club.index()].reputation);

    let wage = offer.wage.map_or(0, |wage| {
        let expected = expected_wage(w, person, on, staying);
        ((wage - expected) * 100 / expected).clamp(-i64::from(rules.wage), i64::from(rules.wage))
    });
    // to stay, a place on the bench is the least; to come, what he has today
    let before = match present {
        _ if staying => Status::Rotation,
        Some((_, place)) => place,
        None => Status::Surplus,
    };
    let steps = offer.place as i16 - before as i16;
    let most = i32::from(rules.level);
    let level = if staying {
        // too good for his team, he looks elsewhere
        (level + 10 - p.ability(&w.rules)).clamp(-most, 0)
    } else {
        let known = present.map_or(i32::from(p.reputation), |(club, _)| fame(club));
        // on loan he steps down for a season only, to play
        let most = if offer.wage.is_some() { most } else { most / 3 };
        ((fame(offer.club) - known) / i32::from(rules.reputation)).clamp(-most, most)
    };
    let (from, to) = (present.map(|(club, _)| country(club)), country(offer.club));
    let home = if staying || (to == p.nation && from.is_some_and(|f| f != to)) {
        i16::from(rules.home)
    } else if to != p.nation && from.is_none_or(|f| f == p.nation) {
        -i16::from(rules.home)
    } else {
        0
    };
    let sad = i32::from(p.mood) < rules.unhappy.into();
    let unrest = if w.has_episode(person, Cause::WantsAway) {
        i16::from(rules.wants_away)
    } else if sad {
        (i16::from(rules.unhappy) - i16::from(p.mood)) / 2
    } else {
        0
    };
    Marks {
        wage: wage as i16,
        playing_time: steps * i16::from(rules.playing_time),
        level: level as i16,
        home,
        mood: present.map_or(0, |_| if staying { -unrest } else { unrest }),
    }
}

/// Clubs he has been registered with since `start`, and those he has played for this season.
pub(crate) fn clubs_since(w: &World, person: PersonId, start: Date) -> (Vec<ClubId>, Vec<ClubId>) {
    let mut held: Vec<ClubId> = (w.contracts_of_person(person).iter())
        .filter(|c| w.contracts[c.index()].end >= start)
        // a club that has him on loan elsewhere does not register him, but has done so before
        .map(|&c| w.club_of(c))
        .collect();
    held.sort_unstable();
    held.dedup();
    let mut played: Vec<ClubId> = (w.club_seasons_of(person))
        .filter(|r| r.detail.is_some())
        .map(|r| w.teams[r.team.index()].club())
        .collect();
    played.sort_unstable();
    played.dedup();
    (held, played)
}

/// Whether nothing stops another club from talking to him today: not on loan, even for a last
/// day, nothing signed yet, and a club that trades players already.
pub(crate) fn approachable(w: &World, person: PersonId) -> bool {
    let today = w.meta.today;
    w.persons[person.index()].is_player()
        && (w.contracts_of_person(person).iter()).all(|c| {
            let c = &w.contracts[c.index()];
            c.end < today
                || (c.start <= today && c.kind == ContractKind::Permanent)
                    && trades(w, w.nation_of_team(c.team), today)
        })
}
