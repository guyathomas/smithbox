//! The other tools of the page: the layers of keys, constraints, root motion, several clips at once, poses and the way from one
//! clip into the next (`Editors/Animation Editor/Tools`). Retargeting is in [`retarget`](crate::retarget).

mod batch;
mod constraints;
mod layers;
mod poses;
mod root;
mod transition;

use sb_contract::{AppError, Registry, Result};
use sb_settings::Localization;

pub use transition::{compose, LeadIn};

pub fn register(r: &mut Registry) {
    batch::register(r);
    constraints::register(r);
    layers::register(r);
    poses::register(r);
    root::register(r);
    transition::register(r);
}

/// An operation that can't be done, with the name of its step.
fn done<T>(words: &Localization, name: &str, result: sb_io::Result<T>) -> Result<T> {
    result.map_err(|error| AppError::invalid(words.format("ANIM_Op_Failed", &[&name, &error.to_string()])))
}

/// Names for a text, no more than so many of them.
fn some(names: &[String], count: usize) -> Vec<String> {
    names.iter().take(count).cloned().collect()
}
