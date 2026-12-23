//! What everything above the file formats shares (tauri/docs/architecture/backend.md): the registry of commands, the
//! state they act on, and the types that cross to the page.
//!
//! In JSON, field names are camelCase and enum variants are written as in Rust.

pub mod bindings;
pub mod edit;
pub mod editor;
pub mod error;
pub mod event;
pub mod game;
pub mod host;
pub mod list;
pub mod props;
pub mod registry;
pub mod services;
mod shared;
pub mod task;
pub mod timeline;

pub use bindings::assert_bindings;
pub use edit::{Action, ChangedIds, Changes, Description, DocId, HistoryId, Reveal, StepId};
pub use editor::{Availability, Editor, FailedFile, SaveReport, SaveScope, UnsavedFile};
pub use error::{AppError, ErrorCode, InFile, Result};
pub use event::{Event, EventSink};
pub use game::{Descriptor, ProjectType};
pub use host::{App, Host, Part, Parts, Project, ProjectId};
pub use list::{ListId, ListRow, ListSource, ListWindow, VanillaStatus};
pub use props::{
    Cell, ColumnKind, Decoration, Decorator, PropertyColumn, PropertyEdit, PropertyProvider, PropertyRow, Target,
    Widget,
};
pub use registry::{in_command, Answer, Bytes, Call, CommandKind, Registry};
pub use shared::{Registered, Shared};
pub use task::{TaskContext, TaskId, TaskInfo, TaskState};

/// The commands that belong to no editor: tasks, lists, and the dialogs of the platform.
pub fn register(r: &mut Registry) {
    r.module("sb-contract/task", task::register);
    r.module("sb-contract/list", list::register);
    r.module("sb-contract/platform", services::platform::register);
}
