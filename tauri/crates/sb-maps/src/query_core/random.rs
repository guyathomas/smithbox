use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// Where the random operators get their numbers from.
pub trait RandomSource {
    /// A number from 0 up to, but not including, 1.
    fn next_f64(&mut self) -> f64;
}

/// Different numbers each time (SplitMix64). Not for secrets.
#[derive(Debug, Clone)]
pub struct Random(u64);

impl Random {
    pub fn new() -> Self {
        // The standard library has no other source of randomness
        Self(RandomState::new().build_hasher().finish())
    }

    /// The same numbers for the same seed.
    pub fn with_seed(seed: u64) -> Self {
        Self(seed)
    }
}

impl Default for Random {
    fn default() -> Self {
        Self::new()
    }
}

impl RandomSource for Random {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        bits ^= bits >> 31;
        // As many bits as an f64 has digits for
        (bits >> 11) as f64 / (1u64 << 53) as f64
    }
}
