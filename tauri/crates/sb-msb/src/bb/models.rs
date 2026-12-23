//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Models "MODEL_PARAM_ST" version 3, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| v.name.to_string();

    /// A model file available for parts to reference.
    pub struct Model as "SoulsFormats.MSBB+Model" {
        /// The name of the model.
        name "Name": String = String::from("mXXXXXX"),
        /// A path to a .sib file, presumed to be some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
    }

    pub enum ModelData {
        /// A model for a static piece of visual map geometry.
        MapPiece(NoData) = 0, "MapPieces", "mXXXXXX";
        /// A model for a dynamic or interactible part.
        Object(NoData) = 1, "Objects", "oXXXXXX";
        /// A model for any non-player character.
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        /// The use of this model type in BB is most likely a mistake.
        Item(NoData) = 3, "Items", "cXXXX";
        /// A model for a player spawn point.
        Player(NoData) = 4, "Players", "c0000";
        /// A model for a static piece of physical map geometry.
        Collision(NoData) = 5, "Collisions", "hXXXXxX";
        /// A model for an AI navigation mesh.
        Navmesh(NoData) = 6, "Navmeshes", "nXXXXBX";
        Other(NoData) = 4294967295, "Others", "lXXXXXX";
    }
}

layout! {
    Model {
        offset(name), kind(u32), id(i32), offset(sib), instances(i32), consts(i32: 0, 0, 0),
        at(name) {
            name(utf16),
        },
        at(sib) {
            text(utf16, sib_path), align(8),
        },
    }
}
