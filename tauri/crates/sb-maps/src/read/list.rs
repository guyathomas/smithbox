use sb_containers::ReadOptions;
use sb_contract::{AppError, InFile, Result};
use sb_project::project_model::{AliasType, FileKind, ProjectModel};
use sb_project::vfs::{FileSystem, VfsPath};

use super::MapFile;

/// One of the map files of a project or its game.
#[derive(Debug, Clone, PartialEq)]
pub struct MapInfo {
    /// The name of the file, such as `m10_00_00_00`.
    pub name: String,
    /// What the user knows the map as. Can be empty.
    pub alias: String,
    pub path: VfsPath,
}

/// The maps of a project in the order of its list of files.
pub fn maps(project: &ProjectModel) -> Vec<MapInfo> {
    let info = |file: &sb_project::project_model::FileEntry| MapInfo {
        name: file.name.clone(),
        alias: map_alias(project, &file.name).to_owned(),
        path: file.path.clone(),
    };
    project.locator.list(FileKind::Maps).iter().map(info).collect()
}

/// The first map with a name.
pub fn find_map(project: &ProjectModel, name: &str) -> Option<MapInfo> {
    let file = project.locator.list(FileKind::Maps).iter().find(|file| file.name == name)?;
    Some(MapInfo { name: file.name.clone(), alias: map_alias(project, name).to_owned(), path: file.path.clone() })
}

/// Empty without an alias.
pub fn map_alias<'a>(project: &'a ProjectModel, name: &str) -> &'a str {
    project.aliases.name(AliasType::MapNames, name).unwrap_or_default()
}

/// Reads a map as it is saved, from the project if it has the file and else from the game.
pub fn read_map(project: &ProjectModel, map: &MapInfo, options: &ReadOptions) -> Result<MapFile> {
    read_map_from(project, project.files.fs(), map, options)
}

/// Reads the map of the game, without the changes of the project.
pub fn read_vanilla_map(project: &ProjectModel, map: &MapInfo, options: &ReadOptions) -> Result<MapFile> {
    read_map_from(project, project.files.vanilla(), map, options)
}

fn read_map_from(
    project: &ProjectModel,
    files: &dyn FileSystem,
    map: &MapInfo,
    options: &ReadOptions,
) -> Result<MapFile> {
    let data = files.try_read(&map.path)?;
    let data = data.ok_or_else(|| AppError::not_found(format!("{} doesn't exist", map.path.as_str())))?;
    MapFile::read(project.descriptor.project_type, &data, options).in_file(map.path.as_str())
}
