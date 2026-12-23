//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Routes "ROUTE_PARAM_ST" version 66, names Utf16 as_is,
    kind |r| u32 at 16;
    label |v| format!("\"{}\" {} {}", v.name, v.unk08, v.unk0c);

    pub struct Route as "SoulsFormats.MSB_DB_NT+Route" {
        name "Name": String = String::from("X-X"),
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        other_id "OtherID" (hidden): i32 = -1,
    }

    pub enum RouteData {
        MufflingPortalLink(NoData) = 3, "MufflingPortalLinks", "X-X";
        MufflingBoxLink(NoData) = 4, "MufflingBoxLinks", "X-X";
        Other(NoData) = 4294967295, "Others", "X-X";
    }
}

layout! {
    Route {
        offset(name: any), fields(unk08, unk0c), kind(u32), own_id(i32, other_id), pattern(0x68, 0x00), hook(route),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
