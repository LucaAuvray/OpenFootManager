//! How many ties each qualifying round of a continental season holds.
//!
//! The access list, read for a full world, gives the reference size of every round. When clubs
//! are missing (a titleholder qualified through its league, nations absent from the world), the
//! upper rounds keep their reference size: the best clubs of each round move up without playing,
//! and the lowest round shrinks.

use crate::access::{Berth, access_rank, berth_of, domestic_berths};
use crate::{Confederation, ContinentalCompetition, Path, Rebalance, Stage};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One path of a qualifying round: clubs present and ties played.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageCount {
    pub stage: Stage,
    pub path: Path,
    pub present: u32,
    pub ties: u32,
}

impl StageCount {
    /// Clubs that move up without playing.
    pub fn exempt(&self) -> u32 {
        self.present - 2 * self.ties
    }

    /// Clubs that reach the next round.
    pub fn leaving(&self) -> u32 {
        self.present - self.ties
    }
}

/// Clubs entering one competition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanInput {
    /// Entrants of each qualifying round, clubs dropped from another competition included.
    pub declared: BTreeMap<(Stage, Path), u32>,
    /// Entrants of the league phase.
    pub direct: u32,
    /// Direct entrants that may have to start in the play-off round: national and performance
    /// places, never a titleholder nor a dropped club.
    pub movable: u32,
    /// The path that supplies each freed titleholder berth.
    pub freed: Vec<Path>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompetitionPlan {
    pub held: bool,
    /// Clubs of the league phase.
    pub size: u32,
    pub direct: u32,
    /// Direct entrants sent to the main path of the play-off round.
    pub moved_down: u32,
    /// Dropped clubs the league phase has no room for.
    pub refused: u32,
    pub stages: Vec<StageCount>,
}

impl CompetitionPlan {
    pub fn count(&self, stage: Stage, path: Path) -> Option<&StageCount> {
        self.stages
            .iter()
            .find(|s| (s.stage, s.path) == (stage, path))
    }

    pub fn ties(&self, stage: Stage, path: Path) -> u32 {
        self.count(stage, path).map_or(0, |s| s.ties)
    }
}

/// Where the clubs leaving a qualifying round go next; `None` for the league phase.
pub fn next_entry(c: &ContinentalCompetition, stage: Stage, path: Path) -> Option<(Stage, Path)> {
    let next = c
        .stages
        .iter()
        .find(|s| s.stage > stage && s.stage.is_qualifying())?;
    let same = next.paths.contains(&path);
    Some((next.stage, if same { path } else { next.paths[0] }))
}

/// One path of a round while planning.
struct Node {
    stage: Stage,
    path: Path,
    /// Node its clubs go to; `None` for the league phase.
    next: Option<usize>,
    entrants: u32,
    /// Clubs entering here or below: the most that can leave.
    supply: u32,
    /// Clubs leaving when everybody plays in every round: the fewest that can leave.
    least: u32,
    leaving: u32,
}

/// Rounds from the lowest to the play-offs, champions path first.
fn nodes(c: &ContinentalCompetition, declared: &BTreeMap<(Stage, Path), u32>) -> Vec<Node> {
    let mut keys: Vec<(Stage, Path)> = c
        .stages
        .iter()
        .filter(|s| s.stage.is_qualifying())
        .flat_map(|s| s.paths.iter().map(|&p| (s.stage, p)))
        .collect();
    keys.sort();
    let mut out: Vec<Node> = keys
        .iter()
        .map(|&(stage, path)| {
            let entrants = declared.get(&(stage, path)).copied().unwrap_or(0);
            let next = next_entry(c, stage, path)
                .map(|n| keys.iter().position(|&k| k == n).expect("declared round"));
            Node {
                stage,
                path,
                next,
                entrants,
                supply: entrants,
                least: entrants,
                leaving: 0,
            }
        })
        .collect();
    for i in 0..out.len() {
        out[i].least = out[i].least.div_ceil(2);
        let (supply, least) = (out[i].supply, out[i].least);
        if let Some(n) = out[i].next {
            out[n].supply += supply;
            out[n].least += least;
        }
    }
    out
}

/// Splits `required` clubs between the paths that lead to `next`, as close as possible to `want`,
/// adding to the champions path first and taking from the main path first.
fn share(nodes: &mut [Node], next: Option<usize>, required: u32, want: impl Fn(&Node) -> u32) {
    let ids: Vec<usize> = (0..nodes.len())
        .filter(|&i| nodes[i].next == next)
        .collect();
    let mut total = 0;
    for &i in &ids {
        nodes[i].leaving = want(&nodes[i]).clamp(nodes[i].least, nodes[i].supply);
        total += nodes[i].leaving;
    }
    for &i in &ids {
        let more = required
            .saturating_sub(total)
            .min(nodes[i].supply - nodes[i].leaving);
        nodes[i].leaving += more;
        total += more;
    }
    for &i in ids.iter().rev() {
        let fewer = total
            .saturating_sub(required)
            .min(nodes[i].leaving - nodes[i].least);
        nodes[i].leaving -= fewer;
        total -= fewer;
    }
    debug_assert_eq!(total, required);
}

/// Plans one competition. `reference` is its plan in a full world.
pub fn plan_competition(
    c: &ContinentalCompetition,
    min_size: u16,
    input: &PlanInput,
    reference: Option<&CompetitionPlan>,
) -> CompetitionPlan {
    let step = u32::from(c.league_phase.step());
    let total = input.direct + input.declared.values().sum::<u32>();
    let size = total.min(u32::from(c.league_phase.size)) / step * step;
    if size < u32::from(min_size) {
        return CompetitionPlan::default();
    }
    let mut plan = CompetitionPlan {
        held: true,
        size,
        direct: input.direct,
        ..CompetitionPlan::default()
    };
    let mut declared = input.declared.clone();
    let mut rounds = nodes(c, &declared);
    // Too many clubs reach the league phase: only when a small world shrinks it.
    while plan.direct + least_arrivals(&rounds) > size {
        if plan.direct == 0 {
            // The qualifying rounds alone overflow: `check_plans` refuses such an access list.
            return CompetitionPlan {
                refused: least_arrivals(&rounds) - size,
                ..CompetitionPlan::default()
            };
        }
        plan.direct -= 1;
        if plan.moved_down < input.movable {
            plan.moved_down += 1;
            *declared.entry((Stage::Playoff, Path::Main)).or_insert(0) += 1;
            rounds = nodes(c, &declared);
        } else {
            // shortcut: dropped clubs in excess go home; `check_plans` keeps the shipped access
            // list out of this case, revisit when a mod needs it.
            plan.refused += 1;
        }
    }

    let usual = |n: &Node| reference.and_then(|r| r.count(n.stage, n.path));
    let leaving = |n: &Node| usual(n).map_or(0, StageCount::leaving);
    share(&mut rounds, None, size - plan.direct, |n| {
        leaving(n) + input.freed.iter().filter(|&&p| p == n.path).count() as u32
    });
    for i in (0..rounds.len()).rev() {
        let n = &rounds[i];
        // Clubs the round below sends up at the very least: they must fit in.
        let below = nodes_below(&rounds, i);
        let cap = usual(n).map_or(u32::MAX, |r| r.ties);
        let ties = n
            .leaving
            .min(n.supply - n.leaving)
            .min(cap.max((n.entrants + below).saturating_sub(n.leaving)));
        let present = n.leaving + ties;
        let from_below = present - n.entrants;
        plan.stages.push(StageCount {
            stage: n.stage,
            path: n.path,
            present,
            ties,
        });
        share(&mut rounds, Some(i), from_below, leaving);
    }
    plan.stages.reverse();
    plan
}

/// Clubs that reach the league phase when everybody plays in every round.
fn least_arrivals(rounds: &[Node]) -> u32 {
    rounds
        .iter()
        .filter(|n| n.next.is_none())
        .map(|n| n.least)
        .sum()
}

fn nodes_below(rounds: &[Node], i: usize) -> u32 {
    rounds
        .iter()
        .filter(|n| n.next == Some(i))
        .map(|n| n.least)
        .sum()
}

/// Places taken this season (national, performance and titleholder), and for each competition
/// how many of its direct entrants may move down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filled {
    pub berths: BTreeMap<Berth, u32>,
    pub movable: Vec<u32>,
    /// Competitions whose titleholder berth is freed.
    pub vacated: Vec<u8>,
}

/// Every place of the first `nations` ranks taken.
pub fn full_places(conf: &Confederation, nations: u8, vacated: &[u8]) -> Filled {
    let mut filled = titles(conf, vacated);
    for rank in 1..=nations {
        add_nation(conf, &mut filled, rank);
    }
    filled
}

/// The titleholder berths, except the freed ones.
fn titles(conf: &Confederation, vacated: &[u8]) -> Filled {
    let mut filled = Filled {
        berths: BTreeMap::new(),
        movable: vec![0; conf.competitions.len()],
        vacated: vacated.to_vec(),
    };
    for line in &conf.access {
        let Some(key) = &line.titleholder else {
            continue;
        };
        let held = conf.competition_index(key).expect("checked") as u8;
        if !vacated.contains(&held) {
            *filled.berths.entry(berth_of(conf, line)).or_insert(0) += 1;
        }
    }
    filled
}

fn add_nation(conf: &Confederation, filled: &mut Filled, rank: u8) {
    let spots: u8 = conf.access.iter().filter_map(|l| l.performance).sum();
    let access = access_rank(conf, rank, rank <= spots, &filled.vacated);
    for (berth, _) in domestic_berths(conf, access) {
        *filled.berths.entry(berth).or_insert(0) += 1;
        if berth.stage == Stage::League {
            filled.movable[usize::from(berth.competition)] += 1;
        }
    }
}

/// Plans every competition, in order: the losers of one enter the next ones.
pub fn plan_all(conf: &Confederation, filled: &Filled) -> Vec<CompetitionPlan> {
    let reference = plan_with(conf, &full_places(conf, conf.ranks, &[]), None);
    plan_with(conf, filled, Some(&reference))
}

fn plan_with(
    conf: &Confederation,
    filled: &Filled,
    reference: Option<&[CompetitionPlan]>,
) -> Vec<CompetitionPlan> {
    let mut plans: Vec<CompetitionPlan> = Vec::new();
    for (k, c) in conf.competitions.iter().enumerate() {
        let mut input = PlanInput {
            movable: filled.movable[k],
            ..PlanInput::default()
        };
        let mut enter = |berth: Berth, clubs: u32| match berth.path {
            Some(path) => *input.declared.entry((berth.stage, path)).or_insert(0) += clubs,
            None => input.direct += clubs,
        };
        for (&berth, &clubs) in &filled.berths {
            if usize::from(berth.competition) == k {
                enter(berth, clubs);
            }
        }
        for line in &conf.access {
            let berth = berth_of(conf, line);
            if usize::from(berth.competition) != k {
                continue;
            }
            if let Some(source) = &line.losers {
                let from = conf
                    .competition_index(&source.competition)
                    .expect("checked");
                let losers = plans[from]
                    .stages
                    .iter()
                    .filter(|s| s.stage == source.stage && source.path.is_none_or(|p| p == s.path))
                    .map(|s| s.ties)
                    .sum();
                enter(berth, losers);
            }
        }
        input.freed = conf
            .access
            .iter()
            .filter(|l| usize::from(berth_of(conf, l).competition) == k)
            .filter(|l| {
                let held = l
                    .titleholder
                    .as_deref()
                    .and_then(|t| conf.competition_index(t));
                held.is_some_and(|h| filled.vacated.contains(&(h as u8)))
            })
            .filter_map(|l| match l.rebalance {
                Some(Rebalance::Champions) => Some(Path::Champions),
                Some(Rebalance::Main) => Some(Path::Main),
                // Cup winners already moved up: the berth is taken.
                Some(Rebalance::Cup) | None => None,
            })
            .collect();
        plans.push(plan_competition(
            c,
            conf.min_size,
            &input,
            reference.map(|r| &r[k]),
        ));
    }
    plans
}

/// Refuses an access list that would leave a club without a place in a world of 1 to `ranks`
/// nations, whichever titleholder berths are freed.
pub fn check_plans(conf: &Confederation) -> Result<(), String> {
    let holders = conf.competitions.len() as u8;
    let reference = plan_with(conf, &full_places(conf, conf.ranks, &[]), None);
    for freed in 0..1u32 << holders {
        let vacated: Vec<u8> = (0..holders).filter(|k| freed >> k & 1 == 1).collect();
        let mut filled = titles(conf, &vacated);
        for nations in 1..=conf.ranks {
            add_nation(conf, &mut filled, nations);
            let plans = plan_with(conf, &filled, Some(&reference));
            for (c, plan) in conf.competitions.iter().zip(plans) {
                if plan.refused > 0 {
                    return Err(format!(
                        "{} : {} club(s) sans place en phase de ligue avec {nations} nations",
                        c.key, plan.refused
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Path::{Champions, Main};
    use super::Stage::{Playoff, Q1, Q2, Q3};
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;
    use ofm_core::{Rng, Stream};

    fn conf() -> Confederation {
        RuleSet::load_dir(&data_dir()).unwrap().continental.unwrap()
    }

    /// `(stage, path, present, ties)` of every round.
    fn rounds(p: &CompetitionPlan) -> Vec<(Stage, Path, u32, u32)> {
        p.stages
            .iter()
            .map(|s| (s.stage, s.path, s.present, s.ties))
            .collect()
    }

    fn ties(p: &CompetitionPlan) -> Vec<u32> {
        p.stages.iter().map(|s| s.ties).collect()
    }

    fn world(nations: u8, vacated: &[u8]) -> Vec<CompetitionPlan> {
        let conf = conf();
        plan_all(&conf, &full_places(&conf, nations, vacated))
    }

    #[test]
    fn full_world_gives_the_real_rounds() {
        let p = world(55, &[]);
        assert!(
            p.iter()
                .all(|c| c.held && c.size == 36 && c.moved_down == 0 && c.refused == 0)
        );
        assert_eq!(
            rounds(&p[0]),
            [
                (Q1, Champions, 32, 16),
                (Q2, Champions, 24, 12),
                (Q2, Main, 6, 3),
                (Q3, Champions, 12, 6),
                (Q3, Main, 8, 4),
                (Playoff, Champions, 10, 5),
                (Playoff, Main, 4, 2)
            ]
        );
        assert_eq!(
            rounds(&p[1]),
            [
                (Q1, Main, 18, 9),
                (Q2, Main, 16, 8),
                (Q3, Champions, 12, 6),
                (Q3, Main, 14, 7),
                (Playoff, Main, 24, 12)
            ]
        );
        assert_eq!(
            rounds(&p[2]),
            [
                (Q1, Main, 58, 29),
                (Q2, Champions, 16, 8),
                (Q2, Main, 88, 44),
                (Q3, Champions, 8, 4),
                (Q3, Main, 52, 26),
                (Playoff, Champions, 10, 5),
                (Playoff, Main, 38, 19)
            ]
        );
    }

    #[test]
    fn freed_first_title_shrinks_only_the_lowest_round() {
        // 2024-25: one club from the play-offs to the league phase, one from the second round
        // to the play-offs, two from the first round to the second.
        let p = world(55, &[0]);
        assert_eq!(ties(&p[0]), [15, 12, 3, 6, 4, 5, 2]);
        let exempt = |s, path| p[0].count(s, path).unwrap().exempt();
        assert_eq!(exempt(Q1, Champions), 2);
        assert_eq!(exempt(Q2, Champions), 1);
        assert_eq!(exempt(Q3, Champions), 1);
        assert_eq!(exempt(Playoff, Champions), 1);
        assert_eq!(exempt(Playoff, Main), 0);
        // One loser fewer for the third competition: one club goes straight to its third round.
        assert_eq!(p[2].ties(Q2, Champions), 7);
        assert_eq!(p[2].count(Q2, Champions).unwrap().exempt(), 1);
        assert_eq!(p[2].ties(Q3, Champions), 4);
    }

    #[test]
    fn freed_second_title_goes_to_the_main_path() {
        // 2024-25: one club from the third round to the league phase, two from the second round
        // to the third: four clubs were left in the second round.
        let p = world(55, &[1]);
        assert_eq!(ties(&p[0]), [16, 12, 2, 6, 4, 5, 2]);
        assert_eq!(p[0].count(Q2, Main).unwrap().exempt(), 2);
        assert_eq!(p[0].count(Playoff, Main).unwrap().exempt(), 1);
        // The second competition gets one loser fewer: its first round shrinks by two clubs.
        assert_eq!(ties(&p[1]), [8, 8, 6, 7, 12]);
    }

    #[test]
    fn freed_third_title_shrinks_the_last_competition() {
        // 2025-26: cup winners move up one rank, two of them leave the first round of the third
        // competition.
        let p = world(55, &[2]);
        assert_eq!(ties(&p[1]), [9, 8, 6, 7, 12]);
        assert!(p[1].stages.iter().all(|s| s.exempt() == 0));
        assert_eq!(p[2].ties(Q1, Main), 28);
        assert_eq!(p[2].ties(Q2, Main), 44);
    }

    #[test]
    fn forty_nations_keep_the_upper_rounds() {
        let p = world(40, &[]);
        assert!(
            p.iter()
                .all(|c| c.held && c.size == 36 && c.moved_down == 0 && c.refused == 0)
        );
        assert_eq!(ties(&p[0]), [2, 12, 3, 6, 4, 5, 2]);
        assert_eq!(ties(&p[1]), [9, 8, 6, 7, 12]);
        assert_eq!(p[2].ties(Playoff, Main), 19);
    }

    #[test]
    fn small_worlds_shrink_or_skip() {
        let p = world(8, &[]);
        assert_eq!((p[0].held, p[0].size), (true, 28));
        assert!(!p[2].held);
        assert_eq!(p[2].ties(Playoff, Main), 0);
        assert!(world(1, &[]).iter().all(|c| !c.held));
    }

    fn assert_consistent(c: &ContinentalCompetition, input: &PlanInput, p: &CompetitionPlan) {
        if !p.held {
            assert!(p.stages.is_empty());
            return;
        }
        assert_eq!(p.size % u32::from(c.league_phase.step()), 0);
        assert_eq!(p.direct + p.moved_down + p.refused, input.direct);
        let into = |target: Option<(Stage, Path)>| -> u32 {
            p.stages
                .iter()
                .filter(|s| next_entry(c, s.stage, s.path) == target)
                .map(|s| s.leaving())
                .sum()
        };
        assert_eq!(p.direct + into(None), p.size, "{input:?} {p:?}");
        for s in &p.stages {
            let key = (s.stage, s.path);
            let mut entrants = input.declared.get(&key).copied().unwrap_or(0);
            if key == (Playoff, Main) {
                entrants += p.moved_down;
            }
            assert_eq!(
                s.present,
                entrants + into(Some(key)),
                "{key:?} {input:?} {p:?}"
            );
            assert!(2 * s.ties <= s.present, "{key:?} {input:?} {p:?}");
        }
    }

    #[test]
    fn single_opponent_per_pot_needs_even_pots() {
        // Clubs of a pot meet each other once: 30 clubs in 6 pots of 5 cannot be drawn.
        let conf = conf();
        let input = PlanInput {
            direct: 30,
            ..PlanInput::default()
        };
        let p = plan_competition(&conf.competitions[2], conf.min_size, &input, None);
        assert_eq!(p.size, 24);
    }

    #[test]
    fn every_club_is_accounted_for() {
        let conf = conf();
        let reference = world(55, &[]);
        let mut rng = Rng::substream(7, Stream::Draw, 0);
        let mut held = 0;
        for _ in 0..2_000 {
            for (k, c) in conf.competitions.iter().enumerate() {
                let mut input = PlanInput {
                    direct: rng.below(37),
                    ..PlanInput::default()
                };
                input.movable = rng.below(input.direct + 1);
                for s in c.stages.iter().filter(|s| s.stage.is_qualifying()) {
                    for &path in &s.paths {
                        // Small and large fields alike: some overflow, most fit.
                        let most = [4, 12, 30][rng.below(3) as usize];
                        input.declared.insert((s.stage, path), rng.below(most));
                    }
                }
                if rng.below(2) == 0 {
                    input.freed.push(Main);
                }
                let p = plan_competition(c, conf.min_size, &input, Some(&reference[k]));
                assert_consistent(c, &input, &p);
                held += u32::from(p.held);
            }
        }
        assert!(held > 4_000, "{held} of 6000 held");
    }

    #[test]
    fn shipped_access_list_balances_for_every_world_size() {
        let conf = conf();
        assert_eq!(check_plans(&conf), Ok(()));
        for n in 1..=55 {
            for p in world(n, &[]) {
                assert!(p.size < 36 || p.moved_down == 0, "{n} nations: {p:?}");
            }
        }
    }

    #[test]
    fn overfull_access_list_is_refused() {
        // Losers of a first round sent straight to a league phase that is already full.
        let mut conf = conf();
        let line = conf
            .access
            .iter_mut()
            .find(|l| l.losers.as_ref().is_some_and(|s| s.stage == Q1))
            .unwrap();
        line.competition = "c2".into();
        line.stage = Stage::League;
        line.path = None;
        let err = check_plans(&conf).unwrap_err();
        assert!(err.contains("nations"), "{err}");
    }

    #[test]
    fn overfull_qualifying_rounds_are_refused_without_direct_entrants() {
        let conf = conf();
        let input = PlanInput {
            declared: BTreeMap::from([((Playoff, Main), 100)]),
            ..PlanInput::default()
        };
        let p = plan_competition(&conf.competitions[0], conf.min_size, &input, None);
        assert_eq!((p.held, p.refused), (false, 14));
    }
}
