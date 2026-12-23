//! What the models of DLSE and FXR1 have in common. Both formats have actions with values and exits with conditions,
//! which they only store in other ways.

use super::effect::no_such_item;
use super::{
    curves, FxAction, FxActionRole, FxContent, FxCurveContent, FxEnumMember, FxExpression, FxExpressionKind as Kind,
    FxFileType, FxValue, FxValueKind, ItemId,
};
use indexmap::IndexMap;
use sb_fx::ffxdlse::{ActionDef, EnumMemberDef, FfxGame, FfxSchema, ParamDef};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction as Function, FxrValueType};
use sb_io::{Error, Result};
use std::hash::Hash;

// ---- Actions and values ----

/// An action with what the schema tells of its type. What depends on its values is left to the format.
pub(super) fn describe_action(id: ItemId, type_id: i32, role: FxActionRole, def: Option<&ActionDef>) -> FxAction {
    // The schema's names for the lists of the effect are only its keys
    let named = def.filter(|_| role == FxActionRole::Action);
    let slot = named.map(|def| &def.category).filter(|category| !category.is_empty());
    FxAction {
        id,
        type_id,
        name: named.map(|def| def.name.clone()),
        slot: slot.cloned(),
        is_appearance: slot.is_some_and(|slot| slot == "Appearance"),
        description: def.and_then(|def| def.desc.clone()),
        has_layout: false,
        is_typed: false,
        calls: Vec::new(),
        target_effect: None,
        role,
    }
}

/// A value of which only the name is known yet.
pub(super) fn named_value(name: String) -> FxValue {
    FxValue {
        name,
        kind: FxValueKind::Other,
        components: 1,
        is_unknown: false,
        is_stored: true,
        description: None,
        enum_name: None,
        enum_members: Vec::new(),
        resource: None,
        texture_type: None,
        argument: None,
        is_converted: false,
        is_color: false,
        file_type: None,
        content: FxContent::Nothing,
    }
}

/// A value with what the schema tells of its place. What is stored there is left to the format.
pub(super) fn describe_value(schema: &FfxSchema, def: Option<&ParamDef>, name: &str) -> FxValue {
    let enumeration = def.and_then(|def| schema.enums.get_key_value(def.enum_name.as_ref()?));
    let member = |member: &EnumMemberDef| FxEnumMember {
        name: member.name.clone(),
        value: member.value,
        description: member.desc.clone(),
    };
    FxValue {
        is_unknown: name.starts_with("unk") || name.starts_with("param"),
        description: def.and_then(|def| def.desc.clone()),
        enum_name: enumeration.map(|(name, _)| name.clone()),
        enum_members: enumeration.iter().flat_map(|(_, def)| &def.members).map(member).collect(),
        ..named_value(name.into())
    }
}

/// The type of a value as the file has it.
pub(super) fn describe_type(schema: &FfxSchema, file_type: i32, game: FfxGame) -> FxFileType {
    FxFileType { id: file_type, name: schema.value_type(file_type, game).and_then(|def| def.name.clone()) }
}

/// The ints of a sequence or a pair as a text, if they are shown rounded: a curve only has floats, and the comparison
/// writes pairs with nine digits.
pub(super) fn exact_ints(ints: &[i32]) -> Option<String> {
    let is_rounded = |&int: &i32| f64::from(int as f32) != f64::from(int);
    ints.iter().any(is_rounded).then(|| ints.iter().map(i32::to_string).collect::<Vec<_>>().join(" "))
}

// ---- Numbers ----

/// A number of a constant.
pub(super) enum Number<'a> {
    Int(&'a mut i32),
    Byte(&'a mut u8),
    Float(&'a mut f32),
}

impl Number<'_> {
    pub fn get(&self) -> f64 {
        match self {
            Self::Int(int) => (**int).into(),
            Self::Byte(byte) => (**byte).into(),
            Self::Float(float) => (**float).into(),
        }
    }

    /// One that is as it was isn't converted, so that it stays exactly the same.
    fn set(self, shown: f64) {
        let old = self.get();
        if old == shown || old.to_bits() == shown.to_bits() {
            return;
        }
        match self {
            Self::Int(int) => *int = shown.round_ties_even() as i32,
            // As in C#, one that is too large keeps its low bits
            Self::Byte(byte) => *byte = shown.round_ties_even() as i32 as u8,
            Self::Float(float) => *float = shown as f32,
        }
    }
}

/// Sets all numbers of a constant.
pub(super) fn set_numbers(numbers: Vec<Number>, shown: &[f64]) -> Result<()> {
    if numbers.len() != shown.len() {
        return Err(Error::invalid_operation(format!("The value has {} numbers", numbers.len())));
    }
    numbers.into_iter().zip(shown).for_each(|(number, &shown)| number.set(shown));
    Ok(())
}

// ---- Sequences ----

/// How a sequence goes from key to key, and whether it loops. Both are only in its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape(pub Function, pub bool);

impl Shape {
    /// The shape of a type of DLSE, with its number in DS2, or of a node of FXR1, which has the same numbers.
    pub fn of_type(type_id: i32) -> Self {
        match type_id {
            3 | 9 | 17 => Self(Function::Stepped, false),
            4 | 10 | 18 => Self(Function::Stepped, true),
            6 | 12 | 20 | 28 => Self(Function::Linear, true),
            13 | 21 | 29 | 149 | 151 => Self(Function::Hermite, false),
            14 | 22 | 30 | 150 | 152 => Self(Function::Hermite, true),
            _ => Self(Function::Linear, false),
        }
    }

    /// A sequence of colours or single numbers as a curve.
    pub fn curve(self, is_color: bool, keyframes: Vec<FxrKeyframe>) -> FxrCurve {
        let Self(function, r#loop) = self;
        let value_type = if is_color { FxrValueType::Vector4 } else { FxrValueType::Scalar };
        FxrCurve { function, r#loop, value_type, keyframes, ..FxrCurve::default() }
    }
}

pub(super) fn curve_content(curve: FxrCurve) -> FxContent {
    let modifier_types = Vec::new();
    FxContent::Curve(FxCurveContent { curve, display_factors: [1.0; 4], modifier_types, is_shape_fixed: true })
}

pub(super) fn key(position: f32, value: &[f32]) -> FxrKeyframe {
    FxrKeyframe { position, value: value.to_vec(), r#in: None, out: None }
}

pub(super) fn hermite_key(position: f32, value: &[f32], r#in: &[f32], out: &[f32]) -> FxrKeyframe {
    FxrKeyframe { r#in: Some(r#in.to_vec()), out: Some(out.to_vec()), ..key(position, value) }
}

/// Whether a sequence has to be changed to be shown as a curve. Fails if that isn't only in its keys.
pub(super) fn has_other_keys(old: &FxrCurve, shown: &FxrCurve) -> Result<bool> {
    if curves::is_same(old, shown) {
        return Ok(false);
    }
    if (old.function, old.r#loop, old.value_type) != (shown.function, shown.r#loop, shown.value_type) {
        return Err(Error::invalid_operation("Only the keys of this curve can be changed"));
    }
    Ok(true)
}

/// The first numbers of a list. What it lacks is 0.
pub(super) fn first<const N: usize>(numbers: &[f32]) -> [f32; N] {
    std::array::from_fn(|i| numbers.get(i).copied().unwrap_or(0.0))
}

/// The first numbers of a tangent. What it lacks is 0.
pub(super) fn first_of_tangent<const N: usize>(tangent: &Option<Vec<f32>>) -> [f32; N] {
    first(tangent.as_deref().unwrap_or_default())
}

/// The keys of a sequence of ints, each with its time. A large int is shown rounded, so if there was a key that showed
/// the same number, it is that one's.
pub(super) fn int_keys(old: impl Iterator<Item = (f32, i32)>, keys: &[FxrKeyframe]) -> Vec<(f32, i32)> {
    let old: Vec<(f32, i32)> = old.collect();
    let int = |(index, key): (usize, &FxrKeyframe)| {
        let [shown] = first(&key.value);
        let is_same = |&(_, int): &(f32, i32)| int as f32 == shown;
        let is_same_key = |old: &(f32, i32)| is_same(old) && old.0 == key.position;
        let at_index = old.get(index).copied();
        let same_key = at_index.filter(is_same_key).or_else(|| old.iter().copied().find(is_same_key));
        let int = same_key.or(at_index.filter(is_same)).map_or_else(|| shown.round_ties_even() as i32, |old| old.1);
        (key.position, int)
    };
    keys.iter().enumerate().map(int).collect()
}

// ---- Conditions ----

const COMPARISONS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];
const LOGIC: [&str; 2] = ["&&", "||"];

/// The operators that one can be changed to, with itself.
pub(super) fn operators(operator: &str) -> &'static [&'static str] {
    if LOGIC.contains(&operator) {
        &LOGIC
    } else {
        &COMPARISONS
    }
}

/// A part of a condition that has nothing but its kind.
pub(super) fn expression(kind: Kind) -> FxExpression {
    let (operator, value, index, operands, operators) = (None, None, 0, Vec::new(), &[][..]);
    FxExpression { kind, operator, value, index, operands, operators, is_editable: false }
}

pub(super) fn argument(kind: Kind, index: i32, unknown: i32) -> FxExpression {
    FxExpression { index, value: Some(unknown.into()), is_editable: true, ..expression(kind) }
}

/// Two operands with an operator that can't be changed.
pub(super) fn fixed_operation(operator: &'static str, operands: Vec<FxExpression>) -> FxExpression {
    let kind = match operator {
        "&&" => Kind::And,
        "||" => Kind::Or,
        _ => Kind::Compare,
    };
    FxExpression { operator: Some(operator), operands, ..expression(kind) }
}

pub(super) fn operation(operator: &'static str, operands: Vec<FxExpression>) -> FxExpression {
    FxExpression { operators: operators(operator), is_editable: true, ..fixed_operation(operator, operands) }
}

pub(super) fn no_such_part() -> Error {
    Error::invalid_operation("The condition doesn't have this part, or it is of another kind")
}

pub(super) fn wrong_operator(wanted: &str) -> Error {
    Error::invalid_operation(format!("The operator can't be changed to {wanted}"))
}

// ---- Structure ----

/// Moves an item to another index in its list, at most that of the last one.
pub(super) fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) -> Result<()> {
    if from >= items.len() {
        return Err(no_such_item());
    }
    let item = items.remove(from);
    items.insert(to.min(items.len()), item);
    Ok(())
}

/// The different forms of a kind of action or exit in the files of a game, each with how many there are and one of them.
#[derive(Debug, Clone)]
pub(super) struct Forms<K, T>(IndexMap<K, (usize, T)>);

impl<K, T> Default for Forms<K, T> {
    fn default() -> Self {
        Self(IndexMap::new())
    }
}

impl<K: Hash + Eq, T> Forms<K, T> {
    pub fn add(&mut self, form: K, item: T) {
        self.0.entry(form).or_insert((0, item)).0 += 1;
    }

    /// The first of the forms of which there are the most, and how many there are.
    pub fn most_common(&self) -> Option<(&K, &T, usize)> {
        let forms = self.0.iter().map(|(form, (count, item))| (form, item, *count));
        forms.reduce(|best, form| if form.2 > best.2 { form } else { best })
    }

    /// How many there are of all forms.
    pub fn count(&self) -> usize {
        self.0.values().map(|(count, _)| count).sum()
    }
}
