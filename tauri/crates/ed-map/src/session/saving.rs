//! Writes the maps to the project (`MapUniverse.SaveMap`, `SaveMSB`, `SaveAllMaps`).

use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, InFile, Project, Result, SaveReport, TaskContext};
use sb_edit::{Edit, PendingFile};
use sb_maps::meta::MapGroupsList;
use sb_maps::read::MapFile;
use sb_msb::Msb;
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::banks::{banks, guarded, WithMsb};
use super::loading::{log_duplicate_ids, MapLoads};
use super::open_map::SavedMap;
use super::snapshot::{references_to, Contents};
use super::views::emit;
use super::{FileKind, MapSession, OpenMap};
use crate::actions::{ChangedLists, UnsavedLists};
use crate::companion::Fingerprint;

/// Why the last save of a map failed (`MapContainer.SaveError`). It is kept until one works.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveError {
    pub message: String,
    pub missing: Option<MissingName>,
    /// Another number for each save that the user asked for, which the page tells the user about once. Null after an
    /// automatic one, or when the settings say not to.
    pub attempt: Option<u32>,
}

impl SaveError {
    fn new(error: &AppError, missing: Option<MissingName>) -> Self {
        Self { message: error.message.clone(), missing, attempt: None }
    }
}

/// A reference to an object that isn't there. The user can clear it or go to the object that has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MissingName {
    pub object: u32,
    /// The paths of the fields that have the name. Empty when it is that of a part's model.
    pub fields: Vec<String>,
    pub name: String,
}

/// What a save finds out while it writes, noted in the project afterwards.
#[derive(Default)]
struct Outcome {
    errors: Mutex<Vec<(DocId, SaveError)>>,
    /// Last successful Map Groups.json snapshot in this save. Failed jobs leave it untouched.
    groups: Mutex<Option<MapGroupsList>>,
    /// Unsaved files that a line in the log is for when they were written.
    announced: Mutex<Vec<Announced>>,
}

struct Announced {
    key: &'static str,
    map: String,
    docs: Vec<DocId>,
}

/// Saves the editor (`MapEditorScreen.Save`): every open map, whatever a view shows. `map/save` saves only some.
pub(super) fn save(cx: &TaskContext) -> Result<SaveReport> {
    if sb_edit::is_automatic_save() {
        let is_enabled = cx.shared().get::<Settings>().map_editor.MapEditor_Allow_Automatic_Save;
        // One that is running can write for minutes. The next automatic save has what it left
        let is_due = is_enabled && !cx.read(|project| Ok(project.is_saving()))?;
        if !is_due {
            return Ok(SaveReport::default());
        }
    }
    save_maps(cx, None)
}

/// Saves the unsaved files of these maps, or of all that are open. With `MapEditor_Allow_Unmodified_Save` it saves the
/// others too. One that fails doesn't keep the others from being saved.
pub fn save_maps(cx: &TaskContext, names: Option<&[String]>) -> Result<SaveReport> {
    let outcome = Arc::new(Outcome::default());
    let is_silent =
        sb_edit::is_automatic_save() || cx.shared().get::<Settings>().map_editor.MapEditor_IgnoreSaveExceptions;
    let mut report = sb_edit::save(cx, |project| pending_files(project, names, &outcome))?;
    if cx.shared().get::<Settings>().map_editor.MapEditor_IgnoreSaveExceptions {
        // Each is in the log, and the map list marks the map
        report.warnings.extend(report.failed.drain(..).map(|failed| format!("{}: {}", failed.name, failed.error)));
    }
    let noted = cx.uncancellable().edit(|project| note(project, &outcome, is_silent));
    // The project can have been closed since. Its files are written
    if let Err(error) = noted {
        tracing::debug!("The result of a save wasn't noted: {error}");
    }
    Ok(report)
}

fn note(project: &mut Project, outcome: &Outcome, is_silent: bool) -> Result<()> {
    let attempt = (!is_silent).then(|| project.new_id());
    for (map, error) in outcome.errors.lock().drain(..) {
        let session = project.parts.get_mut::<MapSession>()?;
        if session.map(map).is_ok() {
            session.save_errors.insert(map, SaveError { attempt, ..error });
        }
        if let Ok(view) = project.parts.get::<MapSession>()?.map(map).map(OpenMap::view) {
            emit(project, view, ViewChange::Active);
        }
    }
    let words = project.shared.get::<Localization>();
    for Announced { key, map, docs } in outcome.announced.lock().iter() {
        if docs.iter().any(|doc| !project.documents().is_unsaved(*doc)) {
            tracing::info!("{}", words.format(key, &[map]));
        }
    }
    Ok(())
}

/// The files to write, by maps in the order of the list of files.
fn pending_files(project: &Project, names: Option<&[String]>, outcome: &Arc<Outcome>) -> Result<Vec<PendingFile>> {
    let session = project.parts.get::<MapSession>()?;
    let words = project.shared.get::<Localization>();
    let is_wanted = |name: &str| names.is_none_or(|names| names.iter().any(|wanted| wanted == name));
    for (_, loading) in project.parts.get::<MapLoads>()?.running(&project.shared) {
        if names.is_some() && is_wanted(loading) {
            tracing::error!("{}", words.format("MAP_Universe_Log_Save_While_Loading", &[&loading]));
        }
    }
    let mut files = Vec::new();
    let mut connections = HashSet::new();
    for map in session.in_file_order(project)?.into_iter().filter(|map| is_wanted(map.name())) {
        files.extend(files_of(project, map, outcome, &mut connections));
    }
    if names.is_none() {
        for tool in project.shared.services::<dyn super::ToolFiles>() {
            files.extend(tool.pending(project)?);
        }
    }
    Ok(files)
}

/// A forced save is a user request. During recovery it could replace a
/// newer file with an unchanged copy from memory, including a generator param.
pub(crate) fn include_unmodified(project: &Project) -> bool {
    project.shared.get::<Settings>().map_editor.MapEditor_Allow_Unmodified_Save
        && !project.parts.get::<sb_project::vfs::ProjectFiles>().is_ok_and(|files| files.writes_redirected())
}

fn files_of(
    project: &Project,
    map: &OpenMap,
    outcome: &Arc<Outcome>,
    connections: &mut HashSet<DocId>,
) -> Vec<PendingFile> {
    let words = project.shared.get::<Localization>();
    let documents = project.documents();
    let is_always = include_unmodified(project);
    let is_due = |doc: &DocId| is_always || documents.is_unsaved(*doc);
    if !map.docs().any(|doc| is_due(&doc)) {
        tracing::info!("{}", words.format("EDITOR_Data_Skip_File_Save", &[&map.name()]));
        return Vec::new();
    }
    announce(project, map, outcome);

    let mut files = Vec::new();
    for bank in banks(&project.shared) {
        let of_kind = map.files().iter().filter(|file| file.kind == bank.kind()).map(|file| file.doc);
        // One NVC is attached to both of its tiles. Either map can save it, but Save All writes it once.
        let due: Vec<_> =
            of_kind.filter(is_due).filter(|doc| bank.kind() != FileKind::NVC || !connections.contains(doc)).collect();
        if !due.is_empty() {
            match guarded(|| bank.save(project, map, &due)) {
                Ok(pending) => files.extend(pending),
                Err(error) => files.push(PendingFile::failed(map.name(), due, error)),
            }
        }
    }
    connections.extend(map.files().iter().filter(|f| f.kind == FileKind::NVC).map(|f| f.doc));
    let lists = ChangedLists::for_save(project, map.name());
    if is_due(&map.id()) {
        files.push(msb_file(project, map, lists, outcome.clone()));
    } else if let Some(lists) = lists {
        // A light was renamed, which isn't in the MSB
        files.push(lists_file(map, map.docs().filter(is_due).collect(), lists, outcome.clone()));
    }
    files
}

/// What the project keeps about the objects of a map, when its MSB isn't written. The map stays unsaved without it.
fn lists_file(map: &OpenMap, docs: Vec<DocId>, lists: UnsavedLists, outcome: Arc<Outcome>) -> PendingFile {
    let on_saved = lists.on_saved();
    match lists.paths() {
        Ok(paths) => PendingFile::new(map.name(), docs, paths, move |files| {
            lists.write_in_batch(files.files(), &mut outcome.groups.lock())
        })
        .on_saved(on_saved),
        Err(error) => PendingFile::failed(map.name(), docs, error),
    }
}

/// Notes the unsaved nav meshes and collisions, which have one line in the log for all their files.
fn announce(project: &Project, map: &OpenMap, outcome: &Outcome) {
    use FileKind::{Collision, Edge, Navmesh, Wall, NVA, NVC, NVVA};
    let lines: [(_, &[FileKind]); 2] = [
        ("MAP_Universe_Save_Navmesh_PASS", &[NVA, NVVA, Navmesh, NVC]),
        ("MAP_Universe_Save_Collision_PASS", &[Collision, Wall, Edge]),
    ];
    for (key, kinds) in lines {
        let unsaved = map.files().iter().filter(|file| kinds.contains(&file.kind)).map(|file| file.doc);
        let docs = unsaved.filter(|doc| project.documents().is_unsaved(*doc)).collect();
        outcome.announced.lock().push(Announced { key, map: map.name().to_owned(), docs });
    }
}

/// The MSB of a map with the objects it has now, and what banks and the lists of the project write with it. Building and compressing it is done when
/// it is written.
fn msb_file(project: &Project, map: &OpenMap, lists: Option<UnsavedLists>, outcome: Arc<Outcome>) -> PendingFile {
    let doc = map.id();
    let banks = banks(&project.shared).into_iter();
    let others = banks.filter_map(|bank| guarded(|| bank.save_with_msb(project, map)).transpose());
    let lists_saved = lists.as_ref().map(UnsavedLists::on_saved);
    let lists = lists.map(|lists| with_msb(lists, outcome.clone()));
    let others = match others.chain(lists).collect::<Result<Vec<_>>>() {
        Ok(others) => others,
        Err(error) => {
            outcome.errors.lock().push((doc, SaveError::new(&error, None)));
            return PendingFile::failed(map.name(), vec![doc], error);
        }
    };
    let (path, contents) = (map.info().path.clone(), Contents::new(map));
    let saved = map.saved.clone();
    let text = sb_core::app_host::text(&project.shared);
    let docs = [doc].into_iter().chain(others.iter().flat_map(|other| other.docs.clone())).collect();
    let paths = [path.clone()].into_iter().chain(others.iter().flat_map(|other| other.paths.clone())).collect();
    let file = PendingFile::new(map.name(), docs, paths, move |files| {
        let msb = contents.to_file();
        let data = msb.as_ref().map_err(Clone::clone).and_then(MapFile::to_compressed_bytes);
        let written = data.in_file(path.as_str()).and_then(|data| {
            // A recovery copy has a separate destination. It must not replace someone
            // else's map, and it must still be possible after the live MSB changed.
            if files.files().writes_redirected() {
                return files.write_new(&path, &data);
            }
            let review = files.files().review_write(std::slice::from_ref(&path))?;
            let before = *saved.lock();
            let source = if before.in_project { files.files().project() } else { files.files().fs() };
            let current = source.try_read(&path)?;
            before.bytes.check(current.as_deref(), &text, path.as_str())?;
            files.write_reviewed(review, &[(&path, &data)])?;
            // A generator or a list can still fail below. A retry must accept our own MSB.
            *saved.lock() = SavedMap { bytes: Fingerprint::of(&data), in_project: true };
            Ok(())
        });
        let written = written.and_then(|()| others.into_iter().try_for_each(|other| (other.write)(files)));
        written.inspect_err(|error| {
            let missing = msb.ok().and_then(|msb| missing_name(&contents, &msb));
            outcome.errors.lock().push((doc, SaveError::new(error, missing)));
        })
    });
    file.on_saved(move |project| {
        if let Some(lists_saved) = lists_saved {
            lists_saved(project);
        }
        let Ok(session) = project.parts.get_mut::<MapSession>() else { return };
        session.save_errors.remove(&doc);
        let Ok(map) = session.map(doc) else { return };
        log_duplicate_ids(&project.shared, map);
        let words = project.shared.get::<Localization>();
        tracing::info!("{}", words.format("MAP_Universe_Save_Map_PASS", &[&map.name()]));
    })
}

fn with_msb(lists: UnsavedLists, outcome: Arc<Outcome>) -> Result<WithMsb> {
    let paths = lists.paths()?;
    Ok(WithMsb {
        docs: Vec::new(),
        paths,
        write: Box::new(move |files| lists.write_in_batch(files.files(), &mut outcome.groups.lock())),
    })
}

/// The first reference that keeps a map from being written.
fn missing_name(contents: &Contents, file: &MapFile) -> Option<MissingName> {
    let missing = file.missing_references().ok()?.into_iter().next()?;
    let (_, object, entry) = contents.referrer(&missing)?;
    let fields = references_to(entry.as_ref(), &missing.name).iter().map(ToString::to_string).collect();
    Some(MissingName { object, fields, name: missing.name })
}

impl MapSession {
    /// Of the last save, if it failed.
    pub fn save_error(&self, map: DocId) -> Option<&SaveError> {
        self.save_errors.get(&map)
    }
}
