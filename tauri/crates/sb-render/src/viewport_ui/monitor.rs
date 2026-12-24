//! The resource monitor: `ResourceListWindow.cs`, `ListenerTab.cs`, `MeshProviderTab.cs` and `MeshProviderInspector.cs`.

use sb_contract::{App, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::find;
use crate::presenter::ViewportId;
use crate::resources::{AccessLevel, Kind};

pub fn register(r: &mut Registry) {
    r.app_query("viewport/resources", list);
    r.app_edit("viewport/unload-resource", unload);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum MonitorTab {
    /// All resources, in the order in which they were asked for
    Resources,
    /// Those that a scene draws, or wants to: models, collision and navmeshes that are in use, by name
    Meshes,
}

#[derive(Debug, Deserialize, TS)]
pub struct ListResources {
    pub viewport: ViewportId,
    pub tab: MonitorTab,
    /// As the box over other lists
    pub filter: String,
    pub exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ResourceRow {
    /// Two pools can have the same resource
    pub pool: String,
    pub kind: Kind,
    pub name: String,
    /// null while it isn't loaded
    pub access: Option<AccessLevel>,
    pub uses: u32,
}

/// None for a viewport whose editor loads nothing
fn list(app: &App, args: ListResources) -> Result<Vec<ResourceRow>> {
    let Some(resources) = find(app, args.viewport)?.resources() else { return Ok(Vec::new()) };
    let filter = Filter::parse(&args.filter, args.exact);
    let mut rows = Vec::new();
    for pool in resources.pools() {
        for entry in pool.entries() {
            let is_shown = args.tab == MonitorTab::Resources || (entry.kind != Kind::Texture && entry.uses > 0);
            if is_shown && filter.matches(&Candidate::new(&entry.name)) {
                rows.push(ResourceRow {
                    pool: pool.name().to_owned(),
                    kind: entry.kind,
                    name: entry.name,
                    access: entry.access,
                    uses: u32::try_from(entry.uses).unwrap_or(u32::MAX),
                });
            }
        }
    }
    if args.tab == MonitorTab::Meshes {
        rows.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(rows)
}

#[derive(Debug, Deserialize, TS)]
pub struct UnloadResource {
    pub viewport: ViewportId,
    pub pool: String,
    pub kind: Kind,
    pub name: String,
}

/// Also one that is in use. It is gone a moment later.
fn unload(app: &mut App, args: UnloadResource) -> Result<()> {
    if let Some(resources) = find(app, args.viewport)?.resources() {
        let pools = resources.pools().into_iter().filter(|pool| pool.name() == args.pool);
        pools.for_each(|pool| pool.unload(args.kind, &args.name));
    }
    Ok(())
}
