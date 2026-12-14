//! Rough match results: a few scoring chances per team, each converted with a fixed probability.

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{Balance, Tie};
use ofm_world::{FixtureId, Position, Role, Score, TeamId, World};

use crate::knockout;

/// Mean level, in tenths of a level (at most 200), of the best goalkeeper and the ten best
/// outfield players under contract on `on`; a missing slot counts level 1.
pub fn team_strength(world: &World, team: TeamId, on: Date) -> u8 {
    let mut keeper = 1u32;
    let mut outfield = Vec::new();
    for p in world.squad_at(team, on) {
        let person = &world.persons[p.index()];
        if person.role != Role::Player {
            continue;
        }
        let level = u32::from(person.level());
        if person.best_position() == Position::Goalkeeper {
            keeper = keeper.max(level);
        } else {
            outfield.push(level);
        }
    }
    outfield.sort_unstable_by(|a, b| b.cmp(a));
    outfield.resize(10, 1);
    ((keeper + outfield.iter().sum::<u32>()) * 10 / 11) as u8
}

/// Goals of both sides, strengths in tenths of a level, when each team gets `percent`% of its
/// chances.
fn play(home: u8, away: u8, neutral: bool, percent: u32, b: &Balance, rng: &mut Rng) -> (u8, u8) {
    let chances = |own: u8, other: u8, bonus: u16| {
        let lead_tenths = u32::from(own.saturating_sub(other));
        let n = u32::from(b.base_chances)
            + u32::from(b.chances_per_level) * lead_tenths / 10
            + u32::from(bonus);
        n * percent / 100
    };
    let mut goals = |n: u32| {
        let scored = (0..n)
            .filter(|_| rng.below(1000) < u32::from(b.conversion_permille))
            .count();
        u8::try_from(scored).unwrap_or(u8::MAX)
    };
    let bonus = if neutral { 0 } else { b.home_chances };
    let h = goals(chances(home, away, bonus));
    (h, goals(chances(away, home, 0)))
}

pub(crate) fn regulation(
    home: u8,
    away: u8,
    neutral: bool,
    b: &Balance,
    rng: &mut Rng,
) -> (u8, u8) {
    play(home, away, neutral, 100, b, rng)
}

pub(crate) fn extra_time(
    home: u8,
    away: u8,
    neutral: bool,
    b: &Balance,
    rng: &mut Rng,
) -> (u8, u8) {
    play(home, away, neutral, u32::from(b.extra_time_percent), b, rng)
}

/// Five kicks each, alternating, stopping once the gap cannot be closed; then sudden death by
/// pairs. Never ends level.
pub(crate) fn penalties(b: &Balance, rng: &mut Rng) -> (u8, u8) {
    let mut kick = || u8::from(rng.below(1000) < u32::from(b.penalty_permille));
    let (mut h, mut a) = (0u8, 0u8);
    for i in 0..5u8 {
        h += kick();
        if h > a + (5 - i) || a > h + (4 - i) {
            return (h, a);
        }
        a += kick();
        if h > a + (4 - i) || a > h + (4 - i) {
            return (h, a);
        }
    }
    for _ in 0..50 {
        h += kick();
        a += kick();
        if h != a {
            return (h, a);
        }
    }
    // shortcut: after 50 sudden-death pairs a fair coin decides, until kicks are modelled per player
    if rng.below(2) == 0 {
        (h + 1, a)
    } else {
        (h, a + 1)
    }
}

/// Plays regulation time; the last leg of a knockout tie still level on aggregate goes on as
/// its tie rule says: extra time then penalties, penalties, or nothing (better ranked).
pub(crate) fn play_fixture(world: &mut World, f: FixtureId) {
    let fx = &world.fixtures[f.index()];
    let (home, away, on) = (fx.home, fx.away, fx.date);
    let neutral = fx.venue != world.home_stadium(home);
    let mut rng = Rng::substream(world.meta.seed, Stream::Results, u64::from(f.0));
    let b = world.rules.balance;
    let (home_level, away_level) = (
        team_strength(world, home, on),
        team_strength(world, away, on),
    );
    let (h, a) = regulation(home_level, away_level, neutral, &b, &mut rng);
    let mut score = Score {
        home: h,
        away: a,
        extra: None,
        penalties: None,
    };
    if let Some((tie, (before_h, before_a))) = knockout::decisive_leg(world, f) {
        let level = |s: &Score| {
            let (h, a) = s.total();
            before_h + u32::from(h) == before_a + u32::from(a)
        };
        if tie == Tie::ExtraTimeThenPenalties && level(&score) {
            score.extra = Some(extra_time(home_level, away_level, neutral, &b, &mut rng));
        }
        if tie != Tie::BetterRanked && level(&score) {
            score.penalties = Some(penalties(&b, &mut rng));
        }
    }
    world.fixtures[f.index()].score = Some(score);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{demo, leagues_of, rules};
    use ofm_world::{CompetitionKind, EditionId, GenParams, NationId, Role, WorldSize};

    #[test]
    fn scores_are_deterministic_and_stronger_teams_score_more() {
        let b = rules().balance;
        let run = |seed| regulation(150, 80, false, &b, &mut Rng::from_seed(seed));
        assert_eq!(run(3), run(3));
        let (mut home, mut away) = (0u32, 0u32);
        for s in 0..10_000 {
            let (h, a) = run(s);
            home += u32::from(h);
            away += u32::from(a);
        }
        assert!(home > away * 3 / 2, "{home} / {away}");
    }

    #[test]
    fn a_gap_under_one_level_counts_on_neutral_ground() {
        let mut b = rules().balance;
        b.chances_per_level = 10; // 0.9 level is worth 9 chances, none if the gap were floored
        let (mut strong, mut weak) = (0u32, 0u32);
        for s in 0..10_000 {
            let (h, a) = regulation(109, 100, true, &b, &mut Rng::from_seed(s));
            strong += u32::from(h);
            weak += u32::from(a);
        }
        assert!(strong > weak * 6 / 5, "{strong} / {weak}");
    }

    #[test]
    fn penalties_never_end_level_and_extra_time_is_shorter() {
        let b = rules().balance;
        let mut rng = Rng::from_seed(1);
        let (mut et, mut reg) = (0u32, 0u32);
        for _ in 0..5_000 {
            let (h, a) = penalties(&b, &mut rng);
            assert_ne!(h, a);
            let (x, y) = extra_time(100, 100, false, &b, &mut rng);
            et += u32::from(x + y);
            let (x, y) = regulation(100, 100, false, &b, &mut rng);
            reg += u32::from(x + y);
        }
        assert!(et * 2 < reg);
    }

    #[test]
    fn a_level_shootout_is_decided_by_a_fair_coin() {
        for permille in [0, 1000] {
            let mut b = rules().balance;
            b.penalty_permille = permille;
            let (mut home, mut away) = (0, 0);
            for seed in 0..200 {
                let (h, a) = penalties(&b, &mut Rng::from_seed(seed));
                assert_ne!(h, a);
                if h > a {
                    home += 1;
                } else {
                    away += 1;
                }
            }
            assert!(home > 50 && away > 50, "{permille}: {home} / {away}");
        }
    }

    #[test]
    fn team_strength_ignores_staff() {
        let mut w = demo();
        let on = GenParams::preset(WorldSize::Demo).start;
        let squad: Vec<_> = w.squad_at(TeamId(0), on).collect();
        assert!(team_strength(&w, TeamId(0), on) > 10 && !squad.is_empty());
        for p in squad {
            let person = &mut w.persons[p.index()];
            person.role = Role::Staff;
            person.attrs = [20; ofm_world::Attr::COUNT];
        }
        assert_eq!(team_strength(&w, TeamId(0), on), 10);
    }

    #[test]
    fn team_strength_uses_best_eleven() {
        let w = demo();
        let on = GenParams::preset(WorldSize::Demo).start;
        let season = w.season_at(NationId(0), on).unwrap();
        let tiers: Vec<EditionId> = w
            .editions_of_season(season)
            .iter()
            .copied()
            .filter(|e| {
                w.competitions[w.editions[e.index()].competition.index()].kind
                    == CompetitionKind::League
            })
            .collect();
        let avg = |e: EditionId| {
            let t: Vec<TeamId> = w.teams_in_edition(e).collect();
            t.iter()
                .map(|&x| u32::from(team_strength(&w, x, on)))
                .sum::<u32>()
                / t.len() as u32
        };
        assert!(avg(tiers[0]) > avg(*tiers.last().unwrap()));
        assert_eq!(
            team_strength(&w, TeamId(0), Date::from_ymd(1990, 1, 1).unwrap()),
            10
        );
    }

    #[test]
    fn generated_strength_follows_club_reputation() {
        let w = ofm_world::generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
        for n in 0..w.nations.len() {
            let season = w.seasons_of(NationId::from_index(n))[1];
            let on = w.seasons[season.index()].start;
            for (d, e) in leagues_of(&w, season).into_iter().enumerate() {
                let reputation = |t: &TeamId| w.clubs[w.teams[t.index()].club.index()].reputation;
                let mut teams: Vec<TeamId> = w.teams_in_edition(e).collect();
                // ties as the generator ranks them: the larger id first
                teams.sort_by_key(|t| std::cmp::Reverse((reputation(t), *t)));
                let strength: Vec<u32> = teams
                    .iter()
                    .map(|&t| u32::from(team_strength(&w, t, on)))
                    .collect();
                let third = strength.len() / 3;
                let (top, bottom) = (
                    strength[..third].iter().sum::<u32>(),
                    strength[strength.len() - third..].iter().sum::<u32>(),
                );
                let distinct: std::collections::BTreeSet<u32> = strength.iter().copied().collect();
                assert!(
                    top > bottom && distinct.len() > 2,
                    "nation {n}, division {} : {strength:?}",
                    d + 1
                );
            }
        }
    }
}
