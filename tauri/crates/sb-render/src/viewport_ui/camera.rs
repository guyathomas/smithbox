use sb_contract::{App, Registry, Result};
use sb_settings::{Settings, ViewportSettings};
use sb_viewport::{ObliquePreset, PresetView, ViewMode, ViewportCamera};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::find;
use crate::presenter::ViewportId;
use crate::viewport_host::edit_settings;

pub fn register(r: &mut Registry) {
    r.app_query("viewport/camera", |app, viewport| Ok(CameraState::of(&find(app, viewport)?.camera())));
    r.app_edit("viewport/set-camera", set);
}

/// What can be set of the camera of one viewport. The rest of the camera's settings are the same for all. A
/// `viewport-changed` event of `Camera` says that something here is different.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CameraState {
    pub mode: ViewMode,
    pub speed_slow: f32,
    pub speed_normal: f32,
    pub speed_fast: f32,
    /// The speeds are multiplied by it, because of the size of what is shown
    pub speed_factor: f32,
    pub pan_sensitivity: f32,
    /// The height of the view in metres
    pub orthographic_size: f32,
    /// In degrees
    pub oblique_angle: f32,
    pub oblique_scaling: f32,
    /// Whether the slice is switched on. It is only there in the orthographic and oblique modes.
    pub slice: bool,
    pub slice_thickness: f32,
    /// From the camera to the middle of the slice
    pub slice_distance: f32,
}

impl CameraState {
    pub fn of(camera: &ViewportCamera) -> Self {
        Self {
            mode: camera.view_mode,
            speed_slow: camera.speed_slow,
            speed_normal: camera.speed_normal,
            speed_fast: camera.speed_fast,
            speed_factor: camera.speed_factor,
            pan_sensitivity: camera.pan_sensitivity,
            orthographic_size: camera.orthographic_size,
            oblique_angle: camera.oblique_angle,
            oblique_scaling: camera.oblique_scaling,
            slice: camera.slice,
            slice_thickness: camera.slice_half_depth() * 2.0,
            slice_distance: camera.focus_distance,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CameraValue {
    SpeedSlow,
    SpeedNormal,
    SpeedFast,
    PanSensitivity,
    OrthographicSize,
    ObliqueAngle,
    ObliqueScaling,
    SliceThickness,
    SliceDistance,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CameraChange {
    Mode {
        mode: ViewMode,
    },
    /// Along an axis of the world
    View {
        view: PresetView,
    },
    /// To the axis of the world that is closest to where it looks
    SnapToAxis,
    Oblique {
        preset: ObliquePreset,
    },
    Slice {
        on: bool,
    },
    /// The nearest that is allowed is set. All but the distance are also what the next viewport begins with.
    Value {
        value: CameraValue,
        to: f32,
    },
    /// The settings of all cameras, and what this one has of its own
    Reset,
}

#[derive(Debug, Deserialize, TS)]
pub struct SetCamera {
    pub viewport: ViewportId,
    pub change: CameraChange,
}

/// The camera follows before the next picture
fn set(app: &mut App, SetCamera { viewport, change }: SetCamera) -> Result<()> {
    let handle = find(app, viewport)?;
    let change = change.within_limits();
    let changed = edit_settings(&app.shared, |settings| change.write(&mut settings.viewport));
    if let Some(event) = changed {
        app.emit(event);
    }
    handle.move_camera(move |order| {
        let (camera, settings) = (&mut *order.camera, order.settings);
        match change {
            CameraChange::Mode { mode } => camera.set_view_mode(mode, settings),
            CameraChange::View { view } => camera.set_preset_view(view, settings),
            CameraChange::SnapToAxis => camera.snap_to_nearest_axis(),
            CameraChange::Oblique { preset } => order.change = camera.apply_oblique_preset(preset, settings),
            CameraChange::Slice { on } => camera.slice = on,
            CameraChange::Value { value, to } => value.set(camera, to),
            CameraChange::Reset => reset(camera, settings),
        }
    });
    Ok(())
}

impl CameraValue {
    /// Those of the sliders in the C#
    fn limits(self) -> (f32, f32) {
        match self {
            Self::SpeedSlow | Self::SpeedNormal | Self::SpeedFast => (0.1, 9999.0),
            Self::PanSensitivity => (1.0, 100.0),
            Self::OrthographicSize => (ViewportCamera::MIN_ORTHOGRAPHIC_SIZE, ViewportCamera::MAX_ORTHOGRAPHIC_SIZE),
            Self::ObliqueAngle => (0.0, 90.0),
            Self::ObliqueScaling => (0.0, 1.0),
            Self::SliceThickness => {
                (ViewportCamera::MIN_SLICE_HALF_DEPTH * 2.0, ViewportCamera::MAX_SLICE_HALF_DEPTH * 2.0)
            }
            Self::SliceDistance => (-100_000.0, 100_000.0),
        }
    }

    fn set(self, camera: &mut ViewportCamera, to: f32) {
        match self {
            Self::SpeedSlow => camera.speed_slow = to,
            Self::SpeedNormal => camera.speed_normal = to,
            Self::SpeedFast => camera.speed_fast = to,
            Self::PanSensitivity => camera.pan_sensitivity = to,
            Self::OrthographicSize => camera.orthographic_size = to,
            Self::ObliqueAngle => camera.oblique_angle = to,
            Self::ObliqueScaling => camera.oblique_scaling = to,
            Self::SliceThickness => _ = camera.set_slice_half_depth(to * 0.5),
            Self::SliceDistance => camera.focus_distance = to,
        }
    }
}

impl CameraChange {
    fn within_limits(self) -> Self {
        match self {
            Self::Value { value, to } => {
                let (least, most) = value.limits();
                Self::Value { value, to: to.clamp(least, most) }
            }
            other => other,
        }
    }

    /// Into what the camera of the next viewport is made from
    fn write(self, settings: &mut ViewportSettings) {
        match self {
            Self::Value { value, to } => match value {
                CameraValue::SpeedSlow => settings.Viewport_Camera_MoveSpeed_Slow = to,
                CameraValue::SpeedNormal => settings.Viewport_Camera_MoveSpeed_Normal = to,
                CameraValue::SpeedFast => settings.Viewport_Camera_MoveSpeed_Fast = to,
                CameraValue::PanSensitivity => settings.Viewport_MousePan_Sensitivity = to,
                CameraValue::OrthographicSize => settings.Viewport_DefaultOrthographicSize = to,
                CameraValue::ObliqueAngle => settings.Viewport_DefaultObliqueAngle = to,
                CameraValue::ObliqueScaling => settings.Viewport_DefaultObliqueScaling = to,
                CameraValue::SliceThickness => settings.Viewport_Slice_Half_Depth = to * 0.5,
                CameraValue::SliceDistance => {}
            },
            Self::Reset => write_defaults(settings),
            _ => {}
        }
    }
}

/// C#: `ResetCameraSettings`
fn write_defaults(settings: &mut ViewportSettings) {
    let defaults = Settings::default().viewport;
    macro_rules! reset {
        ($($name:ident)*) => { $(settings.$name = defaults.$name;)* };
    }
    reset! {
        Viewport_Camera_FOV
        Viewport_Camera_Sensitivity
        Viewport_Perspective_Near_Clip
        Viewport_Perspective_Far_Clip
        Viewport_Camera_Clip_Enabled
        Viewport_Camera_Clip_Radius
        Viewport_Camera_MoveSpeed_Slow
        Viewport_Camera_MoveSpeed_Normal
        Viewport_Camera_MoveSpeed_Fast
        Viewport_Orthographic_Near_Clip
        Viewport_Orthographic_Far_Clip
        Viewport_MousePan_Sensitivity
        Viewport_Orthographic_Zoom_To_Cursor
        Viewport_Preset_View_Switch_To_Orthographic
        Viewport_Oblique_Snap_To_Axis
        Viewport_Slice_Half_Depth
        Viewport_DisplayScaleBar
        Viewport_DefaultOrthographicSize
        Viewport_DefaultObliqueAngle
        Viewport_DefaultObliqueScaling
    }
}

fn reset(camera: &mut ViewportCamera, settings: &ViewportSettings) {
    camera.speed_slow = settings.Viewport_Camera_MoveSpeed_Slow;
    camera.speed_normal = settings.Viewport_Camera_MoveSpeed_Normal;
    camera.speed_fast = settings.Viewport_Camera_MoveSpeed_Fast;
    camera.pan_sensitivity = settings.Viewport_MousePan_Sensitivity;
    camera.orthographic_size = settings.Viewport_DefaultOrthographicSize;
    camera.oblique_angle = settings.Viewport_DefaultObliqueAngle;
    camera.oblique_scaling = settings.Viewport_DefaultObliqueScaling;
    camera.set_slice_half_depth(settings.Viewport_Slice_Half_Depth);
}
