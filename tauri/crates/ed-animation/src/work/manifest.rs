use sb_clip::editable::{ClipImportSource, ImportMissingBones, ImportRootMotion};
use sb_contract::Result;
use sb_fbx::interchange::InterchangeHandedness;
use sb_settings::settings::json;
use serde::{Deserialize, Serialize};

/// `Work.json`: which clips have work and which are deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Manifest {
    pub version: i32,
    pub clips: Vec<ManifestClip>,
    /// Those that the anibnds still have.
    pub deleted: Vec<String>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self { version: 1, clips: Vec::new(), deleted: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ManifestClip {
    pub name: String,
    /// The clip that a new one was made from, or empty.
    pub template: Option<String>,
    /// Whether the anibnd has the work as it is.
    pub exported: bool,
    pub import: Option<ManifestImport>,
}

/// Where the frames of a clip were imported from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ManifestImport {
    pub path: Option<String>,
    pub take: Option<String>,
    pub handedness: Option<String>,
    pub root_motion: Option<String>,
    pub missing_bones: Option<String>,
    pub retarget: bool,
    pub root_node: Option<String>,
    pub root_bone: Option<String>,
}

impl Manifest {
    /// `None` for a file that only says `null`.
    pub fn read(text: &str) -> Result<Option<Self>> {
        json::from_str(text)
    }

    pub fn write(&self) -> Result<String> {
        json::to_string(self, json::Encoder::Default)
    }
}

impl ManifestImport {
    pub fn of(source: &ClipImportSource) -> Self {
        let name = |name: &str| Some(name.to_owned());
        Self {
            path: Some(source.path.clone()),
            take: Some(source.take.clone()),
            handedness: name(handedness_name(source.handedness)),
            root_motion: name(root_motion_name(source.root_motion)),
            missing_bones: name(missing_bones_name(source.missing_bones)),
            retarget: source.retarget,
            root_node: source.root_node.clone(),
            root_bone: source.root_bone.clone(),
        }
    }

    /// `None` without a path. What isn't known is as in a new import.
    pub fn source(&self) -> Option<ClipImportSource> {
        use {ImportMissingBones as Bones, ImportRootMotion as Motion, InterchangeHandedness as Handedness};
        Some(ClipImportSource {
            path: self.path.clone().filter(|path| !path.is_empty())?,
            take: self.take.clone().unwrap_or_default(),
            handedness: named([Handedness::FlipZ, Handedness::FlipX], handedness_name, &self.handedness),
            root_motion: named(
                [Motion::FromNode, Motion::FromBone, Motion::Keep, Motion::None],
                root_motion_name,
                &self.root_motion,
            ),
            missing_bones: named([Bones::KeepClip, Bones::RestPose], missing_bones_name, &self.missing_bones),
            retarget: self.retarget,
            root_node: self.root_node.clone(),
            root_bone: self.root_bone.clone(),
        })
    }
}

fn named<T: Copy + Default, const N: usize>(all: [T; N], name: fn(T) -> &'static str, text: &Option<String>) -> T {
    all.into_iter().find(|value| Some(name(*value)) == text.as_deref()).unwrap_or_default()
}

fn handedness_name(value: InterchangeHandedness) -> &'static str {
    match value {
        InterchangeHandedness::FlipZ => "FlipZ",
        InterchangeHandedness::FlipX => "FlipX",
    }
}

fn root_motion_name(value: ImportRootMotion) -> &'static str {
    match value {
        ImportRootMotion::FromNode => "FromNode",
        ImportRootMotion::FromBone => "FromBone",
        ImportRootMotion::Keep => "Keep",
        ImportRootMotion::None => "None",
    }
}

fn missing_bones_name(value: ImportMissingBones) -> &'static str {
    match value {
        ImportMissingBones::KeepClip => "KeepClip",
        ImportMissingBones::RestPose => "RestPose",
    }
}
