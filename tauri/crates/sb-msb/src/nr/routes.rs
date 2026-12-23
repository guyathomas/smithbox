//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, NoData};

sections! {}

entries! {
    Routes "ROUTE_PARAM_ST" version 73, names Utf16 as_is,
    kind |r| u32 at 16;
    label |v| format!("\"{}\" {} {}", v.name, v.portal_a, v.portal_b);

    /// A sound occlusion route (the exe's CSSoundOcclusionRoute) joining two OcclusionPortals.
    pub struct Route as "SoulsFormats.MSB_NR+Route" {
        /// The name of this entry.
        name "Name": String = String::from("X-X"),
        /// The RegionID of the first OcclusionPortal this route joins (every retail NR route resolves).
        portal_a "PortalA" [MSBRegionIDReference(ReferenceType = "SoulsFormats.MSB_NR+Region+OcclusionPortal")]:
            i32 = 0,
        /// The RegionID of the second OcclusionPortal this route joins.
        portal_b "PortalB" [MSBRegionIDReference(ReferenceType = "SoulsFormats.MSB_NR+Region+OcclusionPortal")]:
            i32 = 0,
        /// "Other" routes, which are likely unused, seem to have no logic to their ID, so we store it
        other_id "OtherID" (hidden): i32 = -1,
    }

    pub enum RouteData {
        /// Joins two portals of the same OcclusionBox (113 of 113 retail NR routes).
        MufflingPortalLink(NoData) = 3, "MufflingPortalLinks", "X-X";
        /// Joins portals of two different OcclusionBoxes (162 of 162 retail NR routes).
        MufflingBoxLink(NoData) = 4, "MufflingBoxLinks", "X-X";
        /// Not loaded by the game (ER: the loader only takes route types 3 and 4).
        Other(NoData) = 4294967295, "Others", "X-X";
    }
}

layout! {
    Route {
        offset(name: any), fields(portal_a, portal_b), kind(u32), own_id(i32, other_id), pattern(0x68, 0x00),
        hook(route),
        at(name) {
            raw_name(utf16), align(8),
        },
    }
}
