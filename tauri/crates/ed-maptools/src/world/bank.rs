//! Project-owned map information documents. Map Save All and project close must see
//! pending paint even if the world map window has been dismissed.
use super::tile::{Images, Key, Template};
use ed_map::session::{MapSession, ToolFiles};
use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, HistoryId, Part, Project, ProjectType, Result, SaveReport, TaskContext};
use sb_edit::{DocKey, Edit, PendingFile, Replaced, UnsavedRule};
use sb_project::{
    project_model::{compress_for_save, containers_game, read_options, save_compression, ProjectModel},
    vfs::VfsPath,
};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
use ts_rs::TS;

pub(super) const HISTORY: HistoryId = HistoryId { editor: "map-info", view: 0 };

pub(super) struct Entry {
    pub doc: DocId,
    pub name: String,
    path: VfsPath,
    pub template: Arc<Template>,
    pub images: Images,
    // Local pixels acknowledged by the last successful write. Paint and undo keep their own images.
    saved: Images,
}

#[derive(Default)]
pub(super) struct Bank {
    pub tiles: BTreeMap<Key, Entry>,
    pub errors: Vec<String>,
    revision: u32,
}
impl Part for Bank {}

impl Bank {
    pub fn advance(&mut self) {
        self.revision = self.revision.wrapping_add(1)
    }
    pub fn revision(&self) -> Option<Revision> {
        Some(Revision { first: self.tiles.values().next()?.doc, version: self.revision })
    }
    pub fn entry(&self, doc: DocId) -> Result<&Entry> {
        self.tiles.values().find(|e| e.doc == doc).ok_or_else(stale)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) struct Revision {
    first: DocId,
    version: u32,
}

fn stale() -> AppError {
    AppError::conflict("Map information changed. Refresh the map before editing.")
}

impl Revision {
    pub fn check(self, project: &Project) -> Result<&Bank> {
        let bank = project.parts.get::<Bank>()?;
        if bank.revision() != Some(self) {
            return Err(stale());
        }
        Ok(bank)
    }
}

pub(super) struct InfoFiles;

impl ToolFiles for InfoFiles {
    fn pending(&self, p: &Project) -> Result<Vec<PendingFile>> {
        let Ok(bank) = p.parts.get::<Bank>() else { return Ok(vec![]) };
        pending(p, bank, None)
    }
    fn close(&self, project: &mut Project) -> Result<()> {
        if let Ok(b) = project.parts.get::<Bank>() {
            let docs = b.tiles.values().map(|t| t.doc).collect::<Vec<_>>();
            project.forget(HISTORY)?;
            for doc in docs {
                project.close_doc(doc)?;
            }
            project.parts.remove::<Bank>();
        }
        project.parts.remove::<super::tiles::Sources>();
        Ok(())
    }
}

fn pending(project: &Project, bank: &Bank, only: Option<DocId>) -> Result<Vec<PendingFile>> {
    let mut files = vec![];
    let model = project.parts.get::<ProjectModel>()?;
    let game = model.descriptor.project_type;
    let settings = project.shared.get::<Settings>();
    for (&key, entry) in &bank.tiles {
        let doc = entry.doc;
        if only.is_some_and(|id| id != doc) || !project.documents().is_unsaved(doc) {
            continue;
        }
        let path = entry.path.clone();
        let template = entry.template.clone();
        let saved = entry.saved.clone();
        let images = entry.images.clone();
        let snapshot = images.clone();
        let name = entry.name.clone();
        let settings = settings.clone();
        let options = read_options(containers_game(game)?, &settings);
        let text = sb_core::app_host::text(&project.shared);
        files.push(
            PendingFile::new(path.file_name().to_owned(), vec![doc], vec![path.clone()], move |writer| {
                let review = writer.files().review_write(std::slice::from_ref(&path))?;
                let bytes = writer.files().fs().read(&path)?;
                let (fresh, pixels) = Template::read(&name, &bytes, &options)?;
                let compression = save_compression(game, &settings, fresh.compression);
                let merged = fresh.merge(&name, &template, &saved, &images, pixels)?;
                let packed = compress_for_save(merged, compression, &text)?;
                writer.write_reviewed(review, &[(&path, &packed)])
            })
            .on_saved(move |project| {
                // A stroke may have changed the live images while the file was being written.
                if let Ok(bank) = project.parts.get_mut::<Bank>() {
                    if let Some(entry) = bank.tiles.get_mut(&key).filter(|entry| entry.doc == doc) {
                        entry.saved = snapshot;
                    }
                }
            }),
        );
    }
    Ok(files)
}

#[derive(Deserialize, TS)]
pub(super) struct Save {
    revision: Revision,
    doc: Option<DocId>,
}

pub(super) fn save(cx: TaskContext, args: Save) -> Result<SaveReport> {
    sb_edit::save(&cx, |project| {
        let bank = args.revision.check(project)?;
        if let Some(doc) = args.doc {
            bank.entry(doc)?;
        }
        pending(project, bank, args.doc)
    })
}

pub(super) fn source(p: &Project) -> Result<(ProjectModel, ReadOptions)> {
    p.parts.get::<MapSession>()?;
    let model = p.parts.get::<ProjectModel>()?.clone();
    let game = model.descriptor.project_type;
    let options = read_options(containers_game(game)?, &p.shared.get::<Settings>());
    Ok((model, options))
}

pub(super) fn load(cx: TaskContext, _: ()) -> Result<()> {
    let Some((model, options)) = cx.read(|p| {
        if p.parts.contains::<Bank>() {
            return Ok(None);
        }
        source(p).map(Some)
    })?
    else {
        return Ok(());
    };
    if model.descriptor.project_type != ProjectType::ER {
        return Err(AppError::refused("The map information editor requires Elden Ring"));
    }
    let mut inputs = BTreeMap::new();
    for file in model.locator.files() {
        if file.extension.as_ref() == "mapinfotexbnd" {
            if let Some(key) = Key::parse(&file.name) {
                inputs.insert(key, file);
            }
        }
    }
    let mut data = vec![];
    let mut errors = vec![];
    for (i, (&key, file)) in inputs.iter().enumerate() {
        cx.progress(i, inputs.len())?;
        let fs = model.files.fs();
        if !fs.exists(&file.path) {
            continue;
        }
        let loaded = fs.read(&file.path).and_then(|bytes| Template::read(&file.name, &bytes, &options));
        match loaded {
            Ok((template, images)) => data.push((key, file, template, images)),
            Err(e) => errors.push(format!("{}: {}", file.path, e)),
        }
    }
    cx.edit(|project| {
        project.parts.get::<MapSession>()?;
        if project.parts.contains::<Bank>() {
            return Ok(());
        }
        let mut bank = Bank { errors, ..Bank::default() };
        for (key, file, template, images) in data {
            let doc = match project.open_doc(DocKey::new("map", file.path.as_str()), UnsavedRule::Differs) {
                Ok(doc) => doc,
                Err(error) => {
                    for entry in bank.tiles.values() {
                        project.close_doc(entry.doc)?;
                    }
                    return Err(error);
                }
            };
            bank.tiles.insert(
                key,
                Entry {
                    doc,
                    name: file.name.clone(),
                    path: file.path.clone(),
                    template: Arc::new(template),
                    saved: images.clone(),
                    images,
                },
            );
        }
        project.parts.insert(bank);
        Ok(())
    })
}

#[derive(Deserialize, TS)]
pub(super) struct Revert {
    revision: Revision,
    doc: DocId,
}

/// Saving updates a document's saved state without advancing the bank's
/// stroke revision. Reject both a write in progress and a completed save.
fn reload_guard(saving: bool, dirty: bool, before: Option<bool>) -> Result<bool> {
    if saving || before.is_some_and(|was| was != dirty) {
        return Err(stale());
    }
    Ok(dirty)
}

pub(super) fn revert(cx: TaskContext, args: Revert) -> Result<()> {
    reload_tiles(cx, args.revision, Some(args.doc))
}

pub(super) fn reload(cx: TaskContext, revision: Revision) -> Result<()> {
    reload_tiles(cx, revision, None)
}

/// Read and validate the entire requested set before discarding any strokes.
/// A failed read or a save in another view leaves every open tile in place.
fn reload_tiles(cx: TaskContext, revision: Revision, only: Option<DocId>) -> Result<()> {
    let (model, options, inputs) = cx.read(|p| {
        let bank = revision.check(p)?;
        if let Some(doc) = only {
            bank.entry(doc)?;
        }
        let mut inputs = Vec::new();
        for (&key, e) in &bank.tiles {
            if only.is_some_and(|id| id != e.doc) {
                continue;
            }
            let dirty = reload_guard(p.is_saving(), p.documents().is_unsaved(e.doc), None)?;
            inputs.push((key, e.doc, e.name.clone(), e.path.clone(), dirty));
        }
        let (model, options) = source(p)?;
        Ok((model, options, inputs))
    })?;
    let mut replacements = Vec::with_capacity(inputs.len());
    for (i, (key, doc, name, path, dirty)) in inputs.iter().enumerate() {
        cx.progress(i, inputs.len())?;
        let (template, images) = Template::read(name, &model.files.fs().read(path)?, &options)?;
        replacements.push((*key, *doc, *dirty, template, images));
    }
    cx.edit(|project| {
        let bank = revision.check(project)?;
        let mut docs = Vec::new();
        for (key, doc, dirty, _, _) in &replacements {
            if bank.tiles.get(key).is_none_or(|e| e.doc != *doc) {
                return Err(stale());
            }
            reload_guard(project.is_saving(), project.documents().is_unsaved(*doc), Some(*dirty))?;
            docs.push(*doc);
        }
        project.replace(&docs, |project| {
            let bank = project.parts.get_mut::<Bank>()?;
            for (key, _, _, template, images) in replacements {
                let tile = bank.tiles.get_mut(&key).ok_or_else(stale)?;
                tile.template = Arc::new(template);
                tile.saved = images.clone();
                tile.images = images;
            }
            bank.advance();
            Ok(Replaced::AsSaved)
        })?;
        project.forget(HISTORY)
    })
}

#[derive(Deserialize, TS)]
pub(super) struct History {
    revision: Revision,
    redo: bool,
}
pub(super) fn history(project: &mut Project, args: History) -> Result<()> {
    args.revision.check(project)?;
    if args.redo {
        project.redo(HISTORY)?;
    } else {
        project.undo(HISTORY)?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn reloading_cannot_race_saving_the_same_tile() {
    assert!(reload_guard(true, true, None).is_err());
    let before = Some(reload_guard(false, true, None).unwrap());
    assert!(reload_guard(true, true, before).is_err());
    assert!(reload_guard(false, false, before).is_err());
    assert!(reload_guard(false, true, before).is_ok());
    assert!(reload_guard(false, false, Some(false)).is_ok());
}
