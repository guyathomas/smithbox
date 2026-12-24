//! Changes of values.

use super::values::curve;
use super::{no_such_item, no_such_value, DlseEffect};
use crate::fx_model::older::{first, first_of_tangent, has_other_keys, int_keys, set_numbers, Number};
use crate::fx_model::{ItemId, ValuePath};
use sb_fx::ffxdlse::{Param, ParamBody, PrimitiveColor, TickColor, TickColor3, TickFloat, TickFloat3, TickInt};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe};
use sb_io::Result;

impl DlseEffect {
    fn param_mut(&mut self, action: ItemId, path: ValuePath) -> Result<&mut Param> {
        let (list, _) = self.find_list_mut(action).ok_or_else(no_such_item)?;
        let param = list.params.get_mut(path.index).ok_or_else(no_such_value)?;
        (0..path.inner).try_fold(param, |param, _| match &mut param.body {
            ParamBody::Param82 { param, .. } | ParamBody::Param84 { param, .. } => Ok(&mut **param),
            _ => Err(no_such_value()),
        })
    }

    pub(super) fn change_numbers(&mut self, action: ItemId, path: ValuePath, shown: &[f64]) -> Result<()> {
        let numbers = numbers_mut(&mut self.param_mut(action, path)?.body);
        if numbers.is_empty() {
            return Err(no_such_value());
        }
        set_numbers(numbers, shown)
    }

    pub(super) fn change_curve(&mut self, action: ItemId, path: ValuePath, shown: &FxrCurve) -> Result<()> {
        let (schema, game) = (self.schema.clone(), self.game);
        let param = self.param_mut(action, path)?;
        let old = curve(param, &schema, game).ok_or_else(no_such_value)?;
        if has_other_keys(&old, shown)? {
            set_keys(&mut param.body, &shown.keyframes);
        }
        Ok(())
    }

    pub(super) fn change_list(&mut self, action: ItemId, path: ValuePath, list: &[i32]) -> Result<()> {
        let ParamBody::Param2 { ints } = &mut self.param_mut(action, path)?.body else { return Err(no_such_value()) };
        *ints = list.to_vec();
        Ok(())
    }
}

/// The numbers of a constant. Empty if it is something else.
fn numbers_mut(body: &mut ParamBody) -> Vec<Number<'_>> {
    fn channels(color: &mut PrimitiveColor) -> impl Iterator<Item = Number<'_>> {
        [&mut color.r, &mut color.g, &mut color.b, &mut color.a].into_iter().map(Number::Float)
    }
    match body {
        ParamBody::Param1 { int: number }
        | ParamBody::Param40 { texture_id: number }
        | ParamBody::Param41 { unk04: number }
        | ParamBody::Param68 { sound_id: number }
        | ParamBody::Param69 { unk04: number } => vec![Number::Int(number)],
        ParamBody::Param7 { float: number } | ParamBody::Param70 { tick: number } => vec![Number::Float(number)],
        ParamBody::Param79 { int1, int2 } => vec![Number::Int(int1), Number::Int(int2)],
        ParamBody::Param81 { float1: a, float2: b } | ParamBody::Param85 { tick1: a, tick2: b } => {
            vec![Number::Float(a), Number::Float(b)]
        }
        ParamBody::Param15 { color } => channels(color).collect(),
        ParamBody::Param83 { color1, color2 } => channels(color1).chain(channels(color2)).collect(),
        _ => Vec::new(),
    }
}

/// Changes a sequence to other keys. What they lack is 0.
fn set_keys(body: &mut ParamBody, keys: &[FxrKeyframe]) {
    match body {
        ParamBody::Param5 { tick_ints } | ParamBody::Param6 { tick_ints } => {
            let ints = int_keys(tick_ints.iter().map(|k| (k.tick, k.int)), keys);
            *tick_ints = ints.into_iter().map(|(tick, int)| TickInt { tick, int }).collect();
        }
        ParamBody::Param9 { tick_floats } | ParamBody::Param11 { tick_floats } | ParamBody::Param12 { tick_floats } => {
            let key = |key: &FxrKeyframe| {
                let [float] = first(&key.value);
                TickFloat { tick: key.position, float }
            };
            *tick_floats = keys.iter().map(key).collect();
        }
        ParamBody::Param13 { tick_float3s } => {
            let key = |key: &FxrKeyframe| {
                let ([float1], [float2]) = (first(&key.value), first_of_tangent(&key.r#in));
                let [float3] = first_of_tangent(&key.out);
                TickFloat3 { tick: key.position, float1, float2, float3 }
            };
            *tick_float3s = keys.iter().map(key).collect();
        }
        ParamBody::Param17 { tick_colors }
        | ParamBody::Param18 { tick_colors }
        | ParamBody::Param19 { tick_colors }
        | ParamBody::Param20 { tick_colors } => {
            tick_colors.resize(keys.len(), TickColor::default());
            for (old, key) in tick_colors.iter_mut().zip(keys) {
                old.tick = key.position;
                set_color(&mut old.color, first(&key.value));
            }
        }
        ParamBody::Param21 { tick_color3s } => {
            tick_color3s.resize(keys.len(), TickColor3::default());
            for (old, key) in tick_color3s.iter_mut().zip(keys) {
                old.tick = key.position;
                set_color(&mut old.color1, first(&key.value));
                set_color(&mut old.color2, first_of_tangent(&key.r#in));
                set_color(&mut old.color3, first_of_tangent(&key.out));
            }
        }
        _ => {}
    }
}

/// Keeps the object's version.
fn set_color(color: &mut PrimitiveColor, channels: [f32; 4]) {
    [color.r, color.g, color.b, color.a] = channels;
}
