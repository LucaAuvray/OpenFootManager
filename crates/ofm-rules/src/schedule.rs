use ofm_core::Rng;

/// Round-robin rounds of `(home, away)` pairs (indices into the caller's team list).
/// Circle method on an order shuffled by `rng`; with an odd count one dummy team is added
/// and whoever meets it has a bye. Even legs mirror leg 1 (home/away swapped), odd legs repeat it.
/// The two teams of a pair of `apart`, those of one ground, are never at home in the same round.
pub fn round_robin(
    teams: usize,
    legs: u8,
    apart: &[(u16, u16)],
    rng: &mut Rng,
) -> Vec<Vec<(u16, u16)>> {
    if teams < 2 {
        return Vec::new();
    }
    let mut order: Vec<u16> = (0..teams as u16).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i as u32 + 1) as usize);
    }
    let dummy = teams as u16;
    if teams % 2 == 1 {
        order.push(dummy);
    }
    let m = order.len();
    // two neighbours of the ring, the first at an even place, always are one at home and the other away
    for (i, &(a, b)) in apart.iter().enumerate().take((m - 1) / 2) {
        for (team, place) in [(a, 2 * i), (b, 2 * i + 1)] {
            let at = order.iter().position(|&t| t == team);
            order.swap(at.expect("a team of the league"), place);
        }
    }
    let fixed = order[m - 1];
    let ring = &order[..m - 1];
    let n_ring = m - 1;
    let first_leg: Vec<Vec<(u16, u16)>> = (0..n_ring)
        .map(|k| {
            let slot = |i: usize| (i + k) % n_ring;
            // The fixed team alternates with the round parity: it ends within one of balanced.
            let mut pairs = vec![if k % 2 == 0 {
                (fixed, ring[slot(0)])
            } else {
                (ring[slot(0)], fixed)
            }];
            for i in 1..m / 2 {
                // Ring pair (k + i, k - i): slot k + i is home iff i is odd. Together with the
                // fixed team alternating by round parity this keeps every team balanced and
                // limits home/away runs to 2.
                let (a, b) = (ring[slot(i)], ring[slot(m - 1 - i)]);
                pairs.push(if i % 2 == 1 { (a, b) } else { (b, a) });
            }
            pairs.retain(|&(h, a)| h != dummy && a != dummy);
            pairs
        })
        .collect();
    let mut rounds = Vec::with_capacity(first_leg.len() * legs as usize);
    for leg in 0..legs {
        for round in &first_leg {
            rounds.push(if leg % 2 == 1 {
                round.iter().map(|&(h, a)| (a, h)).collect()
            } else {
                round.clone()
            });
        }
    }
    rounds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(n: usize, legs: u8) {
        let rounds = round_robin(n, legs, &[], &mut Rng::from_seed(9));
        let per_leg = if n.is_multiple_of(2) { n - 1 } else { n };
        assert_eq!(rounds.len(), per_leg * legs as usize, "n={n}");
        let mut meetings = std::collections::BTreeMap::new();
        for round in &rounds {
            let mut seen = vec![false; n];
            for &(h, a) in round {
                assert!(
                    h != a && !seen[h as usize] && !seen[a as usize],
                    "deux matchs dans une journée"
                );
                seen[h as usize] = true;
                seen[a as usize] = true;
                *meetings.entry((h, a)).or_insert(0) += 1;
            }
        }
        for i in 0..n as u16 {
            for j in 0..n as u16 {
                if i != j {
                    let (ij, ji) = (
                        meetings.get(&(i, j)).copied().unwrap_or(0),
                        meetings.get(&(j, i)).copied().unwrap_or(0),
                    );
                    assert_eq!(ij + ji, legs as u32, "paire {i}-{j}");
                    if legs == 2 {
                        assert_eq!((ij, ji), (1, 1));
                    }
                }
            }
        }
        for t in 0..n as u16 {
            let home = rounds[..per_leg]
                .iter()
                .flatten()
                .filter(|m| m.0 == t)
                .count() as i64;
            let away = rounds[..per_leg]
                .iter()
                .flatten()
                .filter(|m| m.1 == t)
                .count() as i64;
            assert!(
                (home - away).abs() <= 1,
                "n={n} équipe {t} : {home} / {away}"
            );
        }
    }

    #[test]
    fn every_pair_meets_once_per_leg() {
        for n in 2..=24 {
            check(n, 2);
        }
        check(6, 3);
        check(7, 1);
    }

    #[test]
    fn teams_of_one_ground_are_never_at_home_together() {
        for (n, apart) in [
            (20, vec![(3, 17), (8, 0)]),
            (19, vec![(18, 2)]),
            (4, vec![(0, 1)]),
            (2, vec![(1, 0)]),
        ] {
            for seed in 0..20 {
                let rounds = round_robin(n, 2, &apart, &mut Rng::from_seed(seed));
                let home = |round: &[(u16, u16)], t| round.iter().any(|m| m.0 == t);
                for &(a, b) in &apart {
                    let both = |r: &&Vec<(u16, u16)>| home(r, a) && home(r, b);
                    assert_eq!(rounds.iter().filter(both).count(), 0, "n={n} graine {seed}");
                }
            }
        }
        // without such a pair, nothing changes
        let with = |apart: &[_]| round_robin(20, 2, apart, &mut Rng::from_seed(5));
        assert_eq!(with(&[]).len(), 38);
        assert_ne!(with(&[]), with(&[(3, 17)]));
    }

    #[test]
    fn odd_team_count_gets_one_bye_per_round() {
        for round in round_robin(7, 2, &[], &mut Rng::from_seed(1)) {
            assert_eq!(round.len(), 3);
        }
    }

    #[test]
    fn no_team_plays_three_home_or_away_in_a_row() {
        for n in 2..=24usize {
            let rounds = round_robin(n, 2, &[], &mut Rng::from_seed(9));
            let per_leg = if n.is_multiple_of(2) { n - 1 } else { n };
            for leg in rounds.chunks(per_leg) {
                for t in 0..n as u16 {
                    // true = home; byes are skipped
                    let seq: Vec<bool> = leg
                        .iter()
                        .flatten()
                        .filter(|m| m.0 == t || m.1 == t)
                        .map(|m| m.0 == t)
                        .collect();
                    assert!(
                        seq.windows(3).all(|w| w.iter().any(|&x| x != w[0])),
                        "n={n} équipe {t} : {seq:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn deterministic_and_degenerate_cases() {
        assert_eq!(
            round_robin(10, 2, &[], &mut Rng::from_seed(4)),
            round_robin(10, 2, &[], &mut Rng::from_seed(4))
        );
        assert!(round_robin(1, 2, &[], &mut Rng::from_seed(0)).is_empty());
        assert!(round_robin(0, 2, &[], &mut Rng::from_seed(0)).is_empty());
    }
}
