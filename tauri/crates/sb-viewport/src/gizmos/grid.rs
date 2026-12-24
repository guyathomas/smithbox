use std::f32::consts::PI;

use sb_io::{Matrix4x4, Vector3};
use sb_settings::{GizmosMode, Settings, ViewportGridSet, ViewportGridSettings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Drag;
use crate::math_camera::{quaternion_to_euler, Transform};

/// Which editor's grids. C#: `ViewportGridEditor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GridEditor {
    Map,
    Model,
    TimeAct,
    Gparam,
    Fx,
    Lua,
    Animation,
}

impl GridEditor {
    pub fn grids(self, settings: &Settings) -> &ViewportGridSet {
        match self {
            Self::Map => &settings.map_editor.MapEditor_Grids,
            Self::Model => &settings.model_editor.ModelEditor_Grids,
            Self::TimeAct => &settings.time_act_editor.TimeActEditor_Grids,
            Self::Gparam => &settings.gparam_editor.GparamEditor_Grids,
            Self::Fx => &settings.fx_editor.FxEditor_Grids,
            Self::Lua => &settings.lua_editor.LuaEditor_Grids,
            Self::Animation => &settings.interface.Interface_AnimationEditor_Grids,
        }
    }

    pub fn grids_mut(self, settings: &mut Settings) -> &mut ViewportGridSet {
        match self {
            Self::Map => &mut settings.map_editor.MapEditor_Grids,
            Self::Model => &mut settings.model_editor.ModelEditor_Grids,
            Self::TimeAct => &mut settings.time_act_editor.TimeActEditor_Grids,
            Self::Gparam => &mut settings.gparam_editor.GparamEditor_Grids,
            Self::Fx => &mut settings.fx_editor.FxEditor_Grids,
            Self::Lua => &mut settings.lua_editor.LuaEditor_Grids,
            Self::Animation => &mut settings.interface.Interface_AnimationEditor_Grids,
        }
    }
}

/// C#: `ViewportGridType`
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum GridKind {
    #[default]
    Primary,
    Secondary,
    Tertiary,
}

impl GridKind {
    pub const ALL: [Self; 3] = [Self::Primary, Self::Secondary, Self::Tertiary];

    pub fn of(self, grids: &ViewportGridSet) -> &ViewportGridSettings {
        match self {
            Self::Primary => &grids.Primary,
            Self::Secondary => &grids.Secondary,
            Self::Tertiary => &grids.Tertiary,
        }
    }

    pub fn of_mut(self, grids: &mut ViewportGridSet) -> &mut ViewportGridSettings {
        match self {
            Self::Primary => &mut grids.Primary,
            Self::Secondary => &mut grids.Secondary,
            Self::Tertiary => &mut grids.Tertiary,
        }
    }
}

/// Where a grid is. It is drawn, moved and snapped to there. C#: `GetGridTransform`.
pub fn grid_place(grid: &ViewportGridSettings) -> Transform {
    let read = |v: sb_settings::Vector3| Vector3::new(v.x, v.y, v.z);
    Transform::from_euler(read(grid.Position), read(grid.Rotation) * (PI / 180.0))
}

/// Moves and turns a grid. `None` leaves that as it is: angles that go through a rotation and back come out a little different.
pub fn set_grid_place(grid: &mut ViewportGridSettings, position: Option<Vector3>, turned_as: Option<&Transform>) {
    let write = |v: Vector3| sb_settings::Vector3::new(v.x, v.y, v.z);
    if let Some(position) = position {
        grid.Position = write(position);
    }
    if let Some(place) = turned_as {
        grid.Rotation = write(quaternion_to_euler(place.rotation.normalize()) * (180.0 / PI));
    }
}

/// Which grid of an editor the user works with. It isn't saved. C#: the static fields of `ViewportGridConfig` and `ViewportGridMovement`,
/// and what the buttons of `ViewportGridTool` do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GridTool {
    current: GridKind,
    is_moving: bool,
}

impl GridTool {
    /// The grid that the tool shows
    pub fn current(&self) -> GridKind {
        self.current
    }

    /// The handles move the current grid instead of the selection
    pub fn is_moving(&self) -> bool {
        self.is_moving
    }

    pub fn select(&mut self, kind: GridKind) {
        self.is_moving &= self.current == kind;
        self.current = kind;
    }

    pub fn set_visible(&mut self, grids: &mut ViewportGridSet, kind: GridKind, is_visible: bool) {
        kind.of_mut(grids).Display = is_visible;
        self.is_moving &= is_visible || kind != self.current;
    }

    /// A grid that is moved is shown, or there would be no handles. Clicks have to be paused for this.
    pub fn toggle_moving(&mut self, grids: &mut ViewportGridSet) {
        self.is_moving = !self.is_moving;
        if self.is_moving {
            self.current.of_mut(grids).Display = true;
        }
    }

    /// The place of the grid for the handles while it is moved, always turned as the grid, so that the arrows go along it. It can't be
    /// scaled, and takes no undo. Grids are only drawn, moved and snapped to while their editor has the focus.
    pub fn moving_place(&self, grids: &ViewportGridSet) -> Option<Transform> {
        let grid = self.current.of(grids);
        (self.is_moving && grid.Display).then(|| grid_place(grid))
    }

    /// The same at every frame of a drag as at its end
    pub fn drag<T>(&self, grids: &mut ViewportGridSet, drag: &Drag<T>) {
        if self.is_moving {
            let grid = self.current.of_mut(grids);
            match drag.mode {
                GizmosMode::Translate => set_grid_place(grid, Some(drag.to.position), None),
                GizmosMode::Rotate => set_grid_place(grid, None, Some(&drag.to)),
                _ => {}
            }
        }
    }

    /// The grid that moves snap to, for [`GizmoFrame::snap_grid`](super::GizmoFrame::snap_grid)
    pub fn snap_grid<'a>(&self, grids: &'a ViewportGridSet) -> Option<&'a ViewportGridSettings> {
        Some(self.current.of(grids)).filter(|grid| grid.Display)
    }
}

/// The square that a grid is drawn on
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPlane {
    /// Of a square from -1 to 1
    pub world: Matrix4x4,
    /// On each side of the middle
    pub cells: i32,
    /// Where the middle is, in whole squares from the place of the grid
    pub offset: [f32; 2],
}

impl GridPlane {
    pub fn new(grid: &ViewportGridSettings, camera: Vector3) -> Self {
        let cells = grid.Size.max(1);
        let size = grid.SectionSize.max(0.001);
        // One square more than the grid has, on which its last lines end
        let scale = cells.saturating_add(1) as f32 * size;
        let place = grid_place(grid).world_matrix();
        // It follows the camera in whole squares, so that the lines stay where they are
        let offset = match place.invert() {
            Some(to_grid) if grid.FollowCamera => {
                let camera = camera.transform(&to_grid);
                [camera.x, camera.z].map(|along| (along / size).round_ties_even())
            }
            _ => [0.0; 2],
        };
        let world = Matrix4x4::from_scale(Vector3::new(scale, 1.0, scale))
            * Matrix4x4::from_translation(Vector3::new(offset[0] * size, 0.0, offset[1] * size))
            * place;
        Self { world, cells, offset }
    }
}
