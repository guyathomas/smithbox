use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};
use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::{json, Assets, Localization};
use serde::Deserialize;
use serde_json::Value;

use super::edit::is_blank;
use crate::behavior_core::same;

/// Where a project keeps its templates. One with the name of a file of the app replaces that.
const PROJECT_FOLDER: &str = ".smithbox/Project/HAVOK/Templates";

/// Something that is often done to a behavior file, with the values that it is done with (`HavokBehaviorTemplate`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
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
    #[serde(rename = "offsettypes")]
    pub offset_types: Vec<String>,
    /// The category whose clips the new ones are copies of, or -1.
    pub reference: TemplateNumber,
    pub groups: Vec<TemplateGroup>,

    /// The state machine that gets the states.
    #[serde(rename = "statemachine")]
    pub state_machine: String,
    /// A regular expression for the names of the states that can be copied. Its first group is the animation id: `^Attack(\d+)$`.
    #[serde(rename = "templatematch")]
    pub template_match: String,
    /// The first new animation id.
    pub id: TemplateNumber,
    pub count: TemplateNumber,
    /// From one id to the next.
    pub step: TemplateNumber,
    /// What the scripts need for each state, with `{Id}` and `{State}` in it.
    pub snippet: String,

    #[serde(skip)]
    pub is_from_project: bool,
}

/// A number that the user chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TemplateNumber {
    pub default: i32,
    pub min: i32,
    pub max: i32,
    /// Only for the reference: the template does nothing without one.
    pub required: bool,
}

/// Animation ids that the user can choose as a whole.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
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
        let error = Regex::new(&self.template_match).err()?;
        Some(words.format("HAVOK_Templates_Error_Read", &[&path, &error.to_string()]))
    }
}

fn is_json(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".json")
}

/// Reads a file as `System.Text.Json` does with the options of the app: comments, commas behind the last element, and keys in any
/// case. What isn't known is skipped, and a null for nothing is nothing.
fn read(text: &str) -> Result<BehaviorTemplate> {
    static COMMENTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""(?:[^"\\]|\\.)*"|(//[^\r\n]*|/\*[\s\S]*?\*/)"#).expect("a pattern"));
    // Not one behind the opening bracket, which is wrong
    static COMMAS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""(?:[^"\\]|\\.)*"|[\[{]\s*,|,(\s*[\]}])"#).expect("a pattern"));
    let text = COMMENTS.replace_all(text, |found: &Captures<str>| match found.get(1) {
        Some(_) => Cow::Borrowed(" "),
        None => Cow::Owned(found[0].to_owned()),
    });
    let text = COMMAS.replace_all(&text, |found: &Captures<str>| {
        found.get(1).unwrap_or(found.get(0).expect("a match")).as_str().to_owned()
    });
    let value = match json::from_str(&text)? {
        // The app says that there is no name then
        Value::Null => return Ok(BehaviorTemplate::default()),
        value => plain(value),
    };
    // Serde takes a list for them as well, with the values in the order of the fields
    let numbers = ["category", "reference", "id", "count", "step"].map(|key| &value[key]);
    let mut objects = value["groups"].as_array().into_iter().flatten().chain(numbers).chain([&value]);
    if objects.any(Value::is_array) {
        return Err(AppError::invalid("It has a list where an object has to be"));
    }
    Ok(BehaviorTemplate::deserialize(&value)?)
}

/// The same with keys in lower case and without those that have a null, but for those where C# takes none.
fn plain(value: Value) -> Value {
    const NEVER_NULL: [&str; 5] = ["kind", "default", "min", "max", "required"];
    match value {
        Value::Object(members) => {
            let members = members.into_iter().map(|(key, value)| (key.to_ascii_lowercase(), plain(value)));
            members.filter(|(key, value)| !value.is_null() || NEVER_NULL.contains(&&**key)).collect()
        }
        Value::Array(items) => items.into_iter().map(plain).collect(),
        value => value,
    }
}
