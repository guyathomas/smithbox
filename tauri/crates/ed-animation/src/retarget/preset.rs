use indexmap::IndexMap;
use sb_contract::{AppError, ProjectType, Result};
use sb_io::Vector3;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::settings::json;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What was set by hand for a pair of skeletons, so that a set of clips can be retargeted in several goes. It is kept in
/// `.smithbox/Animations/Retarget/`, and the C# program uses the same files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "RetargetPreset", rename_all = "camelCase")]
#[serde(rename_all(deserialize = "camelCase", serialize = "camelCase"), default)]
pub struct Preset {
    /// The bones of the source by those of the target. Empty for a bone that is to have no pair.
    #[ts(type = "Record<string, string>")]
    pub bones: IndexMap<String, String>,
    /// Null for the one that fits the skeletons.
    pub scale: Option<f32>,
    pub root_motion: bool,
    /// Moves the bones that carry all others, in model space.
    pub master_offset: [f32; 3],
    /// Puts them at the height of the reference pose in the first frame of each clip.
    pub level_first_frame: bool,
}

impl Default for Preset {
    fn default() -> Self {
        let (bones, master_offset) = (IndexMap::new(), [0.0; 3]);
        Self { bones, scale: None, root_motion: true, master_offset, level_first_frame: false }
    }
}

/// As in the file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct PresetFile {
    bones: IndexMap<String, String>,
    scale: Option<f32>,
    root_motion: bool,
    master_offset: Vec<f32>,
    level_first_frame: bool,
    /// The C# program writes this and doesn't read it.
    #[serde(skip_deserializing)]
    offset: Empty,
}

#[derive(Default, Serialize)]
struct Empty {}

impl Default for PresetFile {
    fn default() -> Self {
        Preset::default().into()
    }
}

impl From<Preset> for PresetFile {
    fn from(preset: Preset) -> Self {
        Self {
            bones: preset.bones,
            scale: preset.scale,
            root_motion: preset.root_motion,
            master_offset: preset.master_offset.to_vec(),
            level_first_frame: preset.level_first_frame,
            offset: Empty {},
        }
    }
}

impl From<PresetFile> for Preset {
    fn from(file: PresetFile) -> Self {
        Self {
            bones: file.bones,
            scale: file.scale,
            root_motion: file.root_motion,
            master_offset: file.master_offset.try_into().unwrap_or_default(),
            level_first_frame: file.level_first_frame,
        }
    }
}

/// Which pair of skeletons a preset is for.
#[derive(Debug, Clone, Copy)]
pub enum PresetOf<'a> {
    /// The set of a character in a game.
    Character { game: ProjectType, set: &'a str },
    /// The skeleton of an imported file, by its [`file_skeleton_key`].
    File { key: &'a str },
}

impl PresetOf<'_> {
    pub fn path(&self, target_set: &str) -> Result<VfsPath> {
        let name = match self {
            Self::Character { game, set } => format!("{game}_{set}-{target_set}.json"),
            Self::File { key } => format!("File_{key}-{target_set}.json"),
        };
        if name.contains(['/', '\\', ':']) {
            return Err(AppError::invalid(format!("\"{name}\" can't be the name of a file")));
        }
        VfsPath::new("/.smithbox/Animations/Retarget")?.join(&name)
    }
}

impl Preset {
    pub fn offset(&self) -> Vector3 {
        let [x, y, z] = self.master_offset;
        Vector3 { x, y, z }
    }

    /// An empty one when there is none, or it can't be read, which is in the log.
    pub fn read(files: &ProjectFiles, words: &Localization, path: &VfsPath) -> Self {
        let read = || match files.project().try_read(path)? {
            Some(data) => json::from_str::<Option<PresetFile>>(&json::decode(&data)),
            None => Ok(None),
        };
        let file = read().unwrap_or_else(|error| {
            let message = words.format("ANIM_Retarget_Preset_Read_Failed", &[&path.as_str()]);
            tracing::error!(priority = "high", details = %error, "{message}");
            None
        });
        file.unwrap_or_default().into()
    }

    pub fn write(self, files: &ProjectFiles, words: &Localization, path: &VfsPath) -> Result<()> {
        let write = || {
            let text = json::to_string(&PresetFile::from(self), json::Encoder::Default)?;
            files.write(path, text.as_bytes(), &WriteOptions::NO_COPIES)
        };
        write().map_err(|error| {
            let message = words.format("ANIM_Retarget_Preset_Write_Failed", &[&path.as_str()]);
            AppError { message, ..error.clone().with_details(error.to_string()) }
        })
    }
}

/// Names the skeleton of an imported file by its joints, so that all files with the same one share a preset.
pub fn file_skeleton_key(joints: &[String]) -> String {
    let mut hash = 0x811C_9DC5_u32;
    for unit in joints.iter().flat_map(|name| name.encode_utf16().chain([u16::from(b'|')])) {
        hash = (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193);
    }
    let root = joints.first().map_or("none", String::as_str);
    let mut safe = String::new();
    for c in root.chars() {
        match c {
            '_' | '-' => safe.push(c),
            _ if c.is_alphanumeric() && c.len_utf16() == 1 => safe.push(c),
            // .NET looks at each half of the others
            _ => safe.extend(std::iter::repeat_n('_', c.len_utf16())),
        }
    }
    format!("{safe}_{}_{hash:08x}", joints.len())
}
