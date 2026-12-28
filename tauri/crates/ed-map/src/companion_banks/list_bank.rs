use std::collections::HashSet;

use sb_containers::{read_file_with, write_file, BinderFile, Bnd4, Bxf4, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_maps::read::read_options;
use sb_project::locators::resource_name::nested_split_data_path;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_settings::Settings;

use super::lists::{List, ListBank, Names, Within};
use super::{failed, log};
use crate::session::{
    EntityData, EntityKind, FileKind, MapBank, MapSession, MapSource, NewFile, NewNode, OpenFile, OpenMap, Publish,
};

impl<L: List> MapBank for ListBank<L> {
    fn kind(&self) -> FileKind {
        L::KIND
    }

    fn read(&self, cx: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let game = source.model.descriptor.project_type;
        if !L::GAMES.contains(&game) {
            return Ok(None);
        }
        let map = source.map.name.as_str();
        let reading = Reading::new(game, &source.settings, source.text.clone());
        let mut files = Vec::new();
        for entry in files_of::<L>(source, game) {
            cx.check()?;
            match OnDisk::<L>::read(&source.model.files, &entry.path, map, &reading) {
                Ok(Some(file)) => files.push(new_file::<L>(entry, map, &file.file)),
                Ok(None) => {}
                Err(error) => log(&error),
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
        let text = sb_core::app_host::text(&project.shared);
        let reading = Reading::new(game, &project.shared.get::<Settings>(), text);
        let files = map.files().iter().filter(|file| due.contains(&file.doc));
        files.map(|file| pending_file::<L>(project, map, file, reading.clone())).collect()
    }
}

/// What files are read with.
#[derive(Clone)]
struct Reading {
    game: ProjectType,
    options: ReadOptions,
    text: Text,
}

impl Reading {
    fn new(game: ProjectType, settings: &Settings, text: Text) -> Self {
        Self { game, options: read_options(game, settings), text }
    }

    fn failed(&self, key: &str, name: &str, error: impl Into<AppError>) -> AppError {
        failed(&self.text, key, name, error.into())
    }
}

fn files_of<L: List>(source: &MapSource, game: ProjectType) -> Vec<&FileEntry> {
    let map = source.map.name.as_str();
    let short = match game {
        ProjectType::DS2 | ProjectType::DS2S => map.strip_prefix('m').unwrap_or(map),
        _ => map,
    };
    let start = format!("{}_", map.to_ascii_lowercase());
    let is_of_map = |entry: &&FileEntry| match L::NAMES {
        Names::Same => entry.name == map,
        Names::Starts => entry.name.to_ascii_lowercase().starts_with(&start),
        Names::Contains => entry.name.contains(short),
        Names::Any => true,
    };
    // A file that is in several archives is listed for each of them
    let mut paths = HashSet::new();
    let files = source.model.locator.list(L::FILES).iter().filter(is_of_map);
    let mut files: Vec<_> = files.filter(|entry| paths.insert(&entry.path)).collect();
    match L::NAMES {
        Names::Same => files.truncate(1),
        Names::Starts => files.sort_by_cached_key(|entry| entry.name.to_ascii_lowercase()),
        Names::Contains | Names::Any => {}
    }
    files
}

fn new_file<L: List>(entry: &FileEntry, map: &str, file: &L::File) -> NewFile {
    let node = NewNode {
        at_root: false,
        data: EntityData::File(L::node(&entry.name, map)),
        kind: EntityKind::Editor,
        children: L::objects(file),
    };
    NewFile { kind: L::KIND, path: entry.path.clone(), node: Some(node) }
}

fn pending_file<L: List>(project: &Project, map: &OpenMap, file: &OpenFile, reading: Reading) -> Result<PendingFile> {
    let (path, map_name) = (file.path.clone(), map.name().to_owned());
    let name = project.documents().key(file.doc).map_or(path.as_str(), |key| key.name()).to_owned();
    let data_path = match L::within(reading.game) {
        Some(Within::Split { .. }) => Some(data_path(&path)?),
        _ => None,
    };
    let paths = [path.clone()].into_iter().chain(data_path).collect();
    let children = file.node.map(|node| map.entity(node)).transpose()?.map_or(&[][..], |node| node.children());
    let items: Vec<_> = children.iter().filter_map(|child| L::item(map, *child)).collect();
    Ok(PendingFile::new(name, vec![file.doc], paths, move |files| {
        if write::<L>(files, &path, &map_name, items, &reading)? {
            if let Some(key) = L::SAVED {
                tracing::info!("{}", (reading.text)(key, &[map_name.as_str()]));
            }
        }
        Ok(())
    }))
}

/// Where the data is of a file that is only the header of a binder.
fn data_path(path: &VfsPath) -> Result<VfsPath> {
    VfsPath::new(&nested_split_data_path(path.as_str(), path.as_str()))
}

/// A file as it is on the disk, with what is needed to write it back.
struct OnDisk<L: List> {
    file: L::File,
    compression: DcxType,
    holder: Option<Holder>,
}

/// The file that has another one at an index.
enum Holder {
    Split { binder: Bxf4, data_path: VfsPath, index: usize },
    Shared { binder: Bnd4, compression: DcxType, index: usize },
}

impl<L: List> OnDisk<L> {
    /// Reads the file of the project, or else that of the game. `None` when the file that has it has none for the map.
    fn read(files: &ProjectFiles, path: &VfsPath, map: &str, reading: &Reading) -> Result<Option<Self>> {
        let find = |path: &VfsPath| {
            files.fs().read(path).map_err(|error| reading.failed(L::READ_FAILED, path.as_str(), error))
        };
        let read = |data: &[u8], name: &str| {
            read_file_with::<L::File>(data, &reading.options)
                .map_err(|error| reading.failed(L::READ_FAILED, name, error))
        };
        let has_end = |file: &BinderFile, end: &str| file.name.as_deref().is_some_and(|name| name.ends_with(end));
        match L::within(reading.game) {
            None => {
                let (file, compression) = read(&find(path)?, path.as_str())?;
                Ok(Some(Self { file, compression, holder: None }))
            }
            Some(Within::Split { end, read_failed, .. }) => {
                let data_path = data_path(path)?;
                let binder = Bxf4::read_with(&find(path)?, &find(&data_path)?, &reading.options);
                let binder = binder.map_err(|error| reading.failed(read_failed, path.as_str(), error))?;
                let Some(index) = binder.files.iter().position(|file| has_end(file, end)) else { return Ok(None) };
                let (file, compression) = read(&binder.files[index].bytes, path.as_str())?;
                Ok(Some(Self { file, compression, holder: Some(Holder::Split { binder, data_path, index }) }))
            }
            Some(Within::Shared { read_failed, .. }) => {
                let binder = read_file_with::<Bnd4>(&find(path)?, &reading.options);
                let (binder, packed) = binder.map_err(|error| reading.failed(read_failed, path.as_str(), error))?;
                let is_of_map = |file: &BinderFile| file.name.as_deref().is_some_and(|name| super::stem(name) == map);
                let Some(index) = binder.files.iter().position(is_of_map) else { return Ok(None) };
                let name = binder.files[index].name.clone().unwrap_or_default();
                let (file, compression) = read(&binder.files[index].bytes, &name)?;
                let holder = Holder::Shared { binder, compression: packed, index };
                Ok(Some(Self { file, compression, holder: Some(holder) }))
            }
        }
    }
}

/// Writes the entries of a map into its file. `false` when it has them already, so that a file of the game that wasn't
/// edited doesn't get into the project. The C# compares with the bytes on the disk, which can differ without an edit: the
/// games leave old data in unused places.
fn write<L: List>(
    files: &SaveFiles,
    path: &VfsPath,
    map: &str,
    items: Vec<L::Item>,
    reading: &Reading,
) -> Result<bool> {
    let write_failed = match L::within(reading.game) {
        Some(Within::Split { write_failed, .. } | Within::Shared { write_failed, .. }) => write_failed,
        None => L::WRITE_FAILED,
    };
    let write = || -> Result<bool> {
        let missing = || AppError::not_found(format!("{path} has no file for {map}"));
        let mut old = OnDisk::<L>::read(files.files(), path, map, reading)?.ok_or_else(missing)?;
        let before = old.file.to_bytes()?;
        L::fill(&mut old.file, items);
        if old.file.to_bytes()? == before {
            return Ok(false);
        }
        let bytes = write_file(&old.file, old.compression)?;
        match old.holder {
            None => files.write(path, &bytes)?,
            Some(Holder::Split { mut binder, data_path, index }) => {
                binder.files[index].bytes = bytes;
                let (header, data) = binder.write()?;
                files.write_pair((path, &header), (&data_path, &data))?;
            }
            Some(Holder::Shared { mut binder, compression, index }) => {
                binder.files[index].bytes = bytes;
                files.write(path, &write_file(&binder, compression)?)?;
            }
        }
        Ok(true)
    };
    write().map_err(|error| reading.failed(write_failed, path.as_str(), error))
}
