//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Layers "LAYER_PARAM_ST" version 3, names Utf16 as_is,
    kind;
    label |v| format!("{} ({}, {}, {})", v.name, v.unk08, v.unk0c, v.unk10);

    /// Unknown; seems to have been related to ceremonies but probably unused in release.
    pub struct Layer as "SoulsFormats.MSB3+Layer" {
        /// The name of this layer.
        name "Name": String = String::from("Layer"),
        /// Unknown; usually just counts up from 0.
        unk08 "Unk08": i32 = 0,
        /// Unknown; usually just counts up from 0.
        unk0c "Unk0C": i32 = 0,
        /// Unknown; seems to always be 0.
        unk10 "Unk10": i32 = 0,
    }

    pub enum LayerData {
        /// Unknown; seems to have been related to ceremonies but probably unused in release.
        Layer(NoData) = 0, "Layers", "Layer";
    }
}

layout! {
    Layer {
        offset(name), fields(unk08, unk0c, unk10),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
