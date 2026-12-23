use std::sync::LazyLock;

use fancy_regex::Regex;
use sb_containers::Game;

use crate::checker::file_name;
use crate::formats::{
    ffx::FfxKind,
    fxr::FxrRules,
    light::LightRules,
    msb::{MsbLayout, MsbSection},
    param::ParamLookup,
};
use crate::havok::{cutscene::CutsceneRules, hkx::HkxHavok, navmesh::NavRules};
use crate::GameReadSeverity;

/// Where the games' executables differ in how they read the same formats. Everything else is one set of rules, and what
/// depends on a file's own version is decided by that version, not here.
#[derive(Debug)]
pub struct GameReadProfile {
    /// The game, to open its regulation
    pub id: Game,
    /// The game's name, for messages
    pub name: &'static str,
    /// Whether text and event files have 64-bit offsets
    pub wide_files: bool,
    /// Whether the way the game reads event files (EMEVD) is known
    pub reads_emevd: bool,
    /// How the game lays out its map files (MSB), or None if that is not known
    pub msb: Option<MsbLayout>,
    /// What two entries of one type with the same entity ID are: a notice where the game's own maps have them
    pub msb_shared_ids: GameReadSeverity,
    /// How the game finds the rows of a param
    pub param_lookup: ParamLookup,
    /// Where the rows of a param are and how far apart, or None if the game goes by the file's format version
    pub param_rows: Option<(i64, i64)>,
    /// Whether the name of a param's type is looked at before it is used
    pub param_type_checked: bool,
    /// Whether any param may have rows that share an ID, as many of the game's own do
    pub param_ids_are_shared: bool,
    /// The game's own params with rows that share an ID
    pub params_with_shared_ids: Option<Files>,
    /// Params in the game's own files that it can't read, and so doesn't use
    pub params_unused: Option<Files>,
    /// Format versions of graphics settings (GPARAM) the game can read, or None if that is not known
    pub gparam_versions: Option<&'static [i32]>,
    /// What a value in graphics settings is whose ID is not in its group's list, or None if the game doesn't use the list
    pub gparam_id_lists: Option<GameReadSeverity>,
    /// Format version of state machines (ESD) the game takes, or None if that is not known
    pub esd_version: Option<i32>,
    /// Whether the numbers and offsets in state machines are 64 bit
    pub esd_is_wide: bool,
    /// Arguments the game has room for in a command of a state machine
    pub esd_max_arguments: i32,
    /// The one operation in the expressions of state machines that the game has no code for
    pub esd_missing_op: u8,
    /// What the game takes in effects (FXR), or None when it has none
    pub fxr: Option<FxrRules>,
    /// How the game reads its navigation files
    pub nav: Option<NavRules>,
    /// How the game reads its cutscenes (MQB), or None when it has none
    pub cutscenes: Option<CutsceneRules>,
    /// How the game reads the light files of maps
    pub lights: Option<LightRules>,
    /// What kind of older effect file (FFX) the game takes
    pub ffx: FfxKind,
    /// Whether the game reads material definitions (MTD). Later games use MATBIN
    pub reads_mtd: bool,
    /// The values of g_BlendMode in the game's own MTD files
    pub mtd_blend_modes: &'static [i32],
    /// Highest FLVER version the game accepts
    pub flver_newest: u32,
    /// FLVER version of the game's own models
    pub flver_own: u32,
    /// Highest FLVER version whose tables are placed the way the reader knows
    pub flver_known: u32,
    /// A version below the newest that the game refuses, or 0
    pub flver_refused: u32,
    /// Lowest FLVER version whose tables are placed the way the reader knows
    pub flver_oldest: u32,
    /// The oldest FLVER loader: it checks no version and no flags, never looks at the buffer layouts, and takes any index
    /// size but 16 for 32
    pub flver_plain: bool,
    /// Whether a model is refused without bit 4 of the header value at 0x68 (before version 0x2001E)
    pub flver_unk68: bool,
    /// Whether the nodes are placed in the order of the file, instead of following their parents
    pub flver_file_order: bool,
    /// Whether each index list and vertex buffer is taken on its own, wherever the geometry block ends
    pub flver_separate_parts: bool,
    /// Whether the index size only comes from the header, and the length of an index list from the length stored beside it
    pub flver_index_lengths: bool,
    /// Whether the bounding boxes of meshes are read
    pub flver_mesh_bounds: bool,
    /// Highest value the first byte of a face set (triangle strip) can have
    pub flver_topologies: i32,
    /// Whether an item with the ID 0 ends a material's GX list too
    pub flver_gx_zero_ends: bool,
    /// Whether the game picks the files in an archive by name instead of by ID: the model, for one, must have the archive's own
    /// name. It also unpacks files that are compressed inside an archive.
    pub binder_names: bool,
    /// Whether the game has Havok animations and the time acts the reader knows, in an anibnd
    pub havok_animations: bool,
    /// How many bones a mesh can use, the rest of its list being dropped, or 0 for no limit
    pub flver_mesh_bones: i32,
    /// Entries in the vertex semantic table
    pub flver_semantics: u32,
    /// Which vertex types can be used, for a game that draws with Direct3D 9 (0 for none), or None for the usual table
    pub flver_types: Option<&'static [u8]>,
    /// Whether a vertex buffer can use another one's data (bit 0x10000000)
    pub flver_shared_buffers: bool,
    /// Highest compression level the Oodle decoder takes, or -1 when the game has none
    pub oodle_levels: i32,
    /// Whether the game can unpack ZSTD
    pub zstd: bool,
    /// The newer time act loader: animations can share data (it marks what it has converted) and can point at another time act
    pub tae_links: bool,
    /// Whether event groups can hold 64-bit offsets, which the loader looks up in the file info
    pub tae_wide_groups: bool,
    /// Format version of the game's own time acts, which it doesn't check
    pub tae_version: u32,
    /// The first generation of archives and time acts: BND3 and BHF3, 32-bit offsets, 10,000 animations in a time act instead of
    /// 1,000,000, and imports that only concern the motion
    pub first_generation: bool,
    /// Texture formats by the number in the texture pack, for a game that takes them from there and not from the DDS file (DXGI
    /// numbers, 0 for none)
    pub tpf_formats: Option<&'static [u8]>,
    /// Whether D3DX 9 loads the textures: from the DDS file alone, with the older formats only
    pub tpf_d3dx9: bool,
    /// How many time acts an anibnd can hold
    pub tae_slots: i32,
    /// Events which are read while the animations are loaded, without a check that they have parameters
    pub tae_early_events: &'static [u32],
    /// How many models a chrbnd can hold, from ID 200
    pub chr_models: i32,
    /// The Havok build in the game
    pub havok: HkxHavok,
    /// Animations that import a missing one in the game's own files
    pub broken_imports: &'static [u32],
    /// Rules that the game's own files break, by the name of the saved file, and "" for files the game never opens. The problem
    /// is then only a notice, so an edit to such a file is never held for what was wrong with it before.
    own_mistakes: Vec<(&'static str, Files)>,
}

/// A pattern for the names of files, in any case.
#[derive(Debug)]
pub struct Files(Regex);

impl Files {
    fn new(pattern: &str) -> Self {
        Self(Regex::new(&format!("(?i){pattern}")).expect("the patterns are in this file"))
    }

    pub fn is_match(&self, name: &str) -> bool {
        self.0.is_match(name).unwrap_or(false)
    }
}

impl GameReadProfile {
    /// `None` when the game's reading rules are not known yet.
    pub fn of(game: Game) -> Option<&'static Self> {
        Some(match game {
            Game::Er => &ER,
            Game::Nr => &NR,
            Game::Ac6 => &AC6,
            Game::Sdt => &SDT,
            Game::Ds3 => &DS3,
            Game::Ds1r => &DS1R,
            Game::Ds2s => &DS2S,
            Game::Ds2 => &DS2,
            Game::Des | Game::Ds1 | Game::Bb | Game::DbNt | Game::Db => return None,
        })
    }

    /// `inner` is the file itself, when the saved one holds it.
    pub(crate) fn is_own_mistake(&self, rule: &str, file: &str, inner: &str) -> bool {
        self.own_mistakes.iter().any(|(known, files)| {
            (known.is_empty() || *known == rule) && files.is_match(file)
                || *known == rule && files.is_match(file_name(inner))
        })
    }

    /// What most games have in common. The rest has to be given.
    fn new(id: Game, name: &'static str, havok: HkxHavok) -> Self {
        Self {
            id,
            name,
            wide_files: true,
            reads_emevd: true,
            msb: None,
            msb_shared_ids: GameReadSeverity::Notice,
            param_lookup: ParamLookup::Sorted,
            param_rows: None,
            param_type_checked: false,
            param_ids_are_shared: false,
            params_with_shared_ids: None,
            params_unused: None,
            gparam_versions: None,
            gparam_id_lists: None,
            esd_version: None,
            esd_is_wide: true,
            esd_max_arguments: 60,
            esd_missing_op: 0xBB,
            fxr: None,
            nav: None,
            cutscenes: None,
            lights: None,
            ffx: FfxKind::None,
            reads_mtd: false,
            mtd_blend_modes: &[],
            flver_newest: 0,
            flver_own: 0,
            flver_known: 0,
            flver_refused: 0,
            flver_oldest: 0x20014,
            flver_plain: false,
            flver_unk68: true,
            flver_file_order: false,
            flver_separate_parts: false,
            flver_index_lengths: false,
            flver_mesh_bounds: true,
            flver_topologies: 2,
            flver_gx_zero_ends: false,
            binder_names: false,
            havok_animations: true,
            flver_mesh_bones: 0,
            flver_semantics: 0,
            flver_types: None,
            flver_shared_buffers: false,
            oodle_levels: -1,
            zstd: true,
            tae_links: false,
            tae_wide_groups: false,
            tae_version: 0x1000D,
            first_generation: false,
            tpf_formats: None,
            tpf_d3dx9: false,
            tae_slots: 999,
            tae_early_events: &[17],
            chr_models: 1,
            havok,
            broken_imports: &[],
            own_mistakes: Vec::new(),
        }
    }
}

const fn section(
    name: &'static str,
    type_at: i64,
    types: i32,
    pointers: &'static [i64],
    needed: &'static [i64],
    entity: (i64, i64),
) -> MsbSection {
    MsbSection { name, type_at, types, pointers, needed, entity }
}

const PLAIN_CUTSCENES: Option<CutsceneRules> = Some(CutsceneRules { plain_names_only: false });

static ER: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules {
        versions: (7, u32::MAX),
        navmesh_versions: &[2, 3, 4],
        map_connections: true,
        binder_ids: true,
        ..NavRules::DEFAULT
    }),
    lights: Some(LightRules::new(18)),
    cutscenes: PLAIN_CUTSCENES,
    fxr: Some(FxrRules::ER),
    esd_version: Some(3),
    params_with_shared_ids: Some(Files::new(r"^RandomAppearParam\.param")),
    msb_shared_ids: GameReadSeverity::Wrong,
    gparam_versions: Some(&[3, 4, 5]),
    gparam_id_lists: Some(GameReadSeverity::Wrong),
    // 140CF92E0
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 8, 11, &[0, 0x10], &[], (0, 0)),
                section("EVENT_PARAM_ST", 0xC, 26, &[0, 0x18, 0x20, 0x28], &[], (0x18, 8)),
                section("POINT_PARAM_ST", 8, 56, &[0, 0x30, 0x38, 0x48, 0x50, 0x58, 0x60], &[0x50], (0x50, 4)),
                section(
                    "PARTS_PARAM_ST",
                    0xC,
                    14,
                    &[0, 0x18, 0x50, 0x58, 0x60, 0x68, 0x70, 0x78, 0x80, 0x88, 0x90, 0x98, 0xA0],
                    &[0x60],
                    (0x60, 0),
                ),
                section("LAYER_PARAM_ST", 0xC, 7, &[0], &[], (0, 0)),
                section("ROUTE_PARAM_ST", 0x10, 5, &[0], &[], (0, 0)),
            ]
        },
        model_at: 0x14,
        event_in: 0x18,
        vectors: (0x20, 0x14),
        treasure: Some((4, 0x20, 8)),
        ..MsbLayout::DEFAULT
    }),
    flver_newest: 0x2001B, // 141A9A5F0
    flver_own: 0x2001A,
    flver_known: 0x2001A,
    flver_semantics: 0x18,      // 143C2B6F8
    flver_shared_buffers: true, // 141B0D240
    oodle_levels: 8,            // 142407CE0
    tae_links: false,           // 142652810
    // 80 of the 521 have compendiums of an older build
    own_mistakes: vec![("HKX-TypeHash", Files::new(r"^f60_\d\d_\d\d_00\.hkxbhd"))],
    ..GameReadProfile::new(Game::Er, "Elden Ring", HkxHavok::V2018)
});

static NR: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules {
        versions: (8, 8),
        navmesh_versions: &[4],
        map_connections: true,
        binder_ids: true,
        ..NavRules::DEFAULT
    }),
    lights: Some(LightRules::new(19)),
    cutscenes: Some(CutsceneRules { plain_names_only: true }),
    fxr: Some(FxrRules::NR),
    esd_version: Some(3),
    // The tables have a row for each choice
    params_with_shared_ids: Some(Files::new(
        r"^((AttachEffect|Item|Magic|NPCBot|SwordArts)Table|BuddyStone|MenuPropertyLayout|RandomAppear)Param\.param|^Ceremony\.param",
    )),
    param_type_checked: true,
    gparam_versions: Some(&[3, 4, 5, 6]),
    // 140E3DCE0
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 8, 11, &[0, 0x10], &[], (0, 0)),
                section("EVENT_PARAM_ST", 0xC, 28, &[0, 0x18, 0x20, 0x28], &[], (0x18, 8)),
                section("POINT_PARAM_ST", 8, 61, &[0, 0x30, 0x38, 0x48, 0x50, 0x58, 0x60], &[0x50], (0x50, 4)),
                section(
                    "PARTS_PARAM_ST",
                    0xC,
                    14,
                    &[0, 0x18, 0x50, 0x58, 0x60, 0x68, 0x70, 0x78, 0x80, 0x88, 0x90, 0x98, 0xA0, 0xA8],
                    &[0x60],
                    (0x60, 0),
                ),
                section("LAYER_PARAM_ST", 0xC, 7, &[0], &[], (0, 0)),
                section("ROUTE_PARAM_ST", 0x10, 5, &[0], &[], (0, 0)),
            ]
        },
        model_at: 0x14,
        event_in: 0x18,
        vectors: (0x20, 0x14),
        treasure: Some((4, 0x20, 8)),
        ..MsbLayout::DEFAULT
    }),
    flver_newest: 0x20021, // 141C4F970
    flver_own: 0x20021,
    flver_known: 0x20021,
    flver_refused: 0x2001E,      // 141C4F970
    flver_semantics: 0x10,       // 143AB0D40
    flver_shared_buffers: false, // 141CC6A00
    oodle_levels: 9,             // 14259BFF0
    tae_links: true,             // 1427D0940
    tae_wide_groups: true,       // 1427D0D00
    broken_imports: &[23034091], // c0000, imports 30091
    ..GameReadProfile::new(Game::Nr, "Nightreign", HkxHavok::V2018)
});

static AC6: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules {
        versions: (5, 7),
        navmesh_versions: &[2, 3],
        section_types: 12,
        map_connections: true,
        flying: true,
        ..NavRules::DEFAULT
    }),
    lights: Some(LightRules::new(18)),
    cutscenes: PLAIN_CUTSCENES,
    fxr: Some(FxrRules::AC6),
    esd_version: Some(3),
    param_ids_are_shared: true, // 38 of its own params
    param_type_checked: true,
    gparam_versions: Some(&[3, 4, 5]),
    // 141557FE0
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 8, 11, &[0, 0x10], &[], (0, 0)),
                section("EVENT_PARAM_ST", 0xC, 25, &[0, 0x18, 0x20], &[], (0x18, 8)),
                section("POINT_PARAM_ST", 8, 57, &[0, 0x30, 0x38, 0x48, 0x50, 0x58, 0x60], &[0x50], (0x50, 4)),
                section(
                    "PARTS_PARAM_ST",
                    8,
                    14,
                    &[0, 0x18, 0x50, 0x58, 0x60, 0x68, 0x70, 0x78, 0x80, 0x88, 0x90, 0x98, 0xA0],
                    &[0x60],
                    (0x60, 0),
                ),
                section("LAYER_PARAM_ST", 0xC, 7, &[0], &[], (0, 0)),
                section("ROUTE_PARAM_ST", 0x10, 5, &[0], &[], (0, 0)),
            ]
        },
        model_at: 0x10,
        event_in: 0x18,
        vectors: (0x20, 0x14),
        treasure: Some((4, 0x20, 8)),
        ..MsbLayout::DEFAULT
    }),
    flver_newest: 0x2001F, // 1424227A0
    flver_own: 0x2001B,
    flver_known: 0x2001B,
    flver_refused: 0x2001E,      // 1424227A0
    flver_semantics: 0x18,       // 144D6FFC8
    flver_shared_buffers: false, // 14248D470
    oodle_levels: 9,             // 142EF0350
    tae_links: true,             // 14321A060
    chr_models: 4,               // 14042240E
    ..GameReadProfile::new(Game::Ac6, "Armored Core VI", HkxHavok::V2019)
});

static SDT: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules {
        versions: (4, 5),
        navmesh_versions: &[2, 3, 4],
        gate_versions: &[1, 2],
        fixed_order: true,
        compact_navmeshes: true,
        any_gates: true,
        ..NavRules::DEFAULT
    }),
    lights: Some(LightRules::new(16)),
    cutscenes: PLAIN_CUTSCENES,
    fxr: Some(FxrRules::SDT),
    esd_version: Some(3),
    esd_max_arguments: 30,
    params_with_shared_ids: Some(Files::new(
        r"^(Cutscene|ModelSfx|Object|Phantom|ShopLineup|Talk|UpperArm)Param\.param",
    )),
    // Left over from an older game
    params_unused: Some(Files::new(r"^default_(AIStandardInfo|EnemyBehavior)Bank\.param")),
    param_lookup: ParamLookup::SortedFileCount,
    gparam_versions: Some(&[3, 4, 5]),
    gparam_id_lists: Some(GameReadSeverity::Notice), // some of its own files have them
    // 1410957C0
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 8, 10, &[0, 0x10, 0x20], &[], (0, 0)),
                section("EVENT_PARAM_ST", 0xC, 26, &[0, 0x18, 0x20], &[], (0x18, 8)),
                section("POINT_PARAM_ST", 8, 27, &[0, 0x30, 0x38, 0x48, 0x50, 0x58], &[0x50], (0x50, 4)),
                section("PARTS_PARAM_ST", 8, 12, &[0, 0x18, 0x50, 0x58, 0x60, 0x68, 0x70, 0x78], &[0x60], (0x60, 0)),
                section("LAYER_PARAM_ST", 0xC, 8, &[0], &[], (0, 0)),
                section("ROUTE_PARAM_ST", 0x10, 5, &[0], &[], (0, 0)),
            ]
        },
        model_at: 0x10,
        event_in: 0x18,
        vectors: (0x20, 0x14),
        treasure: Some((4, 0x20, 8)),
        ..MsbLayout::DEFAULT
    }),
    reads_mtd: true,
    mtd_blend_modes: &[0, 2, 3, 4, 5],
    flver_newest: 0x2001A, // 1401CFCA0
    flver_own: 0x2001A,
    flver_known: 0x2001A,
    flver_semantics: 0x0B,       // 1432495E0
    flver_shared_buffers: true,  // 1402187B0
    oodle_levels: 8,             // 141DE6300
    tae_links: false,            // 1425E5A80
    tae_slots: 600,              // 1406550E0
    tae_early_events: &[16, 17], // 1409842ED, 140984309
    own_mistakes: vec![
        // Left over from older builds, with Havok 2010 and 2014 animations. The exe has no name for them (parts: 142A5A580,
        // 142A420D0; anibnds: 1429DC6E8, 142A272D0 to 142A27A80).
        ("", Files::new(r"\.2010$|_m\.partsbnd(\.dcx)?$|^c0010_c5000\.anibnd")),
        ("BND-FileId", Files::new(r"^wp_a_950[1-4](_l)?\.partsbnd")), // models under 204 and 205
        ("TAE-NoParameters", Files::new(r"^c0000")),                  // event 943
        ("FXR-Action", Files::new(r"^f00080004[234]\.fxr")),          // still as Dark Souls III has them
        ("TAE-ImportMissing", Files::new(r"^c(9520|9800|9820)\.anibnd")),
        ("TAE-NoSource", Files::new(r"^c9820\.anibnd")),
    ],
    ..GameReadProfile::new(Game::Sdt, "Sekiro", HkxHavok::V2016)
});

static DS3: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules { versions: (3, 4), navmesh_versions: &[2, 3], fixed_order: true, ..NavRules::DEFAULT }),
    lights: Some(LightRules { atlases: true, has_directional: true, ..LightRules::new(6) }),
    cutscenes: PLAIN_CUTSCENES,
    fxr: Some(FxrRules::DS3),
    esd_version: Some(3),
    esd_max_arguments: 30,
    param_lookup: ParamLookup::SortedFileCount,
    gparam_versions: Some(&[3]),
    gparam_id_lists: Some(GameReadSeverity::Notice), // some of its own files have them
    // 140E14540
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 8, 10, &[0, 0x10, 0x20], &[], (0, 0)),
                section("EVENT_PARAM_ST", 0xC, 18, &[0, 0x18, 0x20], &[], (0x18, 8)),
                section("POINT_PARAM_ST", 8, 22, &[0, 0x30, 0x38, 0x48, 0x50, 0x58], &[0x50], (0x50, 4)),
                section("PARTS_PARAM_ST", 8, 12, &[0, 0x18, 0xB0, 0xB8, 0xC0, 0xC8], &[0xB0], (0xB0, 0)),
                section("LAYER_PARAM_ST", 0xC, 8, &[0], &[], (0, 0)),
            ]
        },
        model_at: 0x10,
        event_in: 0x18,
        vectors: (0x20, 0x14),
        treasure: Some((4, 0x20, 8)),
        ..MsbLayout::DEFAULT
    }),
    reads_mtd: true,
    mtd_blend_modes: &[0, 2, 3, 4, 5],
    flver_newest: 0x20014, // 14009EAC0
    flver_own: 0x20014,
    flver_known: 0x20014,
    flver_semantics: 0x0B,      // 144749ED0
    flver_shared_buffers: true, // 1401FAE9C
    oodle_levels: -1,           // the exe has no such decoder, only DFLT and EDGE (14188C5B0, 14188E380)
    zstd: false,
    tae_links: false, // 142341830
    tae_version: 0x1000C,
    own_mistakes: vec![
        ("GPARAM-IdTable", Files::new(r"^s_template\.gparam")),
        // Unused, of an older build
        ("ESD-Version", Files::new(r"^t(100000|200701|201000|30070[56]|300720|350793|40079[0-2])\.esd")),
        ("ESD-Format", Files::new(r"^dummy\.esd")), // a text file
        ("TAE-NoSource", Files::new(r"^c0000")),
        ("TAE-ImportMissing", Files::new(r"^c(0000|6100|6230)\.anibnd")),
        ("TAE-ImportLoop", Files::new(r"^c(2070|3021)\.anibnd")),
        ("TPF-Header", Files::new(r"^c6330\.texbnd")), // an Xbox One texture pack
    ],
    ..GameReadProfile::new(Game::Ds3, "Dark Souls III", HkxHavok::V2014)
});

static DS1R: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    ffx: FfxKind::Nodes,
    esd_version: Some(1),
    esd_max_arguments: 30,
    params_with_shared_ids: Some(Files::new(
        r"^(LockCam|Object|SpEffectVfx)Param\.param|^default_AIStandardInfoBank\.param",
    )),
    param_lookup: ParamLookup::SortedFileCount,
    param_rows: Some((0x30, 12)),
    // 14051E040
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 4, 9, &[0, 0xC], &[], (0, 0)),
                section("EVENT_PARAM_ST", 8, 13, &[0, 0x10, 0x14], &[], (0x10, 8)),
                section("POINT_PARAM_ST", 4, 1, &[0, 0x28, 0x2C, 0x30, 0x34], &[0x34], (0x34, 0)),
                section("PARTS_PARAM_ST", 4, 12, &[0, 0x10, 0x58, 0x5C], &[0x58], (0x58, 0)),
            ]
        },
        model_at: 0xC,
        event_in: 0x10,
        vectors: (0x14, 0x10),
        treasure: Some((4, 0x14, 4)),
        wide: false,
        utf16: false,
        shape: (0xC, 0x30),
        ..MsbLayout::DEFAULT
    }),
    wide_files: false,
    reads_mtd: true,
    mtd_blend_modes: &[0, 1, 2, 3, 4, 5, 7, 9, 32, 36],
    flver_newest: u32::MAX, // 14020D910 compares the version only with 0x20008
    flver_own: 0x2000C,
    flver_oldest: 0x20009,
    flver_known: 0x2000D,
    flver_plain: true,          // 14020D910, 14022D340
    flver_file_order: true,     // 14022C600
    flver_separate_parts: true, // 14022D340
    flver_mesh_bones: 38,       // 14022E1E2
    flver_semantics: 0,         // the layouts are not used
    flver_shared_buffers: true, // 14020DB25
    oodle_levels: -1,           // only DFLT and EDGE (140CA8BD0, 140CAA9E0)
    zstd: false,
    first_generation: true, // 140D9D8E0, 140443DA0
    tae_links: false,
    tae_version: 0x1000B,
    tae_slots: 300, // 1404437E7
    tae_early_events: &[],
    // 1414AA7E0
    tpf_formats: Some(&[
        71, 71, 74, 74, 74, 77, 86, 115, 85, 87, 87, 0, 113, 114, 0, 0, 65, 0, 0, 0, 2, 41, 10, 77, 71, 71, 61, 0, 0,
        0, 71, 77, 71, 77, 88, 34, 83, 95, 98,
    ]),
    own_mistakes: vec![
        ("TAE-NoParameters", Files::new(r"\.remobnd")), // event 161, in cutscenes
        // In the byte order of the consoles, in a test map
        ("NVM-Format", Files::new(r"^n\d{4}B\dA99\.nvm")),
        ("TAE-ImportMissing", Files::new(r"^c5290\.anibnd")),
        ("HKX-NoSkeleton", Files::new(r"^(c3290\.anibnd|o7220\.objbnd)")),
        ("TPF-Format", Files::new(r"^HR_F_0010(_M)?\.partsbnd")), // one texture, HR_F_0010_tail_s
        ("TPF-Pixels", Files::new(r"^HR_F_0010(_M)?\.partsbnd")),
        // A test map, in the byte order of consoles
        ("BND-Endian", Files::new(r"^m99_99_97_00\.nvmbnd")),
    ],
    ..GameReadProfile::new(Game::Ds1r, "Dark Souls Remastered", HkxHavok::V2015)
});

static DS2S: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules { graph: 2, ..NavRules::DEFAULT }),
    param_rows: Some((0x40, 24)),
    // 1404A61E0. It doesn't count the types here
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 8, 0, &[0, 0x10], &[], (0, 0)),
                section("EVENT_PARAM_ST", 0xC, 0, &[0, 0x10], &[], (0, 0)),
                section("POINT_PARAM_ST", 8, 0, &[0, 0x60, 0x68], &[], (0, 0)),
                section("PARTS_PARAM_ST", 8, 0, &[0, 0x70], &[], (0, 0)),
                section("LAYER_PARAM_ST", 8, 0, &[0], &[], (0, 0)),
            ]
        },
        model_at: 0xC,
        vectors: (0x10, 0x10),
        small: true,
        ..MsbLayout::DEFAULT
    }),
    flver_newest: 0x20010,      // 140B658B0
    flver_oldest: 0x20009,      // 140B64110: smaller face sets before
    flver_unk68: false,         // 140B36040
    flver_file_order: true,     // 140B61BD0
    flver_separate_parts: true, // 140B64110, 140B65300
    flver_index_lengths: true,  // 140B64110
    flver_mesh_bounds: false,   // 140B630D0
    flver_topologies: 4,        // 140B64110
    flver_gx_zero_ends: true,   // 140302C30
    flver_semantics: 0x0B,      // 1409670F0
    flver_shared_buffers: true, // 140B65300
    oodle_levels: -1,           // only DFLT and EDGE (1408E89A0, 1408E9740)
    binder_names: true,         // 1402FB1F0, 140912290, 140AF780C
    havok: HkxHavok::V2014,     // 1406E0D20
    ..dark_souls_2(Game::Ds2s)
});

/// The original release. Its exe is 32-bit and draws with Direct3D 9, but reads models and archives as Scholar does.
static DS2: LazyLock<GameReadProfile> = LazyLock::new(|| GameReadProfile {
    nav: Some(NavRules { graph: 1, ..NavRules::DEFAULT }),
    esd_is_wide: false,
    param_rows: Some((0x40, 12)),
    // 8B0D20
    msb: Some(MsbLayout {
        sections: const {
            &[
                section("MODEL_PARAM_ST", 4, 0, &[0, 8], &[], (0, 0)),
                section("EVENT_PARAM_ST", 4, 0, &[0, 0xC], &[], (0, 0)),
                section("POINT_PARAM_ST", 4, 0, &[0, 0x54, 0x58], &[], (0, 0)),
                section("PARTS_PARAM_ST", 4, 0, &[0, 0x6C], &[], (0, 0)),
                section("LAYER_PARAM_ST", 4, 0, &[0], &[], (0, 0)),
            ]
        },
        model_at: 8,
        vectors: (0xC, 0xC),
        wide: false,
        small: true,
        ..MsbLayout::DEFAULT
    }),
    flver_newest: 0x20010,      // E5BD60
    flver_oldest: 0x20009,      // E5D2C0
    flver_unk68: false,         // E38EE0
    flver_file_order: true,     // E5EB30
    flver_separate_parts: true, // E5D2C0
    flver_index_lengths: true,  // E5D2C0
    flver_mesh_bounds: false,   // E5D7B0
    flver_topologies: 4,        // E5D2C0
    flver_gx_zero_ends: true,   // 730990
    flver_semantics: 0x0E,      // 12ED930
    // 12ED870, D3DDECLTYPE + 1
    flver_types: Some(&[
        1, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 0, 9, 0, 7, 8, 0, 0, 10, 11, 12, 13, 14, 0, 0, 15, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 17, 0,
    ]),
    flver_shared_buffers: true,
    tpf_d3dx9: true, // 9246F0
    binder_names: true,
    own_mistakes: vec![("BND-ModelName", Files::new(r"^o19_1010\.bnd"))], // holds o19_1001.flv
    ..dark_souls_2(Game::Ds2)
});

fn dark_souls_2(game: Game) -> GameReadProfile {
    GameReadProfile {
        lights: Some(LightRules { wide: false, atlases: true, has_directional: true, ..LightRules::new(2) }),
        ffx: FfxKind::Objects,
        esd_version: Some(2),
        esd_max_arguments: 30,
        esd_missing_op: 0xBC,
        param_lookup: ParamLookup::FileOrder,
        gparam_versions: Some(&[2]),
        wide_files: false,
        reads_emevd: false, // Another event system
        reads_mtd: true,
        mtd_blend_modes: &[0, 2, 4, 5, 6, 7],
        flver_own: 0x20010,
        flver_known: 0x20010,
        zstd: false,
        havok_animations: false, // Morpheme
        ..GameReadProfile::new(game, "Dark Souls II", HkxHavok::V2012)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use serde_json::{json, Value};

    use super::*;

    fn pattern(files: &Files) -> &str {
        files.0.as_str().strip_prefix("(?i)").unwrap()
    }

    fn msb(layout: &MsbLayout) -> Value {
        let MsbLayout { sections, model_at, event_in, vectors, treasure, wide, utf16, shape, small } = *layout;
        let (treasure_type, treasure_in, treasure_at) = treasure.unwrap_or((-1, 0, 0));
        let sections = sections.iter().map(|section| {
            let MsbSection { name, type_at, types, pointers, needed, entity: (entity_in, entity_at) } = *section;
            json!({
                "Name": name, "TypeAt": type_at, "Types": types, "Pointers": pointers, "Needed": needed,
                "EntityIn": entity_in, "EntityAt": entity_at,
            })
        });
        json!({
            "Sections": sections.collect::<Vec<_>>(), "ModelAt": model_at, "EventIn": event_in, "Vectors": vectors,
            "TreasureType": treasure_type, "TreasureIn": treasure_in, "TreasureAt": treasure_at,
            "Wide": wide, "Utf16": utf16, "Shape": shape, "Small": small,
        })
    }

    fn fxr(rules: &FxrRules) -> Value {
        let FxrRules { version, actions, modifier_kinds, split_curves, resource_lists } = *rules;
        let actions =
            actions.iter().map(|(kind, [values, blocks, properties])| format!("{kind}:{values}/{blocks}/{properties}"));
        json!({
            "Version": version, "Table": actions.collect::<Vec<_>>().join(" "), "ModifierKinds": modifier_kinds,
            "SplitCurves": split_curves, "ResourceLists": resource_lists,
        })
    }

    fn nav(rules: &NavRules) -> Value {
        let NavRules {
            versions: (min, max),
            navmesh_versions,
            gate_versions,
            section_types,
            fixed_order,
            compact_navmeshes,
            any_gates,
            map_connections,
            flying,
            binder_ids,
            graph,
        } = *rules;
        json!({
            "MinVersion": min, "MaxVersion": max, "NavmeshVersions": navmesh_versions, "GateVersions": gate_versions,
            "SectionTypes": section_types, "FixedOrder": fixed_order, "CompactNavmeshes": compact_navmeshes,
            "AnyGates": any_gates, "MapConnections": map_connections, "Flying": flying, "BinderIds": binder_ids,
            "Graph": graph,
        })
    }

    fn cutscenes(rules: &CutsceneRules) -> Value {
        let CutsceneRules { plain_names_only } = *rules;
        json!({ "PlainNamesOnly": plain_names_only })
    }

    fn lights(rules: &LightRules) -> Value {
        let LightRules { newest, wide, atlases, has_directional } = *rules;
        json!({ "Newest": newest, "Wide": wide, "Atlases": atlases, "HasDirectional": has_directional })
    }

    /// Every value by its name in C#.
    fn values(profile: &GameReadProfile) -> BTreeMap<String, Value> {
        // A new field has to be added here before this compiles
        let GameReadProfile {
            id,
            name,
            wide_files,
            reads_emevd,
            msb: msb_layout,
            msb_shared_ids,
            param_lookup,
            param_rows,
            param_type_checked,
            param_ids_are_shared,
            params_with_shared_ids,
            params_unused,
            gparam_versions,
            gparam_id_lists,
            esd_version,
            esd_is_wide,
            esd_max_arguments,
            esd_missing_op,
            fxr: fxr_rules,
            nav: nav_rules,
            cutscenes: cutscene_rules,
            lights: light_rules,
            ffx,
            reads_mtd,
            mtd_blend_modes,
            flver_newest,
            flver_own,
            flver_known,
            flver_refused,
            flver_oldest,
            flver_plain,
            flver_unk68,
            flver_file_order,
            flver_separate_parts,
            flver_index_lengths,
            flver_mesh_bounds,
            flver_topologies,
            flver_gx_zero_ends,
            binder_names,
            havok_animations,
            flver_mesh_bones,
            flver_semantics,
            flver_types,
            flver_shared_buffers,
            oodle_levels,
            zstd,
            tae_links,
            tae_wide_groups,
            tae_version,
            first_generation,
            tpf_formats,
            tpf_d3dx9,
            tae_slots,
            tae_early_events,
            chr_models,
            havok,
            broken_imports,
            own_mistakes,
        } = profile;
        let own_mistakes: Vec<_> = own_mistakes.iter().map(|(rule, files)| (rule, pattern(files))).collect();
        let groups = [
            json!({
                "Id": id, "Name": name, "WideFiles": wide_files, "ReadsEmevd": reads_emevd,
                "Msb": msb_layout.as_ref().map(msb), "MsbSharedIds": msb_shared_ids,
                "ParamLookup": format!("{param_lookup:?}"), "ParamRows": param_rows,
                "ParamTypeChecked": param_type_checked, "ParamIdsAreShared": param_ids_are_shared,
                "ParamsWithSharedIds": params_with_shared_ids.as_ref().map(pattern),
                "ParamsUnused": params_unused.as_ref().map(pattern),
                "GparamVersions": gparam_versions, "GparamIdLists": gparam_id_lists,
                "EsdVersion": esd_version, "EsdIsWide": esd_is_wide, "EsdMaxArguments": esd_max_arguments,
                "EsdMissingOp": esd_missing_op,
            }),
            json!({
                "Fxr": fxr_rules.as_ref().map(fxr), "Nav": nav_rules.as_ref().map(nav),
                "Cutscenes": cutscene_rules.as_ref().map(cutscenes), "Lights": light_rules.as_ref().map(lights),
                "Ffx": format!("{ffx:?}"), "ReadsMtd": reads_mtd, "MtdBlendModes": mtd_blend_modes,
                "BinderNames": binder_names, "OodleLevels": oodle_levels, "Zstd": zstd,
                "FirstGeneration": first_generation, "TpfFormats": tpf_formats, "TpfD3dx9": tpf_d3dx9,
            }),
            json!({
                "FlverNewest": flver_newest, "FlverOwn": flver_own, "FlverKnown": flver_known,
                "FlverRefused": flver_refused, "FlverOldest": flver_oldest, "FlverPlain": flver_plain,
                "FlverUnk68": flver_unk68, "FlverFileOrder": flver_file_order,
                "FlverSeparateParts": flver_separate_parts, "FlverIndexLengths": flver_index_lengths,
                "FlverMeshBounds": flver_mesh_bounds, "FlverTopologies": flver_topologies,
                "FlverGxZeroEnds": flver_gx_zero_ends, "FlverMeshBones": flver_mesh_bones,
                "FlverSemantics": flver_semantics, "FlverTypes": flver_types,
                "FlverSharedBuffers": flver_shared_buffers,
            }),
            json!({
                "HavokAnimations": havok_animations, "TaeLinks": tae_links, "TaeWideGroups": tae_wide_groups,
                "TaeVersion": tae_version, "TaeSlots": tae_slots, "TaeEarlyEvents": tae_early_events,
                "ChrModels": chr_models, "Havok": format!("{havok:?}"), "BrokenImports": broken_imports,
                "OwnMistakes": own_mistakes,
            }),
        ];
        groups.into_iter().flat_map(|group| group.as_object().unwrap().clone()).collect()
    }

    #[test]
    fn rules_are_those_of_csharp() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/profiles.json");
        let games: HashMap<Game, Option<BTreeMap<String, Value>>> =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(games.values().flatten().count(), 8);
        for (game, expected) in games {
            let found = GameReadProfile::of(game).map(values);
            assert_eq!(found.is_some(), expected.is_some(), "{game:?}");
            let (found, expected) = (found.unwrap_or_default(), expected.unwrap_or_default());
            assert!(found.keys().eq(expected.keys()), "{game:?}");
            for (name, value) in &expected {
                assert_eq!(found[name], *value, "{game:?} {name}");
            }
        }
    }
}
