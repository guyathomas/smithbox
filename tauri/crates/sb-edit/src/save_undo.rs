//! Undo histories, open documents, saving and crash recovery. Package `core-save-undo` (tauri/docs/wave-1.md; the rules
//! are in docs/architecture/backend.md §5 and §6).
//!
//! Everything that changes a document goes through [`Edit`], which keeps the histories, the unsaved marks, the versions
//! and the events right. [`save`] writes documents, and [`recover`] does after a crash.

mod automatic;
mod commands;
mod compound;
mod documents;
mod history;
mod ids;
mod recovery;
mod save;
pub mod testing;

pub use automatic::{automatic_save, is_automatic_save};
pub use commands::{register, StepInfo, StepOf, Steps};
pub use compound::Compound;
pub use documents::{DocKey, Documents, UnsavedRule};
pub use history::{Edit, Replaced, TakenHistory};
pub use ids::{IdBlocks, IdMap};
pub use recovery::{is_recovering, recover, Crashed};
pub use save::{edit_and_save, load_current, save, wait_for_saves, PendingFile, SaveFiles};
