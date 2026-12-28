//! PrefabTool. A preset is a project file. Inserting its objects is a map edit.
mod codec;
mod objects;
mod storage;

use ed_map::session::{EntityKind, MapSession, MapViews};
use sb_contract::{AppError, DocId, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("map/prefab/supported", |p, _: ()| Ok(codec::supports(game(p)?)));
    r.query("map/prefab/view", view);
    r.task("map/prefab/list", storage::list);
    r.task("map/prefab/inspect", storage::inspect);
    r.task("map/prefab/remove", storage::remove);
    r.task("map/prefab/export", objects::export);
    r.task("map/prefab/import", objects::import);
}

fn game(p: &Project) -> Result<ProjectType> {
    Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type)
}

fn stale() -> AppError {
    AppError::conflict("The map, selection or prefab changed. Refresh before continuing.")
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
struct MapTarget {
    map: DocId,
    name: String,
    version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
struct Pick {
    view: u32,
    instance: u32,
    objects: Vec<u32>,
    sources: Vec<MapTarget>,
}

#[derive(Serialize, TS)]
struct View {
    game: ProjectType,
    active: Option<DocId>,
    maps: Vec<MapTarget>,
    selection: Pick,
}

fn view(p: &Project, id: u32) -> Result<View> {
    let session = p.parts.get::<MapSession>()?;
    let view = p.parts.get::<MapViews>()?.get(id)?;
    let mut maps = Vec::new();
    let mut sources = Vec::new();
    let mut objects = Vec::new();
    for map in session.maps().iter().filter(|m| m.view() == id) {
        let version = p.documents().version(map.id()).ok_or_else(stale)?;
        maps.push(MapTarget { map: map.id(), name: map.name().into(), version });
    }
    for &object in view.objects() {
        let map = session.map_of(object)?;
        let e = map.entity(object)?;
        if map.view() != id
            || !matches!(e.kind(), EntityKind::Part | EntityKind::Region | EntityKind::Event)
            || e.entry().is_none()
        {
            continue;
        }
        let source = maps.iter().find(|v| v.map == map.id()).ok_or_else(stale)?;
        if !sources.contains(source) {
            sources.push(source.clone());
        }
        objects.push(object);
    }
    let active = maps.iter().find(|m| Some(m.name.as_str()) == view.map()).map(|m| m.map);
    Ok(View { game: game(p)?, active, maps, selection: Pick { view: id, instance: view.instance(), objects, sources } })
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/prefab", register);
}
