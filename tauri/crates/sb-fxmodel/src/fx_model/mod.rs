//! The effect files of every game (FXR, FFXDLSE, FXR1) behind one model, which the effect windows work on.
//!
//! It holds no display text: kinds and ids are turned into localised text by the interface.

mod item;
mod types;

pub use item::{ConfigIds, ItemId, ItemIds, NodeIds};
pub use types::*;
