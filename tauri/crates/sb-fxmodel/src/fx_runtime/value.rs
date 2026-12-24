use super::random::{hash_signed, hash_unit};
use super::FxHost;

use sb_fx::fxr3::{
    curve_factor, FxrAction, FxrActionView, FxrCurve, FxrModifier, FxrProperty, FxrPropertyFunction, FxrValueType,
};
use sb_io::{Result, Vector3, Vector4};
use std::borrow::Cow;

/// What a value's curve goes along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxArgument {
    /// Always 0.
    #[default]
    Constant0,
    ActiveTime,
    ParticleAge,
    EmissionTime,
}

/// What a value depends on.
#[derive(Clone, Copy, Default)]
pub struct FxEvalContext<'a> {
    /// The seconds since the node's delay ended.
    pub active_time: f32,
    pub particle_age: f32,
    /// The node's active time when the particle was emitted.
    pub emission_time: f32,
    /// What the random modifiers depend on: the particle's or the node's seed.
    pub seed: u32,
    /// Where external values come from. Without it, the modifiers that read them do nothing.
    pub host: Option<&'a dyn FxHost>,
}

/// A value of an action that is ready to evaluate, in the units it is shown in.
#[derive(Debug, Clone, PartialEq)]
pub struct FxValue {
    curve: FxrCurve,
    /// The curve's value, if it is always the same.
    constant: Option<[f32; 4]>,
    /// What each component is multiplied by, after the modifiers.
    factors: [f32; 4],
    argument: FxArgument,
    modifiers: Vec<FxValueModifier>,
}

/// What changes a value for each particle or by an external value. Lists have one number for each component.
#[derive(Debug, Clone, PartialEq)]
pub enum FxValueModifier {
    /// Adds up to `max` in either direction.
    RandomDelta { seeds: [u32; 4], max: [f32; 4] },
    /// Adds a number between `min` and `max`.
    RandomRange { seeds: [u32; 4], min: [f32; 4], max: [f32; 4] },
    /// Adds up to `max` times the value in either direction.
    RandomFraction { seeds: [u32; 4], max: [f32; 4] },
    /// Multiplies by a curve that goes along an external value.
    External { id: i32, factor: Option<FxrCurve> },
    /// Does nothing.
    Unknown(i32),
}

impl FxArgument {
    fn from_name(name: &str) -> Self {
        match name {
            "ActiveTime" => Self::ActiveTime,
            "ParticleAge" => Self::ParticleAge,
            "EmissionTime" => Self::EmissionTime,
            _ => Self::Constant0,
        }
    }
}

impl FxEvalContext<'_> {
    pub fn argument(&self, argument: FxArgument) -> f32 {
        match argument {
            FxArgument::Constant0 => 0.0,
            FxArgument::ActiveTime => self.active_time,
            FxArgument::ParticleAge => self.particle_age,
            FxArgument::EmissionTime => self.emission_time,
        }
    }
}

impl FxValue {
    fn new(curve: FxrCurve, factors: [f32; 4], argument: FxArgument) -> Self {
        let constant = is_constant(&curve).then(|| evaluate_curve(&curve, 0.0));
        Self { curve, constant, factors, argument, modifiers: Vec::new() }
    }

    /// The same value at all times, with 1 to 4 components.
    pub fn constant(value: &[f32]) -> Self {
        let curve = FxrCurve {
            function: FxrPropertyFunction::Constant,
            value_type: FxrValueType::from_bits(value.len().clamp(1, 4) as u16 - 1),
            constant: Some(value.to_vec()),
            ..FxrCurve::default()
        };
        Self::new(curve, [1.0; 4], FxArgument::Constant0)
    }

    /// A curve in the units it is shown in.
    pub fn from_curve(curve: FxrCurve, argument: FxArgument) -> Self {
        Self::new(curve, [1.0; 4], argument)
    }

    /// A property of an action, or its default if the action doesn't have it. None if it isn't a property, or is damaged.
    pub(super) fn read(view: &FxrActionView<'_, &FxrAction>, name: &str) -> Option<Self> {
        let property = match view.get_property(name).ok()? {
            Some(property) => Cow::Borrowed(property),
            None => Cow::Owned(view.default_property(name)),
        };
        Self::from_property(view, name, &property).ok()
    }

    fn from_property(view: &FxrActionView<'_, &FxrAction>, name: &str, property: &FxrProperty) -> Result<Self> {
        let curve = FxrCurve::decode(property)?;
        let conversions = view.conversions_of(name);
        let factors = std::array::from_fn(|i| curve_factor(&conversions, i) as f32);
        let argument = view.describe(name).and_then(|prop| prop.argument.as_deref());
        let components = curve.components();
        let mut value = Self::new(curve, factors, argument.map_or(FxArgument::Constant0, FxArgument::from_name));
        for modifier in &property.modifiers {
            value.modifiers.push(FxValueModifier::read(modifier, components)?);
        }
        Ok(value)
    }

    pub fn curve(&self) -> &FxrCurve {
        &self.curve
    }

    pub fn argument(&self) -> FxArgument {
        self.argument
    }

    pub fn modifiers(&self) -> &[FxValueModifier] {
        &self.modifiers
    }

    pub fn components(&self) -> usize {
        self.curve.components()
    }

    pub fn is_constant(&self) -> bool {
        self.constant.is_some() && self.modifiers.is_empty()
    }

    /// All components, with 0 for those it doesn't have.
    pub fn evaluate(&self, context: &FxEvalContext) -> [f32; 4] {
        let mut value = self.constant.unwrap_or_else(|| evaluate_curve(&self.curve, context.argument(self.argument)));
        let (components, _) = value.split_at_mut(self.components());
        for modifier in &self.modifiers {
            modifier.apply(components, context);
        }
        for (component, factor) in components.iter_mut().zip(self.factors) {
            *component *= factor;
        }
        value
    }

    pub fn scalar(&self, context: &FxEvalContext) -> f32 {
        self.evaluate(context)[0]
    }

    pub fn vector3(&self, context: &FxEvalContext) -> Vector3 {
        let [x, y, z, _] = self.evaluate(context);
        Vector3::new(x, y, z)
    }

    pub fn vector4(&self, context: &FxEvalContext) -> Vector4 {
        let [x, y, z, w] = self.evaluate(context);
        Vector4::new(x, y, z, w)
    }
}

impl FxValueModifier {
    /// Fails if the curve for an external value is damaged. Missing fields are 0.
    fn read(modifier: &FxrModifier, components: usize) -> Result<Self> {
        let word = |i: usize| modifier.fields.get(i).copied().unwrap_or(0);
        let seeds = || std::array::from_fn(|i| if i < components { word(i) } else { 0 });
        // The lists are as long as the value has components
        let list = |n: usize| {
            std::array::from_fn(|i| if i < components { f32::from_bits(word(n * components + i)) } else { 0.0 })
        };
        Ok(match modifier.modifier_type() {
            21 => Self::RandomDelta { seeds: seeds(), max: list(1) },
            24 => Self::RandomRange { seeds: seeds(), min: list(1), max: list(2) },
            53 => Self::RandomFraction { seeds: seeds(), max: list(1) },
            38 | 39 => Self::External {
                id: word(0) as i32,
                factor: modifier.properties.first().map(FxrCurve::decode).transpose()?,
            },
            other => Self::Unknown(other),
        })
    }

    fn apply(&self, value: &mut [f32], context: &FxEvalContext) {
        match self {
            Self::RandomDelta { seeds, max } => {
                for (i, v) in value.iter_mut().enumerate() {
                    *v += max[i] * hash_signed(context.seed, seeds[i]);
                }
            }
            Self::RandomRange { seeds, min, max } => {
                for (i, v) in value.iter_mut().enumerate() {
                    *v += min[i] + (max[i] - min[i]) * hash_unit(context.seed, seeds[i]);
                }
            }
            Self::RandomFraction { seeds, max } => {
                for (i, v) in value.iter_mut().enumerate() {
                    *v += *v * max[i] * hash_signed(context.seed, seeds[i]);
                }
            }
            Self::External { id, factor: Some(factor) } => {
                let Some(host) = context.host else { return };
                let factors = factor.evaluate(host.external(*id));
                for (i, v) in value.iter_mut().enumerate() {
                    // C# multiplies components that the factor doesn't have by what it evaluated last. They stay here.
                    *v *= if factors.len() == 1 { factors[0] } else { factors.get(i).copied().unwrap_or(1.0) };
                }
            }
            Self::External { factor: None, .. } | Self::Unknown(_) => {}
        }
    }
}

/// The value, or the default without one.
pub(super) fn scalar(value: &Option<FxValue>, context: &FxEvalContext, default: f32) -> f32 {
    value.as_ref().map_or(default, |value| value.scalar(context))
}

/// The value, or 1 for each component without one.
pub(super) fn vector4(value: &Option<FxValue>, context: &FxEvalContext) -> Vector4 {
    value.as_ref().map_or(Vector4::ONE, |value| value.vector4(context))
}

fn is_constant(curve: &FxrCurve) -> bool {
    matches!(curve.function, FxrPropertyFunction::Zero | FxrPropertyFunction::One | FxrPropertyFunction::Constant)
}

fn evaluate_curve(curve: &FxrCurve, position: f32) -> [f32; 4] {
    let value = curve.evaluate(position);
    std::array::from_fn(|i| value.get(i).copied().unwrap_or(0.0))
}
