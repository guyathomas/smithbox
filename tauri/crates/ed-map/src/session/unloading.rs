//! Unloads maps and closes views (`MapUniverse.RequestUnloadMaps`, `UnloadMap`, `MapViewHandler.RemoveView`).

use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, Edit};
use sb_maps::read::maps;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::banks::{banks, guarded};
use super::loading::{remove_dead, MapLoads};
use super::saving::save_maps;
use super::selection::{first_selected, show_map_of_selection};
use super::views::emit;
use super::{history, MapSession, MapViews, OpenMap};

/// What the user wants to happen to the unsaved changes of maps that are closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum UnsavedAnswer {
    Save,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum Unloaded {
    Done,
    /// Nothing happened yet: ask the user, and send the command again with the answer.
    Ask {
        title: String,
        text: String,
        /// The maps with unsaved changes. Without any the question is only whether to go on, and either answer does.
        unsaved: Vec<String>,
    },
}

/// Unloads these maps, and takes those that wait to be loaded out of the queue. Maps can be open in any view.
pub fn unload_maps(cx: &TaskContext, names: &[String], answer: Option<UnsavedAnswer>) -> Result<Unloaded> {
    unload(cx, &What::Maps(names), answer)
}

/// Unloads every map, those of the other views too, and clears the queue of this view.
pub fn unload_all(cx: &TaskContext, view: u32, answer: Option<UnsavedAnswer>) -> Result<Unloaded> {
    unload(cx, &What::All { view }, answer)
}

/// Closes a view with its maps. The last one stays open.
pub fn close_view(cx: &TaskContext, view: u32, answer: Option<UnsavedAnswer>) -> Result<Unloaded> {
    unload(cx, &What::View(view), answer)
}

enum What<'a> {
    Maps(&'a [String]),
    All { view: u32 },
    View(u32),
}

enum Attempt {
    Unloaded,
    /// Another save began after the last one was waited for.
    Saving,
    Unsaved(Vec<String>),
    NeedsConsent,
}

fn unload(cx: &TaskContext, what: &What, answer: Option<UnsavedAnswer>) -> Result<Unloaded> {
    let words = cx.shared().get::<Localization>();
    let ask = |text: String, unsaved: Vec<String>| {
        let title = words.get("MAP_Options_Dialog_Confirm").to_owned();
        Ok(Unloaded::Ask { title, text, unsaved })
    };
    let mut is_saved = false;
    loop {
        // Loading the map again has to read what is being written
        wait_for_saves(cx)?;
        match cx.edit(|project| attempt(project, what, answer))? {
            Attempt::Unloaded => return Ok(Unloaded::Done),
            Attempt::Saving => {}
            Attempt::NeedsConsent => return ask(words.get("MAP_Options_Dialog_Unload_All").to_owned(), Vec::new()),
            Attempt::Unsaved(maps) if answer.is_none() => {
                let key = match what {
                    What::View(_) => "MAP_View_Dialog_Close_Unsaved",
                    _ => "MAP_Universe_Dialog_Unload_Unsaved",
                };
                return ask(words.format(key, &[&maps.join(", ")]), maps);
            }
            Attempt::Unsaved(maps) if is_saved => {
                return Err(AppError::refused(
                    words.format("MAP_Universe_Unload_Save_Incomplete", &[&maps.join(", ")]),
                ));
            }
            Attempt::Unsaved(maps) => {
                let failed = save_maps(cx, Some(&maps))?.failed.into_iter().next();
                if let Some(failed) = failed {
                    let message = words.format("MAP_Universe_Unload_Save_Incomplete", &[&failed.name]);
                    return Err(AppError { message, ..failed.error.clone().with_details(failed.error.message) });
                }
                is_saved = true;
            }
        }
    }
}

fn attempt(project: &mut Project, what: &What, answer: Option<UnsavedAnswer>) -> Result<Attempt> {
    remove_dead(project)?;
    let words = project.shared.get::<Localization>();
    let loading = project.parts.get::<MapLoads>()?.running(&project.shared);
    if let What::View(view) = what {
        let views = project.parts.get::<MapViews>()?;
        views.get(*view)?;
        if loading.iter().any(|(loading_in, _)| loading_in == view) {
            return Err(AppError::refused(words.get("MAP_Universe_Log_Close_View_While_Loading")));
        }
    }
    if let What::Maps(names) = what {
        let refused: Vec<_> = names.iter().filter(|name| loading.iter().any(|(_, map)| map == name)).cloned().collect();
        if !refused.is_empty() {
            let message = words.format("MAP_Universe_Log_Unload_While_Loading", &[&refused.join(", ")]);
            return Err(AppError::refused(message));
        }
    }
    if project.is_saving() {
        return Ok(Attempt::Saving);
    }

    let targets = targets(project, what)?;
    let unsaved: Vec<_> =
        targets.iter().filter(|map| is_unsaved(project, map)).map(|map| map.name().to_owned()).collect();
    if !unsaved.is_empty() && answer != Some(UnsavedAnswer::Discard) {
        return Ok(Attempt::Unsaved(unsaved));
    }
    if matches!(what, What::All { .. }) && !targets.is_empty() && answer.is_none() {
        return Ok(Attempt::NeedsConsent);
    }

    let targets: Vec<_> = targets.into_iter().map(OpenMap::id).collect();
    let loads = project.parts.get_mut::<MapLoads>()?;
    match what {
        What::Maps(names) => names.iter().for_each(|name| loads.drop_queued(name)),
        What::All { view } => loads.clear_queue(*view),
        // First, as the last view can't be closed
        What::View(view) => {
            MapViews::close(project, *view)?;
            project.parts.get_mut::<MapLoads>()?.forget_view(*view);
        }
    }
    for map in targets {
        unload_map(project, map)?;
    }
    if let What::View(view) = what {
        project.forget(history(*view))?;
    }
    Ok(Attempt::Unloaded)
}

/// The maps to close, in the order of the list of files.
fn targets<'a>(project: &'a Project, what: &What) -> Result<Vec<&'a OpenMap>> {
    let session = project.parts.get::<MapSession>()?;
    Ok(match what {
        What::Maps(names) => names.iter().filter_map(|name| session.find(name)).collect(),
        _ => {
            let files = maps(project.parts.get::<ProjectModel>()?);
            let open = files.iter().filter_map(|file| session.find(&file.name));
            open.filter(|map| !matches!(what, What::View(view) if map.view() != *view)).collect()
        }
    })
}

/// Whether the MSB or another file of a map is unsaved.
pub(super) fn is_unsaved(project: &Project, map: &OpenMap) -> bool {
    let documents = project.documents();
    map.files().iter().map(|file| file.doc).chain([map.id()]).any(|doc| documents.is_unsaved(doc))
}

/// Closes a map, saved or not: its objects leave every selection, and the steps that touched it are dropped.
pub(super) fn unload_map(project: &mut Project, map: DocId) -> Result<()> {
    let open = project.parts.get::<MapSession>()?.map(map)?;
    let (name, view, objects) = (open.name().to_owned(), open.view(), open.below(open.root()));
    let objects: Vec<_> = objects.into_iter().chain(open.models().iter().copied()).collect();
    for bank in banks(&project.shared) {
        let unloaded = guarded(|| {
            bank.unload(project, map);
            Ok(())
        });
        if let Err(error) = unloaded {
            tracing::error!("{:?} of {name}: {error}", bank.kind());
        }
    }
    let first = first_selected(project, view);
    MapViews::deselect(project, &objects);
    let dropped = MapSession::close(project, map)?;
    if dropped > 0 {
        let words = project.shared.get::<Localization>();
        tracing::info!("{}", words.format("MAP_History_Unload_Dropped", &[&name, &dropped]));
    }
    // The view itself can have been closed
    if let Ok(first) = first {
        MapViews::update(project, view, |view| {
            if view.map() == Some(&name) {
                view.show_map(None);
            }
        })?;
        show_map_of_selection(project, view, first)?;
        emit(project, view, ViewChange::Active);
    }
    Ok(())
}
