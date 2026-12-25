//! `bhv/files`: the binders, one for each character, with their files (`BhvFileList.cs`).

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_project::vfs::ProjectFiles;
use serde_json::Value as Json;

use super::{announce, selection, words, BhvViews, Row, Search};
use crate::bank::file_name;
use crate::bhv_backend::labels::kind_label;
use crate::bhv_backend::{BhvBank, BhvBinder, BhvFile, BhvSelection};

pub(super) fn register(r: &mut Registry) {
    r.list("bhv/files", Arc::new(Files));
    r.edit("bhv/files/open-all", |project, open: bool| {
        let (bank, views) = (project.parts.get::<BhvBank>()?, project.parts.get::<BhvViews>()?);
        let binders: HashSet<_> = bank.binders().iter().map(|binder| views.binder(project, binder)).collect();
        let shown = &mut project.parts.get_mut::<BhvViews>()?.open;
        if open {
            shown.extend(binders);
        } else {
            shown.retain(|row| !binders.contains(row));
        }
        announce(project, ViewChange::Filter);
        Ok(())
    });
    // Opens the binder of the file that is shown, so that the list can scroll to it
    r.edit("bhv/files/show", |project, (): ()| {
        let Some(doc) = selection(project).file() else { return Ok(()) };
        let row = project.parts.get::<BhvViews>()?.binder(project, project.parts.get::<BhvBank>()?.binder_of(doc)?);
        if project.parts.get_mut::<BhvViews>()?.open.insert(row) {
            announce(project, ViewChange::Filter);
        }
        Ok(())
    });
}

impl BhvViews {
    fn binder(&self, project: &Project, binder: &BhvBinder) -> u32 {
        self.rows.id(project, &Row::Binder(binder.path.clone()))
    }
}

/// `{ text, exact }`. Cells: the name, with `*` for one that isn't saved; what a file is; a longer text about the row; and
/// `binder`, `file` or `unreadable`.
struct Files;

struct Matching<'a> {
    bank: &'a BhvBank,
    files: &'a ProjectFiles,
    filter: Filter,
}

impl<'a> Matching<'a> {
    fn new(project: &'a Project, args: &Json) -> Result<Self> {
        let (bank, files) = (project.parts.get::<BhvBank>()?, project.parts.get::<ProjectFiles>()?);
        Ok(Self { bank, files, filter: Search::of(args)?.filter() })
    }

    fn is_match(&self, name: &str, status: &dyn Fn() -> VanillaStatus) -> bool {
        self.filter.is_empty() || self.filter.matches(&Candidate::new(name).status(&status))
    }

    fn binder(&self, binder: &BhvBinder) -> bool {
        self.is_match(&binder.name, &|| self.files.status(&binder.path))
    }

    fn file(&self, file: &BhvFile) -> bool {
        self.is_match(file.name(), &|| self.bank.status(self.files, file.id))
    }

    /// Whether the search has opened a binder: something in it matches, and it doesn't itself.
    fn is_open(&self, views: &BhvViews, binder: &BhvBinder, row: u32) -> bool {
        views.open.contains(&row) || !self.filter.is_empty() && !self.binder(binder)
    }
}

impl ListSource for Files {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let matching = Matching::new(project, args)?;
        let views = project.parts.get::<BhvViews>()?;
        let mut rows = Vec::new();
        for binder in matching.bank.binders() {
            let has_all = matching.binder(binder);
            let files: Vec<_> = binder.files().iter().filter(|file| has_all || matching.file(file)).collect();
            // They can't be compared with the game's
            let is_shown = |name: &&String| has_all || matching.is_match(file_name(name), &|| VanillaStatus::None);
            let unreadable: Vec<_> = binder.unreadable.iter().filter(is_shown).collect();
            if !has_all && files.is_empty() && unreadable.is_empty() {
                continue;
            }
            let row = views.binder(project, binder);
            rows.push(row);
            if matching.is_open(views, binder, row) {
                rows.extend(files.iter().map(|file| file.id.0));
                rows.extend(
                    unreadable
                        .into_iter()
                        .map(|name| views.rows.id(project, &Row::Unreadable(binder.path.clone(), name.clone()))),
                );
            }
        }
        Ok(ListContent { rows, docs: matching.bank.files().map(|file| file.id).collect() })
    }

    fn rows(&self, project: &Project, args: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let matching = Matching::new(project, args)?;
        let (views, words) = (project.parts.get::<BhvViews>()?, words(project));
        let documents = project.documents();
        let selected = selection(project).file();
        let star = |name: &str, is_unsaved: bool| format!("{name}{}", if is_unsaved { "*" } else { "" });
        let binder_row = |row: u32, binder: &BhvBinder| {
            let is_unsaved = binder.files().iter().any(|file| documents.is_unsaved(file.id));
            let counts = [binder.files().len(), binder.other_entries];
            let tip = words.format("BHV_FileList_Binder_TT", &[&binder.path.as_str(), &counts[0], &counts[1]]);
            let open = matching.is_open(views, binder, row);
            ListRow {
                vanilla: matching.files.status(&binder.path),
                open: Some(open),
                // While it is closed it stands for the file in it
                selected: !open && binder.files().iter().any(|file| Some(file.id) == selected),
                ..ListRow::new(row, vec![star(&binder.name, is_unsaved), String::new(), tip, "binder".to_owned()])
            }
        };
        let file_row = |row: u32, file: &BhvFile| {
            let bhv = file.bhv();
            let kind = kind_label(bhv.kind(), &words);
            let info = words.format("BHV_FileList_File_Info", &[&bhv.version, &kind, &bhv.states.len()]);
            let tip = match bhv.version {
                12 => String::new(),
                version => words.format("BHV_FileList_Old_Version_TT", &[&version]),
            };
            let is_selected = Some(file.id) == selected;
            ListRow {
                vanilla: matching.bank.status(matching.files, file.id),
                depth: 1,
                selected: is_selected,
                active: is_selected,
                ..ListRow::new(
                    row,
                    vec![star(file.name(), documents.is_unsaved(file.id)), info, tip, "file".to_owned()],
                )
            }
        };
        let row = |row: u32| match views.rows.of(row) {
            Some(Row::Binder(path)) => match matching.bank.binders().iter().find(|binder| binder.path == path) {
                Some(binder) => binder_row(row, binder),
                None => ListRow::gone(row),
            },
            Some(Row::Unreadable(_, name)) => {
                let tip = words.get("BHV_FileList_Unreadable_TT").to_owned();
                let cells = vec![file_name(&name).to_owned(), String::new(), tip, "unreadable".to_owned()];
                ListRow { depth: 1, ..ListRow::new(row, cells) }
            }
            _ => match matching.bank.file(sb_contract::DocId(row)) {
                Ok(file) => file_row(row, file),
                Err(_) => ListRow::gone(row),
            },
        };
        Ok(rows.iter().map(|id| row(*id)).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let doc = sb_contract::DocId(row);
        if project.parts.get::<BhvBank>()?.file(doc).is_err() {
            // A binder shows nothing
            return Ok(());
        }
        project.take_back()?;
        BhvSelection::open(project, doc)
    }
}
