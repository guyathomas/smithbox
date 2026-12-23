use sb_fields::{EnumDesc, EnumRef, EnumRepr, EnumValue, FieldType, Value};
use sb_io::{Vector2, Vector3, Vector4};
use sb_project::vfs::Text;
use serde::{Deserialize, Serialize};

use super::number::{parse_bool, parse_number, parse_numbers};
use super::random::RandomSource;
use super::value::{type_name, FieldKind};

/// What a step does with a value (`MsbMassEditOperator`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Operator {
    #[default]
    Set,
    Add,
    Subtract,
    MultiplyBy,
    DivideBy,
    AtLeast,
    AtMost,
    SetRandom,
    AddRandom,
    Toggle,
    Prefix,
    Suffix,
    Replace,
}

impl Operator {
    /// Those that a kind of value can have, in the order to offer them.
    pub fn of(kind: FieldKind) -> &'static [Self] {
        match kind {
            FieldKind::Number | FieldKind::Vector => &[
                Self::Set,
                Self::Add,
                Self::Subtract,
                Self::MultiplyBy,
                Self::DivideBy,
                Self::AtLeast,
                Self::AtMost,
                Self::SetRandom,
                Self::AddRandom,
            ],
            FieldKind::Bool => &[Self::Set, Self::Toggle],
            FieldKind::Text => &[Self::Set, Self::Prefix, Self::Suffix, Self::Replace],
            FieldKind::Enum | FieldKind::Unsupported => &[Self::Set],
        }
    }

    pub fn takes_value(self) -> bool {
        self != Self::Toggle
    }

    pub fn takes_two_values(self) -> bool {
        matches!(self, Self::SetRandom | Self::AddRandom | Self::Replace)
    }
}

/// One step of an edit: an operator with its value on a field (`MsbMassEditStep`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EditStep {
    /// The path of the field. A step without one does nothing.
    pub field: String,
    pub operator: Operator,
    pub value: String,
    /// The other end of a random range, or what [`Operator::Replace`] puts in place of the value.
    pub value2: String,
}

/// Why a step can't be applied to a value, or an entry can't be edited.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SkipReason {
    key: &'static str,
    args: Vec<String>,
}

impl SkipReason {
    fn new<const N: usize>(key: &'static str, args: [&str; N]) -> Self {
        Self { key, args: args.map(str::to_owned).into() }
    }

    pub(super) fn no_field(path: &str) -> Self {
        Self::new("MAP_MassEditTool_Skip_No_Field", [path])
    }

    fn out_of_range(ty: &FieldType) -> Self {
        Self::new("MAP_MassEditTool_Skip_Out_Of_Range", [type_name(ty)])
    }

    /// In the user's language.
    pub fn text(&self, text: &Text) -> String {
        let args: Vec<_> = self.args.iter().map(String::as_str).collect();
        text(self.key, &args)
    }
}

type Outcome<T = Value> = std::result::Result<T, SkipReason>;

impl EditStep {
    /// The value after this step, of the same type (`MsbMassEditStep.TryApply`). Whole numbers are rounded, and a
    /// number that doesn't fit the type is refused.
    pub fn apply(&self, ty: &FieldType, value: &Value, random: &mut dyn RandomSource) -> Outcome {
        let kind = FieldKind::of(ty);
        if !Operator::of(kind).contains(&self.operator) {
            return Err(SkipReason::new("MAP_MassEditTool_Skip_Operator", [type_name(ty)]));
        }
        let unsupported = || SkipReason::new("MAP_MassEditTool_Skip_Unsupported", [type_name(ty)]);
        match kind {
            FieldKind::Number => self.apply_to_number(ty, to_number(value).ok_or_else(unsupported)?, random),
            FieldKind::Vector => self.apply_to_vector(ty, components(value).ok_or_else(unsupported)?, random),
            FieldKind::Bool => self.apply_to_bool(value),
            FieldKind::Enum => match ty.required() {
                FieldType::Enum(ty) => self.apply_to_enum(ty),
                _ => Err(unsupported()),
            },
            FieldKind::Text => self.apply_to_text(value.as_str().unwrap_or_default()),
            FieldKind::Unsupported => Err(unsupported()),
        }
    }

    fn apply_to_number(&self, ty: &FieldType, current: f64, random: &mut dyn RandomSource) -> Outcome {
        let is_whole = !matches!(ty.required(), FieldType::F32 | FieldType::F64);
        let next = if self.is_random() {
            let (low, high) = self.range()?;
            // Whole numbers are drawn from those in the range, both ends included
            let drawn = if is_whole {
                let (low, high) = (low.ceil(), high.floor());
                min((low + random.next_f64() * (high - low + 1.0)).floor(), high)
            } else {
                low + random.next_f64() * (high - low)
            };
            self.with_drawn(current, drawn)
        } else {
            let operand = parse_number(&self.value)
                .ok_or_else(|| SkipReason::new("MAP_MassEditTool_Skip_Not_Number", [&self.value]))?;
            self.calculate(current, operand)?
        };
        to_type(ty, next)
    }

    fn apply_to_vector(&self, ty: &FieldType, mut vector: Vec<f64>, random: &mut dyn RandomSource) -> Outcome {
        if self.is_random() {
            let (low, high) = self.range()?;
            for component in &mut vector {
                *component = self.with_drawn(*component, low + random.next_f64() * (high - low));
            }
        } else {
            let mut operands = parse_numbers(&self.value).unwrap_or_default();
            // One number is for every component
            if let [operand] = operands[..] {
                operands = vec![operand; vector.len()];
            }
            if operands.len() != vector.len() {
                let count = vector.len().to_string();
                return Err(SkipReason::new("MAP_MassEditTool_Skip_Not_Vector", [&self.value, &count]));
            }
            for (component, operand) in vector.iter_mut().zip(operands) {
                *component = self.calculate(*component, operand)?;
            }
        }
        if vector.iter().any(|component| !component.is_finite() || component.abs() > f32::MAX.into()) {
            return Err(SkipReason::out_of_range(ty));
        }
        match vector.iter().map(|component| *component as f32).collect::<Vec<_>>()[..] {
            [x, y] => Ok(Vector2 { x, y }.into()),
            [x, y, z] => Ok(Vector3 { x, y, z }.into()),
            [x, y, z, w] => Ok(Vector4 { x, y, z, w }.into()),
            _ => Err(SkipReason::out_of_range(ty)),
        }
    }

    fn apply_to_bool(&self, value: &Value) -> Outcome {
        if self.operator == Operator::Toggle {
            return Ok(Value::Bool(*value != Value::Bool(true)));
        }
        let number = match self.value.trim() {
            "1" => Some(true),
            "0" => Some(false),
            text => parse_bool(text),
        };
        number.map(Value::Bool).ok_or_else(|| SkipReason::new("MAP_MassEditTool_Skip_Not_Bool", [&self.value]))
    }

    fn apply_to_enum(&self, ty: &EnumRef) -> Outcome {
        let value = parse_enum(ty, &self.value).ok_or_else(|| {
            let name = type_name(&FieldType::Enum(ty.clone())).to_owned();
            SkipReason::new("MAP_MassEditTool_Skip_Not_Enum", [&self.value, &name])
        })?;
        Ok(EnumValue { ty: ty.clone(), value }.into())
    }

    fn apply_to_text(&self, text: &str) -> Outcome {
        let value = &self.value;
        Ok(Value::String(match self.operator {
            Operator::Prefix => format!("{value}{text}"),
            Operator::Suffix => format!("{text}{value}"),
            Operator::Replace if value.is_empty() => {
                return Err(SkipReason::new("MAP_MassEditTool_Skip_Replace_Empty", []));
            }
            Operator::Replace => text.replace(value, &self.value2),
            _ => value.clone(),
        }))
    }

    fn is_random(&self) -> bool {
        matches!(self.operator, Operator::SetRandom | Operator::AddRandom)
    }

    /// The range of a random operator. Its ends can be given either way round.
    fn range(&self) -> Outcome<(f64, f64)> {
        match (parse_number(&self.value), parse_number(&self.value2)) {
            (Some(low), Some(high)) if low > high => Ok((high, low)),
            (Some(low), Some(high)) => Ok((low, high)),
            _ => Err(SkipReason::new("MAP_MassEditTool_Skip_Not_Range", [&self.value, &self.value2])),
        }
    }

    fn with_drawn(&self, current: f64, drawn: f64) -> f64 {
        if self.operator == Operator::AddRandom {
            current + drawn
        } else {
            drawn
        }
    }

    fn calculate(&self, current: f64, operand: f64) -> Outcome<f64> {
        Ok(match self.operator {
            Operator::Set => operand,
            Operator::Add => current + operand,
            Operator::Subtract => current - operand,
            Operator::MultiplyBy => current * operand,
            Operator::DivideBy if operand == 0.0 => {
                return Err(SkipReason::new("MAP_MassEditTool_Skip_Divide_By_Zero", []));
            }
            Operator::DivideBy => current / operand,
            Operator::AtLeast => max(current, operand),
            Operator::AtMost => min(current, operand),
            _ => current,
        })
    }
}

/// `Math.Max`: NaN if either is. Rust's gives the other one.
fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// `Math.Min`: NaN if either is.
fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

fn to_number(value: &Value) -> Option<f64> {
    match value {
        Value::F32(value) => Some((*value).into()),
        Value::F64(value) => Some(*value),
        value => value.as_integer().map(|value| value as f64),
    }
}

fn components(value: &Value) -> Option<Vec<f64>> {
    let components = match value {
        Value::Vector2(v) => vec![v.x, v.y],
        Value::Vector3(v) => vec![v.x, v.y, v.z],
        Value::Vector4(v) => vec![v.x, v.y, v.z, v.w],
        _ => return None,
    };
    Some(components.into_iter().map(f64::from).collect())
}

/// A number as a value of a type (`MsbMassEditStep.TryConvertNumber`): rounded if the type is whole, and refused if it
/// is outside of its range.
fn to_type(ty: &FieldType, number: f64) -> Outcome {
    /// The largest `i64` and `u64` aren't among the numbers of an `f64`, so their upper bounds are the next one. A cast
    /// then gives the largest.
    macro_rules! whole {
        ($type:ident) => {{
            let rounded = number.round();
            let range = $type::MIN as f64..=$type::MAX as f64;
            range.contains(&rounded).then(|| Value::from(rounded as $type))
        }};
    }
    let value = match ty.required() {
        FieldType::I8 => whole!(i8),
        FieldType::U8 => whole!(u8),
        FieldType::I16 => whole!(i16),
        FieldType::U16 => whole!(u16),
        FieldType::I32 => whole!(i32),
        FieldType::U32 => whole!(u32),
        FieldType::I64 => whole!(i64),
        FieldType::U64 => whole!(u64),
        FieldType::F32 => (number.abs() <= f32::MAX.into()).then_some(Value::F32(number as f32)),
        FieldType::F64 => number.is_finite().then_some(Value::F64(number)),
        _ => None,
    };
    value.ok_or_else(|| SkipReason::out_of_range(ty))
}

/// A value of an enum from its name, in any case, several names split by commas, or its number
/// (`MsbMassEditStep.TryParseEnum`).
///
/// The C# also takes a number that is too large and cuts it off: 300 becomes 44 in a byte. Here it isn't an option. A
/// number that has the same bits in the enum's type is one, such as -1 for the largest. What the field can't hold is
/// refused here, so that the preview says it.
fn parse_enum(ty: &EnumDesc, text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let value = if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        with_bits_of(ty.repr, text.parse().ok()?)?
    } else {
        let mut names = text.split(',');
        names.try_fold(0, |value, name| Some(value | ty.value_of(name.trim())?))?
    };
    ty.accepts(value).then_some(value)
}

/// The value of an enum whose bits are those of a number of the same size.
fn with_bits_of(repr: EnumRepr, number: i64) -> Option<i64> {
    let same_bits = match repr {
        EnumRepr::I8 => u8::try_from(number).map(|number| (number as i8).into()),
        EnumRepr::U8 => i8::try_from(number).map(|number| (number as u8).into()),
        EnumRepr::I16 => u16::try_from(number).map(|number| (number as i16).into()),
        EnumRepr::U16 => i16::try_from(number).map(|number| (number as u16).into()),
        EnumRepr::I32 => u32::try_from(number).map(|number| (number as i32).into()),
        EnumRepr::U32 => i32::try_from(number).map(|number| (number as u32).into()),
        EnumRepr::I64 => Ok(number),
    };
    if repr.contains(number) {
        Some(number)
    } else {
        same_bits.ok()
    }
}
