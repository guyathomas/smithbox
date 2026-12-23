//! The sequences of nodes and records, as curves.

use crate::fx_model::older::{first, first_of_tangent, has_other_keys, hermite_key, int_keys, key, Shape};
use sb_fx::fxr1::{Color3Tick, ColorTick, Float3Tick, FloatTick, IntTick};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction as Function};
use sb_io::Result;

/// The shape of a type of field, which has other numbers than the nodes.
pub(super) fn shape_of_field(type_id: i32) -> Shape {
    match type_id {
        0 => Shape(Function::Stepped, false),
        12 => Shape(Function::Stepped, true),
        16 => Shape(Function::Linear, true),
        8 | 9 | 20 => Shape(Function::Hermite, false),
        _ => Shape(Function::Linear, false),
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
        let keys = match &self.ticks {
            Ticks::Int(ticks) => ticks.iter().map(|k| key(k.time, &[k.value as f32])).collect(),
            Ticks::Float(ticks) => ticks.iter().map(|k| key(k.time, &[k.value])).collect(),
            Ticks::Float3(ticks) => ticks.iter().map(|k| hermite_key(k.time, &[k.x], &[k.y], &[k.z])).collect(),
            Ticks::Color(ticks) => ticks.iter().map(|k| key(k.time, &[k.r, k.g, k.b, k.a])).collect(),
            Ticks::Color3(ticks) => {
                let key = |k: &Color3Tick| {
                    let (value, r#in) = ([k.r1, k.g1, k.b1, k.a1], [k.r2, k.g2, k.b2, k.a2]);
                    hermite_key(k.time, &value, &r#in, &[k.r3, k.g3, k.b3, k.a3])
                };
                ticks.iter().map(key).collect()
            }
        };
        self.shape.curve(self.is_color(), keys)
    }

    /// Changes the keys to those of a curve of the same shape.
    pub fn set(self, shown: &FxrCurve) -> Result<()> {
        if has_other_keys(&self.curve(), shown)? {
            self.set_keys(&shown.keyframes);
        }
        Ok(())
    }

    /// What the keys lack is 0.
    fn set_keys(self, keys: &[FxrKeyframe]) {
        match self.ticks {
            Ticks::Int(ticks) => {
                let ints = int_keys(ticks.iter().map(|k| (k.time, k.value)), keys);
                *ticks = ints.into_iter().map(|(time, value)| IntTick { time, value }).collect();
            }
            Ticks::Float(ticks) => {
                let key = |k: &FxrKeyframe| {
                    let [value] = first(&k.value);
                    FloatTick { time: k.position, value }
                };
                *ticks = keys.iter().map(key).collect();
            }
            Ticks::Float3(ticks) => {
                let key = |k: &FxrKeyframe| {
                    let ([x], [y], [z]) = (first(&k.value), first_of_tangent(&k.r#in), first_of_tangent(&k.out));
                    Float3Tick { time: k.position, x, y, z }
                };
                *ticks = keys.iter().map(key).collect();
            }
            Ticks::Color(ticks) => {
                let key = |k: &FxrKeyframe| {
                    let [r, g, b, a] = first(&k.value);
                    ColorTick { time: k.position, r, g, b, a }
                };
                *ticks = keys.iter().map(key).collect();
            }
            Ticks::Color3(ticks) => *ticks = keys.iter().map(color3).collect(),
        }
    }
}

fn color3(key: &FxrKeyframe) -> Color3Tick {
    let [r1, g1, b1, a1] = first(&key.value);
    let [r2, g2, b2, a2] = first_of_tangent(&key.r#in);
    let [r3, g3, b3, a3] = first_of_tangent(&key.out);
    Color3Tick { time: key.position, r1, g1, b1, a1, r2, g2, b2, a2, r3, g3, b3, a3 }
}
