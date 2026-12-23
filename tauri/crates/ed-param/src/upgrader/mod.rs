//! Brings the params of a project to the current version of its game, and makes the diffs that this needs (`ParamUpgrader.cs`
//! and `Tools/Upgrader`). Package `param-upgrader`. Elden Ring, Armored Core VI and Nightreign only.
//!
//! A diff turns the params of a version into those of the version before. With them [`chain`] makes every version from the
//! game's own regulation back to that of the project, and [`merge`] brings the project from each to the next. What it gives
//! waits in the project until the user applies it.
//!
//! What is different from the C# on purpose:
//! - A param that was changed after the check makes the check outdated. C# applies it all the same, and the change is lost.
//! - The game's regulation has to have the version of the check when it is applied, or what is saved would be made from another
//!   one.
//! - Params of other files than the regulation keep their undo steps and aren't marked as unsaved. C# writes them all into the
//!   project, and drops those that the game doesn't have.
//! - Only the save of an upgrade starts from the game's regulation. In C# every one does until the project is loaded again.
//! - The check names the params of the project that the upgrade can't keep: those that couldn't be read, and those that one of
//!   the versions doesn't have. C# replaces or drops them without a word.
//! - The conflicts stay in the list when the upgrade was applied: they are for looking at the rows afterwards. A click goes to
//!   the row.
//! - A diff whose name leads from a version to itself or back is left out: C# never stops looking for a way. One that isn't for
//!   the versions in its name is an error.
//! - The older side of a new diff begins at the newest copy that isn't of the game's own version. In C# it is often that one,
//!   which can't be the older side.
//! - Copied rows are dropped by an upgrade, since their fields can be in other places afterwards.
//! - Messages that are English only in C#, such as the notes about a new diff, can be translated.
//! - A version that isn't made of 8 digits is shown as the number it is, not as "Unknown Version".

mod apply;
mod build;
mod chain;
mod commands;
mod conflicts;
mod diff;
mod fields;
mod generate;
mod history;
mod loader;
mod merge;

pub use build::{build, Built};
pub use chain::{all_versions, find_chain, upgrade, Step};
pub use commands::register;
pub use diff::{RegulationDiff, RowKey};
pub use fields::hash;
pub use history::{keep_regulation, rebuild_from, LocalFolder, Rebuilt};
pub use loader::{Context, Params, Regulation};
pub use merge::{Conflict, FieldConflict};

/// A version for the user.
fn shown(version: u64) -> String {
    crate::bank::version_text(version).unwrap_or_else(|| version.to_string())
}
