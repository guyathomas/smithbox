mod controls;
mod framing;

use std::f32::consts::PI;

use sb_io::{Matrix4x4, Vector2, Vector3};
use sb_settings::ViewportSettings;

use super::projection::{oblique, orthographic, perspective};
use super::{CameraView, Transform, ViewMode, ViewportRect};

pub use controls::CameraUpdate;

/// Settings that the camera changed, for the host to save. C# writes them to `CFG.Current` itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SettingsChange {
    /// `Viewport_Slice_Half_Depth`
    pub slice_half_depth: Option<f32>,
    /// `Viewport_DefaultObliqueAngle`
    pub oblique_angle: Option<f32>,
    /// `Viewport_DefaultObliqueScaling`
    pub oblique_scaling: Option<f32>,
}

impl SettingsChange {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn apply(&self, settings: &mut ViewportSettings) {
        if let Some(value) = self.slice_half_depth {
            settings.Viewport_Slice_Half_Depth = value;
        }
        if let Some(value) = self.oblique_angle {
            settings.Viewport_DefaultObliqueAngle = value;
        }
        if let Some(value) = self.oblique_scaling {
            settings.Viewport_DefaultObliqueScaling = value;
        }
    }
}

/// The camera of a viewport and how the mouse and the keys move it. C#: `ViewportCamera`, and the framing of
/// `VulkanViewport`.
///
/// The settings for the speeds, sizes, slice and oblique view are read once, when it is made. The rest is read at use.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewportCamera {
    /// C#: `CameraTransform`
    pub transform: Transform,
    /// A short move on top of that, in the camera's own space, such as an explosion's. It only changes what is drawn.
    pub shake: Matrix4x4,
    /// Set it with [`set_view_mode`](Self::set_view_mode), unless it is copied from another camera with all the rest.
    pub view_mode: ViewMode,
    /// Where the viewport is. C#: `UpdateBounds`, and the size of the viewport.
    pub rect: ViewportRect,
    /// Instead of `Viewport_Camera_FOV`, for a camera that something else moves. In degrees. C#: `FovOverrideDegrees`.
    pub fov_override: Option<f32>,

    /// Metres in a second in a perspective view, with Shift held. C#: `CameraMoveSpeed_Fast`.
    pub speed_fast: f32,
    pub speed_normal: f32,
    /// With Ctrl held.
    pub speed_slow: f32,
    /// For what is much smaller than a map, such as a face. C#: `MoveSpeedFactor`.
    pub speed_factor: f32,
    /// How fast the mouse turns the camera. C#: `CameraTurnSpeedMouse`.
    pub turn_speed: f32,

    /// The height of the view in metres, for orthographic and oblique views. C#: `OrthographicSize`.
    pub orthographic_size: f32,
    /// How far away the thing is that the user looks at. It keeps its size when the mode changes, and an oblique view
    /// isn't slanted there.
    pub focus_distance: f32,
    /// 25 moves the scene as far as the pointer.
    pub pan_sensitivity: f32,
    /// In degrees.
    pub oblique_angle: f32,
    pub oblique_scaling: f32,
    /// Draw only a slice of the depth around the focus, in an orthographic or oblique view. C#: `SliceEnabled`.
    pub slice: bool,
    slice_half_depth: f32,

    /// A preset view made it orthographic, so turning it goes back to perspective. C#: `EnteredOrthographicForView`.
    is_orthographic_for_preset: bool,
    /// Where the mouse button went down that turns the camera. C#: `RightMousePressed` and `MousePressPos`.
    look_from: Option<Vector2>,
    /// Where the pointer was in the frame before, while it moves the view. C#: `MiddleMousePressed` and
    /// `PanMousePressPos`.
    pan_from: Option<Vector2>,
    /// C#: `PreviousResetActionPress`
    was_reset_pressed: bool,
}

impl ViewportCamera {
    /// C#: `OrthographicMinSize` and `OrthographicMaxSize`
    pub const MIN_ORTHOGRAPHIC_SIZE: f32 = 0.1;
    pub const MAX_ORTHOGRAPHIC_SIZE: f32 = 20000.0;
    /// C#: `SliceMinHalfDepth` and `SliceMaxHalfDepth`
    pub const MIN_SLICE_HALF_DEPTH: f32 = 0.05;
    pub const MAX_SLICE_HALF_DEPTH: f32 = 5000.0;

    /// A camera at the origin that looks along Z.
    pub fn new(rect: ViewportRect, settings: &ViewportSettings) -> Self {
        let size = settings.Viewport_DefaultOrthographicSize;
        Self {
            transform: Transform::default(),
            shake: Matrix4x4::IDENTITY,
            view_mode: ViewMode::Perspective,
            rect,
            fov_override: None,
            speed_fast: settings.Viewport_Camera_MoveSpeed_Fast,
            speed_normal: settings.Viewport_Camera_MoveSpeed_Normal,
            speed_slow: settings.Viewport_Camera_MoveSpeed_Slow,
            speed_factor: 1.0,
            turn_speed: 1.5 * 0.25,
            orthographic_size: size,
            focus_distance: size / (2.0 * (30.0 * PI / 180.0).tan()),
            pan_sensitivity: settings.Viewport_MousePan_Sensitivity,
            oblique_angle: settings.Viewport_DefaultObliqueAngle,
            oblique_scaling: settings.Viewport_DefaultObliqueScaling,
            slice: false,
            slice_half_depth: settings.Viewport_Slice_Half_Depth,
            is_orthographic_for_preset: false,
            look_from: None,
            pan_from: None,
            was_reset_pressed: false,
        }
    }

    /// Whether the camera is being turned with the mouse. C#: `RightMousePressed`.
    pub fn is_turning(&self) -> bool {
        self.look_from.is_some()
    }

    /// Release the manual controls when a clip or another editor takes over camera movement.
    pub fn release_input(&mut self) {
        self.look_from = None;
        self.pan_from = None;
        self.was_reset_pressed = false;
    }

    /// Half the thickness of the slice.
    pub fn slice_half_depth(&self) -> f32 {
        self.slice_half_depth
    }

    pub fn set_slice_half_depth(&mut self, half_depth: f32) -> SettingsChange {
        self.slice_half_depth = half_depth.clamp(Self::MIN_SLICE_HALF_DEPTH, Self::MAX_SLICE_HALF_DEPTH);
        SettingsChange { slice_half_depth: Some(self.slice_half_depth), ..SettingsChange::default() }
    }

    /// Whether only a slice is drawn: it is on, and the view isn't in perspective. C#: `IsSlicing`.
    pub fn is_slicing(&self) -> bool {
        self.slice && self.view_mode != ViewMode::Perspective
    }

    /// The matrices of the camera as it is now. C# makes them only when it draws and for some changes, so its picking
    /// can be one frame behind.
    pub fn view(&self, settings: &ViewportSettings) -> CameraView {
        let (view, projection) = (self.transform.view_matrix(), self.projection(settings));
        let shake = if self.shake == Matrix4x4::IDENTITY { None } else { self.shake.invert() };
        CameraView {
            mode: self.view_mode,
            rect: self.rect,
            position: self.transform.position,
            forward: Vector3::UNIT_Z.transform(&self.transform.rotation_matrix()),
            view,
            drawn_view: shake.map_or(view, |inverse| view * inverse),
            projection,
            view_projection: view * projection,
            is_slicing: self.is_slicing(),
        }
    }

    fn projection(&self, settings: &ViewportSettings) -> Matrix4x4 {
        let aspect_ratio = self.rect.aspect_ratio();
        if self.view_mode == ViewMode::Perspective {
            return perspective(
                self.fov_override.unwrap_or(settings.Viewport_Camera_FOV) * PI / 180.0,
                aspect_ratio,
                settings.Viewport_Perspective_Near_Clip,
                settings.Viewport_Perspective_Far_Clip,
            );
        }
        let (near, far) = if self.is_slicing() {
            (self.focus_distance - self.slice_half_depth, self.focus_distance + self.slice_half_depth)
        } else {
            (settings.Viewport_Orthographic_Near_Clip, settings.Viewport_Orthographic_Far_Clip)
        };
        let size = self.orthographic_size;
        let straight = orthographic(size * aspect_ratio, size, near, far);
        if self.view_mode == ViewMode::Orthographic {
            return straight;
        }
        oblique(&straight, self.oblique_angle * PI / 180.0, self.oblique_scaling, self.focus_distance)
    }

    fn set_orthographic_size(&mut self, size: f32) {
        self.orthographic_size = size.clamp(Self::MIN_ORTHOGRAPHIC_SIZE, Self::MAX_ORTHOGRAPHIC_SIZE);
    }
}
