//! The values of an action by name, as the definitions need them.

use crate::fx_model::{FxActionRole, FxContent, FxEffect, FxValue as Shown, ItemId};
use crate::fx_runtime::{FxArgument, FxValue};
use indexmap::IndexMap;
use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction, FxrValueType};
use sb_io::{Vector3, Vector4};

pub(super) struct Action {
    pub id: ItemId,
    pub type_id: i32,
    pub name: Option<String>,
    /// Its own values, then those of its records.
    values: Vec<Shown>,
    own_count: usize,
    /// Of the values that turn, whether they are stored in radians. Only for its own.
    is_radians: Vec<bool>,
    /// The first value of each name, in lower case.
    names: IndexMap<String, usize>,
}

/// The numbers of a constant.
pub(super) fn numbers(value: &Shown) -> Option<&[f64]> {
    match &value.content {
        FxContent::Numbers(numbers) => Some(numbers),
        _ => None,
    }
}

pub(super) fn first_number(value: &Shown) -> Option<f64> {
    numbers(value)?.first().copied()
}

/// Whether the schema doesn't name a value, but only numbers it.
pub(super) fn is_numbered(name: &str) -> bool {
    let is_kind = |kind: &str| ["unk", "texture", "sound", "effect", "action", "param"].contains(&kind);
    let split = name.len().checked_sub(2).and_then(|at| name.split_at_checked(at));
    split.is_some_and(|(kind, number)| is_kind(kind) && number.bytes().all(|byte| byte.is_ascii_digit()))
}

impl Action {
    /// With only its own values.
    pub fn read(effect: &FxEffect, schema: &FfxSchema, game: FfxGame, id: ItemId) -> Option<Self> {
        let action = effect.action(id)?;
        let values = effect.values(id)?;
        let slots = schema.layout(action.type_id, game).map(|layout| layout.for_count(values.len()));
        let units = slots.iter().flat_map(|slots| slots.iter()).map(|slot| slot.unit.as_deref() == Some("radians"));
        let mut names = IndexMap::new();
        for (i, value) in values.iter().enumerate() {
            names.entry(value.name.to_ascii_lowercase()).or_insert(i);
        }
        Some(Self {
            id,
            type_id: action.type_id,
            name: action.name,
            own_count: values.len(),
            is_radians: units.collect(),
            values,
            names,
        })
    }

    /// Also with the values of its particle record, which DS1 and BB have.
    pub fn read_all(effect: &FxEffect, schema: &FfxSchema, game: FfxGame, id: ItemId) -> Option<Self> {
        let mut action = Self::read(effect, schema, game, id)?;
        // DS2's executable reads a15000 exactly as a71, whose slots have the same types. So the names of a71 are taken
        // where its own are missing, as for the duration and the colour.
        if let Some(layout) = schema.layout(71, game).filter(|_| action.type_id == 15000) {
            for (i, slot) in layout.params.iter().enumerate().take(action.own_count) {
                if let Some(name) = slot.name.as_deref().filter(|name| !is_numbered(name)) {
                    action.names.entry(name.to_ascii_lowercase()).or_insert(i);
                }
            }
        }
        for call in effect.action(id)?.calls {
            let is_record = effect.action(call).is_some_and(|call| call.role == FxActionRole::ActionData);
            for value in is_record.then(|| effect.values(call)).flatten().into_iter().flatten() {
                action.names.entry(value.name.to_ascii_lowercase()).or_insert(action.values.len());
                action.values.push(value);
            }
        }
        Some(action)
    }

    /// Without those of its records.
    pub fn own_values(&self) -> &[Shown] {
        &self.values[..self.own_count]
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.names.get(&name.to_ascii_lowercase()).copied()
    }

    pub fn has(&self, name: &str) -> bool {
        self.index(name).is_some()
    }

    pub fn get(&self, name: &str) -> Option<&Shown> {
        self.values.get(self.index(name)?)
    }

    /// The value with the first of these names that there is.
    pub fn first(&self, names: &[&str]) -> Option<&Shown> {
        names.iter().find_map(|name| self.get(name))
    }

    /// The first value that is the ID of a resource, such as a texture.
    pub fn resource(&self, kind: &str) -> Option<&Shown> {
        let named = self.names.values().filter_map(|&i| self.values.get(i));
        self.own_values().iter().chain(named).find(|value| value.resource.as_deref() == Some(kind))
    }

    /// Its first number. None if it isn't a constant.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name).and_then(first_number)
    }

    pub fn int(&self, name: &str, default: i32) -> i32 {
        self.number(name).map_or(default, |number| number as i32)
    }

    pub fn float(&self, name: &str, default: f32) -> f32 {
        self.number(name).map_or(default, |number| number as f32)
    }

    pub fn bool(&self, name: &str) -> bool {
        self.float(name, 0.0) != 0.0
    }

    /// From three values whose names end in X, Y and Z.
    pub fn vector3(&self, prefix: &str) -> Vector3 {
        let [x, y, z] = ["X", "Y", "Z"].map(|axis| self.float(&format!("{prefix}{axis}"), 0.0));
        Vector3::new(x, y, z)
    }

    pub fn vector4(&self, name: &str) -> Vector4 {
        match self.get(name).and_then(numbers) {
            Some(&[x, y, z, w, ..]) => Vector4::new(x as f32, y as f32, z as f32, w as f32),
            _ => Vector4::ZERO,
        }
    }

    pub fn value(&self, name: &str, argument: FxArgument) -> Option<FxValue> {
        value(self.get(name)?, argument)
    }

    /// The value along the particle's age.
    pub fn aged(&self, name: &str) -> Option<FxValue> {
        self.value(name, FxArgument::ParticleAge)
    }

    /// The first of these that there is, along the particle's age.
    pub fn first_aged(&self, names: &[&str]) -> Option<FxValue> {
        value(self.first(names)?, FxArgument::ParticleAge)
    }

    /// An angle or a speed of turning in degrees. They are stored in degrees unless the schema says radians: DS2's a71
    /// has radians, but its a15000 and a15001 degrees, so it isn't the same for a whole game.
    pub fn angle(&self, name: &str, argument: FxArgument) -> Option<FxValue> {
        let index = self.index(name)?;
        let mut curve = curve(self.values.get(index)?)?;
        if index < self.own_count && self.is_radians.get(index) == Some(&true) {
            for component in 0..curve.components() {
                curve.scale_component(component, 180.0 / std::f64::consts::PI);
            }
        }
        Some(FxValue::from_curve(curve, argument))
    }

    /// A colour along the particle's age: one value, or four whose names end in R, G, B and A.
    pub fn color(&self, name: &str) -> Option<FxValue> {
        if self.has(name) {
            return self.aged(name);
        }
        self.channels(["R", "G", "B", "A"].map(|channel| format!("{name}{channel}")))
    }

    /// A colour from four values. Each is a constant or a curve.
    pub fn channels<S: AsRef<str>>(&self, names: [S; 4]) -> Option<FxValue> {
        let curves: Option<Vec<_>> = names.iter().map(|name| curve(self.get(name.as_ref())?)).collect();
        let curves = curves?;
        let at = |time: f32| -> Vec<f32> {
            curves.iter().map(|curve| curve.evaluate(time).first().copied().unwrap_or(0.0)).collect()
        };
        if curves.iter().all(is_constant) {
            return Some(FxValue::constant(&at(0.0)));
        }

        // One curve with a key at each time where any channel has one, straight between them
        let times = curves.iter().flat_map(|curve| {
            let keys = if is_constant(curve) { &[][..] } else { &curve.keyframes };
            keys.iter().map(|key| key.position).chain(is_constant(curve).then_some(0.0))
        });
        let mut times: Vec<f32> = times.collect();
        times.sort_by(f32::total_cmp);
        times.dedup();
        let curve = FxrCurve {
            function: FxrPropertyFunction::Linear,
            value_type: FxrValueType::Vector4,
            r#loop: curves.iter().any(|curve| curve.r#loop),
            keyframes: times
                .into_iter()
                .map(|time| FxrKeyframe { position: time, value: at(time), ..FxrKeyframe::default() })
                .collect(),
            ..FxrCurve::default()
        };
        Some(FxValue::from_curve(curve, FxArgument::ParticleAge))
    }
}

fn is_constant(curve: &FxrCurve) -> bool {
    matches!(curve.function, FxrPropertyFunction::Zero | FxrPropertyFunction::One | FxrPropertyFunction::Constant)
}

fn curve(value: &Shown) -> Option<FxrCurve> {
    match &value.content {
        // (provisional) The number that a value is wrapped with is how much it varies, not a factor: DS2 has scales of
        // 1 with 0, and speeds of 3.75 with 0.2. The variation is left out.
        FxContent::Wrapped { inner, .. } => curve(inner),
        FxContent::Curve(content) => {
            let mut curve = content.curve.clone();
            // A loop without a length has no value in the games of FXR3. The older ones use it as a constant: BB's
            // a10000 has such zeros for the acceleration, and without a value all its particles would be gone.
            if curve.r#loop && curve.sequence_duration() == 0.0 {
                curve.r#loop = false;
            }
            Some(curve)
        }
        FxContent::Numbers(numbers) if !numbers.is_empty() => {
            let numbers: Vec<_> = numbers.iter().take(4).map(|&number| number as f32).collect();
            Some(FxValue::constant(&numbers).curve().clone())
        }
        _ => None,
    }
}

pub(super) fn value(value: &Shown, argument: FxArgument) -> Option<FxValue> {
    Some(FxValue::from_curve(curve(value)?, argument))
}

/// A time in seconds. One that starts negative means without an end, and is -1.
pub(super) fn seconds(value: &Shown) -> Option<FxValue> {
    let curve = curve(value)?;
    let first = curve.constant.as_ref().and_then(|constant| constant.first());
    if is_constant(&curve) && first.is_some_and(|&first| first < 0.0) {
        return Some(FxValue::constant(&[-1.0]));
    }
    Some(FxValue::from_curve(curve, FxArgument::ActiveTime))
}

/// How long a particle lives. Two numbers are a range, of which it is the middle, as a config has one life for all its
/// particles. The times of nodes use the first number instead, as theirs aren't known to be ranges.
pub(super) fn life(value: &Shown) -> Option<FxValue> {
    let is_range = value.file_type.as_ref().is_some_and(|file_type| file_type.name.as_deref() == Some("Tick2"));
    match numbers(value) {
        Some(&[min, max]) if is_range => {
            let middle = if min < 0.0 { -1.0 } else { (min as f32 + max as f32) / 2.0 };
            Some(FxValue::constant(&[middle]))
        }
        _ => seconds(value),
    }
}
