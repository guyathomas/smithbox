//! The lists of files and of the events of a file (`EmevdFileList.cs`, `EmevdEventList.cs`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_project::vfs::ProjectFiles;
use serde_json::Value as Json;

use super::views::{EmevdView, EmevdViews, Searched};
use super::{words, OfView};
use crate::emevd_core::{event_alias, event_name, file_alias, At, Content, EmevdData, EventDoc, EventFile};

pub(super) fn register(r: &mut Registry) {
    r.list("emevd/view-files", Arc::new(FileList));
    r.list("emevd/view-events", Arc::new(EventList));
}

fn view_of<'a>(project: &'a Project, args: &Json) -> Result<&'a EmevdView> {
    EmevdViews::of(project, number_of(args)?)
}

fn number_of(args: &Json) -> Result<u32> {
    let args: OfView = serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
    Ok(args.view)
}

/// These lists have one selected row.
fn row_of(selection: &ListSelection) -> Option<u32> {
    match selection.mode {
        SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
        SelectMode::Add | SelectMode::Toggle => None,
    }
}

/// `emevd/view-files`, with `{ view }`. Cells: the name, the alias, how many events are in a file that was read, why it couldn't
/// be read, and a star when it has unsaved changes.
struct FileList;

impl ListSource for FileList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let filter = view_of(project, args)?.filter(Searched::Files);
        let files = project.parts.get::<ProjectFiles>()?;
        let is_listed = |file: &&EventFile| {
            let status = || file.status(files);
            let alias = file_alias(project, file).unwrap_or_default();
            filter.matches(&Candidate::new(&file.name).alias(alias).status(&status))
        };
        let rows = EmevdData::of(project)?.files().iter().filter(is_listed).map(|file| file.id).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (view, data) = (view_of(project, args)?, EmevdData::of(project)?);
        let (files, words) = (project.parts.get::<ProjectFiles>()?, words(project));
        let row = |id: &u32| {
            let Ok(file) = data.file(*id) else { return ListRow::gone(*id) };
            let count = file.content().map(|content| content.events().len());
            let is_unsaved = file.doc().is_some_and(|doc| project.documents().is_unsaved(doc));
            let cells = vec![
                file.name.clone(),
                file_alias(project, file).unwrap_or_default().to_owned(),
                count.map(|count| words.format("EMEVD_FileList_Event_Count", &[&count])).unwrap_or_default(),
                file.problem().map(|problem| problem.message.clone()).unwrap_or_default(),
                if is_unsaved { "*" } else { "" }.to_owned(),
            ];
            let selected = view.is_file(*id);
            ListRow { vanilla: file.status(files), selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = number_of(args)?;
        row_of(&selection).map_or(Ok(()), |file| EmevdViews::select_file(project, view, file))
    }
}

/// `emevd/view-events`, with `{ view }`: the events of the file that the view shows. Cells: the ID, the alias or else the game's
/// name, how many lines it has, its comment, its alias alone, and the
/// name that the game has for it.
struct EventList;

fn matches(project: &Project, filter: &Filter, file: &EventFile, content: &Content, doc: &EventDoc) -> bool {
    let event = doc.event();
    let (id, name) = (event.id.to_string(), event_name(project, file, event).unwrap_or_default());
    let status = || content.status(doc);
    filter.matches(&Candidate::new(&id).alias(name).status(&status))
}

/// Whether the search leaves this event in the list.
pub(super) fn is_event_listed(project: &Project, view: &EmevdView, at: &At) -> bool {
    matches(project, &view.filter(Searched::Events), at.file, at.content, at.event)
}

impl ListSource for EventList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = view_of(project, args)?;
        let Some(file) = view.file(project)? else { return Ok(ListContent::default()) };
        let Some(content) = file.content() else { return Ok(ListContent::default()) };
        let filter = view.filter(Searched::Events);
        let events = content.events().iter().filter(|event| matches(project, &filter, file, content, event));
        Ok(ListContent { rows: events.map(|event| event.uid).collect(), docs: vec![content.doc] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (view, data, words) = (view_of(project, args)?, EmevdData::of(project)?, words(project));
        let row = |id: &u32| {
            let Ok(at) = data.find_event(*id) else { return ListRow::gone(*id) };
            let event = at.event.event();
            let cells = vec![
                event.id.to_string(),
                event_name(project, at.file, event).unwrap_or_default().to_owned(),
                words.format("EMEVD_EventList_Event_Info", &[&event.instructions.len()]),
                at.content.comment(*id).unwrap_or_default().to_owned(),
                event_alias(project, at.file, event).unwrap_or_default().to_owned(),
                event.name.clone().unwrap_or_default(),
            ];
            let selected = view.is_event(*id);
            ListRow { vanilla: at.content.status(at.event), selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = number_of(args)?;
        row_of(&selection).map_or(Ok(()), |event| EmevdViews::select_event(project, view, event))
    }
}
