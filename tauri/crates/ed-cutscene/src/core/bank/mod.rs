//! The cutscenes of the project and their files.
//!
//! [`CutsceneBank`] is a part of the project. A [`Cutscene`] is a document: a binder with an MQB and the Havok files of its cuts.
//! It is read when it is opened. [`edit`] changes what is in it, and the functions of `files` whole cutscenes; both make steps
//! that can be undone. What takes long is done on a [`snapshot`], and [`commit`] makes a step of the result.

mod action;
mod binder;
mod cutscenes;
mod files;
mod index;
mod loading;
mod saving;

use std::sync::Arc;

use sb_contract::{AppError, Project, Registry, Result};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::Text;
use sb_resources::animation_data::AnimationReader;
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};

pub use action::{commit, edit, history, prepare, snapshot};
pub use cutscenes::{Contents, Cutscene, CutsceneBank, Origin};
pub use files::{add_blank, add_starter, delete, paste, rename};
pub use index::{actor_template, index, EventTemplate, Index};
pub use loading::{load, open, unload, CutsceneEditor};
pub use saving::pending_files;

/// The editor's id, also for the keys of its documents.
const EDITOR: &str = "cutscene";

pub(super) fn register(r: &mut Registry) {
    r.editor(Arc::new(CutsceneEditor));
}

/// Reads the skeletons and clips in the Havok files of the project's game.
pub fn animation_reader(project: &Project) -> Result<AnimationReader> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let options = read_options(containers_game(game)?, &project.shared.get::<Settings>());
    Ok(AnimationReader::new(game, options)?)
}

/// A text in the user's language.
fn text(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, arguments)
}

pub(crate) fn text_of(project: &Project) -> Text {
    let words = project.shared.get::<Localization>();
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        words.format(key, &arguments)
    })
}

/// The same error under a message for the user. What it said before is in the details.
fn explained(message: String, error: AppError) -> AppError {
    let details = match error.details {
        Some(details) => format!("{}\n{details}", error.message),
        None => error.message,
    };
    AppError { code: error.code, message, details: Some(details) }
}
