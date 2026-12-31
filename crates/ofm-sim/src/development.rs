//! Every four weeks, players grow, level off or decline, each for reasons that can be told.

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{Attr, Family, Position, RuleSet, WeekKind};
use ofm_world::{Change, ClubId, Focus, Job, Person, PersonId, TeamId, TeamKind, World};

use crate::medical::{Character, character, load_at};
use crate::training::{OLD_DAYS, gains, staff, week_of};
use crate::{Simulation, in_parallel};

/// Days between two reviews. They fall on a Monday, away from the days of most matches.
pub(crate) const REVIEW_DAYS: i32 = 28;
const REVIEW_PHASE: i32 = 4;
/// Matches the season before weighs in the playing time of a new one, how many made it, and the
/// days after which it is forgotten.
const SETTLING: i64 = 6;
const FULL_SEASON: i64 = 34;
const LAST_SEASON: i32 = 330;
/// Days after which a last match, its energy and its load no longer matter.
const FORGOTTEN: i32 = 60;
/// How many steps of its way reputation follows ability at each review, and the size of a step.
const REPUTATION_LAG: i32 = 4;
const REPUTATION_STEP: i32 = 40;
/// Players reviewed together by a thread.
const BATCH: usize = 2_048;
/// Units of a point in the sums below.
const POINT: i64 = 1_000_000;

/// The first review on `day` or after it.
pub(crate) fn next_review(day: Date) -> Date {
    day.add_days((REVIEW_PHASE - day.days()).rem_euclid(REVIEW_DAYS))
}

/// What a team brings to its players.
#[derive(Clone, Debug)]
pub(crate) struct Setting {
    /// Training of the last weeks, in thousandths, by family.
    training: [i64; Family::COUNT],
    /// Effect of the staff on each family, in thousandths.
    staff: [i64; Family::COUNT],
    /// What a human has some of his players work on.
    focus: Vec<Focus>,
    /// Mean ability of the squad, in tenths.
    level: i64,
    /// Matches played this season.
    matches: i64,
    /// The academy plays among itself: nothing is known of its matches.
    academy: bool,
}

impl Setting {
    pub(crate) fn of(w: &World, team: TeamId, on: Date) -> Setting {
        let t = &w.teams[team.index()];
        let (senior, academy) = (w.senior_team(t.club()), t.kind == TeamKind::Under19);
        let skills = staff(w, t.club()).map(|s| w.rules.development.factors.staff.at(s));
        let of = |job: Job| skills[job as usize];
        let by_family = |family| match family {
            _ if academy => of(Job::YouthCoach),
            Family::Physical => of(Job::FitnessCoach),
            _ => of(Job::HeadCoach),
        };
        let squad: Vec<i64> = (w.squad_at(team, on))
            .map(|p| &w.persons[p.index()])
            .filter(|p| p.is_player())
            .map(|p| p.ability(&w.rules).into())
            .collect();
        Setting {
            // boys train at the rhythm of their club
            training: gains(w, senior, on),
            staff: Family::ALL.map(by_family),
            focus: (w.manager_of(t.club())).map_or_else(Vec::new, |m| w.managers[m].focus.clone()),
            level: squad.iter().sum::<i64>() / squad.len().max(1) as i64,
            matches: season_so_far(w, team, on).0,
            academy,
        }
    }
}

/// Matches a team has played this season, and what they would weigh today, in hundredths of a match, on
/// a player who had played them all.
pub(crate) fn season_so_far(w: &World, team: TeamId, on: Date) -> (i64, i64) {
    let load = &w.rules.development.load;
    let (mut matches, mut full) = (0, 0);
    let recent = (w.fixtures_of_team(team).iter().rev())
        .map(|f| &w.fixtures[f.index()])
        .take_while(|f| on.days() - f.date.days() < OLD_DAYS);
    for f in recent.filter(|f| f.score.is_some()) {
        // the national season and the continental one may close at different times
        let season = w.editions[f.edition.index()].season;
        matches += i64::from(!w.seasons[season.index()].closed);
        let ago = on.days() - f.date.days();
        if ago <= FORGOTTEN {
            full += i64::from(load.after(100, ago));
        }
    }
    (matches, full)
}

/// Why a player goes up or down: what he had left to gain, what multiplies it, in thousandths,
/// and what comes out of it for each family of attributes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Tenths of a level between his ability and his potential.
    pub room: i64,
    /// Share of it he would make up in a year, all else being usual.
    pub pace: i64,
    pub playing_time: i64,
    pub company: i64,
    pub load: i64,
    pub earnest: i64,
    /// Training, then staff, by family; 1 000 without a club, and `free` is then his handicap.
    pub training: [i64; Family::COUNT],
    pub staff: [i64; Family::COUNT],
    pub free: i64,
    /// Out for long: he does not grow, and his body rusts.
    pub out: bool,
    /// Points each family gains or loses in a year at this rate, in millionths, all its attributes
    /// together.
    pub points: [i64; Family::COUNT],
    /// Tenths of a level gained or lost in a year at this rate.
    pub yearly: i64,
}

/// Months of a body on `on`: the age of the player, moved by his position and his own rhythm.
fn body_age(w: &World, p: &Person, who: &Character, on: Date) -> i64 {
    let months = i64::from(on.days() - p.birth.days()) * 48 / 1_461;
    let position = p.best_position();
    let maturity = w.rules.development.maturity.get(&position);
    months + i64::from(maturity.copied().unwrap_or(0)) + i64::from(who.ahead)
}

/// Share of the minutes a player played this season, in per cent, when his team has played
/// `matches`; until it has played enough, that of the season before counts too.
pub(crate) fn playing_share(w: &World, person: PersonId, on: Date, matches: i64) -> i64 {
    let (mut now, mut before, mut known) = (0, 0, false);
    for row in w.club_seasons_of(person) {
        let season = w.editions[row.edition.index()].season;
        if row.detail.is_some() {
            now += i64::from(row.minutes); // the detail is gone once a season is closed
        } else if on.days() - w.seasons[season.index()].end.days() < LAST_SEASON {
            before += i64::from(row.minutes);
            known = true;
        }
    }
    // no match at all: he was not good enough, or he was still in an academy or without a club
    let known = known
        || (w.contracts_of_person(person).iter()).any(|c| {
            let c = &w.contracts[c.index()];
            on.days() - c.start.days() >= LAST_SEASON
                && w.teams[c.team.index()].kind == TeamKind::Senior
        });
    let before = if known {
        (before * 100 / (FULL_SEASON * 90)).min(100)
    } else {
        50
    };
    (now * 100 + SETTLING * 90 * before) / ((matches + SETTLING) * 90)
}

/// How a player evolves on `on`, in `setting`, or without a club.
pub(crate) fn evolve(w: &World, person: PersonId, on: Date, setting: Option<&Setting>) -> Progress {
    let (p, rules) = (&w.persons[person.index()], &w.rules.development);
    let who = character(w, person);
    let age = body_age(w, p, &who, on);
    let keeper = p.best_position() == Position::Goalkeeper;
    let ability = i64::from(p.ability(&w.rules));
    let away = on.days() - p.played_on.days() > i32::from(rules.medical.long_absence);
    let factors = &rules.factors;
    let mut found = Progress {
        room: (i64::from(p.potential) * 10 - ability).max(0),
        pace: rules.pace.at_months(age),
        playing_time: 1_000,
        company: 1_000,
        load: 1_000,
        earnest: who.earnest,
        training: [1_000; Family::COUNT],
        staff: [1_000; Family::COUNT],
        free: 1_000,
        out: p.fit_from > on,
        points: [0; Family::COUNT],
        yearly: 0,
    };
    match setting {
        Some(s) => {
            if !s.academy {
                let share = playing_share(w, person, on, s.matches);
                found.playing_time = factors.playing_time.at(share);
                found.company = factors.company.at(s.level - ability);
            }
            found.load = (factors.load).at(load_at(p, on, &rules.load).into());
            (found.training, found.staff) = (s.training, s.staff);
            if let Some(f) = s.focus.iter().find(|f| f.person == person) {
                let focus = &rules.training.focus;
                // only the days since the last review count
                let days = i64::from((on.days() - f.since.days()).clamp(0, REVIEW_DAYS));
                for (gain, family) in found.training.iter_mut().zip(Family::ALL) {
                    let own = i64::from(if family == f.family {
                        focus.gain
                    } else {
                        focus.others
                    });
                    *gain = *gain * (1_000 + (own - 1_000) * days / i64::from(REVIEW_DAYS)) / 1_000;
                }
            }
        }
        None => found.free = factors.unattached.into(),
    }
    let mut rate = found.room * found.pace; // thousandths of a tenth, for every attribute
    for factor in [
        found.playing_time,
        found.company,
        found.load,
        found.earnest,
        found.free,
        if found.out { 0 } else { 1_000 },
    ] {
        rate = rate * factor / 1_000;
    }
    let size = |f: Family| f.attrs().len() as i64;
    let share = |f: Family| rules.families.of(f).share.at_months(age);
    let part = |f: Family| w.rules.matches.positions.share(p.best_position(), f);
    // the families of an outfield player share the gain; those of a goalkeeper follow his hands
    let outfield = [Family::Technical, Family::Mental, Family::Physical];
    let (all, weights) = (outfield.iter()).fold((0, 0), |(all, weights), &f| {
        let counts = if keeper { size(f) } else { part(f).0 };
        (all + counts, weights + counts * share(f))
    });
    for (i, family) in Family::ALL.into_iter().enumerate() {
        let own = rules.families.of(family);
        let gain = match (keeper, family) {
            (false, Family::Goalkeeping) => continue,
            (true, Family::Goalkeeping) => rate * size(family),
            _ => rate * all * size(family) * share(family) / weights,
        };
        // a tenth is a tenth of a point of every attribute: rate / 10 000 points each
        let gain = gain * (POINT / 10_000) * found.training[i] / 1_000 * found.staff[i] / 1_000;
        let extra = if found.out {
            0
        } else {
            own.extra.at_months(age) * found.playing_time / 1_000 * found.free / 1_000
        };
        let rust = if found.out && away && family == Family::Physical {
            i64::from(rules.medical.rust)
        } else {
            0
        };
        let aside = (extra - own.loss.at_months(age) - rust) * size(family) * (POINT / 1_000);
        found.points[i] = gain + aside;
    }
    // a point is worth what his position makes of it
    let (level, whole) =
        (Family::ALL.into_iter().zip(found.points)).fold((0, 1), |sum, (f, points)| {
            let (counts, whole) = part(f);
            (sum.0 + points * counts / size(f), whole)
        });
    found.yearly = (level * 10 + whole * POINT / 2 * level.signum()) / (whole * POINT);
    found
}

/// The team a player plays for on `on`: the borrower of a player on loan.
fn team_of(w: &World, person: PersonId, on: Date) -> Option<TeamId> {
    let contract = w
        .loan_of(person, on)
        .or_else(|| w.owner_contract(person, on))?;
    Some(w.contracts[contract.index()].team)
}

/// How a player evolves today, and why.
pub fn progress(w: &World, person: PersonId) -> Progress {
    let on = w.meta.today;
    let setting = team_of(w, person, on).map(|team| Setting::of(w, team, on));
    evolve(w, person, on, setting.as_ref())
}

/// The week a club has, as the player sees it: for the interface.
pub fn training_week(w: &World, club: ClubId) -> WeekKind {
    week_of(w, w.senior_team(club), w.meta.today).0
}

/// Tenths of a level clubs believe a player may reach: his potential, more or less, until he is
/// old enough for everyone to know.
pub fn outlook(w: &World, person: PersonId, on: Date) -> i32 {
    let (p, rules) = (&w.persons[person.index()], &w.rules.development);
    let months = i64::from(on.days() - p.birth.days()) * 48 / 1_461;
    let ability = p.ability(&w.rules);
    let most = rules.misjudged.at_months(months);
    let error = if most > 0 {
        (most * character(w, person).misjudged / 1_000) as i32
    } else {
        0
    };
    (i32::from(p.potential) * 10 + error).clamp(ability, 200.max(ability))
}

/// Draws the points a player gains or loses since the last review, attribute by attribute.
fn draw(w: &World, person: PersonId, on: Date, found: &Progress, out: &mut Vec<Change>) {
    let p = &w.persons[person.index()];
    let key = u64::from(person.0) << 12 | (on.days() / REVIEW_DAYS) as u64 & 0xFFF;
    let mut rng = Rng::substream(w.meta.seed, Stream::Development, key);
    let mut attrs = p.attrs;
    let (positions, at) = (&w.rules.matches.positions, p.best_position());
    for (family, yearly) in Family::ALL.into_iter().zip(found.points) {
        if yearly == 0 {
            continue;
        }
        let expected = yearly.abs() * i64::from(REVIEW_DAYS) / 365;
        // rounded at random: small gains add up without being remembered
        let odd = i64::from(rng.below(POINT as u32)) < expected % POINT;
        let fragile = &w.rules.development.families.of(family).fragile;
        let weight = |a: Attr| u32::from(fragile.get(&a).copied().unwrap_or(1));
        for _ in 0..expected / POINT + i64::from(odd) {
            let list = family.attrs();
            let (attr, by) = if yearly > 0 {
                // training mends what is weakest for his position: the further behind of two attributes drawn
                let (a, b) = (*rng.pick(list), *rng.pick(list));
                let ahead = |a: Attr| i32::from(attrs[a as usize]) * 1_000 - positions.apart(at, a);
                (if ahead(b) < ahead(a) { b } else { a }, 1)
            } else {
                let mut left = rng.below(list.iter().map(|&a| weight(a)).sum());
                let mut found = list[0];
                for &a in list {
                    found = a;
                    if left < weight(a) {
                        break;
                    }
                    left -= weight(a);
                }
                (found, -1)
            };
            let value = &mut attrs[attr as usize];
            let next = value.saturating_add_signed(by);
            if (1..=20).contains(&next) {
                *value = next;
                out.push(Change {
                    on,
                    person,
                    attr,
                    by,
                });
            }
        }
    }
}

/// The review of the day, after its matches.
pub(crate) fn review(sim: &mut Simulation) {
    let w = &sim.world;
    let on = w.meta.today;
    let settings = in_parallel(
        sim.threads,
        w.teams.len(),
        || (),
        |(), t| {
            let club = w.teams[t].nation().is_none();
            club.then(|| Setting::of(w, TeamId::from_index(t), on))
        },
    );
    let batches = w.persons.len().div_ceil(BATCH);
    let changes = in_parallel(
        sim.threads,
        batches,
        || (),
        |(), b| {
            let mut out = Vec::new();
            for i in b * BATCH..((b + 1) * BATCH).min(w.persons.len()) {
                let person = PersonId::from_index(i);
                if w.persons[i].is_player() {
                    let setting = team_of(w, person, on).and_then(|t| settings[t.index()].as_ref());
                    let found = evolve(w, person, on, setting);
                    draw(w, person, on, &found, &mut out);
                }
            }
            out
        },
    );
    let w = &mut sim.world;
    let mut on_sheets = vec![false; w.persons.len()];
    for p in w
        .sheets
        .iter()
        .flat_map(|s| &s.teams)
        .flat_map(|t| t.players())
    {
        on_sheets[p.index()] = true;
    }
    for c in changes.into_iter().flatten() {
        let value = &mut w.persons[c.person.index()].attrs[c.attr as usize];
        *value = value.saturating_add_signed(c.by);
        if on_sheets[c.person.index()] {
            w.changes.push(c);
        }
    }
    let World { persons, rules, .. } = w;
    for p in persons.iter_mut().filter(|p| p.is_player()) {
        settle(p, rules, on);
    }
    sim.scouts = None;
}

/// Reputation follows ability, and what no longer matters is forgotten: it takes no room.
fn settle(p: &mut Person, rules: &RuleSet, on: Date) {
    let relapse = i32::from(rules.development.medical.relapse_days);
    let gap = (i32::from(p.deserved_reputation(rules)) - i32::from(p.reputation)) / REPUTATION_STEP;
    let step = gap.signum() * (gap.abs() + REPUTATION_LAG - 1) / REPUTATION_LAG;
    p.reputation = (i32::from(p.reputation) + step * REPUTATION_STEP) as u16;
    if on.days() - p.played_on.days() > FORGOTTEN {
        (p.energy, p.load, p.played_on) = (1_000, 0, Date::default());
    }
    if on.days() - p.fit_from.days() > relapse {
        (p.ailment, p.fit_from) = (0, Date::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{demo, rules};
    use crate::{new_game, replay};
    use ofm_core::Weekday;
    use ofm_world::{Fixture, FixtureId, GenParams, WorldSize};

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    /// A senior outfield player of this age on `on`, with `room` tenths to gain.
    fn aged(w: &mut World, years: i32, on: Date) -> PersonId {
        let id = (w.squad_at(TeamId(0), w.meta.today))
            .find(|p| w.persons[p.index()].best_position() == Position::FullBack)
            .unwrap();
        let p = &mut w.persons[id.index()];
        p.birth = on.add_days(-years * 1_461 / 4 - 180);
        p.attrs = [10; Attr::COUNT];
        p.potential = 15;
        id
    }

    fn usual() -> Setting {
        Setting {
            training: [1_000; Family::COUNT],
            staff: [1_000; Family::COUNT],
            focus: Vec::new(),
            level: 100,
            matches: 0,
            academy: false,
        }
    }

    #[test]
    fn work_on_his_own_moves_a_players_gains_from_a_family_to_the_others() {
        let mut w = demo();
        let club = ClubId(0);
        let today = w.meta.today;
        let him = (w.squad_at(w.senior_team(club), today))
            .find(|p| {
                let p = &w.persons[p.index()];
                p.is_player() && p.best_position() != Position::Goalkeeper
            })
            .unwrap();
        let before = progress(&w, him).training;
        let (coach, _) = w.head_coach(club, today).unwrap();
        w.managers.push(ofm_world::Manager::new(coach));
        let mut since = |days: i32| {
            w.managers[0].focus = vec![Focus {
                person: him,
                family: Family::Physical,
                since: today.add_days(-days),
            }];
            progress(&w, him).training
        };
        assert_eq!(since(0), before);
        let (half, full) = (since(14), since(60));
        let physical = Family::Physical as usize;
        assert!(before[physical] < half[physical] && half[physical] < full[physical]);
        assert!(before[0] > half[0] && half[0] > full[0]);
        assert_eq!(full[physical], before[physical] * 1_180 / 1_000);
    }

    #[test]
    fn reviews_are_four_weeks_apart_on_a_monday() {
        let first = next_review(d(2026, 7, 1));
        assert_eq!(first.weekday(), Weekday::Mon);
        assert_eq!(next_review(first), first);
        assert_eq!(next_review(first.add_days(1)), first.add_days(REVIEW_DAYS));
    }

    #[test]
    fn the_young_grow_the_old_decline() {
        let mut w = demo();
        let on = w.meta.today;
        let yearly = |w: &mut World, years| {
            let id = aged(w, years, on);
            evolve(w, id, on, Some(&usual())).yearly
        };
        let ages = [16, 19, 22, 25, 28, 31, 34, 37];
        let found: Vec<i64> = ages.iter().map(|&a| yearly(&mut w, a)).collect();
        println!("{ages:?}\n{found:?}");
        assert!(found[0] > 5 && found[1] > 7 && found[2] > 4, "{found:?}");
        assert!(
            (0..=5).contains(&found[3]) && (-1..=2).contains(&found[4]),
            "{found:?}"
        );
        assert!(found[5] < 0 && found[6] < found[5] && found[7] < found[6]);
    }

    #[test]
    fn each_family_has_its_own_age() {
        let mut w = demo();
        let on = w.meta.today;
        let points = |w: &mut World, years| {
            let id = aged(w, years, on);
            let found = evolve(w, id, on, Some(&usual())).points;
            // a point of each attribute, whatever the size of the family
            std::array::from_fn::<i64, 3, _>(|i| found[i] / Family::ALL[i].attrs().len() as i64)
        };
        let [technical, mental, physical] = points(&mut w, 16);
        assert!(physical > technical && technical > mental && mental > 0);
        let [technical, mental, physical] = points(&mut w, 32);
        assert!(
            physical < technical && technical < mental,
            "le corps part le premier"
        );
        assert!(mental > 0, "l'expérience");
    }

    #[test]
    fn every_reason_counts_in_the_right_direction() {
        let mut w = demo();
        let on = w.meta.today;
        let id = aged(&mut w, 19, on);
        let gain = |w: &World, s: Option<&Setting>| evolve(w, id, on, s).yearly;
        let plain = gain(&w, Some(&usual()));
        assert!(plain > 0);
        // a season without playing: nothing in his record
        let ignored = Setting {
            matches: 30,
            ..usual()
        };
        assert!(gain(&w, Some(&ignored)) * 10 < plain * 7, "le banc");
        let better = |change: fn(&mut Setting)| {
            let mut s = usual();
            change(&mut s);
            gain(&w, Some(&s))
        };
        assert!(better(|s| s.training = [1_300; Family::COUNT]) > plain);
        assert!(better(|s| s.staff = [1_150; Family::COUNT]) > plain);
        assert!(
            better(|s| s.level = 60) < plain,
            "trop fort pour les autres"
        );
        assert!(gain(&w, None) * 2 < plain, "sans club");
        let mut other = w.clone();
        (
            other.persons[id.index()].load,
            other.persons[id.index()].played_on,
        ) = (900, on);
        assert!(gain(&other, Some(&usual())) < plain, "trop de matchs");
        other = w.clone();
        other.persons[id.index()].potential = 10;
        assert_eq!(gain(&other, Some(&usual())), 0, "au bout de son potentiel");
        // out for months: his body goes, nothing else moves
        other = w.clone();
        other.persons[id.index()].fit_from = on.add_days(50);
        let [technical, mental, physical, _] = evolve(&other, id, on, Some(&usual())).points;
        assert!(technical == 0 && mental == 0 && physical < 0);
    }

    #[test]
    fn a_season_starts_from_what_he_played_in_the_last_one() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_until(d(2027, 7, 12));
        let w = &sim.world;
        let on = w.meta.today;
        let squad: Vec<PersonId> = (0..w.clubs.len())
            .flat_map(|c| w.squad_at(w.senior_team(ClubId::from_index(c)), on))
            .filter(|p| w.persons[p.index()].is_player())
            .collect();
        let played = |p: PersonId| -> i64 {
            let rows = w.player_seasons_of(p).iter();
            rows.map(|r| i64::from(w.player_seasons[r.index()].minutes))
                .sum()
        };
        // no match yet this season
        let share = |p: PersonId| playing_share(w, p, on, 0);
        let here = |p: &PersonId| w.contracts_of_person(*p).len() == 1;
        let regular = squad.iter().copied().max_by_key(|&p| played(p)).unwrap();
        assert!(share(regular) > 60, "{}", share(regular));
        let reserve = (squad.iter().copied())
            .find(|&p| played(p) == 0 && here(&p))
            .unwrap();
        assert_eq!(share(reserve), 0);
        // out of the academy: no one knows yet
        let boy = (squad.iter().copied())
            .find(|&p| {
                let (first, last) = {
                    let of = w.contracts_of_person(p);
                    let contract = |i: usize| &w.contracts[of[i].index()];
                    (contract(0), contract(of.len() - 1))
                };
                w.teams[first.team.index()].kind == TeamKind::Under19
                    && on.days() - last.start.days() < 30
                    && played(p) == 0
            })
            .unwrap();
        assert_eq!(share(boy), 50);
        // then the matches of the season count more and more
        let later = |matches| playing_share(w, regular, on, matches);
        assert!(later(5) < share(regular) && later(30) * 5 < share(regular));
        // rows are not in the order of time when he went from one calendar to another
        let mut moved = w.clone();
        let edition = moved.editions[0].clone();
        let mut season = moved.seasons[edition.season.index()].clone();
        season.end = on.add_days(-LAST_SEASON);
        let season = moved.add_season(season);
        let old = moved.add_edition(ofm_world::Edition { season, ..edition });
        let row = moved.open_player_season(regular, TeamId(0), old);
        moved.player_seasons[row.index()].detail = None;
        assert_eq!(playing_share(&moved, regular, on, 0), share(regular));
    }

    #[test]
    fn matches_of_the_season_count_even_after_those_of_a_closed_cup() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_until(d(2026, 11, 1));
        let mut w = sim.into_world();
        let (team, on) = (TeamId(0), w.meta.today);
        let matches = |w: &World| Setting::of(w, team, on).matches;
        let before = matches(&w);
        assert!(before > 5);
        // drawn after the fixtures of the league, in a season that ended before it
        let last = w
            .fixtures_of_team(team)
            .iter()
            .rev()
            .find(|f| w.fixtures[f.index()].score.is_some());
        let last = w.fixtures[last.unwrap().index()].clone();
        let edition = w.editions[last.edition.index()].clone();
        let mut season = w.seasons[edition.season.index()].clone();
        season.closed = true;
        let season = w.add_season(season);
        let edition = w.add_edition(ofm_world::Edition { season, ..edition });
        w.add_fixture(Fixture { edition, ..last });
        assert_eq!(matches(&w), before);
    }

    #[test]
    fn a_goalkeeper_and_a_centre_back_last_longer() {
        let mut w = demo();
        let on = w.meta.today;
        let id = aged(&mut w, 33, on);
        let mut loss = |position: Position| {
            let p = &mut w.persons[id.index()];
            p.positions = [0; Position::COUNT];
            p.positions[position as usize] = 20;
            evolve(&w, id, on, Some(&usual())).yearly
        };
        let (keeper, back, winger) = (
            loss(Position::Goalkeeper),
            loss(Position::CentreBack),
            loss(Position::Winger),
        );
        assert!(
            keeper >= 0 && back < keeper && winger < back,
            "{keeper} {back} {winger}"
        );
    }

    #[test]
    fn a_player_stays_made_for_his_position_and_gains_what_was_announced() {
        let mut w = demo();
        let on = w.meta.today;
        let id = aged(&mut w, 19, on);
        for position in [Position::CentreBack, Position::Winger, Position::Striker] {
            let positions = w.rules.matches.positions.clone();
            let p = &mut w.persons[id.index()];
            p.positions = [0; Position::COUNT];
            p.positions[position as usize] = 20;
            for a in Attr::ALL {
                p.attrs[a as usize] =
                    (8_000 + positions.apart(position, a)).div_euclid(1_000) as u8;
            }
            let ability = p.ability(&w.rules);
            let mut found = evolve(&w, id, on, Some(&usual()));
            // four levels in ten years, spread over the families as they are now
            let scale = 40_000 / 10 / found.yearly.max(1);
            found.points = found.points.map(|points| points * scale / 1_000);
            let mut out = Vec::new();
            for i in 0..130 {
                draw(&w, id, on.add_days(REVIEW_DAYS * i), &found, &mut out);
                for c in out.drain(..) {
                    let value = &mut w.persons[id.index()].attrs[c.attr as usize];
                    *value = value.saturating_add_signed(c.by);
                }
            }
            let p = &w.persons[id.index()];
            let gained = p.ability(&w.rules) - ability;
            assert!((34..=46).contains(&gained), "{position:?} : {gained}");
            for f in [Family::Technical, Family::Mental, Family::Physical] {
                let mut by_need: Vec<Attr> = f.attrs().to_vec();
                by_need.sort_by_key(|&a| positions.needs(position)[a as usize]);
                let mean = |of: &[Attr]| {
                    of.iter().map(|&a| i32::from(p.attr(a))).sum::<i32>() * 10 / of.len() as i32
                };
                let made_for = |of: &[Attr]| {
                    of.iter()
                        .map(|&a| positions.apart(position, a))
                        .sum::<i32>()
                        / of.len() as i32
                };
                let (least, most) = (&by_need[..2], &by_need[by_need.len() - 2..]);
                let (gap, usual) = (mean(most) - mean(least), made_for(most) - made_for(least));
                // at least half of what sets them apart at first
                assert!(gap * 200 >= usual, "{position:?} {f:?} : {gap} {usual}");
            }
        }
    }

    #[test]
    fn points_drawn_come_to_the_expected_sum_and_stay_in_bounds() {
        let mut w = demo();
        let on = w.meta.today;
        let id = aged(&mut w, 19, on);
        let mut found = evolve(&w, id, on, Some(&usual()));
        found.points = [3 * POINT, 0, -8 * POINT, 0];
        let mut out = Vec::new();
        let days = 13 * 400;
        for i in 0..days {
            draw(&w, id, on.add_days(REVIEW_DAYS * i), &found, &mut out);
        }
        let years = f64::from(days * REVIEW_DAYS) / 365.0;
        let sum = |f: Family| -> f64 {
            let of = out.iter().filter(|c| f.attrs().contains(&c.attr));
            of.map(|c| f64::from(c.by)).sum::<f64>() / years
        };
        assert!(
            (2.8..3.2).contains(&sum(Family::Technical)),
            "{}",
            sum(Family::Technical)
        );
        assert!(
            (-8.3..-7.7).contains(&sum(Family::Physical)),
            "{}",
            sum(Family::Physical)
        );
        assert_eq!(sum(Family::Mental), 0.0);
        let lost = |a: Attr| out.iter().filter(|c| c.attr == a).count();
        assert!(
            lost(Attr::Pace) > 2 * lost(Attr::Strength),
            "la vitesse part la première"
        );
        // at the ends of the scale, nothing moves
        for (level, points) in [(20, 300 * POINT), (1, -300 * POINT)] {
            w.persons[id.index()].attrs = [level; Attr::COUNT];
            found.points = [points; Family::COUNT];
            out.clear();
            draw(&w, id, on, &found, &mut out);
            assert!(out.is_empty());
        }
    }

    #[test]
    fn clubs_misjudge_the_young_only() {
        let w = demo();
        let on = w.meta.today;
        let (mut wrong, mut sum, mut young) = (0, 0, 0);
        for (i, p) in w.persons.iter().enumerate().filter(|(_, p)| p.is_player()) {
            let seen = outlook(&w, PersonId::from_index(i), on);
            let truth = i32::from(p.potential) * 10;
            assert!(seen >= p.ability(&w.rules) && seen <= 200);
            if p.birth.age_on(on) >= 24 {
                assert_eq!(seen, truth.max(p.ability(&w.rules)));
            } else if p.birth.age_on(on) < 19 && truth - p.ability(&w.rules) > 40 && truth < 160 {
                young += 1;
                wrong += i32::from((seen - truth).abs() > 5);
                sum += seen - truth;
            }
        }
        assert!(young > 100 && wrong * 2 > young, "{wrong}/{young}");
        assert!(
            (sum / young).abs() <= 4,
            "ni trop haut ni trop bas en moyenne"
        );
    }

    #[test]
    fn a_match_is_played_again_as_it_was_after_reviews() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 5).unwrap();
        let review = next_review(d(2026, 10, 1));
        sim.advance_until(review.add_days(2));
        assert!(!sim.world.changes.is_empty());
        let faithful = |sim: &Simulation| {
            let kept: Vec<FixtureId> = sim.world.sheets.iter().map(|s| s.fixture).collect();
            assert!(kept.len() > 10);
            kept.iter()
                .all(|&f| replay(&sim.world, f).unwrap().faithful)
        };
        assert!(faithful(&sim));
        let mut lost = Simulation::new(sim.world.clone());
        lost.world.changes.clear();
        assert!(!faithful(&lost), "sans le journal, les joueurs ont changé");
        // two reviews within the days sheets are kept
        sim.advance_until(review.add_days(REVIEW_DAYS + 1));
        assert!(faithful(&sim));
        let days: std::collections::BTreeSet<Date> =
            sim.world.changes.iter().map(|c| c.on).collect();
        assert_eq!(days.len(), 2);
        assert_eq!(sim.world.validate(), Ok(()));
    }

    #[test]
    fn a_game_saved_around_a_review_goes_on_the_same() {
        let game = |on| {
            let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
            sim.advance_until(on);
            sim
        };
        let review = next_review(d(2026, 9, 1));
        let end = review.add_days(2);
        let straight = game(end);
        assert!(straight.world.changes.iter().any(|c| c.on == review));
        // the eve of the review, its morning, and the day after
        for saved_on in [-1, 0, 1].map(|n| review.add_days(n)) {
            let bytes = ofm_world::to_bytes(&game(saved_on).world);
            let mut sim = Simulation::new(ofm_world::from_bytes(&bytes).unwrap());
            sim.advance_until(end);
            assert!(sim.world == straight.world, "sauvée le {saved_on}");
        }
    }

    #[test]
    fn a_review_does_not_depend_on_the_threads_and_clears_what_is_past() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 5).unwrap();
        let review = next_review(d(2026, 9, 10));
        sim.advance_until(review);
        let player = |p: &PersonId| sim.world.persons[p.index()].is_player();
        let old = (sim.world.squad_at(TeamId(0), review)).find(player);
        let old = old.unwrap();
        let p = &mut sim.world.persons[old.index()];
        (p.energy, p.load, p.played_on) = (500, 300, review.add_days(-61));
        (p.fit_from, p.ailment) = (review.add_days(-61), 3);
        p.reputation = p.deserved_reputation(&sim.world.rules) + 800;
        let mut alone = Simulation::new(sim.world.clone()).with_threads(1);
        let mut many = Simulation::new(sim.world.clone()).with_threads(7);
        alone.advance_day();
        many.advance_day();
        assert!(alone.world == many.world);
        let p = &alone.world.persons[old.index()];
        assert_eq!((p.energy, p.load, p.played_on), (1_000, 0, Date::default()));
        assert_eq!((p.fit_from, p.ailment), (Date::default(), 0));
        let above = i32::from(p.reputation) - i32::from(p.deserved_reputation(&alone.world.rules));
        assert!((400..800).contains(&above), "{above}");
    }
}
