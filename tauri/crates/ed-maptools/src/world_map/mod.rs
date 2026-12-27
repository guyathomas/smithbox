//! The world map of Elden Ring and Nightreign with the maps over it, and what Elden Ring keeps for each spot of it. Package
//! `maptools-world-map` (tauri/docs/packages/maptools-world-map.md).

mod images;
pub mod info;
pub mod layout;

use std::sync::Arc;

use ed_map::session::ToolFiles;
use sb_contract::{Project, Registry, Result};
use sb_edit::PendingFile;
use sb_maps::read::{map_alias, map_names};
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::list_files::store;
use info::InfoTile;
use layout::{tiles, TileKind, WorldMapSource};

pub fn register(r: &mut Registry) {
    r.service::<dyn ToolFiles>(Arc::new(Files));
    r.query("map/world-map/sources", |project, (): ()| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let sources = WorldMapSource::of_game(game).iter();
        Ok(sources.map(|source| SourceInfo { source: *source, title: source.title(), area: source.area() }).collect())
            as Result<Vec<_>>
    });
    r.query("map/world-map/tiles", |project, OfSource { source }: OfSource| {
        let model = project.parts.get::<ProjectModel>()?;
        let placed = tiles(&map_names(model), source).into_iter();
        let info = placed.map(|tile| TileInfo {
            alias: map_alias(model, &tile.name).to_owned(),
            is_of_source: source.has(&tile.name),
            name: tile.name,
            kind: tile.kind,
            x: tile.x,
            y: tile.y,
            size: tile.size,
        });
        Ok(info.collect::<Vec<_>>())
    });
    images::register(r);
    info::register(r);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "WorldMapSourceInfo")]
struct SourceInfo {
    source: WorldMapSource,
    /// The key of its name.
    title: &'static str,
    /// The first part of the names of its maps, where there is map information: `m60`.
    area: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "WorldMapOfSource")]
struct OfSource {
    source: WorldMapSource,
}

/// A map on the image, in pixels of its finest level.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "WorldMapTile")]
struct TileInfo {
    name: String,
    alias: String,
    kind: TileKind,
    x: f32,
    y: f32,
    size: f32,
    /// False for a map of another variant of Limveld.
    is_of_source: bool,
}

struct Files;

impl ToolFiles for Files {
    fn save(&self, project: &Project) -> Vec<PendingFile> {
        store::pending::<InfoTile>(project)
    }

    fn unload(&self, project: &mut Project) {
        store::close::<InfoTile>(project);
        images::unload(project);
    }
}
