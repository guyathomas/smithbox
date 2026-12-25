//! Characters of this and other projects and games, to take clips from. Their files are opened beside the project, without its
//! editors, and only read. The retargeting itself is in `sb-clip`.

mod commands;
mod preset;
mod run;
mod source;

pub use commands::*;
pub use preset::{file_skeleton_key, Preset, PresetOf};
pub(crate) use run::{map_info, mapped, MapInfo};
pub use source::{
    open_character, open_source, vanilla_games, RetargetCharacter, RetargetProject, RetargetSource, RetargetSources,
};
