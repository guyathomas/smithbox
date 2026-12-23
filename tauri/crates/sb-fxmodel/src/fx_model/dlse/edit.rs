//! Changes of values.

use super::values::curve;
use super::{no_such_item, no_such_value, DlseEffect};
use crate::fx_model::{curves, ItemId, ValuePath};
use sb_fx::ffxdlse::{Param, ParamBody, PrimitiveColor, TickColor, TickColor3, TickFloat, TickFloat3, TickInt};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe};
use sb_io::{Error, Result};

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
        if numbers.len() != shown.len() {
            return Err(Error::invalid_operation(format!("The value has {} numbers", numbers.len())));
        }
        numbers.into_iter().zip(shown).for_each(|(number, &shown)| number.set(shown));
        Ok(())
    }

    pub(super) fn change_curve(&mut self, action: ItemId, path: ValuePath, shown: &FxrCurve) -> Result<()> {
        let (schema, game) = (self.schema.clone(), self.game);
        let param = self.param_mut(action, path)?;
        let old = curve(param, &schema, game).ok_or_else(no_such_value)?;
        if curves::is_same(&old, shown) {
            return Ok(());
        }
        if (old.function, old.r#loop, old.value_type) != (shown.function, shown.r#loop, shown.value_type) {
            return Err(Error::invalid_operation("Only the keys of this curve can be changed"));
        }
        set_keys(&mut param.body, &shown.keyframes);
        Ok(())
    }

    pub(super) fn change_list(&mut self, action: ItemId, path: ValuePath, list: &[i32]) -> Result<()> {
        let ParamBody::Param2 { ints } = &mut self.param_mut(action, path)?.body else { return Err(no_such_value()) };
        *ints = list.to_vec();
        Ok(())
    }
}

/// A number of a constant.
enum Number<'a> {
    Int(&'a mut i32),
    Float(&'a mut f32),
}

impl Number<'_> {
    /// One that is as it was isn't converted, so that it stays exactly the same.
    fn set(self, shown: f64) {
        let is_same = |old: f64| old == shown || old.to_bits() == shown.to_bits();
        match self {
            Self::Int(int) if !is_same((*int).into()) => *int = shown.round_ties_even() as i32,
            Self::Float(float) if !is_same((*float).into()) => *float = shown as f32,
            _ => {}
        }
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
    let value = |key: &FxrKeyframe| key.value.first().copied().unwrap_or(0.0);
    let tangent = |tangent: &Option<Vec<f32>>| tangent.as_ref().and_then(|t| t.first()).copied().unwrap_or(0.0);
    match body {
        ParamBody::Param5 { tick_ints } | ParamBody::Param6 { tick_ints } => {
            let key = |(i, key): (usize, &FxrKeyframe)| TickInt { tick: key.position, int: int_of(tick_ints, i, key) };
            *tick_ints = keys.iter().enumerate().map(key).collect();
        }
        ParamBody::Param9 { tick_floats } | ParamBody::Param11 { tick_floats } | ParamBody::Param12 { tick_floats } => {
            *tick_floats = keys.iter().map(|key| TickFloat { tick: key.position, float: value(key) }).collect();
        }
        ParamBody::Param13 { tick_float3s } => {
            let key = |key: &FxrKeyframe| TickFloat3 {
                tick: key.position,
                float1: value(key),
                float2: tangent(&key.r#in),
                float3: tangent(&key.out),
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
                set_color(&mut old.color, &key.value);
            }
        }
        ParamBody::Param21 { tick_color3s } => {
            tick_color3s.resize(keys.len(), TickColor3::default());
            for (old, key) in tick_color3s.iter_mut().zip(keys) {
                old.tick = key.position;
                set_color(&mut old.color1, &key.value);
                set_color(&mut old.color2, key.r#in.as_deref().unwrap_or_default());
                set_color(&mut old.color3, key.out.as_deref().unwrap_or_default());
            }
        }
        _ => {}
    }
}

/// Keeps the object's version.
fn set_color(color: &mut PrimitiveColor, channels: &[f32]) {
    let channel = |i: usize| channels.get(i).copied().unwrap_or(0.0);
    (color.r, color.g, color.b, color.a) = (channel(0), channel(1), channel(2), channel(3));
}

/// The int of a key. A large one is shown rounded, so if there was a key that showed the same number, it is that one's.
fn int_of(old: &[TickInt], index: usize, key: &FxrKeyframe) -> i32 {
    let shown = key.value.first().copied().unwrap_or(0.0);
    let is_same = |old: &&TickInt| old.int as f32 == shown;
    let is_same_key = |old: &&TickInt| is_same(old) && old.tick == key.position;
    let at_index = old.get(index);
    let same_key = at_index.filter(is_same_key).or_else(|| old.iter().find(is_same_key));
    same_key.or(at_index.filter(is_same)).map_or_else(|| shown.round_ties_even() as i32, |old| old.int)
}
