//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! { type_data }

entries! {
    Models "MODEL_PARAM_ST" version 52, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("MODEL: {} - {}", v.kind().name, v.name);

    /// A model file available for parts to reference.
    pub struct Model as "SoulsFormats.MSB_AC6+Model" {
        name "Name": String = String::from("mXXXXXX"),
        type_index "TypeIndex": i32 = 0,
        source_path "SourcePath": String = String::new(),
    }

    pub enum ModelData {
        /// A model for fixed terrain or scenery.
        MapPiece(NoData) = 0, "MapPieces", "mXXXXXX";
        /// A model for a non-player entity.
        Enemy(NoData) = 2, "Enemies", "cXXXX";
        /// A model for a player spawn point?
        Player(NoData) = 4, "Players", "c0000";
        /// A model for collision physics.
        Collision(NoData) = 5, "Collisions", "hXXXXXX";
        /// A model for a dynamic prop. ER successor to obj
        Asset(NoData) = 10, "Assets", "AEGxxx_xxx";
    }
}

layout! {
    Model {
        offset(name: any), kind(u32), fields(type_index), offset(source: any), instances(i32), consts(i32: 0, 0, 0),
        at(name) {
            name(utf16),
        },
        at(source) {
            text(utf16, source_path), align(8),
        },
    }
}
