use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How the camera projects. C#: `ViewMode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum ViewMode {
    #[default]
    Perspective,
    Orthographic,
    Oblique,
}

impl ViewMode {
    pub const ALL: [Self; 3] = [Self::Perspective, Self::Orthographic, Self::Oblique];

    /// The localization key of its name.
    pub fn title(self) -> &'static str {
        match self {
            Self::Perspective => "VIEWPORT_ENUM_ViewMode_Perspective",
            Self::Orthographic => "VIEWPORT_ENUM_ViewMode_Orthographic",
            Self::Oblique => "VIEWPORT_ENUM_ViewMode_Oblique",
        }
    }

    /// The one the shortcut for the next mode goes to.
    pub(super) fn next(self) -> Self {
        match self {
            Self::Perspective => Self::Orthographic,
            Self::Orthographic => Self::Oblique,
            Self::Oblique => Self::Perspective,
        }
    }
}

/// A view along an axis of the world. C#: `ViewportPresetView`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum PresetView {
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
}

impl PresetView {
    pub const ALL: [Self; 6] = [Self::Top, Self::Bottom, Self::Front, Self::Back, Self::Right, Self::Left];

    /// The localization key of its name.
    pub fn title(self) -> &'static str {
        match self {
            Self::Top => "VIEWPORT_ENUM_PresetView_Top",
            Self::Bottom => "VIEWPORT_ENUM_PresetView_Bottom",
            Self::Front => "VIEWPORT_ENUM_PresetView_Front",
            Self::Back => "VIEWPORT_ENUM_PresetView_Back",
            Self::Right => "VIEWPORT_ENUM_PresetView_Right",
            Self::Left => "VIEWPORT_ENUM_PresetView_Left",
        }
    }

    /// The direction it looks along, and what is up on the screen. C#: `GetPresetViewAxes`.
    pub(super) fn axes(self) -> (Vector3, Vector3) {
        match self {
            Self::Top => (-Vector3::UNIT_Y, Vector3::UNIT_Z),
            Self::Bottom => (Vector3::UNIT_Y, Vector3::UNIT_Z),
            Self::Front => (Vector3::UNIT_Z, Vector3::UNIT_Y),
            Self::Back => (-Vector3::UNIT_Z, Vector3::UNIT_Y),
            Self::Right => (-Vector3::UNIT_X, Vector3::UNIT_Y),
            Self::Left => (Vector3::UNIT_X, Vector3::UNIT_Y),
        }
    }
}

/// The usual oblique projections. C#: `ViewportCamera.ObliquePreset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum ObliquePreset {
    /// Depth is drawn half as long.
    Cabinet,
    /// Depth is drawn at its full length.
    Cavalier,
    /// Cavalier from the top: the floor plan is true, and heights go up the screen.
    Plan,
}
