//! One-off pictures of live views, without taking over the page's connection.
//!
//! Captures live on the drawing thread. They can therefore see a scene whose tab isn't currently
//! visible, wait for resource uploads, and use their own projection, dimensions and display options.
mod material;
mod queue;
pub mod reference;
pub use material::MaterialOracleImages;
pub(crate) use queue::Job;
pub use queue::{PendingCapture, Readiness};

use sb_contract::{AppError, Bytes, Registry, Result, TaskContext};
use sb_viewport::ViewportCamera;
use serde::Deserialize;
use ts_rs::TS;

use crate::gpu_core::{read_texture, Gpu};
use crate::presenter::{ViewportId, Viewports, TARGET_FORMAT};
use crate::scene_pipeline::SceneTarget;

/// A camera override is a private copy. It is never written to the view.
#[derive(Debug, Clone)]
pub struct CaptureRequest {
    pub size: [u32; 2],
    pub camera: Option<ViewportCamera>,
    pub hide_helpers: bool,
    pub stable: bool,
    /// Include the four floating point targets used by the material comparisons.
    pub material: bool,
}

impl Default for CaptureRequest {
    fn default() -> Self {
        Self { size: [768, 512], camera: None, hide_helpers: true, stable: true, material: false }
    }
}

impl CaptureRequest {
    pub(crate) fn validate(&self) -> Result<()> {
        // The full set of targets includes five colour planes, three depth planes, history and a readback.
        // Reject abusive sizes before allocating even the output texture.
        if self.size.iter().any(|&side| side == 0 || side > 8192) || self.size[0] * self.size[1] > 4096 * 4096 {
            Err(AppError::invalid("Capture dimensions outside the supported range"))
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotPixels {
    pub width: u32,
    pub height: u32,
    /// Four channels in display order, top row first. There is no row padding.
    pub rgba: Vec<u8>,
}

impl SnapshotPixels {
    pub fn png(&self) -> Result<Vec<u8>> {
        fn failure(error: png::EncodingError) -> AppError {
            AppError::internal(error.to_string())
        }
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(failure)?;
        writer.write_image_data(&self.rgba).map_err(failure)?;
        writer.finish().map_err(failure)?;
        Ok(bytes)
    }
}

#[derive(Debug)]
pub struct Captured {
    pub pixels: SnapshotPixels,
    pub material: Option<MaterialOracleImages>,
    /// False if resources were still arriving after the settle timeout.
    pub settled: bool,
}

/// Allocate once per snapshot, so a capture does not replace the presenter targets.
pub(crate) fn output(gpu: &Gpu, [width, height]: [u32; 2]) -> Result<wgpu::TextureView> {
    if width.max(height) > gpu.device.limits().max_texture_dimension_2d {
        return Err(AppError::invalid("Capture dimensions exceed the graphics card's limit"));
    }
    let texture = gpu
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("snapshot"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .ok_or_else(|| AppError::internal("Not enough graphics memory for the snapshot"))?;
    Ok(texture.create_view(&Default::default()))
}

pub(crate) fn read(gpu: &Gpu, output: &wgpu::TextureView, target: Option<&SceneTarget>) -> Result<Captured> {
    let image = read_texture(gpu, output.texture()).map_err(|error| AppError::internal(error.to_string()))?;
    let pixels = SnapshotPixels { width: image.width, height: image.height, rgba: image.bytes };
    let material = target.map(|scene| MaterialOracleImages::read(gpu, scene)).transpose()?;
    Ok(Captured { pixels, material, settled: true })
}

/// Request from a task. Never wait for a capture while holding project locks.
pub fn capture(cx: &TaskContext, id: ViewportId, request: CaptureRequest) -> Result<Captured> {
    cx.read(|project| crate::editor::check_open(project, id))?;
    let pending = cx
        .shared()
        .get::<Viewports>()
        .get(id)
        .ok_or_else(|| AppError::not_found("The viewport is closed"))?
        .capture(request)?;
    pending.wait_with(|| cx.check())
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct ViewportPicture {
    viewport: ViewportId,
    size: [u32; 2],
    hide_helpers: bool,
    stable: bool,
}

pub fn register(r: &mut Registry) {
    r.task("viewport/capture", |cx, args: ViewportPicture| {
        let request = CaptureRequest {
            size: args.size,
            hide_helpers: args.hide_helpers,
            stable: args.stable,
            ..Default::default()
        };
        let image = capture(&cx, args.viewport, request)?;
        image.pixels.png().map(Bytes)
    });
}
