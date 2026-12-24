//! The mass edit window: writing and running scripts, and finding and editing without the language. Package
//! `param-ui-mass-edit` (`Mass Edit/Structured/*`, `MassEditToolMenu.cs`, `MassEditPopupMenu.cs`, `Autofill Engine/*`).
//!
//! A view finds rows (`param/structured/find`), works out what steps make of them (`plan`), and applies that (`apply`,
//! `delete`). The rows and the changes stay here, in [`Structured`], and the page gets them as lists. The steps are done with
//! the operations of the script engine, so each gives the same as its command. What the user wrote stays in the page, for each
//! view, until the view is closed.
//!
//! Different from the C#, where the results were clearly not meant:
//! - A random whole number between two numbers without one between them, such as 1.2 and 1.8, was the 2 above them. Now the
//!   row is skipped, with the reason.
//! - A number that is too large for a field of a few bits lost its upper bits. Now the row is skipped, with the reason. Only
//!   the number after the last step counts.
//! - A field that shows 0.1 wasn't equal to 0.1, as it was compared with a number of more digits. And `NaN` was a number: a row
//!   was never between it and another one, but got it as a random number.
//! - A field that a param has twice counted twice in "in 1 of 3".
//! - A script that couldn't be read left a hole in the list of templates, which then failed whenever it was opened.
//! - The filter of the quick commands looked only at those on the page, and a page of 0 commands failed.
//! - The shortcut to apply a script applied a text that nobody could write. Now it applies what is written, and shows the result.
//! - Editing a template of the project proposed `Project: name` for it, which can't be the name of a file.
//! - All autofill menus shared what was filled in and ticked: rows inverted for the search bar were also inverted in a
//!   command, where nothing showed it. A tick to invert was ignored by the default filter.
//! - A link with a script (`param/menu/massEditRegex/<script>`) lost what came after a slash.
//! - A `;` or `:` that was filled in for autofill ended the command or the argument, a `\` at the end took away what ends it,
//!   and `$1` or `$5` was read as a variable. Autofill writes them so that they are meant as they are. Behind a comment its
//!   command begins a new line, or it would be a part of that.
//! - Autofill in the menu of a row lost its command, and that of the search for params its search while no param was shown. The
//!   command is now written behind what is in the palette.
//! - `Add to Palette` wrote the name of a field without the `\` that its special characters need in a pattern.
//!
//! And by choice:
//! - When the rows of a step are skipped for reasons that differ, such as with the number that each would have got, there is one
//!   reason for all that says what a value has to be.
//! - Fields that no step can change aren't in the list of those to change, where the C# had them disabled.
//! - The pages of quick commands count from 1, an empty one isn't added, and the popup has no heading over its buttons.
//! - A click on a row found shows exactly that row, also when others have its ID; and rows that were deleted since leave the
//!   list. All rows that a change skips can be seen, not only the first 200.
//! - The popup opens with what was written before, unless the link has a script. The C# cleared it.
//! - Autofill goes step by step with a way back, instead of menus inside menus. From the menus of rows and fields it opens in
//!   the popup, where its command goes.
//! - The folder for templates is made when one is saved or the folder is opened, not when the list is read.
//!
//! Not there, as the controls of the page have no place for them: the tooltips of the entries in the lists of scopes,
//! comparisons, operations and fields (the one that is chosen has its tooltip), and that of Cancel in the question before rows
//! are deleted. The CSV windows of `MassEditPopupMenu.cs` are in the package `param-data-transfer`.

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
