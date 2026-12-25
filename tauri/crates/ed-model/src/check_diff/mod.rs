//! How a model differs from the game's (`FlverDiff.cs`, `ModelVanillaCompare.cs`, `ModelVanillaCompareTool.cs`), and what would
//! break its save (`ModelCheck.cs`, `ModelCheckRules.cs`, `ModelSaveCheckWindow.cs`). Package `visual-model-check-diff`.
//!
//! - [`diff`]: the comparison of two models.
//! - [`rules`]: the check of one.

pub mod diff;
pub mod rules;
mod save_check;
mod vanilla;

use sb_contract::Registry;

pub use save_check::*;
pub use vanilla::*;

pub fn register(r: &mut Registry) {
    save_check::register(r);
    vanilla::register(r);
}
