//! The user's notes on nodes, which are kept with the project in `.smithbox/Project/FX/Notes/<effect>.json` by the paths
//! of the nodes in the saved effect (`FxNotes.cs`).
//!
//! A note belongs to its node: it moves with it, and is there again when a deletion is undone. As the paths are those of
//! the saved effect, notes are written after it, or at once while it has no unsaved changes. They have no undo.

use sb_contract::{AppError, DocId, Part, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{FxEffect, FxrEffect, ItemId, ItemIds};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::templates::move_to;
use super::{nodes, text_of};
use crate::core::{open_effect, FxBank};

/// The notes of the effects that were asked for.
#[derive(Debug, Default)]
pub struct FxNotes(HashMap<DocId, Vec<EffectNotes>>);

impl Part for FxNotes {}

/// The notes of an effect and its clones. One that was read again or replaced has others, and undoing that brings these
/// back.
#[derive(Debug)]
struct EffectNotes {
    ids: ItemIds,
    texts: HashMap<ItemId, String>,
    /// They wait for a save of the effect.
    is_waiting: bool,
}

type Stored = BTreeMap<String, String>;

fn folder() -> Result<VfsPath> {
    VfsPath::new("/.smithbox/Project/FX/Notes")
}

/// The ids of the nodes by their paths.
fn by_path(effect: &FxrEffect) -> HashMap<String, ItemId> {
    let mut ids = Vec::new();
    let mut stack = vec![effect.node_ids()];
    while let Some(node) = stack.pop() {
        ids.push(node.id);
        stack.extend(node.children.iter().rev());
    }
    nodes::paths(&effect.fxr().root).into_iter().map(|(path, _)| path).zip(ids).collect()
}

fn read(project: &Project, stem: &str) -> Result<HashMap<String, Option<String>>> {
    let files = &project.parts.get::<ProjectModel>()?.files;
    let Some(data) = files.project().try_read(&folder()?.join(&format!("{stem}.json"))?)? else {
        return Ok(HashMap::new());
    };
    // `null` is a file too
    Ok(json::from_str::<Option<_>>(&json::decode(&data))?.unwrap_or_default())
}

impl FxNotes {
    fn of(&mut self, doc: DocId, effect: &FxrEffect) -> Option<&mut EffectNotes> {
        self.0.get_mut(&doc)?.iter_mut().find(|notes| notes.ids.are_of_same(effect.item_ids()))
    }
}

/// The notes of an effect, which are read when they are first asked for.
fn attach<'a>(project: &'a mut Project, doc: DocId, effect: &FxrEffect) -> Result<&'a mut EffectNotes> {
    let is_there = project.parts.get_or_default::<FxNotes>().of(doc, effect).is_some();
    if !is_there {
        let stem = project.parts.get::<FxBank>()?.entry(doc)?.stem().to_owned();
        let stored = read(project, &stem).unwrap_or_else(|error| {
            tracing::error!("{} {error}", text_of(project)("FX_Notes_Failed_Load", &[&format!("{stem}.json")]));
            HashMap::new()
        });
        let ids = by_path(effect);
        let note = |(path, text): (String, Option<String>)| {
            Some((*ids.get(&path)?, text.filter(|text| !text.trim().is_empty())?))
        };
        let texts = stored.into_iter().filter_map(note).collect();
        let notes = EffectNotes { ids: effect.item_ids().clone(), texts, is_waiting: false };
        project.parts.get_mut::<FxNotes>()?.0.entry(doc).or_default().push(notes);
    }
    let gone = || AppError::internal("The notes of an effect are gone");
    project.parts.get_mut::<FxNotes>()?.of(doc, effect).ok_or_else(gone)
}

fn open(project: &mut Project, doc: DocId) -> Result<Option<Arc<FxEffect>>> {
    Ok(Some(open_effect(project, doc)?).filter(|effect| matches!(&**effect, FxEffect::Fxr(_))))
}

/// The notes on the nodes that an effect has now. None in the older games' effects, which have no nodes.
pub fn notes(project: &mut Project, doc: DocId) -> Result<Vec<(ItemId, String)>> {
    let Some(effect) = open(project, doc)? else { return Ok(Vec::new()) };
    let FxEffect::Fxr(effect) = &*effect else { return Ok(Vec::new()) };
    let texts = &attach(project, doc, effect)?.texts;
    let mut notes: Vec<_> = texts.iter().filter(|(id, _)| effect.node(**id).is_some()).collect();
    notes.sort_unstable();
    Ok(notes.into_iter().map(|(id, text)| (*id, text.clone())).collect())
}

/// The notes that were read already, for what can't read them.
pub(crate) fn known_notes(project: &Project, doc: DocId, effect: &FxrEffect) -> HashMap<ItemId, String> {
    let notes = project.parts.get::<FxNotes>().ok().and_then(|notes| notes.0.get(&doc));
    let of_effect = notes.and_then(|notes| notes.iter().find(|notes| notes.ids.are_of_same(effect.item_ids())));
    of_effect.map(|notes| notes.texts.clone()).unwrap_or_default()
}

/// Sets the note on a node, or takes it away with an empty text.
pub fn set_note(project: &mut Project, doc: DocId, node: ItemId, note: &str) -> Result<()> {
    let effect = open_effect(project, doc)?;
    let gone = || AppError::not_found("This part of the effect isn't there any more");
    let FxEffect::Fxr(effect) = &*effect else { return Err(gone()) };
    effect.node(node).ok_or_else(gone)?;
    let is_unsaved = project.documents().is_unsaved(doc);
    let notes = attach(project, doc, effect)?;
    match note.trim() {
        "" => notes.texts.remove(&node),
        note => notes.texts.insert(node, note.to_owned()),
    };
    notes.is_waiting = true;
    if is_unsaved {
        return Ok(());
    }
    write(project, doc, effect)
}

fn write(project: &mut Project, doc: DocId, effect: &FxrEffect) -> Result<()> {
    let stem = project.parts.get::<FxBank>()?.entry(doc)?.stem().to_owned();
    let notes = attach(project, doc, effect)?;
    let stored: Stored =
        by_path(effect).into_iter().filter_map(|(path, id)| Some((path, notes.texts.get(&id)?.clone()))).collect();
    let files = &project.parts.get::<ProjectModel>()?.files;
    let (folder, name) = (folder()?, format!("{stem}.json"));
    let result = if stored.is_empty() {
        move_to(files, &folder, &name, &format!(".archive/{stem}"), ".json", true)
    } else {
        json::to_string(&stored, json::Encoder::Default)
            .and_then(|text| files.write(&folder.join(&name)?, text.as_bytes(), &WriteOptions::NO_COPIES))
    };
    if let Err(error) = result {
        let message = text_of(project)("FX_Notes_Failed_Save", &[&name]);
        return Err(AppError { message, ..error.clone().with_details(error.message) });
    }
    attach(project, doc, effect)?.is_waiting = false;
    Ok(())
}

/// Writes the notes that waited for a save of their effect. What fails is in the log, and waits for the next save.
pub(crate) fn after_save(cx: &TaskContext) -> Result<()> {
    cx.edit(|project| {
        let Ok(notes) = project.parts.get::<FxNotes>() else { return Ok(()) };
        let waiting = notes.0.iter().filter(|(_, notes)| notes.iter().any(|notes| notes.is_waiting));
        let docs: Vec<DocId> = waiting.map(|(doc, _)| *doc).collect();
        for doc in docs {
            let effect = project.parts.get::<FxBank>()?.entry(doc).ok().and_then(|entry| entry.effect().cloned());
            let Some(FxEffect::Fxr(effect)) = effect.as_deref() else { continue };
            if project.documents().is_unsaved(doc) || !attach(project, doc, effect)?.is_waiting {
                continue;
            }
            if let Err(error) = write(project, doc, effect) {
                tracing::error!("{error}: {}", error.details.as_deref().unwrap_or_default());
            }
        }
        Ok(())
    })
}
