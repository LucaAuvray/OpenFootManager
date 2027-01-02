//! A club looking at its own squad: who counts in the formation it plays, what is missing, what it can pay.

use std::cmp::Reverse;

use ofm_core::Date;
use ofm_match::familiarity_factor;
use ofm_rules::{Position, Registration, Shape};
use ofm_world::{ClubId, ContractId, ContractKind, NationId, PersonId, TeamKind, World, share};

use super::{profile, season_start};

/// What a player is to his club.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Surplus,
    Rotation,
    Key,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    pub person: PersonId,
    pub contract: ContractId,
    /// Where he plays in the formation of the club; his own position when it has no place for him.
    pub position: Position,
    /// Tenths of a level, at his own position then at this one.
    pub ability: i32,
    pub here: i32,
    /// Borrowed from another club.
    pub borrowed: bool,
    /// Takes a place among the players registered, and among the foreigners.
    pub registered: bool,
    pub foreign: bool,
    /// Out for so long that his club looks for someone else.
    pub away: bool,
}

/// Days out after which a club replaces a player.
const AWAY: i32 = 60;

fn away(w: &World, person: PersonId, on: Date) -> bool {
    w.persons[person.index()].fit_from.days() - on.days() > AWAY
}

impl Member {
    /// By position, the best first.
    fn order(&self) -> (usize, Reverse<i32>, PersonId) {
        (self.position as usize, Reverse(self.here), self.person)
    }
}

/// Players a match needs, the bench included.
pub(crate) const MATCH_SQUAD: usize = 18;
/// Players a club that pays too much goes without for a few days, before it signs others for less.
const REPLACED: usize = 3;

/// The senior squad of a club on a day, and its wages.
pub(crate) struct Squad {
    pub club: ClubId,
    pub nation: NationId,
    /// By position, the best first.
    pub members: Vec<Member>,
    /// Weekly wages of the whole club, what others pay for its players on loan taken off.
    pub bill: i64,
    pub budget: i64,
    /// Ability the wage budget pays for, in tenths.
    pub target: i32,
    /// Wages of the club over those of the market, in thousandths.
    pub scale: i64,
    /// Players its formation starts in each position, and those it wants there.
    starters: Shape,
    depth: Shape,
    /// Who it may register, and since when the age of its players counts.
    limits: (Registration, Date),
}

/// A place to fill.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Need {
    pub position: Position,
    /// From 0 to 100.
    pub urgency: i32,
    /// Ability looked for, in tenths, bounds included.
    pub range: (i32, i32),
}

/// Where a player of this level plays in a formation that starts `starters`, and his level there: of the positions
/// it has, the one he knows best. One who knows none of them keeps his own.
fn seat(w: &World, starters: &Shape, person: PersonId, level: i32) -> (Position, i32) {
    let p = &w.persons[person.index()];
    let own = p.best_position();
    let known = (Position::ALL.into_iter())
        .filter(|&at| starters[at as usize] > 0 && p.positions[at as usize] > 0)
        .max_by_key(|&at| (p.positions[at as usize], at == own, Reverse(at as usize)));
    let Some(at) = known else {
        return (own, level);
    };
    let rules = &w.rules.matches;
    let suited = rules.positions.level(&p.attrs, at) - rules.positions.level(&p.attrs, own);
    let kept = familiarity_factor(p.positions[at as usize], rules);
    (at, ((level + suited) as f32 * kept) as i32)
}

/// Whether its nation has other limits for the reserve teams, and a club is one.
fn is_limited_reserve(w: &World, club: ClubId, nation: NationId) -> bool {
    w.clubs[club.index()].parent.is_some() && profile(w, nation).registration().reserves.is_some()
}

/// Who a club may register on a day, and the day the age of its players is theirs: that day, or the first one of the
/// season in a reserve team with its own limits.
pub(super) fn limits(w: &World, club: ClubId, nation: NationId, on: Date) -> (Registration, Date) {
    let rules = profile(w, nation).registration();
    match rules
        .reserves
        .filter(|_| is_limited_reserve(w, club, nation))
    {
        Some(own) => {
            let limits = Registration {
                squad: own.over,
                free_age: own.free_age,
                foreigners: own.over,
                ..rules
            };
            (limits, season_start(w, nation, on))
        }
        None => (rules, on),
    }
}

/// Whether a player takes one of the places of a club: old enough, and foreign or not.
fn registration(
    w: &World,
    person: PersonId,
    nation: NationId,
    (rules, on): (Registration, Date),
) -> (bool, bool) {
    let p = &w.persons[person.index()];
    let counts = p.birth.age_on(on) > i32::from(rules.free_age);
    (counts, counts && p.nation != nation)
}

impl Squad {
    pub fn new(w: &World, club: ClubId, on: Date) -> Squad {
        let rules = &w.rules.market;
        let senior = w.senior_team(club);
        let nation = w.nation_of_team(senior);
        let system = &w.rules.tactics.formations[w.system_of(club, on)];
        let (starters, depth) = (system.places(), system.squad(rules.keepers, rules.outfield));
        let limits = limits(w, club, nation, on);
        let mut members = Vec::with_capacity(32);
        let (mut players, mut others) = (0, 0);
        for &team in w.teams_of_club(club) {
            for &id in w.contracts_of_team(team) {
                let c = &w.contracts[id.index()];
                if !(c.start..=c.end).contains(&on) {
                    continue;
                }
                let p = &w.persons[c.person.index()];
                let borrowed = c.kind == ContractKind::Loan;
                let lent = (!borrowed).then(|| w.loan_of(c.person, on)).flatten();
                let paid = lent.map_or(0, |l| i64::from(w.contracts[l.index()].weekly_wage));
                let cost = i64::from(c.weekly_wage) - paid;
                if team != senior || !p.is_player() {
                    others += cost;
                    continue;
                }
                players += cost;
                if lent.is_none() {
                    let (registered, foreign) = registration(w, c.person, nation, limits);
                    let (position, here) = seat(w, &starters, c.person, p.ability(&w.rules));
                    members.push(Member {
                        person: c.person,
                        contract: id,
                        position,
                        ability: p.ability(&w.rules),
                        here,
                        borrowed,
                        registered,
                        foreign,
                        away: away(w, c.person, on),
                    });
                }
            }
        }
        members.sort_unstable_by_key(Member::order);
        let budget = w.account(club).wage_budget;
        let wanted = rules.full_squad() as i64;
        let target = rules.level_paid((budget - others).max(0) / wanted);
        let paid: i64 = (members.iter())
            .map(|m| rules.wage.at(i64::from(m.ability)))
            .sum();
        let missing = (wanted - members.len() as i64).max(0) * rules.mean_wage(target);
        Squad {
            club,
            nation,
            members,
            bill: players + others,
            budget,
            target: target as i32,
            scale: ((budget - others) * 1_000 / (paid + missing).max(1)).clamp(600, 1_500),
            starters,
            depth,
            limits,
        }
    }

    pub fn limits(&self) -> Registration {
        self.limits.0
    }

    pub fn at(&self, position: Position) -> &[Member] {
        let first = (self.members).partition_point(|m| (m.position as usize) < position as usize);
        let rest = &self.members[first..];
        &rest[..rest.partition_point(|m| m.position == position)]
    }

    /// What a player is with so many better than him in a position.
    fn standing(&self, position: Position, better: usize) -> Status {
        if better < self.starters[position as usize].into() {
            Status::Key
        } else if better < self.depth[position as usize].into() {
            Status::Rotation
        } else {
            Status::Surplus
        }
    }

    /// Status of a player of this level among the others who play where he would.
    pub fn place(&self, w: &World, person: PersonId, level: i32) -> Status {
        let (position, here) = seat(w, &self.starters, person, level);
        let others = self.at(position).iter().filter(|m| m.person != person);
        self.standing(position, others.filter(|m| m.here >= here).count())
    }

    /// Whether the club has fewer players than it wants where this one would play.
    pub fn lacks(&self, w: &World, person: PersonId) -> bool {
        let (position, _) = seat(w, &self.starters, person, 0);
        self.at(position).len() < self.depth[position as usize].into()
    }

    /// Seasons it offers a player at most, from `start` on: a reserve team, those before he is too old for it.
    pub fn longest(&self, w: &World, person: PersonId, start: Date) -> i32 {
        let most = w.rules.market.years_by_level.at(i64::from(self.target)) as i32;
        if !is_limited_reserve(w, self.club, self.nation) {
            return most;
        }
        let (rules, on) = limits(w, self.club, self.nation, start);
        let young = i32::from(rules.free_age) - w.persons[person.index()].birth.age_on(on) + 1;
        if young > 0 { most.min(young) } else { most }
    }

    /// Whether a reserve team with its own limits has no place for a player who is too old for it.
    pub fn outgrown(&self, w: &World, person: PersonId, on: Date) -> bool {
        is_limited_reserve(w, self.club, self.nation) && !self.can_register(w, person, on)
    }

    /// One more player signs for `wage`.
    pub fn add(&mut self, w: &World, person: PersonId, contract: ContractId, wage: i64, on: Date) {
        let p = &w.persons[person.index()];
        let (registered, foreign) = registration(w, person, self.nation, self.limits);
        let (position, here) = seat(w, &self.starters, person, p.ability(&w.rules));
        let m = Member {
            person,
            contract,
            position,
            ability: p.ability(&w.rules),
            here,
            borrowed: false,
            registered,
            foreign,
            away: away(w, person, on),
        };
        let at = self.members.partition_point(|o| o.order() < m.order());
        self.members.insert(at, m);
        self.bill += wage;
    }

    /// Status of one of its players; `None` if he is not in the senior squad.
    pub fn status(&self, person: PersonId) -> Option<Status> {
        let m = self.members.iter().find(|m| m.person == person)?;
        // equals keep the order of the list
        let before = (self.at(m.position).iter()).position(|o| o.person == person)?;
        Some(self.standing(m.position, before))
    }

    /// Whether the club can do without one of its players until it finds another.
    pub fn can_spare(&self, w: &World, member: &Member) -> bool {
        let at = member.position;
        let least = self.starters[at as usize] + u8::from(at == Position::Goalkeeper);
        // a club that pays too much sells first: it has nothing left to sign anyone with
        let few = if self.overspends() {
            MATCH_SQUAD - REPLACED
        } else {
            w.rules.market.squad[0].into()
        };
        self.members.len() > few && self.at(at).len() > least.into()
    }

    /// Whether it pays more than its budget.
    pub fn overspends(&self) -> bool {
        self.bill > self.budget
    }

    /// Whether it pays too much, and he is one of those who cost it more than it can afford: too good for its
    /// budget, or on more than it pays at his level.
    pub fn too_dear(&self, w: &World, member: &Member) -> bool {
        let wage = i64::from(w.contracts[member.contract.index()].weekly_wage);
        self.overspends()
            && !member.borrowed
            && (member.ability > self.target || wage > self.wage(w, member.ability))
    }

    /// Mean ability, in tenths.
    pub fn level(&self) -> i32 {
        let all: i32 = self.members.iter().map(|m| m.ability).sum();
        all / (self.members.len() as i32).max(1)
    }

    /// Whether it cannot fill a match sheet: no keeper, or too short a bench.
    pub fn lacks_players(&self) -> bool {
        self.at(Position::Goalkeeper).is_empty() || self.members.len() < MATCH_SQUAD
    }

    /// The most it can still pay a week: a little more than its budget when it lacks players, and
    /// always enough for the keeper or the bench a match cannot do without.
    pub fn room(&self, w: &World) -> i64 {
        let short = self.members.len() < usize::from(w.rules.market.squad[0]);
        let budget = if short {
            self.budget * 21 / 20
        } else {
            self.budget
        };
        let least = if self.lacks_players() {
            self.wage(w, self.target)
        } else {
            i64::MIN
        };
        (budget - self.bill).max(least)
    }

    /// The most it offers one more player: it keeps enough to fill the other places with the least of them.
    pub fn offer(&self, w: &World) -> i64 {
        let rules = &w.rules.market;
        let (room, least) = (
            self.room(w),
            self.wage(w, self.target - i32::from(rules.spread)),
        );
        let others = rules.full_squad().saturating_sub(self.members.len() + 1);
        (room - others as i64 * least).max(room.min(least))
    }

    /// Weekly wage the club pays a player of this ability.
    pub fn wage(&self, w: &World, ability: i32) -> i64 {
        let rules = &w.rules.market;
        let usual = rules.wage.at(i64::from(ability)) * self.scale / 1_000;
        usual.min(share(self.budget, rules.top_wage))
    }

    /// Whether one more player fits in the squad and in the lists of the competition.
    pub fn can_register(&self, w: &World, person: PersonId, on: Date) -> bool {
        let limits = limits(w, self.club, self.nation, on);
        let rules = limits.0;
        let (counts, foreign) = registration(w, person, self.nation, limits);
        let count = |f: fn(&Member) -> bool| self.members.iter().filter(|m| f(m)).count();
        self.members.len() < usize::from(w.rules.market.squad[1])
            && (!counts || count(|m| m.registered) < usize::from(rules.squad))
            && (!foreign || count(|m| m.foreign) < usize::from(rules.foreigners))
    }

    /// The places to fill, the most urgent first.
    pub fn needs(&self, w: &World) -> Vec<Need> {
        let rules = &w.rules.market;
        // a squad of the right size only looks for clearly better players
        let full = self.members.len() >= rules.full_squad();
        let step = if full { 8 } else { 4 };
        // the best it can pay: more than its usual level when it has wages to spare
        let within = rules.wage.reach(self.offer(w) * 1_000 / self.scale.max(1));
        let best = self.target.max(within as i32);
        let mut needs: Vec<Need> = (Position::ALL.into_iter())
            .filter(|at| self.starters[*at as usize] > 0)
            .filter_map(|position| {
                let have: Vec<&Member> = self.at(position).iter().filter(|m| !m.away).collect();
                let first = usize::from(self.starters[position as usize]);
                let depth = usize::from(self.depth[position as usize]);
                if have.len() < if full { first } else { depth } {
                    let level = if have.len() < first {
                        self.target
                    } else {
                        self.target - 8
                    };
                    let missing = (depth - have.len()) as i32;
                    return Some(Need {
                        position,
                        urgency: (55 + 15 * missing).min(100),
                        range: (level - 12, level + 20),
                    });
                }
                // every place is taken: a better starter, if the budget pays for one
                let weakest = have[first - 1].here;
                let gap = best + 8 - weakest;
                (gap >= step).then_some(Need {
                    position,
                    urgency: (15 + gap).min(50),
                    range: (weakest + step, best + 20),
                })
            })
            .collect();
        needs.sort_by_key(|n| Reverse(n.urgency));
        needs
    }
}

/// Players of a club's academy on a day.
pub(crate) fn academy(w: &World, club: ClubId, on: Date) -> usize {
    w.squad_at(w.team_of_kind(club, TeamKind::Under19), on)
        .count()
}
