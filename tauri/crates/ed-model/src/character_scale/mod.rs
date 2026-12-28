//! Work on a complete character as one operation. File conversion runs
//! outside the project lock. Live params use the Param Editor's own history.
pub mod clips;
pub mod havok;
pub mod media;
pub mod params;
pub mod rename;

mod convert;
pub mod plan;
mod publish;
use crate::model_core::{ModelBank, ModelViews};
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Serialize, TS)]
pub struct CharacterScaleModel {
    pub doc: DocId,
    pub character: String,
}

fn current(p: &Project, view: u32) -> Result<Option<CharacterScaleModel>> {
    if !plan::supported(p.parts.get::<ProjectModel>()?.descriptor.project_type) {
        return Ok(None);
    }
    let shown = p.parts.get::<ModelViews>()?.get(view)?;
    let Some(doc) = shown.model().filter(|_| shown.loading().is_none()) else { return Ok(None) };
    let bank = p.parts.get::<ModelBank>()?;
    let container = bank.container(bank.open(doc)?.container)?;
    Ok(plan::character(container.path.key()).map(|id| CharacterScaleModel { doc, character: format!("c{id:04}") }))
}

#[derive(Deserialize, TS)]
struct ApplyScale {
    request: plan::CharacterScaleRequest,
    token: String,
}

fn apply(cx: TaskContext, args: ApplyScale) -> Result<convert::CharacterScaleResult> {
    let plan = plan::prepare(&cx, args.request)?;
    if args.token != plan.preview.token {
        return Err(AppError::conflict("The inputs changed. Review the character again."));
    }
    if let Some(reason) = plan.preview.refusals.first() {
        return Err(AppError::refused(reason.clone()));
    }
    let stage = convert::build(&cx, &plan)?;
    publish::publish(&cx, plan, stage)
}

pub fn register(r: &mut Registry) {
    r.query("model/character-scale/current", current);
    r.task("model/character-scale/preview", |cx, request| Ok(plan::prepare(&cx, request)?.preview));
    r.task("model/character-scale/apply", apply);
}
