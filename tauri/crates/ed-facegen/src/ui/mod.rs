//! What the pages of the FaceGen Editor show: the list of the faces, the fields of the shown one, and the characters that have it.
//! Package `visual-facegen-ui` (tauri/docs/packages/visual-facegen-ui.md).

mod characters;
mod faces;
mod fields;
mod groups;
mod panel;

use std::sync::Arc;

use sb_contract::{AppError, Project, Registry, Result};
use sb_settings::Localization;
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

pub use fields::FACE;

pub fn register(r: &mut Registry) {
    panel::register(r);
    faces::register(r);
    characters::register(r);
    groups::register(r);
    r.provider(FACE, Arc::new(fields::FaceFields));
}

/// The arguments of a list.
fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get()
}
