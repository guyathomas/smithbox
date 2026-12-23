use sb_contract::Result;
use sb_fields::{FieldPath, Object, Step, Value};
use sb_io::{Matrix4x4, Quaternion, Vector3};

use super::placement::{vector_at, Layout, LimitEdge, Places};
use super::{rows, transform, Transform};
use crate::session::{EntityData, EntityKind, NewValue};

/// How far matrices can be apart that count as the same.
const SAME: f32 = 0.0001;
/// The least that the dot product of two rotations can be when they count as the same.
const SAME_TURN: f32 = 0.99999;

fn value(object: u32, field: &str, value: Value) -> NewValue {
    NewValue { object, path: FieldPath::from(vec![Step::Field(field.to_owned())]), value }
}

impl Places<'_> {
    /// The values that put an object where the transform says, relative to its parent (`GetUpdateTransformAction`).
    /// Empty for an object without a place. What a type has no field for is left out: a region stays as large as it is,
    /// and an invasion point keeps its rotation.
    ///
    /// For an object of Dark Souls II the paths are the names of columns, of its location's row when that has them.
    pub fn transform_changes(&self, id: u32, to: &Transform, with_scale: bool) -> Result<Vec<NewValue>> {
        let entity = self.map.entity(id)?;
        if let EntityData::Rows { row, location } = entity.data() {
            return Ok(self.row_changes(id, *row, *location, to));
        }
        let Some(object) = self.map.fields(id) else { return Ok(Vec::new()) };
        if entity.kind() == EntityKind::MapLimitEdge {
            if let Some(edge) = LimitEdge::read(object) {
                return Ok(edge_changes(id, &edge, to, with_scale));
            }
        }
        let of_object = |(path, value)| NewValue { object: id, path, value };
        Ok(transform_values(object, to, with_scale).into_iter().map(of_object).collect())
    }

    fn row_changes(&self, id: u32, row: u32, location: Option<u32>, to: &Transform) -> Vec<NewValue> {
        let angles = to.euler() * transform::DEGREES;
        let angles = [angles.x, angles.y - rows::TURN, angles.z];
        let position = [to.position.x, to.position.y, to.position.z];
        let columns = rows::POSITION.into_iter().zip(position).chain(rows::ROTATION.into_iter().zip(angles));
        let has = |column| self.params.is_some_and(|params| rows::value(params, row, location, column).is_some());
        columns.filter(|(name, _)| has(*name)).map(|(name, number)| value(id, name, number.into())).collect()
    }

    /// The values that bring objects back to where they were in the world after they moved to other parents
    /// (`MapPlacement.BuildKeepWorldAction`). `moves` has the [`parent_world`](Self::parent_world) that each had
    /// before.
    pub fn keep_world(&self, moves: &[(u32, Matrix4x4)]) -> Result<Vec<NewValue>> {
        let mut changes = Vec::new();
        for (id, old) in moves {
            changes.extend(self.stay_in_world(*id, old, &self.parent_world(*id)?)?);
        }
        Ok(changes)
    }

    /// The values that keep an object in its place in the world when the world matrix of its parents changes. Empty
    /// when that is about the same. The scale stays as it is.
    pub fn stay_in_world(&self, id: u32, old: &Matrix4x4, new: &Matrix4x4) -> Result<Vec<NewValue>> {
        let entity = self.map.entity(id)?;
        if !entity.kind().has_transform() || nearly_equal(old, new) {
            return Ok(Vec::new());
        }
        let Some(inverse) = new.invert() else { return Ok(Vec::new()) };
        let local = self.local_transform(id)?;
        let rigid = Matrix4x4::from_quaternion(local.rotation) * Matrix4x4::from_translation(local.position);
        let moved = (rigid * *old * inverse).decompose();
        let Some(rotation) = moved.rotation else { return Ok(Vec::new()) };
        if same_rotation(old, new) {
            // The angles aren't written again, because 90 degrees could come back as 89.99999
            if let Some(name) = self.position_field(id) {
                return Ok(vec![value(id, &name, moved.translation.into())]);
            }
        }
        let to = Transform { position: moved.translation, rotation, scale: Vector3::ONE };
        self.transform_changes(id, &to, false)
    }

    /// `None` for what is placed by anything else.
    fn position_field(&self, id: u32) -> Option<String> {
        let object =
            self.map.fields(id).filter(|_| self.map.entity(id).is_ok_and(|e| e.kind() != EntityKind::MapLimitEdge))?;
        let index = Layout::of(object).position?;
        Some(object.object_type().fields.get(index)?.name.to_string())
    }
}

/// The fields that put an object where the transform says, when it has them, also before it is in a map.
pub(crate) fn transform_values(object: &dyn Object, to: &Transform, with_scale: bool) -> Vec<(FieldPath, Value)> {
    let layout = Layout::of(object);
    let values = [
        layout.position.map(|index| (index, to.position)),
        layout.rotation.map(|rotation| (rotation.index, rotation.write(to))),
        layout.scale.filter(|_| with_scale).map(|index| (index, to.scale)),
    ];
    let ty = object.object_type();
    let field = |(index, vector): (usize, Vector3)| {
        let name = ty.fields.get(index)?.name.to_string();
        Some((FieldPath::from(vec![Step::Field(name)]), vector.into()))
    };
    values.into_iter().flatten().filter_map(field).collect()
}

/// Adds degrees to the rotation of an object, for each axis. `None` when it has none.
pub(crate) fn turned_by(object: &dyn Object, degrees: Vector3) -> Option<(FieldPath, Value)> {
    let rotation = Layout::of(object).rotation?;
    let turn = if rotation.radians { degrees * transform::RADIANS } else { degrees };
    let name = object.object_type().fields.get(rotation.index)?.name.to_string();
    Some((vec![Step::Field(name)].into(), (vector_at(object, rotation.index) + turn).into()))
}

/// The ends follow the position and the turn around Y, and with the scale also the length and the height. An end that
/// is higher than the other stays so.
fn edge_changes(id: u32, edge: &LimitEdge, to: &Transform, with_scale: bool) -> Vec<NewValue> {
    let old = edge.transform();
    let forward = Vector3::UNIT_X.rotate(to.rotation);
    let yaw = (-forward.z).atan2(forward.x);
    let turn = Quaternion::from_axis_angle(Vector3::UNIT_Y, yaw - edge.yaw());
    let longer = if with_scale && old.scale.x > 0.0 { to.scale.x / old.scale.x } else { 1.0 };
    let moved = |end: Vector3| to.position + (end - old.position).rotate(turn) * Vector3::new(longer, 1.0, longer);
    let mut changes = vec![value(id, "Start", moved(edge.start).into()), value(id, "End", moved(edge.end).into())];
    if with_scale {
        changes.push(value(id, "Height", to.scale.y.into()));
    }
    changes
}

/// Without the fourth column, which is the same in all of them.
fn nearly_equal(a: &Matrix4x4, b: &Matrix4x4) -> bool {
    let near = |a: Vector3, b: Vector3| {
        let apart = (a - b).abs();
        apart.x < SAME && apart.y < SAME && apart.z < SAME
    };
    a.rows().iter().zip(b.rows()).all(|(a, b)| near(a.xyz(), b.xyz()))
}

fn same_rotation(a: &Matrix4x4, b: &Matrix4x4) -> bool {
    let (a, b) = (a.decompose(), b.decompose());
    // A rotation is the same with all signs turned around
    a.rotation.zip(b.rotation).is_some_and(|(a, b)| a.dot(b).abs() > SAME_TURN)
}
