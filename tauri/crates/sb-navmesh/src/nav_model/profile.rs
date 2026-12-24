//! What differs between the games, so that the edits ask a profile rather than test for a game.

use sb_havok::HavokProfile;

use super::{gates, NavmeshSet};

/// What a game's n NameIDs are built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameIdKind {
    /// The map's digits and the entry's position in the list (ER, NR, DB_NT, AC6).
    Position,
    /// The map's AA and BB digits and the entry's ModelID (DS3, SDT).
    ModelId,
    /// No one rule (BB).
    None,
}

/// A game's navigation rules.
#[derive(Debug)]
pub struct NavGameProfile {
    /// The game's short name, as Havok profiles and project types name it (ER, NR, DB_NT).
    pub game: &'static str,
    /// What an o entry's NameID adds to its n entry's.
    pub mirror_offset: u32,
    /// Whether a NameID names the exact map it was given for, _DD included. ER's do, so an open world _10 tile whose files
    /// carry the _00 tile's name can be told from its NameIDs alone. NR's don't: only the binder's file names can.
    pub name_id_names_tile_version: bool,
    /// Whether the game has NVC files joining neighbouring maps.
    pub has_nvc: bool,
    /// Whether a model's n mesh can be split into quarter (q) files, marked by the high byte of the entry's `unk50`. DB_NT
    /// has none, and its entries keep the connected navmesh list's offset there.
    pub has_quarters: bool,
    /// Whether map folders are grouped by area, /map/mAA/mAA_BB_CC_DD, rather than /map/mAA_BB_CC_DD.
    pub area_folders: bool,
    /// Whether an entry's `face_data_index` is the running total of the face counts in list order. In DB_NT it is a 0/1
    /// value per model instead, the same in its n and o entries, whose meaning is unknown.
    pub face_data_index_is_running_total: bool,
    /// Whether a gate holds one cost per gate of its navmesh (DB_NT, SDT), rather than 16 slots, -1 past the navmesh's
    /// gates.
    pub gate_costs_per_gate: bool,
    /// Whether the NVA has a map UID (`entries11`), which NVC files repeat.
    pub has_map_uid: bool,
    /// Whether every model has an o mesh as well as its n mesh, listed in the second half of the NVA (ER, NR, DB_NT).
    pub has_o_set: bool,
    /// Whether `unk4c` = 1 marks an entry without faces, as it does in every entry of ER, NR and DB_NT.
    pub unk4c_means_no_faces: bool,
    /// Whether gates store the walking cost to the other gates of their navmesh. AC6's are all -1, and 0 to themselves.
    pub stores_gate_costs: bool,
    /// Whether the game's jump and drop links are user edges in the mesh, rather than user edge setups the game turns into
    /// edges when it loads the mesh (DS3, BB, SDT).
    pub has_mesh_user_edges: bool,
    /// Whether the game's navmesh files with faces have a face tree. SDT's have none.
    pub has_face_tree: bool,
    pub name_id_kind: NameIdKind,
    /// The `unk50` a new entry gets: 0xFF01 means no quarter. DB_NT's compact entries keep the connected list's offset
    /// there, which writing sets.
    pub new_entry_unk50: i32,
}

/// The NameID of placeholders that have none of their own (DS3, SDT and BB; none of them has faces). The NameID rule
/// doesn't apply to them.
pub const NO_NAME_ID: u32 = 0xFFFF_FFFF;

/// Elden Ring. NameIDs are decimal: prefix * 1,000,000,000 + map digits * 1,000 + position. The prefix is 0 in legacy maps,
/// with the digits AABBCC, and 1 in the open world, with BBCCDD.
pub static ER: NavGameProfile = NavGameProfile {
    game: "ER",
    mirror_offset: 2_000_000_000,
    name_id_names_tile_version: true,
    has_nvc: true,
    has_quarters: true,
    area_folders: true,
    face_data_index_is_running_total: true,
    gate_costs_per_gate: false,
    has_map_uid: true,
    has_o_set: true,
    unk4c_means_no_faces: true,
    stores_gate_costs: true,
    has_mesh_user_edges: true,
    has_face_tree: true,
    name_id_kind: NameIdKind::Position,
    new_entry_unk50: 0xFF01,
};

/// Nightreign, whose NameIDs are bit fields. Bit 31 marks the o set and bit 30 the open world; the low bits are the
/// position in the entry's half.
pub static NR: NavGameProfile =
    NavGameProfile { game: "NR", mirror_offset: 0x8000_0000, name_id_names_tile_version: false, ..ER };

/// The Duskbloods (network test).
pub static DB_NT: NavGameProfile = NavGameProfile {
    game: "DB_NT",
    has_nvc: false,
    has_quarters: false,
    area_folders: false,
    face_data_index_is_running_total: false,
    gate_costs_per_gate: true,
    has_map_uid: false,
    ..ER
};

/// Armored Core VI. Placeholders often have a negative ModelID.
pub static AC6: NavGameProfile = NavGameProfile {
    game: "AC6",
    has_o_set: false,
    has_nvc: false,
    has_quarters: false,
    unk4c_means_no_faces: false,
    stores_gate_costs: false,
    new_entry_unk50: 1,
    ..ER
};

/// Dark Souls III. NameID (AA * 10 + BB) * 1,000,000 + ModelID.
pub static DS3: NavGameProfile = older("DS3", NameIdKind::ModelId, false, true);

/// Bloodborne. Its NameIDs follow no one rule, and those of the chalice maps repeat across maps.
pub static BB: NavGameProfile = older("BB", NameIdKind::None, false, true);

/// Sekiro, with the NameIDs of DS3 and the gate costs of DB_NT.
pub static SDT: NavGameProfile = older("SDT", NameIdKind::ModelId, true, false);

const fn older(
    game: &'static str,
    name_id_kind: NameIdKind,
    gate_costs_per_gate: bool,
    has_face_tree: bool,
) -> NavGameProfile {
    NavGameProfile {
        game,
        has_o_set: false,
        has_nvc: false,
        has_quarters: false,
        area_folders: false,
        has_map_uid: false,
        unk4c_means_no_faces: false,
        gate_costs_per_gate,
        name_id_kind,
        has_face_tree,
        has_mesh_user_edges: false,
        new_entry_unk50: 0,
        ..ER
    }
}

impl NavGameProfile {
    /// The profile of a game by its short name; Elden Ring's for a game without one of its own.
    pub fn of_game(game: &str) -> &'static Self {
        [&NR, &DB_NT, &AC6, &DS3, &BB, &SDT].into_iter().find(|profile| profile.game == game).unwrap_or(&ER)
    }

    /// The profile of the game a Havok profile reads files for.
    pub fn of_havok(profile: &HavokProfile) -> &'static Self {
        Self::of_game(profile.game)
    }

    /// The navmesh sets the game's maps have: n and o, or n alone.
    pub fn sets(&self) -> &'static [NavmeshSet] {
        if self.has_o_set {
            &[NavmeshSet::N, NavmeshSet::O]
        } else {
            &[NavmeshSet::N]
        }
    }

    /// The most gates a navmesh can hold: 16 where each gate has 16 cost slots, no limit where it has one per gate.
    pub fn max_gates(&self) -> usize {
        if self.gate_costs_per_gate {
            usize::MAX
        } else {
            gates::MAX_GATES
        }
    }

    /// The number of costs each gate of a navmesh with this many gates holds.
    pub fn gate_cost_slots(&self, gate_count: usize) -> usize {
        if self.gate_costs_per_gate {
            gate_count
        } else {
            gates::MAX_GATES
        }
    }

    /// The folder of a map's files, e.g. /map/m10/m10_00_00_00 (ER) or /map/m10_00_00_00 (DB_NT).
    pub fn map_folder(&self, map_id: &str) -> String {
        match map_id.get(..3) {
            Some(area) if self.area_folders => format!("/map/{area}/{map_id}"),
            _ => format!("/map/{map_id}"),
        }
    }

    /// The NameID the game gives an n entry, from its position in the list or its ModelID. `None` in a game without one
    /// rule (BB), for a ModelID the rule can't hold, and for a map name not of the form mAA_BB_CC_DD.
    pub fn expected_name_id(&self, name_base: &str, position: usize, model_id: i32) -> Option<u32> {
        let digits: Vec<u32> = name_base.get(1..)?.split('_').map(|part| part.parse().ok()).collect::<Option<_>>()?;
        let &[aa, bb, cc, dd] = digits.as_slice() else { return None };
        if [aa, bb, cc, dd].iter().any(|&part| part > 99) {
            return None;
        }
        let position = position as u32;
        let is_open_world = is_open_world(name_base);
        match self.name_id_kind {
            NameIdKind::None => None,
            NameIdKind::ModelId if !(0..=999_999).contains(&model_id) => None,
            NameIdKind::ModelId => Some((aa * 10 + bb) * 1_000_000 + model_id as u32),
            NameIdKind::Position if self.game == NR.game => Some(match (is_open_world, aa) {
                (true, _) => 1 << 30 | (bb * 100 + cc) << 8 | position,
                (false, ..20) => (aa * 10_000 + bb * 100 + cc) << 8 | position,
                (false, _) => 1 << 29 | (aa * 100 + bb) << 12 | position,
            }),
            NameIdKind::Position if is_open_world => {
                Some(1_000_000_000 + (bb * 10_000 + cc * 100 + dd) * 1_000 + position)
            }
            NameIdKind::Position => Some((aa * 10_000 + bb * 100 + cc) * 1_000 + position),
        }
    }

    /// The NameID of an n entry's o entry.
    pub fn mirror_of(&self, n_name_id: u32) -> u32 {
        n_name_id.wrapping_add(self.mirror_offset)
    }

    /// The NameID of an o entry's n entry.
    pub fn unmirror_of(&self, o_name_id: u32) -> u32 {
        o_name_id.wrapping_sub(self.mirror_offset)
    }
}

/// The open world maps of ER and NR, whose NameIDs are built another way.
pub fn is_open_world(map_id: &str) -> bool {
    map_id.starts_with("m60") || map_id.starts_with("m61")
}
