use serde::{Deserialize, Serialize};

/// A key of a sequence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FloatTick {
    pub time: f32,
    pub value: f32,
}

/// A key of a sequence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct IntTick {
    pub time: f32,
    pub value: i32,
}

/// A key of a sequence. Of cubic ones the parts are the value, the in tangent and the out tangent, as angles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Float3Tick {
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A key of a sequence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ColorTick {
    pub time: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// A key of a sequence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Color3Tick {
    pub time: f32,
    pub r1: f32,
    pub g1: f32,
    pub b1: f32,
    pub a1: f32,
    pub r2: f32,
    pub g2: f32,
    pub b2: f32,
    pub a2: f32,
    pub r3: f32,
    pub g3: f32,
    pub b3: f32,
    pub a3: f32,
}

impl ColorTick {
    pub(super) fn new(time: f32, v: &[f32; 4]) -> Self {
        Self { time, r: v[0], g: v[1], b: v[2], a: v[3] }
    }

    pub(super) fn values(&self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

impl Color3Tick {
    #[rustfmt::skip]
    pub(super) fn new(time: f32, v: &[f32; 12]) -> Self {
        Self {
            time,
            r1: v[0], g1: v[1], b1: v[2], a1: v[3],
            r2: v[4], g2: v[5], b2: v[6], a2: v[7],
            r3: v[8], g3: v[9], b3: v[10], a3: v[11],
        }
    }

    #[rustfmt::skip]
    pub(super) fn values(&self) -> [f32; 12] {
        [
            self.r1, self.g1, self.b1, self.a1,
            self.r2, self.g2, self.b2, self.a2,
            self.r3, self.g3, self.b3, self.a3,
        ]
    }
}

/// Keys and the range that is stored after them. Minimum and maximum are a guess, from the ranged fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RangedFloat3Ticks {
    pub ticks: Vec<Float3Tick>,
    pub min: f32,
    pub max: f32,
}

/// Keys and the range that is stored after them: two colours, perhaps the minimum and maximum.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RangedColor3Ticks {
    pub ticks: Vec<Color3Tick>,
    pub range: [f32; 8],
}
