//! The Weapon Generator (`ParamWeaponGenerator.cs`): makes the infused rows of weapons, with rules for what an infusion
//! changes. The rules can be learned from the weapons that are infused already. Package `param-weapon-generator`
//! (tauri/docs/packages/param-weapon-generator.md).
//!
//! `param/weapon-generator/load` reads the settings of the project once it is open. The rest works with those.
//!
//! What differs from C#:
//! - The texts are added in the same step as the rows. C# has another one for them in the Text Editor.
//! - After generating, all rows that were made are selected, as after duplicating, and after an undo the weapons again.
//! - A value that a bitfield has no room for leaves the field as it is, as every other rule that fails. C# writes a part of it.
//! - A learned rule says no longer how many rows it is right for once it is changed.
//! - Why a rule failed is in the language of the user, and beside the result, not only in the log.
//! - Settings that can't be read are kept in a `.bak` file, and what only a newer version knows stays in the file.

mod commands;
mod generate;
pub mod learn;
pub mod rules;
pub mod store;
mod texts;

use sb_contract::Registry;

pub use commands::*;
pub use generate::{Plan, Planned};

pub fn register(r: &mut Registry) {
    commands::register(r);
}
