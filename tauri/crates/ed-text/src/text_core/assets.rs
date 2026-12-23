//! The program's own files about texts, in `Assets/FMG` (`TextData.cs`): what the FMGs are, which belong together, and the
//! templates for new entries. Problems are in the log; the editor works without them.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use sb_contract::{AppError, InFile, Part, ProjectType, Result};
use sb_project::vfs::{Text, Warning};
use sb_settings::{json, Localization};
use serde::{Deserialize, Serialize};

use super::TextFolder;

/// Beyond these the slots of a group are left out.
pub const MAX_SLOTS: usize = 10;

/// A part of the project, loaded with the texts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextAssets {
    /// `Fmg Descriptor Registry.json`
    pub descriptors: FmgDescriptors,
    /// `Text Entry Groups.json`
    pub groups: Vec<EntryGroup>,
    /// `Templates/*.json`, in the order they are shown.
    pub templates: Vec<IncrementalTemplate>,
}

impl Part for TextAssets {}

macro_rules! json {
    ($($(#[$outer:meta])* $name:ident { $($(#[$inner:meta])* $field:ident: $type:ty,)* })*) => {$(
        $(#[$outer])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        pub struct $name { $($(#[$inner])* pub $field: $type,)* }
    )*};
}

json! {
    /// What the FMGs of a game are. Dark Souls II has only these names for them.
    FmgDescriptors {
        /// The number of the game, which nothing reads.
        project_type: i32,
        #[serde(deserialize_with = "or_empty")]
        languages: Vec<LanguageDescriptor>,
        #[serde(deserialize_with = "or_empty")]
        containers: Vec<ContainerDescriptor>,
        #[serde(deserialize_with = "or_empty")]
        list: Vec<FmgDescriptor>,
    }
    FmgDescriptor {
        #[serde(rename = "ID")]
        id: i32,
        display_name: Option<String>,
        /// The name of its group, such as `Goods`.
        domain: Option<String>,
        /// Dark Souls II: the folder that the file is in, `Common`, `Blood Messages` or `Talk`.
        secondary_domain: Option<String>,
        /// `Item`; in Dark Souls II the name of the file.
        container: Option<String>,
        /// What it has of its group, such as `Title`.
        role: Option<String>,
        /// `Stock`, `DLC1`, `DLC2`.
        variant: Option<String>,
    }
    LanguageDescriptor {
        /// The folder.
        abbreviation: Option<String>,
        /// As the preferences have it.
        language: Option<String>,
        language_key: Option<String>,
    }
    ContainerDescriptor {
        full_name: Option<String>,
        simple_name: Option<String>,
        container_name: Option<String>,
        variant_name: Option<String>,
        display_name: Option<String>,
        obsolete: bool,
    }
    /// Names for a series of new entries, such as `+1` to `+10`.
    IncrementalTemplate {
        #[serde(rename = "OrderID")]
        order_id: i32,
        name: Option<String>,
        localization_key: Option<String>,
        apply_as_prefix: bool,
        amount: i32,
        #[serde(rename = "IncrementID")]
        increment_id: i32,
        #[serde(deserialize_with = "or_empty")]
        entries: Vec<Option<String>>,
    }
}

/// null is a list without anything.
fn or_empty<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(from: D) -> Result<Vec<T>, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// FMGs whose entries with the same ID are one thing in the game, such as the name, summary and description of a weapon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryGroup {
    /// Only for who reads the file.
    pub name: String,
    pub slots: Vec<GroupSlot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSlot {
    /// `Title`, `Summary`
    pub meaning: String,
    /// In the same container.
    pub fmg_id: i32,
}

impl GroupSlot {
    /// Of the entry that names the thing.
    pub fn is_title(&self) -> bool {
        self.means("Title")
    }

    /// Between groups, slots belong together by what they mean. Case doesn't count.
    pub fn means(&self, meaning: &str) -> bool {
        self.meaning.eq_ignore_ascii_case(meaning.trim())
    }

    pub fn label(&self, words: &Localization) -> String {
        let key = format!("TEXT_GroupSlot_{}", self.meaning.replace(' ', "_"));
        if words.has(&key) { words.get(&key) } else { &self.meaning }.to_owned()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
struct GroupsFile {
    #[serde(deserialize_with = "or_empty")]
    groups: Vec<Option<GroupInFile>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct GroupInFile {
    name: Option<String>,
    slots: Option<Vec<Option<SlotInFile>>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct SlotInFile {
    meaning: Option<String>,
    #[serde(rename = "FmgID")]
    fmg_id: i32,
}

impl TextAssets {
    /// `folder` is `Assets/FMG`.
    pub fn load(folder: &Path, game: ProjectType, text: &Text) -> (Self, Vec<Warning>) {
        let mut warnings = Vec::new();
        let of_game = folder.join(game.folder());
        let descriptors = read(&of_game, "FMG Descriptor Registry.json").unwrap_or_else(|(path, error)| {
            warnings.push(failed(text, "TEXT_Data_Read_FMG_Descriptors_FAIL", &path, error));
            None
        });
        let groups = read(&of_game, "Text Entry Groups.json").unwrap_or_else(|(path, error)| {
            warnings.push(failed(text, "TEXT_Data_Entry_Groups_Read_FAIL", &path, error));
            None
        });
        let groups: Option<Option<GroupsFile>> = groups;
        let groups = checked(groups.flatten().unwrap_or_default(), text, &mut warnings);
        let templates = templates(&folder.join("Templates"), text, &mut warnings);
        let descriptors: Option<Option<FmgDescriptors>> = descriptors;
        (Self { descriptors: descriptors.flatten().unwrap_or_default(), groups, templates }, warnings)
    }

    /// The group that an FMG is in.
    pub fn group_of(&self, fmg_id: i32) -> Option<&EntryGroup> {
        self.groups.iter().find(|group| group.slots.iter().any(|slot| slot.fmg_id == fmg_id))
    }

    /// Dark Souls II: what is known about a file. Several names are there twice, for blood messages and for talks.
    pub fn file_descriptor(&self, folder: TextFolder, name: &str) -> Option<&FmgDescriptor> {
        let folder = match folder {
            TextFolder::Common => "Common",
            TextFolder::BloodMessage => "Blood Messages",
            TextFolder::Talk => "Talk",
        };
        let is_it = |fmg: &&FmgDescriptor| {
            (fmg.secondary_domain.as_deref(), fmg.container.as_deref()) == (Some(folder), Some(name))
        };
        self.descriptors.list.iter().find(is_it)
    }
}

fn failed(text: &Text, key: &str, path: &Path, error: AppError) -> Warning {
    Warning { message: text(key, &[&path.display().to_string()]), error: Some(error) }
}

/// `None` when there is no such file. Its name counts in any case: C# asks for one that is spelled otherwise, which only
/// Windows finds.
fn read<T: serde::de::DeserializeOwned>(folder: &Path, name: &str) -> Result<Option<T>, (PathBuf, AppError)> {
    let path = folder.join(name);
    let Ok(entries) = fs::read_dir(folder) else { return Ok(None) };
    let is_it = |entry: &fs::DirEntry| entry.file_name().to_str().is_some_and(|other| other.eq_ignore_ascii_case(name));
    match entries.flatten().find(is_it) {
        Some(entry) => read_json(&entry.path()).map(Some).map_err(|error| (path, error)),
        None => Ok(None),
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    from_object(&json::decode(&fs::read(path).in_file(path)?))
}

/// Reads JSON that has to be an object, or null. Rust would take a list for the values of the fields.
pub(super) fn from_object<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    match text.trim_start_matches('\u{feff}').trim_start().starts_with('[') {
        true => Err(AppError::invalid("There is a list instead of an object")),
        false => json::from_str(text),
    }
}

/// Leaves out what a group can't have: slots without a meaning, an FMG twice, too many slots.
fn checked(file: GroupsFile, text: &Text, warnings: &mut Vec<Warning>) -> Vec<EntryGroup> {
    let mut groups = Vec::new();
    for GroupInFile { name, slots } in file.groups.into_iter().flatten() {
        let (name, Some(slots)) = (name.unwrap_or_default(), slots) else { continue };
        let (count, mut seen) = (slots.len(), HashSet::new());
        let slot = |SlotInFile { meaning, fmg_id }| {
            let meaning = meaning.map(|meaning| meaning.trim().to_owned()).filter(|meaning| !meaning.is_empty())?;
            seen.insert(fmg_id).then_some(GroupSlot { meaning, fmg_id })
        };
        let mut slots: Vec<_> = slots.into_iter().flatten().filter_map(slot).collect();
        let mut warn = |key, arguments: &[&str]| warnings.push(Warning { message: text(key, arguments), error: None });
        if slots.len() < count {
            warn("TEXT_Data_Entry_Groups_Invalid_Slots", &[&name, &(count - slots.len()).to_string()]);
        }
        if slots.len() > MAX_SLOTS {
            let (count, most) = (slots.len().to_string(), MAX_SLOTS.to_string());
            warn("TEXT_Data_Entry_Groups_Too_Many_Slots", &[&name, &count, &most]);
            slots.truncate(MAX_SLOTS);
        }
        if !slots.is_empty() {
            groups.push(EntryGroup { name, slots });
        }
    }
    groups
}

fn templates(folder: &Path, text: &Text, warnings: &mut Vec<Warning>) -> Vec<IncrementalTemplate> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(failed(text, "TEXT_Data_Incremental_Template_Folder_Missing", folder, error.into()));
            return Vec::new();
        }
    };
    let mut templates = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file()) {
        match read_json::<Option<IncrementalTemplate>>(&path) {
            Ok(Some(template)) => templates.push(template),
            result => {
                let error = result.err().unwrap_or_else(|| AppError::invalid("The file has only \"null\""));
                warnings.push(failed(text, "TEXT_Data_Read_Incremental_Template_FAIL", &path, error));
            }
        }
    }
    // C# leaves the order to the disk
    templates.sort_by(|a, b| (a.order_id, &a.name).cmp(&(b.order_id, &b.name)));
    templates
}
