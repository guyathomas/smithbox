//! What is wrong with open maps, how they compare with the game's, and the search over their objects. Package
//! `map-check-search` (tauri/docs/packages/map-check-search.md).

mod check;
mod commands;
mod connects;
mod search;
mod vanilla;

pub use check::{check_maps, stops_save, Problem, ProblemKind, Severity};
pub use commands::register;
pub use search::{MapSearch, SearchProblem};
pub(crate) use vanilla::forget_vanilla;
pub use vanilla::{
    is_compared, read_vanilla, removed_entries, restore, revert, short_text, vanilla_differences, vanilla_status,
    VanillaEntry, VanillaMaps,
};
