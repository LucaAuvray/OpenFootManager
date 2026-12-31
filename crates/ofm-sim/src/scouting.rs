//! What a club knows of a player. Its own hold no secret; of the others it only has an estimate, never exact, better
//! when they play near by, when they are famous or when its scouts went to see them.

use std::cmp::Reverse;
use std::mem;

use ofm_core::{Date, Rng, Stream, Weekday, mix64};
use ofm_rules::{Attr, ELEVEN, ScoutingRules};
use ofm_world::{
    Brief, ClubId, CompetitionId, EditionId, FixtureId, Job, MatchSheet, Mission, NationId, Person,
    PersonId, Report, TeamKind, World, share,
};

use crate::development::outlook;
use crate::life::{Reaction, Refusal, club_of};
use crate::market::round_amount;
use crate::training::{OLD_DAYS, staff};

/// Weeks a mission lasts at most.
const LONGEST: u8 = 52;

/// What a club makes of a player: the truth is never further than the margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Judgement {
    /// Thousandths of what there is to know.
    pub known: i64,
    /// Tenths of a level; 0 for a player of the club only.
    pub margin: i32,
    pub level: i32,
    pub potential: i32,
    /// Margin of the potential.
    pub reach: i32,
    /// Which way, and how far, the club is wrong on the whole: from -1 000 to 1 000 of the margin.
    bias: i32,
    key: u64,
}

/// A club that looks at players; `None` for someone without a club.
pub struct Judge<'a> {
    w: &'a World,
    club: Option<ClubId>,
    league: Option<EditionId>,
    nation: Option<NationId>,
    reports: &'a [Report],
    /// Learnt from what a club of the computer does before an offer.
    checked: i64,
}

/// More often near the middle than near the ends.
fn drawn(a: i32, b: i32) -> i32 {
    (a + b) / 2
}

/// Thousandths of the margin, either way.
fn error(rng: &mut Rng) -> i32 {
    drawn(rng.range(-1_000, 1_000), rng.range(-1_000, 1_000))
}

/// What a report still teaches on a day.
pub(crate) fn worth(rules: &ScoutingRules, r: &Report, on: Date) -> i64 {
    let days = i64::from(on.days() - r.on.days());
    share(r.learnt.into(), rules.fade.at(days))
}

impl<'a> Judge<'a> {
    pub fn new(w: &'a World, club: Option<ClubId>) -> Judge<'a> {
        let team = club.map(|c| w.senior_team(c));
        let manager = club.and_then(|c| w.manager_of(c));
        Judge {
            w,
            club,
            league: team.and_then(|t| w.league_at(t, w.meta.today)),
            nation: team.map(|t| w.nation_of_team(t)),
            reports: manager.map_or(&[], |m| &w.managers[m].reports),
            checked: 0,
        }
    }

    /// The same before an offer of a club of the computer, whose scouts went to see the player.
    pub(crate) fn before_an_offer(w: &'a World, club: ClubId) -> Judge<'a> {
        let rules = &w.rules.scouting;
        let lesson = rules.lesson(staff(w, club)[Job::HeadScout as usize], 1_000);
        let checked = (0..rules.checks).fold(0, |known, _| ScoutingRules::both(known, lesson));
        Judge {
            checked,
            ..Judge::new(w, Some(club))
        }
    }

    /// Known without sending anyone, in thousandths.
    fn at_a_glance(&self, person: PersonId) -> i64 {
        let (w, rules, today) = (self.w, &self.w.rules.scouting, self.w.meta.today);
        let p = &w.persons[person.index()];
        let contract = (w.loan_of(person, today)).or_else(|| w.owner_contract(person, today));
        let place = match contract.map(|c| w.contracts[c.index()].team) {
            None => rules.free,
            Some(team) => {
                let senior = w.senior_team(w.teams[team.index()].club());
                let near = self.nation == Some(w.nation_of_team(senior));
                let place = if near && self.league == w.league_at(senior, today) {
                    rules.division
                } else if near {
                    rules.nation
                } else {
                    rules.abroad
                };
                match w.teams[team.index()].kind {
                    TeamKind::Under19 => share(place.into(), rules.academy) as u16,
                    _ => place,
                }
            }
        };
        let left = (w.contracts_of_person(person).iter())
            .filter(|c| self.club == Some(w.club_of(**c)))
            .map(|c| today.days() - w.contracts[c.index()].end.days())
            .filter(|days| *days > 0)
            .min();
        let former = left.map_or(0, |days| rules.former.at(days.into()));
        (rules.fame.at(p.reputation.into()))
            .max(place.into())
            .max(former)
    }

    fn report(&self, person: PersonId) -> Option<&'a Report> {
        let found = self.reports.binary_search_by_key(&person, |r| r.person);
        found.ok().map(|i| &self.reports[i])
    }

    /// He is at the club, or on loan from it.
    fn owns(&self, person: PersonId) -> bool {
        let (w, today) = (self.w, self.w.meta.today);
        self.club.is_some()
            && (w.contracts_at(person, today)).any(|c| self.club == Some(w.club_of(c)))
    }

    /// The margin on a player of another club, how much of him is known, and what draws the errors.
    fn doubt(&self, person: PersonId) -> (i64, i64, Rng) {
        let (w, rules) = (self.w, &self.w.rules.scouting);
        let report = (self.report(person)).map_or(0, |r| worth(rules, r, w.meta.today));
        let known = ScoutingRules::both(self.at_a_glance(person), report.max(self.checked));
        // no club is wrong in the same way
        let club = self.club.map_or(w.clubs.len(), |c| c.index()) as u64;
        let key = club << 32 | u64::from(person.0);
        let rng = Rng::substream(w.meta.seed, Stream::Scouting, key);
        (rules.margin.at(known), known, rng)
    }

    /// The level alone, for those who look at many players: the same as in `of`.
    pub fn level(&self, person: PersonId) -> i32 {
        let ability = self.w.persons[person.index()].ability(&self.w.rules);
        if self.owns(person) {
            return ability;
        }
        let (margin, _, mut rng) = self.doubt(person);
        judged(ability, margin as i32, error(&mut rng))
    }

    pub fn of(&self, person: PersonId) -> Judgement {
        let (w, rules, today) = (self.w, &self.w.rules.scouting, self.w.meta.today);
        let ability = w.persons[person.index()].ability(&w.rules);
        let hope = outlook(w, person, today);
        if self.owns(person) {
            return Judgement {
                known: 1_000,
                margin: 0,
                level: ability,
                potential: hope,
                reach: 0,
                bias: 0,
                key: 0,
            };
        }
        let (margin, known, mut rng) = self.doubt(person);
        let reach = share(margin, rules.potential) as i32;
        let (bias, hopes) = (error(&mut rng), error(&mut rng));
        let margin = margin as i32;
        let level = judged(ability, margin, bias);
        Judgement {
            known,
            margin,
            level,
            potential: judged(hope, reach, hopes).max(level),
            reach,
            bias,
            key: rng.next_u64(),
        }
    }
}

impl Judgement {
    /// Of an attribute: the least and the most it may be.
    pub fn attr(&self, p: &Person, a: Attr) -> (u8, u8) {
        let truth = i32::from(p.attr(a));
        if self.margin == 0 {
            return (truth as u8, truth as u8);
        }
        // mostly wrong as on the whole, and a little on each
        let own = mix64(self.key ^ a as u64);
        let own = drawn((own % 2_001) as i32, (own >> 32) as i32 % 2_001) - 1_000;
        let guess = truth * 10 + self.margin * (3 * self.bias + 2 * own) / 5_000;
        let low = (guess - self.margin).div_euclid(10);
        let high = -(-guess - self.margin).div_euclid(10);
        (low.clamp(1, 20) as u8, high.clamp(1, 20) as u8)
    }

    /// Money that is not told to the club, such as his wage: wrong by a hundredth for each tenth of a
    /// level.
    pub fn amount(&self, truth: i64) -> i64 {
        if self.margin == 0 {
            return truth;
        }
        let part = 1_000 + i64::from(self.margin) * 10 * i64::from(self.bias) / 1_000;
        round_amount(truth * part / 1_000).max(1)
    }

    /// Of his level, in tenths.
    pub fn range(&self) -> (i32, i32) {
        around(self.level, self.margin)
    }

    /// Of what he may become, in tenths.
    pub fn hopes(&self) -> (i32, i32) {
        around(self.potential, self.reach)
    }
}

/// The scouts of a manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Means {
    pub scouts: usize,
    /// Those on a mission.
    pub away: usize,
    /// Players the others can follow.
    pub places: usize,
}

pub fn means(w: &World, manager: usize, club: ClubId) -> Means {
    let rules = &w.rules.scouting;
    let scouts = rules.recruiters.at(w.clubs[club.index()].reputation.into()) as usize;
    let away = w.managers[manager].missions.iter();
    let away = away.filter(|s| s.back.is_none()).count();
    Means {
        scouts,
        away,
        places: scouts.saturating_sub(away) * usize::from(rules.matches),
    }
}

/// The edition under way of a competition, or the last one.
pub(crate) fn latest(w: &World, competition: CompetitionId) -> Option<EditionId> {
    let row = w.editions.iter().rposition(|e| {
        e.competition == competition && w.seasons[e.season.index()].start <= w.meta.today
    });
    row.map(EditionId::from_index)
}

/// Whether there is something to learn of him: a player of another club, or of none.
fn stranger(w: &World, club: ClubId, person: PersonId) -> bool {
    (w.persons.get(person.index())).is_some_and(|p| p.is_player())
        && !(w.contracts_at(person, w.meta.today)).any(|c| w.club_of(c) == club)
}

pub(crate) fn follow(
    w: &mut World,
    manager: usize,
    club: ClubId,
    person: PersonId,
) -> Result<Reaction, Refusal> {
    if !stranger(w, club, person) {
        return Err(Refusal::NoOneToFollow);
    }
    let followed = &w.managers[manager].followed;
    if followed.contains(&person) {
        return Err(Refusal::Followed);
    }
    if followed.len() >= means(w, manager, club).places {
        return Err(Refusal::NoScout);
    }
    w.managers[manager].followed.push(person);
    Ok(Reaction::Noted)
}

pub(crate) fn send(
    w: &mut World,
    manager: usize,
    club: ClubId,
    brief: Brief,
) -> Result<Reaction, Refusal> {
    let known = brief.competition.index() < w.competitions.len();
    if !known || !(1..=LONGEST).contains(&brief.weeks) {
        return Err(Refusal::BadBrief);
    }
    let (now, followed) = (means(w, manager, club), w.managers[manager].followed.len());
    let left = now.places.checked_sub(w.rules.scouting.matches.into());
    if left.is_none_or(|places| followed > places) {
        return Err(Refusal::NoScout);
    }
    w.managers[manager].missions.push(Mission {
        brief,
        since: w.meta.today,
        left: brief.weeks,
        found: 0,
        best: None,
        back: None,
    });
    Ok(Reaction::Noted)
}

pub(crate) fn recall(w: &mut World, manager: usize, number: u8) -> Result<Reaction, Refusal> {
    let missions = &mut w.managers[manager].missions;
    let mut away = (0..missions.len()).filter(|i| missions[*i].back.is_none());
    let row = away.nth(number.into()).ok_or(Refusal::NoMission)?;
    missions.remove(row);
    Ok(Reaction::Noted)
}

/// Someone seen in a match, and how well, in thousandths.
struct Seen {
    person: PersonId,
    fixture: FixtureId,
    share: i64,
}

/// How much of a match a player played: nothing for a substitute who stayed on the bench.
fn appearance(w: &World, sheet: &MatchSheet, person: PersonId) -> Option<i64> {
    let day = w.fixtures[sheet.fixture.index()].date;
    let mut places = (sheet.teams.iter()).map(|t| t.players().iter().position(|p| *p == person));
    match places.find_map(|p| p)? {
        ..ELEVEN => Some(1_000),
        _ if w.persons[person.index()].played_on >= day => Some(w.rules.scouting.bench.into()),
        _ => None,
    }
}

/// The matches among these played since `first`, whose sheets are kept.
fn lately<'a>(
    w: &'a World,
    fixtures: impl Iterator<Item = &'a FixtureId>,
    first: Date,
) -> Vec<&'a MatchSheet> {
    let recent = fixtures.filter(|f| {
        let f = &w.fixtures[f.index()];
        f.score.is_some() && f.date >= first
    });
    recent.filter_map(|f| w.sheet_of(*f)).collect()
}

/// What the match of the week of a player followed shows, the best of them if he played several.
fn this_week(w: &World, person: PersonId, first: Date) -> Option<Seen> {
    let club = w.club_on(person, w.meta.today)?;
    let fixtures = w.fixtures_of_team(w.senior_team(club)).iter().rev();
    let fixtures =
        fixtures.take_while(|f| first.days() - w.fixtures[f.index()].date.days() < OLD_DAYS);
    let all = lately(w, fixtures, first);
    let seen = all.iter().filter_map(|s| {
        Some(Seen {
            person,
            fixture: s.fixture,
            share: appearance(w, s, person)?,
        })
    });
    seen.max_by_key(|s| (s.share, s.fixture))
}

/// What a scout away saw this week; `None` when nobody played.
fn searched(w: &World, club: ClubId, brief: &Brief, salt: u64, first: Date) -> Option<Vec<Seen>> {
    let (rules, today) = (&w.rules.scouting, w.meta.today);
    let edition = latest(w, brief.competition)?;
    let mut matches = lately(w, w.fixtures_of(edition).iter(), first);
    if matches.is_empty() {
        return None;
    }
    matches.sort_by_key(|s| mix64(mix64(w.meta.seed ^ salt) ^ u64::from(s.fixture.0)));
    matches.truncate(rules.matches.into());
    let wanted = |person: &PersonId| {
        let p = &w.persons[person.index()];
        (brief.position).is_none_or(|at| p.best_position() == at)
            && (brief.age).is_none_or(|age| p.birth.age_on(today) <= age.into())
            && stranger(w, club, *person)
    };
    let mut out = Vec::new();
    for sheet in matches {
        let players = sheet.teams.iter().flat_map(|t| t.players()).copied();
        let there: Vec<(PersonId, i64)> = players
            .filter(wanted)
            .filter_map(|p| Some((p, appearance(w, sheet, p)?)))
            .collect();
        let attention = (i64::from(rules.focus) * 1_000 / there.len().max(1) as i64).min(1_000);
        out.extend(there.into_iter().map(|(person, played)| Seen {
            person,
            fixture: sheet.fixture,
            share: share(played, attention),
        }));
    }
    Some(out)
}

/// What the scouts of the humans learnt from the matches of the week: every Monday, once those of
/// the day are played.
pub(crate) fn week(w: &mut World) {
    if w.meta.today.weekday() != Weekday::Mon {
        return;
    }
    for manager in 0..w.managers.len() {
        if let Some(club) = club_of(w, manager) {
            let now = means(w, manager, club);
            let m = &mut w.managers[manager];
            let mut notes = Notes {
                reports: mem::take(&mut m.reports),
                followed: mem::take(&mut m.followed),
                missions: mem::take(&mut m.missions),
            };
            learn(w, club, now, &mut notes);
            let m = &mut w.managers[manager];
            (m.reports, m.followed, m.missions) = (notes.reports, notes.followed, notes.missions);
        }
    }
}

struct Notes {
    reports: Vec<Report>,
    followed: Vec<PersonId>,
    missions: Vec<Mission>,
}

fn learn(w: &World, club: ClubId, now: Means, notes: &mut Notes) {
    let Notes {
        reports,
        followed,
        missions,
    } = notes;
    let (rules, today) = (&w.rules.scouting, w.meta.today);
    let first = today.add_days(-6);
    let skill = staff(w, club)[Job::HeadScout as usize];

    followed.retain(|p| stranger(w, club, *p));
    // a club that lost scouts sees to the first ones
    let mut seen: Vec<Seen> = (followed.iter().take(now.places))
        .filter_map(|p| this_week(w, *p, first))
        .collect();
    let mut met: Vec<Vec<PersonId>> = Vec::new();
    let away = missions.iter_mut().filter(|s| s.back.is_none());
    for (i, mission) in away.enumerate() {
        met.push(Vec::new());
        let salt = u64::from(mission.since.days() as u32) << 8 | i as u64;
        let Some(new) = searched(w, club, &mission.brief, salt, first) else {
            continue;
        };
        let row = met.len() - 1;
        met[row].extend(new.iter().map(|s| s.person));
        met[row].sort_unstable();
        met[row].dedup();
        let known = |p: &&PersonId| {
            let r = reports.binary_search_by_key(*p, |r: &Report| r.person);
            r.is_ok_and(|r| reports[r].on >= mission.since)
        };
        let fresh = met[row].iter().filter(|p| !known(p)).count();
        mission.found = mission.found.saturating_add(fresh as u16);
        seen.extend(new);
        mission.left -= 1;
        mission.back = (mission.left == 0).then_some(today);
    }

    // nobody learns twice from the same match
    seen.sort_by_key(|s| (s.person, s.fixture, Reverse(s.share)));
    seen.dedup_by_key(|s| (s.person, s.fixture));
    for s in seen {
        let lesson = rules.lesson(skill, s.share);
        match reports.binary_search_by_key(&s.person, |r| r.person) {
            Ok(row) => {
                let r = &mut reports[row];
                r.learnt = ScoutingRules::both(worth(rules, r, today), lesson) as u16;
                (r.on, r.seen) = (today, r.seen.saturating_add(1));
            }
            Err(row) => reports.insert(
                row,
                Report {
                    person: s.person,
                    on: today,
                    seen: 1,
                    learnt: lesson as u16,
                    done: None,
                },
            ),
        }
    }
    reports.retain(|r| stranger(w, club, r.person) && worth(rules, r, today) > 0);
    let most = usize::from(rules.kept);
    if reports.len() > most {
        // the oldest go first, then those that say least; never those of the players followed
        reports.sort_by_key(|r| {
            (
                Reverse((followed.contains(&r.person), r.on, r.learnt)),
                r.person,
            )
        });
        reports.truncate(most);
        reports.sort_unstable_by_key(|r| r.person);
    }

    let judge = Judge {
        reports,
        ..Judge::new(w, Some(club))
    };
    let complete: Vec<PersonId> = (reports.iter())
        .filter(|r| r.on == today && r.done.is_none())
        .map(|r| r.person)
        .filter(|p| judge.of(*p).known >= i64::from(rules.complete))
        .collect();
    let gone = i32::from(w.rules.news.days);
    let away = (missions.iter_mut()).filter(|s| s.back.is_none_or(|back| back == today));
    for (mission, met) in away.zip(met) {
        let best = met.into_iter().chain(mission.best);
        let best = best.filter(|p| stranger(w, club, *p));
        mission.best = best.max_by_key(|p| (judge.of(*p).level, Reverse(*p)));
    }
    missions.retain(|s| s.back.is_none_or(|back| today.days() - back.days() <= gone));
    for r in reports.iter_mut().filter(|r| complete.contains(&r.person)) {
        r.done = Some(today);
    }
}

/// An estimate stays on the scale of the levels, in tenths.
fn judged(truth: i32, margin: i32, error: i32) -> i32 {
    (truth + margin * error / 1_000).clamp(10, 200)
}

fn around(middle: i32, margin: i32) -> (i32, i32) {
    ((middle - margin).max(10), (middle + margin).min(200))
}

#[cfg(test)]
mod tests {
    use ofm_rules::{Attr, Position, Story};
    use ofm_world::{Brief, CompetitionId, GenParams, Report, TeamKind, WorldSize};

    use super::*;
    use crate::test_support::rules;
    use crate::{Intent, Reaction, Refusal, Simulation};

    fn world() -> World {
        let params = GenParams {
            nations: 4,
            clubs: 96,
            persons: 96 * ofm_world::generate::PERSONS_PER_CLUB,
            ..GenParams::preset(WorldSize::Standard)
        };
        let mut sim = crate::new_game(&params, rules(), 11).unwrap();
        sim.advance_until(Date::from_ymd(2026, 9, 1).unwrap());
        let mut w = sim.into_world();
        // no stars: only where they play counts
        w.persons.iter_mut().for_each(|p| p.reputation = 0);
        w
    }

    fn players(w: &World) -> impl Iterator<Item = PersonId> {
        let all = (0..w.persons.len()).map(PersonId::from_index);
        all.filter(|p| w.persons[p.index()].is_player())
    }

    /// Mean known of the senior players of the clubs that pass.
    fn mean(w: &World, judge: &Judge, of: impl Fn(ClubId) -> bool) -> i64 {
        let clubs = (0..w.clubs.len())
            .map(ClubId::from_index)
            .filter(|c| of(*c));
        let all: Vec<i64> = clubs
            .flat_map(|c| w.squad_at(w.senior_team(c), w.meta.today))
            .filter(|p| w.persons[p.index()].is_player())
            .map(|p| judge.of(p).known)
            .collect();
        all.iter().sum::<i64>() / all.len() as i64
    }

    #[test]
    fn a_club_knows_its_own_players_and_guesses_the_others() {
        let w = world();
        let club = ClubId(3);
        let (judge, other) = (Judge::new(&w, Some(club)), Judge::new(&w, Some(ClubId(4))));
        let (mut own, mut off, mut differ) = (0, 0, 0);
        for person in players(&w) {
            let (p, j) = (&w.persons[person.index()], judge.of(person));
            assert_eq!(j, judge.of(person), "the same answer twice");
            let (low, high) = j.range();
            assert!(
                (low..=high).contains(&p.ability(&w.rules)),
                "{person:?} {j:?}"
            );
            for a in Attr::ALL {
                let (low, high) = j.attr(p, a);
                assert!(
                    (low..=high).contains(&p.attr(a)) && low >= 1 && high <= 20,
                    "{j:?}"
                );
                assert!(high > low || j.margin == 0 || high == 20 || low == 1);
            }
            // on loan elsewhere or not
            let his = (w.contracts_at(person, w.meta.today)).any(|c| w.club_of(c) == club);
            assert_eq!(j.margin == 0, his, "{person:?} {j:?}");
            own += usize::from(his);
            off += usize::from(j.level != p.ability(&w.rules));
            differ += usize::from(j.level != other.of(person).level);
        }
        assert!(
            own > 40 && off > 3_000 && differ > 3_000,
            "{own} {off} {differ}"
        );
    }

    #[test]
    fn an_estimate_stays_on_the_scale() {
        let mut w = world();
        for p in w.persons.iter_mut().filter(|p| p.is_player()) {
            // as weak as can be, or as good
            p.attrs = [if p.birth.days() % 2 == 0 { 1 } else { 20 }; Attr::COUNT];
        }
        let judge = Judge::new(&w, Some(ClubId(3)));
        for person in (0..w.persons.len()).map(PersonId::from_index) {
            if !w.persons[person.index()].is_player() {
                continue;
            }
            let (seen, ability) = (
                judge.of(person),
                w.persons[person.index()].ability(&w.rules),
            );
            assert!((10..=200).contains(&seen.level) && (10..=200).contains(&seen.potential));
            assert!(
                (seen.range().0..=seen.range().1).contains(&ability),
                "{seen:?}"
            );
            assert_eq!(judge.level(person), seen.level);
        }
    }

    #[test]
    fn the_nearer_a_player_the_better_he_is_known() {
        let w = world();
        let club = ClubId(3);
        let judge = Judge::new(&w, Some(club));
        let team = |c: ClubId| w.senior_team(c);
        let league = |c: ClubId| w.league_at(team(c), w.meta.today);
        let nation = |c: ClubId| w.nation_of_team(team(c));
        let rivals = mean(&w, &judge, |c| c != club && league(c) == league(club));
        let near = mean(&w, &judge, |c| {
            nation(c) == nation(club) && league(c) != league(club)
        });
        let abroad = mean(&w, &judge, |c| nation(c) != nation(club));
        assert!(
            rivals > near + 100 && near > abroad + 100,
            "{rivals} {near} {abroad}"
        );

        // a boy nobody sees play; a star everybody knows
        let boy = w
            .squad_at(w.team_of_kind(ClubId(4), TeamKind::Under19), w.meta.today)
            .next();
        assert!(judge.of(boy.unwrap()).known < near);
        let far = (0..w.clubs.len())
            .map(ClubId::from_index)
            .find(|c| nation(*c) != nation(club));
        let star = w.squad_at(team(far.unwrap()), w.meta.today).next().unwrap();
        let mut w = w.clone();
        w.persons[star.index()].reputation = 9_000;
        let judge = Judge::new(&w, Some(club));
        assert!(judge.of(star).known >= 800);
        // someone without a club only knows the stars
        let nobody = Judge::new(&w, None);
        assert!(nobody.of(star).known >= 800);
        assert!(mean(&w, &nobody, |_| true) < abroad + 100);
    }

    #[test]
    fn reports_teach_and_grow_old_and_a_former_player_is_forgotten() {
        let mut w = world();
        let club = ClubId(3);
        let mut sim = crate::Simulation::new(w);
        sim.take_charge(club, ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        w = sim.into_world();
        let nation = w.nation_of_team(w.senior_team(club));
        let person = players(&w)
            .find(|p| {
                let at = w.club_on(*p, w.meta.today);
                at.is_some_and(|c| w.nation_of_team(w.senior_team(c)) != nation)
            })
            .unwrap();
        let known = |w: &World| Judge::new(w, Some(club)).of(person);
        let before = known(&w);
        let today = w.meta.today;
        let mut learnt = Vec::new();
        for days in [0, 200, 700, 1_500] {
            w.managers[0].reports = vec![Report {
                person,
                on: today.add_days(-days),
                seen: 8,
                learnt: 850,
                done: None,
            }];
            let j = known(&w);
            assert!(
                (j.range().0..=j.range().1).contains(&w.persons[person.index()].ability(&w.rules))
            );
            learnt.push(j.known);
        }
        assert!(
            learnt[0] >= 850 && learnt.is_sorted_by(|a, b| a > b),
            "{learnt:?}"
        );
        assert_eq!(learnt[3], before.known);
        // his neighbour does not read them
        assert_eq!(Judge::new(&w, Some(ClubId(5))).of(person), {
            w.managers[0].reports.clear();
            Judge::new(&w, Some(ClubId(5))).of(person)
        });

        // one of his leaves for another country
        let his = w
            .squad_at(w.senior_team(club), today)
            .find(|p| w.persons[p.index()].is_player());
        let (his, old) = (his.unwrap(), w.owner_contract(his.unwrap(), today).unwrap());
        w.contracts[old.index()].end = today.add_days(-1);
        let left = Judge::new(&w, Some(club)).of(his);
        assert!(left.margin > 0 && left.known >= 900, "{left:?}");
        w.contracts[old.index()].end = today.add_days(-1_200);
        assert!(Judge::new(&w, Some(club)).of(his).known < 400);
    }

    const CLUB: ClubId = ClubId(3);

    /// The coach of a club for a few days, whose scouts may leave.
    fn coached(reputation: u16) -> Simulation {
        let mut w = world();
        w.clubs[CLUB.index()].reputation = reputation;
        let mut sim = Simulation::new(w);
        sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        sim
    }

    /// The league of the first division of another nation, and its players.
    fn far_league(w: &World) -> (CompetitionId, Vec<PersonId>) {
        let nation = w.nation_of_team(w.senior_team(CLUB));
        let club = (0..w.clubs.len()).map(ClubId::from_index);
        let far = { club }
            .find(|c| w.nation_of_team(w.senior_team(*c)) != nation)
            .unwrap();
        let edition = w.league_at(w.senior_team(far), w.meta.today).unwrap();
        let players = (w.teams_in_edition(edition))
            .flat_map(|t| w.squad_at(t, w.meta.today))
            .filter(|p| w.persons[p.index()].is_player())
            .collect();
        (w.editions[edition.index()].competition, players)
    }

    #[test]
    fn a_player_followed_is_learnt_match_after_match() {
        let mut sim = coached(1_000); // one scout
        // nobody is hurt: he plays every match of his club
        let rules = &mut sim.world.rules;
        let hurt = &mut rules.matches.injury;
        (hurt.challenge, hurt.foul, hurt.strain) = (0.0, 0.0, 0.0);
        rules.development.medical.training = 0;
        let w = sim.world();
        let (_, there) = far_league(w);
        let best = |p: &&PersonId| {
            let p = &w.persons[p.index()];
            (p.played_on, p.ability(&w.rules))
        };
        let regular = *there.iter().max_by_key(best).unwrap();
        let boy = players(w)
            .find(|p| {
                let c = w.owner_contract(*p, w.meta.today);
                c.is_some_and(|c| {
                    let team = &w.teams[w.contracts[c.index()].team.index()];
                    team.kind == TeamKind::Under19 && team.club() != CLUB
                })
            })
            .unwrap();
        let own = w
            .squad_at(w.senior_team(CLUB), w.meta.today)
            .collect::<Vec<_>>();
        let mine = *own
            .iter()
            .find(|p| w.persons[p.index()].is_player())
            .unwrap();
        let coach = w.managers[0].person;
        let before = Judge::new(w, Some(CLUB)).of(regular);

        for who in [regular, boy, there[0], there[1]] {
            assert_eq!(
                sim.submit(0, Intent::Follow(who)),
                Ok(Reaction::Noted),
                "{who:?}"
            );
        }
        let mut no = |intent| sim.submit(0, intent).unwrap_err();
        assert_eq!(no(Intent::Follow(regular)), Refusal::Followed);
        assert_eq!(no(Intent::Follow(there[2])), Refusal::NoScout);
        assert_eq!(no(Intent::Unfollow(there[2])), Refusal::NotFollowed);
        for who in [mine, coach, PersonId(u32::MAX)] {
            assert_eq!(no(Intent::Follow(who)), Refusal::NoOneToFollow, "{who:?}");
        }

        let mut told = Vec::new();
        let mut margins = vec![before.margin];
        for _ in 0..12 {
            sim.advance_until(sim.world().meta.today.add_days(7));
            let w = sim.world();
            let j = Judge::new(w, Some(CLUB)).of(regular);
            let (low, high) = j.range();
            assert!((low..=high).contains(&w.persons[regular.index()].ability(&w.rules)));
            margins.push(j.margin);
            told.extend(
                crate::stops(w, CLUB)
                    .into_iter()
                    .filter(|n| n.story == Story::Report),
            );
        }
        let w = sim.world();
        let report = |p| w.managers[0].reports.iter().find(|r| r.person == p);
        let (seen, last) = (report(regular).unwrap(), margins[margins.len() - 1]);
        assert!(seen.seen >= 4 && seen.seen <= 12, "{seen:?}");
        assert!(margins[0] >= 20 && last <= 10, "{margins:?}");
        assert!(report(boy).is_none(), "nobody saw him play");
        // the other clubs learnt nothing
        assert!(Judge::new(w, Some(ClubId(5))).of(regular).margin >= 20);
        assert_eq!(told.len(), usize::from(seen.done.is_some()));

        assert_eq!(
            sim.submit(0, Intent::Unfollow(regular)),
            Ok(Reaction::Noted)
        );
        let seen = sim.world().managers[0].reports.clone();
        sim.advance_until(sim.world().meta.today.add_days(8));
        let still = |all: &[Report]| *all.iter().find(|r| r.person == regular).unwrap();
        assert_eq!(still(&seen), still(&sim.world().managers[0].reports));
        // what his scouts knew stays at the club
        sim.submit(0, Intent::Resign).unwrap();
        let m = &sim.world().managers[0];
        assert!(m.reports.is_empty() && m.followed.is_empty() && m.missions.is_empty());
    }

    #[test]
    fn a_scout_sent_away_comes_back_with_names() {
        let mut sim = coached(4_000); // three scouts
        let (competition, _) = far_league(sim.world());
        let brief = |position, weeks| Brief {
            competition,
            position,
            age: None,
            weeks,
        };
        let keeper = Some(Position::Goalkeeper);
        for bad in [
            brief(None, 0),
            brief(None, 200),
            Brief {
                competition: CompetitionId(u32::MAX),
                ..brief(None, 4)
            },
        ] {
            assert_eq!(
                sim.submit(0, Intent::Scout(bad)),
                Err(Refusal::BadBrief),
                "{bad:?}"
            );
        }
        let mut wide = Simulation::new(sim.world().clone());
        for (sim, what) in [(&mut sim, keeper), (&mut wide, None)] {
            assert_eq!(
                sim.submit(0, Intent::Scout(brief(what, 4))),
                Ok(Reaction::Noted)
            );
        }
        for _ in 0..2 {
            assert_eq!(
                sim.submit(0, Intent::Scout(brief(None, 8))),
                Ok(Reaction::Noted)
            );
        }
        let none = Err(Refusal::NoScout);
        assert_eq!(sim.submit(0, Intent::Scout(brief(None, 8))), none);
        let someone = far_league(sim.world()).1[0];
        assert_eq!(sim.submit(0, Intent::Follow(someone)), none);
        for _ in 0..2 {
            assert_eq!(sim.submit(0, Intent::Recall(1)), Ok(Reaction::Noted));
        }
        for n in [1, 9] {
            assert_eq!(sim.submit(0, Intent::Recall(n)), Err(Refusal::NoMission));
        }
        assert_eq!(sim.submit(0, Intent::Follow(someone)), Ok(Reaction::Noted));
        assert_eq!(
            sim.submit(0, Intent::Unfollow(someone)),
            Ok(Reaction::Noted)
        );

        let mut back = Vec::new();
        for _ in 0..50 {
            sim.advance_day();
            wide.advance_day();
            let all = crate::stops(sim.world(), CLUB);
            back.extend(all.into_iter().filter(|n| n.story == Story::ScoutBack));
        }
        let w = sim.world();
        let keeps = |p: PersonId| w.persons[p.index()].best_position() == Position::Goalkeeper;
        let reports = &w.managers[0].reports;
        assert!(
            reports.len() >= 6 && reports.iter().all(|r| keeps(r.person)),
            "{reports:?}"
        );
        let [news] = back[..] else { panic!("{back:?}") };
        assert_eq!(news.number, reports.len() as i64);
        assert!(news.person.is_some_and(keeps) && news.edition.is_some());
        // looking at everybody, he sees each of them less well
        let of = |w: &World| {
            let all = w.managers[0].reports.clone().into_iter();
            let all: Vec<i64> = all
                .filter(|r| keeps(r.person))
                .map(|r| r.learnt.into())
                .collect();
            all.iter().sum::<i64>() / all.len() as i64
        };
        let found = wide.world().managers[0].reports.len();
        assert!(
            found > 5 * reports.len() && of(wide.world()) * 3 < of(w),
            "{found}"
        );
    }

    #[test]
    fn reports_are_kept_within_reason() {
        let mut w = world();
        w.rules.scouting.kept = 20;
        let mut sim = Simulation::new(w);
        sim.take_charge(CLUB, ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        let (competition, there) = far_league(sim.world());
        let old = there[0];
        let today = sim.world().meta.today;
        sim.world.managers[0].reports.push(Report {
            person: old,
            on: today.add_days(-2_000),
            seen: 5,
            learnt: 900,
            done: None,
        });
        let brief = Brief {
            competition,
            position: None,
            age: Some(23),
            weeks: 4,
        };
        sim.submit(0, Intent::Scout(brief)).unwrap();
        sim.advance_until(today.add_days(30));
        let w = sim.world();
        let reports = &w.managers[0].reports;
        assert_eq!(reports.len(), 20);
        assert!(reports.is_sorted_by(|a, b| a.person < b.person));
        let young = |p: PersonId| w.persons[p.index()].birth.age_on(w.meta.today) <= 24;
        assert!(reports.iter().all(|r| young(r.person) && r.on > today));

        // one of them signs for him: nothing left to guess
        let joined = reports[0].person;
        let contract = w.owner_contract(joined, w.meta.today).unwrap();
        let team = w.senior_team(CLUB);
        sim.world.contracts[contract.index()].team = team;
        sim.world.managers[0].followed.push(joined);
        sim.world.rebuild_indexes();
        sim.advance_until(sim.world().meta.today.add_days(8));
        let m = &sim.world().managers[0];
        assert!(m.followed.is_empty() && m.reports.iter().all(|r| r.person != joined));
    }
}
