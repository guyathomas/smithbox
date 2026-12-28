//! The lights of a map, in the BTL files beside its MSB. Those of Dark Souls II are in a binder with other light data.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_assets::{Btl, Light};
use sb_containers::{read_file_with, write_file, BinderFile, Bxf4, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Result, Shared, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_maps::read::read_options;
use sb_project::locators::resource_name::nested_split_data_path;
use sb_project::project_model::{self, FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath, WriteReview};
use sb_settings::{Localization, Settings};

use super::banks::{MapBank, MapSource, Publish};
use super::{explained, EntityData, EntityKind, FileKind, MapSession, NewEntity, NewFile, NewNode, OpenFile, OpenMap};
use crate::companion::Fingerprint;

/// Shows the lights of a map and saves them (`MapUniverse.LoadLights`, `SaveBTL`).
pub(super) struct LightBank;

/// Track the BTL member so atlases and probes can be saved independently.
struct Source {
    bytes: Fingerprint,
    member: Option<(i32, String)>,
    in_project: bool,
    /// Only needed to distinguish an identical game fallback from a different GI binder.
    pair: Option<[Fingerprint; 2]>,
}

impl Source {
    fn accepts(&self, current: &Self, recovery: bool) -> bool {
        if self.member != current.member {
            return false;
        }
        if self.in_project && !current.in_project {
            // Never recreate a deleted project file. A separate recovery copy can use a complete,
            // byte-identical fallback, including the atlas and probes in a split binder.
            return recovery && self.bytes == current.bytes && self.pair == current.pair;
        }
        recovery || self.bytes == current.bytes
    }
}

#[derive(Default)]
struct Opened(HashMap<DocId, Arc<Mutex<Source>>>);
impl Part for Opened {}

impl MapBank for LightBank {
    fn kind(&self) -> FileKind {
        FileKind::BTL
    }

    fn read(&self, cx: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let options = read_options(source.model.descriptor.project_type, &source.settings);
        let mut files = Vec::new();
        for entry in light_files(source) {
            cx.check()?;
            match LightFile::read(&source.model.files, &entry.path, &options, &source.text) {
                Ok(file) => files.push((new_file(entry, file.btl.lights), file.source)),
                Err(error) => tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}"),
            }
        }
        if files.is_empty() {
            return Ok(None);
        }
        Ok(Some(Box::new(move |project, map| {
            for (file, source) in files {
                let doc = MapSession::open_file(project, map, file)?;
                project.parts.get_or_default::<Opened>().0.insert(doc, Arc::new(Mutex::new(source)));
            }
            Ok(())
        })))
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let options = read_options(game, &project.shared.get::<Settings>());
        let files = map.files().iter().filter(|file| due.contains(&file.doc));
        files.map(|file| pending_file(project, map, file, options)).collect()
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        let Ok(map) = project.parts.get::<MapSession>().and_then(|session| session.map(map)) else { return };
        let docs: Vec<_> = map.files().iter().filter(|f| f.kind == FileKind::BTL).map(|f| f.doc).collect();
        if let Ok(opened) = project.parts.get_mut::<Opened>() {
            for doc in docs {
                opened.0.remove(&doc);
            }
        }
    }
}

/// GPARAM previews read the same BTL files without adding any map documents.
pub(crate) fn preview_lights(cx: &TaskContext, source: &MapSource) -> Result<Vec<Light>> {
    let options = read_options(source.model.descriptor.project_type, &source.settings);
    let mut lights = Vec::new();
    for entry in light_files(source) {
        cx.check()?;
        match LightFile::read(&source.model.files, &entry.path, &options, &source.text) {
            Ok(file) => lights.extend(file.btl.lights),
            Err(error) => tracing::warn!(path = %entry.path, "Skipping BTL in map preview: {error}"),
        }
    }
    Ok(lights)
}

/// The files whose name has that of the map in it. Those of Dark Souls II have it without the `m`.
fn light_files(source: &MapSource) -> Vec<&FileEntry> {
    let is_ds2 = matches!(source.model.descriptor.project_type, ProjectType::DS2 | ProjectType::DS2S);
    let (kind, name) = match is_ds2 {
        true => (project_model::FileKind::Ds2Lights, source.map.name.strip_prefix('m').unwrap_or(&source.map.name)),
        false => (project_model::FileKind::Lights, source.map.name.as_str()),
    };
    // A file that is in several archives is listed for each of them
    let mut paths = HashSet::new();
    let files = source.model.locator.list(kind).iter().filter(|entry| entry.name.contains(name));
    files.filter(|entry| paths.insert(&entry.path)).collect()
}

fn new_file(entry: &FileEntry, lights: Vec<Light>) -> NewFile {
    let light = |light| NewEntity { kind: EntityKind::Light, data: EntityData::object(light), children: Vec::new() };
    let node = NewNode {
        at_root: false,
        data: EntityData::File(entry.name.clone()),
        kind: EntityKind::Editor,
        children: lights.into_iter().map(light).collect(),
    };
    NewFile { kind: FileKind::BTL, path: entry.path.clone(), node: Some(node) }
}

/// The lights under the node of a file (`MapContainer.SerializeBtlLights`).
///
/// In Dark Souls II the C# writes the lights of all files of the map into each of them.
fn lights_of(shared: &Shared, map: &OpenMap, file: &OpenFile) -> Result<Vec<Light>> {
    let Some(node) = file.node else { return Ok(Vec::new()) };
    let light = |id: &u32| {
        let not_a_light = || {
            let words = shared.get::<Localization>();
            AppError::invalid(words.format("MAP_Data_BTL_Seralize_FAIL", &[&map.name_of(*id).into_owned()]))
        };
        map.entity(*id)?.data().downcast_ref::<Light>().cloned().ok_or_else(not_a_light)
    };
    map.entity(node)?.children().iter().map(light).collect()
}

fn pending_file(project: &Project, map: &OpenMap, file: &OpenFile, options: ReadOptions) -> Result<PendingFile> {
    let text = sb_core::app_host::text(&project.shared);
    let path = file.path.clone();
    let name = project.documents().key(file.doc).map_or(path.as_str(), |key| key.name()).to_owned();
    let paths: Vec<_> = [path.clone()].into_iter().chain(data_path(&path)?).collect();
    let saved = project
        .parts
        .get::<Opened>()?
        .0
        .get(&file.doc)
        .cloned()
        .ok_or_else(|| AppError::internal("Missing BTL source"))?;
    let lights = lights_of(&project.shared, map, file);
    Ok(PendingFile::new(name, vec![file.doc], paths.clone(), move |files| {
        let write = || {
            let review = files.files().review_write(&paths)?;
            let recovery = files.files().writes_redirected();
            // Recovery files overlay the live project for reads. Even one existing half could
            // combine two unrelated binders or replace an earlier recovery attempt.
            if recovery && !review.is_vacant() {
                return Err(Fingerprint::changed(&text, path.as_str()));
            }
            let current = LightFile::read(files.files(), &path, &options, &text)?;
            if !saved.lock().accepts(&current.source, recovery) {
                return Err(Fingerprint::changed(&text, path.as_str()));
            }
            let Some(source) = current.write(files, &path, lights?, review, &text)? else { return Ok(false) };
            if !recovery {
                *saved.lock() = source;
            }
            Ok(true)
        };
        let is_written =
            write().map_err(|error| explained(text("MAP_Universe_Save_BTL_FAIL", &[path.as_str()]), error))?;
        if is_written {
            tracing::info!("{}", text("MAP_Universe_Save_BTL_PASS", &[path.as_str()]));
        }
        Ok(())
    }))
}

/// Where the data is of a file that is only the header of a binder.
fn data_path(path: &VfsPath) -> Result<Option<VfsPath>> {
    let is_header = path.has_extension(".gibhd");
    is_header.then(|| VfsPath::new(&nested_split_data_path(path.as_str(), path.as_str()))).transpose()
}

/// Lights as they are on the disk, with what is needed to write them back.
struct LightFile {
    btl: Btl,
    compression: DcxType,
    source: Source,
    /// The binder that has them, with the path of its data.
    binder: Option<(Bxf4, VfsPath)>,
}

/// Whether a file in a binder of Dark Souls II is that with the lights. The first one counts.
fn has_lights(file: &BinderFile) -> bool {
    file.name.as_deref().is_some_and(|name| name.ends_with("light.btl.dcx"))
}

impl LightFile {
    /// Reads the file of the project, or else that of the game (`MapUniverse.ReadBTL`).
    fn read(files: &ProjectFiles, path: &VfsPath, options: &ReadOptions, text: &Text) -> Result<Self> {
        let failed = |key: &str, error: AppError| explained(text(key, &[path.as_str()]), error);
        let find = |file: &VfsPath| {
            let data = files.fs().try_read(file).map_err(|error| failed("MAP_Data_Failed_Read_GI", error))?;
            data.map(|data| (data, files.project().exists(file)))
                .ok_or_else(|| failed("MAP_Data_Failed_Find_GI_File", files.fs().missing(file)))
        };
        let lights = |data: &[u8]| {
            read_file_with::<Btl>(data, options).map_err(|error| failed("MAP_Data_Failed_Read_BTL", error.into()))
        };
        let Some(data_path) = data_path(path)? else {
            let (data, in_project) = find(path)?;
            let (btl, compression) = lights(&data)?;
            let source = Source { bytes: Fingerprint::of(&data), member: None, in_project, pair: None };
            return Ok(Self { btl, compression, source, binder: None });
        };
        let [(header, in_project), (data, data_in_project)] = files.read_pair(path, &data_path, find)?;
        if in_project != data_in_project {
            return Err(Fingerprint::changed(text, path.as_str()));
        }
        let binder = Bxf4::read_with(&header, &data, options);
        let binder = binder.map_err(|error| failed("MAP_Data_Failed_Read_GI", error.into()))?;
        let missing = || failed("MAP_Data_Failed_Find_GI_Light_BTL_File", AppError::not_found("light.btl.dcx"));
        let file = binder.files.iter().find(|file| has_lights(file)).ok_or_else(missing)?;
        let (btl, compression) = lights(&file.bytes)?;
        let member = file.name.clone().map(|name| (file.id, name));
        let pair = Some([Fingerprint::of(&header), Fingerprint::of(&data)]);
        let source = Source { bytes: Fingerprint::of(&file.bytes), member, in_project, pair };
        Ok(Self { btl, compression, source, binder: Some((binder, data_path)) })
    }

    /// Writes the file with these lights. `None` when it has them already, so that a file of the game that wasn't
    /// edited doesn't get into the project.
    fn write(
        mut self,
        files: &SaveFiles,
        path: &VfsPath,
        lights: Vec<Light>,
        review: WriteReview,
        text: &Text,
    ) -> Result<Option<Source>> {
        let old = self.btl.to_bytes()?;
        self.btl.lights = lights;
        if self.btl.to_bytes()? == old {
            return Ok(None);
        }
        let bytes = write_file(&self.btl, self.compression)?;
        self.source.bytes = Fingerprint::of(&bytes);
        if let Some((mut binder, data_path)) = self.binder {
            let mut matches = binder.files.iter_mut().filter(|file| has_lights(file));
            let file = matches
                .next()
                .filter(|_| matches.next().is_none())
                .ok_or_else(|| Fingerprint::changed(text, path.as_str()))?;
            file.bytes = bytes;
            let (header, data) = binder.write()?;
            files.write_reviewed(review, &[(path, &header), (&data_path, &data)])?;
            self.source.pair = Some([Fingerprint::of(&header), Fingerprint::of(&data)]);
        } else {
            files.write_reviewed(review, &[(path, &bytes)])?;
        }
        self.source.in_project = true;
        Ok(Some(self.source))
    }
}
