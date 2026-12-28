//! The models of the project: finding, loading and saving them, and what a model consists of. Package `visual-model-core`.
//!
//! [`ModelBank`] has the files and the open models, [`ModelViews`] what the views show, and [`ModelMeta`] the names of the
//! fields. All three are parts of the project, there as long as the editor is loaded.

mod bank;
mod binder;
mod doc;
pub mod flver0;
mod kinds;
mod loading;
mod meta;
pub mod pose;
mod reading;
mod saving;
mod sidecar_action;
mod sidecar_index;
pub mod transfer;
mod tree;
mod views;

use std::sync::Arc;

use sb_contract::{Project, Registry};
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use bank::{ModelBank, ModelContainer};
pub use binder::{FileForm, ModelBinder, Reading};
pub use doc::{Collision, EdgePlacement, ModelDoc, ModelObject, Sidecar};
pub use kinds::{ModelList, ObjectKind};
pub use loading::*;
pub use meta::*;
pub use reading::{has_grass, model_names, read_flver, read_flvers, read_model, read_vanilla, ModelFiles, Source};
pub(crate) use reading::{is_same, read_collision};
pub use saving::{can_have_edge, can_have_grass, is_written, pending_files, pending_model};
pub(crate) use sidecar_action::edit_sidecar;
pub use sidecar_index::{index_sidecars, ListIndex, SidecarIndex, SidecarKind};
pub use tree::{parent, Tree};
pub use views::{history, Loading, ModelView, ModelViews, Parked};

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "model";

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(ModelEditor));
}

/// The texts in the user's language, for what runs outside of a lock.
pub(crate) fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}

/// A text in the user's language.
pub(crate) fn text(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, arguments)
}
