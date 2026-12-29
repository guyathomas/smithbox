//! Three-way GPARAM merge, including partial transfers and whole mod folders.
mod apply;
mod engine;
mod full_mod;
mod source;

use sb_contract::services::FullModMerger;
use sb_contract::{AppError, Description, Project, Registry, Result, TaskContext};
use sb_core::merge::editor::{self, Analyse, Driver, EditorAnalysis, EditorPlan};
use sb_core::merge::source::parts;
use sb_core::merge::MergeChoice;
use sb_edit::Edit;
use sb_project::project_model::FileEntry;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use std::sync::Arc;

use crate::gparam_core::{files, list, open};
use crate::ui::{history, GparamViews};

pub use full_mod::GparamMerger;

pub fn register(r: &mut Registry) {
    sb_core::register_editor_merge!(r, "gparam", Gparams);
    r.service::<dyn FullModMerger>(Arc::new(GparamMerger));
}

pub(crate) fn forget(project: &mut Project, view: u32) {
    editor::forget::<Gparams>(project, view)
}

pub(crate) fn unload(project: &mut Project) {
    editor::unload::<Gparams>(project)
}

struct Gparams;

impl Driver for Gparams {
    type Target = FileEntry;
    type Change = engine::Change;

    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Self>> {
        source::analyse(cx, args)
    }

    fn prepare(cx: &TaskContext, plan: &EditorPlan<Self>) -> Result<()> {
        for (i, group) in plan.groups.iter().enumerate() {
            cx.progress(i, plan.groups.len())?;
            if group.is_included && group.items.iter().any(|item| item.choice == MergeChoice::Theirs) {
                open(cx, &group.of.target.path)?;
            }
        }
        Ok(())
    }

    fn apply(project: &mut Project, view: u32, plan: &EditorPlan<Self>) -> Result<Vec<String>> {
        project.parts.get::<GparamViews>()?.get(view)?;
        let words = project.shared.get::<Localization>();
        let history = history(view);
        let description = Description::new(words.format("GPARAM_Merge_Undo_Name", &[&plan.source]));
        let mut stale = Vec::new();
        let mut edits = 0;
        let mut files = 0;
        project.group(history, description, |project| {
            for group in plan.groups.iter().filter(|group| group.is_included) {
                let chosen = group.items.iter().filter(|item| item.choice == MergeChoice::Theirs);
                if chosen.clone().next().is_none() {
                    continue;
                }
                let id = files::find_open(project, &group.of.target.path)
                    .ok_or_else(|| AppError::not_found("GPARAM closed during merge"))?;
                let items = chosen.map(|item| (item.of.name.as_str(), &item.of.change));
                let n = apply::apply(project, history, id, items, &mut stale)?;
                edits += n;
                files += usize::from(n > 0);
            }
            Ok(())
        })?;
        let mut messages = vec![words.format("GPARAM_Merge_Applied", &[&edits, &files, &plan.source])];
        if !stale.is_empty() {
            messages.push(
                words.format("GPARAM_Merge_Applied_Stale", &[&stale.len(), &stale[..stale.len().min(10)].join("; ")]),
            );
        }
        Ok(messages)
    }

    fn select(project: &mut Project, view: u32, file: &FileEntry, item: &Self::Change) -> Result<()> {
        GparamViews::jump(project, view, file.path.clone(), item.spots()).map(|_| ())
    }

    fn can_add(project: &Project, path: &VfsPath) -> Result<bool> {
        let (name, ext) = parts(path.file_name());
        Ok(!list(project)?
            .iter()
            .any(|file| file.name.eq_ignore_ascii_case(name) && file.extension.eq_ignore_ascii_case(ext)))
    }

    fn file_added(project: &mut Project, _path: &VfsPath) -> Result<()> {
        ed_map::scene::rendering::invalidate(project);
        GparamViews::files_changed(project, None)
    }
}
