//! Settings files, themes, shortcuts, localization, and where the app's own files are. Package `core-settings`
//! (tauri/docs/wave-1.md).
//!
//! The C# program reads and writes the same files. So a file is read again before it is written, only what changed
//! here is put in, and what this program doesn't know stays.

pub mod app_data;
pub mod assets;
mod bindings;
mod colors;
mod commands;
mod escapes;
mod files;
mod fonts;
pub mod json;
pub mod keybinds;
pub mod localization;
mod sections;
pub mod startup;
pub mod theme;
pub mod types;
mod values;

pub use app_data::AppData;
pub use assets::Assets;
pub use bindings::{Category, KeybindId, MousebindId};
pub use commands::register;
pub use files::{
    load_all, load_from, move_exclusive, save_changed, stage_file, stage_with, write_file, FileIdentity, FileStamp,
    PublishedFile, StagedFile,
};
pub use keybinds::{Action, Binding, Bindings, Keybinds};
pub use localization::{select_language, Language, Localization};
pub use sections::*;
pub use startup::Startup;
pub use theme::{export_theme, select_theme, Theme};
pub use types::{Vector3, Vector4};

use keybinds::actions;
use types::{enums, os_path, structs};
use values::sections;
