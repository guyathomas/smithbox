//! The properties of what is selected in a model (`ModelPropertyView.cs`, `ModelPropertyDecorators.cs`,
//! `ModelReferencePicker.cs`). Package `visual-model-ui-props`.
//!
//! [`OBJECTS`] is the source of its targets: objects of one kind of one model. With a view in the target only what its search
//! finds is shown. `model/properties/info` says what else belongs to the panel, and why there can be nothing to edit.

mod info;
mod references;
mod rows;
mod search;

use std::sync::Arc;

use sb_contract::props::Choice;
use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result, Target,
};
use sb_fields::Object;

pub use info::*;

use crate::model_core::{ModelBank, ModelDoc};
use crate::model_edits::{gone, EditFields};

pub const OBJECTS: &str = "model/objects";

pub fn register(r: &mut Registry) {
    r.provider(OBJECTS, Arc::new(ObjectProperties));
    info::register(r);
}

struct ObjectProperties;

impl PropertyProvider for ObjectProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let (doc, objects) = objects_of(project, &target.objects)?;
        rows::rows(project, doc, target, &objects, open)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let doc = objects_of(project, &target.objects)?.0.id;
        // The game's model isn't compared yet, so there is nothing to go back to
        let action = EditFields::of_grid(project, doc, &target.objects, edit, |_| None)?;
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![objects_of(project, &target.objects)?.0.id])
    }

    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        references::options(project, name)
    }
}

/// The model with these objects, and their values. They are of one type.
fn objects_of<'a>(project: &'a Project, ids: &[u32]) -> Result<(&'a ModelDoc, Vec<&'a dyn Object>)> {
    let first = ids.first().ok_or_else(gone)?;
    let bank = project.parts.get::<ModelBank>()?;
    let doc = bank.owner(*first).ok_or_else(gone)?;
    let objects = ids.iter().map(|id| doc.object(*id)).collect::<Option<Vec<_>>>().ok_or_else(gone)?;
    if objects.iter().any(|object| object.object_type() != objects[0].object_type()) {
        return Err(AppError::invalid("Only objects of one type can be edited together"));
    }
    Ok((doc, objects))
}
