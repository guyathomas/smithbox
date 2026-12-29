//! Fixed-angle regression captures and UV-space material comparisons.
//! C# ModelRenderSnapshotTool, MaterialOracleTool and RenderSnapshotAutomation.
mod cli;
mod files;
mod output;
mod render;
mod sets;

use crate::model_core::Source;
pub use cli::capture;
pub use output::{SnapshotReport, SnapshotResult};
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
pub use sets::{SnapshotEntry, SnapshotPlan};
use std::path::Path;

fn developer(project: &Project) -> Result<Source> {
    let source = Source::of(project)?;
    if !source.settings.developer.Developer_Enable_Tools {
        return Err(AppError::refused("Enable developer tools to run model snapshots."));
    }
    Ok(source)
}

/// Render a trusted comparison set, for automation or developer tools.
/// Page calls cannot supply paths to either the set or the destination.
pub fn capture_set(cx: &TaskContext, path: &Path, root: &Path, oracle: bool) -> Result<SnapshotReport> {
    let source = cx.read(Source::of)?;
    let plan = SnapshotPlan::read(source.game(), path, oracle)?;
    render::run(cx, source, root, &plan)
}

pub fn register(r: &mut Registry) {
    r.query("model/snapshots/plan", |project, (): ()| {
        let game = developer(project)?.game();
        SnapshotPlan::read(game, &sets::source(game), false)
    });
    r.task("model/snapshots/run", |cx, (): ()| {
        let source = cx.read(developer)?;
        let game = source.game();
        let plan = SnapshotPlan::read(game, &sets::source(game), false)?;
        let settings = source.settings.clone();
        let root = Path::new(&settings.model_editor.ModelEditor_RenderSnapshot_Folder);
        render::run(&cx, source, root, &plan)
    });
}
