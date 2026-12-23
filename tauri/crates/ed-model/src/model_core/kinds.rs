use sb_project::project_model::FileKind;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What an object of a model is (`ModelEntityType.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ObjectKind {
    /// The cloth colliders beside the model.
    Clm2,
    /// The bones' parameters beside the model.
    Hkxpwv,
    Edge,
    Grass,
    /// Dark Souls II: the settings of the assets in the binder.
    Acb,
    /// The Havok collision of the model. It is no `Object`: its own editor changes it.
    Collision,
    Material,
    Node,
    Dummy,
    Mesh,
    Skeletons,
}

impl ObjectKind {
    /// In the order C# loads them (`ModelContainer.Load`). The contents of a model are listed by the names of the kinds.
    pub const ALL: [Self; 11] = [
        Self::Clm2,
        Self::Hkxpwv,
        Self::Edge,
        Self::Grass,
        Self::Acb,
        Self::Collision,
        Self::Material,
        Self::Node,
        Self::Dummy,
        Self::Mesh,
        Self::Skeletons,
    ];

    /// The folder of its descriptions in `Assets/MODEL`. Not all have one.
    pub fn meta_folder(self) -> &'static str {
        match self {
            Self::Clm2 => "CLM2",
            Self::Hkxpwv => "HKXPWV",
            Self::Edge => "EDGE",
            Self::Grass => "GRASS",
            Self::Acb => "ACB",
            Self::Collision => "HKX",
            Self::Material | Self::Node | Self::Dummy | Self::Mesh | Self::Skeletons => "FLVER",
        }
    }

    /// One of a list, unlike a file beside the model or the skeletons.
    pub fn is_listed(self) -> bool {
        matches!(self, Self::Material | Self::Node | Self::Dummy | Self::Mesh)
    }
}

/// The lists of files with models. A file is in the first one that has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ModelList {
    MapPieces,
    Characters,
    Assets,
    Parts,
    Collisions,
}

impl ModelList {
    pub const ALL: [Self; 5] = [Self::MapPieces, Self::Characters, Self::Assets, Self::Parts, Self::Collisions];

    pub fn files(self) -> FileKind {
        match self {
            Self::MapPieces => FileKind::MapPieces,
            Self::Characters => FileKind::Characters,
            Self::Assets => FileKind::Assets,
            Self::Parts => FileKind::Parts,
            Self::Collisions => FileKind::Collisions,
        }
    }

    /// Whether its files are listed by map.
    pub fn has_maps(self) -> bool {
        matches!(self, Self::MapPieces | Self::Collisions)
    }

    /// By the name that links use. `None` for any other, which stands for all lists (`HandleLoadCommand`).
    pub fn from_link(name: &str) -> Option<Self> {
        Some(match name {
            "MapPiece" => Self::MapPieces,
            "Character" => Self::Characters,
            "Asset" => Self::Assets,
            "Part" => Self::Parts,
            "Collision" => Self::Collisions,
            _ => return None,
        })
    }
}
