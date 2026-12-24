//! Break data: into which pieces the objects of a map break. Package `havok-break-data`
//! (tauri/docs/packages/havok-break-data.md).

mod builder;
mod commands;
mod generator;
mod templates;

pub use builder::{asset_model_id, break_geom, break_obj, break_obj2, BreakPart, Counts, Vanilla, LODS};
pub use commands::register;
pub use generator::{can_generate, generate, BreakDataReport, BreakTemplates};
pub use templates::TemplateLibrary;
