use ed_map::actions::set_transforms;
use ed_map::entities::{Places, Transform};
use ed_map::session::{MapSession, MapViews};
use sb_contract::{AppError, Changes, Project, Result};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_settings::{Settings, ViewportGridRootAxis, ViewportGridSettings};
use sb_viewport::{grid_place, GridKind};
use serde::Deserialize;
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct SnapGrid {
    view: u32,
    grid: GridKind,
}

pub(super) fn snap(project: &mut Project, args: SnapGrid) -> Result<Option<Changes>> {
    project.take_back()?;
    let settings = project.shared.get::<Settings>();
    let grid = args.grid.of(&settings.map_editor.MapEditor_Grids);
    let session = project.parts.get::<MapSession>()?;
    let mut places = Vec::new();
    for &id in project.parts.get::<MapViews>()?.get(args.view)?.objects() {
        let map = session.map_of(id)?;
        let current = Places::of(project, map).local_transform(id)?;
        places.push((id, snapped(current, grid)?));
    }
    set_transforms(project, &places, false)?.map(|step| step.run(project)).transpose()
}

/// AdjustToGridAction operates in local space, rounds ties to even and projects a selected root
/// axis onto the grid plane. For rotation it takes individual basis vectors from the grid.
fn snapped(current: Transform, grid: &ViewportGridSettings) -> Result<Transform> {
    let place = grid_place(grid);
    let mut world = Matrix4x4::from_quaternion(place.rotation);
    world.set_translation(place.position);
    let inverse = world.invert().ok_or_else(|| AppError::invalid("Invalid grid transform"))?;
    let pos = current.position.transform(&inverse);
    let scale = grid.SectionSize.max(0.001);
    let axis = |value: f32, apply: bool, axis: ViewportGridRootAxis| {
        if !apply {
            value
        } else if grid.RootAxis == axis {
            0.0
        } else {
            (value / scale).round_ties_even() * scale
        }
    };
    let local = Vector3::new(
        axis(pos.x, grid.SnapPosition_X, ViewportGridRootAxis::X),
        axis(pos.y, grid.SnapPosition_Y, ViewportGridRootAxis::Y),
        axis(pos.z, grid.SnapPosition_Z, ViewportGridRootAxis::Z),
    );
    let mut turn = Matrix4x4::from_quaternion(current.rotation);
    if grid.SnapRotation_X {
        (turn.m11, turn.m12, turn.m13) = (world.m11, world.m12, world.m13);
    }
    if grid.SnapRotation_Y {
        (turn.m21, turn.m22, turn.m23) = (world.m21, world.m22, world.m23);
    }
    if grid.SnapRotation_Z {
        (turn.m31, turn.m32, turn.m33) = (world.m31, world.m32, world.m33);
    }
    Ok(Transform {
        position: local.transform(&world),
        rotation: Quaternion::from_rotation_matrix(&turn),
        scale: current.scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_grid_projects_only_enabled_axes_and_keeps_the_scale() {
        let grid = ViewportGridSettings {
            Position: sb_settings::Vector3::new(2.0, 4.0, 0.0),
            SectionSize: 2.,
            RootAxis: ViewportGridRootAxis::Y,
            SnapPosition_Z: false,
            ..Default::default()
        };
        let current =
            Transform { position: Vector3::new(7., 9., 3.25), scale: Vector3::new(1., 2., 3.), ..Default::default() };
        let result = snapped(current, &grid).unwrap();
        assert_eq!(result.position, Vector3::new(6., 4., 3.25));
        assert_eq!(result.scale, current.scale);
    }
    #[test]
    fn rotation_is_taken_from_the_chosen_grid() {
        let grid = ViewportGridSettings { Rotation: sb_settings::Vector3::new(0., 90., 0.), ..Default::default() };
        let result = snapped(Transform::default(), &grid).unwrap();
        let expected = grid_place(&grid).rotation;
        assert!((result.rotation.y - expected.y).abs() < 1e-5);
        assert!((result.rotation.w - expected.w).abs() < 1e-5);
    }
}
