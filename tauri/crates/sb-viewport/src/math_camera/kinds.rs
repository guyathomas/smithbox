//! Kinds of things the renderer draws and loads.

use sb_settings::RenderFilter;

/// What stands for a model that shows nothing in the editor, such as c0000 or a fog wall. C#: `ModelMarkerType`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ModelMarker {
    Enemy,
    Object,
    Player,
    Other,
    #[default]
    None,
}

/// The kinds of files to load from an archive, as flags. C#: `ResourceType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceType(pub u32);

impl ResourceType {
    pub const FLVER: Self = Self(1);
    pub const TEXTURE: Self = Self(2);
    pub const COLLISION_HKX: Self = Self(4);
    pub const NAVMESH: Self = Self(8);
    pub const NAVMESH_HKX: Self = Self(16);
    pub const ALL: Self = Self(0xFFF_FFFF);

    /// `HasFlag`
    pub fn has(self, kind: Self) -> bool {
        self.0 & kind.0 == kind.0
    }
}

impl std::ops::BitOr for ResourceType {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Whether two filters share a kind. An object is drawn when its filter and the viewport's do.
pub fn filters_overlap(a: RenderFilter, b: RenderFilter) -> bool {
    a.0 & b.0 != 0
}

/// Every filter with the localization key of its name, in the order of the menus.
pub const RENDER_FILTERS: [(RenderFilter, &str); 27] = [
    (RenderFilter::Debug, "VIEWPORT_ENUM_RenderFilter_Debug"),
    (RenderFilter::Editor, "VIEWPORT_ENUM_RenderFilter_Editor"),
    (RenderFilter::MapPiece, "VIEWPORT_ENUM_RenderFilter_MapPiece"),
    (RenderFilter::Collision, "VIEWPORT_ENUM_RenderFilter_Collision"),
    (RenderFilter::Character, "VIEWPORT_ENUM_RenderFilter_Character"),
    (RenderFilter::Object, "VIEWPORT_ENUM_RenderFilter_Object"),
    (RenderFilter::Navmesh, "VIEWPORT_ENUM_RenderFilter_Navmesh"),
    (RenderFilter::Region, "VIEWPORT_ENUM_RenderFilter_Region"),
    (RenderFilter::Light, "VIEWPORT_ENUM_RenderFilter_Light"),
    (RenderFilter::SpeedTree, "VIEWPORT_ENUM_RenderFilter_SpeedTree"),
    (RenderFilter::AutoInvade, "VIEWPORT_ENUM_RenderFilter_AutoInvade"),
    (RenderFilter::Meshes, "VIEWPORT_ENUM_RenderFilter_Meshes"),
    (RenderFilter::Dummies, "VIEWPORT_ENUM_RenderFilter_Dummies"),
    (RenderFilter::Nodes, "VIEWPORT_ENUM_RenderFilter_Nodes"),
    (RenderFilter::LightProbe, "VIEWPORT_ENUM_RenderFilter_LightProbe"),
    (RenderFilter::ConnectCollision, "VIEWPORT_ENUM_RenderFilter_ConnectCollision"),
    (RenderFilter::ObjectCollision, "VIEWPORT_ENUM_RenderFilter_ObjectCollision"),
    (RenderFilter::Grass, "VIEWPORT_ENUM_RenderFilter_Grass"),
    (RenderFilter::EdgePoint, "VIEWPORT_ENUM_RenderFilter_EdgePoint"),
    (RenderFilter::DummyEnemy, "VIEWPORT_ENUM_RenderFilter_DummyEnemy"),
    (RenderFilter::DummyAsset, "VIEWPORT_ENUM_RenderFilter_DummyAsset"),
    (RenderFilter::Wall, "VIEWPORT_ENUM_RenderFilter_Wall"),
    (RenderFilter::MultiPlayerWall, "VIEWPORT_ENUM_RenderFilter_MultiPlayerWall"),
    (RenderFilter::NavVolume, "VIEWPORT_ENUM_RenderFilter_NavVolume"),
    (RenderFilter::MapLimit, "VIEWPORT_ENUM_RenderFilter_MapLimit"),
    (RenderFilter::FogVolume, "VIEWPORT_ENUM_RenderFilter_FogVolume"),
    (RenderFilter::All, "VIEWPORT_ENUM_RenderFilter_All"),
];
