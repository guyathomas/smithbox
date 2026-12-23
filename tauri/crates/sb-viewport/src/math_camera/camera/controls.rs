//! How the mouse and the keys move the camera. C#: `ViewportCamera.UpdateInput`.

use std::f32::consts::FRAC_PI_2;

use sb_io::{Vector2, Vector3};
use sb_settings::{KeybindId, ViewportSettings};

use super::super::{Input, MouseButton, PresetView, ViewMode};
use super::{SettingsChange, ViewportCamera};

/// How much one step of the wheel changes a speed, the zoom and the slice.
const WHEEL_STEP: f32 = 1.15;

/// 1, -1 or 0. C# only looks at the direction too.
fn wheel_direction(input: &Input) -> f32 {
    if input.wheel > 0.0 {
        1.0
    } else if input.wheel < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// What the host does after [`ViewportCamera::update`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraUpdate {
    /// A mouse button is held, so the keys move the camera and aren't shortcuts. C#: the result of `UpdateInput`.
    pub is_busy: bool,
    /// While the camera is turned: hide the pointer, keep it in the window and send its motion. The position is where
    /// the turning began. When this is `None` again, free the pointer and put it back there. C# does that with SDL.
    pub capture: Option<Vector2>,
    pub settings: SettingsChange,
}

impl ViewportCamera {
    /// Moves the camera by one frame of input. C#: `UpdateInput`.
    ///
    /// Call it only while the viewport takes input: the pointer is over it, and no tool uses the mouse. While the last
    /// result had a capture, call it in every frame, and also after [`Input::release_all`].
    pub fn update(&mut self, input: &Input, settings: &ViewportSettings) -> CameraUpdate {
        let mut change = SettingsChange::default();
        // The first one that is held counts
        let button =
            [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Button1, MouseButton::Button2]
                .into_iter()
                .find(|button| input.is_button_down(*button));

        self.use_view_keys(input, settings);

        let Some(button) = button else {
            // `pan_from` stays, as in C#: the next drag with the middle button then starts with a jump, from where the
            // last one ended
            self.look_from = None;
            self.use_wheel(input, settings, &mut change);
            return CameraUpdate { settings: change, ..CameraUpdate::default() };
        };

        self.reset_on_key(input);
        self.move_with_keys(input, settings, &mut change);
        self.turn(button, input, settings);
        self.pan(button, input);
        self.limit_pitch();
        CameraUpdate { is_busy: true, capture: self.look_from, settings: change }
    }

    /// C#: `HandleViewKeys`. They need no mouse button.
    fn use_view_keys(&mut self, input: &Input, settings: &ViewportSettings) {
        // The keys with Alt go first: the ones without it are pressed as well then
        let views = [
            (KeybindId::Viewport_View_Bottom, PresetView::Bottom),
            (KeybindId::Viewport_View_Back, PresetView::Back),
            (KeybindId::Viewport_View_Left, PresetView::Left),
            (KeybindId::Viewport_View_Top, PresetView::Top),
            (KeybindId::Viewport_View_Front, PresetView::Front),
            (KeybindId::Viewport_View_Right, PresetView::Right),
        ];
        if let Some((_, view)) = views.into_iter().find(|(key, _)| input.is_pressed(*key)) {
            self.set_preset_view(view, settings);
        } else if input.is_pressed(KeybindId::Viewport_Snap_View_To_Axis) {
            self.snap_to_nearest_axis();
        } else if input.is_pressed(KeybindId::Viewport_Cycle_View_Mode) {
            self.set_view_mode(self.view_mode.next(), settings);
        } else if input.is_pressed(KeybindId::Viewport_Toggle_Slice) {
            self.slice = !self.slice;
        }
    }

    /// The wheel in an orthographic or oblique view: with Alt it changes the slice, else it zooms.
    /// C#: `HandleSliceWheel` and `ZoomOrthographic`.
    fn use_wheel(&mut self, input: &Input, settings: &ViewportSettings, change: &mut SettingsChange) {
        let direction = wheel_direction(input);
        if direction == 0.0 || self.view_mode == ViewMode::Perspective {
            return;
        }
        if !self.is_slicing() || !input.alt() {
            self.zoom(direction, input.pointer, settings);
        } else if input.shift() {
            self.focus_distance += direction * (self.slice_half_depth * 0.5).max(0.05);
        } else {
            *change = self.set_slice_half_depth(self.slice_half_depth * WHEEL_STEP.powf(direction));
        }
    }

    /// Zooms by one step of the wheel. The point under the cursor stays there, if the setting for that is on.
    fn zoom(&mut self, direction: f32, cursor: Vector2, settings: &ViewportSettings) {
        let old = self.orthographic_size;
        self.set_orthographic_size(old * WHEEL_STEP.powf(-direction));
        let new = self.orthographic_size;
        let rect = self.rect;
        if new == old || rect.width <= 0 || rect.height <= 0 || !settings.Viewport_Orthographic_Zoom_To_Cursor {
            return;
        }
        // -1 to 1 across the view
        let (width, height) = (rect.width as f32, rect.height as f32);
        let x = 2.0 * (cursor.x - rect.x as f32) / width - 1.0;
        let y = 1.0 - 2.0 * (cursor.y - rect.y as f32) / height;
        if (-1.0..=1.0).contains(&x) && (-1.0..=1.0).contains(&y) {
            let half_height = old * 0.5;
            let half_width = half_height * width / height;
            let right = Vector3::UNIT_X.rotate(self.transform.rotation);
            let up = Vector3::UNIT_Y.rotate(self.transform.rotation);
            let offset = right * (x * half_width) + up * (y * half_height);
            self.transform.position += offset * (1.0 - new / old);
        }
    }

    /// C#: `CheckResetAction`. It only works while a mouse button is held.
    fn reset_on_key(&mut self, input: &Input) {
        let is_pressed = input.is_pressed(KeybindId::Reset);
        if is_pressed && !self.was_reset_pressed {
            self.transform.position = Vector3::new(0.0, 0.25, -5.0);
            self.transform.set_euler(Vector3::ZERO);
        }
        self.was_reset_pressed = is_pressed;
    }

    /// The keys, and the wheel. C#: the first part of `HandleMovement`.
    fn move_with_keys(&mut self, input: &Input, settings: &ViewportSettings, change: &mut SettingsChange) {
        let is_perspective = self.view_mode == ViewMode::Perspective;
        let (is_fast, is_slow) = (input.shift(), input.ctrl());
        let factor = if is_fast {
            3.0
        } else if is_slow {
            0.33
        } else {
            1.0
        };

        let distance = if is_perspective {
            let speed = if is_fast {
                &mut self.speed_fast
            } else if is_slow {
                &mut self.speed_slow
            } else {
                &mut self.speed_normal
            };
            if input.wheel > 0.0 {
                *speed *= WHEEL_STEP;
            } else if input.wheel < 0.0 {
                *speed *= 1.0 / WHEEL_STEP;
            }
            input.dt * *speed * self.speed_factor
        } else {
            self.use_wheel(input, settings, change);
            // A part of the view's height in a second, as the view can be 1 m or 10 km high
            input.dt * self.orthographic_size * 0.75 * factor
        };

        let axis = |plus: KeybindId, minus: KeybindId| {
            f32::from(u8::from(input.is_down(plus))) - f32::from(u8::from(input.is_down(minus)))
        };
        let x = axis(KeybindId::MoveRight, KeybindId::MoveLeft);
        let y = axis(KeybindId::MoveUp, KeybindId::MoveDown);
        let mut z = axis(KeybindId::MoveForward, KeybindId::MoveBackward);

        // Going forward would show nothing new, so it zooms
        if !is_perspective && z != 0.0 {
            self.set_orthographic_size(self.orthographic_size * (-z * input.dt * 1.5 * factor).exp());
            z = 0.0;
        }
        self.transform.position += Vector3::new(x, y, z).rotate(self.transform.rotation) * distance;
    }

    /// C#: `HandleRightMouseClick` and `HandleNonRightMouseClick`
    fn turn(&mut self, button: MouseButton, input: &Input, settings: &ViewportSettings) {
        if button != MouseButton::Right {
            self.look_from = None;
        } else if self.look_from.is_some() {
            let speed = |motion: f32| motion * self.turn_speed * settings.Viewport_Camera_Sensitivity;
            let mut euler = self.transform.euler();
            euler.y += speed(input.motion.x);
            euler.x += speed(input.motion.y);
            self.transform.set_euler(euler);
        } else if self.rect.contains(input.pointer) {
            if self.is_orthographic_for_preset {
                self.set_view_mode(ViewMode::Perspective, settings);
            }
            self.look_from = Some(input.pointer);
        }
    }

    /// The middle button moves an orthographic or oblique view. C#: `HandleMousePanning`.
    fn pan(&mut self, button: MouseButton, input: &Input) {
        if self.view_mode == ViewMode::Perspective {
            return;
        }
        if button != MouseButton::Middle {
            self.pan_from = None;
        } else if let Some(from) = self.pan_from.replace(input.pointer) {
            let moved = input.pointer - from;
            let scale = self.orthographic_size / self.rect.height.max(1) as f32 * (self.pan_sensitivity / 25.0);
            let right = Vector3::UNIT_X.rotate(self.transform.rotation);
            let up = Vector3::UNIT_Y.rotate(self.transform.rotation);
            self.transform.position += (-right * moved.x + up * moved.y) * scale;
        } else if !self.rect.contains(input.pointer) {
            self.pan_from = None;
        }
    }

    /// Not further than straight up and down. C#: `UpdateCameraRotation`.
    fn limit_pitch(&mut self) {
        let mut euler = self.transform.euler();
        euler.x = euler.x.clamp(-FRAC_PI_2, FRAC_PI_2);
        self.transform.set_euler(euler);
    }
}
