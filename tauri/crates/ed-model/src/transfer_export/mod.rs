//! Data Transfer with the export to OBJ, Used By, and the tool for dummies. Package `visual-model-transfer-export`
//! (tauri/docs/packages/visual-model-transfer-export.md).
//!
//! - [`copy`]: what goes from one model or file into another, as one undo step.
//! - [`transfer`]: the tool around it, with the model or the file that a view has picked.
//! - [`obj`] and [`export`]: a model as an OBJ file.
//! - [`used_by`]: which parts of the maps have a model.
//! - [`dummies`]: selecting dummies by their reference IDs, and changing these.

mod copy;
mod dummies;
mod export;
mod obj;
mod sources;
mod transfer;
mod used_by;

use sb_contract::{AppError, Project, Registry, Result};

use crate::model_core::{ModelBank, ModelDoc, ModelViews};

pub use copy::{extract, plan, CopyOptions, CopyReport, MaterialMode, MissingBone, Taken};
pub use dummies::{Change, DummyState, Operation, Planned, Targets};
pub use export::{ObjMesh, ObjSource};
pub use obj::{convert, transform_to, ObjOptions};
pub use sources::{Source, SourceDummy};
pub use transfer::{From as CopyFrom, LoadedFile, TargetModel};
pub use used_by::{msb_name, Counts, Found};

pub fn register(r: &mut Registry) {
    sources::register(r);
    transfer::register(r);
    export::register(r);
    used_by::register(r);
    dummies::register(r);
}

/// For a view that is closed: the next one can get its number.
pub(crate) fn forget(project: &mut Project, view: u32) {
    sources::forget(project, view);
    transfer::forget(project, view);
    export::forget(project, view);
}

fn shown(project: &Project, view: u32) -> Result<Option<&ModelDoc>> {
    let model = project.parts.get::<ModelViews>()?.get(view)?.model();
    Ok(model.and_then(|model| project.parts.get::<ModelBank>().ok()?.doc(model)))
}

fn need_shown(project: &Project, view: u32) -> Result<&ModelDoc> {
    shown(project, view)?.ok_or_else(|| AppError::not_found("The view shows no model"))
}
