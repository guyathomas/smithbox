use sb_contract::{Project, Result};
use sb_fields::{Step, Value};
use sb_io::{Matrix4x4, Vector3};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::set_fields;
use super::step::{MapStep, Placement};
use crate::entities::{rows, Places, Transform};
use crate::session::{EntityData, MapSession, NewValue, OpenMap};

/// Puts objects where the transforms say, relative to their parents (`GetUpdateTransformAction`). `None` when all are
/// there. What a type has no field for is left out. The scale is for objects that are scaled on purpose: that of a
/// region is the size of its shape, which this doesn't change.
///
/// Several objects are one step. Give it to [`live`](sb_edit::Edit::live) while they are dragged.
pub fn set_transforms(project: &Project, to: &[(u32, Transform)], with_scale: bool) -> Result<Option<MapStep>> {
    let change =
        |(object, to): &(u32, Transform)| places_of(project, *object)?.transform_changes(*object, to, with_scale);
    set_each(project, to.iter().map(change))
}

/// Brings objects back to where they were in the world after something else moved the parents they have
/// (`MapPlacement.BuildKeepWorldAction`). Each comes with the [`parent_world`](Places::parent_world) from before.
/// `None` when they are there.
pub fn keep_world(project: &Project, moves: &[(u32, Matrix4x4)]) -> Result<Option<MapStep>> {
    set_fields(project, placed(project, &Placement::InWorld(moves.to_vec()))?)
}

/// Moves objects together, so that their center comes to a point in the world, and they stay as they are to each other
/// (`PullToCameraAction.BuildMoveToPointAction`). `center` is that of what is drawn of them, or by default the middle
/// of their positions. `None` when they are there, or have no place.
pub fn move_to_point(
    project: &Project,
    objects: &[u32],
    center: Option<Vector3>,
    point: Vector3,
) -> Result<Option<MapStep>> {
    set_fields(project, around(project, objects, center, point)?)
}

/// A value that the user keeps to give it to other objects (`ApplySavedPosition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Saved {
    Position,
    Rotation,
    Scale,
}

/// Gives objects the position, rotation or scale that the settings hold, as their fields have it. Those without the
/// field are left out.
pub fn apply_saved(project: &Project, objects: &[u32], saved: Saved) -> Result<Option<MapStep>> {
    let settings = project.shared.get::<Settings>();
    let settings = &settings.map_editor;
    let (field, value) = match saved {
        Saved::Position => ("Position", settings.SavedPosition),
        Saved::Rotation => ("Rotation", settings.SavedRotation),
        Saved::Scale => ("Scale", settings.SavedScale),
    };
    let value = Vector3::new(value.x, value.y, value.z);
    let session: &MapSession = project.parts.get()?;
    let mut values = Vec::with_capacity(objects.len());
    for object in objects {
        values.extend(new_vector(session.map_of(*object)?, *object, field, value));
    }
    set_fields(project, values)
}

/// `None` when the object has no such field.
fn new_vector(map: &OpenMap, object: u32, field: &str, value: Vector3) -> Option<NewValue> {
    let has_it = matches!(map.value(object, field), Ok(Value::Vector3(_)));
    has_it.then(|| NewValue { object, path: vec![Step::Field(field.to_owned())].into(), value: value.into() })
}

fn set_each(project: &Project, changes: impl Iterator<Item = Result<Vec<NewValue>>>) -> Result<Option<MapStep>> {
    set_fields(project, changes.collect::<Result<Vec<_>>>()?.concat())
}

fn places_of(project: &Project, object: u32) -> Result<Places<'_>> {
    let map = project.parts.get::<MapSession>()?.map_of(object)?;
    Ok(Places::of(project, map))
}

/// The values that put objects in their places.
pub(super) fn placed(project: &Project, placement: &Placement) -> Result<Vec<NewValue>> {
    match placement {
        Placement::InWorld(moves) => {
            let mut values = Vec::new();
            for moved in moves {
                values.extend(places_of(project, moved.0)?.keep_world(&[*moved])?);
            }
            Ok(values)
        }
        Placement::Around { objects, point } => around(project, objects, None, *point),
        Placement::At { object, point } => {
            let root = places_of(project, *object)?.root_transform(*object)?;
            let local = (*point - root.position).rotate(root.rotation.inverse());
            let map = project.parts.get::<MapSession>()?.map_of(*object)?;
            if !matches!(map.entity(*object)?.data(), EntityData::Rows { .. }) {
                return Ok(new_vector(map, *object, "Position", local).into_iter().collect());
            }
            let column = |(name, value): (&str, f32)| NewValue {
                object: *object,
                path: vec![Step::Field(name.to_owned())].into(),
                value: value.into(),
            };
            let places = Places::of(project, map);
            let columns = rows::position_columns(local).filter(|(name, _)| places.property(*object, name).is_some());
            Ok(columns.map(column).collect())
        }
    }
}

fn around(project: &Project, objects: &[u32], center: Option<Vector3>, point: Vector3) -> Result<Vec<NewValue>> {
    let session: &MapSession = project.parts.get()?;
    let has_place = |object: &u32| session.entity(*object).is_ok_and(|entity| entity.kind().has_transform());
    let objects: Vec<_> = objects.iter().copied().filter(has_place).collect();
    let mut sum = Vector3::ZERO;
    for object in &objects {
        sum += places_of(project, *object)?.root_local_transform(*object)?.position;
    }
    let center = center.unwrap_or(sum / objects.len() as f32);

    let mut values = Vec::new();
    for object in objects {
        let places = places_of(project, object)?;
        let (local, root) = (places.local_transform(object)?, places.root_transform(object)?);
        let back = root.rotation.inverse();
        let to_local = |point: Vector3| point.rotate(back) - root.position.rotate(back);
        let position = to_local(point) - (to_local(center) - local.position);
        // The angles are taken from the rotation twice, as in the C#
        values.extend(places.transform_changes(object, &Transform::new(position, local.euler()), false)?);
    }
    Ok(values)
}
