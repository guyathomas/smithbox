//! The action scripts (`action/script/*.hks`) that go with a behavior: reading, naming, checking, editing and saving them, and where
//! they name its events. Package `havok-behavior-scripts`.
//!
//! [`Scripts`] is a part of the project, which both editors of Havok files and all views share. [`script_text`] has what is found in a
//! text. The Script window is in [`view`].

mod annotations;
mod bank;
mod check;
mod edit;
mod hover;
mod mentions;
mod script_text;
mod suggest;
mod view;

use sb_contract::Registry;

pub use annotations::{Annotation, Annotations, Call};
pub(crate) use bank::pending_files;
pub use bank::{load_paired, Paired, Script, Scripts};
pub use check::{check, Companion, ScriptCheck, ScriptProblem, ScriptSeverity};
pub use edit::set_text;
pub(crate) use edit::show_step;
pub(crate) use mentions::{find_function, is_named, naming, FoundFunction};
pub use script_text::ScriptText;
pub(crate) use view::{navigate, ScriptView};

pub fn register(r: &mut Registry) {
    bank::register(r);
    view::register(r);
    edit::register(r);
    mentions::register(r);
    suggest::register(r);
    hover::register(r);
}
