//! The browser tools read the current selection afresh, including unsaved map edits.
mod connections;
mod identifiers;
pub(crate) mod models;
mod vanilla;

use ed_map::session::{MapSession, MapViews, OpenMap};
use sb_contract::{list::SelectMode, AppError, Project, ProjectType, Registry, Result};
use sb_project::project_model::ProjectModel;

pub fn register(r: &mut Registry) {
    r.edit("map/browser/focus", focus);
    r.query("map/browser/identifiers", identifiers::page);
    r.query("map/browser/models", models::page);
    r.query("map/browser/piece-folders", models::piece_folders);
    r.edit("map/browser/choose", models::apply);
    r.query("map/browser/connections-supported", |p, (): ()| {
        Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::ER)
    });
    r.query("map/browser/connections", connections::page);
    r.task("map/browser/scan", connections::scan);
    r.query("map/browser/current", vanilla::current_map);
    r.task("map/browser/compare", vanilla::compare);
    r.edit("map/browser/restore", vanilla::restore);
}

fn current(p: &Project, view: u32) -> Result<Option<&OpenMap>> {
    let Some(name) = p.parts.get::<MapViews>()?.get(view)?.map() else { return Ok(None) };
    Ok(p.parts.get::<MapSession>()?.find(name).filter(|m| m.view() == view))
}

#[derive(serde::Deserialize, ts_rs::TS)]
struct Focus {
    view: u32,
    objects: Vec<u32>,
}

fn focus(p: &mut Project, request: Focus) -> Result<()> {
    let Focus { view, objects } = request;
    let Some(&first) = objects.first() else { return Ok(()) };
    let map = p.parts.get::<MapSession>()?.map_of(first)?;
    if map.view() != view || objects.iter().any(|&id| map.entity(id).is_err()) {
        return Err(AppError::conflict("The map selection changed. Refresh the list."));
    }
    let doc = map.id();
    ed_map::session::select(p, view, &objects, SelectMode::Replace)?;
    if ed_map::scene::stage(p, view).is_ok() {
        ed_map::scene::frame(p, view, doc, &objects)?;
    }
    Ok(())
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/browsers", register);
}
