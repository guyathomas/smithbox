use super::{FxrProperty, FxrPropertyFunction as Function, FxrValueType};
use sb_io::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FxrKeyframe {
    pub position: f32,
    /// One for each component.
    pub value: Vec<f32>,
    /// The first control point of Bezier, the incoming tangent of Hermite.
    pub r#in: Option<Vec<f32>>,
    /// The second control point of Bezier, the outgoing tangent of Hermite.
    pub out: Option<Vec<f32>>,
}

/// A property's value, decoded from its fields: a constant, or keyframes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxrCurve {
    pub function: Function,
    pub value_type: FxrValueType,
    pub r#loop: bool,
    /// The value of Zero, One and Constant.
    pub constant: Option<Vec<f32>>,
    /// Those of Stepped, Linear, Bezier and Hermite.
    pub keyframes: Vec<FxrKeyframe>,
    /// Those of ComponentHermite: a list for each component, whose keyframes have one value.
    pub component_keyframes: Option<Vec<Vec<FxrKeyframe>>>,
    /// Only stored by ComponentHermite.
    pub duration: f32,
    /// The bounds as stored, for each component.
    pub min: Option<Vec<f32>>,
    pub max: Option<Vec<f32>>,
    /// See [`Fxr::component_bounds_from_last`](super::Fxr::component_bounds_from_last).
    pub component_bounds_from_last: bool,
}

impl Default for FxrCurve {
    fn default() -> Self {
        Self {
            function: Function::Zero,
            value_type: FxrValueType::Scalar,
            r#loop: false,
            constant: None,
            keyframes: Vec::new(),
            component_keyframes: None,
            duration: 0.0,
            min: None,
            max: None,
            component_bounds_from_last: true,
        }
    }
}

/// Like `float.Equals` in C#: NaN is equal to itself.
fn same_value(a: f32, b: f32) -> bool {
    a == b || a.is_nan() && b.is_nan()
}

fn same_list(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| same_value(a, b))
}

pub(super) fn same_option(a: &Option<Vec<f32>>, b: &Option<Vec<f32>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_list(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn same_keyframes(a: &[FxrKeyframe], b: &[FxrKeyframe]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            // A NaN position is different from itself, unlike the values
            a.position == b.position
                && same_list(&a.value, &b.value)
                && same_option(&a.r#in, &b.r#in)
                && same_option(&a.out, &b.out)
        })
}

/// Reads the fields one after the other.
struct Fields<'a>(&'a [u32]);

impl Fields<'_> {
    fn next(&mut self, count: usize) -> Result<Vec<f32>> {
        let (words, rest) = self.0.split_at_checked(count).ok_or_else(too_few)?;
        self.0 = rest;
        Ok(words.iter().map(|&word| f32::from_bits(word)).collect())
    }

    fn count(&mut self) -> Result<i32> {
        let (&count, rest) = self.0.split_first().ok_or_else(too_few)?;
        self.0 = rest;
        Ok(count as i32)
    }

    /// Fails before anything is allocated for more keyframes than there can be.
    fn check(&self, keyframes: usize, words: usize) -> Result<()> {
        if keyframes.checked_mul(words).is_none_or(|total| total > self.0.len()) {
            return Err(too_few());
        }
        Ok(())
    }

    fn keyframes(&mut self, count: usize, components: usize, has_tangents: bool) -> Result<Vec<FxrKeyframe>> {
        self.check(count, 1 + components * if has_tangents { 3 } else { 1 })?;
        let positions = self.next(count)?;
        let values = self.next(count * components)?;
        let tangents = if has_tangents { count * components } else { 0 };
        let (first, second) = (self.next(tangents)?, self.next(tangents)?);
        let of = |list: &[f32], i: usize| list.get(i * components..(i + 1) * components).map(<[f32]>::to_vec);
        Ok(positions
            .iter()
            .enumerate()
            .map(|(i, &position)| FxrKeyframe {
                position,
                value: of(&values, i).unwrap_or_default(),
                r#in: of(&first, i),
                out: of(&second, i),
            })
            .collect())
    }
}

fn too_few() -> Error {
    Error::invalid_data("The property has too few fields for its function")
}

/// Math.Min and Math.Max of C#, where a NaN always wins, and zeros have an order.
pub(super) fn min(a: f32, b: f32) -> f32 {
    match a.partial_cmp(&b) {
        None if a.is_nan() => a,
        None => b,
        Some(std::cmp::Ordering::Equal) if b.is_sign_negative() => b,
        Some(std::cmp::Ordering::Greater) => b,
        _ => a,
    }
}

pub(super) fn max(a: f32, b: f32) -> f32 {
    match a.partial_cmp(&b) {
        None if a.is_nan() => a,
        None => b,
        Some(std::cmp::Ordering::Equal) if a.is_sign_negative() => b,
        Some(std::cmp::Ordering::Less) => b,
        _ => a,
    }
}

impl FxrCurve {
    pub fn components(&self) -> usize {
        self.value_type.components()
    }

    /// Whether the other curve is the same, except for the stored bounds.
    pub fn same_shape(&self, other: &Self) -> bool {
        self.function == other.function
            && self.value_type == other.value_type
            && self.r#loop == other.r#loop
            && self.duration == other.duration
            && same_option(&self.constant, &other.constant)
            && same_keyframes(&self.keyframes, &other.keyframes)
            && match (&self.component_keyframes, &other.component_keyframes) {
                (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_keyframes(a, b)),
                (a, b) => a.is_none() && b.is_none(),
            }
    }

    /// Fails if the property has too few fields. More than needed are left out.
    pub fn decode(property: &FxrProperty) -> Result<Self> {
        let mut curve = Self {
            function: property.function,
            value_type: property.value_type,
            r#loop: property.r#loop,
            ..Self::default()
        };
        let components = curve.components();
        let mut fields = Fields(&property.fields);
        match property.function {
            Function::Zero => curve.constant = Some(vec![0.0; components]),
            Function::One => curve.constant = Some(vec![1.0; components]),
            Function::Constant => curve.constant = Some(fields.next(components)?),
            Function::Stepped | Function::Linear | Function::Bezier | Function::Hermite => {
                // C# takes a negative count as none
                let count = usize::try_from(fields.count()?).unwrap_or(0);
                curve.min = Some(fields.next(components)?);
                curve.max = Some(fields.next(components)?);
                let has_tangents = matches!(property.function, Function::Bezier | Function::Hermite);
                curve.keyframes = fields.keyframes(count, components, has_tangents)?;
            }
            Function::ComponentHermite => {
                curve.duration = fields.next(1)?[0];
                let mut counts = [0; 4];
                for count in counts.iter_mut().take(components) {
                    *count = fields.count()?;
                }
                curve.min = Some(fields.next(components)?);
                curve.max = Some(fields.next(components)?);
                let mut lists = Vec::with_capacity(components);
                for &count in counts.iter().take(components) {
                    lists.push(fields.keyframes(usize::try_from(count).map_err(|_| too_few())?, 1, true)?);
                }
                curve.component_keyframes = Some(lists);
            }
            Function::Unknown(function) => {
                return Err(Error::invalid_data(format!("Unknown property function {function}")));
            }
        }
        Ok(curve)
    }

    /// Fails if a list that is stored doesn't have a value for each component.
    fn check(&self, uses_bounds: bool) -> Result<()> {
        let components = self.components();
        let fits = |list: &[f32], count: usize| list.len() == count;
        let fit = |keyframes: &[FxrKeyframe], count: usize| {
            keyframes.iter().all(|k| {
                fits(&k.value, count)
                    && k.r#in.as_ref().is_none_or(|list| fits(list, count))
                    && k.out.as_ref().is_none_or(|list| fits(list, count))
            })
        };
        let is_complete = match self.function {
            Function::Zero | Function::One => true,
            Function::Unknown(_) => false,
            Function::Constant => self.constant.as_ref().is_some_and(|list| fits(list, components)),
            Function::ComponentHermite => {
                let lists = self.component_keyframes.as_ref();
                lists.is_some_and(|lists| lists.len() == components && lists.iter().all(|list| fit(list, 1)))
            }
            _ => fit(&self.keyframes, components),
        };
        let mut bounds = [&self.min, &self.max].into_iter().flatten();
        if !is_complete || uses_bounds && !bounds.all(|list| fits(list, components)) {
            return Err(Error::invalid_operation("The curve doesn't have a value for each component"));
        }
        Ok(())
    }

    /// Stores the curve in a property, whose modifiers and `type_enum_b` stay. Without `recompute_bounds`, the curve's
    /// bounds are stored if it has any. The property isn't changed if the curve is incomplete.
    pub fn encode_into(&mut self, property: &mut FxrProperty, recompute_bounds: bool) -> Result<()> {
        let has_keyframes = !matches!(self.function, Function::Zero | Function::One | Function::Constant);
        let recompute_bounds = recompute_bounds || self.min.is_none() || self.max.is_none();
        self.check(has_keyframes && !recompute_bounds)?;
        property.function = self.function;
        property.value_type = self.value_type;
        property.r#loop = self.r#loop;
        let fields = &mut property.fields;
        fields.clear();
        if matches!(self.function, Function::Zero | Function::One) {
            return Ok(());
        }
        if self.function == Function::Constant {
            fields.extend(self.constant.iter().flatten().map(|v| v.to_bits()));
            return Ok(());
        }

        if recompute_bounds {
            self.compute_bounds();
        }
        let bounds = [&self.min, &self.max].into_iter().flatten().flatten().map(|v| v.to_bits());
        if self.function == Function::ComponentHermite {
            fields.push(self.duration.to_bits());
            let lists = || self.component_keyframes.iter().flatten();
            fields.extend(lists().map(|list| list.len() as u32));
            fields.extend(bounds);
            for list in lists() {
                push_keyframes(fields, list, 1, true);
            }
        } else {
            fields.push(self.keyframes.len() as u32);
            fields.extend(bounds);
            let has_tangents = matches!(self.function, Function::Bezier | Function::Hermite);
            push_keyframes(fields, &self.keyframes, self.components(), has_tangents);
        }
        Ok(())
    }

    /// Sets the bounds as the games' files have them, except for Bezier: those have the extent of the curve, or something
    /// older, for which this is an approximation.
    pub fn compute_bounds(&mut self) {
        let is_component = self.function == Function::ComponentHermite;
        let components = self.components();
        let (mut mins, mut maxes) = (vec![0.0; components], vec![0.0; components]);
        for i in 0..components {
            let (keyframes, index) = if is_component {
                (self.component_keyframes.as_ref().and_then(|lists| lists.get(i)).map_or(&[][..], Vec::as_slice), 0)
            } else {
                (&self.keyframes[..], i)
            };
            let mut values = keyframes.iter().filter_map(|k| k.value.get(index).copied());
            let (first, last) = if is_component && self.component_bounds_from_last {
                let last = values.next_back();
                (last, last)
            } else {
                // Of zeros with different signs the first one stays, as in the games' files
                let Some(first) = values.next() else { continue };
                let bounds = values.fold((first, first), |(min, max), v| {
                    (if v < min { v } else { min }, if v > max { v } else { max })
                });
                (Some(bounds.0), Some(bounds.1))
            };
            (mins[i], maxes[i]) = (first.unwrap_or(0.0), last.unwrap_or(0.0));
        }
        self.min = Some(mins);
        self.max = Some(maxes);
    }

    /// Multiplies the values, tangents and bounds of a component.
    pub fn scale_component(&mut self, component: usize, factor: f64) {
        let factor = factor as f32;
        let scale = |list: Option<&mut Vec<f32>>, i: usize| {
            if let Some(value) = list.and_then(|list| list.get_mut(i)) {
                *value *= factor;
            }
        };
        let scale_keyframes = |keyframes: &mut [FxrKeyframe], i: usize| {
            for keyframe in keyframes {
                scale(Some(&mut keyframe.value), i);
                scale(keyframe.r#in.as_mut(), i);
                scale(keyframe.out.as_mut(), i);
            }
        };
        scale(self.constant.as_mut(), component);
        if self.function == Function::ComponentHermite {
            if let Some(list) = self.component_keyframes.as_mut().and_then(|lists| lists.get_mut(component)) {
                scale_keyframes(list, 0);
            }
        } else {
            scale_keyframes(&mut self.keyframes, component);
        }
        let (mins, maxes) = (self.min.as_mut(), self.max.as_mut());
        if let Some((low, high)) =
            mins.and_then(|list| list.get_mut(component)).zip(maxes.and_then(|list| list.get_mut(component)))
        {
            let (a, b) = (*low * factor, *high * factor);
            (*low, *high) = (min(a, b), max(a, b));
        }
    }
}

fn push_keyframes(fields: &mut Vec<u32>, keyframes: &[FxrKeyframe], components: usize, has_tangents: bool) {
    fields.extend(keyframes.iter().map(|k| k.position.to_bits()));
    fields.extend(keyframes.iter().flat_map(|k| &k.value).map(|v| v.to_bits()));
    if has_tangents {
        let mut push = |list: Option<&Vec<f32>>| match list {
            Some(list) => fields.extend(list.iter().map(|v| v.to_bits())),
            None => fields.extend(std::iter::repeat_n(0, components)),
        };
        keyframes.iter().for_each(|k| push(k.r#in.as_ref()));
        keyframes.iter().for_each(|k| push(k.out.as_ref()));
    }
}
