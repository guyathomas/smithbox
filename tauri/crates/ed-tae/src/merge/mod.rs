//! Merge project, folder, binder or loose time-act changes. One review and undo group per view.
mod apply;
mod clips;
mod engine;
mod events;
mod full_mod;
mod history;
mod source;

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::list::SelectMode;
use sb_contract::services::FullModMerger;
use sb_contract::{AppError, Description, Project, Registry, Result, TaskContext};
use sb_core::merge::editor::{self, Analyse, Driver, EditorAnalysis, EditorGroup, EditorPlan};
use sb_core::merge::source::parts;
use sb_core::merge::MergeChoice;
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use crate::tae_data::{
    open_source, register_character_source, with_ids, ParsedTimeAct, TimeAct, TimeActBanks, TimeActEntry, TimeActFile,
};
use crate::tae_edit::actions::{AddTimeAct, DeleteTimeAct, ImportAnimationFile};
use crate::tae_edit::{history as view_history, TimeActViews};

use engine::Part;
pub use full_mod::TaeMerger;

pub fn register(r: &mut Registry) {
    sb_core::register_editor_merge!(r, "tae", Merger);
    r.service::<dyn FullModMerger>(Arc::new(TaeMerger));
}

pub(crate) fn forget(project: &mut Project, view: u32) {
    editor::forget::<Merger>(project, view)
}
pub(crate) fn unload(project: &mut Project) {
    editor::unload::<Merger>(project)
}

struct Merger;
struct Snapshot {
    file: TimeActFile,
    mine: Option<ParsedTimeAct>,
    other: Option<ParsedTimeAct>,
}

#[derive(Clone)]
enum Change {
    Item(Arc<Snapshot>, Option<Part>),
    Clip(clips::Clip),
}

#[derive(Default)]
struct Count {
    applied: usize,
    stale: usize,
}

fn chosen(group: &EditorGroup<Merger>) -> bool {
    group.is_included && group.items.iter().any(|item| item.choice == MergeChoice::Theirs)
}

fn merge_entry(project: &mut Project, view: u32, uid: u32, snapshot: &Snapshot, parts: &[&Part]) -> Result<Count> {
    let source = project.parts.get::<TimeActBanks>()?.source(uid)?;
    let mut matched = source.entries().iter().filter(|e| e.file.file_id == snapshot.file.file_id);
    let live = matched.next();
    let stale = || Count { applied: 0, stale: parts.len().max(1) };
    if matched.next().is_some() {
        return Ok(stale());
    }
    let history = view_history(view);
    match (&snapshot.mine, &snapshot.other, live) {
        (Some(mine), Some(other), Some(entry)) => {
            let Some(act) = &entry.time_act else { return Ok(stale()) };
            if !engine::compatible(&act.data, &mine.data) {
                return Ok(stale());
            }
            let mut result = act.to_file();
            let done = apply::apply(&mut result, &mine.data, &other.data, parts);
            if done.count > 0 {
                let doc = source.open().ok_or_else(|| AppError::not_found("Source is closed"))?.doc;
                let action = history::MergeAction::new(project, doc, entry, result, &done)?;
                project.execute(history, Box::new(action))?;
            }
            return Ok(Count { applied: done.count, stale: done.stale });
        }
        (None, Some(other), None) => {
            if source.entries().iter().any(|e| e.file.name.eq_ignore_ascii_case(&snapshot.file.name)) {
                return Ok(stale());
            }
            let entry = with_ids(project, TimeActEntry::id_count(Some(other)), |ids| {
                TimeActEntry::added(ids.take(), snapshot.file.clone(), Some(TimeAct::new(other.clone(), ids)))
            })?;
            let action = AddTimeAct::new(project, view, uid, entry)?;
            project.execute(history, Box::new(action))?;
        }
        (Some(mine), None, Some(entry)) => {
            if !entry.time_act.as_ref().is_some_and(|act| engine::same(&act.to_file(), &mine.data)) {
                return Ok(stale());
            }
            let action = DeleteTimeAct::new(project, view, entry.uid)?;
            project.execute(history, Box::new(action))?;
        }
        _ => return Ok(stale()),
    }
    Ok(Count { applied: 1, stale: 0 })
}

fn merge_source(project: &mut Project, view: u32, group: &EditorGroup<Merger>) -> Result<Count> {
    let uid = group.of.target;
    let mut count = Count::default();
    let mut entries = BTreeMap::new();
    for item in group.items.iter().filter(|row| row.choice == MergeChoice::Theirs) {
        match &item.of.change {
            Change::Item(file, part) => {
                let (_, parts) = entries.entry(file.file.file_id).or_insert_with(|| (file, vec![]));
                parts.extend(part);
            }
            Change::Clip(clip) => {
                let source = project.parts.get::<TimeActBanks>()?.source(uid)?;
                let current = source.pending().get(&clip.after.id);
                if !match (current, &clip.before) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                } {
                    count.stale += 1;
                    continue;
                }
                let action = ImportAnimationFile::new(project, view, uid, clip.after.clone())?;
                project.execute(view_history(view), Box::new(action))?;
                project.parts.get_mut::<TimeActBanks>()?.remember_clip(
                    uid,
                    clip.after.id,
                    &clip.reviewed,
                    clip.before.is_some(),
                )?;
                count.applied += 1;
            }
        }
    }
    for (file, parts) in entries.into_values() {
        let done = merge_entry(project, view, uid, file, &parts)?;
        count.applied += done.applied;
        count.stale += done.stale;
    }
    Ok(count)
}

impl Driver for Merger {
    type Target = u32;
    type Change = Change;
    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Self>> {
        source::analyse(cx, args)
    }
    fn prepare(cx: &TaskContext, plan: &EditorPlan<Self>) -> Result<()> {
        for (i, g) in plan.groups.iter().enumerate() {
            cx.progress(i, plan.groups.len())?;
            if chosen(g) {
                open_source(cx, g.of.target)?;
            }
        }
        Ok(())
    }
    fn apply(project: &mut Project, view: u32, plan: &EditorPlan<Self>) -> Result<Vec<String>> {
        project.parts.get::<TimeActViews>()?.get(view)?;
        let words = project.shared.get::<Localization>();
        let label = Description::new(format!("{} · {}", words.get("TAE_Merge_Header"), plan.source));
        let mut sources = 0;
        let mut applied = 0;
        let mut stale = 0;
        project.group(view_history(view), label, |project| {
            for g in plan.groups.iter().filter(|g| chosen(g)) {
                let result = merge_source(project, view, g)?;
                sources += usize::from(result.applied != 0);
                applied += result.applied;
                stale += result.stale;
            }
            Ok(())
        })?;
        let mut report = vec![words.format("TAE_Merge_Report_Applied", &[&applied, &sources])];
        if stale > 0 {
            report.push(words.format("TAE_Merge_Report_Stale", &[&stale]));
        }
        Ok(report)
    }

    fn select(project: &mut Project, view: u32, source: &u32, item: &Change) -> Result<()> {
        let view = TimeActViews::select_source(project, view, *source)?;
        let source = project.parts.get::<TimeActBanks>()?.source(*source)?;
        let (entry, animation, event) = match item {
            Change::Clip(clip) => {
                let Some((e, a)) = source.find_animation(clip.after.id) else { return Ok(()) };
                (e.uid, Some(a.uid), None)
            }
            Change::Item(snapshot, part) => {
                let Some(e) = source.entries().iter().find(|e| e.file.file_id == snapshot.file.file_id) else {
                    return Ok(());
                };
                let animation = match part {
                    Some(Part::Animation(id, _) | Part::Event(id, _)) => {
                        e.time_act.as_ref().and_then(|act| act.animations.iter().find(|a| a.data.id == *id))
                    }
                    _ => None,
                };
                let event = match (part, animation) {
                    (Some(Part::Event(_, change)), Some(a)) => {
                        change.mine.and_then(|index| a.events.get(index)).map(|e| e.uid)
                    }
                    _ => None,
                };
                (e.uid, animation.map(|a| a.uid), event)
            }
        };
        if animation.is_some() {
            TimeActViews::select_animation(project, view, animation)?;
            if let Some(uid) = event {
                TimeActViews::select_events(project, view, &[uid], SelectMode::Replace)?;
            }
            Ok(())
        } else {
            TimeActViews::select_time_act(project, view, Some(entry))
        }
    }
    fn can_add(project: &Project, path: &VfsPath) -> Result<bool> {
        let name = parts(path.file_name()).0;
        Ok(!source::character(path)
            || !project
                .parts
                .get::<TimeActBanks>()?
                .all_sources()
                .any(|s| s.rules.is_character() && s.name.eq_ignore_ascii_case(name)))
    }
    fn file_added(project: &mut Project, path: &VfsPath) -> Result<()> {
        if source::character(path) {
            register_character_source(project, path)?;
        }
        Ok(())
    }
}
