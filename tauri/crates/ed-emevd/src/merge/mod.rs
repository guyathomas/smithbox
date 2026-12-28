//! Three-way EMEVD merge, including line alignment, jump repair, event dependencies, ID remapping,
//! and a single reversible action across all selected files.
mod apply;
mod engine;
mod full_mod;
mod lines;
mod links;
mod source;

use std::collections::BTreeSet;
use std::sync::Arc;

use sb_contract::services::FullModMerger;
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_core::merge::editor::{self, Analyse, Driver, EditorAnalysis, EditorPlan};
use sb_core::merge::source::parts;
use sb_core::merge::{MergeChoice, MergeNotice};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use crate::emevd_core::{self, loading, EmevdData, EventEdit};
use crate::ui::EmevdViews;

pub use full_mod::EmevdMerger;

pub fn register(r: &mut Registry) {
    sb_core::register_editor_merge!(r, "emevd", Events);
    r.service::<dyn FullModMerger>(Arc::new(EmevdMerger));
}

pub(crate) fn forget(project: &mut Project, view: u32) {
    editor::forget::<Events>(project, view)
}

pub(crate) fn unload(project: &mut Project) {
    editor::unload::<Events>(project)
}

struct Events;

#[derive(Clone)]
struct Target {
    id: u32,
    order: Arc<[i64]>,
    context: Arc<links::Context>,
}

type Plan = EditorPlan<Events>;

fn validate_ids(plan: &Plan, data: &EmevdData) -> Result<()> {
    // A stale new ID would misdirect calls in other files. No part of such a merge may be applied.
    for (target, change, new) in links::renumbered(plan) {
        let file = data.file(target.id)?;
        let stale = || AppError::conflict(format!("The event or its new ID {new} changed. Analyse again."));
        if !apply::current(&source::snapshot(file.read()?), change) {
            return Err(stale());
        }
        let scope = target.context.scope(target.id);
        for other in data.files() {
            if other.content().is_none() && !other.in_project() && !scope.contains(&other.id) {
                continue;
            }
            if (file.id == other.id || data.is_shared(file) || data.is_shared(other))
                && other.read()?.with_id(new).is_some()
            {
                return Err(stale());
            }
        }
    }
    Ok(())
}

impl Driver for Events {
    type Target = Target;
    type Change = engine::Delta;

    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Self>> {
        source::analyse(cx, args)
    }

    fn prepare(cx: &TaskContext, plan: &Plan) -> Result<()> {
        let mut files = BTreeSet::new();
        for group in &plan.groups {
            if group.is_included && group.items.iter().any(|item| item.choice == MergeChoice::Theirs) {
                files.insert(group.of.target.id);
            }
        }
        for (target, _, _) in links::renumbered(plan) {
            files.extend(target.context.scope(target.id));
        }
        emevd_core::read_files(cx, &files.into_iter().collect::<Vec<_>>())?;
        Ok(())
    }

    fn apply(project: &mut Project, view: u32, plan: &Plan) -> Result<Vec<String>> {
        EmevdViews::of(project, view)?;
        let words = project.shared.get::<Localization>();
        let mut warnings: Vec<_> = links::missing(plan).into_iter().map(|notice| notice.details).collect();
        let mut count = 0;
        let mut files = 0;
        emevd_core::run(project, view, |project| {
            let mut edit = EventEdit::new(project)?;
            validate_ids(plan, edit.data())?;
            for group in plan.groups.iter().filter(|group| group.is_included) {
                let selected: Vec<_> = group
                    .items
                    .iter()
                    .filter(|item| item.choice == MergeChoice::Theirs)
                    .map(|item| item.of.change.clone())
                    .collect();
                if selected.is_empty() {
                    continue;
                }
                let target = &group.of.target;
                let file = edit.data().file(target.id)?;
                let mut result = source::snapshot(file.read()?);
                let ids = links::redirects(plan, target);
                let report = apply::apply(&mut result, &edit.data().catalog, &target.order, selected, &ids)?;
                warnings.extend(report.warnings.into_iter().map(|warning| format!("{}: {warning}", group.of.name)));
                if report.applied > 0 {
                    edit.merge_file(target.id, result)?;
                    count += report.applied;
                    files += 1;
                }
            }
            Ok(edit.finish(format!("{} · {}", words.get("EMEVD_Merge_Header"), plan.source)))
        })?;
        warnings.insert(0, words.format("EMEVD_Merge_Report_Applied", &[&count, &files]));
        Ok(warnings)
    }

    fn select(project: &mut Project, view: u32, file: &Target, item: &Self::Change) -> Result<()> {
        let id = item.event().and_then(|e| e.mine.as_ref().map(|event| event.id));
        EmevdViews::show_link(project, view, file.id, id)
    }

    fn new_id(plan: &Plan, item: u32, value: &str) -> Result<String> {
        links::new_id(plan, item, value)
    }

    fn after_choice(plan: &mut Plan, items: Option<&[u32]>, choice: MergeChoice) {
        links::after_choice(plan, items, choice)
    }

    fn notices(plan: &Plan) -> Vec<MergeNotice> {
        links::missing(plan)
    }

    fn can_add(project: &Project, path: &VfsPath) -> Result<bool> {
        Ok(EmevdData::of(project)?.file_named(parts(path.file_name()).0).is_none())
    }

    fn file_added(project: &mut Project, path: &VfsPath) -> Result<()> {
        loading::add_loose(project, path)
    }
}
