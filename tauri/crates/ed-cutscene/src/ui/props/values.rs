//! The values of parameters for the property grid: each has one or more parts, such as X, Y and Z.

use sb_contract::{AppError, PropertyEdit, Result, Widget};
use sb_core::props;
use sb_fields::{FieldType, Value};
use sb_scripts::mqb::{Parameter, ParameterValue, Point, PointValue};
use sb_settings::Localization;

/// A part of a value, and its type.
pub(in crate::ui) type Part = (FieldType, Value);

pub(super) fn whole(number: i32) -> Part {
    (FieldType::I32, Value::I32(number))
}

pub(super) fn text(text: &str) -> Part {
    (FieldType::String, Value::String(text.to_owned()))
}

pub(in crate::ui) fn number(number: f32) -> Part {
    (FieldType::F32, Value::F32(number))
}

/// None for raw data, which can't be edited.
pub(super) fn parts_of(value: &ParameterValue) -> Vec<Part> {
    match value {
        ParameterValue::Bool(value) => vec![(FieldType::Bool, Value::Bool(*value))],
        ParameterValue::SByte(value) => vec![(FieldType::I8, Value::I8(*value))],
        ParameterValue::Byte(value) => vec![(FieldType::U8, Value::U8(*value))],
        ParameterValue::Short(value) => vec![(FieldType::I16, Value::I16(*value))],
        ParameterValue::Int(value) => vec![whole(*value)],
        ParameterValue::UInt(value) => vec![(FieldType::U32, Value::U32(*value))],
        ParameterValue::Float(value) => vec![number(*value)],
        ParameterValue::String(value) => vec![text(value)],
        ParameterValue::Custom(_) => Vec::new(),
        ParameterValue::Color(color) | ParameterValue::IntColor(color) => {
            [color.r, color.g, color.b].map(|part| (FieldType::U8, Value::U8(part))).into()
        }
        ParameterValue::Vector2(vector) => [vector.x, vector.y].map(number).into(),
        ParameterValue::Vector3(vector) => [vector.x, vector.y, vector.z].map(number).into(),
        ParameterValue::Vector4(vector) => [vector.x, vector.y, vector.z, vector.w].map(number).into(),
    }
}

/// `Vector3`, and the length of raw data.
pub(super) fn type_of(parameter: &Parameter) -> String {
    match &parameter.value {
        ParameterValue::Bool(_) => "Bool".to_owned(),
        ParameterValue::SByte(_) => "SByte".to_owned(),
        ParameterValue::Byte(_) => "Byte".to_owned(),
        ParameterValue::Short(_) => "Short".to_owned(),
        ParameterValue::Int(_) => "Int".to_owned(),
        ParameterValue::UInt(_) => "UInt".to_owned(),
        ParameterValue::Float(_) => "Float".to_owned(),
        ParameterValue::String(_) => "String".to_owned(),
        ParameterValue::Custom(data) => format!("Custom[{}]", data.len()),
        ParameterValue::Color(_) => "Color".to_owned(),
        ParameterValue::IntColor(_) => "IntColor".to_owned(),
        ParameterValue::Vector2(_) => "Vector2".to_owned(),
        ParameterValue::Vector3(_) => "Vector3".to_owned(),
        ParameterValue::Vector4(_) => "Vector4".to_owned(),
    }
}

/// A hundredth of a number, so that a drag reaches great ones too, but with one digit: 1234.5 goes in steps of 10.
fn step_of(value: f32) -> f64 {
    match f64::from(value.abs()) * 0.01 {
        size if size.is_finite() && size > 0.001 => 10_f64.powf(size.log10().floor()),
        _ => 0.001,
    }
}

/// What one step of a drag adds to each part.
pub(super) fn steps_of(value: &ParameterValue) -> Option<f64> {
    match value {
        ParameterValue::Float(value) => Some(step_of(*value)),
        ParameterValue::Vector2(_) | ParameterValue::Vector3(_) | ParameterValue::Vector4(_) => Some(0.01),
        // Event flags and colours: a drag through them means nothing
        ParameterValue::UInt(_) => None,
        _ => Some(1.0),
    }
}

pub(super) fn widget_of(value: &ParameterValue) -> Widget {
    let step = steps_of(value);
    let vector = |labels: &[&str]| Widget::Vector { labels: labels.iter().map(|&label| label.into()).collect(), step };
    match value {
        ParameterValue::Bool(_) => Widget::Bool,
        ParameterValue::String(_) => Widget::Text { multiline: false },
        ParameterValue::Custom(_) => Widget::Bytes,
        ParameterValue::Color(_) | ParameterValue::IntColor(_) => Widget::Color { alpha: false, max: 255.0 },
        ParameterValue::Vector2(_) => vector(&["X", "Y"]),
        ParameterValue::Vector3(_) => vector(&["X", "Y", "Z"]),
        ParameterValue::Vector4(_) => vector(&["X", "Y", "Z", "W"]),
        _ => Widget::Number { step },
    }
}

/// Puts a part in its place. It is of the type that [`parts_of`] says.
pub(super) fn put(value: &mut ParameterValue, part: usize, new: Value) {
    match (value, new) {
        (ParameterValue::Bool(value), Value::Bool(new)) => *value = new,
        (ParameterValue::SByte(value), Value::I8(new)) => *value = new,
        (ParameterValue::Byte(value), Value::U8(new)) => *value = new,
        (ParameterValue::Short(value), Value::I16(new)) => *value = new,
        (ParameterValue::Int(value), Value::I32(new)) => *value = new,
        (ParameterValue::UInt(value), Value::U32(new)) => *value = new,
        (ParameterValue::Float(value), Value::F32(new)) => *value = new,
        (ParameterValue::String(value), Value::String(new)) => *value = new,
        (ParameterValue::Color(color) | ParameterValue::IntColor(color), Value::U8(new)) => {
            *[&mut color.r, &mut color.g, &mut color.b][part] = new;
        }
        (ParameterValue::Vector2(vector), Value::F32(new)) => *[&mut vector.x, &mut vector.y][part] = new,
        (ParameterValue::Vector3(vector), Value::F32(new)) => {
            *[&mut vector.x, &mut vector.y, &mut vector.z][part] = new;
        }
        (ParameterValue::Vector4(vector), Value::F32(new)) => {
            *[&mut vector.x, &mut vector.y, &mut vector.z, &mut vector.w][part] = new;
        }
        _ => {}
    }
}

/// The frame of a key and its value.
pub(super) fn parts_of_key(key: &Point) -> Vec<Part> {
    let value = match key.value {
        PointValue::Byte(value) => (FieldType::U8, Value::U8(value)),
        PointValue::UInt(value) => (FieldType::U32, Value::U32(value)),
        PointValue::Float(value) => number(value),
    };
    vec![whole(key.unk08), value]
}

pub(super) fn put_in_key(key: &mut Point, part: usize, new: Value) {
    match (&mut key.value, new) {
        (_, Value::I32(frame)) if part == 0 => key.unk08 = frame.max(0),
        (PointValue::Byte(value), Value::U8(new)) => *value = new,
        (PointValue::UInt(value), Value::U32(new)) => *value = new,
        (PointValue::Float(value), Value::F32(new)) => *value = new,
        _ => {}
    }
}

/// The parts that an edit changes, and their new values. One step of a drag adds `step`, but whole numbers go by one.
pub(in crate::ui) fn edited(
    parts: &[Part],
    step: Option<f64>,
    edit: &PropertyEdit,
    words: &Localization,
) -> Result<Vec<(usize, Value)>> {
    let wrong = || AppError::invalid("The value has other parts");
    match edit {
        PropertyEdit::Set { text, .. } => {
            if parts.is_empty() || text.len() != parts.len() {
                return Err(wrong());
            }
            let set = |(place, (text, (ty, _))): (usize, (&Option<String>, &Part))| {
                let text = text.as_deref()?;
                Some(props::parse(ty, text, words).map(|value| (place, value)))
            };
            text.iter().zip(parts).enumerate().filter_map(set).collect()
        }
        PropertyEdit::Step { part, steps, .. } => {
            let place = *part as usize;
            let ((ty, value), step) = parts.get(place).zip(step).ok_or_else(wrong)?;
            let size = if *ty == FieldType::F32 { step } else { 1.0 };
            Ok(vec![(place, props::step(ty, value, *steps, size, None, words)?)])
        }
        _ => Err(AppError::unsupported("This can only be set")),
    }
}

#[cfg(test)]
mod tests {
    use sb_io::{Color, Vector3};

    use super::*;

    #[test]
    fn a_part_of_a_value_is_set() {
        let mut value = ParameterValue::Vector3(Vector3::new(1.0, 2.0, 3.0));
        put(&mut value, 1, Value::F32(5.0));
        assert_eq!(value, ParameterValue::Vector3(Vector3::new(1.0, 5.0, 3.0)));
        let mut value = ParameterValue::IntColor(Color { r: 1, g: 2, b: 3, a: 4 });
        assert_eq!(parts_of(&value).len(), 3);
        put(&mut value, 2, Value::U8(9));
        assert_eq!(value, ParameterValue::IntColor(Color { r: 1, g: 2, b: 9, a: 4 }));
    }

    #[test]
    fn steps_follow_the_size() {
        let steps = [0.0, 0.5, 1.0, 20.0, 1234.5, f32::INFINITY].map(step_of);
        assert_eq!(steps, [0.001, 0.001, 0.01, 0.1, 10.0, 0.001].map(f64::from));
    }

    #[test]
    fn edits_of_parts() {
        let words = Localization::default();
        let parts = [whole(3), number(0.5)];
        let set = |text: [Option<&str>; 2]| PropertyEdit::Set {
            path: String::new(),
            text: text.map(|text| text.map(str::to_owned)).into(),
        };
        let edit = |edit| edited(&parts, Some(0.1), &edit, &words);
        assert_eq!(edit(set([None, Some("2")])).unwrap(), [(1, Value::F32(2.0))]);
        assert!(edit(set([Some("x"), None])).is_err());
        let step = |part, steps| PropertyEdit::Step { path: String::new(), part, steps };
        assert_eq!(edit(step(0, 2.0)).unwrap(), [(0, Value::I32(5))]);
        assert_eq!(edit(step(1, 2.0)).unwrap(), [(1, Value::F32(0.7))]);
        assert!(edit(step(2, 1.0)).is_err());
    }
}
