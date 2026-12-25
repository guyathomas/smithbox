//! `havok/behavior-files`: the files of all binders with behaviors in one list (`HavokFileView_BehaviorList.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{HistoryId, ListRow, ListSource, Project, Registry, Result, VanillaStatus};
use sb_core::filter::Candidate;
use sb_edit::Edit;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::Value as Json;

use super::files::pick;
use super::names::{bare_name, behavior_label, is_havok_file, BehaviorFileKind};
use super::show::{HavokLinkTo, ShowHavok};
use super::views::{HavokEditorId, HavokViews};
use super::{args, flag, text, Search};
use crate::bank::{Category, HavokBank, BEHAVIOR};
use crate::behavior_core::{behavior_binders, BehaviorFiles};

pub(super) fn register(r: &mut Registry) {
    r.list("havok/behavior-files", Arc::new(Files));
    // The names in the binders. The list has those that are known so far
    r.task("havok/behavior-files/index", |cx, (): ()| {
        BehaviorFiles::load(&cx)?;
        cx.edit(|project| {
            HavokViews::announce(project, BEHAVIOR);
            Ok(())
        })
    });
}

/// `{ view, text, exact }`, for a view of the Behavior Editor. Cells: the name or the paths, the character's name if the settings
/// show it, whether the file isn't saved, the path in the binder, and the name without folder and extension.
struct Files;

#[derive(Deserialize)]
struct Args {
    view: u32,
    #[serde(flatten)]
    search: Search,
}

struct Listing<'a> {
    project: &'a Project,
    settings: Arc<Settings>,
}

impl Listing<'_> {
    fn label(&self, path: &VfsPath, binder: &str, file: &str) -> String {
        if self.settings.behavior_editor.BehaviorEditor_FileList_Display_Full_Path {
            return format!("{path} : {file}");
        }
        let label = behavior_label(binder, file);
        match BehaviorFileKind::of(file).key() {
            Some(kind) => format!("{label} ({})", text(self.project, kind, &[])),
            None => label,
        }
    }

    fn alias(&self, binder: &str) -> &str {
        let model = self.project.parts.get::<ProjectModel>();
        model.ok().and_then(|model| model.aliases.name(AliasType::Characters, binder)).unwrap_or_default()
    }

    /// Of an open binder that of the file as it is saved, whatever it is called by now.
    fn status(&self, bank: &HavokBank, files: &ProjectFiles, path: &VfsPath, file: &str) -> VanillaStatus {
        match bank.binder(path).and_then(|binder| binder.find(file)) {
            Some(file) => bank.status_of(files, file.uid),
            None => bank.status(files, path, file),
        }
    }
}

impl ListSource for Files {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { search, .. } = args(of)?;
        let listing = Listing { project, settings: project.shared.get::<Settings>() };
        let (bank, files) = (project.parts.get::<HavokBank>()?, project.parts.get::<ProjectFiles>()?);
        let ids = &project.parts.get::<HavokViews>()?.behavior_rows;
        let has_all = listing.settings.behavior_editor.BehaviorEditor_FileList_Show_Support_Files;
        let filter = search.filter();
        let mut rows = Vec::new();
        for binder in behavior_binders(project)? {
            let Some(names) = BehaviorFiles::names(project, &binder.path) else { continue };
            let alias = listing.alias(&binder.name);
            for name in names.iter().filter(|name| is_havok_file(name)) {
                if !has_all && BehaviorFileKind::of(name) != BehaviorFileKind::Behavior {
                    continue;
                }
                let is_match = || {
                    let status = || listing.status(bank, files, &binder.path, name);
                    let label = listing.label(&binder.path, &binder.name, name);
                    filter.matches(&Candidate::new(&label).alias(alias).status(&status))
                };
                if filter.is_empty() || is_match() {
                    rows.push(ids.id(project, &(binder.path.clone(), name.clone())));
                }
            }
        }
        Ok(ListContent { rows, docs: bank.binders().map(|binder| binder.id).collect() })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let view = args::<Args>(of)?.view;
        let views = project.parts.get::<HavokViews>()?;
        let state = views.get(HistoryId { editor: BEHAVIOR, view })?;
        let listing = Listing { project, settings: project.shared.get::<Settings>() };
        let locator = &project.parts.get::<ProjectModel>()?.locator;
        let (bank, files) = (project.parts.get::<HavokBank>()?, project.parts.get::<ProjectFiles>()?);
        let has_alias = listing.settings.behavior_editor.BehaviorEditor_FileList_Display_Aliases;
        let mut known: HashMap<VfsPath, bool> = HashMap::new();
        let mut is_there = |path: &VfsPath, file: &str| match bank.binder(path) {
            Some(binder) => binder.find(file).is_some(),
            None => *known.entry(path.clone()).or_insert_with(|| BehaviorFiles::names(project, path).is_some()),
        };
        let row = |row: &u32| {
            let found = views.behavior_rows.of(*row).filter(|(path, file)| is_there(path, file));
            let entry = found.as_ref().and_then(|(path, _)| locator.find(path));
            let (Some((path, file)), Some(entry)) = (found, entry) else { return ListRow::gone(*row) };
            let open = bank.binder(&path).and_then(|binder| Some((binder, binder.find(&file)?)));
            let doc = open.and_then(|(binder, file)| binder.doc(file.uid));
            let cells = vec![
                listing.label(&path, &entry.name, &file),
                if has_alias { listing.alias(&entry.name).to_owned() } else { String::new() },
                flag(doc.is_some_and(|doc| project.documents().is_unsaved(doc))),
                file.to_string(),
                bare_name(&file).to_owned(),
            ];
            let uid = open.filter(|_| state.binder.as_ref() == Some(&path)).map(|(_, file)| file.uid);
            ListRow {
                vanilla: listing.status(bank, files, &path, &file),
                selected: uid.is_some_and(|uid| state.picked.contains(&uid)),
                active: uid.is_some() && state.file == uid,
                ..ListRow::new(*row, cells)
            }
        };
        Ok(rows.iter().map(row).collect())
    }

    /// Several files can be selected of one binder only.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<Args>(of)?.view;
        let history = HistoryId { editor: BEHAVIOR, view };
        let views = project.parts.get::<HavokViews>()?;
        let clicked = selection.active.or(selection.ids.last().copied());
        let Some((path, file)) = clicked.and_then(|row| views.behavior_rows.of(row)) else { return Ok(()) };
        let show = |link| ShowHavok {
            editor: HavokEditorId::Behavior,
            view,
            category: Category::Behavior,
            binder: path.to_string(),
            file: Some(link),
        };
        let bank = project.parts.get::<HavokBank>()?;
        let state = views.get(history)?;
        let open = bank.binder(&path).filter(|_| bank.shown(history).is_some_and(|shown| shown.binder == path));
        let Some(binder) = open.filter(|_| state.binder.as_ref() == Some(&path)) else {
            let path = file.to_string();
            return super::show::ask(project, history, show(HavokLinkTo::Path { path }));
        };
        let of_binder = |row: &u32| {
            let (other, file) = views.behavior_rows.of(*row)?;
            binder.find(&file).filter(|_| other == path).map(|file| file.uid)
        };
        let files: Vec<_> = selection.ids.iter().filter_map(of_binder).collect();
        let clicked = binder.find(&file).map(|file| file.uid);
        let mode = if state.file.is_some() { selection.mode } else { SelectMode::Replace };
        pick(project, history, files, clicked, mode, |file| show(HavokLinkTo::File { file }))
    }
}
