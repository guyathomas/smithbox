use sb_contract::{Changes, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::attach_points::search;
use super::connects::{create_connect, fit_to_collision, problem_with};
use super::index::{scan, PartsWith, SessionPart, SessionParts};
use super::related::{load_related, related_maps};
use super::sites::{sites_of, SitesOf};
use super::small_bases::{placed_bases, reset_base, show_base};
use crate::session::MapSession;

pub fn register(r: &mut Registry) {
    r.query("map/related", |project, args: OfMap| related_maps(project, &args.map));
    r.edit("map/load-related", |project, args: InView| load_related(project, args.view, &args.map));

    // Null when there is none
    r.query("map/connect/problem", |project, args: NewConnect| {
        let map = project.parts.get::<MapSession>()?.map_of(args.collision)?;
        Ok(problem_with(map, &args.target, &project.shared.get::<Localization>()))
    });
    r.edit("map/connect/create", |project, args: NewConnect| -> Result<Option<Changes>> {
        project.take_back()?;
        let added = create_connect(project, args.collision, &args.target)?;
        added.map(|added| added.step.run(project)).transpose()
    });
    r.edit("map/connect/fit", |project, args: Fit| -> Result<Option<Changes>> {
        project.take_back()?;
        fit_to_collision(project, &args.connects, args.collision)?.map(|step| step.run(project)).transpose()
    });

    // Those that not every session has
    r.task("map/session-parts/scan", |cx, (): ()| scan(&cx));
    r.query("map/session-parts", session_parts);
    r.query("map/session-parts/count", |project, args: InVariation| {
        let parts = SessionParts::of(project)?;
        Ok(parts.and_then(|parts| parts.count_in_variation(&args.map, args.variation)).map(|count| count as u32))
    });

    // Null when the project doesn't have the params for it
    r.query("map/pattern-sites", |project, args: Sites| sites_of(project, &args.of));
    r.task("map/attach-point/find", |cx, args: OfRow| search(&cx, args.row));
    r.query("map/small-bases", |project, (): ()| Ok(placed_bases(project)?.to_vec()));
    r.edit("map/small-base/show", |project, args: ShowBase| {
        show_base(project, args.view, &args.base, &args.map, &args.region)
    });
    r.edit("map/small-base/reset", |project, args: OfBase| reset_base(project, &args.base));
}

#[derive(Debug, Deserialize, TS)]
struct OfMap {
    map: String,
}

#[derive(Debug, Deserialize, TS)]
struct InView {
    view: u32,
    map: String,
}

#[derive(Debug, Deserialize, TS)]
struct NewConnect {
    collision: u32,
    /// The name of the map that it leads to.
    target: String,
}

/// Gives connects the model and the place of their collision.
#[derive(Debug, Deserialize, TS)]
struct Fit {
    collision: u32,
    connects: Vec<u32>,
}

#[derive(Debug, Deserialize, TS)]
struct ListParts {
    with: PartsWith,
}

#[derive(Debug, Deserialize, TS)]
struct InVariation {
    map: String,
    variation: i32,
}

#[derive(Debug, Deserialize, TS)]
struct Sites {
    of: SitesOf,
}

/// A row of `SmallBaseAndSpotAttachPoint`, by its unique id.
#[derive(Debug, Deserialize, TS)]
struct OfRow {
    row: u32,
}

/// Loads the maps for it when they aren't open.
#[derive(Debug, Deserialize, TS)]
struct ShowBase {
    view: u32,
    base: String,
    /// The map with the region.
    map: String,
    region: String,
}

#[derive(Debug, Deserialize, TS)]
struct OfBase {
    base: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct FoundParts {
    /// In milliseconds since 1970.
    scanned_at: f64,
    parts: Vec<SessionPart>,
}

/// Null before the first scan.
fn session_parts(project: &Project, args: ListParts) -> Result<Option<FoundParts>> {
    let found = |known: std::sync::Arc<SessionParts>| FoundParts {
        scanned_at: known.scanned_at,
        parts: known.with(&args.with).cloned().collect(),
    };
    Ok(SessionParts::of(project)?.map(found))
}
