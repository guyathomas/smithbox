//! Patches.
mod action;
mod convert;
mod export;
mod import;
mod patch;

use sb_contract::Registry;

pub use action::ImportPatch;
pub use convert::convert_position_rows;
pub use export::{diff_groups, export_param, position_map, ExportRows, RowWriter};
pub use import::{import_param, ImportMode, ImportOptions, ImportTarget, ParamChange};
pub use patch::{DeltaPatch, DeltaState, FieldDelta, GroupDelta, ParamDelta, RowDelta};

pub fn register(_r: &mut Registry) {}
