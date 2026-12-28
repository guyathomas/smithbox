//! Three-way ESD merge. Per-script decisions are collected into one undo step across containers.
mod apply;
mod engine;
mod full_mod;
mod ids;
mod links;
mod lists;
mod slots;
mod source;
pub use source::{game_scripts, GameScripts};

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::services::FullModMerger;
use sb_contract::{AppError, Description, DocId, Project, Registry, Result, TaskContext};
use sb_core::merge::editor::{self, Analyse, Control, Details, Driver, EditorAnalysis, EditorGroup, EditorPlan};
use sb_core::merge::{MergeChoice, MergeKind, MergeNotice};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use crate::esd_core::bank::{self, EsdBank};
use crate::esd_core::compare::same_file;
use crate::ui::EsdViews;

use engine::{Level, Script};
pub use full_mod::EsdMerger;

pub fn register(r: &mut Registry) {
    sb_core::register_editor_merge!(r, "esd", Scripts);
    r.service::<dyn FullModMerger>(Arc::new(EsdMerger));
}

pub(crate) fn forget(project: &mut Project, view: u32) {
    editor::forget::<Scripts>(project, view)
}
pub(crate) fn unload(project: &mut Project) {
    editor::unload::<Scripts>(project)
}

struct Scripts;

#[derive(Clone)]
struct Target {
    doc: DocId,
    binder: bool,
    script: Arc<Script>,
}

type Plan = EditorPlan<Scripts>;
type Group = EditorGroup<Scripts>;

fn chosen(group: &Group) -> bool {
    group.is_included && group.items.iter().any(|item| item.choice == MergeChoice::Theirs)
}

fn apply_group(project: &mut Project, view: u32, group: &Group) -> Result<apply::Report> {
    let target = &group.of.target;
    let script = &target.script;
    let bank = project.parts.get::<EsdBank>()?;
    let container = bank.container(target.doc)?;
    let file = bank.files_of(container).find(|file| !target.binder || file.name.eq_ignore_ascii_case(&script.name));
    let selected: Vec<_> = group
        .items
        .iter()
        .filter(|row| row.choice == MergeChoice::Theirs)
        .map(|row| apply::Selected {
            change: row.of.change.clone(),
            new_id: row.of.new_id.as_deref().and_then(|s| s.parse().ok()),
        })
        .collect();
    let stale = || apply::Report { applied: 0, warnings: vec!["Stale".into()] };
    if let Some(change) = selected.iter().find(|item| item.change.level == Level::File) {
        match change.change.kind {
            MergeKind::Added if file.is_none() && target.binder => {
                let Some(other) = &script.other else { return Ok(stale()) };
                bank::files::insert_merged(project, view, target.doc, &script.name, other)?;
            }
            MergeKind::Removed if target.binder => {
                let Some(file) = file else { return Ok(stale()) };
                if !file.model().zip(script.mine.as_deref()).is_some_and(|(now, old)| same_file(now, old)) {
                    return Ok(stale());
                }
                if bank.delete_refusal(file.id).is_some() {
                    return Ok(apply::Report {
                        applied: 0,
                        warnings: vec!["The last script in a binder was kept".into()],
                    });
                }
                bank::delete_file(project, view, file.id)?;
            }
            _ => return Ok(stale()),
        }
        return Ok(apply::Report { applied: 1, warnings: vec![] });
    }
    let Some(file) = file else { return Ok(stale()) };
    let mut result = apply::Report::default();
    let prepare = bank::EsdAction::new(project, file.id, "ESD_Merge_Header", |edit| {
        result = apply::apply(edit, script, &selected)?;
        Ok(())
    });
    match prepare {
        Ok(Some((action, ()))) => {
            project.execute(bank::history(view), Box::new(action))?;
        }
        Err(error) if error.code == sb_contract::ErrorCode::Refused => {
            return Ok(apply::Report { applied: 0, warnings: vec![error.message] })
        }
        Err(error) => return Err(error),
        Ok(None) => {}
    }
    Ok(result)
}

impl Driver for Scripts {
    type Target = Target;
    type Change = engine::Change;

    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Self>> {
        source::analyse(cx, args)
    }

    fn prepare(cx: &TaskContext, plan: &Plan) -> Result<()> {
        let mut opened = HashSet::new();
        for (index, group) in plan.groups.iter().enumerate() {
            cx.progress(index, plan.groups.len())?;
            if chosen(group) && opened.insert(group.of.target.doc) {
                bank::open(cx, group.of.target.doc)?;
            }
        }
        Ok(())
    }

    fn apply(project: &mut Project, view: u32, plan: &Plan) -> Result<Vec<String>> {
        EsdViews::of(project, view)?;
        let words = project.shared.get::<Localization>();
        let name = Description::new(format!("{} · {}", words.get("ESD_Merge_Header"), plan.source));
        let mut warnings: Vec<_> = links::missing(plan).into_iter().map(|notice| notice.details).collect();
        let mut applied = 0;
        let mut files = HashSet::new();
        project.group(bank::history(view), name, |p| {
            // Append additions before removing scripts, so a complete binder replacement remains valid.
            let mut groups: Vec<_> = plan.groups.iter().filter(|g| chosen(g)).collect();
            groups.sort_by_key(|g| {
                g.items.iter().any(|i| i.of.change.level == Level::File && i.kind == MergeKind::Removed)
            });
            for group in groups {
                let report = apply_group(p, view, group)?;
                if report.applied > 0 {
                    applied += report.applied;
                    files.insert(group.of.target.doc);
                }
                warnings.extend(report.warnings.into_iter().map(|w| format!("{}: {w}", group.of.name)));
            }
            Ok(())
        })?;
        warnings.insert(0, words.format("ESD_Merge_Report_Applied", &[&applied, &files.len()]));
        Ok(warnings)
    }

    fn select(project: &mut Project, view: u32, file: &Target, item: &Self::Change) -> Result<()> {
        let mid = match item.level {
            Level::Machine(id) | Level::State(id, _) | Level::Merged(id, _) | Level::Hunk(id, _, _) => Some(id),
            _ => None,
        };
        let name = file.script.mine.as_ref().map(|_| file.script.name.as_str());
        EsdViews::show_script(project, view, file.doc, name, mid)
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

    fn details(project: &Project, group: &Group) -> Result<Details> {
        let words = project.shared.get::<Localization>();
        let mut details = Details::default();
        for item in &group.items {
            let change = &item.of.change;
            if !change.duplicate_slots.is_empty() {
                let label = words.get("ESD_Merge_Fix_Slots");
                details.notices.push(MergeNotice {
                    text: format!("{} · {:?}", item.of.name, change.duplicate_slots),
                    details: words.get("ESD_Merge_Fix_Slots_TT").into(),
                });
                details.controls.push(Control {
                    key: item.id.to_string(),
                    label: format!("{} · {label}", item.of.name),
                    value: change.fix_slots.to_string(),
                    options: vec![("false".into(), "—".into()), ("true".into(), label.into())],
                });
            }
        }
        Ok(details)
    }

    fn set_option(group: &mut Group, key: &str, value: &str) -> Result<()> {
        let Some(item) =
            group.items.iter_mut().find(|i| i.id.to_string() == key && !i.of.change.duplicate_slots.is_empty())
        else {
            return Err(AppError::invalid("This state has no duplicate talk slots"));
        };
        item.of.change.fix_slots = value.parse().map_err(|_| AppError::invalid("Invalid slot option"))?;
        Ok(())
    }

    fn can_add(project: &Project, path: &VfsPath) -> Result<bool> {
        let bank = project.parts.get::<EsdBank>()?;
        Ok(bank.find(&source::container_name(path).0).is_none())
    }

    fn file_added(project: &mut Project, path: &VfsPath) -> Result<()> {
        let (name, binder) = source::container_name(path);
        bank::loading::added(project, path, name, binder)
    }
}
