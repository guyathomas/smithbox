//! The mass edit window: writing and running scripts, and finding and editing without the language. Package
//! `param-ui-mass-edit` (`Mass Edit/Structured/*`, `MassEditToolMenu.cs`, `Autofill Engine/*`).
//!
//! A view finds rows (`param/structured/find`), works out what steps make of them (`plan`), and applies that (`apply`,
//! `delete`). The rows and the changes stay here, in [`Structured`], and the page gets them as lists. The steps are done with
//! the operations of the script engine, so each gives the same as its command.
//!
//! Different from the C#, where the results were clearly not meant:
//! - A random whole number between two numbers without one between them, such as 1.2 and 1.8, was the 2 above them. Now the
//!   row is skipped, with the reason.
//! - A field that a param has twice counted twice in "in 1 of 3".
//! - A script that couldn't be read left a hole in the list of templates, which then failed whenever it was opened.
//!
//! And by choice: a click on a row found shows exactly that row, also when others have its ID; and rows that were deleted since
//! leave the list.

mod planner;
mod scripts;
mod structured;

use sb_contract::{AppError, Registry, Result};
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

pub use planner::*;
pub use scripts::*;
pub use structured::*;

pub fn register(r: &mut Registry) {
    scripts::register(r);
    structured::register(r);
}

/// The arguments of a list.
fn parsed<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}
