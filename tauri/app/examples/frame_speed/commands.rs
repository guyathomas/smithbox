//! What the page of the program asks for: `ui/src/lib/viewport/canvas/measure` is the other end.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::{env, fs};

use parking_lot::Mutex;
use sb_contract::{App, AppError, Registry, Result};
use sb_render::gpu_core::{self, Gpu, GpuOptions, Pipelines, Shaders};
use sb_render::presenter::protocol::PixelFormat;
use sb_render::presenter::{self, MovingQuality, ViewportId, Viewports};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::scene::{self, Stones};
use crate::{mixed, tables};

pub fn register(r: &mut Registry) {
    r.app_query("frame-speed/open", open);
    r.app_query("frame-speed/quality", quality);
    r.app_query("frame-speed/tables", |app, (): ()| Ok(tables::measure(&card(app)?)));
    r.app_query("frame-speed/mixed", |app, (): ()| Ok(mixed::wrong_pixels(&card(app)?)));
    r.app_query("frame-speed/save", |_, text: String| save("Smithbox-Frame-Speed.txt", &text));
    r.app_query("frame-speed/tell", |app, result: String| {
        app.shared.get::<Program>().tell(result);
        Ok(())
    });
    r.app_query("frame-speed/strict", |app, (): ()| Ok(app.shared.get::<Program>().strict.lock().clone()));
}

#[derive(Default)]
pub struct Program {
    /// How many there are in the scene
    pub objects: Mutex<Option<u32>>,
    card: Mutex<Option<Arc<Gpu>>>,
    /// What the second window found out
    strict: Mutex<Option<String>>,
    /// How often its browser asked for a permission
    pub asked: AtomicU32,
}

impl Program {
    pub fn tell(&self, result: String) {
        // Without the question the browser may not have checked anything, and then the result says nothing
        let asked = if self.asked.load(Relaxed) > 0 { "asked for the permission" } else { "asked for NO permission" };
        *self.strict.lock() = Some(format!("{result}, the browser {asked}"));
    }
}

fn card(app: &App) -> Result<Arc<Gpu>> {
    let program = app.shared.get::<Program>();
    let mut card = program.card.lock();
    if card.is_none() {
        // As in the finished program: the checks of wgpu cost time
        let options = GpuOptions { validation: false, ..Default::default() };
        *card = Some(Gpu::open(options).map_err(|error| AppError::internal(error.to_string()))?);
    }
    Ok(card.clone().unwrap())
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    viewport: ViewportId,
    /// Name, driver and what it is reached through
    card: String,
    /// What it can do that not every card can
    features: Vec<String>,
    objects: u32,
    triangles: u32,
    /// Of this program
    version: String,
    // A software or virtual device cannot establish a physical PC's performance.
    adapter_type: String,
    debug_build: bool,
}

fn open(app: &App, (): ()) -> Result<Opened> {
    let gpu = card(app)?;
    let program = app.shared.get::<Program>();
    let objects = program.objects.lock().unwrap_or(4000);
    let shaders = Shaders::new(&gpu, &[gpu_core::SHADERS, presenter::SHADERS, scene::SHADERS]);
    let pipelines = Pipelines::new(&gpu, shaders);
    let stones = Stones::new(&gpu, &pipelines, objects).map_err(AppError::internal)?;
    let viewport = app.shared.get::<Viewports>().open(&gpu, &pipelines, || Box::new(stones));
    let viewport = viewport.map_err(|error| AppError::internal(error.to_string()))?;
    let info = &gpu.info;
    Ok(Opened {
        viewport: viewport.id,
        card: format!("{} ({}, driver {} {})", info.name, info.backend, info.driver, info.driver_info),
        features: gpu.device.features().iter_names().map(|(name, _)| name.to_owned()).collect(),
        objects,
        triangles: scene::triangles(objects),
        version: option_env!("GITHUB_SHA").unwrap_or("local").to_owned(),
        adapter_type: format!("{:?}", info.device_type),
        debug_build: cfg!(debug_assertions),
    })
}

#[derive(Deserialize, TS)]
pub struct Quality {
    viewport: ViewportId,
    planes: bool,
    scale: f32,
}

fn quality(app: &App, args: Quality) -> Result<()> {
    let viewport = app.shared.get::<Viewports>().get(args.viewport);
    let viewport = viewport.ok_or_else(|| AppError::not_found("The viewport is closed"))?;
    let format = if args.planes { PixelFormat::Planes } else { PixelFormat::Rgba };
    viewport.set_moving_quality(MovingQuality { format, scale: args.scale });
    Ok(())
}

/// Beside the program, or where there is room for it. Returns the place.
pub fn save(name: &str, text: &str) -> Result<String> {
    let beside = env::current_exe().ok().and_then(|program| Some(program.parent()?.to_owned()));
    let places: Vec<PathBuf> = beside.into_iter().chain([env::temp_dir()]).map(|folder| folder.join(name)).collect();
    let saved = places.iter().find(|path| fs::write(path, text).is_ok());
    saved.map(|path| path.display().to_string()).ok_or_else(|| AppError::internal("The results can't be saved"))
}
