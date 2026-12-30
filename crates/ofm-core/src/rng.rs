/// SplitMix64 finalizer.
pub fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// One random stream per subsystem. New variants take an explicit value, never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum Stream {
    WorldGen = 1,
    Calendar = 2,
    Draw = 3,
    Results = 4,
    Lots = 5,
    Weather = 6,
    Referees = 7,
    Discipline = 8,
    Market = 9,
    Generation = 10,
    Character = 11,
    Training = 12,
    Development = 13,
    People = 14,
    Scouting = 15,
    Taste = 16,
    Nations = 17,
}

/// Deterministic SplitMix64 generator: same seed, same sequence, on every platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub const fn from_seed(seed: u64) -> Rng {
        Rng { state: seed }
    }

    /// Independent stream for one subsystem and one key (an entity index, a batch number...).
    pub fn substream(seed: u64, stream: Stream, key: u64) -> Rng {
        debug_assert!(key < 1 << 48, "substream key out of range");
        Rng::from_seed(mix64(seed ^ mix64(((stream as u64) << 48) ^ key)))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.state)
    }

    /// Uniform in `[0, n)` without bias (Lemire's method).
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "below(0)");
        let mut m = (self.next_u64() >> 32) * u64::from(n);
        if (m as u32) < n {
            let threshold = n.wrapping_neg() % n;
            while (m as u32) < threshold {
                m = (self.next_u64() >> 32) * u64::from(n);
            }
        }
        (m >> 32) as u32
    }

    /// Uniform in `[lo, hi]`.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        assert!(lo <= hi, "range({lo}, {hi})");
        let span = i64::from(hi) - i64::from(lo) + 1;
        let offset = match u32::try_from(span) {
            Ok(n) => i64::from(self.below(n)),
            Err(_) => (self.next_u64() >> 32) as i64, // the whole i32 range
        };
        (i64::from(lo) + offset) as i32
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        assert!(!items.is_empty(), "pick from an empty slice");
        &items[self.below(items.len() as u32) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_reference_values() {
        let mut r = Rng::from_seed(0);
        assert_eq!(r.next_u64(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(r.next_u64(), 0x6e78_9e6a_a1b9_65f4);
        assert_eq!(r.next_u64(), 0x06c4_5d18_8009_454f);
        assert_eq!(Rng::from_seed(42).next_u64(), 0xbdd7_3226_2feb_6e95);
    }

    #[test]
    fn substreams_are_reproducible_and_distinct() {
        assert_eq!(
            Rng::substream(42, Stream::WorldGen, 7),
            Rng::substream(42, Stream::WorldGen, 7)
        );
        let mut firsts: Vec<u64> = (0..10_000)
            .map(|k| Rng::substream(42, Stream::WorldGen, k).next_u64())
            .collect();
        firsts.sort_unstable();
        firsts.dedup();
        assert_eq!(firsts.len(), 10_000);
        assert_ne!(
            Rng::substream(42, Stream::WorldGen, 0).next_u64(),
            Rng::substream(43, Stream::WorldGen, 0).next_u64()
        );
    }

    #[test]
    fn new_streams_are_distinct() {
        let first = |s| Rng::substream(42, s, 0).next_u64();
        let all = [
            first(Stream::WorldGen),
            first(Stream::Calendar),
            first(Stream::Draw),
            first(Stream::Results),
            first(Stream::Lots),
        ];
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                assert_ne!(all[i], all[j]);
            }
        }
        assert_eq!(Stream::Lots as u64, 5);
    }

    #[test]
    fn below_stays_in_bounds_and_is_roughly_uniform() {
        let mut r = Rng::from_seed(1);
        let mut counts = [0u32; 6];
        for _ in 0..60_000 {
            counts[r.below(6) as usize] += 1;
        }
        for c in counts {
            assert!((9_000..=11_000).contains(&c), "{counts:?}");
        }
        assert_eq!(r.below(1), 0);
    }

    #[test]
    fn range_is_inclusive() {
        let mut r = Rng::from_seed(3);
        let v: Vec<i32> = (0..1_000).map(|_| r.range(-2, 2)).collect();
        assert!(v.iter().all(|x| (-2..=2).contains(x)));
        assert!(v.contains(&-2) && v.contains(&2));
        assert_eq!(r.range(5, 5), 5);
    }

    #[test]
    #[should_panic]
    fn below_zero_panics() {
        Rng::from_seed(0).below(0);
    }
}
