use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;

use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::{PendingFile, SaveFiles};
use sb_havok::{HavokCompendium, HavokDocument, HavokProfile};
use sb_maps::read::read_options;
use sb_project::project_model::{self, MapCollision, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_settings::Settings;

use super::archive::{data_path, list, listed_name, loose_bytes, put, read_document, Container, Reading};
use super::files::{Archive, Content, HavokFile, Layer, Place};
use super::store::HavokFiles;
use crate::companion::{Fingerprint, SavedBytes};
use crate::session::{explained, FileKind, MapBank, MapSession, MapSource, NewFile, OpenMap, Publish};

/// Lists the collision or the nav meshes of a map when it loads, and saves those that changed.
pub(super) struct HavokBank(pub FileKind);

impl MapBank for HavokBank {
    fn kind(&self) -> FileKind {
        self.0
    }

    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let archives = match self.0 {
            FileKind::Navmesh => nav_meshes(source),
            _ if source.settings.map_editor.MapEditor_ModelLoad_Collisions => collisions(source),
            _ => Vec::new(),
        };
        if archives.is_empty() {
            return Ok(None);
        }
        let kind = self.0;
        Ok(Some(Box::new(move |project, map| {
            for (layer, place, files) in archives {
                let (Place::Binder(path) | Place::Folder(path)) = &place;
                let doc = MapSession::open_file(project, map, NewFile { kind, path: path.clone(), node: None })?;
                let archive = Archive { map, kind, layer, place, files };
                project.parts.get_mut::<HavokFiles>()?.archives.insert(doc, archive);
            }
            Ok(())
        })))
    }

    fn save(&self, project: &Project, _: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let archives = &project.parts.get::<HavokFiles>()?.archives;
        // Games without Havok nav meshes have others, which aren't of this bank
        if !due.iter().any(|doc| archives.contains_key(doc)) {
            return Ok(Vec::new());
        }
        let reading = reading(project)?;
        Ok(due
            .iter()
            .filter_map(|doc| Some((*doc, archives.get(doc)?)))
            .flat_map(|(doc, archive)| pending_files(doc, archive, &reading))
            .collect())
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        if let Ok(files) = project.parts.get_mut::<HavokFiles>() {
            files.archives.retain(|_, archive| archive.map != map || archive.kind != self.0);
        }
    }
}

type Listed = (Option<Layer>, Place, Vec<HavokFile>);

fn failed(text: &Text, key: &str, name: &str, error: AppError) -> AppError {
    explained(text(key, &[name]), error)
}

fn log(error: &AppError) {
    tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
}

fn collisions(source: &MapSource) -> Vec<Listed> {
    let (map, profile) = (source.map.name.as_str(), source.model.profile);
    let folder = match profile.map_collision {
        MapCollision::None => return Vec::new(),
        MapCollision::Ds2Binders => "/model/map".to_owned(),
        _ if profile.map_area_folders => format!("/map/{}/{map}", map.get(..3).unwrap_or(map)),
        _ => format!("/map/{map}"),
    };
    if profile.map_collision == MapCollision::LooseHkx {
        return loose_files(source, &folder).into_iter().collect();
    }
    let of_layer = |layer: Layer| {
        // A map that the user named can have any name
        let path = VfsPath::new(&format!("{folder}/{}{}.hkxbhd", layer.letter(), map.get(1..)?)).ok()?;
        Some((Some(layer), Place::Binder(path.clone()), binder_files(source, FileKind::Collision, &path)?))
    };
    Layer::ALL.into_iter().filter_map(of_layer).collect()
}

fn loose_files(source: &MapSource, folder: &str) -> Option<Listed> {
    let folder = VfsPath::new(folder).ok()?;
    let listed = source.model.files.fs().list(&folder);
    let listed =
        listed.map_err(|error| log(&failed(&source.text, "MAP_Data_Failed_Read_HKXBND", &source.map.name, error)));
    let names = listed.ok()?.into_iter().filter(|file| !file.is_folder && Layer::is_loose(&file.name));
    let files: Vec<_> = names.map(|file| HavokFile::listed(&file.name, None, true)).collect();
    (!files.is_empty()).then_some((None, Place::Folder(folder), files))
}

fn nav_meshes(source: &MapSource) -> Vec<Listed> {
    let mut entries = source.model.locator.list(project_model::FileKind::HavokNavmeshes).iter();
    let Some(entry) = entries.find(|entry| entry.name == source.map.name) else { return Vec::new() };
    let files = binder_files(source, FileKind::Navmesh, &entry.path);
    files.map(|files| (None, Place::Binder(entry.path.clone()), files)).into_iter().collect()
}

/// `None` when the map has no such binder, which isn't worth a line in the log: no game has all of them for every map.
fn binder_files(source: &MapSource, kind: FileKind, path: &VfsPath) -> Option<Vec<HavokFile>> {
    let files = &source.model.files;
    let options = read_options(source.model.descriptor.project_type, &source.settings);
    let key = match kind {
        FileKind::Navmesh => "MAP_Data_Failed_Read_NVA_HKXBND",
        _ => "MAP_Data_Failed_Read_HKXBND",
    };
    let read =
        |fs| list(fs, path, kind, &options).map_err(|error| log(&failed(&source.text, key, path.as_str(), error)));
    let listed = read(files.fs()).ok()??;
    // Without a file of the project it is the game's own
    let of_game = files.project().exists(path).then(|| read(files.vanilla()).ok().flatten().unwrap_or_default());
    let of_game = of_game.map(|files| files.iter().map(|(name, _)| name.to_ascii_lowercase()).collect::<HashSet<_>>());
    let is_in_game = |name: &str| of_game.as_ref().is_none_or(|files| files.contains(&name.to_ascii_lowercase()));
    let mut seen = HashSet::new();
    let first = listed.into_iter().filter(|(name, _)| seen.insert(name.to_ascii_lowercase()));
    Some(first.map(|(name, id)| HavokFile::listed(&name, Some(id), is_in_game(&name))).collect())
}

pub(super) fn reading(project: &Project) -> Result<Reading> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let profile = HavokProfile::from_game(&format!("{game:?}"));
    let profile = profile.ok_or_else(|| AppError::unsupported("The game has no Havok files that can be read"))?;
    let options = read_options(game, &project.shared.get::<Settings>());
    Ok(Reading { profile, options, text: sb_core::app_host::text(&project.shared) })
}

// ---- Reading ----

/// Reads files of a map that nobody read yet: those with these names, or all of the kind. Gives those that can be read, in
/// their order. What can't be is in the log, once.
pub fn read_files(
    cx: &TaskContext,
    map: DocId,
    kind: FileKind,
    names: Option<&[String]>,
) -> Result<Vec<(String, Arc<HavokDocument>)>> {
    let is_wanted = |file: &HavokFile| names.is_none_or(|names| names.iter().any(|name| file.is_named(name)));
    read(cx, map, kind, &is_wanted, false)?;
    cx.read(|project| {
        project.parts.get::<MapSession>()?.map(map)?;
        let files = project.parts.get::<HavokFiles>()?.of(map, kind).filter(|file| is_wanted(file));
        Ok(files.filter_map(|file| Some((file.name().to_owned(), file.document()?.clone()))).collect())
    })
}

/// Reads what isn't in memory. With `keep_broken` that includes the bytes of files that can't be read as Havok.
pub(super) fn read(
    cx: &TaskContext,
    map: DocId,
    kind: FileKind,
    is_wanted: &dyn Fn(&HavokFile) -> bool,
    keep_broken: bool,
) -> Result<()> {
    let (reading, files, missing) = cx.read(|project| {
        project.parts.get::<MapSession>()?.map(map)?;
        let is_missing = |file: &&HavokFile| {
            matches!(file.content, Content::Stored) && (keep_broken || !file.is_broken) && is_wanted(file)
        };
        let of = |(doc, archive): (_, &Archive)| {
            let names: Vec<_> = archive.files.iter().filter(is_missing).map(|file| file.name().to_owned()).collect();
            (!names.is_empty()).then(|| (doc, archive.place.clone(), names))
        };
        let missing: Vec<_> =
            project.parts.get::<HavokFiles>()?.archives(map, kind).into_iter().filter_map(of).collect();
        // Without anything to read, a game that has no Havok files is no error
        let reading = (!missing.is_empty()).then(|| reading(project)).transpose()?;
        Ok((reading, project.parts.get::<ProjectModel>()?.files.clone(), missing))
    })?;
    let Some(reading) = reading else { return Ok(()) };
    for (doc, place, names) in missing {
        cx.check()?;
        let found = match read_place(&files, &place, kind, &names, &reading) {
            Ok(found) => found,
            Err(error) => {
                log(&error);
                names.iter().map(|name| (name.clone(), None)).collect()
            }
        };
        let found = parsed(cx, kind, found, &reading)?;
        cx.edit(|project| {
            // The map can have been closed since
            let Some(archive) = project.parts.get_mut::<HavokFiles>()?.archives.get_mut(&doc) else { return Ok(()) };
            for (name, loaded) in found {
                let Some(file) = archive.find_mut(&name) else { continue };
                file.is_broken = !matches!(loaded, Some(Loaded { content: Content::Document(_), .. }));
                if let (Content::Stored, Some(Loaded { content, fingerprint })) =
                    (&file.content, loaded.filter(|_| keep_broken || !file.is_broken))
                {
                    *file.disk.lock() = fingerprint;
                    (file.content, file.saved) = (content.clone(), content);
                }
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// The bytes of files with the compendium of their binder.
struct Found {
    files: Vec<(String, Option<Vec<u8>>)>,
    compendium: Option<Arc<HavokCompendium>>,
}

impl FromIterator<(String, Option<Vec<u8>>)> for Found {
    fn from_iter<I: IntoIterator<Item = (String, Option<Vec<u8>>)>>(files: I) -> Self {
        Self { files: files.into_iter().collect(), compendium: None }
    }
}

fn read_place(
    files: &ProjectFiles,
    place: &Place,
    kind: FileKind,
    names: &[String],
    reading: &Reading,
) -> Result<Found> {
    let path = match place {
        Place::Folder(folder) => {
            let read = |name: &String| files.fs().try_read(&loose_path(folder, name)?);
            return names.iter().map(|name| Ok((name.clone(), read(name)?.map(|data| data.to_vec())))).collect();
        }
        Place::Binder(path) => path,
    };
    let (read_key, find_key) = match kind {
        FileKind::Navmesh => ("MAP_Data_Failed_Read_NVA_HKXBND", "MAP_Data_Failed_Find_NVA_HKXBND"),
        _ => ("MAP_Data_Failed_Read_HKXBND", "MAP_Data_Failed_Find_HKXBND"),
    };
    let explain = |key: &str, error| failed(&reading.text, key, path.as_str(), error);
    let container = Container::read(files.fs(), path, &reading.options).map_err(|error| explain(read_key, error))?;
    let mut container = container.ok_or_else(|| explain(find_key, files.fs().missing(path)))?;
    let compendium = container.compendium(reading).map_err(|error| explain(read_key, error))?;
    let mut take = |name: &String| {
        let mut files = container.files_mut().iter_mut();
        let of_name = |file: &&mut sb_containers::BinderFile| {
            let listed = file.name.as_deref().and_then(|name| listed_name(kind, name));
            listed.is_some_and(|listed| listed.eq_ignore_ascii_case(name))
        };
        files.find(of_name).map(|file| std::mem::take(&mut file.bytes))
    };
    Ok(Found { files: names.iter().map(|name| (name.clone(), take(name))).collect(), compendium })
}

pub(super) fn loose_path(folder: &VfsPath, name: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("{folder}/{name}"))
}

struct Loaded {
    content: Content,
    fingerprint: Fingerprint,
}

/// Reads files on all processors, as they don't depend on each other. `Raw` for one that isn't a Havok file.
fn parsed(cx: &TaskContext, kind: FileKind, found: Found, reading: &Reading) -> Result<Vec<(String, Option<Loaded>)>> {
    let Found { files, compendium } = found;
    let key = match kind {
        FileKind::Navmesh => "MAP_Data_Failed_Read_NVA_HKX",
        _ => "MAP_Data_Failed_Read_HKX",
    };
    let parse = |(name, data): &(String, Option<Vec<u8>>)| {
        let data = data.as_ref()?;
        let content = match read_document(data, reading, compendium.as_ref()) {
            Ok(document) => Content::Document(Arc::new(document)),
            Err(error) => {
                log(&failed(&reading.text, key, name, error));
                Content::Raw(data.as_slice().into())
            }
        };
        Some(Loaded { content, fingerprint: Fingerprint::of(data) })
    };
    let next = AtomicUsize::new(0);
    let count = thread::available_parallelism().map_or(1, NonZeroUsize::get).min(files.len());
    let work = || {
        let mut done = Vec::new();
        while cx.check().is_ok() {
            let index = next.fetch_add(1, Relaxed);
            let Some(file) = files.get(index) else { break };
            done.push((index, file.0.clone(), parse(file)));
        }
        done
    };
    let mut results: Vec<_> = thread::scope(|scope| {
        let threads: Vec<_> = (0..count).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap_or_default()).collect()
    });
    cx.check()?;
    results.sort_by_key(|(index, ..)| *index);
    Ok(results.into_iter().map(|(_, name, content)| (name, content)).collect())
}

/// A collision of a layer to make a new one from: the first on the disk that `accept` takes (`ReadTemplateDocument`). It
/// refers to the types of its binder, as a new file in it has to.
pub fn read_template(
    cx: &TaskContext,
    map: DocId,
    layer: Layer,
    accept: impl Fn(&HavokDocument) -> bool,
) -> Result<Option<HavokDocument>> {
    let kind = FileKind::Collision;
    let (reading, files, places) = cx.read(|project| {
        project.parts.get::<MapSession>()?.map(map)?;
        let archives = project.parts.get::<HavokFiles>()?.archives(map, kind);
        let of_layer = |archive: &Archive| {
            let is_stored = |file: &&HavokFile| !matches!(file.saved, Content::Absent) && !file.is_broken;
            let files = archive.files.iter().filter(is_stored).map(|file| file.name().to_owned());
            files.filter(|name| Layer::of(name) == Some(layer)).collect::<Vec<_>>()
        };
        let is_layer = |archive: &Archive| archive.layer.is_none_or(|own| own == layer);
        let archives = archives.into_iter().filter(|(_, archive)| is_layer(archive));
        let places: Vec<_> = archives.map(|(_, archive)| (archive.place.clone(), of_layer(archive))).collect();
        Ok((reading(project)?, project.parts.get::<ProjectModel>()?.files.clone(), places))
    })?;
    for (place, names) in places {
        let found = read_place(&files, &place, kind, &names, &reading)?;
        for (_, data) in &found.files {
            cx.check()?;
            // Any that can be read will do
            let document = data.as_ref().map(|data| read_document(data, &reading, found.compendium.as_ref()));
            if let Some(document) = document.and_then(Result::ok).filter(|document| accept(document)) {
                return Ok(Some(document));
            }
        }
    }
    Ok(None)
}

// ---- Saving ----

/// A file that isn't on the disk as it is here.
struct Changed {
    name: String,
    id: Option<i32>,
    content: Content,
    disk: SavedBytes,
}

/// The files that were written, by their place among those that changed, with their IDs.
type Written = Vec<(usize, Option<i32>)>;

/// Loose files share a document but are published independently. Give each
/// success its own saved snapshot even if another write in the folder fails.
fn pending_files(doc: DocId, archive: &Archive, reading: &Reading) -> Vec<PendingFile> {
    let changed = archive.files.iter().filter(|file| file.is_unsaved());
    let changed: Vec<_> = changed
        .map(|file| Changed {
            name: file.name().to_owned(),
            id: file.id,
            content: file.content.clone(),
            disk: file.disk.clone(),
        })
        .collect();
    if matches!(archive.place, Place::Folder(_)) && !changed.is_empty() {
        return changed.into_iter().map(|file| pending_file(doc, archive, reading, vec![file])).collect();
    }
    vec![pending_file(doc, archive, reading, changed)]
}

fn pending_file(doc: DocId, archive: &Archive, reading: &Reading, changed: Vec<Changed>) -> PendingFile {
    let (place, kind, reading) = (archive.place.clone(), archive.kind, reading.clone());
    let paths: Vec<_> = match &place {
        Place::Binder(path) => [path.clone()].into_iter().chain(data_path(path)).collect(),
        Place::Folder(folder) => changed.iter().filter_map(|file| loose_path(folder, &file.name).ok()).collect(),
    };
    let (Place::Binder(path) | Place::Folder(path)) = &place;
    let name = paths.first().unwrap_or(path).as_str().to_owned();
    if changed.is_empty() {
        // Edits that were taken back one by one, for example. It counts as saved
        return PendingFile::new(name, vec![doc], Vec::new(), |_| Ok(()));
    }
    let changed = Arc::new(changed);
    let written: Arc<Mutex<Written>> = Arc::default();
    let (to_write, result) = (changed.clone(), written.clone());
    let file = PendingFile::new(name, vec![doc], paths, move |files| {
        *result.lock() = match &place {
            Place::Binder(path) => write_binder(files, path, kind, &to_write, &reading)?,
            Place::Folder(folder) => write_loose(files, folder, &to_write, &reading)?,
        };
        Ok(())
    });
    file.on_saved(move |project| {
        let Ok(files) = project.parts.get_mut::<HavokFiles>() else { return };
        let Some(archive) = files.archives.get_mut(&doc) else { return };
        for (index, id) in written.lock().drain(..) {
            let Changed { name, content, .. } = &changed[index];
            if let Some(file) = archive.find_mut(name) {
                file.saved = content.clone();
                // One that was removed gets its ID again when it comes back
                file.id = id.or(file.id);
            }
        }
    })
}

/// Puts the files into the binder as it is now, since another editor can have saved into it. Nothing is written when one of
/// them can't be.
fn write_binder(
    files: &SaveFiles,
    path: &VfsPath,
    kind: FileKind,
    changed: &[Changed],
    reading: &Reading,
) -> Result<Written> {
    let (binder_key, file_key) = match kind {
        FileKind::Navmesh => ("MAP_Data_Failed_Write_NVA_HKXBND", "MAP_Data_Failed_Serialize_NVA_HKX"),
        _ => ("MAP_Data_Failed_Write_HKXBND", "MAP_Data_Failed_Serialize_HKX"),
    };
    let explain = |error| failed(&reading.text, binder_key, path.as_str(), error);
    let paths: Vec<_> = [path.clone()].into_iter().chain(data_path(path)).collect();
    let review = files.files().review_write(&paths).map_err(explain)?;
    let fs = files.files().fs();
    let container = Container::read(fs, path, &reading.options).map_err(explain)?;
    let mut container = container.ok_or_else(|| explain(fs.missing(path)))?;
    let mut written = Vec::with_capacity(changed.len());
    let mut published = Vec::with_capacity(changed.len());
    for (index, file) in changed.iter().enumerate() {
        let (id, fingerprint) =
            put(&mut container, kind, &file.name, file.id, &file.content, *file.disk.lock(), reading)
                .map_err(|error| failed(&reading.text, file_key, &file.name, error))?;
        published.push(fingerprint);
        written.push((index, id));
    }
    if kind == FileKind::Navmesh {
        container.files_mut().sort_by_key(|file| file.id);
    }
    container.write(files, review, path, &reading.text).map_err(explain)?;
    for (file, fingerprint) in changed.iter().zip(published) {
        *file.disk.lock() = fingerprint;
    }
    Ok(written)
}

fn write_loose(files: &SaveFiles, folder: &VfsPath, changed: &[Changed], reading: &Reading) -> Result<Written> {
    let mut written = Vec::with_capacity(changed.len());
    for (index, Changed { name, content, disk, .. }) in changed.iter().enumerate() {
        let write = || {
            let path = loose_path(folder, name)?;
            let expected = *disk.lock();
            let review = files.files().review_write(std::slice::from_ref(&path))?;
            let bytes = files.files().fs().try_read(&path)?;
            expected.check(bytes.as_deref(), &reading.text, path.as_str())?;
            match loose_bytes(content, reading)? {
                Some(data) => {
                    if expected.is_missing() {
                        files.write_new(&path, &data)?;
                    } else if bytes.as_deref() != Some(data.as_slice()) {
                        files.write_reviewed(review, &[(&path, &data)])?;
                    }
                    *disk.lock() = Fingerprint::of(&data);
                }
                None => {
                    if files.remove_reviewed(review, &path)?.is_some() {
                        *disk.lock() = Fingerprint::default();
                    }
                }
            }
            Ok(())
        };
        write().map_err(|error| failed(&reading.text, "MAP_Data_Failed_Serialize_HKX", name, error))?;
        written.push((index, None));
    }
    Ok(written)
}

/// Whether nav meshes of the game are Havok files (`HavokNavmeshBank.CanUse`).
pub(super) fn has_havok_nav_meshes(model: &ProjectModel) -> bool {
    model.profile.navmesh == project_model::MapNavmesh::NvmHktBnd
        && model.descriptor.project_type != ProjectType::Undefined
}
