//! The form a project is made and changed with: the checks of `ProjectConfigureMenu.cs`, and what it changes.

use std::path::{Component, Path, PathBuf};

use sb_contract::editor::EDITOR_IDS;
use sb_contract::{Descriptor, ProjectType};
use sb_io::encoding::to_lower_invariant;
use sb_settings::settings::ProjectSettings;
use serde::Serialize;
use ts_rs::TS;

use super::{names, steam};

/// For a new project: no game yet, and every editor on.
pub fn new_descriptor() -> Descriptor {
    let mut descriptor = Descriptor { project_type: ProjectType::Undefined, ..Descriptor::default() };
    enable_all_editors(&mut descriptor, true);
    descriptor
}

/// Switches all editors on or off.
pub fn enable_all_editors(descriptor: &mut Descriptor, enabled: bool) {
    for id in EDITOR_IDS {
        if let Some(switch) = descriptor.switch(id) {
            *switch = enabled;
        }
    }
}

/// Copies what the form edits. The game stays, as do the id, pins and whatever other editors keep in the descriptor.
pub fn apply_configuration(descriptor: &mut Descriptor, edited: &Descriptor) {
    descriptor.project_name = edited.project_name.trim().to_owned();
    descriptor.project_path = edited.project_path.clone();
    descriptor.data_path = edited.data_path.clone();
    descriptor.folder_tag = edited.folder_tag.clone();
    descriptor.enable_external_material_data = edited.enable_external_material_data;
    for id in EDITOR_IDS {
        if let Some(switch) = descriptor.switch(id) {
            *switch = edited.is_enabled(id);
        }
    }
}

/// Whether [`apply_configuration`] would change nothing.
pub fn has_same_configuration(descriptor: &Descriptor, edited: &Descriptor) -> bool {
    let mut applied = descriptor.clone();
    apply_configuration(&mut applied, edited);
    applied == *descriptor
}

/// What the user has entered so far.
#[derive(Debug, Clone, Copy)]
pub struct Draft<'a> {
    pub descriptor: &'a Descriptor,
    /// Not one that is being changed. An empty name is allowed then: the folder's is taken.
    pub is_new: bool,
    /// The project list. The project itself may be in it.
    pub others: &'a [Descriptor],
}

/// In the order the form is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum Field {
    Game,
    DataPath,
    Name,
    ProjectPath,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub field: Field,
    /// Probably a mistake, but allowed. Anything else keeps the form from being applied.
    pub is_warning: bool,
    /// Of the localized message.
    pub key: &'static str,
    pub arguments: Vec<String>,
}

/// What is wrong, errors first. Looks at the disk.
pub fn validate(draft: &Draft) -> Vec<Problem> {
    let descriptor = draft.descriptor;
    let (data, project) = (Path::new(&descriptor.data_path), Path::new(&descriptor.project_path));
    let mut problems = Vec::new();
    let mut error = |field, key| problems.push(Problem { field, is_warning: false, key, arguments: Vec::new() });

    if descriptor.project_type == ProjectType::Undefined {
        error(Field::Game, "PROJECT_Field_Type_Missing");
    }
    let (has_data, has_project) = (is_folder(data), is_folder(project));
    if descriptor.data_path.trim().is_empty() {
        error(Field::DataPath, "PROJECT_Field_Data_Path_Missing");
    } else if !has_data {
        error(Field::DataPath, "PROJECT_Field_Data_Path_Not_Found");
    }
    if !draft.is_new && descriptor.project_name.trim().is_empty() {
        error(Field::Name, "PROJECT_Field_Name_Missing_Edit");
    } else if effective_name(descriptor).is_empty() {
        error(Field::Name, "PROJECT_Field_Name_Missing");
    }
    if descriptor.project_path.trim().is_empty() {
        error(Field::ProjectPath, "PROJECT_Field_Project_Path_Missing");
    } else if !has_project {
        error(Field::ProjectPath, "PROJECT_Field_Project_Path_Not_Found");
    }

    let mut warn = |field, key, arguments| problems.push(Problem { field, is_warning: true, key, arguments });
    if let Some(program) = steam::game_program(descriptor.project_type).filter(|_| has_data) {
        if !data.join(program).is_file() {
            let arguments = vec![program.to_owned()];
            warn(Field::DataPath, "PROJECT_Configuration_Warning_Missing_Game_Executable", arguments);
        }
    }
    if has_data && has_project {
        if is_inside(project, data) {
            warn(Field::ProjectPath, "PROJECT_Configuration_Warning_Project_In_Data_Dir", Vec::new());
        }
        let path = comparable(project);
        let is_other = |other: &&Descriptor| {
            other.project_guid != descriptor.project_guid && !other.project_path.trim().is_empty()
        };
        let mut others = draft.others.iter().filter(is_other);
        if let Some(other) = others.find(|other| comparable(Path::new(&other.project_path)) == path) {
            let arguments = vec![other.project_name.clone()];
            warn(Field::ProjectPath, "PROJECT_Configuration_Warning_Duplicate_Project_Path", arguments);
        }
    }
    problems
}

fn is_folder(path: &Path) -> bool {
    !path.as_os_str().is_empty() && path.is_dir()
}

/// The name the project gets: what was entered, or else the name of its folder.
pub fn effective_name(descriptor: &Descriptor) -> String {
    let name = descriptor.project_name.trim();
    let folder = Path::new(&descriptor.project_path);
    if name.is_empty() && is_folder(folder) {
        return folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    }
    name.to_owned()
}

/// The folder to offer for a new project: one with its name in the default mod folder. `None` without a name or that folder.
pub fn new_project_folder(name: &str, settings: &ProjectSettings) -> Option<PathBuf> {
    let (name, root) = (name.trim(), Path::new(&settings.Project_Default_Mod_Directory));
    let name = names::to_file_name(name);
    // C# would take "..", which is the folder above
    let is_name = !name.trim_matches(['.', ' ']).is_empty();
    (is_name && is_folder(root)).then(|| root.join(name))
}

/// Whether a path is a folder or in it.
pub(super) fn is_inside(path: &Path, folder: &Path) -> bool {
    // Also through links
    let real = |path: &Path| path.canonicalize().ok().map(|path| PathBuf::from(comparable(&path)));
    let through_links = real(path).zip(real(folder)).is_some_and(|(path, folder)| path.starts_with(folder));
    through_links || Path::new(&comparable(path)).starts_with(comparable(folder))
}

/// Complete, without `..`, and in lower case.
fn comparable(path: &Path) -> String {
    let mut clean = PathBuf::new();
    for component in std::path::absolute(path).unwrap_or_else(|_| path.to_owned()).components() {
        match component {
            Component::ParentDir => drop(clean.pop()),
            Component::CurDir => {}
            other => clean.push(other),
        }
    }
    to_lower_invariant(&clean.to_string_lossy())
}
