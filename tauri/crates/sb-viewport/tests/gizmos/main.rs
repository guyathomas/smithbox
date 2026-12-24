//! Compares the handles and the grids with C# (tauri/parity-app, RendererGizmosGrids.cs), and checks what is different here.
//! `crates/sb-render/tests/gizmos_grids.rs` compares how they are drawn.

mod differences;
mod parity;

use std::sync::Arc;

use sb_io::{Quaternion, Vector3};
use sb_settings::{Keybinds, ViewportSettings};
use sb_viewport::*;

/// Somebody with a mouse in front of a viewport
struct User {
    settings: ViewportSettings,
    camera: ViewportCamera,
    input: Input,
}

const CTRL: i32 = 3;

impl User {
    fn new(settings: ViewportSettings) -> Self {
        let camera = ViewportCamera::new(ViewportRect::new(0, 0, 800, 600), &settings);
        Self { settings, camera, input: Input::new(Arc::new(Keybinds::default())) }
    }

    fn hold(&mut self, button: bool, ctrl: bool) {
        let button = InputChange::Button { button: MouseButton::Left as i32, down: button };
        let changes = vec![button, InputChange::Key { key: CTRL, down: ctrl }];
        self.input.advance(&InputFrame { changes, ..Default::default() });
    }

    fn frame(&self, ray: Ray) -> GizmoFrame<'_> {
        let Self { settings, camera, input } = self;
        GizmoFrame { settings, input, camera, ray, is_active: true, can_start: true, snap_grid: None }
    }
}

fn is_near(a: Vector3, b: Vector3, scale: f32) -> bool {
    a.distance(b) <= 2e-5 * scale.max(1.0)
}

/// The same turn, whichever sign it has
fn is_same_turn(a: Quaternion, b: Quaternion) -> bool {
    (a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w).abs() > 1.0 - 1e-5
}
