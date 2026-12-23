//! The models of the project: loading, saving, and what a model consists of. Package `visual-model-core`.

pub mod flver0;
pub mod meta;
pub mod pose;
pub mod transfer;

use sb_contract::Registry;

pub fn register(_: &mut Registry) {}
