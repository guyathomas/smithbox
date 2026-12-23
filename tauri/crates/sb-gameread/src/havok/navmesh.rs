/// What a game's readers of navigation files take.
#[derive(Debug, Clone, Copy)]
pub struct NavRules {
    /// Oldest and newest version of an NVA
    pub versions: (u32, u32),
    pub navmesh_versions: &'static [u32],
    pub gate_versions: &'static [u32],
    /// The first section type of an NVA at which the game stops reading
    pub section_types: u32,
    /// Whether the sections must come in the order of their types
    pub fixed_order: bool,
    /// Whether version 4 navmeshes take 0x60 bytes, with their list of connected ones elsewhere
    pub compact_navmeshes: bool,
    /// Whether a navmesh may have more than 16 gates (SDT 14102A747 grows its list)
    pub any_gates: bool,
    /// Whether connections between maps have their own files (NVC)
    pub map_connections: bool,
    /// Whether there are files for flying (NVVA, NVVE)
    pub flying: bool,
    /// Whether the IDs in a .nvmhktbnd are known to say what a file is
    pub binder_ids: bool,
    /// The version of the .ngp files of Dark Souls II, 0 in other games
    pub graph: u32,
}

impl NavRules {
    pub(crate) const DEFAULT: Self = Self {
        versions: (0, 0),
        navmesh_versions: &[],
        gate_versions: &[1],
        section_types: 14,
        fixed_order: false,
        compact_navmeshes: false,
        any_gates: false,
        map_connections: false,
        flying: false,
        binder_ids: false,
        graph: 0,
    };
}
