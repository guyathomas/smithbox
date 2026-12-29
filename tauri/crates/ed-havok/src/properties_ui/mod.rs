//! The properties of what is selected in a Havok file (`HavokPropertyView.cs`, `HavokPropertyDecorators.cs`), for the Havok Editor
//! and the Behavior Editor. Package `havok-properties-ui`.
//!
//! [`OBJECTS`] is the source of its targets: one object, by its id in the project, or one record that is stored in another object,
//! by an id from [`PartIds`]. The path of a row goes through pointers, `m_variableBindingSet.m_bindings[0].m_memberPath`, as the
//! rows of what a field leads to are below that field.

mod behavior;
mod edits;
mod info;
mod parts;
mod paths;
mod rows;
mod search;
pub(crate) mod values;

use std::sync::Arc;

use sb_contract::props::Choice;
use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result, Target,
};

pub(crate) use behavior::options as object_options;
pub use info::{HavokPropertiesInfo, NameHavokObject, SearchHavokProperties};
pub(crate) use parts::PartIds;
pub use values::Kind as ValueKind;

use crate::doc_model::{gone, HavokDoc, HavokDocs, Place};
use crate::editor_ui::HavokViews;

pub const OBJECTS: &str = "havok/object";

pub fn register(r: &mut Registry) {
    r.provider(OBJECTS, Arc::new(ObjectProperties));
    info::register(r);
}

struct ObjectProperties;

impl PropertyProvider for ObjectProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let (doc, place) = object_of(project, target)?;
        rows::rows(project, doc, &place, target.view, open)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (doc, place) = object_of(project, target)?;
        object_action(project, doc, &place, edit)
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![object_of(project, target)?.0.id])
    }

    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        behavior::options(project, name)
    }
}

/// The rows of an object that another provider shows below its own.
pub(crate) fn object_rows(
    project: &Project,
    doc: &HavokDoc,
    place: &Place,
    view: Option<u32>,
    open: &[String],
) -> Result<Vec<PropertyRow>> {
    rows::rows(project, doc, place, view, open)
}

/// The step for an edit of one of [`object_rows`].
pub(crate) fn object_action(
    project: &Project,
    doc: &HavokDoc,
    place: &Place,
    edit: &PropertyEdit,
) -> Result<Option<Box<dyn Action>>> {
    Ok(edits::action(project, doc, place, edit)?.map(|action| Box::new(action) as Box<dyn Action>))
}

/// The object or stored record with an id.
fn find(project: &Project, id: u32) -> Result<(&HavokDoc, Place)> {
    let docs = project.parts.get::<HavokDocs>()?;
    if let Some((doc, object)) = docs.find(id) {
        return Ok((doc, object.into()));
    }
    let part = project.parts.get::<HavokViews>()?.parts.find(docs, id).ok_or_else(gone)?;
    part.1.record(part.0.document()).is_some().then_some(part).ok_or_else(gone)
}

fn object_of<'a>(project: &'a Project, target: &Target) -> Result<(&'a HavokDoc, Place)> {
    match target.objects[..] {
        [id] => find(project, id),
        [] => Err(gone()),
        _ => Err(AppError::invalid("Havok objects can't be edited together")),
    }
}
