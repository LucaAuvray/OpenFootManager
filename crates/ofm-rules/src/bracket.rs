//! The knockout phase that follows a league phase: a fixed bracket.

use crate::Stage;
use ofm_core::Rng;

/// Teams in the bracket after a league phase of `league_size`: 16 from 24 teams, 8 from 12, none
/// below (the competition is not held).
pub fn bracket_size(league_size: u32) -> u32 {
    match league_size {
        24.. => 16,
        12.. => 8,
        _ => 0,
    }
}

/// Rounds of a bracket of `b` teams, play-offs included.
pub fn knockout_stages(b: u32) -> Vec<Stage> {
    let mut stages = vec![Stage::KnockoutPlayoff];
    if b == 16 {
        stages.push(Stage::Last16);
    }
    stages.extend([Stage::Quarter, Stage::Semi, Stage::Final]);
    stages
}

/// Two consecutive places of the league phase.
pub type Places = (u16, u16);

/// The play-off pairings: seeded places against unseeded ones, best seeds first.
pub fn playoff_pairs(b: u32) -> Vec<(Places, Places)> {
    let b = b as u16;
    (1..=b / 4)
        .map(|j| {
            let seeded = b / 2 + 2 * j;
            let unseeded = 3 * b / 2 - 2 * j + 2;
            ((seeded - 1, seeded), (unseeded - 1, unseeded))
        })
        .collect()
}

/// One or the other first, by the toss of a coin.
fn toss((a, b): Places, rng: &mut Rng) -> Places {
    if rng.below(2) == 0 { (a, b) } else { (b, a) }
}

/// Play-off ties as `(seeded place, unseeded place)`, in the order of `playoff_pairs`.
pub fn draw_playoffs(b: u32, rng: &mut Rng) -> Vec<(u16, u16)> {
    playoff_pairs(b)
        .into_iter()
        .flat_map(|((first, second), unseeded)| {
            let (x, y) = toss(unseeded, rng);
            [(first, x), (second, y)]
        })
        .collect()
}

/// First round of the bracket, in bracket order: matches `2k` and `2k + 1` meet in the next
/// round. Each match is `(direct place, seeded place of the play-off that gives its opponent)`.
pub fn draw_bracket(b: u32, rng: &mut Rng) -> Vec<(u16, u16)> {
    let order: &[u16] = if b == 16 { &[1, 4, 2, 3] } else { &[1, 2] };
    let playoffs = playoff_pairs(b);
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for &pair in order {
        let direct = toss((2 * pair - 1, 2 * pair), rng);
        let seeded = toss(playoffs[playoffs.len() - usize::from(pair)].0, rng);
        top.push((direct.0, seeded.0));
        bottom.push((direct.1, seeded.1));
    }
    top.extend(bottom);
    top
}

#[cfg(test)]
mod tests {
    use super::*;
    use ofm_core::Stream;
    use std::collections::BTreeSet;

    #[test]
    fn bracket_follows_league_phase_size() {
        assert_eq!(bracket_size(36), 16);
        assert_eq!(bracket_size(24), 16);
        assert_eq!(bracket_size(20), 8);
        assert_eq!(bracket_size(12), 8);
        assert_eq!(bracket_size(8), 0);
    }

    #[test]
    fn small_bracket_skips_the_last_16() {
        use Stage::*;
        assert_eq!(
            knockout_stages(16),
            [KnockoutPlayoff, Last16, Quarter, Semi, Final]
        );
        assert_eq!(knockout_stages(8), [KnockoutPlayoff, Quarter, Semi, Final]);
    }

    #[test]
    fn real_playoff_pairs() {
        assert_eq!(
            playoff_pairs(16),
            [
                ((9, 10), (23, 24)),
                ((11, 12), (21, 22)),
                ((13, 14), (19, 20)),
                ((15, 16), (17, 18))
            ]
        );
        assert_eq!(playoff_pairs(8), [((5, 6), (11, 12)), ((7, 8), (9, 10))]);
    }

    #[test]
    fn playoffs_stay_within_their_pairs() {
        let mut seen = BTreeSet::new();
        for seed in 0..50 {
            let ties = draw_playoffs(16, &mut Rng::substream(seed, Stream::Draw, 1));
            assert_eq!(ties.len(), 8);
            for (tie, ((a, b), (c, d))) in ties.chunks(2).zip(playoff_pairs(16)) {
                assert_eq!((tie[0].0, tie[1].0), (a, b));
                assert!([(c, d), (d, c)].contains(&(tie[0].1, tie[1].1)), "{tie:?}");
            }
            seen.insert(ties[0]);
        }
        assert_eq!(seen, BTreeSet::from([(9, 23), (9, 24)]));
    }

    #[test]
    fn bracket_splits_each_pair_between_halves() {
        // Pairs of a half in bracket order, then the play-off pair each of them meets.
        for (b, order) in [(16, vec![1, 4, 2, 3]), (8, vec![1, 2])] {
            let mut seen = BTreeSet::new();
            for seed in 0..50 {
                let matches = draw_bracket(b, &mut Rng::substream(seed, Stream::Draw, 1));
                let (top, bottom) = matches.split_at(matches.len() / 2);
                for half in [top, bottom] {
                    let pairs: Vec<u16> = half.iter().map(|m| m.0.div_ceil(2)).collect();
                    assert_eq!(pairs, order);
                }
                let direct: BTreeSet<u16> = matches.iter().map(|m| m.0).collect();
                assert_eq!(direct, (1..=b as u16 / 2).collect());
                let seeds: BTreeSet<u16> = matches.iter().map(|m| m.1).collect();
                assert_eq!(seeds, (b as u16 / 2 + 1..=b as u16).collect());
                for m in &matches {
                    // 1st and 2nd meet the last play-off pair, 3rd and 4th the one before...
                    assert_eq!(
                        m.0.div_ceil(2) + (m.1 - b as u16 / 2).div_ceil(2),
                        b as u16 / 4 + 1
                    );
                }
                seen.insert((matches[0].0, matches[0].1));
            }
            assert_eq!(seen.len(), 4, "both halves and both play-offs are drawn");
        }
    }
}
