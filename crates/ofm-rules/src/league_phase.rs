//! Draw and matchdays of a league phase where clubs only meet some of the others.

use crate::{LeaguePhase, round_robin};
use ofm_core::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LpTeam {
    pub id: u32,
    pub nation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LpMatch {
    pub home: u32,
    pub away: u32,
    /// From 1.
    pub matchday: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LpDraw {
    /// By matchday.
    pub matches: Vec<LpMatch>,
    /// 0: no opponent from one's nation, at most two from any other. 1: at most three. 2: any
    /// opponent, when the field has too few nations.
    pub relaxed: u8,
}

/// Draws attempted before a nation constraint is relaxed.
const TRIES: u32 = 200;
/// Search steps allowed for the matches between two pots.
const STEPS: u32 = 300;

/// Draws the matches of a league phase. `teams` come pot by pot, strongest pot first.
///
/// Matchdays go by pairs in which each club plays once at home and once away: nobody plays three
/// times in a row at the same place, nor twice over the first two or the last two matchdays.
pub fn draw_league_phase(teams: &[LpTeam], phase: &LeaguePhase, rng: &mut Rng) -> LpDraw {
    for relaxed in 0..=2 {
        if relaxed < 2 && !nations_fit(teams, phase, usize::from(2 + relaxed)) {
            continue;
        }
        for _ in 0..TRIES {
            let Some(pairs) = opponents(teams, phase, relaxed, rng) else {
                continue;
            };
            let days = if phase.per_pot == 1 {
                Some(single_days(teams.len(), phase, &pairs, rng))
            } else {
                double_days(teams.len(), &pairs, rng)
            };
            let Some(days) = days else { continue };
            let matches = (1u8..)
                .zip(days)
                .flat_map(|(matchday, day)| {
                    day.into_iter().map(move |(home, away)| LpMatch {
                        home: teams[home].id,
                        away: teams[away].id,
                        matchday,
                    })
                })
                .collect();
            return LpDraw { matches, relaxed };
        }
    }
    panic!(
        "tirage de phase de ligue impossible : {} clubs, {} chapeaux, {} adversaire(s) par chapeau",
        teams.len(),
        phase.pots,
        phase.per_pot
    );
}

/// Whether the clubs of each nation find enough opponents abroad in every pot, when a club meets
/// at most `most` clubs of one nation. Without it no draw exists.
fn nations_fit(teams: &[LpTeam], phase: &LeaguePhase, most: usize) -> bool {
    let size = teams.len() / usize::from(phase.pots);
    teams.iter().all(|team| {
        let compatriots =
            |field: &[LpTeam]| field.iter().filter(|t| t.nation == team.nation).count();
        let matches = compatriots(teams) * usize::from(phase.per_pot);
        teams
            .chunks(size)
            .all(|pot| matches <= (size - compatriots(pot)) * most)
    })
}

/// `(home, away)` positions in the field.
type Pair = (usize, usize);

fn shuffle<T>(items: &mut [T], rng: &mut Rng) {
    for i in (1..items.len()).rev() {
        items.swap(i, rng.below(i as u32 + 1) as usize);
    }
}

/// Who already meets whom while drawing.
struct Board<'a> {
    teams: &'a [LpTeam],
    relaxed: u8,
    opponents: Vec<Vec<usize>>,
    pairs: Vec<Pair>,
}

impl Board<'_> {
    fn allowed(&self, i: usize, j: usize) -> bool {
        let room = |i: usize, j: usize| {
            let nation = self.teams[j].nation;
            let same = |&&o: &&usize| self.teams[o].nation == nation;
            self.opponents[i].iter().filter(same).count() < 2 + usize::from(self.relaxed)
        };
        i != j
            && !self.opponents[i].contains(&j)
            && (self.relaxed >= 2
                || (self.teams[i].nation != self.teams[j].nation && room(i, j) && room(j, i)))
    }

    /// Gives a guest to every host. `mutual`: hosts and guests are the same clubs and one match
    /// serves both.
    fn fill(
        &mut self,
        hosts: &[usize],
        guests: &[usize],
        mutual: bool,
        steps: &mut u32,
        rng: &mut Rng,
    ) -> bool {
        // The host with the fewest possible guests first.
        let Some((host, mut options)) = hosts
            .iter()
            .map(|&h| {
                let free = guests.iter().copied().filter(|&g| self.allowed(h, g));
                (h, free.collect::<Vec<usize>>())
            })
            .min_by_key(|(_, free)| free.len())
        else {
            return true;
        };
        shuffle(&mut options, rng);
        for guest in options {
            if *steps == 0 {
                return false;
            }
            *steps -= 1;
            self.opponents[host].push(guest);
            self.opponents[guest].push(host);
            self.pairs.push((host, guest));
            let left = |all: &[usize], gone: usize| -> Vec<usize> {
                let kept = |&&x: &&usize| x != gone && !(mutual && (x == host || x == guest));
                all.iter().filter(kept).copied().collect()
            };
            if self.fill(&left(hosts, host), &left(guests, guest), mutual, steps, rng) {
                return true;
            }
            self.opponents[host].pop();
            self.opponents[guest].pop();
            self.pairs.pop();
        }
        false
    }
}

/// Every match, pot against pot; `None` when the search runs out of steps.
fn opponents(
    teams: &[LpTeam],
    phase: &LeaguePhase,
    relaxed: u8,
    rng: &mut Rng,
) -> Option<Vec<Pair>> {
    let pots = usize::from(phase.pots);
    let size = teams.len() / pots;
    let mut board = Board {
        teams,
        relaxed,
        opponents: vec![Vec::new(); teams.len()],
        pairs: Vec::new(),
    };
    for a in 0..pots {
        for b in 0..pots {
            // One match between two clubs of different pots is enough with one opponent per pot.
            if phase.per_pot == 1 && b < a {
                continue;
            }
            let pot = |p: usize| -> Vec<usize> { (p * size..(p + 1) * size).collect() };
            let mut hosts = pot(a);
            shuffle(&mut hosts, rng);
            let mutual = phase.per_pot == 1 && a == b;
            if !board.fill(&hosts, &pot(b), mutual, &mut { STEPS }, rng) {
                return None;
            }
        }
    }
    Some(board.pairs)
}

/// Matchdays when each club hosts one club of each pot and visits another. The matches split
/// into rounds where each club hosts once and visits once; such a round is a set of cycles, and
/// an even cycle splits into two matchdays. `None` when no such split is found.
fn double_days(n: usize, pairs: &[Pair], rng: &mut Rng) -> Option<Vec<Vec<Pair>>> {
    let mut guests: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(home, away) in pairs {
        guests[home].push(away);
    }
    let rounds = (0..20).find_map(|_| even_rounds(guests.clone(), rng))?;
    let mut days = Vec::new();
    for round in rounds {
        let (mut first, mut second) = (Vec::new(), Vec::new());
        for cycle in cycles(n, |i| round[i]) {
            let flip = rng.below(2) as usize;
            for (k, &home) in cycle.iter().enumerate() {
                let day = if (k + flip).is_multiple_of(2) {
                    &mut first
                } else {
                    &mut second
                };
                day.push((home, round[home]));
            }
        }
        days.push(first);
        days.push(second);
    }
    Some(days)
}

/// Cycles of the permutation `next`.
fn cycles(n: usize, next: impl Fn(usize) -> usize) -> Vec<Vec<usize>> {
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for start in 0..n {
        let mut cycle = Vec::new();
        let mut i = start;
        while !seen[i] {
            seen[i] = true;
            cycle.push(i);
            i = next(i);
        }
        if !cycle.is_empty() {
            out.push(cycle);
        }
    }
    out
}

/// Splits the matches into rounds, `round[home] = away`, whose cycles are all even.
fn even_rounds(mut guests: Vec<Vec<usize>>, rng: &mut Rng) -> Option<Vec<Vec<usize>>> {
    let mut rounds = Vec::new();
    while !guests[0].is_empty() {
        let round = (0..30).find_map(|_| {
            let round = random_round(&mut guests, rng);
            let even = cycles(round.len(), |i| round[i])
                .iter()
                .all(|c| c.len() % 2 == 0);
            even.then_some(round)
        })?;
        for (home, away) in round.iter().enumerate() {
            guests[home].retain(|g| g != away);
        }
        rounds.push(round);
    }
    Some(rounds)
}

/// One guest per host, each club visiting once. It always exists: every club hosts as many
/// matches as it visits.
fn random_round(guests: &mut [Vec<usize>], rng: &mut Rng) -> Vec<usize> {
    fn place(
        home: usize,
        guests: &[Vec<usize>],
        host_of: &mut [Option<usize>],
        tried: &mut [bool],
    ) -> bool {
        for &away in &guests[home] {
            if std::mem::replace(&mut tried[away], true) {
                continue;
            }
            if host_of[away].is_none_or(|other| place(other, guests, host_of, tried)) {
                host_of[away] = Some(home);
                return true;
            }
        }
        false
    }
    let n = guests.len();
    for g in guests.iter_mut() {
        shuffle(g, rng);
    }
    let mut order: Vec<usize> = (0..n).collect();
    shuffle(&mut order, rng);
    let mut host_of = vec![None; n];
    for home in order {
        let found = place(home, guests, &mut host_of, &mut vec![false; n]);
        debug_assert!(found);
    }
    let mut round = vec![0; n];
    for (away, home) in host_of.into_iter().enumerate() {
        round[home.expect("a regular draw has a full round")] = away;
    }
    round
}

/// Matchdays with one opponent per pot. A day per pairing of pots and one inside the pots always
/// works; swapping days along the cycles two of them form then mixes the pots, and gives each
/// club one home match per pair of days.
fn single_days(n: usize, phase: &LeaguePhase, pairs: &[Pair], rng: &mut Rng) -> Vec<Vec<Pair>> {
    let pots = usize::from(phase.pots);
    let size = n / pots;
    let mut day_of = vec![pots - 1; pots * pots];
    for (day, round) in round_robin(pots, 1, &[], rng).iter().enumerate() {
        for &(a, b) in round {
            let (a, b) = (usize::from(a), usize::from(b));
            day_of[a * pots + b] = day;
            day_of[b * pots + a] = day;
        }
    }
    let mut opponent = vec![vec![0; n]; pots];
    for &(i, j) in pairs {
        let day = &mut opponent[day_of[i / size * pots + j / size]];
        day[i] = j;
        day[j] = i;
    }
    // Clubs of a cycle alternate between the two days.
    let joint = |a: &[usize], b: &[usize]| -> Vec<Vec<usize>> {
        let mut seen = vec![false; n];
        let mut out = Vec::new();
        for start in 0..n {
            let mut cycle = Vec::new();
            let mut i = start;
            while !seen[i] {
                let j = a[i];
                seen[i] = true;
                seen[j] = true;
                cycle.extend([i, j]);
                i = b[j];
            }
            if !cycle.is_empty() {
                out.push(cycle);
            }
        }
        out
    };
    for _ in 0..8 * pots {
        let a = rng.below(pots as u32) as usize;
        let b = (a + 1 + rng.below(pots as u32 - 1) as usize) % pots;
        for cycle in joint(&opponent[a], &opponent[b]) {
            if rng.below(2) == 0 {
                for i in cycle {
                    let kept = opponent[a][i];
                    opponent[a][i] = opponent[b][i];
                    opponent[b][i] = kept;
                }
            }
        }
    }
    let mut days = Vec::new();
    for two in opponent.chunks(2) {
        let (mut first, mut second) = (Vec::new(), Vec::new());
        for cycle in joint(&two[0], &two[1]) {
            let reverse = rng.below(2) == 0;
            let oriented = |home: usize, away: usize| match reverse {
                true => (away, home),
                false => (home, away),
            };
            for ends in cycle.chunks(2) {
                first.push(oriented(ends[0], ends[1]));
                second.push(oriented(ends[1], two[1][ends[1]]));
            }
        }
        days.push(first);
        days.push(second);
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    use ofm_core::Stream;
    use std::collections::BTreeSet;

    fn rng(seed: u64) -> Rng {
        Rng::substream(seed, Stream::Draw, 0)
    }

    /// A field of 16 nations with at most five clubs each, at most half of a pot.
    fn spread(phase: &LeaguePhase, seed: u64) -> Vec<LpTeam> {
        let mut rng = rng(1_000 + seed);
        let pot = usize::from(phase.size) / usize::from(phase.pots);
        let mut teams: Vec<LpTeam> = Vec::new();
        while teams.len() < usize::from(phase.size) {
            let nation = rng.below(16);
            let same = |t: &&LpTeam| t.nation == nation;
            let start = teams.len() / pot * pot;
            if teams.iter().filter(same).count() < 5
                && teams[start..].iter().filter(same).count() < (pot / 2).max(1)
            {
                let id = 100 + teams.len() as u32;
                teams.push(LpTeam { id, nation });
            }
        }
        teams
    }

    fn check(draw: &LpDraw, teams: &[LpTeam], phase: &LeaguePhase) {
        let pot = teams.len() / usize::from(phase.pots);
        let days = usize::from(phase.matchdays());
        assert_eq!(draw.matches.len(), teams.len() * days / 2);
        for (i, t) in teams.iter().enumerate() {
            let mut opponents = BTreeSet::new();
            let mut nations = vec![0; 64];
            let mut home = vec![None; days];
            let mut per_pot = vec![(0, 0); usize::from(phase.pots)];
            for m in &draw.matches {
                let (other, at_home) = match (m.home == t.id, m.away == t.id) {
                    (true, false) => (m.away, true),
                    (false, true) => (m.home, false),
                    (false, false) => continue,
                    (true, true) => panic!("club {i} against itself"),
                };
                let j = teams.iter().position(|o| o.id == other).unwrap();
                assert!(opponents.insert(other), "club {i} meets {j} twice");
                nations[teams[j].nation as usize] += 1;
                let day = &mut home[usize::from(m.matchday) - 1];
                assert_eq!(*day, None, "club {i} plays twice on day {}", m.matchday);
                *day = Some(at_home);
                let count = &mut per_pot[j / pot];
                if at_home { count.0 += 1 } else { count.1 += 1 }
            }
            let home: Vec<bool> = home.into_iter().map(Option::unwrap).collect();
            assert_eq!(home.iter().filter(|&&h| h).count(), days / 2);
            assert!(
                home.windows(3).all(|w| w.iter().any(|&h| h != w[0])),
                "club {i}: {home:?}"
            );
            // Real calendar rule: home and away over the first two and the last two matchdays.
            assert!(home[0] != home[1] && home[days - 2] != home[days - 1]);
            for &(h, a) in &per_pot {
                match phase.per_pot {
                    2 => assert_eq!((h, a), (1, 1), "club {i}"),
                    _ => assert_eq!(h + a, 1, "club {i}"),
                }
            }
            if draw.relaxed < 2 {
                assert_eq!(
                    nations[t.nation as usize], 0,
                    "club {i} meets its own nation"
                );
                let most = 2 + draw.relaxed;
                assert!(nations.iter().all(|&n| n <= most), "club {i}: {nations:?}");
            }
        }
    }

    #[test]
    fn real_sizes_always_draw_cleanly() {
        for (size, pots, per_pot) in [(36, 4, 2), (36, 6, 1)] {
            let phase = LeaguePhase {
                size,
                pots,
                per_pot,
            };
            for seed in 0..100 {
                let teams = spread(&phase, seed);
                let draw = draw_league_phase(&teams, &phase, &mut rng(seed));
                assert_eq!(draw.relaxed, 0, "{size}/{pots}/{per_pot} seed {seed}");
                check(&draw, &teams, &phase);
            }
        }
    }

    #[test]
    fn small_fields_relax_only_when_no_clean_draw_exists() {
        for (size, pots, per_pot) in [
            (32, 4, 2),
            (28, 4, 2),
            (24, 4, 2),
            (20, 4, 2),
            (16, 4, 2),
            (12, 4, 2),
            (24, 6, 1),
            (12, 6, 1),
        ] {
            let phase = LeaguePhase {
                size,
                pots,
                per_pot,
            };
            let mut clean = 0;
            for seed in 0..60 {
                let teams = spread(&phase, seed);
                let draw = draw_league_phase(&teams, &phase, &mut rng(seed));
                check(&draw, &teams, &phase);
                assert_eq!(
                    draw.relaxed == 0,
                    nations_fit(&teams, &phase, 2),
                    "{size}/{pots}/{per_pot} seed {seed}"
                );
                clean += u32::from(draw.relaxed == 0);
            }
            assert!(clean > 0, "{size}/{pots}/{per_pot}: no field to draw");
        }
    }

    #[test]
    fn same_rng_same_draw() {
        let phase = LeaguePhase {
            size: 36,
            pots: 4,
            per_pot: 2,
        };
        let teams = spread(&phase, 3);
        let draw = |seed| draw_league_phase(&teams, &phase, &mut rng(seed));
        assert_eq!(draw(5), draw(5));
        assert_ne!(draw(5), draw(6));
    }

    #[test]
    fn matchdays_mix_the_pots() {
        // No matchday sets the pots against each other in blocks.
        for (size, pots, per_pot) in [(36, 4, 2), (36, 6, 1)] {
            let phase = LeaguePhase {
                size,
                pots,
                per_pot,
            };
            let teams = spread(&phase, 1);
            let draw = draw_league_phase(&teams, &phase, &mut rng(1));
            let pot = |id: u32| (id - 100) / u32::from(size / u16::from(pots));
            for day in 1..=phase.matchdays() {
                let opponents: BTreeSet<u32> = draw
                    .matches
                    .iter()
                    .filter(|m| m.matchday == day)
                    .filter_map(|m| match (pot(m.home), pot(m.away)) {
                        (0, p) | (p, 0) => Some(p),
                        _ => None,
                    })
                    .collect();
                assert!(
                    opponents.len() > 1,
                    "day {day}: pot 1 only meets {opponents:?}"
                );
            }
        }
    }

    #[test]
    fn too_few_nations_relax_in_order() {
        // Five clubs from one nation out of 24: each other club would need more than two of them.
        let phase = LeaguePhase {
            size: 24,
            pots: 4,
            per_pot: 2,
        };
        let field = |nations: &dyn Fn(u32) -> u32| -> Vec<LpTeam> {
            (0..24)
                .map(|i| LpTeam {
                    id: 100 + i,
                    nation: nations(i),
                })
                .collect()
        };
        let five_big = field(&|i| if i % 5 == 0 { 0 } else { i });
        let draw = draw_league_phase(&five_big, &phase, &mut rng(1));
        assert_eq!(draw.relaxed, 1);
        check(&draw, &five_big, &phase);
        let two = field(&|i| i % 2);
        let draw = draw_league_phase(&two, &phase, &mut rng(1));
        assert_eq!(draw.relaxed, 2);
        check(&draw, &two, &phase);
    }
}
