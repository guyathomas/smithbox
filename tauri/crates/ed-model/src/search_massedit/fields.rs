//! The fields of the objects of a model, as the search and Mass Edit name them (`GetFields` of `ModelQueryMatcher`,
//! `ModelMassEditFields.cs`).

use std::borrow::Cow;

use sb_core::matching::{max, min, parse_bool, parse_number, parse_numbers, replace_ignore_case};
use sb_fields::{Access, EnumDesc, EnumValue, FieldType, Node, Object, Value};
use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_maps::query_core::{enum_name, type_name, value_text};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The geometry of a mesh. It is large, and no settings.
const SKIPPED: [&str; 3] = ["Vertices", "FaceSets", "VertexBuffers"];
/// A list of more numbers than this is geometry too.
const MAX_NUMBERS: usize = 512;
/// Of longer lists of objects none is looked at.
const MAX_OBJECTS: usize = 64;
const MAX_DEPTH: usize = 2;

/// A field with its value as text.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Field {
    /// `Textures[0].Path`
    pub path: String,
    pub text: String,
    /// What an enum calls the value.
    pub name: Option<String>,
}

impl Field {
    pub fn label(&self) -> String {
        match &self.name {
            Some(name) => format!("{} = {name} ({})", self.path, self.text),
            None => format!("{} = {}", self.path, self.text),
        }
    }
}

/// All that is looked at in an object. `vertices` is their number in a mesh, which is a field here.
pub(super) fn fields(object: &dyn Object, vertices: Option<usize>) -> Vec<Field> {
    let mut fields = Vec::new();
    visit(object, "", 0, &mut |path, _, value| {
        let name = if let Value::Enum(value) = value { Some(name_of(value).into_owned()) } else { None };
        fields.push(Field { path, text: text_of(value), name });
    });
    fields.extend(vertices.map(|count| Field { path: "VertexCount".into(), text: count.to_string(), name: None }));
    fields
}

/// Those that can be set, with their types.
pub(super) fn editable(object: &dyn Object) -> Vec<(String, FieldType)> {
    let mut fields = Vec::new();
    visit(object, "", 0, &mut |path, ty, _| {
        if let Some(ty) = ty.filter(|ty| FieldKind::of(ty).is_some()) {
            fields.push((path, ty.clone()));
        }
    });
    fields
}

/// Goes through the fields in the order of C#. The type is `None` for one that can't be set.
fn visit(object: &dyn Object, prefix: &str, depth: usize, each: &mut impl FnMut(String, Option<&FieldType>, &Value)) {
    let ty = object.object_type();
    for (index, field) in ty.visible().filter(|(_, field)| !SKIPPED.contains(&&*field.name)) {
        let path = format!("{prefix}{}", field.name);
        let settable = (field.access == Access::ReadWrite).then(|| field.ty.required());
        match object.node_at(index) {
            Node::Object(nested) if depth < MAX_DEPTH => visit(nested, &format!("{path}."), depth + 1, each),
            Node::Object(_) => {}
            Node::Items(items) if matches!(field.ty.element(), Some(FieldType::Object(_))) => {
                if depth < MAX_DEPTH && items.len() <= MAX_OBJECTS {
                    for index in 0..items.len() {
                        if let Node::Object(item) = items.node_item(index) {
                            visit(item, &format!("{path}[{index}]."), depth + 1, each);
                        }
                    }
                }
            }
            // One field, so that an index is found in it
            Node::Items(items) => {
                if items.len() <= MAX_NUMBERS {
                    each(path, None, &object.get_at(index).unwrap_or_default());
                }
            }
            Node::Leaf => match object.get_at(index).unwrap_or_default() {
                Value::Null if *field.ty.required() == FieldType::String => each(path, settable, &Value::Null),
                Value::Null => {}
                value => each(path, settable, &value),
            },
        }
    }
}

/// With the numbers of a list, split by commas.
pub(super) fn text_of(value: &Value) -> String {
    match value {
        Value::Array(_) | Value::Bytes(_) => {
            let items = (0..value.len().unwrap_or_default()).filter_map(|index| value.item(index));
            items.map(|item| value_text(&item)).collect::<Vec<_>>().join(", ")
        }
        value => value_text(value),
    }
}

/// As the preview shows it.
pub(super) fn shown(value: &Value) -> String {
    match value {
        Value::Enum(number) => format!("{} ({})", name_of(number), number.value),
        value => text_of(value),
    }
}

/// The name of a value, or those of the flags in it, or its number.
fn name_of(value: &EnumValue) -> Cow<'_, str> {
    if value.name().is_some() || !is_flags(&value.ty) {
        return enum_name(value);
    }
    let mut left = value.value;
    let has = |option: &&sb_fields::EnumOption| {
        let is_in = option.value != 0 && left & option.value == option.value;
        left &= if is_in { !option.value } else { !0 };
        is_in
    };
    // From the highest, as .NET does, which then writes them from the lowest
    let mut options: Vec<_> = value.ty.options.iter().collect();
    options.sort_by_key(|option| std::cmp::Reverse(option.value));
    let mut names: Vec<_> = options.into_iter().filter(has).map(|option| &*option.name).collect();
    if left != 0 || names.is_empty() {
        return enum_name(value);
    }
    names.reverse();
    names.join(", ").into()
}

fn is_flags(ty: &EnumDesc) -> bool {
    ty.name.ends_with("Flags")
}

/// The kinds of fields, which decide what a step can do with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelFieldKind")]
pub enum FieldKind {
    Number,
    Bool,
    Enum,
    Vector,
    Text,
    Colour,
}

impl FieldKind {
    /// `None` for what a step can't set.
    pub fn of(ty: &FieldType) -> Option<Self> {
        Some(match ty.required() {
            FieldType::Bool => Self::Bool,
            FieldType::Enum(_) => Self::Enum,
            FieldType::String => Self::Text,
            FieldType::Vector2 | FieldType::Vector3 | FieldType::Vector4 => Self::Vector,
            FieldType::Color => Self::Colour,
            FieldType::I8 | FieldType::U8 | FieldType::I16 | FieldType::U16 | FieldType::I32 | FieldType::U32 => {
                Self::Number
            }
            FieldType::I64 | FieldType::U64 | FieldType::F32 | FieldType::F64 => Self::Number,
            _ => return None,
        })
    }

    /// In the order to offer them.
    pub fn operators(self) -> &'static [Operator] {
        use Operator::{Add, AtLeast, AtMost, DivideBy, MultiplyBy, Replace, Set, Subtract, Toggle};
        match self {
            Self::Number => &[Set, Add, Subtract, MultiplyBy, DivideBy, AtLeast, AtMost],
            Self::Vector => &[Set, Add, Subtract, MultiplyBy, DivideBy],
            Self::Bool => &[Set, Toggle],
            Self::Text => &[Set, Replace],
            Self::Enum | Self::Colour => &[Set],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelStepOperator")]
pub enum Operator {
    Set,
    Add,
    Subtract,
    MultiplyBy,
    DivideBy,
    AtLeast,
    AtMost,
    /// Takes no value.
    Toggle,
    /// Of a text in the value, in any case.
    Replace,
}

/// Each step goes on with what the one before it left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelMassEditStep")]
pub struct Step {
    /// The path of a field.
    pub field: String,
    pub operator: Operator,
    pub value: String,
    /// What [`Operator::Replace`] puts in.
    pub value2: String,
}

/// Why a step can't be applied, in the user's language.
type Reason = String;

impl Step {
    /// The value after this step (`ModelMassEditFields.TryApply`).
    pub(super) fn apply(&self, ty: &FieldType, current: &Value, words: &Localization) -> Result<Value, Reason> {
        let text = self.value.trim();
        let reason = |key: &str| words.get(key).to_owned();
        let invalid = |wanted: &str| words.format("MODEL_MassEditTool_Skip_Invalid_Value", &[&text, &wanted]);
        let calculate = |current: f64, operand: f64| self.calculate(current, operand, words);
        match FieldKind::of(ty).ok_or_else(|| reason("MODEL_MassEditTool_Skip_Read_Only"))? {
            FieldKind::Bool if self.operator == Operator::Toggle => Ok(Value::Bool(*current != Value::Bool(true))),
            FieldKind::Bool => match text {
                "1" => Some(true),
                "0" => Some(false),
                text => parse_bool(text),
            }
            .map(Value::Bool)
            .ok_or_else(|| invalid("true / false")),
            FieldKind::Enum => {
                let value = if let FieldType::Enum(ty) = ty.required() { parse_enum(ty, text) } else { None };
                value.and_then(|value| ty.convert(Value::I64(value)).ok()).ok_or_else(|| invalid(type_name(ty)))
            }
            FieldKind::Text if self.operator == Operator::Replace => match text {
                "" => Err(reason("MODEL_MassEditTool_Skip_Replace_Empty")),
                find => {
                    let current = current.as_str().unwrap_or_default();
                    Ok(Value::String(replace_ignore_case(current, find, &self.value2)))
                }
            },
            FieldKind::Text => Ok(Value::String(text.to_owned())),
            FieldKind::Colour => parse_color(text, current).ok_or_else(|| invalid("R, G, B, A")),
            FieldKind::Vector => {
                let mut vector = components(current);
                let mut operands = parse_vector(text).unwrap_or_default();
                // Arithmetic takes one number for all
                if let ([operand], true) = (&operands[..], self.operator != Operator::Set) {
                    operands = vec![*operand; vector.len()];
                }
                if operands.len() != vector.len() {
                    return Err(invalid(&["x", "y", "z", "w"][..vector.len().min(4)].join(", ")));
                }
                for (component, operand) in vector.iter_mut().zip(operands) {
                    *component = calculate(*component, operand)?;
                    if component.abs() > f64::from(f32::MAX) {
                        return Err(out_of_range(words, *component, "float"));
                    }
                }
                Ok(vector_of(&vector))
            }
            FieldKind::Number => {
                let operand = parse_number(text).ok_or_else(|| invalid(type_name(ty)))?;
                let current = match current {
                    Value::F32(number) => f64::from(*number),
                    Value::F64(number) => *number,
                    value => value.as_integer().unwrap_or_default() as f64,
                };
                let number = calculate(current, operand)?;
                to_type(number, ty).ok_or_else(|| out_of_range(words, number, type_name(ty)))
            }
        }
    }

    fn calculate(&self, current: f64, operand: f64, words: &Localization) -> Result<f64, Reason> {
        let number = match self.operator {
            Operator::Set => operand,
            Operator::Add => current + operand,
            Operator::Subtract => current - operand,
            Operator::MultiplyBy => current * operand,
            Operator::DivideBy if operand == 0.0 => {
                return Err(words.get("MODEL_MassEditTool_Skip_Divide_By_Zero").to_owned());
            }
            Operator::DivideBy => current / operand,
            Operator::AtLeast => max(current, operand),
            Operator::AtMost => min(current, operand),
            Operator::Toggle | Operator::Replace => {
                return Err(words.get("MODEL_MassEditTool_Skip_Invalid_Operator").to_owned());
            }
        };
        number.is_finite().then_some(number).ok_or_else(|| out_of_range(words, number, "number"))
    }
}

fn out_of_range(words: &Localization, number: f64, of: &str) -> Reason {
    words.format("MODEL_MassEditTool_Skip_Out_Of_Range", &[&value_text(&Value::F64(number)), &of])
}

/// By its name, several names split by commas, or its number.
fn parse_enum(ty: &EnumDesc, text: &str) -> Option<i64> {
    let number = text.parse().ok();
    number.or_else(|| text.split(',').try_fold(0, |all, name| Some(all | ty.value_of(name.trim())?)))
}

/// Also as .NET writes a vector.
fn parse_vector(text: &str) -> Option<Vec<f64>> {
    parse_numbers(text.trim_matches(['<', '>', '(', ')', ' ']))
}

/// Without a fourth number the alpha stays.
fn parse_color(text: &str, current: &Value) -> Option<Value> {
    let is_byte = |number: &f64| (0.0..=255.0).contains(number) && number.fract() == 0.0;
    let bytes = parse_vector(text).filter(|numbers| numbers.iter().all(is_byte))?;
    let current = if let Value::Color(color) = current { color.a } else { u8::MAX };
    let bytes: Vec<_> = bytes.into_iter().map(|number| number as u8).collect();
    let (r, g, b, a) = match bytes[..] {
        [r, g, b] => (r, g, b, current),
        [r, g, b, a] => (r, g, b, a),
        _ => return None,
    };
    Some(Value::Color(Color { r, g, b, a }))
}

fn components(value: &Value) -> Vec<f64> {
    let components = match value {
        Value::Vector2(v) => vec![v.x, v.y],
        Value::Vector3(v) => vec![v.x, v.y, v.z],
        Value::Vector4(v) => vec![v.x, v.y, v.z, v.w],
        _ => Vec::new(),
    };
    components.into_iter().map(f64::from).collect()
}

fn vector_of(components: &[f64]) -> Value {
    match components.iter().map(|component| *component as f32).collect::<Vec<_>>()[..] {
        [x, y] => Vector2 { x, y }.into(),
        [x, y, z] => Vector3 { x, y, z }.into(),
        [x, y, z, w] => Vector4 { x, y, z, w }.into(),
        _ => Value::Null,
    }
}

/// Whole numbers are rounded. `None` for one that the type can't hold.
fn to_type(number: f64, ty: &FieldType) -> Option<Value> {
    match ty.required() {
        FieldType::F32 => (number.abs() <= f32::MAX.into()).then_some(Value::F32(number as f32)),
        FieldType::F64 => Some(Value::F64(number)),
        ty => {
            let whole = number.round();
            // No field of a model has 64 bits without a sign
            (whole.abs() < i64::MAX as f64).then(|| ty.convert(Value::I64(whole as i64)).ok())?
        }
    }
}
