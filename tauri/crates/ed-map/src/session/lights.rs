//! The lights of a map, in the BTL files beside its MSB. Those of Dark Souls II are in a binder with other light data.

use std::collections::HashSet;

use sb_assets::{Btl, Light};
use sb_containers::{read_file_with, write_file, BinderFile, Bxf4, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, Shared, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_maps::read::read_options;
use sb_project::locators::resource_name::nested_split_data_path;
use sb_project::project_model::{self, FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_settings::{Localization, Settings};

use super::banks::{MapBank, MapSource, Publish};
use super::{explained, EntityData, EntityKind, FileKind, MapSession, NewEntity, NewFile, NewNode, OpenFile, OpenMap};

/// Shows the lights of a map and saves them (`MapUniverse.LoadLights`, `SaveBTL`).
pub(super) struct LightBank;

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
                Ok(file) => files.push(new_file(entry, file.btl.lights)),
                Err(error) => tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}"),
            }
        }
        if files.is_empty() {
            return Ok(None);
        }
        Ok(Some(Box::new(move |project, map| {
            files.into_iter().try_for_each(|file| MapSession::open_file(project, map, file).map(drop))
        })))
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let options = read_options(game, &project.shared.get::<Settings>());
        let files = map.files().iter().filter(|file| due.contains(&file.doc));
        files.map(|file| pending_file(project, map, file, options)).collect()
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
    let paths = [path.clone()].into_iter().chain(data_path(&path)?).collect();
    let lights = lights_of(&project.shared, map, file);
    Ok(PendingFile::new(name, vec![file.doc], paths, move |files| {
        let write = || LightFile::read(files.files(), &path, &options, &text)?.write(files, &path, lights?);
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
            data.ok_or_else(|| failed("MAP_Data_Failed_Find_GI_File", files.fs().missing(file)))
        };
        let lights = |data: &[u8]| {
            read_file_with::<Btl>(data, options).map_err(|error| failed("MAP_Data_Failed_Read_BTL", error.into()))
        };
        let Some(data_path) = data_path(path)? else {
            let (btl, compression) = lights(&find(path)?)?;
            return Ok(Self { btl, compression, binder: None });
        };
        let binder = Bxf4::read_with(&find(path)?, &find(&data_path)?, options);
        let binder = binder.map_err(|error| failed("MAP_Data_Failed_Read_GI", error.into()))?;
        let missing = || failed("MAP_Data_Failed_Find_GI_Light_BTL_File", AppError::not_found("light.btl.dcx"));
        let file = binder.files.iter().find(|file| has_lights(file)).ok_or_else(missing)?;
        let (btl, compression) = lights(&file.bytes)?;
        Ok(Self { btl, compression, binder: Some((binder, data_path)) })
    }

    /// Writes the file with these lights. `false` when it has them already, so that a file of the game that wasn't
    /// edited doesn't get into the project.
    fn write(mut self, files: &SaveFiles, path: &VfsPath, lights: Vec<Light>) -> Result<bool> {
        let old = self.btl.to_bytes()?;
        self.btl.lights = lights;
        if self.btl.to_bytes()? == old {
            return Ok(false);
        }
        let bytes = write_file(&self.btl, self.compression)?;
        let Some((mut binder, data_path)) = self.binder else {
            files.write(path, &bytes)?;
            return Ok(true);
        };
        if let Some(file) = binder.files.iter_mut().find(|file| has_lights(file)) {
            file.bytes = bytes;
        }
        let (header, data) = binder.write()?;
        files.write_pair((path, &header), (&data_path, &data))?;
        Ok(true)
    }
}
