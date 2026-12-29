//! What the page asks about the selection, the maps and the edits, beside its lists.

use std::collections::HashMap;

use sb_contract::{DocId, HistoryId, Project, Registry, Result, StepId};
use sb_edit::Edit;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::session::{history, Entity, EntityData, EntityKind, FileKind, MapSession, MapViews, OpenMap};

pub(super) fn register(r: &mut Registry) {
    r.query("map/to-save", |project, (): ()| to_save(project));
    r.query("map/selection", selection);
    r.query("map/light-files", light_files);
    r.query("map/history/maps", history_maps);
}

/// The maps whose MSB a save would write (`GetMapsToSave`), which are the ones to check before.
fn to_save(project: &Project) -> Result<Vec<String>> {
    let saves_all = project.shared.get::<Settings>().map_editor.MapEditor_Allow_Unmodified_Save;
    let is_due = |map: &&OpenMap| saves_all || project.documents().is_unsaved(map.id());
    Ok(project.parts.get::<MapSession>()?.maps().iter().filter(is_due).map(|map| map.name().to_owned()).collect())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfMapView")]
struct OfView {
    view: u32,
}

/// The target of an explicit link, including a map root. Following the same link again creates a new request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct MapJump {
    pub request: u32,
    pub object: u32,
}

/// The selected objects of a view, without maps and files: those that can be copied, moved and deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MapSelection {
    pub objects: Vec<u32>,
    /// Lights go into a file of the other map that the user has to choose.
    pub has_lights: bool,
    /// Whether some have an order that the user can change.
    pub has_order: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub jump: Option<MapJump>,
}

fn selection(project: &Project, OfView { view }: OfView) -> Result<MapSelection> {
    let session: &MapSession = project.parts.get()?;
    let views = project.parts.get::<MapViews>()?;
    let mut found = MapSelection { jump: views.jump(view), ..Default::default() };
    for object in views.get(view)?.objects() {
        let entity = session.entity(*object)?;
        if !is_placed(entity) {
            continue;
        }
        found.objects.push(*object);
        found.has_lights |= entity.kind() == EntityKind::Light;
        found.has_order |= matches!(entity.kind(), EntityKind::Part | EntityKind::Region | EntityKind::Event);
    }
    Ok(found)
}

fn is_placed(entity: &Entity) -> bool {
    !matches!(entity.kind(), EntityKind::MapRoot | EntityKind::Editor) && !matches!(entity.data(), EntityData::File(_))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "LightFilesOf")]
struct OfMap {
    map: DocId,
}

/// A file with lights of a map, for `map/object/duplicate` and `map/object/move`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct LightFile {
    pub node: u32,
    pub name: String,
}

fn light_files(project: &Project, OfMap { map }: OfMap) -> Result<Vec<LightFile>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    let nodes = map.files().iter().filter(|file| file.kind == FileKind::BTL).filter_map(|file| file.node);
    Ok(nodes.map(|node| LightFile { node, name: map.name_of(node).into_owned() }).collect())
}

/// The maps that a step of a history changed, by name (`ViewportAction.TouchedScopes`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct StepMaps {
    pub step: StepId,
    pub maps: Vec<String>,
}

/// For all steps of `edit/steps`.
fn history_maps(project: &Project, OfView { view }: OfView) -> Result<Vec<StepMaps>> {
    let session: &MapSession = project.parts.get()?;
    let owners: HashMap<DocId, &str> =
        session.maps().iter().flat_map(|map| map.docs().map(move |doc| (doc, map.name()))).collect();
    let id: HistoryId = history(view);
    let of_step = |(step, docs): (StepId, Vec<DocId>)| {
        let mut maps: Vec<_> = docs.iter().filter_map(|doc| owners.get(doc)).map(|name| (*name).to_owned()).collect();
        maps.sort_unstable();
        maps.dedup();
        StepMaps { step, maps }
    };
    Ok(project.docs_of_steps(id).into_iter().map(of_step).collect())
}
