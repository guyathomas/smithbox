//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Models "MODEL_PARAM_ST" version 0, names ShiftJis unique,
    kind |r| u32 at 4;
    label |v| v.name.to_string();

    /// A model file available for parts to reference.
    pub struct Model as "SoulsFormats.MSB1+Model" {
        /// A path to a .sib file, presumed to be some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
        /// The name of this entry.
        name "Name": String = String::from("mXXXXBX"),
    }

    pub enum ModelData {
        /// A model for a static piece of visual map geometry.
        MapPiece(NoData) = 0, "MapPieces", "mXXXXBX";
        /// A model for a dynamic or interactible part.
        Object(NoData) = 1, "Objects", "oXXXX";
        /// A model for any non-player character.
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        /// A model for a player spawn point.
        Player(NoData) = 4, "Players", "c0000";
        /// A model for a static piece of physical map geometry.
        Collision(NoData) = 5, "Collisions", "hXXXXBX";
        /// A model for an AI navigation mesh.
        Navmesh(NoData) = 6, "Navmeshes", "nXXXXBX";
    }
}

layout! {
    Model {
        offset(name), kind(u32), id(i32), offset(sib), instances(i32), consts(i32: 0, 0, 0),
        at(name) {
            name(shift_jis),
        },
        at(sib) {
            text(shift_jis, sib_path), align(4),
        },
    }
}
