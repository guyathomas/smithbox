//! Brightness and colour, as packed video formats store them.

/// The numbers for one depth of the channels, scaled by a power of two.
pub(crate) struct Yuv {
    shift: u32,
    black: i64,
    gray: i64,
    /// The largest value of a channel.
    pub largest: i64,
    brightness: i64,
    red_v: i64,
    green_u: i64,
    green_v: i64,
    blue_u: i64,
    to_y: [i64; 3],
    to_u: [i64; 3],
    to_v: [i64; 3],
}

pub(crate) const YUV_8: Yuv = Yuv {
    shift: 8,
    black: 16,
    gray: 128,
    largest: 255,
    brightness: 298,
    red_v: 409,
    green_u: -100,
    green_v: -208,
    blue_u: 516,
    to_y: [66, 129, 25],
    to_u: [-38, -74, 112],
    to_v: [112, -94, -18],
};

pub(crate) const YUV_10: Yuv = Yuv {
    shift: 16,
    black: 64,
    gray: 512,
    largest: 1023,
    brightness: 76533,
    red_v: 104_905,
    green_u: -25747,
    green_v: -53425,
    blue_u: 132_590,
    to_y: [16780, 32942, 6544],
    to_u: [-9683, -19017, 28700],
    to_v: [28700, -24033, -4667],
};

pub(crate) const YUV_16: Yuv = Yuv {
    shift: 16,
    black: 4096,
    gray: 32768,
    largest: 65535,
    brightness: 76607,
    red_v: 105_006,
    green_u: -25772,
    green_v: -53477,
    blue_u: 132_718,
    to_y: [16763, 32910, 6537],
    to_u: [-9674, -18998, 28672],
    to_v: [28672, -24010, -4662],
};

impl Yuv {
    /// Red, green and blue from 0 to 1.
    pub fn decode(&self, y: i64, u: i64, v: i64) -> [f32; 3] {
        let light = self.brightness * (y - self.black) + (1 << (self.shift - 1));
        let (u, v) = (u - self.gray, v - self.gray);
        [self.red_v * v, self.green_u * u + self.green_v * v, self.blue_u * u]
            .map(|color| ((light + color) >> self.shift).clamp(0, self.largest) as f32 / self.largest as f32)
    }

    /// Brightness and the two colours, not limited to the range of a channel yet.
    pub fn encode(&self, rgb: [i64; 3]) -> [i64; 3] {
        let half = 1 << (self.shift - 1);
        let channel = |factors: [i64; 3], zero: i64| {
            ((factors[0] * rgb[0] + factors[1] * rgb[1] + factors[2] * rgb[2] + half) >> self.shift) + zero
        };
        [channel(self.to_y, self.black), channel(self.to_u, self.gray), channel(self.to_v, self.gray)]
    }
}
