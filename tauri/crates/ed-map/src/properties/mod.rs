//! The property pane of the Map Editor. The selection drives the summary, while edits keep targeting the
//! objects that were selected when the edit began, even if focus has since moved.
mod links;
mod masks;
mod related;
mod rows;

use ed_param::bank::ParamBanks;
use parking_lot::Mutex;
use sb_contract::event::ViewChange;
use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result, Target,
    TaskContext,
};
use sb_edit::Edit;
use sb_fields::{Access, Field, Value};
use sb_fields::{FieldPath, Object};
use sb_maps::meta::MapData;
use sb_msb::Shape;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

use crate::actions::{edit_property, object_fields};
use crate::check_search::revert;
use crate::entities::{references_to, EntityInfo, Places, Role, Use};
use crate::page::Search;
use crate::session::{emit, EntityData, FileKind, MapSession, MapViews, OpenMap};

pub const ENTITY: &str = "map/entity";

pub fn register(r: &mut Registry) {
    r.provider(ENTITY, Arc::new(Properties));
    r.query("map/properties/info", info);
    related::register(r);
    masks::register(r);
    r.edit("map/properties/search", |project, args: PropertyFilter| {
        MapViews::update(project, args.view, |view| {
            view.page.properties = Search { text: args.text, exact: args.exact };
        })?;
        emit(project, args.view, ViewChange::Filter);
        Ok(())
    });
    r.task("map/properties/community-name", set_name);
    r.edit("map/properties/shape", set_shape);
}

#[derive(Debug, Deserialize, TS)]
struct PropertyFilter {
    view: u32,
    text: String,
    exact: bool,
}

#[derive(Debug, Deserialize, TS)]
struct PropertyView {
    view: u32,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct MapProperties {
    search: String,
    exact: bool,
    /// All the selected objects that have fields, in selection order.
    objects: Vec<u32>,
    /// Editing different kinds together would silently discard fields. DS2 row edits are also single-object.
    mixed: bool,
    docs: Vec<DocId>,
    map: Option<DocId>,
    map_name: String,
    map_alias: String,
    first: Option<EntityInfo>,
    entry: bool,
    can_add_atlas: bool,
    rename: Option<RenamePreview>,
    community: String,
    shape: Option<String>,
    shapes: Vec<String>,
}

#[derive(Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct RenamePreview {
    has_models: bool,
    references: u32,
    referrers: u32,
    named: Vec<String>,
}

const NAMED: usize = 12;

// The grid also asks for its summary when a filter or unrelated view state changes.
// Retain just the last selection per map version. Resolve the displayed names separately
// because aliases and community names can change without changing the MSB.
#[derive(Default)]
struct LastRename(Mutex<Option<Arc<RenameUses>>>);

struct RenameUses {
    selection: Vec<u32>,
    references: u32,
    referrers: u32,
    examples: Vec<Use>,
}

fn rename_uses(map: &OpenMap, selection: Vec<u32>) -> Arc<RenameUses> {
    let cache = map.derived(|_| LastRename::default());
    if let Some(last) = cache.0.lock().as_ref().filter(|last| last.selection == selection) {
        return last.clone();
    }
    let uses = references_to(map, &selection);
    let entries: std::collections::HashSet<_> = uses.iter().map(|reference| reference.object).collect();
    let current = Arc::new(RenameUses {
        selection,
        references: uses.len() as u32,
        referrers: entries.len() as u32,
        examples: uses.into_iter().take(NAMED).collect(),
    });
    *cache.0.lock() = Some(current.clone());
    current
}

fn rename_preview(project: &Project, session: &MapSession, objects: &[u32]) -> Result<RenamePreview> {
    // Each map has its own name space. Preserve selection order for the tooltip.
    let mut groups: Vec<(&OpenMap, Vec<u32>)> = Vec::new();
    for &id in objects {
        let map = session.map_of(id)?;
        if let Some((_, ids)) = groups.iter_mut().find(|(group, _)| group.id() == map.id()) {
            ids.push(id);
        } else {
            groups.push((map, vec![id]));
        }
    }
    let mut preview = RenamePreview { has_models: true, ..Default::default() };
    for (map, ids) in groups {
        preview.has_models &= ids.iter().all(|&id| crate::actions::model_of(map, id).is_some());
        let uses = rename_uses(map, ids);
        preview.references += uses.references;
        preview.referrers += uses.referrers;
        let places = Places::of(project, map);
        let named = |id| Ok::<_, AppError>(format!("{} {}", map.type_name(id)?, places.shown_name(id)));
        for Use { object, path, target, .. } in uses.examples.iter().take(NAMED - preview.named.len()) {
            preview.named.push(format!("{} › {path} → {}", named(*object)?, named(*target)?));
        }
    }
    Ok(preview)
}

/// A companion may link back to the MSB. DS2 generator fields may be edited from either source param.
fn add_docs(project: &Project, map: &OpenMap, id: u32, single: bool, docs: &mut Vec<DocId>) -> Result<()> {
    let mut add = |doc| {
        if !docs.contains(&doc) {
            docs.push(doc);
        }
    };
    add(map.doc_of(id)?);
    add(map.id());
    let entity = map.entity(id)?;
    // The links below a part's model and the light atlas picker also read its map's BTABs.
    if single && matches!(entity.role(), Some(Role::Asset | Role::MapPiece)) {
        for file in map.files().iter().filter(|file| file.kind == FileKind::BTAB) {
            add(file.doc);
        }
    }
    if let EntityData::Rows { .. } = entity.data() {
        let banks = project.parts.get::<ParamBanks>()?;
        for doc in crate::actions::rows::rows_of(map.entity(id)?.data()).filter_map(|row| banks.doc_of(row)) {
            add(doc);
        }
    }
    Ok(())
}

fn info(project: &Project, args: PropertyView) -> Result<MapProperties> {
    let view = project.parts.get::<MapViews>()?.get(args.view)?;
    let search = &view.page.properties;
    let session = project.parts.get::<MapSession>()?;
    let mut info = MapProperties {
        search: search.text.clone(),
        exact: search.exact,
        objects: vec![],
        mixed: false,
        docs: vec![],
        map: None,
        map_name: String::new(),
        map_alias: String::new(),
        first: None,
        entry: false,
        can_add_atlas: false,
        rename: None,
        community: String::new(),
        shape: None,
        shapes: vec![],
    };
    let mut named = true;
    let mut first_type = None;
    let mut rows = false;
    for &object in view.objects() {
        let map = session.map_of(object)?;
        let entity = map.entity(object)?;
        let is_row = matches!(entity.data(), EntityData::Rows { .. });
        if !is_row && map.fields(object).is_none() {
            continue;
        }
        add_docs(project, map, object, view.objects().len() == 1, &mut info.docs)?;
        let ty = map.fields(object).map(|o| o.object_type());
        named &= !is_row
            && ty.as_ref().and_then(|ty| ty.field("Name")).is_some_and(|field| field.access == Access::ReadWrite);
        if info.objects.is_empty() {
            info.map = Some(map.id());
            info.map_name = map.name().to_owned();
            info.map_alias = sb_maps::read::map_alias(project.parts.get::<ProjectModel>()?, map.name()).to_owned();
            let first = EntityInfo::new(project, map, object)?;
            info.entry = entity.entry().is_some();
            info.can_add_atlas = view.objects().len() == 1 && crate::actions::can_add_atlas_entry(map, object);
            if let Some(shape) = entity.entry().and_then(|entry| entry.shape()) {
                info.shape = Some(shape.name().to_owned());
                info.shapes = shapes(project)?.map(|shape| shape.name().to_owned()).collect();
            }
            if let Ok(data) = project.parts.get::<MapData>() {
                info.community = data.object_names.get(map.name(), &first.name).unwrap_or_default().to_owned();
            }
            info.first = Some(first);
            first_type = ty;
            rows = is_row;
        } else {
            info.mixed |= rows || is_row || ty != first_type;
        }
        info.objects.push(object);
    }
    // The name action works across types. Only the field grid needs identical layouts.
    if named && !info.objects.is_empty() {
        info.rename = Some(rename_preview(project, session, &info.objects)?);
    }
    Ok(info)
}

#[derive(Debug, Deserialize, TS)]
struct CommunityName {
    object: u32,
    name: String,
}

/// Serialize with map saves and write outside the project lock. Failed writes leave the old name visible.
fn set_name(cx: TaskContext, args: CommunityName) -> Result<()> {
    let pending = std::cell::Cell::new(None);
    let report = sb_edit::edit_and_save(
        &cx,
        |project| {
            pending.set(crate::actions::ChangedLists::set_community_name(project, args.object, args.name)?);
            Ok(())
        },
        |_| Ok(pending.take().into_iter().collect()),
    )?;
    report.failed.into_iter().next().map_or(Ok(()), |failure| Err(failure.error))
}

struct Properties;

impl PropertyProvider for Properties {
    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        let session = project.parts.get::<MapSession>()?;
        let mut docs = Vec::new();
        for &id in &target.objects {
            add_docs(project, session.map_of(id)?, id, target.objects.len() == 1, &mut docs)?;
        }
        Ok(docs)
    }

    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let fields = objects_of(project, target)?;
        let objects: Vec<&dyn Object> = fields.iter().map(|object| &**object).collect();
        rows::rows(project, target, &objects, open)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let fields = objects_of(project, target)?;
        let step = match edit {
            PropertyEdit::Revert { path } => revert(project, &target.objects, Some(&[path.parse::<FieldPath>()?]))?,
            _ => {
                let edit = rows::checked_edit(project, target.objects[0], &*fields[0], edit)?;
                edit_property(project, &target.objects, &edit)?
            }
        };
        Ok(step.map(|step| Box::new(step) as Box<dyn Action>))
    }
}

fn objects_of<'a>(project: &'a Project, target: &Target) -> Result<Vec<crate::actions::Fields<'a>>> {
    if target.objects.is_empty() {
        return Err(AppError::invalid("No map objects to edit"));
    }
    let session = project.parts.get::<MapSession>()?;
    let mut fields = Vec::with_capacity(target.objects.len());
    for &id in &target.objects {
        let map = session.map_of(id)?;
        if target.view.is_some_and(|view| view != map.view()) {
            return Err(AppError::invalid("Map belongs to a different view"));
        }
        if target.objects.len() > 1 && matches!(map.entity(id)?.data(), EntityData::Rows { .. }) {
            return Err(AppError::invalid("Select one map param row at a time"));
        }
        fields.push(object_fields(project, id)?);
    }
    let ty = fields[0].object_type();
    if fields.iter().skip(1).any(|item| item.object_type() != ty) {
        return Err(AppError::invalid("Only map objects of one type can be edited together"));
    }
    Ok(fields)
}

#[derive(Debug, Deserialize, TS)]
struct RegionShape {
    object: u32,
    shape: String,
}

/// Switching the kind of a region creates a fresh instance. Undo restores the previous dimensions and children.
fn set_shape(project: &mut Project, args: RegionShape) -> Result<Option<sb_contract::Changes>> {
    project.take_back()?;
    let entity = project.parts.get::<MapSession>()?.entity(args.object)?;
    let old = entity.entry().and_then(|entry| entry.shape()).ok_or_else(|| AppError::invalid("No region shape"))?;
    if old.name() == args.shape {
        return Ok(None);
    }
    let shape = shapes(project)?
        .find(|shape| shape.name() == args.shape)
        .ok_or_else(|| AppError::invalid("Unknown region shape"))?;
    let value: Value = Field::get(&shape);
    crate::actions::set_field(project, &[args.object], &"Shape".parse()?, &value)?
        .map(|step| step.run(project))
        .transpose()
}

/// These games use the simple_shape_kind layout, which cannot serialize a Composite region.
pub fn shapes(project: &Project) -> Result<impl Iterator<Item = Shape>> {
    use sb_contract::ProjectType::{BB, DES, DS1, DS1R, DS2, DS2S, DS3};
    let count = match project.parts.get::<ProjectModel>()?.descriptor.project_type {
        DES | DS1 | DS1R | DS2 | DS2S | BB | DS3 => 6,
        _ => 7,
    };
    Ok((0..count).filter_map(Shape::from_number))
}
