//! Shapes derived from a nation's rules: division sizes, cup rounds, knockout pairings and
//! the consistency check of promotion, relegation and play-off zones.

use crate::LpTeam;
use crate::{Pyramid, RuleSet, Side};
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

/// Number of played cup rounds and the played round each division enters at (1 = first round).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupShape {
    pub rounds: u8,
    pub entry_round: Vec<u8>,
}

/// Division `i` enters at nominal round `entry_rounds[i]` (1 when absent). A nominal round with
/// fewer than two teams alive is not played: it leaves the numbering and its entrants join the
/// next played round.
pub fn cup_shape(tier_sizes: &[u32], entry_rounds: &[u8]) -> CupShape {
    let nominal = |i: usize| u32::from(entry_rounds.get(i).copied().unwrap_or(1).max(1));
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

/// Refuses a nation whose boundaries do not fit its divisions: a division of fewer than two
/// clubs among several, a seat counted from the wrong end of its division, a seat past the end of
/// its division, a seat already decided by a direct move, or zones that overlap.
pub fn check_nation(sizes: &[u32], rules: &RuleSet, profile: usize) -> Result<(), String> {
    // A club alone in a division never plays: its league never closes nor moves anyone.
    if sizes.len() > 1
        && let Some((d, size)) = sizes.iter().enumerate().find(|&(_, &n)| n < 2)
    {
        return Err(format!(
            "division {} : {size} club(s), il en faut au moins 2 dans une nation à plusieurs divisions",
            d + 1
        ));
    }
    // Per division: clubs reserved at the top (up, lower seats) and at the bottom (down, upper seats).
    let mut high = vec![0u32; sizes.len()];
    let mut low = vec![0u32; sizes.len()];
    for b in 0..sizes.len().saturating_sub(1) {
        let bd = rules.boundary(profile, b);
        let at = format!("frontière entre les divisions {} et {}", b + 1, b + 2);
        high[b + 1] = u32::from(bd.up);
        low[b] = u32::from(bd.down);
        for seat in bd.playoff.iter().flat_map(|r| &r.seats) {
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
            cup_shape(&[18, 14, 14, 17], &[3, 2]),
            CupShape {
                rounds: 8,
                entry_round: vec![3, 2, 1, 1]
            }
        );
        assert_eq!(
            cup_shape(&[12, 12], &[3, 2]),
            CupShape {
                rounds: 6,
                entry_round: vec![2, 1]
            }
        );
        assert_eq!(
            cup_shape(&[15], &[3, 2]),
            CupShape {
                rounds: 4,
                entry_round: vec![1]
            }
        );
        assert_eq!(cup_shape(&[1], &[3]).rounds, 0);
        assert_eq!(cup_shape(&[1], &[3]).entry_round, [1]);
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
    fn a_division_of_one_club_is_refused_below_another() {
        let mut r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
        let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        // one up, one down, no play-off: the zones fit, but a club alone never plays
        r.profiles[compact].boundaries[0] = crate::Boundary {
            down: 1,
            up: 1,
            playoff: Vec::new(),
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
