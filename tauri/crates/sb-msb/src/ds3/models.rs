//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Models "MODEL_PARAM_ST" version 3, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} : {}", v.kind().name, v.name);

    /// A model available for use by parts in this map.
    pub struct Model as "SoulsFormats.MSB3+Model" {
        /// The name of this model.
        name "Name": String = String::from("mXXXXXX"),
        /// Unknown network path to a .sib file.
        sib_path "SibPath": String = String::new(),
    }

    pub enum ModelData {
        /// A fixed part of the level geometry.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX";
        /// A dynamic or interactible entity.
        Object(Object) = 1, "Objects", "oXXXXXX";
        /// Any character in the map that is not the player.
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        /// The player character.
        Player(NoData) = 4, "Players", "c0000";
        /// The invisible physical surface of the map.
        Collision(NoData) = 5, "Collisions", "hXXXXXX";
        Other(NoData) = 4294967295, "Others", "lXXXXXX";
    }
}

layout! {
    Model {
        offset(name), kind(u32), id(i32), offset(sib), instances(i32), consts(i32: 0), offset(type_data: type_data),
        at(name) {
            name(utf16),
        },
        at(sib) {
            text(utf16, sib_path), align(8),
        },
        at(type_data: type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A fixed part of the level geometry.
    pub struct MapPiece as "SoulsFormats.MSB3+Model+MapPiece" {
        unk_t00 "UnkT00": u8 = 0,
        unk_t01 "UnkT01": u8 = 0,
        unk_t02 "UnkT02": bool = true,
        unk_t03 "UnkT03": bool = true,
    }
}

layout! {
    MapPiece in Section {
        type_data {
            fields(unk_t00, unk_t01, unk_t02, unk_t03), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// A dynamic or interactible entity.
    pub struct Object as "SoulsFormats.MSB3+Model+Object" {
        unk_t00 "UnkT00": u8 = 0,
        unk_t01 "UnkT01": u8 = 0,
        unk_t02 "UnkT02": bool = true,
        unk_t03 "UnkT03": bool = true,
    }
}

layout! {
    Object in Section {
        type_data {
            fields(unk_t00, unk_t01, unk_t02, unk_t03), consts(i32: 0, 0, 0),
        }
    }
}
