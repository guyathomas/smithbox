//! View modes, preset views, and moving the camera to something.

use std::f32::consts::PI;

use sb_io::{Quaternion, Vector3};
use sb_settings::ViewportSettings;

use super::super::camera_view::is_finite;
use super::super::euler::axes;
use super::super::{BoundingBox, ObliquePreset, PresetView, ViewMode};
use super::{SettingsChange, ViewportCamera};

impl ViewportCamera {
    /// Changes the mode and keeps the size of what is at the focus. C#: `SetProjectionType`.
    pub fn set_view_mode(&mut self, mode: ViewMode, settings: &ViewportSettings) {
        self.is_orthographic_for_preset = false;
        let previous = std::mem::replace(&mut self.view_mode, mode);
        self.keep_focus_size(previous, settings);

        // An oblique view of a slanted camera is hard to read
        if mode == ViewMode::Oblique && previous != ViewMode::Oblique && settings.Viewport_Oblique_Snap_To_Axis {
            self.snap_to_nearest_axis();
        }
    }

    /// Looks along an axis, around the focus. C#: `SetPresetView`.
    pub fn set_preset_view(&mut self, view: PresetView, settings: &ViewportSettings) {
        let (forward, up) = view.axes();
        self.look_along(forward, up);
        if self.view_mode == ViewMode::Perspective && settings.Viewport_Preset_View_Switch_To_Orthographic {
            self.set_view_mode(ViewMode::Orthographic, settings);
            self.is_orthographic_for_preset = true;
        }
    }

    /// Turns to the axis that is closest to where the camera looks. C#: `SnapToNearestAxis`.
    pub fn snap_to_nearest_axis(&mut self) {
        let forward = nearest_axis(Vector3::UNIT_Z.rotate(self.transform.rotation), Vector3::ZERO);
        let up = nearest_axis(Vector3::UNIT_Y.rotate(self.transform.rotation), forward);
        self.look_along(forward, up);
    }

    /// C#: `ApplyObliquePreset`
    pub fn apply_oblique_preset(&mut self, preset: ObliquePreset, settings: &ViewportSettings) -> SettingsChange {
        self.oblique_angle = 45.0;
        self.oblique_scaling = if preset == ObliquePreset::Cabinet { 0.5 } else { 1.0 };
        if self.view_mode != ViewMode::Oblique {
            self.set_view_mode(ViewMode::Oblique, settings);
        }
        if preset == ObliquePreset::Plan {
            let (forward, up) = PresetView::Top.axes();
            self.look_along(forward, up);
        }
        SettingsChange {
            oblique_angle: Some(self.oblique_angle),
            oblique_scaling: Some(self.oblique_scaling),
            ..SettingsChange::default()
        }
    }

    /// Moves the camera until a box is in the middle, `distance` further away than the box is long. C# uses 5 by
    /// default, which suits things without a size. `offset` moves the camera after that. C#: `FrameBox`.
    pub fn frame_box(&mut self, bounds: BoundingBox, offset: Vector3, distance: f32, settings: &ViewportSettings) {
        let (center, distance) = (bounds.center(), bounds.max.distance(bounds.min) + distance);
        if is_finite(center + offset) && distance.is_finite() {
            self.frame_position(center, distance, settings);
            self.transform.position += offset;
        }
    }

    /// Moves the camera until the whole box is just visible. C#: `FitBox`.
    pub fn fit_box(&mut self, bounds: BoundingBox, settings: &ViewportSettings) {
        // A little larger, so that it doesn't touch the sides
        let radius = bounds.max.distance(bounds.min) * 0.5 * 1.05;
        if radius <= 0.0 || self.rect.width <= 0 || self.rect.height <= 0 {
            return;
        }
        let aspect_ratio = self.rect.aspect_ratio();
        let distance = if self.view_mode == ViewMode::Perspective {
            let half_y = settings.Viewport_Camera_FOV * PI / 360.0;
            let half_x = (f64::from(half_y).tan() * f64::from(aspect_ratio)).atan() as f32;
            radius / f64::from(half_x.min(half_y)).sin() as f32 + settings.Viewport_Perspective_Near_Clip
        } else {
            let size = radius * 2.0 / aspect_ratio.min(1.0);
            size / (2.0 * half_fov_tangent(settings).max(1e-4))
        };
        self.frame_position(bounds.center(), distance, settings);
    }

    /// Looks at a position from a distance, in the direction it looks now. An orthographic or oblique view gets the
    /// size that a perspective one shows from there. C#: `FramePosition`.
    ///
    /// A position or distance that isn't finite changes nothing. In C# the camera is lost then.
    pub fn frame_position(&mut self, position: Vector3, distance: f32, settings: &ViewportSettings) {
        if !is_finite(position) || !distance.is_finite() {
            return;
        }
        let forward = Vector3::UNIT_Z.transform(&self.transform.rotation_matrix());
        self.transform.position = position - forward * distance;
        self.focus_distance = distance;
        if self.view_mode != ViewMode::Perspective {
            self.set_orthographic_size(2.0 * distance * half_fov_tangent(settings));
        }
    }

    /// Goes to a position, and looks at another from there. C#: `ViewportCapture.LookAt`.
    pub fn look_at(&mut self, position: Vector3, target: Vector3, settings: &ViewportSettings) {
        let way = target - position;
        let distance = way.length();
        if distance.is_finite() && distance >= 1e-4 {
            let direction = way / distance;
            let pitch = -direction.y.clamp(-1.0, 1.0).asin();
            self.transform.set_euler(Vector3::new(pitch, direction.x.atan2(direction.z), 0.0));
            self.frame_position(target, distance, settings);
        }
    }

    /// Turns around what is in focus until it looks in a direction, in degrees. Without a distance it stays as far away as it is. C#:
    /// `ViewportCapture.Orbit`.
    pub fn orbit(&mut self, yaw: f32, pitch: f32, distance: Option<f32>, settings: &ViewportSettings) {
        let focus = if self.focus_distance > 0.01 { self.focus_distance } else { 10.0 };
        let center = self.transform.position + Vector3::UNIT_Z.transform(&self.transform.rotation_matrix()) * focus;
        self.transform.set_euler(Vector3::new(pitch.to_radians(), yaw.to_radians(), 0.0));
        let distance = distance.filter(|distance| *distance > 0.0).unwrap_or(focus);
        self.frame_position(center, distance, settings);
    }

    /// Going to orthographic takes the height that the perspective view shows at the focus. Going back moves the camera
    /// to where it shows the same height. C#: `KeepFocusSize`.
    fn keep_focus_size(&mut self, previous: ViewMode, settings: &ViewportSettings) {
        let was_perspective = previous == ViewMode::Perspective;
        if was_perspective == (self.view_mode == ViewMode::Perspective) {
            return;
        }
        let tangent = half_fov_tangent(settings).max(1e-4);
        if !was_perspective {
            let forward = Vector3::UNIT_Z.transform(&self.transform.rotation_matrix());
            let focus = self.transform.position + forward * self.focus_distance;
            let distance = self.orthographic_size / (2.0 * tangent);
            self.transform.position = focus - forward * distance;
            self.focus_distance = distance;
        } else if self.focus_distance > 0.0 {
            self.set_orthographic_size(2.0 * self.focus_distance * tangent);
        } else {
            self.focus_distance = self.orthographic_size / (2.0 * tangent);
        }
    }

    /// Turns around the focus. C#: `LookAlong`.
    fn look_along(&mut self, forward: Vector3, up: Vector3) {
        let old_forward = Vector3::UNIT_Z.rotate(self.transform.rotation);
        let focus = self.transform.position + old_forward * self.focus_distance;

        let forward = forward.normalize();
        let right = up.cross(forward).normalize();
        let basis = axes(right, forward.cross(right), forward);
        self.transform.rotation = Quaternion::from_rotation_matrix(&basis).normalize();
        self.transform.position = focus - forward * self.focus_distance;
    }
}

/// How high the perspective view is at distance 1, halved. C#: `HalfFovTangent`.
fn half_fov_tangent(settings: &ViewportSettings) -> f32 {
    (settings.Viewport_Camera_FOV * PI / 360.0).tan()
}

/// The axis of the world, with its sign, that is closest to a direction. `excluded` is an axis that it can't be.
/// C#: `NearestAxis`.
fn nearest_axis(direction: Vector3, excluded: Vector3) -> Vector3 {
    let mut best = Vector3::UNIT_Y;
    let mut best_dot = f32::MIN;
    for axis in [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z] {
        if axis.dot(excluded).abs() > 0.5 {
            continue;
        }
        let dot = direction.dot(axis);
        if dot.abs() > best_dot {
            best_dot = dot.abs();
            best = if dot >= 0.0 { axis } else { -axis };
        }
    }
    best
}
