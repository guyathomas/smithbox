//! Random numbers that a seed gives in .NET too.

/// The random numbers of .NET's `new Random(seed)`: the subtractive generator of Knuth, with the constants that .NET
/// keeps for programs that rely on what a seed gives.
#[derive(Debug, Clone)]
pub struct Random {
    seeds: [i32; 56],
    next: usize,
    next_p: usize,
}

impl Random {
    pub fn new(seed: i32) -> Self {
        let mut seeds = [0_i32; 56];
        let mut last = 161_803_398_i32.wrapping_sub(seed.checked_abs().unwrap_or(i32::MAX));
        let mut value = 1_i32;
        seeds[55] = last;
        let mut at = 0;
        for _ in 1..55 {
            at = (at + 21) % 55;
            seeds[at] = value;
            value = last.wrapping_sub(value);
            if value < 0 {
                value = value.wrapping_add(i32::MAX);
            }
            last = seeds[at];
        }
        for _ in 1..5 {
            for i in 1..56 {
                let n = (i + 30) % 55;
                seeds[i] = seeds[i].wrapping_sub(seeds[1 + n]);
                if seeds[i] < 0 {
                    seeds[i] = seeds[i].wrapping_add(i32::MAX);
                }
            }
        }
        Self { seeds, next: 0, next_p: 21 }
    }

    /// From 0 up to `i32::MAX`, which is left out.
    fn sample(&mut self) -> i32 {
        let step = |index: usize| if index >= 55 { 1 } else { index + 1 };
        self.next = step(self.next);
        self.next_p = step(self.next_p);
        let mut value = self.seeds[self.next].wrapping_sub(self.seeds[self.next_p]);
        if value == i32::MAX {
            value -= 1;
        }
        if value < 0 {
            value = value.wrapping_add(i32::MAX);
        }
        self.seeds[self.next] = value;
        value
    }

    /// `NextDouble`: from 0 up to 1, which is left out.
    pub fn next_f64(&mut self) -> f64 {
        f64::from(self.sample()) * (1.0 / f64::from(i32::MAX))
    }

    /// `Next`: from 0 up to a number, which is left out. Always 0 for 0.
    pub fn below(&mut self, end: usize) -> usize {
        (self.next_f64() * end as f64) as usize
    }

    /// `NextSingle`: from 0 up to 1, which is left out.
    pub fn next_f32(&mut self) -> f32 {
        loop {
            let value = self.next_f64() as f32;
            // The highest ones round up to 1
            if value < 1.0 {
                return value;
            }
        }
    }
}
