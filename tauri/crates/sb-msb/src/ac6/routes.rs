//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Routes "ROUTE_PARAM_ST" version 52, names Utf16 none,
    kind;
    label |v| format!("\"ROUTE: {}\" {} {}", v.name, v.unk08, v.unk0c);

    pub struct Route as "SoulsFormats.MSB_AC6+Route" {
        /// The name of this route.
        name "Name": String = String::new(),
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }

    pub enum RouteData {
        Route(NoData) = 0, "Routes", "";
    }
}

layout! {
    Route {
        offset(name: any), fields(unk08, unk0c), consts(i32: -1),
        repeat(27) {
            consts(i32: 0),
        },
        hook(route),
    }
}
