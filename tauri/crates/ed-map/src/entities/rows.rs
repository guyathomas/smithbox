//! The objects of Dark Souls II that are rows of params.

use ed_param::bank::ParamBanks;
use sb_params::{Row, Value};

pub(super) const POSITION: [&str; 3] = ["PositionX", "PositionY", "PositionZ"];
pub(super) const ROTATION: [&str; 3] = ["RotationX", "RotationY", "RotationZ"];
pub(super) const SCALE: [&str; 3] = ["ScaleX", "ScaleY", "ScaleZ"];
/// Characters face the other way than their rotation says, in degrees.
pub(super) const TURN: f32 = 180.0;

/// The value of a column, by its exact name (`MergedParamRow`). A generator has the columns of its location before its
/// own.
pub(super) fn value(params: &ParamBanks, row: u32, location: Option<u32>, column: &str) -> Option<Value> {
    location.into_iter().chain([row]).find_map(|row| {
        let (doc, index) = params.find(row)?;
        doc.param().value(index, doc.param().column(column)?).ok()
    })
}

/// The row that an object has its ID and name from, which for a generator is its location.
fn named(params: &ParamBanks, row: u32, location: Option<u32>) -> Option<&Row> {
    let (doc, index) = params.find(location.unwrap_or(row))?;
    doc.param().rows().get(index)
}

pub(super) fn id(params: &ParamBanks, row: u32, location: Option<u32>) -> Option<i32> {
    Some(named(params, row, location)?.id)
}

pub(super) fn name(params: &ParamBanks, row: u32, location: Option<u32>) -> Option<&str> {
    named(params, row, location)?.name.as_deref()
}

/// The value as the fields of the other objects have theirs.
pub(super) fn to_field_value(value: Value) -> sb_fields::Value {
    use sb_fields::Value as Field;
    match value {
        Value::I8(value) => Field::I8(value),
        Value::U8(value) => Field::U8(value),
        Value::I16(value) => Field::I16(value),
        Value::U16(value) => Field::U16(value),
        Value::I32(value) => Field::I32(value),
        Value::U32(value) => Field::U32(value),
        Value::F32(value) => Field::F32(value),
        Value::F64(value) => Field::F64(value),
        Value::Bytes(value) => Field::Bytes(value),
        Value::Text(value) => Field::String(value),
    }
}
