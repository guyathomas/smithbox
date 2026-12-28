//! Event scripts (EMEVD): the files of a project, what is in them, and every edit of them. Package `script-emevd-core`
//! (tauri/docs/packages/script-emevd-core.md).
//!
//! [`EmevdData`] is the part of a project that has the event files. A file is read when it is needed, by [`read_files`], and is a
//! document then. Events and lines have ids of the project (tauri/docs/architecture/backend.md §4.6), called `uid` here because an
//! event has an ID in the game too. An edit is an [`EventEdit`]; [`edits`] has those that the user makes.
//!
//! What an event means is worked out by [`Script`], from the layouts of the game's instructions: its lines, its nested blocks
//! ([`decompile`]), its problems ([`check`]). That part knows nothing of projects, and changes of the structure are planned there, by
//! a [`TreeEdit`].

mod actions;
mod checks;
mod commands;
mod comments;
mod compare;
mod control_flow;
mod data;
pub mod edits;
mod event_ops;
mod inline;
mod links;
pub(crate) mod loading;
mod map_entities;
mod mass_edit;
mod names;
mod reading;
mod saving;
mod script;
mod structure;
mod structure_edit;
mod templates;
mod value_roles;

use std::sync::Arc;

use sb_contract::services::UsedBy;
use sb_contract::{Project, Registry};
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use actions::{EditEvents, EventEdit, EventSource, LineSource};
pub use checks::{check, check_own_flags, flag_target, map_parts, own_flag, FlagTarget, Problem, ProblemKind};
pub(crate) use commands::run;
pub use commands::*;
pub use comments::set_comment;
pub(crate) use comments::{set_comments, write_comments};
pub use compare::{same_body, same_event, same_properties};
pub use control_flow::{has_flow, Flow};
pub use data::{Content, EmevdData, EventDoc, EventFile, Place as At};
pub use event_ops::{call_lines, copy_event, next_free_id, search, Hit, Query};
pub use inline::{inline, CallArg, Inlined, InlinedArg};
pub use links::link_to;
pub use loading::{load, unload, EmevdEditor};
pub use map_entities::{map_entities, MapEntity};
pub use mass_edit::{plan, MassChange, MassQuery, PlannedChange};
pub use names::{event_alias, event_name, file_alias, set_alias};
pub use reading::{read_file, read_files, read_vanilla};
pub use saving::pending_files;
pub use script::{
    arg_name, assign_lanes, id_of, int_of, key_of, range_of, slots, BlockKind, Layouts, Line, Script, Slot, Span,
};
pub use structure::{
    compile, decompile, flat_rows, lines_of, rows, structured_lines, Compiled, Node, NodeKind, Part, Row, RowKind, Rows,
};
pub use structure_edit::{
    copy, find, finish_checked, place_of, review, unit_leads, unit_of, ClipLine, ClipParam, EditResult, ListOf, Origin,
    Patch, Place, Refusal, Review, TreeEdit, Unit,
};
pub use templates::{
    archive_template, load_templates, save_template, template_file_name, template_path, EmevdTemplate, TemplateField,
    TemplateLine, TemplateParam, TemplateUse, Templates,
};
pub use value_roles::{is_passed, slot_uses, uses, FindTarget, RoleStep, RoleUse};

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(EmevdEditor));
    r.service::<dyn UsedBy>(Arc::new(links::EmevdUses));
    commands::register(r);
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

/// The texts in the user's language, for what runs outside of a lock.
pub(crate) fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}
