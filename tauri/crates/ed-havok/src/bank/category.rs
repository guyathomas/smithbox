use std::fmt;
use std::str::FromStr;

use sb_contract::AppError;
use sb_project::project_model::{FileEntry, FileKind, Locator};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What the lists of Havok files are divided into (`HavokCategoryMode`). The spellings are in commands and in the names of
/// alias files.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum Category {
    Animation,
    Behavior,
    Character,
    Map_Collision,
    Asset_Collision,
    Navmesh,
    Cutscene,
    Part_Collidable,
    Rumble,
}

impl Category {
    pub const ALL: [Self; 9] = [
        Self::Animation,
        Self::Behavior,
        Self::Character,
        Self::Map_Collision,
        Self::Asset_Collision,
        Self::Navmesh,
        Self::Cutscene,
        Self::Part_Collidable,
        Self::Rumble,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Animation => "Animation",
            Self::Behavior => "Behavior",
            Self::Character => "Character",
            Self::Map_Collision => "Map_Collision",
            Self::Asset_Collision => "Asset_Collision",
            Self::Navmesh => "Navmesh",
            Self::Cutscene => "Cutscene",
            Self::Part_Collidable => "Part_Collidable",
            Self::Rumble => "Rumble",
        }
    }

    /// The editor that has the category. The Havok Editor has all but the behaviors.
    pub fn editor(self) -> &'static str {
        match self {
            Self::Behavior => super::BEHAVIOR,
            _ => super::HAVOK,
        }
    }

    fn kind(self) -> FileKind {
        match self {
            Self::Animation => FileKind::HavokAnimations,
            Self::Behavior => FileKind::HavokBehaviors,
            Self::Character => FileKind::HavokCharacters,
            Self::Map_Collision => FileKind::HavokCollisions,
            Self::Asset_Collision => FileKind::HavokAssets,
            Self::Navmesh => FileKind::HavokNavmeshes,
            Self::Cutscene => FileKind::HavokCutscenes,
            Self::Part_Collidable => FileKind::HavokParts,
            Self::Rumble => FileKind::HavokRumbles,
        }
    }

    /// The binders of the category. In Demon's Souls and Dark Souls the collisions are loose files instead.
    pub fn binders(self, locator: &Locator) -> &[FileEntry] {
        locator.list(self.kind())
    }

    /// Whether a file of a binder is listed. In Bloodborne the behaviors are in the binders of the animations, whose clips
    /// aren't listed with them.
    pub fn lists(self, binder: &str, file: &str) -> bool {
        self != Self::Behavior || !is_animation_binder(binder) || is_graph_beside_clips(file)
    }

    /// The localization key of what to say when a file can't be read.
    pub(super) fn read_error(self) -> &'static str {
        match self {
            Self::Animation => "HAVOK_Data_Failed_to_Read_Animation_HKX",
            Self::Behavior => "HAVOK_Data_Failed_to_Read_Behavior_HKX",
            Self::Character => "HAVOK_Data_Failed_to_Read_Character_HKX",
            Self::Map_Collision | Self::Asset_Collision => "HAVOK_Data_Failed_to_Read_Collision_HKX",
            Self::Navmesh => "HAVOK_Data_Failed_to_Read_Navmesh_HKX",
            Self::Cutscene => "HAVOK_Data_Failed_to_Read_Cutscene_HKX",
            Self::Part_Collidable => "HAVOK_Data_Failed_to_Read_Part_HKX",
            Self::Rumble => "HAVOK_Data_Failed_to_Read_Rumble_HKX",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Category {
    type Err = AppError;

    fn from_str(name: &str) -> Result<Self, AppError> {
        let found = Self::ALL.into_iter().find(|category| category.name() == name);
        found.ok_or_else(|| AppError::invalid(format!("There is no category \"{name}\" of Havok files")))
    }
}

fn is_animation_binder(binder: &str) -> bool {
    let binder = binder.to_ascii_lowercase();
    binder.ends_with(".anibnd") || binder.ends_with(".anibnd.dcx")
}

/// `HavokBank.IsAnibndGraphFile`: `Export\Behaviors\*.hkx`, and not a clip such as `chr\c0000\hkx\a000\a000_000000.hkx`.
fn is_graph_beside_clips(file: &str) -> bool {
    let file = spelled_as_folders(file);
    file.ends_with(".hkx") && !file.contains("/hkx/")
}

/// Whether a file of a binder is a behavior graph (`HavokBehaviorScan.IsBehaviorGraphPath`). Most games have full paths in
/// their binders, the network test of The Duskbloods has `Behaviors\c0000.hkx`.
pub fn is_behavior_graph(file: &str) -> bool {
    let file = spelled_as_folders(file);
    file.contains("/behaviors/") && file.contains(".hkx")
}

fn spelled_as_folders(file: &str) -> String {
    format!("/{}", file.replace('\\', "/").to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_as_written() {
        for category in Category::ALL {
            assert_eq!(category.name().parse::<Category>().unwrap(), category);
            assert_eq!(serde_json::to_string(&category).unwrap(), format!("\"{category}\""));
        }
        assert!("None".parse::<Category>().is_err());
    }

    #[test]
    fn behaviors_beside_clips() {
        let binder = "/chr/c0000.anibnd.dcx";
        let lists = |file| Category::Behavior.lists(binder, file);
        assert!(lists(r"N:\SPRJ\data\Export\Behaviors\c0000.HKX") && lists(r"Export\c0000.hkx"));
        assert!(!lists(r"N:\SPRJ\data\chr\c0000\hkx\a000\a000_000000.hkx") && !lists(r"hkx\a.hkx") && !lists("a.tae"));
        assert!(
            Category::Animation.lists(binder, "a.tae") && Category::Behavior.lists("/chr/c0000.behbnd.dcx", "a.tae")
        );

        assert!(is_behavior_graph(r"Behaviors\c0000.hkx") && is_behavior_graph(r"N:\Export\behaviors\c0000.hkx.dcx"));
        assert!(!is_behavior_graph(r"N:\Export\Characters\c0000.hkx") && !is_behavior_graph(r"Behaviors\c0000.txt"));
    }
}
