//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Routes "ROUTE_PARAM_ST" version 35, names Utf16 as_is,
    kind |r| u32 at 16;
    label |v| format!("\"{}\" {} {}", v.name, v.unk08, v.unk0c);

    pub struct Route as "SoulsFormats.MSBS+Route" {
        /// The name of this entry.
        name "Name": String = String::from("X-X"),
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }

    pub enum RouteData {
        /// Unknown; has something to do with muffling portals.
        MufflingPortalLink(NoData) = 3, "MufflingPortalLinks", "X-X";
        /// Unknown; has something to do with muffling boxes.
        MufflingBoxLink(NoData) = 4, "MufflingBoxLinks", "X-X";
    }
}

layout! {
    Route {
        offset(name), fields(unk08, unk0c), kind(u32), id(i32), pattern(0x68, 0x00),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
