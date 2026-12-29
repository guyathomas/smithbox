use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::services::open_maps::MapSnapshot;
use sb_contract::services::OpenMaps;
use sb_contract::{AppError, InFile, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{FileSystem, Text, WriteOptions, WriteReview};
use sb_settings::Settings;

use super::{read_options, MapFile, MapInfo};

/// Reads a map as it is saved, from the project if it has the file and else from the game. For errors in the user's
/// language, use a [`MapReader`].
pub fn read_map(project: &ProjectModel, map: &MapInfo, options: &ReadOptions) -> Result<MapFile> {
    read(project, project.files.fs(), map, options).map_err(|failure| failure.error)
}

/// Reads the map of the game, without the changes of the project.
pub fn read_vanilla_map(project: &ProjectModel, map: &MapInfo, options: &ReadOptions) -> Result<MapFile> {
    read(project, project.files.vanilla(), map, options).map_err(|failure| failure.error)
}

/// The map as the Map Editor has it open, or `None`. A task asks for it while it can use the project, and reads it
/// later with [`MapReader::read_open_or_saved`].
pub fn open_map(project: &Project, name: &str) -> Option<Arc<MapSnapshot>> {
    project.shared.service::<dyn OpenMaps>()?.read(project, name)
}

/// Reads the maps of a project with the user's settings and gives errors in their language (`MapWrapper.Load`). A task
/// can take it along.
#[derive(Clone)]
pub struct MapReader {
    project: ProjectModel,
    options: ReadOptions,
    text: Text,
}

impl MapReader {
    pub fn new(project: &ProjectModel, settings: &Settings, text: &Text) -> Self {
        let options = read_options(project.descriptor.project_type, settings);
        Self { project: project.clone(), options, text: text.clone() }
    }

    /// The map as it is saved, from the project if it has the file and else from the game.
    pub fn read(&self, map: &MapInfo) -> Result<MapFile> {
        self.read_with_source(map).map(|(file, _)| file)
    }

    /// Returns the exact bytes that were parsed, including any DCX wrapper. A second read
    /// at the end of a long load could pick up another program's changes instead.
    pub fn read_with_source(&self, map: &MapInfo) -> Result<(MapFile, Arc<[u8]>)> {
        let data = self.explained(map, source(self.project.files.fs(), map))?;
        let file = self.explained(map, parse(&self.project, map, &data, &self.options))?;
        Ok((file, data))
    }

    /// The map of the game, without the changes of the project.
    pub fn read_vanilla(&self, map: &MapInfo) -> Result<MapFile> {
        self.explained(map, read(&self.project, self.project.files.vanilla(), map, &self.options))
    }

    /// The map with its unsaved edits if it is open (see [`open_map`]), and else as it is saved.
    pub fn read_open_or_saved(&self, map: &MapInfo, open: Option<&MapSnapshot>) -> Result<MapFile> {
        match open {
            Some(open) => self.explained(map, parse(&self.project, map, &open.bytes, &self.options)),
            None => self.read(map),
        }
    }

    fn explained<T>(&self, map: &MapInfo, result: Result<T, Failure>) -> Result<T> {
        result.map_err(|Failure { key, error }| {
            let message = (self.text)(key, &[map.path.as_str()]);
            let reason = error.message.clone();
            AppError { message, ..error.with_details(reason) }
        })
    }
}

/// Why a map can't be read.
struct Failure {
    /// Of the text that says it.
    key: &'static str,
    error: AppError,
}

fn read(
    project: &ProjectModel,
    files: &dyn FileSystem,
    map: &MapInfo,
    options: &ReadOptions,
) -> Result<MapFile, Failure> {
    parse(project, map, &source(files, map)?, options)
}

fn source(files: &dyn FileSystem, map: &MapInfo) -> Result<Arc<[u8]>, Failure> {
    let data = files.try_read(&map.path).map_err(|error| Failure { key: "MAP_Data_Failed_Read_VPS", error })?;
    let missing = || Failure { key: "MAP_Data_Failed_Find_VPS", error: files.missing(&map.path) };
    data.ok_or_else(missing)
}

fn parse(project: &ProjectModel, map: &MapInfo, data: &[u8], options: &ReadOptions) -> Result<MapFile, Failure> {
    let read = MapFile::read(project.descriptor.project_type, data, options).in_file(map.path.as_str());
    read.map_err(|error| Failure { key: "MAP_Data_Failed_Read_MSB", error })
}

/// Saves an edited map that isn't open in the Map Editor (`MsbDirectWriter`): brings its models up to date and writes
/// it to the project, compressed as the game has it. When it fails, the file is as it was; `edited` may have its models
/// changed.
///
/// A part whose model can't be told from its name is an error that names both.
pub fn write_map(project: &ProjectModel, map: &MapInfo, edited: &mut MapFile, options: &WriteOptions) -> Result<()> {
    let review = project.files.review_write(std::slice::from_ref(&map.path))?;
    write_reviewed_map(project, map, edited, options, review)
}

/// A direct edit also guards the time taken to read, parse and change the map.
pub(crate) fn write_reviewed_map(
    project: &ProjectModel,
    map: &MapInfo,
    edited: &mut MapFile,
    options: &WriteOptions,
    review: WriteReview,
) -> Result<()> {
    edited.rebuild_models(&map.name);
    let data = edited.to_compressed_bytes().in_file(map.path.as_str())?;
    project.files.write_reviewed(review, &[(&map.path, &data)], options)
}
