//! What the game does with the bits of the face data and the user edge data, from the code that works out what a navmesh
//! costs to cross. The interface shows them with the texts `MAP_Navigation_Bit_` and the name.

/// The face data bits that the game reads, with their names.
pub const FACE_DATA_BITS: [(u32, &str); 12] = [
    (0x1, "Impassable"),
    (0x8, "HighCost"),
    (0x400, "Checked"),
    (0x1000, "Lava"),
    (0x4000, "Ladder"),
    (0x8000, "Unlock10000"),
    (0x10000, "Gated10000"),
    (0x40000, "HugeEnemy"),
    (0x80000, "Unlock100000"),
    (0x100000, "Gated100000"),
    (0x200000, "HighCost2"),
    (0x1000000, "CharacterLimit"),
];

/// The user edge data bits that the cost reads, with their names.
pub const EDGE_DATA_BITS: [(u32, &str); 3] = [(0x2, "Jump"), (0x4, "Fall"), (0x10, "ExtraCost")];
