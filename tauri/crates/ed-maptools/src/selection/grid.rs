//! Puts the selected objects on one of the grids of the Map Editor (`AdjustToGridAction`). Which axes it is about is in the
//! settings of each grid.

use ed_map::actions::set_transforms;
use ed_map::entities::{Places, Transform};
use sb_contract::{Changes, Project, Registry, Result};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_settings::settings::{ViewportGridRootAxis, ViewportGridSettings};
use sb_settings::Settings;
use sb_viewport::gizmos::{grid_place, GridEditor, GridKind};
use serde::Deserialize;
use ts_rs::TS;

use super::refused;
use super::select::selected;

pub(super) fn register(r: &mut Registry) {
    r.edit("map/selection/adjust-to-grid", adjust);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AdjustMapObjectsToGrid")]
pub struct Adjust {
    pub view: u32,
    pub grid: GridKind,
}

/// One step for all that have a place. Null when they are on the grid already.
fn adjust(project: &mut Project, args: Adjust) -> Result<Option<Changes>> {
    project.take_back()?;
    let settings = project.shared.get::<Settings>();
    let grid = args.grid.of(GridEditor::Map.grids(&settings));
    let mut to = Vec::new();
    for (map, object) in selected(project, args.view)? {
        if map.entity(object)?.kind().has_transform() {
            to.push((object, on_grid(&Places::of(project, map).local_transform(object)?, grid)));
        }
    }
    if to.is_empty() {
        return Err(refused(project, "MAPSEL_No_Placed"));
    }
    set_transforms(project, &to, false)?.map(|step| step.run(project)).transpose()
}

fn on_grid(from: &Transform, grid: &ViewportGridSettings) -> Transform {
    let place = grid_place(grid);
    Transform {
        position: snap_position(from.position, place.position, place.rotation, grid),
        rotation: snap_rotation(from.rotation, place.rotation, grid),
        scale: from.scale,
    }
}

/// The nearest crossing of a grid at `origin`. Along the root axis it is the plane of the grid itself. An axis that isn't
/// snapped keeps its value (`SnapPositionToGrid`).
pub fn snap_position(at: Vector3, origin: Vector3, rotation: Quaternion, grid: &ViewportGridSettings) -> Vector3 {
    let world = Matrix4x4::from_quaternion(rotation) * Matrix4x4::from_translation(origin);
    let Some(local) = world.invert() else { return at };
    let size = grid.SectionSize.max(0.001);
    let at = at.transform(&local);
    let snap = |value: f32, is_on: bool, axis: ViewportGridRootAxis| match is_on {
        false => value,
        true if grid.RootAxis == axis => 0.0,
        true => (value / size).round_ties_even() * size,
    };
    let snapped = Vector3::new(
        snap(at.x, grid.SnapPosition_X, ViewportGridRootAxis::X),
        snap(at.y, grid.SnapPosition_Y, ViewportGridRootAxis::Y),
        snap(at.z, grid.SnapPosition_Z, ViewportGridRootAxis::Z),
    );
    snapped.transform(&world)
}

/// Takes the axes of the grid in place of those of the object (`SnapRotationToGrid`).
pub fn snap_rotation(rotation: Quaternion, grid_rotation: Quaternion, grid: &ViewportGridSettings) -> Quaternion {
    let mut turned = Matrix4x4::from_quaternion(rotation);
    let of_grid = Matrix4x4::from_quaternion(grid_rotation);
    if grid.SnapRotation_X {
        (turned.m11, turned.m12, turned.m13) = (of_grid.m11, of_grid.m12, of_grid.m13);
    }
    if grid.SnapRotation_Y {
        (turned.m21, turned.m22, turned.m23) = (of_grid.m21, of_grid.m22, of_grid.m23);
    }
    if grid.SnapRotation_Z {
        (turned.m31, turned.m32, turned.m33) = (of_grid.m31, of_grid.m32, of_grid.m33);
    }
    Quaternion::from_rotation_matrix(&turned)
}
