//! The objects of Dark Souls II that are rows of params.

use ed_param::bank::ParamBanks;
use sb_io::{Quaternion, Vector3};
use sb_params::{Row, Value};

use super::transform::{self, to_radians, Transform};
use crate::session::EntityKind;

pub(crate) const POSITION: [&str; 3] = ["PositionX", "PositionY", "PositionZ"];
pub(crate) const ROTATION: [&str; 3] = ["RotationX", "RotationY", "RotationZ"];
pub(crate) const SCALE: [&str; 3] = ["ScaleX", "ScaleY", "ScaleZ"];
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
pub(crate) fn to_field_value(value: Value) -> sb_fields::Value {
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

/// Where an object is, by the numbers in its columns.
pub(crate) fn transform(kind: EntityKind, read: impl Fn(&str) -> Option<f32>) -> Transform {
    let vector = |names: [&str; 3], default: f32| {
        let [x, y, z] = names.map(|name| read(name).unwrap_or(default));
        Vector3::new(x, y, z)
    };
    let rotation = match ROTATION.map(&read) {
        [None, None, None] => Quaternion::IDENTITY,
        [None, Some(y), _] => transform::from_euler(Vector3::new(0.0, to_radians(y), 0.0)),
        [x, y, z] => {
            let turned = y.map_or(0.0, |y| y + TURN);
            let angles = [x.unwrap_or(0.0), turned, z.unwrap_or(0.0)].map(to_radians);
            transform::from_euler(Vector3::new(angles[0], angles[1], angles[2]))
        }
    };
    let scale = match kind {
        EntityKind::DS2EventLocation => vector(SCALE, 1.0),
        _ => Vector3::ONE,
    };
    Transform { position: vector(POSITION, 0.0), rotation, scale }
}

fn columns(names: [&'static str; 3], values: Vector3) -> impl Iterator<Item = (&'static str, f32)> {
    names.into_iter().zip([values.x, values.y, values.z])
}

pub(crate) fn position_columns(position: Vector3) -> impl Iterator<Item = (&'static str, f32)> {
    columns(POSITION, position)
}

pub(crate) fn scale_columns(scale: Vector3) -> impl Iterator<Item = (&'static str, f32)> {
    columns(SCALE, scale)
}

/// The columns that put an object where the transform says, whether it has them or not.
pub(crate) fn transform_columns(to: &Transform) -> impl Iterator<Item = (&'static str, f32)> {
    let angles = to.euler() * transform::DEGREES;
    position_columns(to.position).chain(columns(ROTATION, Vector3::new(angles.x, angles.y - TURN, angles.z)))
}
