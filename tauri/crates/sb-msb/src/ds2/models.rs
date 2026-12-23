//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Models "MODEL_PARAM_ST" version 5, names Utf16 unique,
    kind |r| u8 at r.varint_size();
    label |v| v.name.to_string();

    /// A model file available for parts to reference.
    pub struct Model as "SoulsFormats.MSB2+Model" {
        /// The name of this entry; should generally be unique.
        name "Name": String = String::from("mXXXX"),
    }

    pub enum ModelData {
        /// A model for a static piece of visual map geometry.
        MapPiece(NoData) = 0, "MapPieces", "mXXXX";
        /// A model for a dynamic or interactible part.
        Object(Object) = 1, "Objects", "oXX_XXXX";
        /// A model for a static piece of physical map geometry.
        Collision(NoData) = 3, "Collisions", "hXX_XXXX";
        /// A model for an AI navigation mesh.
        Navmesh(NoData) = 4, "Navmeshes", "nXX_XXXX";
    }
}

layout! {
    Model {
        offset(name), kind(u8), consts(u8: 0), id(i16),
        when(long) {
            consts(i32: 0),
        },
        offset(type_data: type_data), consts(varint: 0),
        at(name) {
            name(utf16), align(varint),
        },
        at(type_data: type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A model for a dynamic or interactible part.
    pub struct Object as "SoulsFormats.MSB2+Model+Object" {
    }
}

layout! {
    Object in Section {
        type_data {
            consts(varint: 0),
        }
    }
}
