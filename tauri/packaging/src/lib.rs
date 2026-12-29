//! Portable distribution and user-requested updates of Smithbox.
mod binary;
pub mod catalog;
pub mod download;
#[cfg(feature = "github")]
pub mod github;
pub mod install;
pub mod layout;
pub mod pack;
pub mod updater;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PRODUCT: &str = "Smithbox-Tauri";
