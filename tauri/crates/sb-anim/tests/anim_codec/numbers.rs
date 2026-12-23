//! The generator's random numbers.

pub struct Numbers(u64);

impl Numbers {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    pub fn below(&mut self, count: usize) -> usize {
        self.next() as usize % count
    }

    pub fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    /// Changes a few bytes, cuts some off or adds some.
    pub fn damage(&mut self, data: &[u8]) -> Vec<u8> {
        let mut data = data.to_vec();
        match self.below(8) {
            0 => {
                let length = self.below(data.len() + 1);
                data.truncate(length);
                return data;
            }
            1 => {
                let count = self.below(64);
                data.extend((0..count).map(|_| self.next() as u8));
                return data;
            }
            _ => {}
        }
        for _ in 0..=self.below(4) {
            if data.is_empty() {
                break;
            }
            let end = if self.one_in(2) { data.len() } else { data.len().min(0x40) };
            let at = self.below(end);
            data[at] = if self.one_in(2) { self.next() as u8 } else { data[at] ^ 1 << self.below(8) };
        }
        data
    }
}
