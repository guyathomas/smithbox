//! The sequences of nodes and records, as curves.

use crate::fx_model::curves;
use sb_fx::fxr1::{Color3Tick, ColorTick, Float3Tick, FloatTick, IntTick};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction as Function, FxrValueType};
use sb_io::{Error, Result};

/// How a sequence goes from key to key, and whether it loops. Both are only in its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape(pub Function, pub bool);

impl Shape {
    pub fn of_node(type_id: i32) -> Self {
        match type_id {
            3 | 9 | 17 => Self(Function::Stepped, false),
            4 | 10 => Self(Function::Stepped, true),
            6 | 12 | 20 | 28 => Self(Function::Linear, true),
            13 | 21 | 29 | 149 | 151 => Self(Function::Hermite, false),
            14 | 22 | 30 | 150 | 152 => Self(Function::Hermite, true),
            _ => Self(Function::Linear, false),
        }
    }

    pub fn of_field(type_id: i32) -> Self {
        match type_id {
            0 => Self(Function::Stepped, false),
            12 => Self(Function::Stepped, true),
            16 => Self(Function::Linear, true),
            8 | 9 | 20 => Self(Function::Hermite, false),
            _ => Self(Function::Linear, false),
        }
    }
}

pub(super) enum Ticks<'a> {
    Int(&'a mut Vec<IntTick>),
    Float(&'a mut Vec<FloatTick>),
    Float3(&'a mut Vec<Float3Tick>),
    Color(&'a mut Vec<ColorTick>),
    Color3(&'a mut Vec<Color3Tick>),
}

pub(super) struct Sequence<'a> {
    pub shape: Shape,
    pub ticks: Ticks<'a>,
}

impl Sequence<'_> {
    pub fn is_color(&self) -> bool {
        matches!(self.ticks, Ticks::Color(_) | Ticks::Color3(_))
    }

    pub fn curve(&self) -> FxrCurve {
        let key = |position, value: &[f32]| FxrKeyframe { position, value: value.to_vec(), r#in: None, out: None };
        let hermite = |position, value: &[f32], r#in: &[f32], out: &[f32]| FxrKeyframe {
            r#in: Some(r#in.to_vec()),
            out: Some(out.to_vec()),
            ..key(position, value)
        };
        let Shape(function, r#loop) = self.shape;
        FxrCurve {
            function,
            r#loop,
            value_type: if self.is_color() { FxrValueType::Vector4 } else { FxrValueType::Scalar },
            keyframes: match &self.ticks {
                Ticks::Int(ticks) => ticks.iter().map(|k| key(k.time, &[k.value as f32])).collect(),
                Ticks::Float(ticks) => ticks.iter().map(|k| key(k.time, &[k.value])).collect(),
                Ticks::Float3(ticks) => ticks.iter().map(|k| hermite(k.time, &[k.x], &[k.y], &[k.z])).collect(),
                Ticks::Color(ticks) => ticks.iter().map(|k| key(k.time, &[k.r, k.g, k.b, k.a])).collect(),
                Ticks::Color3(ticks) => {
                    let key = |k: &Color3Tick| {
                        let (value, r#in) = ([k.r1, k.g1, k.b1, k.a1], [k.r2, k.g2, k.b2, k.a2]);
                        hermite(k.time, &value, &r#in, &[k.r3, k.g3, k.b3, k.a3])
                    };
                    ticks.iter().map(key).collect()
                }
            },
            ..FxrCurve::default()
        }
    }

    /// Changes the keys to those of a curve of the same shape.
    pub fn set(self, shown: &FxrCurve) -> Result<()> {
        let old = self.curve();
        if curves::is_same(&old, shown) {
            return Ok(());
        }
        if (old.function, old.r#loop, old.value_type) != (shown.function, shown.r#loop, shown.value_type) {
            return Err(Error::invalid_operation("Only the keys of this curve can be changed"));
        }
        self.set_keys(&shown.keyframes);
        Ok(())
    }

    /// What the keys lack is 0.
    fn set_keys(self, keys: &[FxrKeyframe]) {
        match self.ticks {
            Ticks::Int(ticks) => {
                let key = |(i, k): (usize, &FxrKeyframe)| IntTick { time: k.position, value: int_of(ticks, i, k) };
                *ticks = keys.iter().enumerate().map(key).collect();
            }
            Ticks::Float(ticks) => {
                *ticks = keys.iter().map(|k| FloatTick { time: k.position, value: at(&k.value, 0) }).collect();
            }
            Ticks::Float3(ticks) => {
                let key = |k: &FxrKeyframe| Float3Tick {
                    time: k.position,
                    x: at(&k.value, 0),
                    y: tangent(&k.r#in, 0),
                    z: tangent(&k.out, 0),
                };
                *ticks = keys.iter().map(key).collect();
            }
            Ticks::Color(ticks) => {
                let key = |k: &FxrKeyframe| {
                    let [r, g, b, a] = [0, 1, 2, 3].map(|i| at(&k.value, i));
                    ColorTick { time: k.position, r, g, b, a }
                };
                *ticks = keys.iter().map(key).collect();
            }
            Ticks::Color3(ticks) => *ticks = keys.iter().map(color3).collect(),
        }
    }
}

fn at(numbers: &[f32], index: usize) -> f32 {
    numbers.get(index).copied().unwrap_or(0.0)
}

fn tangent(tangent: &Option<Vec<f32>>, index: usize) -> f32 {
    at(tangent.as_deref().unwrap_or_default(), index)
}

fn color3(key: &FxrKeyframe) -> Color3Tick {
    let [r1, g1, b1, a1] = [0, 1, 2, 3].map(|i| at(&key.value, i));
    let [r2, g2, b2, a2] = [0, 1, 2, 3].map(|i| tangent(&key.r#in, i));
    let [r3, g3, b3, a3] = [0, 1, 2, 3].map(|i| tangent(&key.out, i));
    Color3Tick { time: key.position, r1, g1, b1, a1, r2, g2, b2, a2, r3, g3, b3, a3 }
}

/// The int of a key. A large one is shown rounded, so if there was a key that showed the same number, it is that one's.
fn int_of(old: &[IntTick], index: usize, key: &FxrKeyframe) -> i32 {
    let shown = at(&key.value, 0);
    let is_same = |old: &&IntTick| old.value as f32 == shown;
    let is_same_key = |old: &&IntTick| is_same(old) && old.time == key.position;
    let at_index = old.get(index);
    let same_key = at_index.filter(is_same_key).or_else(|| old.iter().find(is_same_key));
    same_key.or(at_index.filter(is_same)).map_or_else(|| shown.round_ties_even() as i32, |old| old.value)
}
