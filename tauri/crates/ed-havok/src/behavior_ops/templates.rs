use std::path::PathBuf;

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::{json, Assets, Localization};

use super::edit::is_blank;
use super::state_pattern::StatePattern;
use super::template_file::read;
use crate::behavior_core::same;

/// Where a project keeps its templates. One with the name of a file of the app replaces that.
const PROJECT_FOLDER: &str = ".smithbox/Project/HAVOK/Templates";

/// Something that is often done to a behavior file, with the values that it is done with (`HavokBehaviorTemplate`).
#[derive(Debug, Clone, PartialEq)]
pub struct BehaviorTemplate {
    pub name: String,
    pub description: String,
    /// `Category` for new clips, or `State` for new states, in any case.
    pub kind: String,
    /// The behavior file that it is for, such as `c0000.hkx`. Empty for any.
    pub file: String,
    /// That of the new clips.
    pub category: TemplateNumber,
    /// What to do afterwards, with `{Category}`, `{Reference}` and `{Ids}` in it.
    pub notes: Vec<String>,

    /// The offset types of the selectors that get clips. Empty for all.
    pub offset_types: Vec<String>,
    /// The category whose clips the new ones are copies of, or -1.
    pub reference: TemplateNumber,
    pub groups: Vec<TemplateGroup>,

    /// The state machine that gets the states.
    pub state_machine: String,
    /// A regular expression for the names of the states that can be copied. Its first group is the animation id: `^Attack(\d+)$`.
    pub template_match: String,
    /// The first new animation id.
    pub id: TemplateNumber,
    pub count: TemplateNumber,
    /// From one id to the next.
    pub step: TemplateNumber,
    /// What the scripts need for each state, with `{Id}` and `{State}` in it.
    pub snippet: String,

    pub is_from_project: bool,
}

/// A number that the user chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateNumber {
    pub default: i32,
    pub min: i32,
    pub max: i32,
    /// Only for the reference: the template does nothing without one.
    pub required: bool,
}

/// Animation ids that the user can choose as a whole.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateGroup {
    pub name: String,
    pub description: String,
    /// Whether it is chosen at first.
    pub default: bool,
    pub ids: Vec<i64>,
}

impl TemplateNumber {
    const fn new(default: i32, min: i32, max: i32) -> Self {
        Self { default, min, max, required: false }
    }
}

/// What a number is that a file only has a part of. One that isn't there at all has the values of [`BehaviorTemplate::default`].
impl Default for TemplateNumber {
    fn default() -> Self {
        Self::new(0, 0, 999)
    }
}

impl Default for TemplateGroup {
    fn default() -> Self {
        Self { name: String::new(), description: String::new(), default: true, ids: Vec::new() }
    }
}

impl Default for BehaviorTemplate {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            kind: "Category".to_owned(),
            file: String::new(),
            category: TemplateNumber::default(),
            notes: Vec::new(),
            offset_types: Vec::new(),
            reference: TemplateNumber::new(-1, -1, 999),
            groups: Vec::new(),
            state_machine: String::new(),
            template_match: String::new(),
            id: TemplateNumber::new(0, 0, 999_999),
            count: TemplateNumber::new(1, 1, 100),
            step: TemplateNumber::new(1, 1, 1000),
            snippet: String::new(),
            is_from_project: false,
        }
    }
}

impl BehaviorTemplate {
    /// The folder with the templates of the app for the game of a project, and that with those of the project.
    pub fn folders(model: &ProjectModel) -> [PathBuf; 2] {
        let app = Assets::path("HAVOK/Templates").join(model.descriptor.project_type.folder());
        [app, model.files.root().join(PROJECT_FOLDER)]
    }

    /// All templates for a project, by name. The other answer says which files can't be used and why.
    pub fn load_all(model: &ProjectModel, words: &Localization) -> (Vec<Self>, Vec<String>) {
        let [app, project] = Self::folders(model);
        let mut files: IndexMap<String, (PathBuf, bool, Result<Vec<u8>>)> = IndexMap::new();
        let entries = std::fs::read_dir(&app).into_iter().flatten().flatten().filter(|entry| entry.path().is_file());
        let mut names: Vec<_> = entries.filter_map(|entry| entry.file_name().into_string().ok()).collect();
        names.sort();
        for name in names.into_iter().filter(|name| is_json(name)) {
            let path = app.join(&name);
            let data = std::fs::read(&path).map_err(AppError::from);
            files.insert(name.to_lowercase(), (path, false, data));
        }
        let mut problems = Vec::new();
        let not_read = |path: &PathBuf, reason: &str| {
            words.format("HAVOK_Templates_Error_Read", &[&path.display().to_string(), &reason])
        };
        let reader = model.files.project();
        match VfsPath::new(PROJECT_FOLDER).and_then(|folder| Ok((reader.list(&folder)?, folder))) {
            Ok((listed, folder)) => {
                for file in listed.into_iter().filter(|file| !file.is_folder && is_json(&file.name)) {
                    let data = folder.join(&file.name).and_then(|path| Ok(reader.read(&path)?.to_vec()));
                    files.insert(file.name.to_lowercase(), (project.join(&file.name), true, data));
                }
            }
            Err(error) => problems.push(not_read(&project, &error.message)),
        }

        let mut templates = Vec::new();
        for (path, is_from_project, data) in files.into_values() {
            match data.and_then(|data| read(&json::decode(&data))) {
                Ok(template) => match template.problem(&path.display().to_string(), words) {
                    Some(problem) => problems.push(problem),
                    None => templates.push(Self { is_from_project, ..template }),
                },
                Err(error) => problems.push(not_read(&path, &error.message)),
            }
        }
        templates.sort_by_cached_key(|template| template.name.to_uppercase());
        (templates, problems)
    }

    /// Whether it adds states, and not clips.
    pub fn is_state(&self) -> bool {
        same(&self.kind, "State")
    }

    /// Why the template of a file can't be used.
    fn problem(&self, path: &str, words: &Localization) -> Option<String> {
        if is_blank(&self.name) {
            return Some(words.format("HAVOK_Templates_Error_No_Name", &[&path]));
        }
        if !self.is_state() {
            let is_known = same(&self.kind, "Category");
            return (!is_known).then(|| words.format("HAVOK_Templates_Error_Kind", &[&path, &self.kind]));
        }
        if is_blank(&self.state_machine) || is_blank(&self.template_match) {
            return Some(words.format("HAVOK_Templates_Error_State_Fields", &[&path]));
        }
        let error = StatePattern::new(&self.template_match).err()?;
        Some(words.format("HAVOK_Templates_Error_Read", &[&path, &error.to_string()]))
    }
}

fn is_json(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".json")
}
