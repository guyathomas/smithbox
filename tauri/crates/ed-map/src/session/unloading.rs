//! Unloads maps and closes views (`MapUniverse.RequestUnloadMaps`, `UnloadMap`, `MapViewHandler.RemoveView`).

use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, Edit};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::banks::{banks, guarded};
use super::loading::{remove_dead, MapLoads};
use super::saving::save_maps;
use super::selection::{first_selected, show_map_of_selection};
use super::views::emit;
use super::{explained, history, MapSession, MapViews, OpenMap};
use crate::actions::ChangedLists;
use crate::check_search::forget_vanilla;
use crate::param_links::forget_treasures;
use crate::placement_rules::forget_map;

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
    // What the save that the user wanted ended with
    let mut saved: Option<Result<()>> = None;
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
            Attempt::Unsaved(maps) => {
                if let Some(saved) = saved {
                    let message = words.format("MAP_Universe_Unload_Save_Incomplete", &[&maps.join(", ")]);
                    return Err(match saved {
                        Ok(()) => AppError::refused(message),
                        Err(error) => explained(message, error),
                    });
                }
                let failed = save_maps(cx, Some(&maps))?.failed.into_iter().next();
                saved = Some(failed.map_or(Ok(()), |failed| Err(failed.error)));
            }
        }
    }
}

fn attempt(project: &mut Project, what: &What, answer: Option<UnsavedAnswer>) -> Result<Attempt> {
    remove_dead(project)?;
    let words = project.shared.get::<Localization>();
    let loading = project.parts.get::<MapLoads>()?.running(&project.shared);
    if let What::View(view) = what {
        project.parts.get::<MapViews>()?.check_close(*view)?;
        // Of any view, as nothing can be edited meanwhile
        if !loading.is_empty() {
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
    let changed = loads.drop_queued(|loaded_in, map| match what {
        What::Maps(names) => names.iter().any(|name| name == map),
        What::All { view } | What::View(view) => loaded_in == *view,
    });
    changed.into_iter().for_each(|view| emit(project, view, ViewChange::Active));
    for map in targets {
        unload_map(project, map)?;
    }
    if let What::View(view) = what {
        MapViews::close(project, *view)?;
        project.forget(history(*view))?;
    }
    Ok(Attempt::Unloaded)
}

/// The maps to close, each once.
fn targets<'a>(project: &'a Project, what: &What) -> Result<Vec<&'a OpenMap>> {
    let session = project.parts.get::<MapSession>()?;
    Ok(match what {
        What::Maps(names) => session.find_all(names.iter().map(String::as_str)),
        What::All { .. } => session.in_file_order(project)?,
        What::View(view) => session.in_file_order(project)?.into_iter().filter(|map| map.view() == *view).collect(),
    })
}

/// Whether the MSB or another file of a map is unsaved.
fn is_unsaved(project: &Project, map: &OpenMap) -> bool {
    map.docs().any(|doc| project.documents().is_unsaved(doc))
}

/// Closes a map, saved or not: its objects leave every selection, and the steps that touched it are dropped. Community
/// names and groups that weren't saved with it are again what they were.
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
    ChangedLists::take_back(project, &name);
    let first = first_selected(project, view)?;
    MapViews::deselect(project, &objects);
    let dropped = MapSession::close(project, map)?;
    forget_map(project, &name);
    forget_treasures(project);
    forget_vanilla(project, map);
    if dropped > 0 {
        let words = project.shared.get::<Localization>();
        tracing::info!("{}", words.format("MAP_History_Unload_Dropped", &[&name, &dropped]));
    }
    MapViews::update(project, view, |view| {
        if view.map() == Some(&name) {
            view.show_map(None);
        }
    })?;
    show_map_of_selection(project, view, first)?;
    emit(project, view, ViewChange::Active);
    Ok(())
}
