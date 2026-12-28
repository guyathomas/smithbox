//! Sekiro map EDGE points are in the coordinates of the matching high collision.
//! This is a visual reference only. Object authoring still snaps to the FLVER.
use super::Scene;
use sb_contract::{AppError, Result, TaskContext};
use sb_project::locators::models;
use sb_render::collision::CollisionResource;
use sb_render::mesh_proxies::MeshSource;
use sb_render::resources::{Container, Kind, Kinds, LoadOptions};
use sb_settings::settings::HavokCollisionType;
use std::time::Duration;

pub(in crate::scene) fn map_collision(
    cx: &TaskContext,
    scene: &Scene,
    map: &str,
    piece: &str,
) -> Result<Option<MeshSource>> {
    let pool = scene.assets.resources.default_pool();
    let project = pool.project();
    let Some(asset) = models::map_collision(project, map, piece, HavokCollisionType::High) else {
        return Ok(None);
    };
    let Some(path) = asset.container(project).filter(|path| project.files.fs().exists(path)) else {
        return Ok(None);
    };
    let handle = pool.find::<CollisionResource>(&asset.name());
    let options = LoadOptions { kinds: Kinds::of(Kind::Collision), ..Default::default() };
    let load = pool.load_assets([&asset], &options, true);
    while !load.wait(Duration::from_millis(100)) {
        cx.check()?;
        if !scene.stage.viewport.is_open() {
            return Err(AppError::not_found("The model viewport is closed"));
        }
    }
    cx.check()?;
    // The pool is keyed by file name. Never substitute a same-name mesh
    // from another binder if the requested HKX was absent or unsupported.
    let expected = Container::Project(path);
    if !handle.with_source().is_some_and(|(source, mesh)| source.container == expected && !mesh.parts.is_empty()) {
        tracing::warn!(%map, %piece, "No drawable high collision for this map EDGE file");
        return Ok(None);
    }
    Ok(Some(MeshSource::resource(&handle)))
}
