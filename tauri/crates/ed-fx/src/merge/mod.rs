//! FX Editor merge and the SFX entry merger for whole mod folders.
mod apply;
mod effect;
mod engine;
mod full_mod;
mod resources;
mod review;
mod side;
mod source;

use std::sync::Arc;

use sb_contract::services::FullModMerger;
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_core::merge::editor::{self, Analyse, Details, Driver, EditorAnalysis, EditorGroup, EditorPlan};
use sb_core::merge::{MergeChoice, MergeNotice};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use crate::core::{self, FxBank};
use crate::ui_list::FxViews;

use engine::Change;
pub use full_mod::{free_id_for, is_sfx_binder, FxMerger};

pub fn register(r: &mut Registry) {
    sb_core::register_editor_merge!(r, "fx", Effects);
    r.service::<dyn FullModMerger>(Arc::new(FxMerger));
}

pub(crate) fn forget(project: &mut Project, view: u32) {
    editor::forget::<Effects>(project, view)
}
pub(crate) fn unload(project: &mut Project) {
    editor::unload::<Effects>(project)
}

struct Effects;
type Group = EditorGroup<Effects>;
type Plan = EditorPlan<Effects>;

#[derive(Clone)]
struct Target {
    ctx: Arc<source::Context>,
    include: bool,
}

fn chosen(group: &Group) -> bool {
    group.is_included && group.items[0].choice == MergeChoice::Theirs
}

impl Driver for Effects {
    type Target = Target;
    type Change = Change;
    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Self>> {
        source::analyse(cx, args)
    }
    fn include(target: &Target) -> bool {
        target.include
    }
    fn prepare(cx: &TaskContext, plan: &Plan) -> Result<()> {
        apply::prepare(cx, plan)
    }
    fn apply(project: &mut Project, view: u32, plan: &Plan) -> Result<Vec<String>> {
        apply::apply(project, view, plan)
    }
    fn select(project: &mut Project, view: u32, _: &Target, item: &Change) -> Result<()> {
        if let Change::Effect(delta) = item {
            if let Some((doc, _)) = delta.mine.as_ref().and_then(|v| v.local) {
                if project.parts.get::<FxBank>()?.has(doc) {
                    FxViews::jump(project, view, delta.id)?;
                    FxViews::select_version(project, view, doc)?;
                }
            }
        }
        Ok(())
    }
    fn details(_: &Project, group: &Group) -> Result<Details> {
        Ok(review::details(group))
    }
    fn set_option(group: &mut Group, key: &str, value: &str) -> Result<()> {
        review::option(group, key, value)
    }
    fn new_id(plan: &Plan, item: u32, value: &str) -> Result<String> {
        review::new_id(plan, item, value)
    }
    fn notices(plan: &Plan) -> Vec<MergeNotice> {
        review::notices(plan)
    }
    fn index_added(cx: &TaskContext, path: &VfsPath) -> Result<Vec<String>> {
        let entry = cx.read(|p| {
            p.parts.get::<ProjectModel>()?.locator.find(path).cloned().ok_or_else(|| AppError::not_found(path.as_str()))
        })?;
        let words = cx.shared().get::<Localization>();
        let skipped = core::index_binder(cx, &entry)?;
        Ok(skipped
            .iter()
            .map(|label| words.format("FX_Merge_Problem_Binder_Effect_Differs", &[label, &path.as_str()]))
            .collect())
    }
}
