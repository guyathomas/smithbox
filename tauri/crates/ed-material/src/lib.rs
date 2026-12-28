//! The Material Editor: the materials of the games, MTDs and MATBINs, with everything but the page.
//!
//! - [`material`]: one material without an editor around it: fields, keys, checks, JSON, searches.
//! - [`bank`]: the materials of the project and the game, and saving.
//! - [`edit`]: the views and every edit, each of which is one step to undo.
//! - `lists`: the binders, their files, and the textures to pick from.
//! - [`props`]: the properties of a material for a property grid.
//! - [`scans`]: which models use a material and where textures are, with small pictures of those.
//! - [`analysis`]: a summary of a material, the checks, the search, and export and import.
//!
//! `docs/formats/visual-material-core.md` has all commands and what a page needs to know.

pub mod analysis;
pub mod bank;
pub mod containers;
pub mod edit;
mod lists;
pub mod material;
pub mod merge;
pub mod props;
pub mod scans;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-material/bank", bank::register);
    r.module("ed-material/edit", edit::register);
    r.module("ed-material/lists", lists::register);
    r.module("ed-material/props", props::register);
    r.module("ed-material/scans", scans::register);
    r.module("ed-material/analysis", analysis::register);
    r.module("ed-material/merge", merge::register);
}
