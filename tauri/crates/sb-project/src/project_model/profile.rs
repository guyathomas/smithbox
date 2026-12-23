use sb_contract::ProjectType;

/// Where a game keeps the models and textures of its assets (objects).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetLayout {
    /// `obj/*.objbnd`, or `model/obj` in Dark Souls II.
    Objects,
    /// `asset/aeg/aegNNN` and `asset/aet/aetNNN`.
    Aeg,
    /// `asset/environment/geometry` and `asset/environment/texture`.
    Ac6Environment,
}

/// How a game stores the collision of its maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapCollision {
    None,
    /// Loose `.hkx` files in the map's folder.
    LooseHkx,
    /// `model/map/{l|h}AA_BB_CC_DD.hkxbhd`.
    Ds2Binders,
    /// `map/mAA_BB_CC_DD/{l|h}AA_BB_CC_DD.hkxbhd`, low and high.
    HkxBhd,
    /// `{l|h|f}AA_BB_CC_DD.hkxbhd`: low, high and the "fa" layer.
    LayeredHkxBhd,
}

/// How a game stores the navmesh of each map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapNavmesh {
    None,
    /// `map/mAA_BB_CC_DD/mAA_BB_CC_DD.nvmbnd`
    Nvmbnd,
    /// The same with `.dcx`.
    NvmbndDcx,
    /// `mAA_BB_CC_DD.nvmhktbnd.dcx`, a Havok navmesh.
    NvmHktBnd,
}

/// What sets the files of a game apart: `GameProfile.cs`. Ask this instead of listing games. When several games share
/// something with one meaning, it belongs here.
#[derive(Debug, PartialEq, Eq)]
pub struct GameProfile {
    pub project_type: ProjectType,
    /// In `Assets/File Dictionaries`. Empty without a game.
    pub file_dictionary: &'static str,
    /// Models, textures and collision are in binders under `model/`, graphics params are `/filter/*.fltparam`, menu texts are
    /// loose `/menu/*.fmg`.
    pub ds2_layout: bool,
    /// The `sd` archives have smaller copies of files, which the lists leave out.
    pub low_detail_archives: bool,
    /// Map pieces are loose FLVER files in the map's folder, not binders.
    pub loose_map_pieces: bool,
    /// `map/m10/m10_00_00_00` instead of `map/m10_00_00_00`.
    pub map_area_folders: bool,
    pub map_collision: MapCollision,
    pub navmesh: MapNavmesh,
    pub asset_layout: AssetLayout,
    /// Each map has its own assets. Otherwise the first map of the area has them, with exceptions.
    pub assets_per_map: bool,
}

const NONE: GameProfile = GameProfile {
    project_type: ProjectType::Undefined,
    file_dictionary: "",
    ds2_layout: false,
    low_detail_archives: false,
    loose_map_pieces: false,
    map_area_folders: false,
    map_collision: MapCollision::None,
    navmesh: MapNavmesh::None,
    asset_layout: AssetLayout::Objects,
    assets_per_map: false,
};

/// Dark Souls and Bloodborne.
const LOOSE: GameProfile = GameProfile { loose_map_pieces: true, ..NONE };
const DS2: GameProfile = GameProfile { ds2_layout: true, map_collision: MapCollision::Ds2Binders, ..NONE };
/// Dark Souls III and Sekiro.
const BINDERS: GameProfile =
    GameProfile { map_collision: MapCollision::HkxBhd, navmesh: MapNavmesh::NvmHktBnd, ..NONE };
/// From Elden Ring on.
const RECENT: GameProfile = GameProfile {
    low_detail_archives: true,
    map_collision: MapCollision::LayeredHkxBhd,
    navmesh: MapNavmesh::NvmHktBnd,
    asset_layout: AssetLayout::Aeg,
    assets_per_map: true,
    ..NONE
};

static PROFILES: [GameProfile; 14] = [
    NONE,
    GameProfile {
        project_type: ProjectType::DES,
        file_dictionary: "DES-File-Dictionary.json",
        map_collision: MapCollision::LooseHkx,
        navmesh: MapNavmesh::Nvmbnd,
        assets_per_map: true,
        ..LOOSE
    },
    GameProfile {
        project_type: ProjectType::DS1,
        file_dictionary: "DS1-File-Dictionary.json",
        map_collision: MapCollision::LooseHkx,
        navmesh: MapNavmesh::Nvmbnd,
        ..LOOSE
    },
    GameProfile {
        project_type: ProjectType::DS1R,
        file_dictionary: "DS1R-File-Dictionary.json",
        map_collision: MapCollision::HkxBhd,
        navmesh: MapNavmesh::NvmbndDcx,
        ..LOOSE
    },
    GameProfile { project_type: ProjectType::DS2, file_dictionary: "DS2-File-Dictionary.json", ..DS2 },
    GameProfile { project_type: ProjectType::DS2S, file_dictionary: "DS2S-File-Dictionary.json", ..DS2 },
    GameProfile {
        project_type: ProjectType::BB,
        file_dictionary: "BB-File-Dictionary.json",
        loose_map_pieces: true,
        ..BINDERS
    },
    GameProfile { project_type: ProjectType::DS3, file_dictionary: "DS3-File-Dictionary.json", ..BINDERS },
    GameProfile { project_type: ProjectType::SDT, file_dictionary: "SDT-File-Dictionary.json", ..BINDERS },
    GameProfile {
        project_type: ProjectType::ER,
        file_dictionary: "ER-File-Dictionary.json",
        map_area_folders: true,
        ..RECENT
    },
    GameProfile {
        project_type: ProjectType::NR,
        file_dictionary: "NR-File-Dictionary.json",
        map_area_folders: true,
        ..RECENT
    },
    GameProfile {
        project_type: ProjectType::AC6,
        file_dictionary: "AC6-File-Dictionary.json",
        map_area_folders: true,
        asset_layout: AssetLayout::Ac6Environment,
        ..RECENT
    },
    GameProfile { project_type: ProjectType::DB_NT, file_dictionary: "DB-NT-File-Dictionary.json", ..RECENT },
    GameProfile { project_type: ProjectType::DB, file_dictionary: "DB-File-Dictionary.json", ..RECENT },
];

impl GameProfile {
    pub fn of(project_type: ProjectType) -> &'static Self {
        PROFILES.iter().find(|profile| profile.project_type == project_type).unwrap_or(&PROFILES[0])
    }
}
