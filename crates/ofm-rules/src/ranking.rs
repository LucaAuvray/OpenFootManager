use crate::rules::{Criterion, Points};
use ofm_core::Rng;

/// One finished league match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Played {
    pub home: u32,
    pub away: u32,
    pub home_goals: u8,
    pub away_goals: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub team: u32,
    pub played: u16,
    pub won: u16,
    pub drawn: u16,
    pub lost: u16,
    pub goals_for: u16,
    pub goals_against: u16,
    /// Below zero when more were withdrawn than won.
    pub points: i16,
    /// What its cards cost: the fewer, the better.
    pub cards: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separator {
    Criterion(Criterion),
    Decider,
    Lots,
}

/// Why `rows[upper]` ranks above `rows[upper + 1]` although they have the same points.
/// `values` are the compared values (`(1, 0)` for a decider match, `(0, 0)` for lots).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    pub upper: usize,
    pub by: Separator,
    pub values: (i32, i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranking {
    pub rows: Vec<Row>,
    pub splits: Vec<Split>,
}

struct Ctx<'a> {
    games: &'a [Played],
    points: Points,
    criteria: &'a [Criterion],
    decided: &'a [(u32, u32)],
    coefficients: &'a [(u32, u32)],
    rows: &'a [Row], // sorted by team id
    rng: &'a mut Rng,
}

impl Ctx<'_> {
    fn row(&self, team: u32) -> &Row {
        let i = self.rows.binary_search_by_key(&team, |r| r.team).unwrap();
        &self.rows[i]
    }

    /// Value of criterion `criterion` for `team` within the tied `group` (higher ranks first).
    fn value(&self, criterion: Criterion, team: u32, group: &[u32]) -> i32 {
        let row = self.row(team);
        let away = |g: &&Played| g.away == team;
        // Games of `team` against the other members of `group`, as (goals for, goals against).
        let mini = || {
            self.games
                .iter()
                .filter(|g| {
                    (g.home == team || g.away == team)
                        && group.contains(&g.home)
                        && group.contains(&g.away)
                })
                .map(|g| {
                    let (f, a) = if g.home == team {
                        (g.home_goals, g.away_goals)
                    } else {
                        (g.away_goals, g.home_goals)
                    };
                    (i32::from(f), i32::from(a))
                })
        };
        // Rows of the opponents met, once per match.
        let met = || {
            self.games.iter().filter_map(|g| {
                let other = match (g.home == team, g.away == team) {
                    (true, false) => g.away,
                    (false, true) => g.home,
                    _ => return None,
                };
                let i = self.rows.binary_search_by_key(&other, |r| r.team).ok()?;
                Some(&self.rows[i])
            })
        };
        match criterion {
            Criterion::GoalDifference => i32::from(row.goals_for) - i32::from(row.goals_against),
            Criterion::GoalsFor => i32::from(row.goals_for),
            Criterion::Wins => i32::from(row.won),
            Criterion::AwayWins => self
                .games
                .iter()
                .filter(away)
                .filter(|g| g.away_goals > g.home_goals)
                .count() as i32,
            Criterion::AwayGoalsFor => self
                .games
                .iter()
                .filter(away)
                .map(|g| i32::from(g.away_goals))
                .sum(),
            Criterion::HeadToHeadPoints => mini()
                .map(|(f, a)| {
                    i32::from(match f.cmp(&a) {
                        std::cmp::Ordering::Greater => self.points.win,
                        std::cmp::Ordering::Equal => self.points.draw,
                        std::cmp::Ordering::Less => self.points.loss,
                    })
                })
                .sum(),
            Criterion::HeadToHeadGoalDifference => mini().map(|(f, a)| f - a).sum(),
            Criterion::HeadToHeadGoalsFor => mini().map(|(f, _)| f).sum(),
            Criterion::HeadToHeadAwayGoals => self
                .games
                .iter()
                .filter(away)
                .filter(|g| group.contains(&g.home))
                .map(|g| i32::from(g.away_goals))
                .sum(),
            Criterion::OpponentsPoints => met().map(|r| i32::from(r.points)).sum(),
            Criterion::OpponentsGoalDifference => met()
                .map(|r| i32::from(r.goals_for) - i32::from(r.goals_against))
                .sum(),
            Criterion::OpponentsGoalsFor => met().map(|r| i32::from(r.goals_for)).sum(),
            Criterion::Discipline => -i32::from(row.cards),
            Criterion::Coefficient => self
                .coefficients
                .iter()
                .find(|(t, _)| *t == team)
                .map_or(0, |&(_, value)| value as i32),
        }
    }

    /// Orders a group tied so far (sorted by id), appending to `order` and recording splits.
    /// `offset` is the position of the group's first team in the final table.
    fn settle(
        &mut self,
        group: Vec<u32>,
        step: usize,
        offset: usize,
        order: &mut Vec<u32>,
        splits: &mut Vec<Split>,
    ) {
        if group.len() == 1 {
            order.push(group[0]);
            return;
        }
        let Some(&criterion) = self.criteria.get(step) else {
            // Still tied after every criterion. Always shuffle (so the RNG consumption never
            // depends on `decided`), then stable-sort by decider wins against the group.
            let mut g = group;
            for i in (1..g.len()).rev() {
                g.swap(i, self.rng.below(i as u32 + 1) as usize);
            }
            let wins = |t: u32, g: &[u32]| {
                self.decided
                    .iter()
                    .filter(|(w, l)| *w == t && g.contains(l))
                    .count() as i32
            };
            let mut keyed: Vec<(i32, u32)> = g.iter().map(|&t| (wins(t, &g), t)).collect();
            keyed.sort_by_key(|k| std::cmp::Reverse(k.0));
            for (i, pair) in keyed.windows(2).enumerate() {
                let decided = pair[0].0 != pair[1].0;
                splits.push(Split {
                    upper: offset + i,
                    by: if decided {
                        Separator::Decider
                    } else {
                        Separator::Lots
                    },
                    values: if decided {
                        (pair[0].0, pair[1].0)
                    } else {
                        (0, 0)
                    },
                });
            }
            order.extend(keyed.iter().map(|k| k.1));
            return;
        };
        let mut keyed: Vec<(i32, u32)> = group
            .iter()
            .map(|&t| (self.value(criterion, t, &group), t))
            .collect();
        keyed.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let by = Separator::Criterion(criterion);
        let mut start = 0;
        while start < keyed.len() {
            let v = keyed[start].0;
            let end = start + keyed[start..].iter().take_while(|k| k.0 == v).count();
            let sub = keyed[start..end].iter().map(|k| k.1).collect();
            self.settle(sub, step + 1, offset + start, order, splits);
            if end < keyed.len() {
                splits.push(Split {
                    upper: offset + end - 1,
                    by,
                    values: (v, keyed[end].0),
                });
            }
            start = end;
        }
    }
}

/// League table: points, then `criteria` in order (head-to-head ones computed among the tied
/// sub-group only), then decider matches `(winner, loser)`, then drawing of lots with `rng`.
/// `coefficients` are `(team, value)`; a team without one counts as 0.
/// The order of `teams` does not matter.
pub fn rank(
    teams: &[u32],
    played: &[Played],
    points: Points,
    criteria: &[Criterion],
    decided: &[(u32, u32)],
    coefficients: &[(u32, u32)],
    rng: &mut Rng,
) -> Ranking {
    let start = |&team| Row {
        team,
        ..Row::default()
    };
    let rows = teams.iter().map(start).collect();
    rank_from(rows, played, points, criteria, decided, coefficients, rng)
}

/// The same from the rows the teams start with: those points were withdrawn from have less than 0.
pub fn rank_from(
    mut rows: Vec<Row>,
    played: &[Played],
    points: Points,
    criteria: &[Criterion],
    decided: &[(u32, u32)],
    coefficients: &[(u32, u32)],
    rng: &mut Rng,
) -> Ranking {
    rows.sort_by_key(|r| r.team);
    rows.dedup_by_key(|r| r.team);
    for g in played {
        for (team, f, a) in [
            (g.home, g.home_goals, g.away_goals),
            (g.away, g.away_goals, g.home_goals),
        ] {
            let Ok(i) = rows.binary_search_by_key(&team, |r| r.team) else {
                continue;
            };
            let r = &mut rows[i];
            r.played += 1;
            r.goals_for += u16::from(f);
            r.goals_against += u16::from(a);
            match f.cmp(&a) {
                std::cmp::Ordering::Greater => {
                    r.won += 1;
                    r.points += i16::from(points.win);
                }
                std::cmp::Ordering::Equal => {
                    r.drawn += 1;
                    r.points += i16::from(points.draw);
                }
                std::cmp::Ordering::Less => {
                    r.lost += 1;
                    r.points += i16::from(points.loss);
                }
            }
        }
    }
    let mut by_points = rows.clone();
    by_points.sort_by_key(|r| std::cmp::Reverse(r.points)); // stable: ties stay sorted by id
    let mut cx = Ctx {
        games: played,
        points,
        criteria,
        decided,
        coefficients,
        rows: &rows,
        rng,
    };
    let (mut order, mut splits) = (Vec::with_capacity(rows.len()), Vec::new());
    let mut start = 0;
    while start < by_points.len() {
        let p = by_points[start].points;
        let end = start
            + by_points[start..]
                .iter()
                .take_while(|r| r.points == p)
                .count();
        let group = by_points[start..end].iter().map(|r| r.team).collect();
        cx.settle(group, 0, start, &mut order, &mut splits);
        start = end;
    }
    let rows = order.iter().map(|&t| *cx.row(t)).collect();
    Ranking { rows, splits }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(home: u32, away: u32, hg: u8, ag: u8) -> Played {
        Played {
            home,
            away,
            home_goals: hg,
            away_goals: ag,
        }
    }
    const PTS: Points = Points {
        win: 3,
        draw: 1,
        loss: 0,
    };
    fn order(r: &Ranking) -> Vec<u32> {
        r.rows.iter().map(|row| row.team).collect()
    }

    #[test]
    fn points_then_goal_difference() {
        let games = [p(1, 2, 3, 0), p(2, 3, 1, 0), p(3, 1, 1, 0)];
        let r = rank(
            &[1, 2, 3],
            &games,
            PTS,
            &[Criterion::GoalDifference],
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(order(&r), [1, 3, 2]);
        assert_eq!(
            r.splits[0],
            Split {
                upper: 0,
                by: Separator::Criterion(Criterion::GoalDifference),
                values: (2, 0)
            }
        );
        assert_eq!(
            r.rows[0],
            Row {
                team: 1,
                played: 2,
                won: 1,
                drawn: 0,
                lost: 1,
                goals_for: 3,
                goals_against: 1,
                points: 3,
                cards: 0,
            }
        );
    }

    #[test]
    fn head_to_head_first_when_listed_first() {
        // 1 and 2 on 6 points; 1 has the better overall goal difference, 2 won the direct match.
        let games = [
            p(2, 1, 1, 0),
            p(1, 3, 5, 0),
            p(1, 4, 5, 0),
            p(2, 3, 1, 0),
            p(4, 2, 2, 0),
            p(3, 4, 0, 0),
        ];
        let h2h = [Criterion::HeadToHeadPoints, Criterion::GoalDifference];
        let r = rank(
            &[1, 2, 3, 4],
            &games,
            PTS,
            &h2h,
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(&order(&r)[..2], [2, 1]);
        assert_eq!(
            r.splits[0].by,
            Separator::Criterion(Criterion::HeadToHeadPoints)
        );
        let gd_first = rank(
            &[1, 2, 3, 4],
            &games,
            PTS,
            &[Criterion::GoalDifference],
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(&order(&gd_first)[..2], [1, 2]);
    }

    #[test]
    fn away_goals_against_each_other_can_separate() {
        // level on points and on the two matches; 2 scored more away in them, 1 more away in all
        let games = [
            p(1, 2, 2, 2),
            p(2, 1, 1, 1),
            p(3, 1, 0, 4),
            p(2, 3, 4, 0),
            p(1, 3, 0, 0),
            p(3, 2, 0, 0),
        ];
        let with = |criterion| {
            let crit = [Criterion::HeadToHeadGoalDifference, criterion];
            let r = rank(
                &[1, 2, 3],
                &games,
                PTS,
                &crit,
                &[],
                &[],
                &mut Rng::from_seed(0),
            );
            (order(&r)[0], r.splits[0].by)
        };
        for (criterion, first) in [
            (Criterion::HeadToHeadAwayGoals, 2),
            (Criterion::AwayGoalsFor, 1),
        ] {
            assert_eq!(with(criterion), (first, Separator::Criterion(criterion)));
        }
    }

    #[test]
    fn lots_break_complete_ties_deterministically() {
        let games = [p(1, 2, 1, 1), p(2, 1, 1, 1)];
        let crit = [Criterion::GoalDifference, Criterion::HeadToHeadPoints];
        let a = rank(
            &[1, 2],
            &games,
            PTS,
            &crit,
            &[],
            &[],
            &mut Rng::from_seed(5),
        );
        assert_eq!(
            a,
            rank(
                &[2, 1],
                &games,
                PTS,
                &crit,
                &[],
                &[],
                &mut Rng::from_seed(5)
            )
        );
        assert_eq!(a.splits[0].by, Separator::Lots);
        let d = rank(
            &[1, 2],
            &games,
            PTS,
            &crit,
            &[(2, 1)],
            &[],
            &mut Rng::from_seed(5),
        );
        assert_eq!(
            (order(&d), d.splits[0].by),
            (vec![2, 1], Separator::Decider)
        );
        assert_eq!(d.splits[0].values, (1, 0));
    }

    #[test]
    fn teams_without_games_and_custom_points() {
        let r = rank(
            &[1, 2, 3],
            &[p(1, 2, 1, 0)],
            Points {
                win: 2,
                draw: 1,
                loss: 0,
            },
            &[],
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(r.rows[0].points, 2);
        assert_eq!(r.rows.len(), 3);
        assert!(r.rows.iter().any(|row| row.team == 3 && row.played == 0));
    }

    #[test]
    fn head_to_head_is_recomputed_within_the_tied_subgroup() {
        // Cycle 1>2, 2>3, 3>1: everyone on 3 points. Goal difference puts 3 first and leaves
        // 1 and 2 level; the head-to-head among those two only then ranks 1 above 2.
        let games = [p(1, 2, 2, 0), p(2, 3, 1, 0), p(3, 1, 3, 0)];
        let crit = [Criterion::GoalDifference, Criterion::HeadToHeadPoints];
        let r = rank(
            &[1, 2, 3],
            &games,
            PTS,
            &crit,
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(order(&r), [3, 1, 2]);
        assert_eq!(r.splits.len(), 2);
        assert_eq!(r.splits[0].values, (2, -1));
        assert_eq!(r.splits[1].values, (3, 0));
    }

    #[test]
    fn away_criteria() {
        // 1 and 2 both win once: 3 points, goal difference +1, one goal scored.
        // Only 2 won away.
        let games = [p(1, 3, 1, 0), p(3, 2, 0, 1)];
        let r = rank(
            &[1, 2, 3],
            &games,
            PTS,
            &[Criterion::AwayWins],
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(order(&r), [2, 1, 3]);
        assert_eq!(
            r.splits[0],
            Split {
                upper: 0,
                by: Separator::Criterion(Criterion::AwayWins),
                values: (1, 0)
            }
        );

        // Both win away (3 points each, one away win each): only away goals scored differ.
        let games = [p(3, 1, 0, 1), p(3, 2, 0, 3)];
        let r = rank(
            &[1, 2, 3],
            &games,
            PTS,
            &[Criterion::AwayWins, Criterion::AwayGoalsFor],
            &[],
            &[],
            &mut Rng::from_seed(0),
        );
        assert_eq!(order(&r), [2, 1, 3]);
        assert_eq!(
            r.splits[0],
            Split {
                upper: 0,
                by: Separator::Criterion(Criterion::AwayGoalsFor),
                values: (3, 1)
            }
        );
    }

    #[test]
    fn lots_consumption_does_not_depend_on_decided() {
        // Pair {1,2} tied at the top, trio {3,4,5} tied lower down (all draws, nothing separates
        // them). The lower group must come out the same whether or not the top pair has a decider.
        let games = [
            p(1, 6, 1, 0),
            p(2, 6, 1, 0),
            p(3, 6, 0, 0),
            p(4, 6, 0, 0),
            p(5, 6, 0, 0),
        ];
        let crit = [Criterion::GoalDifference];
        let teams = [1, 2, 3, 4, 5, 6];
        let bottoms = |decided: &[(u32, u32)], seed| {
            let r = rank(
                &teams,
                &games,
                PTS,
                &crit,
                decided,
                &[],
                &mut Rng::from_seed(seed),
            );
            (order(&r), r)
        };
        let mut seen_orders = std::collections::BTreeSet::new();
        for seed in 0..20 {
            let (a, ra) = bottoms(&[], seed);
            let (b, rb) = bottoms(&[(2, 1)], seed);
            assert_eq!(a[2..], b[2..], "seed {seed}");
            assert_eq!(b[..2], [2, 1]);
            assert_eq!(rb.splits[0].by, Separator::Decider);
            assert_eq!(rb.splits[0].values, (1, 0));
            assert_eq!(ra.splits[0].by, Separator::Lots);
            seen_orders.insert(a[2..5].to_vec());
        }
        assert!(seen_orders.len() > 1, "lots should vary with the seed");
    }

    #[test]
    fn opponents_split_a_tie() {
        // 1 and 2 are level on their own results: 1 beat 3, who then drew 2-2; 2 beat 4, who
        // then lost 0-3.
        let games = [
            p(1, 3, 1, 0),
            p(2, 4, 1, 0),
            p(4, 5, 0, 3),
            p(5, 6, 1, 0),
            p(3, 6, 2, 2),
        ];
        for (criterion, values) in [
            (Criterion::OpponentsPoints, (1, 0)),
            (Criterion::OpponentsGoalDifference, (-1, -4)),
            (Criterion::OpponentsGoalsFor, (2, 0)),
        ] {
            let teams = [1, 2, 3, 4, 5, 6];
            let mut rng = Rng::from_seed(0);
            let r = rank(&teams, &games, PTS, &[criterion], &[], &[], &mut rng);
            assert_eq!(order(&r)[..3], [5, 1, 2]);
            assert_eq!(
                r.splits[0],
                Split {
                    upper: 1,
                    by: Separator::Criterion(criterion),
                    values
                }
            );
        }
    }

    #[test]
    fn the_team_with_fewer_card_points_goes_first() {
        let start = |(team, cards)| Row {
            team,
            cards,
            ..Row::default()
        };
        let r = rank_from(
            [(1, 12), (2, 9), (3, 12)].map(start).to_vec(),
            &[],
            PTS,
            &[Criterion::Discipline, Criterion::Coefficient],
            &[],
            &[(3, 500)],
            &mut Rng::from_seed(0),
        );
        assert_eq!(order(&r), [2, 3, 1]);
        assert_eq!(r.splits[0].values, (-9, -12));
        assert_eq!(r.splits[1].values, (500, 0));
    }

    #[test]
    fn coefficient_splits_a_perfect_tie() {
        let r = rank(
            &[1, 2, 3],
            &[],
            PTS,
            &[Criterion::Discipline, Criterion::Coefficient],
            &[],
            &[(1, 500), (2, 900)],
            &mut Rng::from_seed(0),
        );
        assert_eq!(order(&r), [2, 1, 3]);
        assert_eq!(r.splits[0].values, (900, 500));
        assert_eq!(r.splits[1].values, (500, 0));
    }
}
