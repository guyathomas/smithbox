//! The properties of the selected map objects (`MapMsbPropertyView.cs`, `MapEditorDecorations.cs`, `PropInfo_*.cs`). Package
//! `map-properties-ui` (tauri/docs/packages/map-properties-ui.md).
//!
//! [`OBJECTS`] is the source of its targets: objects of one type, from any open maps. With a view in the target only what
//! its search finds is shown.
//!
//! - [`rows`]: which fields there are, their names and their help.
//! - [`links`]: what the values stand for: rows of params, texts, scripts, other objects, models and effects.
//! - [`info`]: what is above the fields, such as the names of the objects.
//! - [`connections`]: the sections about what an object is connected with.

mod asset_masks;
mod connections;
mod effects;
mod info;
mod links;
mod rows;

use std::sync::Arc;

use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result, Target,
};

pub use connections::*;
pub use info::*;

use crate::actions::{edit_property, fields_of, Fields};
use crate::entities::Places;
use crate::session::{EntityData, MapSession};

pub const OBJECTS: &str = "map/objects";

pub fn register(r: &mut Registry) {
    r.provider(OBJECTS, Arc::new(ObjectProperties));
    info::register(r);
    connections::register(r);
}

struct ObjectProperties;

impl PropertyProvider for ObjectProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        rows::rows(project, target, &objects_of(project, &target.objects)?, open)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let objects = objects_of(project, &target.objects)?;
        let edit = rows::with_number(objects[0].get(), edit)?;
        let step = edit_property(project, &target.objects, edit.as_ref())?;
        Ok(step.map(|step| Box::new(step) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        docs_of(project, &target.objects)
    }
}

/// The files that the objects and their names are from.
fn docs_of(project: &Project, objects: &[u32]) -> Result<Vec<DocId>> {
    let session = project.parts.get::<MapSession>()?;
    let mut docs = Vec::new();
    for object in objects {
        let map = session.map_of(*object)?;
        let own = map.doc_of(*object)?;
        // References to other objects need the map itself
        for doc in [map.id(), own] {
            if !docs.contains(&doc) {
                docs.push(doc);
            }
        }
        if matches!(map.entity(*object)?.data(), EntityData::Rows { .. }) {
            docs.extend(
                Places::of(project, map)
                    .docs(project)
                    .into_iter()
                    .filter(|doc| !docs.contains(doc))
                    .collect::<Vec<_>>(),
            );
        }
    }
    Ok(docs)
}

/// What the objects hold. They are of one type, and rows of params are shown one at a time.
fn objects_of<'a>(project: &'a Project, ids: &[u32]) -> Result<Vec<Fields<'a>>> {
    if ids.is_empty() {
        return Err(AppError::not_found("No object is selected"));
    }
    let objects = ids.iter().map(|id| fields_of(project, *id)).collect::<Result<Vec<_>>>()?;
    let ty = objects[0].get().object_type();
    if objects.iter().any(|object| object.get().object_type() != ty) {
        return Err(AppError::invalid("Only objects of one type can be edited together"));
    }
    if objects.len() > 1 && matches!(objects[0], Fields::Rows(_)) {
        return Err(AppError::invalid("Rows of params can't be edited together"));
    }
    Ok(objects)
}
