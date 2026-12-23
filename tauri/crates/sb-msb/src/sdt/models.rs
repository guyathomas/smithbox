//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Models "MODEL_PARAM_ST" version 35, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// A model file available for parts to reference.
    pub struct Model as "SoulsFormats.MSBS+Model" {
        /// A path to a .sib file, presumed to be some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
        unk1c "Unk1C": i32 = 0,
        /// The name of this entry.
        name "Name": String = String::from("mXXXXXX"),
    }

    pub enum ModelData {
        /// A model for fixed terrain or scenery.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX";
        /// A model for a dynamic prop.
        Object(NoData) = 1, "Objects", "oXXXXXX";
        /// A model for a non-player entity.
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        /// A model for a player spawn point?
        Player(NoData) = 4, "Players", "c0000";
        /// A model for collision physics.
        Collision(NoData) = 5, "Collisions", "hXXXXXX";
    }
}

layout! {
    Model {
        offset(name), kind(u32), id(i32), offset(sib), instances(i32), fields(unk1c), offset(type_data: type_data),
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
    /// A model for fixed terrain or scenery.
    pub struct MapPiece as "SoulsFormats.MSBS+Model+MapPiece" {
        unk_t00 "UnkT00": bool = false,
        unk_t01 "UnkT01": bool = false,
        unk_t02 "UnkT02": bool = false,
        unk_t04 "UnkT04": f32 = 0.0,
        unk_t08 "UnkT08": f32 = 0.0,
        unk_t0c "UnkT0C": f32 = 0.0,
        unk_t10 "UnkT10": f32 = 0.0,
        unk_t14 "UnkT14": f32 = 0.0,
        unk_t18 "UnkT18": f32 = 0.0,
    }
}

layout! {
    MapPiece in Section {
        type_data {
            fields(unk_t00, unk_t01, unk_t02), consts(u8: 0),
            fields(unk_t04, unk_t08, unk_t0c, unk_t10, unk_t14, unk_t18), consts(i32: 0),
        }
    }
}
