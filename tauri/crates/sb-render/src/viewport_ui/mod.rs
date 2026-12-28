//! The commands of what is around a viewport on the page: its menus, the text over the picture, and the tools for the camera,
//! the grids and the loaded resources. The page is `ui/src/lib/viewport/panels`. See `docs/formats/renderer-viewport-ui.md`.
//!
//! What is a setting is changed with `settings/set`. These are for the rest, all by the id of an open viewport.

mod camera;
mod grids;
mod look;
mod monitor;

use sb_contract::{App, AppError, Registry, Result};
use serde::Serialize;
use ts_rs::TS;

pub use camera::{CameraChange, CameraState, CameraValue};
pub use grids::{GridChange, GridState, GridsState};
pub use look::ViewportLook;
pub use monitor::{MonitorTab, ResourceRow};

use crate::presenter::ViewportId;
use crate::resources::Progress;
use crate::scene_pipeline::LightingProfile;
use crate::viewport_host::{DrawnFrame, ViewportHandle, ViewportHandles};

pub fn register(r: &mut Registry) {
    crate::capture::register(r);
    crate::preview::register(r);
    r.edit("viewport/release", crate::editor::release);
    r.app_query("viewport/info", info);
    r.app_query("viewport/frame-times", frame_times);
    r.app_query("viewport/loads", loads);
    camera::register(r);
    grids::register(r);
    look::register(r);
    monitor::register(r);
}

fn find(app: &App, id: ViewportId) -> Result<ViewportHandle> {
    let handle = app.shared.get::<ViewportHandles>().get(id);
    handle.ok_or_else(|| AppError::not_found("The viewport is closed"))
}

/// What decides which menus and tools a viewport has. It stays the same while it is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewportInfo {
    /// The id of its editor, such as `map`
    pub editor: &'static str,
    pub has_grids: bool,
    /// Game mode has irradiance volumes
    pub light_volumes: bool,
    /// Game mode has the lighting of a map
    pub map_lighting: bool,
    /// Game mode shows the lights of the map alone, so what is above and shadows are off
    pub map_lights_only: bool,
}

fn info(app: &App, viewport: ViewportId) -> Result<ViewportInfo> {
    let options = find(app, viewport)?.options();
    Ok(ViewportInfo {
        editor: options.editor,
        has_grids: options.grids.is_some(),
        light_volumes: options.lights.volumes,
        map_lighting: options.lights.map,
        map_lights_only: options.editor == "map" && LightingProfile::of(options.game).map_lights_only,
    })
}

/// What the last picture took, in milliseconds of the processor, and how much is on the graphics card
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FrameNumbers {
    /// To find out what is in view
    pub cull: f32,
    /// To make draws of it
    pub build: f32,
    /// All of it
    pub total: f32,
    pub visible: u32,
    /// In whole megabytes, for all viewports together
    pub vertices: u32,
    pub indices: u32,
}

fn frame_times(app: &App, viewport: ViewportId) -> Result<FrameNumbers> {
    let DrawnFrame { times, geometry: (vertices, indices), .. } = find(app, viewport)?.drawn();
    let megabytes = |bytes: u64| u32::try_from(bytes >> 20).unwrap_or(u32::MAX);
    Ok(FrameNumbers {
        cull: times.cull.as_secs_f32() * 1000.0,
        build: times.build.as_secs_f32() * 1000.0,
        total: times.total.as_secs_f32() * 1000.0,
        visible: u32::try_from(times.visible).unwrap_or(u32::MAX),
        vertices: megabytes(vertices),
        indices: megabytes(indices),
    })
}

/// Empty while nothing is loaded that takes a while
fn loads(app: &App, viewport: ViewportId) -> Result<Progress> {
    Ok(find(app, viewport)?.resources().map(|resources| resources.progress()).unwrap_or_default())
}
