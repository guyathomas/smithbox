//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Layers "LAYER_PARAM_ST" version 52, names Utf16 as_is,
    kind;
    label |v| format!("LAYER: {}", v.name);

    pub struct Layer as "SoulsFormats.MSB_AC6+Layer" {
        /// The name of this layer.
        name "Name": String = String::new(),
        /// Unknown; usually just counts up from 0.
        unk08 "Unk08": i32 = 0,
        /// Unknown; Probably the local index
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
    }

    pub enum LayerData {
        Layer(NoData) = 0, "Layers", "";
    }
}

layout! {
    Layer {
        offset(name: any), fields(unk08), consts(i32: 0), fields(unk10, unk14),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
