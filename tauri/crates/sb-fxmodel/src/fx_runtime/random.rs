/// 2 to the power of -24: a hash's upper 24 bits as a number from 0 to 1.
const FRACTION: f32 = 1.0 / 16_777_216.0;

/// A small random source. The same seed gives the same effect.
#[derive(Debug, Clone)]
pub struct FxRandom {
    state: u32,
}

impl FxRandom {
    pub fn new(seed: u32) -> Self {
        Self { state: if seed == 0 { 0x6D2B_79F5 } else { seed } }
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// From 0 to below 1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * FRACTION
    }

    /// From -1 to below 1.
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ x >> 16
}

/// A number from 0 to below 1 that is always the same for a particle's seed and what it is used for.
pub fn hash_unit(instance: u32, seed: u32) -> f32 {
    (hash(instance.wrapping_mul(0x9E37_79B9) ^ seed) >> 8) as f32 * FRACTION
}

/// The same, from -1 to below 1.
pub fn hash_signed(instance: u32, seed: u32) -> f32 {
    hash_unit(instance, seed) * 2.0 - 1.0
}
