//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Routes "ROUTE_PARAM_ST" version 73, names Utf16 as_is,
    kind |r| u32 at 16;
    label |v| format!("\"{}\" {} {}", v.name, v.portal_a, v.portal_b);

    pub struct Route as "SoulsFormats.MSBE+Route" {
        /// The name of this entry.
        name "Name": String = String::from("X-X"),
        /// The RegionID of the first OcclusionPortal this route joins.
        portal_a "PortalA" [MSBRegionIDReference(ReferenceType = "SoulsFormats.MSBE+Region+OcclusionPortal")]:
            i32 = 0,
        /// The RegionID of the second OcclusionPortal this route joins.
        portal_b "PortalB" [MSBRegionIDReference(ReferenceType = "SoulsFormats.MSBE+Region+OcclusionPortal")]:
            i32 = 0,
        /// "Other" routes, which are likely unused, seem to have no logic to their ID, so we store it
        other_id "OtherID" (hidden): i32 = -1,
    }

    pub enum RouteData {
        /// Unknown; has something to do with muffling portals.
        MufflingPortalLink(NoData) = 3, "MufflingPortalLinks", "X-X";
        /// Unknown; has something to do with muffling boxes.
        MufflingBoxLink(NoData) = 4, "MufflingBoxLinks", "X-X";
        Other(NoData) = 4294967295, "Others", "X-X";
    }
}

layout! {
    Route {
        offset(name), fields(portal_a, portal_b), kind(u32), own_id(i32, other_id), pattern(0x68, 0x00),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
