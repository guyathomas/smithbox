//! Where both tools look, and the fields of the selected object to pick from.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use ed_map::session::{EntityKind, HeldMaps, MapSession, MapViews, OpenMap};
use sb_containers::ReadOptions;
use sb_contract::{Project, Registry, Result};
use sb_maps::meta::{MapData, MapMeta};
use sb_maps::query_core::{all_sources, fields, open_sources, EditorMaps, MapAccess, Source};
use sb_maps::read::{read_options, MapFile};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::Text;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::refused;

pub(super) fn register(r: &mut Registry) {
    r.query("map/query/unavailable", |project, args: OfScope| unavailable(project, args.view, args.scope));
    r.query("map/query/fields", |project, args: OfView| fields_of_selected(project, args.view));
}

/// Which maps, from the fewest to all (`MsbMassEditScope`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(rename = "MapQueryScope")]
pub enum Scope {
    /// The parts, regions and events that are selected in the view. For Mass Edit.
    SelectedObjects,
    /// The map that the view shows.
    SelectedMap,
    /// Those that are loaded in the view.
    LoadedMaps,
    /// Also those that aren't loaded.
    AllMaps,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapQueryOfView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapQueryOfScope")]
pub struct OfScope {
    pub view: u32,
    pub scope: Scope,
}

/// The map that a view shows, if it is loaded there.
pub(crate) fn shown_map(project: &Project, view: u32) -> Result<Option<&OpenMap>> {
    let name = project.parts.get::<MapViews>()?.get(view)?.map();
    let session = project.parts.get::<MapSession>()?;
    Ok(name.and_then(|name| session.find(name)).filter(|map| map.view() == view))
}

/// The selected objects that are entries of a map's lists, with their maps.
pub(crate) fn selected_entries(project: &Project, view: u32) -> Result<Vec<(&OpenMap, u32)>> {
    let session = project.parts.get::<MapSession>()?;
    let entry = |object: &u32| {
        let map = session.map_of(*object).ok()?;
        let entity = map.entity(*object).ok()?;
        let is_listed = matches!(entity.kind(), EntityKind::Part | EntityKind::Region | EntityKind::Event);
        (is_listed && entity.entry().is_some()).then_some((map, *object))
    };
    Ok(project.parts.get::<MapViews>()?.get(view)?.objects().iter().filter_map(entry).collect())
}

/// Why there is nothing to look in, for the user.
fn unavailable(project: &Project, view: u32, scope: Scope) -> Result<Option<String>> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let key = if !MapFile::is_supported(game) {
        "MAP_SearchTool_Unsupported"
    } else {
        let is_there = match scope {
            Scope::SelectedObjects => !selected_entries(project, view)?.is_empty(),
            Scope::SelectedMap => shown_map(project, view)?.is_some(),
            Scope::LoadedMaps => !HeldMaps::new(project.parts.get::<MapSession>()?, Some(view)).open_maps().is_empty(),
            Scope::AllMaps => true,
        };
        if is_there {
            return Ok(None);
        }
        match scope {
            Scope::SelectedObjects => "MAP_MassEditTool_Scope_No_Objects",
            Scope::SelectedMap => "MAP_SearchTool_No_Map",
            _ => "MAP_SearchTool_No_Loaded_Maps",
        }
    };
    Ok(Some(refused(project, key).message))
}

/// The maps of a scope in the order of their names. Refused when there are none.
pub(super) fn sources(project: &Project, view: u32, scope: Scope) -> Result<Vec<Source>> {
    if let Some(reason) = unavailable(project, view, scope)? {
        return Err(sb_contract::AppError::refused(reason));
    }
    let maps = HeldMaps::new(project.parts.get::<MapSession>()?, Some(view));
    let names: BTreeSet<&str> = match scope {
        Scope::AllMaps => return Ok(all_sources(project.parts.get()?, Some(&maps))),
        Scope::LoadedMaps => return Ok(open_sources(&maps)),
        Scope::SelectedMap => shown_map(project, view)?.map(OpenMap::name).into_iter().collect(),
        Scope::SelectedObjects => selected_entries(project, view)?.iter().map(|(map, _)| map.name()).collect(),
    };
    Ok(open_sources(&maps).into_iter().filter(|source| names.contains(source.map.name.as_str())).collect())
}

/// What a scope was about when something was found, as far as it can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Moment {
    pub map: Option<u32>,
    pub objects: HashSet<u32>,
}

impl Moment {
    pub fn now(project: &Project, view: u32, scope: Scope) -> Result<Self> {
        let map = match scope {
            Scope::SelectedMap => shown_map(project, view)?.map(|map| map.id().0),
            _ => None,
        };
        let objects = match scope {
            Scope::SelectedObjects => selected_entries(project, view)?.into_iter().map(|(_, object)| object).collect(),
            _ => HashSet::new(),
        };
        Ok(Self { map, objects })
    }
}

/// What the engine needs, without holding the project.
pub(super) struct Reading {
    pub model: ProjectModel,
    pub settings: Arc<Settings>,
    meta: Option<Arc<MapMeta>>,
    options: ReadOptions,
    pub text: Text,
}

impl Reading {
    pub fn of(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let settings = project.shared.get::<Settings>();
        Ok(Self {
            meta: project.parts.get::<MapData>().ok().map(|data| data.meta.clone()),
            options: read_options(model.descriptor.project_type, &settings),
            text: sb_core::app_host::text(&project.shared),
            model,
            settings,
        })
    }

    pub fn access<'a>(&'a self, editor: &'a dyn EditorMaps) -> MapAccess<'a> {
        let names = self.meta.as_deref().map_or(&() as &dyn sb_maps::query_core::FieldNames, |meta| meta);
        MapAccess { project: &self.model, names, editor: Some(editor), options: &self.options, text: &self.text }
    }
}

/// The fields of the first selected object, to pick one for a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapPickFields")]
pub struct PickFields {
    pub object: String,
    /// `Enemy`
    pub type_name: String,
    pub fields: Vec<PickableField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPickableField")]
pub struct PickableField {
    pub path: String,
    /// The name that the community has for it.
    pub name: Option<String>,
    pub value: String,
}

fn fields_of_selected(project: &Project, view: u32) -> Result<Option<PickFields>> {
    let Some((map, object)) = selected_entries(project, view)?.first().copied() else { return Ok(None) };
    let Some(entry) = map.entity(object)?.entry() else { return Ok(None) };
    let found = match project.parts.get::<MapData>() {
        Ok(data) => fields(entry, &*data.meta),
        Err(_) => fields(entry, &()),
    };
    let field = |field: sb_maps::query_core::QueryField| PickableField {
        path: field.info.path.clone(),
        name: (field.info.display_name != field.info.name).then(|| field.info.display_name.clone()),
        value: field.shown(),
    };
    Ok(Some(PickFields {
        object: map.name_of(object).into_owned(),
        type_name: entry.kind().name.to_owned(),
        fields: found.into_iter().map(field).collect(),
    }))
}
