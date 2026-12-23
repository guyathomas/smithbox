//! Reads files the way the games' executables do (`Andre.Formats/GameRead`), to find what a game would refuse or read wrongly
//! before a file is saved.
//!
//! Nothing here uses the format crates: a mistake that a reader and its writer share would pass a round trip. Only
//! compression and binders are opened with `sb-containers`, after their own rules were checked. The numbers in the comments
//! are addresses in the executable of the game that the profile names, where the rule was found.

mod checker;
mod file;
pub mod formats;
pub mod guard;
pub mod havok;
mod profile;
mod reader;
mod regulation;
mod report;
pub mod testing;
mod text;
mod work;

pub use checker::{check, GameReadResult};
pub use file::{GameFile, ReadError};
pub use profile::GameReadProfile;
pub use report::{GameReadIssue, GameReadReport, GameReadSeverity};

pub fn register(r: &mut sb_contract::Registry) {
    r.module("sb-gameread/guard", guard::register);
}
