//! The lists of files and of the machines of an ESD (`EsdFileList.cs`, `EsdMachineList.cs`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode, VanillaStatus};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde_json::Value as Json;

use super::views::{EsdView, EsdViews, Searched, Shown};
use super::{words, OfView};
use crate::esd_core::bank::{Container, Contents, EsdBank, EsdFile};
use crate::esd_core::layout::{machine_label, sub_machine};
use crate::esd_core::structure_edit::check_delete_machine;
use crate::esd_core::ScriptKind;

pub(super) fn register(r: &mut Registry) {
    r.list("esd/view-files", Arc::new(FileList));
    r.list("esd/view-machines", Arc::new(MachineList));
}

const KINDS: [ScriptKind; 6] =
    [ScriptKind::Talk, ScriptKind::Chr, ScriptKind::Menu, ScriptKind::Event, ScriptKind::AI, ScriptKind::Other];

/// The headings have the last ids that there are, which no object gets.
fn row_of_kind(kind: ScriptKind) -> u32 {
    u32::MAX - KINDS.iter().position(|other| *other == kind).unwrap_or_default() as u32
}

pub(super) fn kind_of_row(row: u32) -> Option<ScriptKind> {
    KINDS.get((u32::MAX - row) as usize).copied()
}

fn view_of<'a>(project: &'a Project, args: &Json) -> Result<&'a EsdView> {
    EsdViews::of(project, number_of(args)?)
}

fn number_of(args: &Json) -> Result<u32> {
    let args: OfView = serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
    Ok(args.view)
}

/// These lists have one selected row.
fn chosen(selection: &ListSelection) -> Option<u32> {
    match selection.mode {
        SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
        SelectMode::Add | SelectMode::Toggle => None,
    }
}

/// `esd/view-files`, with `{ view }`: the kinds as headings, the containers of each, and the ESDs of the binders that are
/// unfolded. Cells: the name, the alias, how many ESDs or machines there are, why it couldn't be read, a star when it isn't
/// saved, what the next save does with it, and for a heading what the kind is.
struct FileList;

/// What the search leaves of a container: all of it, or some of its ESDs.
struct Listed<'a> {
    container: &'a Container,
    files: Vec<u32>,
    is_open: bool,
}

struct Files<'a> {
    project: &'a Project,
    bank: &'a EsdBank,
    model: &'a ProjectModel,
    view: &'a EsdView,
}

impl<'a> Files<'a> {
    fn new(project: &'a Project, args: &Json) -> Result<Self> {
        Ok(Self { project, bank: project.parts.get()?, model: project.parts.get()?, view: view_of(project, args)? })
    }

    fn status(&self, container: &Container) -> VanillaStatus {
        match container.is_new() {
            true => VanillaStatus::Added,
            false => self.model.files.status(&container.path),
        }
    }

    fn listed(&self, container: &'a Container, filter: &Filter) -> Option<Listed<'a>> {
        let aliases = &self.model.aliases;
        let is_open = container.is_binder && self.view.unfolded.contains(&container.doc);
        let files = || container.files().iter().copied().filter(|_| container.is_binder);
        let status = || self.status(container);
        let candidate = Candidate::new(&container.name).alias(container.alias(aliases).unwrap_or_default());
        if filter.matches(&candidate.status(&status)) {
            return Some(Listed { container, files: files().filter(|_| is_open).collect(), is_open });
        }
        let is_match = |file: &u32| {
            let Some(file) = self.bank.file(*file) else { return false };
            filter.matches(&Candidate::new(&file.name).alias(file.alias(aliases).unwrap_or_default()))
        };
        let files: Vec<_> = files().filter(is_match).collect();
        (!files.is_empty()).then_some(Listed { container, files, is_open: true })
    }

    fn row(&self, words: &Localization, id: u32) -> ListRow {
        if let Some(kind) = kind_of_row(id) {
            let count = self.bank.containers().filter(|container| container.kind == kind).count();
            let key = format!("ESD_Kind_{}", kind.name());
            let name = format!("{} ({count})", words.get(&key));
            let tip = words.get(&format!("{key}_TT")).to_owned();
            let cells = [name, String::new(), String::new(), String::new(), String::new(), String::new(), tip];
            let open = Some(!self.view.folded_kinds.contains(&kind));
            return ListRow { heading: true, open, ..ListRow::new(id, cells.to_vec()) };
        }
        if let Ok(container) = self.bank.container(DocId(id)) {
            return self.container_row(words, container);
        }
        match self.bank.file(id) {
            Some(file) => self.file_row(words, file),
            None => ListRow::gone(id),
        }
    }

    fn container_row(&self, words: &Localization, container: &Container) -> ListRow {
        let is_open = self.view.unfolded.contains(&container.doc);
        let count = match (container.files(), container.is_binder) {
            _ if !container.is_read() => String::new(),
            (files, true) => words.format("ESD_FileList_Esd_Count", &[&files.len()]),
            (files, false) => files
                .first()
                .and_then(|file| self.bank.file(*file))
                .map(|file| machines(words, file))
                .unwrap_or_default(),
        };
        let failed = |file: &u32| Some(self.bank.file(*file)?.content.as_ref().err()?.message.clone());
        let problem = match &container.contents {
            Contents::Failed(error) => Some(error.message.clone()),
            _ => container.files().iter().filter(|_| !container.is_binder).find_map(failed),
        };
        let is_unsaved = self.project.documents().is_unsaved(container.doc) || container.is_reverting;
        let note = match () {
            () if container.is_reverting => words.get("ESD_FileList_Reverting_TT"),
            () if container.is_new() => words.get("ESD_FileList_New_TT"),
            () => "",
        };
        let cells = vec![
            container.name.clone(),
            container.alias(&self.model.aliases).unwrap_or_default().to_owned(),
            count,
            problem.unwrap_or_default(),
            if is_unsaved { "*" } else { "" }.to_owned(),
            note.to_owned(),
        ];
        let shown = self.view.container(self.project).ok().flatten().is_some_and(|shown| shown.doc == container.doc);
        let is_file_shown =
            is_open && container.is_binder && self.view.file(self.project).is_ok_and(|file| file.is_some());
        let selected = shown && !is_file_shown;
        ListRow {
            vanilla: self.status(container),
            depth: 1,
            open: container.is_binder.then_some(is_open),
            selected,
            active: selected,
            ..ListRow::new(container.doc.0, cells)
        }
    }

    fn file_row(&self, words: &Localization, file: &EsdFile) -> ListRow {
        let cells = vec![
            file.name.clone(),
            file.alias(&self.model.aliases).unwrap_or_default().to_owned(),
            machines(words, file),
            file.content.as_ref().err().map(|error| error.message.clone()).unwrap_or_default(),
            String::new(),
            String::new(),
        ];
        let selected = self.view.file(self.project).ok().flatten().is_some_and(|shown| shown.id == file.id);
        ListRow { depth: 2, selected, active: selected, ..ListRow::new(file.id, cells) }
    }
}

fn machines(words: &Localization, file: &EsdFile) -> String {
    let count = file.model().map(|model| words.format("ESD_FileList_Machine_Count", &[&model.machines().len()]));
    count.unwrap_or_default()
}

impl ListSource for FileList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let files = Files::new(project, args)?;
        let filter = files.view.filter(Searched::Files);
        let mut rows = Vec::new();
        for kind in KINDS {
            let of_kind = files.bank.containers().filter(|container| container.kind == kind);
            let listed: Vec<_> = of_kind.filter_map(|container| files.listed(container, &filter)).collect();
            if listed.is_empty() {
                continue;
            }
            rows.push(row_of_kind(kind));
            if files.view.folded_kinds.contains(&kind) && filter.is_empty() {
                continue;
            }
            for Listed { container, files, is_open } in listed {
                rows.push(container.doc.0);
                rows.extend(files.into_iter().filter(|_| is_open));
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (files, words) = (Files::new(project, args)?, words(project));
        Ok(ids.iter().map(|id| files.row(&words, *id)).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = number_of(args)?;
        let Some(row) = chosen(&selection).filter(|row| kind_of_row(*row).is_none()) else { return Ok(()) };
        match project.parts.get::<EsdBank>()?.file(row) {
            Some(_) => EsdViews::select_file(project, view, row),
            None => EsdViews::select_container(project, view, DocId(row)),
        }
    }
}

/// `esd/view-machines`, with `{ view }`: the machines of the ESD that the view shows, those that the game starts first. A row
/// has the last 32 bits of the machine's ID, as no file has an ID that needs more. Cells: `x0` or the ID, its name, how many
/// states it has, its alias alone, the name that the game ships, why it can't be deleted, the ID, the ID in hexadecimal, and how
/// many calls run it.
struct MachineList;

fn row_of_machine(id: i64) -> u32 {
    id as u32
}

fn sorted(shown: &Shown) -> Vec<i64> {
    let mut machines: Vec<_> = shown.model.machines().keys().copied().collect();
    machines.sort_unstable_by_key(|id| (sub_machine(*id).is_some(), sub_machine(*id).unwrap_or(*id)));
    machines
}

impl ListSource for MachineList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = view_of(project, args)?;
        let Some(shown) = view.shown(project)? else { return Ok(ListContent::default()) };
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let filter = view.filter(Searched::Machines);
        let is_match = |id: &i64| {
            let (label, number) = (machine_label(*id), id.to_string());
            let name = shown.file.machine_name(aliases, *id).unwrap_or_default();
            filter.matches(&Candidate::new(&label).alias(name).secondary(&number))
        };
        let rows = sorted(&shown).into_iter().filter(is_match).map(row_of_machine).collect();
        Ok(ListContent { rows, docs: vec![shown.file.container] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let gone = || ids.iter().map(|id| ListRow::gone(*id)).collect();
        let Some(shown) = view_of(project, args)?.shown(project)? else { return Ok(gone()) };
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let words = words(project);
        let (calls, machines) = (shown.model.call_counts(), shown.model.machines());
        let row = |row: &u32| {
            let Some((id, machine)) = machines.iter().find(|(id, _)| row_of_machine(**id) == *row) else {
                return ListRow::gone(*row);
            };
            let refusal = check_delete_machine(shown.model, *id).err().map(|refusal| words.get(refusal.key()));
            let name = |name: Option<&str>| name.unwrap_or_default().to_owned();
            let original = shown.file.original_machine_name(aliases, *id);
            let shown_name = shown.file.machine_name(aliases, *id);
            let cells = vec![
                machine_label(*id),
                name(shown_name),
                machine.len().to_string(),
                name(shown_name.filter(|name| Some(*name) != original)),
                name(original),
                refusal.unwrap_or_default().to_owned(),
                id.to_string(),
                format!("0x{id:X}"),
                calls.get(id).copied().unwrap_or_default().to_string(),
            ];
            let selected = shown.machine == *id;
            ListRow { selected, active: selected, ..ListRow::new(*row, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = number_of(args)?;
        let Some(row) = chosen(&selection) else { return Ok(()) };
        let shown = EsdViews::of(project, view)?.shown(project)?;
        let ids = shown.and_then(|shown| shown.model.machines().keys().copied().find(|id| row_of_machine(*id) == row));
        ids.map_or(Ok(()), |id| EsdViews::select_machine(project, view, id))
    }
}
