use std::fmt;
use std::str::FromStr;

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ts_rs::TS;

use crate::{AppError, Result};

/// The game of a project. In files and on the page it is the number the C# program uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, TS)]
#[ts(type = "number")]
pub enum ProjectType {
    #[default]
    Undefined = 0,
    /// Demon's Souls
    DES = 1,
    /// Dark Souls: Prepare to Die
    DS1 = 2,
    /// Dark Souls: Remastered
    DS1R = 3,
    /// Dark Souls II: Scholar of the First Sin
    DS2S = 4,
    /// Dark Souls III
    DS3 = 5,
    /// Bloodborne
    BB = 6,
    /// Sekiro: Shadows Die Twice
    SDT = 7,
    /// Elden Ring
    ER = 8,
    /// Armored Core VI: Fires of Rubicon
    AC6 = 9,
    /// Dark Souls II
    DS2 = 10,
    /// Elden Ring: Nightreign
    NR = 15,
    /// The Duskbloods: Network Test
    #[allow(non_camel_case_types)]
    DB_NT = 16,
    /// The Duskbloods
    DB = 17,
}

impl ProjectType {
    /// Every game, in the order the C# project list shows them.
    pub const GAMES: [Self; 13] = [
        Self::DES,
        Self::DS1,
        Self::DS1R,
        Self::DS2,
        Self::DS2S,
        Self::BB,
        Self::DS3,
        Self::SDT,
        Self::ER,
        Self::NR,
        Self::AC6,
        Self::DB_NT,
        Self::DB,
    ];

    pub fn number(self) -> i32 {
        self as i32
    }

    pub fn from_number(number: i32) -> Option<Self> {
        [Self::Undefined].into_iter().chain(Self::GAMES).find(|game| game.number() == number)
    }

    /// The name of the game's folders in `Assets` and `.smithbox`, as `ProjectUtils.GetGameDirectory`.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Undefined => "NONE",
            Self::DES => "DES",
            Self::DS1 => "DS1",
            Self::DS1R => "DS1R",
            Self::DS2S => "DS2S",
            Self::DS3 => "DS3",
            Self::BB => "BB",
            Self::SDT => "SDT",
            Self::ER => "ER",
            Self::AC6 => "AC6",
            Self::DS2 => "DS2",
            Self::NR => "NR",
            Self::DB_NT => "DB_NT",
            Self::DB => "DB",
        }
    }

    /// The localization key of the game's name.
    pub fn name_key(self) -> String {
        match self {
            Self::Undefined => "PROJECT_Enum_ProjectType_Undefined".to_owned(),
            game => format!("PROJECT_Enum_ProjectType_{}", game.folder()),
        }
    }
}

impl fmt::Display for ProjectType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.folder())
    }
}

/// From the folder name.
impl FromStr for ProjectType {
    type Err = AppError;

    fn from_str(folder: &str) -> Result<Self> {
        let game = Self::GAMES.into_iter().find(|game| game.folder() == folder);
        game.ok_or_else(|| AppError::invalid(format!("\"{folder}\" is not a game")))
    }
}

impl Serialize for ProjectType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.number())
    }
}

impl<'de> Deserialize<'de> for ProjectType {
    /// An unknown number is an error, so a project of a game that only a newer program knows isn't opened or rewritten.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let number = i32::deserialize(deserializer)?;
        Self::from_number(number).ok_or_else(|| serde::de::Error::custom(format!("{number} is not a game")))
    }
}

/// A project as `Projects/{GUID}.json` in the app data folder describes it: `ProjectDescriptor.cs`, in the order that
/// writes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Descriptor {
    #[serde(deserialize_with = "or_default")]
    pub pinned_params: Vec<String>,
    #[serde(deserialize_with = "or_default")]
    pub pinned_rows: IndexMap<String, Vec<i32>>,
    #[serde(deserialize_with = "or_default")]
    pub pinned_fields: IndexMap<String, Vec<String>>,
    #[serde(deserialize_with = "or_default")]
    pub direct_merge_sources: Vec<String>,
    #[serde(deserialize_with = "or_default")]
    pub direct_merge_output_path: String,
    #[serde(rename = "ProjectGUID")]
    pub project_guid: String,
    #[serde(deserialize_with = "or_default")]
    pub project_name: String,
    #[serde(deserialize_with = "or_default")]
    pub project_path: String,
    #[serde(deserialize_with = "or_default")]
    pub data_path: String,
    pub project_type: ProjectType,
    pub imported_param_row_names: bool,
    pub auto_select: bool,
    #[serde(deserialize_with = "or_default")]
    pub folder_tag: String,
    pub enable_external_material_data: bool,
    pub enable_map_editor: bool,
    pub enable_model_editor: bool,
    pub enable_text_editor: bool,
    pub enable_param_editor: bool,
    pub enable_gparam_editor: bool,
    pub enable_material_editor: bool,
    pub enable_texture_viewer: bool,
    pub enable_file_browser: bool,
    pub enable_havok_editor: bool,
    pub enable_fx_editor: bool,
    pub enable_cutscene_editor: bool,
    pub enable_animation_editor: bool,
    pub enable_projectile_editor: bool,
    pub enable_face_gen_editor: bool,
    pub enable_behavior_editor: bool,
    pub enable_emevd_editor: bool,
    pub enable_esd_editor: bool,
    pub enable_lua_editor: bool,
    pub enable_sound_editor: bool,
    pub enable_time_act_editor: bool,
    /// Keys of a newer program, written back at the end.
    #[serde(flatten)]
    pub unknown: serde_json::Map<String, serde_json::Value>,
}

/// C# reads null into a string or list; the default is what it means.
fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(deserializer: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

impl Default for Descriptor {
    /// The C# defaults, which also stand for keys that a file doesn't have.
    fn default() -> Self {
        Self {
            pinned_params: Vec::new(),
            pinned_rows: IndexMap::new(),
            pinned_fields: IndexMap::new(),
            direct_merge_sources: Vec::new(),
            direct_merge_output_path: String::new(),
            project_guid: "00000000-0000-0000-0000-000000000000".to_owned(),
            project_name: String::new(),
            project_path: String::new(),
            data_path: String::new(),
            project_type: ProjectType::DS1,
            imported_param_row_names: false,
            auto_select: false,
            folder_tag: String::new(),
            enable_external_material_data: true,
            enable_map_editor: false,
            enable_model_editor: false,
            enable_text_editor: false,
            enable_param_editor: false,
            enable_gparam_editor: false,
            enable_material_editor: false,
            enable_texture_viewer: false,
            enable_file_browser: false,
            enable_havok_editor: false,
            enable_fx_editor: false,
            enable_cutscene_editor: false,
            enable_animation_editor: false,
            // On, so that projects from before these editors have them
            enable_projectile_editor: true,
            enable_face_gen_editor: true,
            enable_behavior_editor: false,
            enable_emevd_editor: false,
            enable_esd_editor: false,
            enable_lua_editor: false,
            enable_sound_editor: false,
            enable_time_act_editor: false,
            unknown: serde_json::Map::new(),
        }
    }
}

/// The switches by the id of their editor.
macro_rules! switches {
    ($($id:literal $field:ident)*) => {
        impl Descriptor {
            /// Whether the editor with this id is switched on. False for ids without a switch.
            pub fn is_enabled(&self, editor: &str) -> bool {
                match editor {
                    $($id => self.$field,)*
                    _ => false,
                }
            }

            /// The switch of the editor with this id, or `None` for `project`, `settings` and unknown ids.
            pub fn switch(&mut self, editor: &str) -> Option<&mut bool> {
                match editor {
                    $($id => Some(&mut self.$field),)*
                    _ => None,
                }
            }
        }
    };
}

switches! {
    "file" enable_file_browser
    "map" enable_map_editor
    "model" enable_model_editor
    "material" enable_material_editor
    "texture" enable_texture_viewer
    "fx" enable_fx_editor
    "hkx" enable_havok_editor
    "tae" enable_time_act_editor
    "cutscene" enable_cutscene_editor
    "animation" enable_animation_editor
    "behavior" enable_behavior_editor
    "param" enable_param_editor
    "projectile" enable_projectile_editor
    "facegen" enable_face_gen_editor
    "text" enable_text_editor
    "gparam" enable_gparam_editor
    "emevd" enable_emevd_editor
    "esd" enable_esd_editor
    "lua" enable_lua_editor
    "sound" enable_sound_editor
}
