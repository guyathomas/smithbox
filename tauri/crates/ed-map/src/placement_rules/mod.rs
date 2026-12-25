//! The rules by which the games place maps and what is in them. Package `map-placement-rules`
//! (tauri/docs/packages/map-placement-rules.md).
//!
//! Elden Ring and Nightreign: where a map is in the world, and which tiles cover each other. Elden Ring: which maps a
//! collision connects to. Nightreign: which parts a session has, and where its patterns put the small bases.

mod attach_points;
mod commands;
pub mod connects;
mod index;
mod related;
mod sites;
mod small_bases;
mod table;
mod tiles;
pub mod variations;

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{Part, Project};

pub use attach_points::{AttachPoint, AttachRegion, AttachSearch};
pub use commands::register;
pub use index::{scan, PartsWith, SessionPart, SessionParts};
pub use related::{load_related, related_maps, RelatedMap, Relation};
pub use sites::{pattern_sites, sites_of, PatternSite, SitesOf, ATTACH_POINTS, SITES, SMALL_BASES};
pub(crate) use small_bases::{move_map, place_waiting};
pub use small_bases::{place_base, placed_bases, reset_base, show_base, PlacedBase};
pub(crate) use table::{doc, Table};
pub use tiles::{map_name, map_numbers, place_in_world, MapNumbers, WorldTiles};

/// What the rules know of the open project. It is there with the Map Editor.
#[derive(Debug, Default)]
pub struct PlacementRules {
    /// `None` until somebody looks for them.
    session_parts: Option<Arc<SessionParts>>,
    sites: Mutex<Option<sites::KnownSites>>,
    /// By the names of maps that aren't open.
    regions: HashMap<String, attach_points::RegionsById>,
    placed: Vec<PlacedBase>,
    waiting: Vec<small_bases::WaitingBase>,
}

impl Part for PlacementRules {}

/// A map was closed. If it is a small base, it isn't in a place any more; bases that are at one of its regions stay there.
pub(crate) fn forget_map(project: &mut Project, map: &str) {
    if let Ok(rules) = project.parts.get_mut::<PlacementRules>() {
        rules.placed.retain(|placed| placed.base != map);
        rules.regions.remove(map);
    }
}
