//! Clips to FBX files and back (`Editors/Animation Editor/Tools/AnimationFbxTool.cs`).
//!
//! - [`interchange`]: skeletons and clips as FBX files have them, and takes as clips.
//! - [`mesh`]: the model of a character, skinned to its skeleton.
//! - `export` and `import`: the commands. The file that takes are imported from stays open as a part of the project.

mod export;
mod import;
pub mod interchange;
pub mod mesh;

use std::path::Path;

use sb_contract::Registry;
use sb_fbx::interchange::InterchangeHandedness;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    export::register(r);
    import::register(r);
}

/// How the space of the game is mirrored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "FbxHandedness")]
enum Handedness {
    /// As Blender's importers of models have it.
    FlipZ,
    /// As DSAnimStudio has it.
    FlipX,
}

impl From<Handedness> for InterchangeHandedness {
    fn from(handedness: Handedness) -> Self {
        match handedness {
            Handedness::FlipZ => Self::FlipZ,
            Handedness::FlipX => Self::FlipX,
        }
    }
}

/// What was done, in words.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "FbxReport")]
struct Report {
    text: String,
    /// Not everything was.
    warns: bool,
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_owned(), |name| name.to_string_lossy().into_owned())
}
