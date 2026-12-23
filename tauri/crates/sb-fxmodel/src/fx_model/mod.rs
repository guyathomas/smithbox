//! The effect files of every game (FXR, FFXDLSE, FXR1) behind one model, which the effect windows work on.
//!
//! It holds no display text: kinds and ids are turned into localised text by the interface.
//!
//! [`FxEffect`] is an open file. Everything in it has an [`ItemId`], and reading one gives a copy of what is shown of
//! it. Changes of values are undone with a [`Snapshot`] taken before. Changes of what an effect consists of depend on
//! the format: [`FxrEffect`] has them for FXR3.

mod compare;
pub mod curves;
mod dlse;
mod dotnet;
mod effect;
mod fxr;
mod fxr1;
mod item;
pub mod modifiers;
mod older;
mod types;
pub mod usage;

pub use compare::{diff, flatten, FxDifference};
pub use dlse::{DlseEffect, DlseSnapshot, DlseTemplates};
pub use effect::{FxEffect, Snapshot};
pub use fxr::{FxrChange, FxrEffect, FxrSnapshot, Place};
pub use fxr1::{Fxr1Effect, Fxr1Part, Fxr1Snapshot, Fxr1Templates};
pub use item::{ConfigIds, ItemId, ItemIds, NodeIds};
pub use types::*;
