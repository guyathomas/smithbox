use sb_containers::{DcxType, Game, ReadOptions};
use sb_contract::ProjectType;
use sb_project::project_model::{AliasType, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;

/// One of the map files of a project or its game.
#[derive(Debug, Clone, PartialEq)]
pub struct MapInfo {
    /// The name of the file, such as `m10_00_00_00`.
    pub name: String,
    /// What the user knows the map as. Can be empty.
    pub alias: String,
    pub path: VfsPath,
}

impl MapInfo {
    fn new(project: &ProjectModel, file: &FileEntry) -> Self {
        Self { name: file.name.clone(), alias: map_alias(project, &file.name).to_owned(), path: file.path.clone() }
    }
}

/// The maps of a project in the order of its list of files.
pub fn maps(project: &ProjectModel) -> Vec<MapInfo> {
    files(project).iter().map(|file| MapInfo::new(project, file)).collect()
}

/// The first map with a name, in the same case.
pub fn find_map(project: &ProjectModel, name: &str) -> Option<MapInfo> {
    files(project).iter().find(|file| file.name == name).map(|file| MapInfo::new(project, file))
}

/// The names of the maps that the Map Editor can go to (`GetFullMapList`): none while the project has it turned off.
pub fn map_names(project: &ProjectModel) -> Vec<&str> {
    let files = if project.descriptor.enable_map_editor { files(project) } else { &[] };
    files.iter().map(|file| file.name.as_str()).collect()
}

fn files(project: &ProjectModel) -> &[FileEntry] {
    project.locator.list(FileKind::Maps)
}

/// Empty without an alias.
pub fn map_alias<'a>(project: &'a ProjectModel, name: &str) -> &'a str {
    project.aliases.name(AliasType::MapNames, name).unwrap_or_default()
}

/// How strictly the user wants files to be read.
pub fn read_options(game: ProjectType, settings: &Settings) -> ReadOptions {
    let game = match game {
        ProjectType::DS1 => Some(Game::Ds1),
        ProjectType::DS1R => Some(Game::Ds1r),
        ProjectType::DS2 => Some(Game::Ds2),
        ProjectType::DS2S => Some(Game::Ds2s),
        ProjectType::BB => Some(Game::Bb),
        ProjectType::DS3 => Some(Game::Ds3),
        ProjectType::SDT => Some(Game::Sdt),
        ProjectType::ER => Some(Game::Er),
        // The C# has no compression to try for the others
        _ => None,
    };
    let game = game.filter(|_| settings.program.System_Apply_DCX_Heuristic);
    ReadOptions {
        ignore_asserts: settings.program.System_Ignore_Read_Asserts,
        dcx_fallback: game.and_then(DcxType::fallback_for),
    }
}
