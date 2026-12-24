//! The running game: writes the params of the project into it, and gives items and SpEffects to the player
//! (`Tools/Memory` of the C# Param Editor). Package `param-reloader` (tauri/docs/packages/param-reloader.md).
//!
//! What differs from C#:
//! - With `Automatically Use Latest` the offsets of the running version are used if there are any. C# takes the newest.
//! - After several params are reloaded, all that wasn't written is told in one place.
//! - Bits that no field has stay as the param has them. C# writes 0 there.
//! - The next call into the game waits for the one before, also when that takes longer than 30 seconds.

pub mod calls;
mod commands;
pub mod give;
pub mod offsets;
pub mod write;

use sb_contract::Registry;

pub use commands::*;

pub fn register(r: &mut Registry) {
    commands::register(r);
}
