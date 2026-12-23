//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Routes "ROUTE_PARAM_ST" version 3, names Utf16 as_is,
    kind;
    label |v| format!("\"{}\" {} {}", v.name, v.unk08, v.unk0c);

    pub struct Route as "SoulsFormats.MSB3+Route" {
        /// The name of this route.
        name "Name": String = String::from("XX-XX"),
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }

    pub enum RouteData {
        Route(NoData) = 0, "Routes", "XX-XX";
    }
}

layout! {
    Route {
        offset(name), fields(unk08, unk0c), consts(i32: 4), id(i32), pattern(0x68, 0x00),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
