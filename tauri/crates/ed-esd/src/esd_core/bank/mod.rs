//! The files of the project (`EsdBank`), what belongs to them, and their commands.
//!
//! [`EsdBank`] is a part of the project. A [`Container`] is a document: a binder with ESDs, or a loose one. Its files are
//! read when it is opened. Everything in it that can be undone is changed by an action: [`edit`] for what is in an ESD, and
//! the functions of `files` for whole ones.

mod action;
mod aliases;
mod commands;
mod comments;
mod containers;
pub(crate) mod files;
mod links;
pub(crate) mod loading;
mod saving;

use std::sync::Arc;

use sb_contract::{AppError, Project, Registry};
use sb_core::reference_helpers::Resolver;
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use action::{edit, edit_named, history, EsdAction};
pub use aliases::{set_alias, Named};
pub use commands::*;
pub use comments::{change_comment, change_comments, set_comment, write_comments};
pub use containers::{kind_of, Container, Contents, EsdBank, EsdFile, Origin};
pub use files::{
    add_blank_file, delete_container, delete_file, duplicate_container, duplicate_file, new_binder, rename_file,
};
pub use loading::{load, open, unload, EsdEditor};
pub use saving::pending_files;

/// The editor's id, also for the keys of its documents.
const EDITOR: &str = "esd";

pub(super) fn register(r: &mut Registry) {
    r.editor(Arc::new(EsdEditor));
    r.service::<dyn Resolver>(Arc::new(links::TalkResolver));
    commands::register(r);
}

/// A text in the user's language.
fn text(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, arguments)
}

fn text_of(words: Arc<Localization>) -> Text {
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
