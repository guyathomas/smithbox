//! The tools that work on more than the selected entries: search and replace, exports and imports, language sync, coverage and
//! the dump. Package `script-text-tools` (tauri/docs/packages/script-text-tools.md).
//!
//! What a view found last or is about to import stays in the project, by the number of the view.

mod coverage;
mod dump;
mod export;
mod file_checks;
mod import;
mod merge;
mod replace;
mod search;
mod stored_files;
mod sync;

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::ListSelection;
use sb_contract::services::platform::Platform;
use sb_contract::{AppError, Description, HistoryId, ListRow, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_settings::{Localization, Settings};

pub use coverage::*;
pub use export::*;
pub use import::*;
pub use merge::*;
pub use replace::*;
pub use search::*;
pub use stored_files::*;
pub use sync::*;

use crate::text_core::{
    container_info, fmg_info, language_key, read_containers, AddEntries, Container, FmgDoc, NewEntry, SetTexts,
    TextBanks,
};
use crate::ui::TextViews;

pub fn register(r: &mut Registry) {
    search::register(r);
    replace::register(r);
    export::register(r);
    stored_files::register(r);
    import::register(r);
    sync::register(r);
    merge::register(r);
    coverage::register(r);
    dump::register(r);
    file_checks::register(r);
}

/// For a view that is closed: the next one can get its number.
pub(crate) fn forget(project: &mut Project, view: u32) {
    search::forget(project, view);
    replace::forget(project, view);
    import::forget(project, view);
    merge::forget(project, view);
}

/// For an editor that is closed or loaded again.
pub(crate) fn forget_all(project: &mut Project) {
    project.parts.remove::<search::Searches>();
    project.parts.remove::<replace::Previews>();
    project.parts.remove::<import::Sources>();
    merge::forget_all(project);
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

fn platform(cx: &TaskContext) -> Result<Arc<dyn Platform>> {
    cx.shared().service::<dyn Platform>().ok_or_else(|| AppError::unsupported("This isn't available here"))
}

fn parsed<T: serde::de::DeserializeOwned>(args: &serde_json::Value) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// Reads those that aren't read yet. A file that can't be read is left out: its container has the reason, which is in the log.
fn read_all(cx: &TaskContext, containers: &[u32]) -> Result<()> {
    read_containers(cx, containers).map(drop).or_else(|error| match cx.check() {
        Ok(()) => {
            tracing::debug!("Not all texts could be read: {error}");
            Ok(())
        }
        Err(cancelled) => Err(cancelled),
    })
}

/// Names of containers and files as the lists show them, each worked out once.
struct Names<'a> {
    project: &'a Project,
    containers: HashMap<u32, String>,
}

impl<'a> Names<'a> {
    fn new(project: &'a Project) -> Self {
        Self { project, containers: HashMap::new() }
    }

    fn container(&mut self, container: &Container) -> Result<String> {
        if let Some(name) = self.containers.get(&container.id) {
            return Ok(name.clone());
        }
        let settings = self.project.shared.get::<Settings>();
        let name = match settings.text_editor.TextEditor_Container_List_Display_Community_Names {
            true => container_info(self.project, container)?.display_name,
            false => container.file.name.to_string(),
        };
        self.containers.insert(container.id, name.clone());
        Ok(name)
    }

    fn file(&self, container: &Container, fmg: &FmgDoc) -> Result<String> {
        let settings = self.project.shared.get::<Settings>();
        let community = settings.text_editor.TextEditor_Text_File_List_Display_Community_Names;
        let info = community.then(|| fmg_info(self.project, container, fmg)).transpose()?;
        Ok(info.and_then(|info| info.display_name).unwrap_or_else(|| fmg.name.clone()))
    }

    /// `Item - Weapons - 1000`, with the language in front when there are several.
    fn entry(&mut self, container: &Container, fmg: &FmgDoc, id: i32, with_language: bool) -> Result<String> {
        let place = format!("{} - {} - {id}", self.container(container)?, self.file(container, fmg)?);
        Ok(match with_language {
            true => format!("{}: {place}", words(self.project).get(language_key(container.language))),
            false => place,
        })
    }
}

/// The first line of a text, for a row.
fn first_line(text: Option<&str>) -> String {
    let Some(text) = text else { return "<null>".to_owned() };
    match text.split_once('\n') {
        Some((first, _)) => format!("{} <...>", first.trim_end_matches('\r')),
        None => text.to_owned(),
    }
}

/// A row about an entry, which is selected when the view shows it.
fn entry_row(project: &Project, view: u32, entry: u32, cells: Vec<String>) -> Result<ListRow> {
    let shown = project.parts.get::<TextViews>()?.get(view)?.active(project)? == Some(entry);
    Ok(ListRow { selected: shown, active: shown, ..ListRow::new(entry, cells) })
}

/// Shows the entry of the row that was clicked.
fn show_clicked(project: &mut Project, view: u32, selection: &ListSelection) -> Result<()> {
    let Some(entry) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
    if project.parts.get::<TextBanks>()?.find(entry).is_none() {
        return Err(AppError::not_found(words(project).get("TEXT_Result_Gone")));
    }
    TextViews::reveal_entry(project, view, entry)
}

/// New entries and changed texts as one step. The answer is how many there were of each.
fn change(
    project: &mut Project,
    view: u32,
    name: &str,
    new: Vec<NewEntry>,
    texts: Vec<(u32, Option<String>)>,
) -> Result<(usize, usize)> {
    project.take_back()?;
    let history = HistoryId { editor: "text", view };
    let counts = (new.len(), texts.len());
    let description = Description::new(name.to_owned());
    project.group(history, description, |project| {
        if let Some(action) = AddEntries::new(project, new)? {
            project.execute(history, Box::new(action.shown_in(view)))?;
        }
        if let Some(action) = SetTexts::new(project, texts)? {
            project.execute(history, Box::new(action.shown_in(view)))?;
        }
        Ok(())
    })?;
    Ok(counts)
}
