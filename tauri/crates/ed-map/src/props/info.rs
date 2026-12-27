//! What is above the fields (`PropEditorSummary`).

use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_fields::{Access, Value};
use sb_maps::meta::MapData;
use sb_maps::read::map_alias;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::ProjectFiles;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::docs_of;
use crate::actions::fields_of;
use crate::entities::{references_to, Places, Use};
use crate::page::Search;
use crate::session::{EntityData, EntityKind, MapSession, MapViews, OpenMap};

/// So many references are named in the tip of their number.
const NAMED: usize = 12;

pub(super) fn register(r: &mut Registry) {
    r.query("map/properties/info", info);
    r.edit("map/properties/search", search);
    r.task("map/object/set-community-name", |cx, args: NewCommunityName| set_community_name(&cx, args));
}

/// What the panel shows beside the fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(rename = "MapPropertiesInfo")]
#[serde(rename_all = "camelCase")]
pub struct PropertiesInfo {
    /// The selected objects, if there is something to edit about all of them.
    pub objects: Vec<u32>,
    /// `Enemy`. Null when they are of several types, which have no fields together.
    pub type_name: Option<String>,
    /// What the type is for.
    pub type_help: String,
    /// They are rows of params, and those are edited one at a time.
    pub is_too_many: bool,
    /// The map of the first one.
    pub map: String,
    pub map_alias: String,
    pub naming: Option<Naming>,
    /// Whether the objects have a map of the game to be compared with: a part, region or event.
    pub can_compare: bool,
    /// As `map/properties/search` set it.
    pub search: String,
    pub exact: bool,
    pub docs: Vec<DocId>,
}

/// The names of the objects.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Naming {
    /// Of the first one.
    pub name: String,
    /// The name that the community has for it. Null for a map without such names.
    pub community: Option<String>,
    /// All are parts with a model that they can be named after.
    pub has_models: bool,
    /// The fields with a name of these objects.
    pub references: u32,
    /// The objects with these fields.
    pub referrers: u32,
    /// The first of them, `Region a › PartName → Enemy b`.
    pub named: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfMapPropertiesView")]
pub struct OfView {
    pub view: u32,
}

fn info(project: &Project, args: OfView) -> Result<PropertiesInfo> {
    let view = project.parts.get::<MapViews>()?.get(args.view)?;
    let Search { text, exact } = view.page.properties.clone();
    let mut info = PropertiesInfo { search: text, exact, ..PropertiesInfo::default() };
    let session = project.parts.get::<MapSession>()?;
    let objects = view.objects();
    // Files and the like have no fields
    let Ok(fields) = objects.iter().map(|object| fields_of(project, *object)).collect::<Result<Vec<_>>>() else {
        return Ok(info);
    };
    let Some((first, others)) = fields.split_first() else { return Ok(info) };
    let map = session.map_of(objects[0])?;
    let entity = map.entity(objects[0])?;
    let is_row = matches!(entity.data(), EntityData::Rows { .. });
    let ty = first.get().object_type();

    info.objects = objects.to_vec();
    info.is_too_many = is_row && !others.is_empty();
    if others.iter().all(|other| other.get().object_type() == ty) {
        info.type_name = Some(map.type_name(objects[0])?);
        if let Ok(data) = project.parts.get::<MapData>() {
            info.type_help = data.meta.class(&ty.name).wiki().to_owned();
        }
    }
    info.map = map.name().to_owned();
    if let Ok(model) = project.parts.get::<ProjectModel>() {
        info.map_alias = map_alias(model, map.name()).to_owned();
    }
    let has_name = |ty: &sb_fields::TypeDesc| ty.field("Name").is_some_and(|name| name.access == Access::ReadWrite);
    let is_named = !is_row && fields.iter().all(|fields| has_name(&fields.get().object_type()));
    info.naming = is_named.then(|| naming(project, session, objects)).transpose()?;
    info.can_compare = matches!(entity.kind(), EntityKind::Part | EntityKind::Region | EntityKind::Event);
    info.docs = docs_of(project, objects)?;
    Ok(info)
}

fn naming(project: &Project, session: &MapSession, objects: &[u32]) -> Result<Naming> {
    let map = session.map_of(objects[0])?;
    let name = map.name_of(objects[0]).into_owned();
    let community = project.parts.get::<MapData>().ok().map(|data| {
        let known = data.object_names.get(map.name(), &name);
        known.unwrap_or_default().to_owned()
    });
    let has_model = |object: &u32| {
        let map = session.map_of(*object).ok()?;
        (map.entity(*object).ok()?.kind() == EntityKind::Part).then_some(())?;
        matches!(map.value(*object, "ModelName"), Ok(Value::String(model)) if !model.is_empty()).then_some(())
    };
    let mut naming = Naming {
        name,
        community,
        has_models: objects.iter().all(|object| has_model(object).is_some()),
        ..Naming::default()
    };
    let mut referrers = std::collections::HashSet::new();
    let mut by_map: Vec<(&OpenMap, Vec<u32>)> = Vec::new();
    for object in objects {
        let map = session.map_of(*object)?;
        match by_map.iter_mut().find(|(other, _)| other.id() == map.id()) {
            Some((_, objects)) => objects.push(*object),
            None => by_map.push((map, vec![*object])),
        }
    }
    for (map, objects) in by_map {
        let places = Places::of(project, map);
        let named =
            |object: u32| Ok::<_, AppError>(format!("{} {}", map.type_name(object)?, places.shown_name(object)));
        for Use { object, path, target, .. } in references_to(map, &objects) {
            naming.references += 1;
            referrers.insert(object);
            if naming.named.len() < NAMED {
                naming.named.push(format!("{} › {path} → {}", named(object)?, named(target)?));
            }
        }
    }
    naming.referrers = referrers.len() as u32;
    Ok(naming)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchMapProperties")]
pub struct SearchProperties {
    pub view: u32,
    /// For names of fields, or for values after `val:`.
    pub text: String,
    pub exact: bool,
}

fn search(project: &mut Project, args: SearchProperties) -> Result<()> {
    let SearchProperties { view, text, exact } = args;
    let asked = Search { text, exact };
    if project.parts.get::<MapViews>()?.get(view)?.page.properties == asked {
        return Ok(());
    }
    MapViews::update(project, view, |view| view.page.properties = asked)?;
    crate::session::emit(project, view, ViewChange::Filter);
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct NewCommunityName {
    pub object: u32,
    /// Empty to have none.
    pub name: String,
}

/// Writes the name into the project at once, as it is no part of the map (`UpdateMapObjectName`).
fn set_community_name(cx: &TaskContext, args: NewCommunityName) -> Result<()> {
    let changed = cx.edit(|project| {
        let map = project.parts.get::<MapSession>()?.map_of(args.object)?;
        let (map, object) = (map.name().to_owned(), map.name_of(args.object).into_owned());
        if object.is_empty() {
            let words = project.shared.get::<Localization>();
            return Err(AppError::refused(words.get("MAP_Properties_Community_Name_No_Name")));
        }
        let names = &mut project.parts.get_mut::<MapData>()?.object_names;
        if names.get(&map, &object).unwrap_or_default() == args.name {
            return Ok(None);
        }
        let names = names.set(&map, &object, &args.name).clone();
        crate::page::emit_to_all(project);
        Ok(Some((names, project.parts.get::<ProjectFiles>()?.clone())))
    })?;
    match changed {
        Some((names, files)) => names.save(&files),
        None => Ok(()),
    }
}
