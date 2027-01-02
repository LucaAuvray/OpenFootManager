//! Shapes derived from a nation's rules: division sizes, cup rounds, knockout pairings and
//! the consistency check of promotion, relegation and play-off zones.

use crate::LpTeam;
use crate::{CupRules, FullRound, NationProfile, Pyramid, RuleSet, Side};
use ofm_core::Rng;

/// Division sizes of a nation of `clubs` clubs, top division first.
pub fn pyramid_sizes(clubs: u32, p: &Pyramid) -> Vec<u32> {
    if clubs < 2 * p.min {
        return vec![clubs];
    }
    if clubs < p.top + p.min {
        let first = (clubs.div_ceil(2) + 1) & !1;
        return vec![first, clubs - first];
    }
    let rest = clubs - p.top;
    let mut k = ((rest + p.lower / 2) / p.lower).max(1);
    while k > 1 && rest / k < p.min {
        k -= 1;
    }
    let base = (rest / k) & !1;
    let mut lower = vec![base; k as usize];
    let mut left = rest - base * k;
    // Spread the surplus two clubs at a time from the bottom up, keeping sizes even.
    let mut i = lower.len();
    while left >= 2 {
        i = if i == 0 { lower.len() - 1 } else { i - 1 };
        lower[i] += 2;
        left -= 2;
    }
    if left == 1 {
        *lower.last_mut().expect("k >= 1") += 1;
    }
    let mut sizes = vec![p.top];
    sizes.extend(lower);
    sizes
}

/// Number of played cup rounds and the played round each division that takes part enters at (1 = first round).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupShape {
    pub rounds: u8,
    pub entry_round: Vec<u8>,
}

/// Division `i` enters at nominal round `entry_rounds[i]` (1 when absent). A nominal round with
/// fewer than two teams alive is not played: it leaves the numbering and its entrants join the
/// next played round. With a full round the numbering never changes: a round may have no match.
///
/// In a bracket, a division enters with its last club, and the best clubs of the next one are not counted.
pub fn cup_shape(tier_sizes: &[u32], rules: &CupRules) -> CupShape {
    let best: Vec<u32> = rules.best.iter().map(|&n| u32::from(n)).collect();
    let tier_sizes = if best.is_empty() { tier_sizes } else { &best };
    let taking_part = rules.divisions.map_or(tier_sizes.len(), usize::from);
    let tier_sizes = &tier_sizes[..taking_part.min(tier_sizes.len())];
    if let Some(bracket) = &rules.bracket {
        let last = bracket.entrants.len() as u8;
        let left = (bracket.entrants.iter()).fold(0, |left, &n| (left + u32::from(n)) / 2);
        let mut clubs = 0;
        let entry = |size: &u32| {
            clubs += size;
            bracket.round(clubs.clamp(1, bracket.clubs()) as u8)
        };
        return CupShape {
            rounds: last + left.ilog2() as u8,
            entry_round: tier_sizes.iter().map(entry).collect(),
        };
    }
    let sizes: Vec<u32> = (0..tier_sizes.len())
        .map(|i| if rules.takes(i) { tier_sizes[i] } else { 0 })
        .collect();
    let tier_sizes = &sizes[..];
    let nominal = |i: usize| u32::from(rules.entry_rounds.get(i).copied().unwrap_or(1).max(1));
    if let Some(full) = rules.full {
        return CupShape {
            rounds: full.round - 1 + full.clubs.ilog2() as u8,
            entry_round: (0..tier_sizes.len()).map(|i| nominal(i) as u8).collect(),
        };
    }
    let last_entry = (0..tier_sizes.len()).map(nominal).max().unwrap_or(1);
    // played[r - 1]: whether nominal round r is played.
    let mut played = Vec::new();
    let mut alive = 0;
    let mut r = 1;
    while r <= last_entry || alive > 1 {
        alive += (0..tier_sizes.len())
            .filter(|&i| nominal(i) == r)
            .map(|i| tier_sizes[i])
            .sum::<u32>();
        played.push(alive >= 2);
        if alive >= 2 {
            alive = alive / 2 + alive % 2;
        }
        r += 1;
    }
    let before = |round: u32| played[..round as usize - 1].iter().filter(|&&p| p).count();
    CupShape {
        rounds: played.iter().filter(|&&p| p).count() as u8,
        entry_round: (0..tier_sizes.len())
            .map(|i| before(nominal(i)) as u8 + 1)
            .collect(),
    }
}

/// How many clubs `round`, before the full one, leaves in: just enough for the cup to be full once all have entered.
/// `entrants[r - 1]` clubs enter at round `r`.
pub fn cup_survivors(entrants: &[u32], full: FullRound, round: u8) -> Result<u32, String> {
    let entering = |r: u8| entrants.get(usize::from(r) - 1).copied().unwrap_or(0);
    let mut places = full.clubs;
    for r in (round + 1..=full.round).rev() {
        let left = places.checked_sub(entering(r)).ok_or_else(|| {
            format!(
                "{} clubs entrent au tour {r}, pour {places} places",
                entering(r)
            )
        })?;
        // as many winners, each of a match of two
        places = if r > round + 1 { 2 * left } else { left };
    }
    Ok(places)
}

/// What the first round needs to make up the number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CupFill {
    /// Clubs of that round that do not play it.
    pub byes: u32,
    /// Clubs that play a round before, half of them to go on.
    pub preliminary: u32,
}

/// Refuses a number of clubs that neither byes nor a preliminary round makes right.
pub fn cup_fill(entrants: &[u32], full: FullRound) -> Result<CupFill, String> {
    let all: u32 = entrants.iter().sum();
    let first = (1..full.round).find(|&r| entrants.get(usize::from(r) - 1).is_some_and(|n| *n > 0));
    let Some(first) = first else {
        let say = format!(
            "{all} clubs pour les {} places du tour {}",
            full.clubs, full.round
        );
        return if all == full.clubs {
            Ok(CupFill::default())
        } else {
            Err(say)
        };
    };
    let clubs = entrants[usize::from(first) - 1];
    let places = cup_survivors(entrants, full, first)?;
    if places > clubs {
        return Err(format!(
            "{clubs} clubs au tour {first}, qui doit en laisser {places}"
        ));
    }
    let Some(extra) = clubs.checked_sub(2 * places).filter(|&extra| extra > 0) else {
        return Ok(CupFill {
            byes: 2 * places - clubs,
            preliminary: 0,
        });
    };
    if first == 1 || 2 * extra > clubs {
        return Err(format!(
            "{clubs} clubs au tour {first}, pour {places} places au suivant : il faut un tour préliminaire avant lui"
        ));
    }
    Ok(CupFill {
        byes: 0,
        preliminary: 2 * extra,
    })
}

/// Draws the clubs kept `apart` against one of the `others` each, then the others left between themselves; the first of
/// a pair is at home. When they are too many, everybody is drawn together.
pub fn draw_apart(apart: &[u32], others: &[u32], rng: &mut Rng) -> Vec<(u32, u32)> {
    if apart.len() > others.len() {
        return draw_pairs(&[apart, others].concat(), rng).0;
    }
    let mut order = others.to_vec();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    let left = order.split_off(apart.len());
    let mut pairs: Vec<(u32, u32)> = (apart.iter().zip(order))
        .map(|(&a, b)| if rng.below(2) == 0 { (a, b) } else { (b, a) })
        .collect();
    pairs.extend(left.as_chunks().0.iter().map(|&[a, b]| (a, b)));
    pairs
}

/// Draws the biggest clubs against the smallest, and the biggest first: each has its rank, the lowest for the biggest.
/// Clubs of a rank are drawn at random, and so is the one of a pair at home, the first. One is left out when their number
/// is odd.
pub fn draw_unequal(ranked: &[(u16, u32)], rng: &mut Rng) -> Vec<(u32, u32)> {
    let mut order = ranked.to_vec();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    order.sort_by_key(|club| club.0); // stable
    let order: Vec<u32> = order.into_iter().map(|club| club.1).collect();
    (seeded_pairs(&order).into_iter())
        .map(|(a, b)| if rng.below(2) == 0 { (a, b) } else { (b, a) })
        .collect()
}

/// Draws each club of the smaller pot against one of the other, then those left in the bigger one between themselves. In
/// a tie between both pots, the club of the second one is at home.
pub fn draw_pots(first: &[u32], second: &[u32], rng: &mut Rng) -> Vec<(u32, u32)> {
    let [first, second] = [first, second].map(|pot| {
        let mut order = pot.to_vec();
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i as u32 + 1) as usize);
        }
        order
    });
    let across = first.len().min(second.len());
    let left = first[across..].as_chunks().0.iter();
    let left = left.chain(second[across..].as_chunks().0);
    (second.iter().copied().zip(first.iter().copied()))
        .chain(left.map(|&[a, b]| (a, b)))
        .collect()
}

/// Draws the clubs of a region between themselves, as far as their number allows; each has its region. The first of a
/// pair is at home.
pub fn draw_regional(teams: &[(u8, u32)], rng: &mut Rng) -> Vec<(u32, u32)> {
    let mut order = teams.to_vec();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    order.sort_by_key(|club| club.0); // stable
    let pairs = order.as_chunks().0.iter();
    pairs.map(|&[a, b]| (a.1, b.1)).collect()
}

/// Shuffles `teams`, pairs them in draw order (the first drawn of a pair is at home) and leaves
/// the last drawn out when their number is odd.
pub fn draw_pairs(teams: &[u32], rng: &mut Rng) -> (Vec<(u32, u32)>, Option<u32>) {
    let mut order = teams.to_vec();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    let pairs = (0..order.len() / 2)
        .map(|i| (order[2 * i], order[2 * i + 1]))
        .collect();
    (
        pairs,
        (order.len() % 2 == 1).then(|| order[order.len() - 1]),
    )
}

/// Pairs each seeded club with an unseeded one, in the order of `seeded`: compatriots only meet
/// when no draw avoids it.
pub fn draw_seeded_ties(seeded: &[LpTeam], unseeded: &[LpTeam], rng: &mut Rng) -> Vec<(u32, u32)> {
    let mut order: Vec<usize> = (0..unseeded.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    // Augmenting paths: a club without a free opponent takes one from a club that can change.
    fn find(
        s: usize,
        order: &[usize],
        allowed: &impl Fn(usize, usize) -> bool,
        seen: &mut [bool],
        taker: &mut [Option<usize>],
    ) -> bool {
        for &u in order {
            if !allowed(s, u) || std::mem::replace(&mut seen[u], true) {
                continue;
            }
            if taker[u].is_none_or(|t| find(t, order, allowed, seen, taker)) {
                taker[u] = Some(s);
                return true;
            }
        }
        false
    }
    let abroad = |s: usize, u: usize| seeded[s].nation != unseeded[u].nation;
    let mut taker = vec![None; unseeded.len()];
    let mut left = Vec::new();
    for s in 0..seeded.len() {
        if !find(
            s,
            &order,
            &abroad,
            &mut vec![false; order.len()],
            &mut taker,
        ) {
            left.push(s);
        }
    }
    for s in left {
        let free = order.iter().copied().find(|&u| taker[u].is_none());
        taker[free.expect("as many unseeded clubs as seeded ones")] = Some(s);
    }
    let mut ties: Vec<(usize, u32)> = (taker.iter().enumerate())
        .filter_map(|(u, s)| Some(((*s)?, unseeded[u].id)))
        .collect();
    ties.sort_unstable();
    ties.into_iter().map(|(s, u)| (seeded[s].id, u)).collect()
}

/// `by_seed` runs from best to worst: first meets last, second meets second to last, and so on.
pub fn seeded_pairs(by_seed: &[u32]) -> Vec<(u32, u32)> {
    let n = by_seed.len();
    (0..n / 2)
        .map(|i| (by_seed[i], by_seed[n - 1 - i]))
        .collect()
}

/// 1-based league position of a seat; `rank < 0` counts from the bottom (-1 = last).
/// A rank beyond `size` gives 0: `check_nation` refuses such seats.
pub fn seat_position(rank: i8, size: u32) -> u32 {
    if rank > 0 {
        rank as u32
    } else {
        (size + 1).saturating_sub(u32::from(rank.unsigned_abs()))
    }
}

/// How many clubs each table of division `tier`, of `size` clubs, has.
fn table_size(p: &NationProfile, tier: usize, size: u32) -> u32 {
    match p.stage_of(tier) {
        Some(stage) => stage.pools[0].seats.len() as u32,
        None => size / p.groups(tier),
    }
}

/// Refuses a nation whose boundaries do not fit its divisions: a division of fewer than two
/// clubs among several, groups of unequal sizes, a boundary that would change the size of its divisions, a seat counted
/// from the wrong end of its division, a seat past the end of its division, a seat already decided by a direct move, or
/// zones that overlap. Seats and zones are those of each group, or of the first pool of a division in two stages.
pub fn check_nation(sizes: &[u32], rules: &RuleSet, profile: usize) -> Result<(), String> {
    check_nation_without(0, sizes, rules, profile)
}

/// The same when `reserves` of the clubs of a division, wherever the profile lets them play, cannot have its places.
pub fn check_nation_without(
    reserves: u32,
    sizes: &[u32],
    rules: &RuleSet,
    profile: usize,
) -> Result<(), String> {
    // A club alone in a division never plays: its league never closes nor moves anyone.
    if sizes.len() > 1
        && let Some((d, size)) = sizes.iter().enumerate().find(|&(_, &n)| n < 2)
    {
        return Err(format!(
            "division {} : {size} club(s), il en faut au moins 2 dans une nation à plusieurs divisions",
            d + 1
        ));
    }
    let p = &rules.profiles[profile];
    if let Some((d, stage)) = (0..sizes.len()).find_map(|d| Some((d, p.stage_of(d)?))) {
        if d + 1 < sizes.len() {
            return Err(format!(
                "division {} : elle se joue en deux phases, elle doit être la dernière",
                d + 1
            ));
        }
        if sizes[d] as usize != stage.clubs() {
            return Err(format!(
                "division {} : {} clubs pour les {} places de sa seconde phase",
                d + 1,
                sizes[d],
                stage.clubs()
            ));
        }
    }
    for (d, &size) in sizes.iter().enumerate() {
        let groups = p.groups(d);
        if size % groups != 0 {
            return Err(format!(
                "division {} : {size} clubs pour {groups} groupes, qui doivent avoir la même taille",
                d + 1
            ));
        }
    }
    let of_table = |(d, &size): (usize, &u32)| {
        let reserves = if d >= p.reserves_from() { reserves } else { 0 };
        table_size(p, d, size).saturating_sub(reserves)
    };
    let sizes: Vec<u32> = sizes.iter().enumerate().map(of_table).collect();
    // Per division: clubs reserved at the top (up, lower seats) and at the bottom (down, upper seats).
    let mut high = vec![0u32; sizes.len()];
    let mut low = vec![0u32; sizes.len()];
    for b in 0..sizes.len().saturating_sub(1) {
        let bd = rules.boundary(profile, b);
        let at = format!("frontière entre les divisions {} et {}", b + 1, b + 2);
        p.check_moves(b).map_err(|e| format!("{at} : {e}"))?;
        high[b + 1] = u32::from(bd.up);
        low[b] = u32::from(bd.down);
        for seat in (bd.playoff.iter().chain(&bd.playout)).flat_map(|r| &r.seats) {
            let (div, direct, from_top) = match seat.side {
                Side::Upper => (b, bd.down, false),
                Side::Lower => (b + 1, bd.up, true),
            };
            let r = u32::from(seat.rank.unsigned_abs());
            if r == 0 {
                return Err(format!(
                    "division {}, {at} : un siège de barrage a le rang 0, qui n'existe pas",
                    div + 1
                ));
            }
            // The upper division sends its bottom, the lower one its top: the zones below rely on it.
            if (seat.rank > 0) != from_top {
                let (is, must) = if from_top {
                    ("le bas", "le haut (rang positif)")
                } else {
                    ("le haut", "le bas (rang négatif)")
                };
                return Err(format!(
                    "division {}, {at} : le siège de barrage {} compte depuis {is}, il doit compter depuis {must}",
                    div + 1,
                    seat.rank
                ));
            }
            if r > sizes[div] {
                return Err(format!(
                    "division {}, {at} : le siège de barrage {} n'existe pas dans une division de {} club(s)",
                    div + 1,
                    seat.rank,
                    sizes[div]
                ));
            }
            if r <= u32::from(direct) {
                return Err(format!(
                    "division {}, {at} : le siège de barrage {} est déjà pris par les {direct} déplacement(s) directs",
                    div + 1,
                    seat.rank
                ));
            }
            let zone = if seat.side == Side::Upper {
                &mut low[div]
            } else {
                &mut high[div]
            };
            *zone = (*zone).max(r);
        }
    }
    for (d, &size) in sizes.iter().enumerate() {
        if high[d] + low[d] > size {
            return Err(format!(
                "division {} : {} club(s) en zone haute et {} en zone basse pour {size} club(s), les zones se chevauchent",
                d + 1,
                high[d],
                low[d]
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod seeded_tie_tests {
    use super::*;

    fn teams(nations: &[u32], first: u32) -> Vec<LpTeam> {
        (first..)
            .zip(nations)
            .map(|(id, &nation)| LpTeam { id, nation })
            .collect()
    }

    #[test]
    fn ties_oppose_seeded_to_unseeded_clubs_of_other_nations() {
        let seeded = teams(&[1, 1, 2, 3], 0);
        let unseeded = teams(&[1, 2, 2, 1], 10);
        let nation = |id: u32| {
            let all = seeded.iter().chain(&unseeded);
            all.copied().find(|t| t.id == id).unwrap().nation
        };
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let ties = draw_seeded_ties(&seeded, &unseeded, &mut Rng::from_seed(seed));
            let mut all: Vec<u32> = ties.iter().flat_map(|&(a, b)| [a, b]).collect();
            all.sort_unstable();
            assert_eq!(all, [0, 1, 2, 3, 10, 11, 12, 13]);
            assert!(ties.iter().all(|&(a, b)| a < 10 && b >= 10));
            assert!(ties.iter().all(|&(a, b)| nation(a) != nation(b)));
            seen.insert(ties);
        }
        assert_eq!(seen.len(), 4); // every draw the rule allows comes out
    }

    #[test]
    fn as_few_compatriots_as_possible_meet() {
        // Three clubs of nation 1 on each side, one place to avoid it.
        let seeded = teams(&[1, 1, 1, 2], 0);
        let unseeded = teams(&[1, 1, 1, 3], 10);
        for seed in 0..50 {
            let ties = draw_seeded_ties(&seeded, &unseeded, &mut Rng::from_seed(seed));
            let abroad = ties.iter().filter(|&&(a, b)| a == 3 || b == 13).count();
            assert_eq!((ties.len(), abroad), (4, 2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SecondStage, StagePool};
    use ofm_core::Date;

    #[test]
    fn a_club_of_one_pot_meets_one_of_the_other() {
        let side = |t: u32| u8::from(t > 100);
        for (first, second) in [(8, 8), (10, 4), (3, 9), (6, 0), (0, 6), (5, 2)] {
            let pots = [
                (1..=first).collect::<Vec<u32>>(),
                (101..=100 + second).collect(),
            ];
            let draw = |seed| draw_pots(&pots[0], &pots[1], &mut Rng::from_seed(seed));
            let pairs = draw(7);
            assert_eq!(pairs, draw(7));
            assert_eq!(
                pairs.len() as u32,
                (first + second) / 2,
                "{first} et {second}"
            );
            let mut drawn: Vec<u32> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
            drawn.sort_unstable();
            drawn.dedup();
            assert_eq!(drawn.len(), 2 * pairs.len());
            // as many as the smaller pot has clubs come first, the second pot at home; the others are all of one pot
            let across = first.min(second) as usize;
            assert!(
                pairs[..across]
                    .iter()
                    .all(|&(a, b)| (side(a), side(b)) == (1, 0))
            );
            assert!(pairs[across..].iter().all(|&(a, b)| side(a) == side(b)));
            assert!(pairs.len() < 2 || (8..40).any(|seed| draw(seed) != pairs));
        }
    }

    const COMPACT: Pyramid = Pyramid {
        top: 18,
        lower: 16,
        min: 10,
    };

    #[test]
    fn pyramid_examples() {
        assert_eq!(pyramid_sizes(63, &COMPACT), [18, 14, 14, 17]);
        assert_eq!(
            pyramid_sizes(
                62,
                &Pyramid {
                    top: 20,
                    lower: 16,
                    min: 10
                }
            ),
            [20, 14, 14, 14]
        );
        assert_eq!(
            pyramid_sizes(150, &COMPACT),
            [18, 16, 16, 16, 16, 16, 16, 18, 18]
        );
        assert_eq!(pyramid_sizes(24, &COMPACT), [12, 12]);
        assert_eq!(pyramid_sizes(25, &COMPACT), [14, 11]);
        assert_eq!(pyramid_sizes(15, &COMPACT), [15]);
        assert_eq!(pyramid_sizes(1, &COMPACT), [1]);
    }

    #[test]
    fn pyramid_properties() {
        let shipped = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        for p in shipped.profiles.iter().map(|p| &p.pyramid) {
            for clubs in 1..=400 {
                let s = pyramid_sizes(clubs, p);
                assert_eq!(s.iter().sum::<u32>(), clubs);
                if s.len() > 2 {
                    assert!(s[1..].iter().all(|&n| n >= p.min), "{clubs} : {s:?}");
                    assert!(
                        s[..s.len() - 1].iter().all(|n| n % 2 == 0),
                        "{clubs} : {s:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn cup_shape_examples() {
        assert_eq!(
            cup_shape(&[18, 14, 14, 17], &cup(&[3, 2])),
            CupShape {
                rounds: 8,
                entry_round: vec![3, 2, 1, 1]
            }
        );
        assert_eq!(
            cup_shape(&[12, 12], &cup(&[3, 2])),
            CupShape {
                rounds: 6,
                entry_round: vec![2, 1]
            }
        );
        assert_eq!(
            cup_shape(&[15], &cup(&[3, 2])),
            CupShape {
                rounds: 4,
                entry_round: vec![1]
            }
        );
        assert_eq!(cup_shape(&[1], &cup(&[3])).rounds, 0);
        assert_eq!(cup_shape(&[1], &cup(&[3])).entry_round, [1]);
    }

    fn cup(entry_rounds: &[u8]) -> CupRules {
        CupRules {
            entry_rounds: entry_rounds.to_vec(),
            ..CupRules::default()
        }
    }

    /// Four divisions: a preliminary round, two rounds, then 32 clubs.
    fn league_cup() -> CupRules {
        CupRules {
            divisions: Some(4),
            full: Some(FullRound {
                round: 4,
                clubs: 32,
            }),
            continental_round: Some(4),
            two_legged_semi_finals: true,
            ..cup(&[3, 2, 2, 2])
        }
    }

    #[test]
    fn a_full_round_sets_the_number_of_rounds() {
        // the preliminary round, two more, then five from 32 clubs
        let shape = cup_shape(&[20, 24, 24, 24, 24], &league_cup());
        assert_eq!((shape.rounds, shape.entry_round), (8, vec![3, 2, 2, 2]));
        let national = CupRules {
            full: Some(FullRound {
                round: 3,
                clubs: 64,
            }),
            ..cup(&[3, 3])
        };
        let shape = cup_shape(&[20, 24, 24, 24, 24], &national);
        assert_eq!((shape.rounds, shape.entry_round), (8, vec![3, 3, 1, 1, 1]));
    }

    #[test]
    fn the_first_round_makes_up_the_number() {
        let national = FullRound {
            round: 3,
            clubs: 64,
        };
        // 72 clubs for 40 places after the first round: 32 matches, 8 byes; then 40 clubs, 20 matches
        assert_eq!(cup_survivors(&[72, 0, 44], national, 1), Ok(40));
        assert_eq!(cup_survivors(&[72, 0, 44], national, 2), Ok(20));
        let fill = |byes, preliminary| Ok(CupFill { byes, preliminary });
        assert_eq!(cup_fill(&[72, 0, 44], national), fill(8, 0));
        // the more clubs in a continental competition, the fewer places for the others
        let league = FullRound {
            round: 4,
            clubs: 32,
        };
        let with = |europe: u32| cup_fill(&[0, 72, 20 - europe, europe], league);
        assert_eq!(with(9), fill(0, 4));
        assert_eq!(with(8), fill(0, 0));
        assert_eq!(with(7), fill(2, 0));
        for europe in 0..=20 {
            let CupFill { byes, preliminary } = with(europe).unwrap();
            let first = 72 - preliminary / 2 - byes;
            assert_eq!(first % 2, 0);
            let second = first / 2 + byes + 20 - europe;
            assert_eq!((second % 2, second / 2 + europe), (0, 32), "{europe}");
        }
    }

    #[test]
    fn a_bracket_and_a_cup_of_one_division_have_their_rounds() {
        let bracket = crate::CupBracket {
            entrants: vec![2, 5, 0, 2],
            order: (1..=9).collect(),
        };
        assert_eq!(bracket.clubs(), 9);
        let rounds = [9, 8, 7, 3, 2, 1].map(|number| bracket.round(number));
        assert_eq!(rounds, [1, 1, 2, 2, 4, 4]);
        let cup = CupRules {
            divisions: Some(2),
            bracket: Some(crate::CupBracket {
                entrants: vec![8, 28, 0, 8],
                order: (1..=44).collect(),
            }),
            ..CupRules::default()
        };
        // the last club of the second division plays the first round, and so do those invited from the third one
        let shape = cup_shape(&[20, 20, 60], &cup);
        assert_eq!((shape.rounds, shape.entry_round), (7, vec![2, 1]));
        let own = CupRules {
            division: Some(3),
            full: Some(FullRound {
                round: 2,
                clubs: 32,
            }),
            ..CupRules::default()
        };
        assert_eq!(
            [0, 1, 2, 3].map(|t| own.takes(t)),
            [false, false, true, false]
        );
        assert_eq!(cup_shape(&[20, 20, 60], &own).rounds, 6);
        let best = CupRules {
            best: vec![6, 2],
            bracket: Some(crate::CupBracket {
                entrants: vec![8],
                order: vec![1, 8, 3, 6, 2, 7, 4, 5],
            }),
            ..CupRules::default()
        };
        let shape = cup_shape(&[18, 18, 20], &best);
        assert_eq!((shape.rounds, shape.entry_round), (3, vec![1, 1]));
        let open = CupRules { full: None, ..own };
        assert_eq!(cup_shape(&[20, 20, 60], &open).rounds, 6); // 60, 30, 15, 8, 4, 2
    }

    #[test]
    fn clubs_of_a_region_meet_between_themselves() {
        let teams: Vec<(u8, u32)> = (0..12).map(|id| ((id % 3) as u8, id)).collect();
        let pairs = draw_regional(&teams, &mut Rng::from_seed(3));
        assert_eq!(pairs.len(), 6);
        assert!(pairs.iter().all(|(a, b)| a % 3 == b % 3));
        // the number of each does not always allow it
        let odd = [(1, 0), (1, 1), (1, 2), (2, 3), (2, 4), (2, 5)];
        let pairs = draw_regional(&odd, &mut Rng::from_seed(3));
        let apart = pairs.iter().filter(|(a, b)| (a / 3) != (b / 3)).count();
        assert_eq!((pairs.len(), apart), (3, 1));
    }

    #[test]
    fn a_cup_that_cannot_be_filled_is_refused() {
        let full = FullRound {
            round: 2,
            clubs: 16,
        };
        // three clubs for eight places, then too many clubs and no round before the first
        assert!(cup_fill(&[3, 8], full).unwrap_err().contains("8"));
        assert!(cup_fill(&[20, 8], full).is_err());
        assert!(cup_fill(&[8, 17], full).is_err());
        assert!(cup_fill(&[0, 16], full).is_ok());
        assert!(cup_fill(&[0, 15], full).is_err());
    }

    #[test]
    fn clubs_drawn_apart_never_meet() {
        let (apart, others): (Vec<u32>, Vec<u32>) = ((0..9).collect(), (10..33).collect());
        let mut hosts = 0;
        for seed in 0..50 {
            let pairs = draw_apart(&apart, &others, &mut Rng::from_seed(seed));
            assert_eq!(pairs.len(), 16);
            let mut all: Vec<u32> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
            all.sort_unstable();
            assert!(all.iter().copied().eq((0..9).chain(10..33)));
            assert!(pairs.iter().all(|&(a, b)| a > 9 || b > 9));
            hosts += pairs.iter().filter(|p| p.0 < 9).count();
        }
        assert!((150..300).contains(&hosts), "{hosts} hosts of 450");
        // more of them than the others: they have to meet
        let pairs = draw_apart(&[1, 2, 3], &[4], &mut Rng::from_seed(1));
        assert_eq!(pairs.len(), 2);
    }

    #[test]
    fn rounds_take_the_last_dates_and_a_semi_final_may_take_two() {
        let days: Vec<Date> = (0..10).map(Date::from_days).collect();
        let dates = league_cup().round_dates(8, &days).unwrap();
        let first: Vec<i32> = dates.iter().map(|legs| legs[0].days()).collect();
        assert_eq!(first, [1, 2, 3, 4, 5, 6, 7, 9]);
        assert_eq!(dates[6], days[7..9]);
        assert_eq!(league_cup().round_dates(8, &days[..8]), None);
        let single = cup(&[1]).round_dates(3, &days).unwrap();
        assert_eq!(single, [[days[7]], [days[8]], [days[9]]]);
    }

    #[test]
    fn pairings() {
        let (pairs, bye) = draw_pairs(&[1, 2, 3, 4, 5], &mut Rng::from_seed(3));
        let mut seen: Vec<u32> = pairs.iter().flat_map(|&(a, b)| [a, b]).chain(bye).collect();
        seen.sort_unstable();
        assert_eq!((seen, pairs.len()), (vec![1, 2, 3, 4, 5], 2));
        assert_eq!(seeded_pairs(&[7, 8, 9, 10]), [(7, 10), (8, 9)]);
        assert_eq!((seat_position(-3, 18), seat_position(3, 14)), (16, 3));
    }

    #[test]
    fn shipped_profiles_fit_test_world_sizes() {
        let r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        for (i, p) in r.profiles.iter().enumerate() {
            for clubs in [24, 62, 63, 150] {
                assert_eq!(
                    check_nation(&pyramid_sizes(clubs, &p.pyramid), &r, i),
                    Ok(()),
                    "{} / {clubs}",
                    p.name
                );
            }
        }
    }

    #[test]
    fn overlapping_zones_are_refused() {
        let r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        // division 2 de 4 clubs : 3 places en haut (montées + barrage) et 3 en bas (descentes) se chevauchent
        assert!(check_nation(&[18, 4, 14], &r, compact).is_err());
        // siège de barrage « 3e » absent d'une division de 2 clubs
        assert!(check_nation(&[18, 2], &r, compact).is_err());
    }

    #[test]
    fn the_zones_of_a_division_are_those_of_each_group() {
        let mut r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let at = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        r.profiles[at].groups = vec![1, 1, 2];
        r.profiles[at].boundaries[1] = crate::Boundary {
            down: 4,
            up: 2,
            playoff: Vec::new(),
            ..crate::Boundary::default()
        };
        assert_eq!(check_nation(&[18, 16, 40], &r, at), Ok(()));
        let e = check_nation(&[18, 16, 41], &r, at).unwrap_err();
        assert!(e.contains("division 3 : 41 clubs pour 2 groupes"), "{e}");
        // two places a group, in groups of one club
        assert!(check_nation(&[18, 16, 2], &r, at).is_err());
        // the last boundary, repeated below, is between two divisions of one group
        let e = check_nation(&[18, 16, 40, 20], &r, at).unwrap_err();
        assert!(e.contains("divisions 3 et 4"), "{e}");
    }

    #[test]
    fn the_zones_of_a_second_stage_are_those_of_its_first_pool() {
        let mut r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let at = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        let pool = |name: &str, ranks: std::ops::RangeInclusive<u8>| StagePool {
            name: name.to_owned(),
            seats: ranks.flat_map(|rank| [[1, rank], [2, rank]]).collect(),
        };
        r.profiles[at].groups = vec![1, 1, 2];
        r.profiles[at].second_stage = Some(SecondStage {
            division: 3,
            pools: vec![pool("montée", 1..=2), pool("maintien", 3..=10)],
            points: Vec::new(),
        });
        r.profiles[at].boundaries[1] = crate::Boundary {
            down: 4,
            up: 4,
            ..crate::Boundary::default()
        };
        assert_eq!(check_nation(&[18, 16, 20], &r, at), Ok(()));
        assert_eq!(check_nation(&[18, 16], &r, at), Ok(()));
        let e = check_nation(&[18, 16, 22], &r, at).unwrap_err();
        assert!(
            e.contains("division 3 : 22 clubs pour les 20 places"),
            "{e}"
        );
        let e = check_nation(&[18, 16, 20, 20], &r, at).unwrap_err();
        assert!(e.contains("la dernière"), "{e}");
        // four clubs in the first pool, for five places
        r.profiles[at].boundaries[1].up = 5;
        r.profiles[at].boundaries[1].down = 5;
        assert!(check_nation(&[18, 16, 20], &r, at).is_err());
    }

    #[test]
    fn the_biggest_clubs_are_drawn_against_the_smallest() {
        // two of rank 0, three of rank 1, four of rank 2
        let ranked: Vec<(u16, u32)> = (0..9)
            .map(|i| ([0, 0, 1, 1, 1, 2, 2, 2, 2][i], i as u32))
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..50 {
            let mut shuffled = ranked.clone();
            shuffled.rotate_left(seed as usize % 9);
            let pairs = draw_unequal(&shuffled, &mut Rng::from_seed(seed));
            assert_eq!(pairs.len(), 4);
            for (i, &(a, b)) in pairs.iter().enumerate() {
                let (big, small) = (a.min(b), a.max(b));
                assert!(small >= 5, "{pairs:?}");
                // the biggest first: the clubs exempted are the last pairs
                assert_eq!(big < 2, i < 2, "{pairs:?}");
            }
            seen.insert(pairs);
        }
        assert!(seen.len() > 30, "{} tirages", seen.len());
    }

    #[test]
    fn a_division_of_one_club_is_refused_below_another() {
        let mut r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        // one up, one down, no play-off: the zones fit, but a club alone never plays
        r.profiles[compact].boundaries[0] = crate::Boundary {
            down: 1,
            up: 1,
            playoff: Vec::new(),
            ..crate::Boundary::default()
        };
        assert_eq!(
            pyramid_sizes(
                5,
                &Pyramid {
                    top: 4,
                    lower: 4,
                    min: 2
                }
            ),
            [4, 1]
        );
        let e = check_nation(&[4, 1], &r, compact).unwrap_err();
        assert!(e.contains("division 2 : 1 club"), "{e}");
        assert_eq!(check_nation(&[1], &r, compact), Ok(())); // a nation of one club
    }

    #[test]
    fn seats_of_rank_zero_or_already_taken_are_refused() {
        let r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        assert_eq!(check_nation(&[18, 16], &r, compact), Ok(()));
        let mut zero = r.clone();
        zero.profiles[compact].boundaries[0].playoff[0].seats[1].rank = 0;
        let e = check_nation(&[18, 16], &zero, compact).unwrap_err();
        assert!(e.contains("rang 0") && e.contains("division 2"), "{e}");
        // siège « 2e » de la division du dessous : déjà pris par les 2 montées directes
        let mut taken = r.clone();
        taken.profiles[compact].boundaries[0].playoff[0].seats[1].rank = 2;
        let e = check_nation(&[18, 16], &taken, compact).unwrap_err();
        assert!(e.contains("déjà pris"), "{e}");
    }

    #[test]
    fn seats_counted_from_the_wrong_end_are_refused() {
        let r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        // The last of division 2, already relegated: its division would shrink at season end.
        let mut lower = r.clone();
        lower.profiles[compact].boundaries[0].playoff[0].seats[1].rank = -1;
        let e = check_nation(&pyramid_sizes(63, &COMPACT), &lower, compact).unwrap_err();
        assert!(
            e.contains("division 2, frontière entre les divisions 1 et 2 : le siège de barrage -1 compte depuis le bas"),
            "{e}"
        );
        let mut upper = r.clone();
        upper.profiles[compact].boundaries[0].playoff[0].seats[0].rank = 3;
        let e = check_nation(&[18, 16], &upper, compact).unwrap_err();
        assert!(
            e.contains("division 1, frontière entre les divisions 1 et 2 : le siège de barrage 3 compte depuis le haut"),
            "{e}"
        );
    }
}
