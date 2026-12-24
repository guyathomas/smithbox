use std::f32::consts::PI;

use sb_io::{Matrix4x4, Vector3};
use sb_settings::{
    GizmosMode, GizmosOrigin, GizmosSpace, KeybindId, MousebindId, ViewportGridSettings, ViewportSettings,
};

use super::drag::{Grip, Snapping};
use super::{grid_place, Axis, HandleShape};
use crate::math_camera::{Input, Ray, Transform, ViewMode, ViewportCamera};

/// How the user wants the handles to be. All viewports share it, and it stays in the settings. C#: `GizmoState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GizmoChoice {
    pub mode: GizmosMode,
    pub space: GizmosSpace,
    pub origin: GizmosOrigin,
}

impl GizmoChoice {
    pub fn of(settings: &ViewportSettings) -> Self {
        Self {
            mode: settings.Viewport_Gizmo_Mode,
            space: settings.Viewport_Gizmo_Space,
            origin: settings.Viewport_Gizmo_Origin,
        }
    }

    pub fn write(self, settings: &mut ViewportSettings) {
        settings.Viewport_Gizmo_Mode = self.mode;
        settings.Viewport_Gizmo_Space = self.space;
        settings.Viewport_Gizmo_Origin = self.origin;
    }

    /// What the keys make of it, for a frame in which a viewport or something beside it that takes them has the focus. C#: `OnShortcut`.
    #[must_use]
    pub fn after_keys(mut self, input: &Input) -> Self {
        for (key, mode) in [
            (KeybindId::Cycle_Gizmo_Translation_Mode, GizmosMode::Translate),
            (KeybindId::Cycle_Gizmo_Rotation_Mode, GizmosMode::Rotate),
            (KeybindId::Cycle_Gizmo_Scale_Mode, GizmosMode::Scale),
        ] {
            if input.is_pressed(key) {
                self.mode = mode;
            }
        }
        if input.is_pressed(KeybindId::Cycle_Gizmo_Origin_Mode) {
            self.origin = match self.origin {
                GizmosOrigin::World => GizmosOrigin::BoundingBox,
                GizmosOrigin::BoundingBox => GizmosOrigin::World,
                other => other,
            };
        }
        if input.is_pressed(KeybindId::Cycle_Gizmo_Space_Mode) {
            self.space = match self.space {
                GizmosSpace::Local => GizmosSpace::World,
                GizmosSpace::World => GizmosSpace::Local,
                other => other,
            };
        }
        self
    }
}

/// What the handles are for: the selection, a grid, or what a tool has picked. C#: `IGizmoTarget`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GizmoTarget<T> {
    /// It comes back with each [`Drag`]
    pub what: T,
    pub place: Transform,
    /// If not, it is moved when the user has chosen to scale
    pub can_be_scaled: bool,
}

/// What to do with the thing that is dragged
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag<T> {
    /// What the drag began with, whatever the target is by now
    pub what: T,
    pub mode: GizmosMode,
    pub from: Transform,
    pub to: Transform,
    /// The button was let go: make it an edit. Until then show it only. Then also call
    /// [`ClickSelection::pause`](crate::ClickSelection::pause), or the click selects what is behind the handle.
    pub is_over: bool,
}

/// What the handles have to know in a frame
#[derive(Debug, Clone, Copy)]
pub struct GizmoFrame<'a> {
    pub settings: &'a ViewportSettings,
    pub input: &'a Input,
    pub camera: &'a ViewportCamera,
    /// Of the pointer
    pub ray: Ray,
    /// Whether it is the viewport that the user works in. The handles are only in that one.
    pub is_active: bool,
    /// The viewport has the pointer and takes edits
    pub can_start: bool,
    /// The grid that moves snap to with Ctrl held. See [`GridTool::snap_grid`](super::GridTool::snap_grid).
    pub snap_grid: Option<&'a ViewportGridSettings>,
}

/// How the handles are drawn
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GizmoView {
    pub mode: GizmosMode,
    pub world: Matrix4x4,
    /// The handle that the pointer is over or drags
    pub hovered: Option<Axis>,
}

/// The handles of a viewport. C#: `Gizmos`.
#[derive(Debug, Clone)]
pub struct Gizmo<T> {
    drag: Option<Current<T>>,
    view: Option<GizmoView>,
}

#[derive(Debug, Clone)]
struct Current<T> {
    what: T,
    grip: Grip,
    to: Transform,
}

impl<T> Default for Gizmo<T> {
    fn default() -> Self {
        Self { drag: None, view: None }
    }
}

impl<T: Copy> Gizmo<T> {
    /// Then clicks and boxes select nothing. C#: `IsMouseBusy`.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// `None` while nothing is shown
    pub fn view(&self) -> Option<GizmoView> {
        self.view
    }

    /// Call it once in every frame. `target` is `None` when there is nothing to move.
    pub fn update(&mut self, frame: &GizmoFrame, target: Option<GizmoTarget<T>>) -> Option<Drag<T>> {
        // A drag waits until the viewport is active again
        if !frame.is_active || !frame.settings.Viewport_Render_Gizmos {
            self.view = None;
            return None;
        }
        let is_held = frame.input.is_mouse_down(MousebindId::Viewport_Gizmo_Interaction_Action);
        if let Some(Current { what, grip, to }) = &mut self.drag {
            if is_held {
                let rotation_step = frame.settings.Viewport_Gizmo_Snap_Rotation_Step;
                let snapping = frame.input.ctrl().then_some(Snapping { rotation_step });
                // Where the pointer says nothing, it stays where it was
                *to = grip.drag(&frame.ray, snapping).unwrap_or(*to);
            }
            let drag = Drag { what: *what, mode: grip.mode, from: grip.from, to: *to, is_over: !is_held };
            self.view =
                Some(GizmoView { mode: grip.mode, world: world(frame, to), hovered: is_held.then_some(grip.axis) });
            if !is_held {
                self.drag = None;
            }
            return Some(drag);
        }

        let Some(target) = target else {
            self.view = None;
            return None;
        };
        let mode = match frame.settings.Viewport_Gizmo_Mode {
            GizmosMode::Scale if !target.can_be_scaled => GizmosMode::Translate,
            mode => mode,
        };
        let world = world(frame, &target.place);
        let hovered = HandleShape::find(mode, &frame.ray, &world);
        self.view = Some(GizmoView { mode, world, hovered });
        if let Some(axis) = hovered.filter(|_| frame.can_start && is_held) {
            let squares = |grid: &ViewportGridSettings| (grid.SectionSize > 0.0).then_some(grid.SectionSize);
            // A grid that is moved itself snaps to where it was
            let grid = frame.snap_grid.and_then(|grid| Some((grid_place(grid), squares(grid)?)));
            let grip = Grip::new(mode, axis, target.place, &frame.ray, grid);
            self.drag = Some(Current { what: target.what, grip, to: target.place });
        }
        None
    }
}

/// The handles keep their size on the screen. In perspective they grow with the distance. In the other views the distance doesn't matter,
/// so they grow with the height of the view, to take as much of it as in perspective.
fn world(frame: &GizmoFrame, place: &Transform) -> Matrix4x4 {
    let (settings, camera) = (frame.settings, frame.camera);
    let distance = if camera.view_mode == ViewMode::Perspective {
        (place.position - camera.transform.position).length()
    } else {
        camera.orthographic_size / (2.0 * (settings.Viewport_Camera_FOV * PI / 360.0).tan())
    };
    let scale = Vector3::splat(distance * settings.Viewport_Gizmo_Size_Distance_Scale);
    Transform::new(place.position, place.rotation, scale).world_matrix()
}
