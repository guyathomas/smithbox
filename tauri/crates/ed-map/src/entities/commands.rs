use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::services::EntityNames;
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_io::{Matrix4x4, Vector3};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::placement::Places;
use super::references::{References, Use};
use super::role::Role;
use super::{names, references_from, references_to, transform};
use crate::check_search::{vanilla_status, MapSearch};
use crate::session::{EntityKind, MapSession, MapViews, OpenMap};

pub fn register(r: &mut Registry) {
    r.service::<dyn EntityNames>(names::service());
    r.list("map/entities", Arc::new(EntityList));
    r.query("map/entities/info", info);
    r.query("map/entities/transform", transform);
    r.query("map/entities/references", references);
    r.query("map/entities/uses", uses);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfObject {
    pub object: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfObjects {
    pub objects: Vec<u32>,
}

/// What an object of a map is, to show it anywhere.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntityInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entity_id: Option<u32>,
    pub id: u32,
    pub kind: EntityKind,
    /// The last part of the C# type, such as `Enemy`.
    pub type_name: String,
    pub role: Option<Role>,
    /// In the file. Empty when it has none.
    pub name: String,
    /// The name, or what stands for it.
    pub shown_name: String,
    /// What its model is called, who an NPC is or what a treasure holds.
    pub alias: Option<String>,
    pub parent: Option<u32>,
}

impl EntityInfo {
    pub fn new(project: &Project, map: &OpenMap, id: u32) -> Result<Self> {
        let entity = map.entity(id)?;
        let places = Places::of(project, map);
        Ok(Self {
            entity_id: map.fields(id).map(sb_maps::read::entity_id_u32).filter(|id| *id != 0 && *id != u32::MAX),
            id,
            kind: entity.kind(),
            type_name: map.type_name(id)?,
            role: entity.role(),
            name: places.name(id).into_owned(),
            shown_name: places.shown_name(id),
            alias: places.alias(project, id),
            parent: entity.parent(),
        })
    }
}

/// Those that aren't there any more are left out.
fn info(project: &Project, args: OfObjects) -> Result<Vec<EntityInfo>> {
    let session = project.parts.get::<MapSession>()?;
    let info = |id: &u32| Some(EntityInfo::new(project, session.map_of(*id).ok()?, *id));
    args.objects.iter().filter_map(info).collect()
}

/// Where an object is. Not the numbers in its fields: those may be radians, or be missing.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ObjectTransform {
    /// Relative to its parent, as are the rotation and the scale.
    pub position: [f32; 3],
    /// In degrees: around X first, then Z, then Y.
    pub rotation: [f32; 3],
    /// Of a region, the size of its shape.
    pub scale: [f32; 3],
    /// In the world, in rows. The last one has the position.
    pub world: [[f32; 4]; 4],
    /// False for what is in no place, such as an event. The numbers are those of its fields all the same.
    pub is_placed: bool,
}

fn transform(project: &Project, args: OfObject) -> Result<ObjectTransform> {
    let map = project.parts.get::<MapSession>()?.map_of(args.object)?;
    let places = Places::of(project, map);
    let local = places.local_transform(args.object)?;
    let numbers = |v: Vector3| [v.x, v.y, v.z];
    let rows = |m: Matrix4x4| m.rows().map(|row| [row.x, row.y, row.z, row.w]);
    Ok(ObjectTransform {
        position: numbers(local.position),
        rotation: numbers(local.euler() * transform::DEGREES),
        scale: numbers(local.scale),
        world: rows(places.world_matrix(args.object)?),
        is_placed: map.entity(args.object)?.kind().has_transform(),
    })
}

/// Who an object refers to and who refers to it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ObjectReferences {
    pub from: Vec<NamedObjects>,
    pub to: Vec<EntityInfo>,
}

/// A name in a field and the objects that have it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct NamedObjects {
    pub name: String,
    pub objects: Vec<EntityInfo>,
}

fn references(project: &Project, args: OfObject) -> Result<ObjectReferences> {
    let map = project.parts.get::<MapSession>()?.map_of(args.object)?;
    let references = References::of(map);
    let infos = |ids: &[u32]| ids.iter().map(|id| EntityInfo::new(project, map, *id)).collect::<Result<Vec<_>>>();
    let from = references.from(args.object).iter();
    let from = from.map(|named| Ok(NamedObjects { name: named.name.clone(), objects: infos(&named.targets)? }));
    Ok(ObjectReferences { from: from.collect::<Result<_>>()?, to: infos(references.to(args.object))? })
}

/// The fields that refer to an object, and those of its own that refer to others.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ObjectUses {
    pub from: Vec<FieldUse>,
    pub to: Vec<FieldUse>,
}

/// A field that refers to an object.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FieldUse {
    /// The object with the field.
    pub object: u32,
    pub path: String,
    pub name: String,
    pub target: u32,
}

impl From<Use> for FieldUse {
    fn from(found: Use) -> Self {
        Self { object: found.object, path: found.path.to_string(), name: found.name, target: found.target }
    }
}

fn uses(project: &Project, args: OfObject) -> Result<ObjectUses> {
    let map = project.parts.get::<MapSession>()?.map_of(args.object)?;
    let list = |uses: Vec<Use>| uses.into_iter().map(FieldUse::from).collect();
    Ok(ObjectUses { from: list(references_from(map, &[args.object])), to: list(references_to(map, &[args.object])) })
}

/// The arguments of the list `map/entities`: the objects of a map in the order they are saved. The cells are the shown
/// name, the alias, the type and the name in the file.
#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    map: DocId,
    /// Null for all.
    #[serde(default)]
    kinds: Option<Vec<EntityKind>>,
    /// Null for all.
    #[serde(default)]
    search: Option<Search>,
}

/// See [`MapSearch`].
#[derive(Debug, Clone, Deserialize)]
struct Search {
    text: String,
    #[serde(default)]
    exact: bool,
}

fn parsed(args: &Json) -> Result<ListArgs> {
    ListArgs::deserialize(args).map_err(|error| AppError::invalid(format!("Wrong arguments of a list: {error}")))
}

struct EntityList;

impl ListSource for EntityList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let map = project.parts.get::<MapSession>()?.map(args.map)?;
        let is_shown = |id: &u32| {
            let kind = map.entity(*id).map(|entity| entity.kind());
            args.kinds.as_ref().is_none_or(|kinds| kind.is_ok_and(|kind| kinds.contains(&kind)))
        };
        let found = match &args.search {
            Some(search) => MapSearch::new(&search.text, search.exact).find(project, map),
            None => map.objects().to_vec(),
        };
        let rows = found.into_iter().filter(is_shown).collect();
        let files = map.files().iter().map(|file| file.doc);
        let docs = [map.id()].into_iter().chain(files).chain(Places::of(project, map).docs(project)).collect();
        Ok(ListContent { rows, docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let map = project.parts.get::<MapSession>()?.map(parsed(args)?.map)?;
        let places = Places::of(project, map);
        let view = project.parts.get::<MapViews>()?.get(map.view()).ok();
        let row = |id: &u32| {
            let Ok(type_name) = map.type_name(*id) else { return ListRow::gone(*id) };
            let alias = places.alias(project, *id).unwrap_or_default();
            let mut row =
                ListRow::new(*id, vec![places.shown_name(*id), alias, type_name, places.name(*id).into_owned()]);
            row.vanilla = vanilla_status(project, map, *id);
            row.selected = view.is_some_and(|view| view.is_selected(*id));
            row
        };
        Ok(ids.iter().map(row).collect())
    }

    fn text(&self, project: &Project, args: &Json, id: u32) -> Result<String> {
        let map = project.parts.get::<MapSession>()?.map(parsed(args)?.map)?;
        Ok(Places::of(project, map).shown_name(id))
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = project.parts.get::<MapSession>()?.map(parsed(args)?.map)?.view();
        MapViews::update(project, view, |view| view.select(&selection.ids, selection.mode))
    }
}
