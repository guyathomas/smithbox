//! Page through load history without taking ownership of GPU resources.
use sb_contract::{Project, Result};
use sb_render::editor;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperPage")]
pub(super) struct Page {
    meshes: usize,
    textures: usize,
    limit: usize,
}

#[derive(Serialize, TS)]
#[ts(rename = "DeveloperConsumption")]
struct Consumption {
    bytes: f64,
    count: usize,
    names: Vec<String>,
}

impl From<editor::Consumption> for Consumption {
    fn from(data: editor::Consumption) -> Self {
        Self { bytes: data.bytes as f64, count: data.count, names: data.names }
    }
}

#[derive(Serialize, TS)]
#[ts(rename = "DeveloperResources")]
pub(super) struct Resources {
    meshes: Consumption,
    textures: Consumption,
    active: bool,
    loading: bool,
    current: Option<String>,
    session: Option<String>,
    reserved: f64,
    peak: f64,
}

pub(super) fn page(p: &Project, args: Page) -> Result<Resources> {
    super::enabled(&p.shared)?;
    let history = editor::usage(p, args.meshes, args.textures, args.limit.min(256));
    let assets = editor::live_assets(p);
    let memory = assets.as_ref().map(|a| a.resources.loading_memory());
    let progress = assets.as_ref().map(|a| a.resources.progress()).unwrap_or_default();
    Ok(Resources {
        meshes: history.meshes.into(),
        textures: history.textures.into(),
        active: assets.is_some(),
        loading: assets.is_some_and(|a| a.resources.is_loading()),
        current: progress.current_file,
        session: progress.session,
        reserved: memory.as_ref().map_or(0., |m| m.now as f64),
        peak: memory.map_or(0., |m| m.peak as f64),
    })
}

pub(super) fn clear(p: &mut Project, (): ()) -> Result<()> {
    super::enabled(&p.shared)?;
    editor::clear_usage(p);
    Ok(())
}
