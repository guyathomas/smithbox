//! What is selected in a view with a viewport, how clicks and boxes select, and several edits as one step. Package
//! `renderer-undo-selection` (tauri/docs/formats/renderer-undo-selection.md).
//!
//! The undo history itself is that of `sb-edit`, as for every editor. There is no time in here: whoever calls says what
//! time it is.

mod box_selection;
mod click_selection;
mod compound;
mod selection;

pub use box_selection::{
    BoxSelection, BoxTargets, FinishedBox, ObjectKind, BOX_FILL_COLOR, BOX_LINE_COLOR, BOX_LINE_WIDTH,
};
pub use click_selection::{ClickSelection, Clicks, PickTargets};
pub use compound::viewport_compound;
pub use selection::{SelectMode, Selection, SelectionChange};
