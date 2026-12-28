//! Relative and absolute changes to the map editor selection. Long-running
//! picks retain the identities and revisions of the maps they sampled.
mod below;
mod change;
mod clear;
mod snap;

use ed_map::{
    actions::{self, MapStep},
    entities::{Places, Transform},
    scene,
    session::{MapSession, MapViews, OpenMap},
};
use sb_contract::{AppError, Description, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_io::Vector3;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.edit("map/transform/change", change::apply);
    r.edit("map/transform/clear", clear::apply);
    r.task("map/transform/below", below::apply);
    r.task("map/transform/snap", snap::apply);
    r.edit("map/transform/hide", snap::hide);
}

#[derive(PartialEq)]
struct Selection {
    view: u32,
    instance: u32,
    maps: Vec<(DocId, u32)>,
    objects: Vec<u32>,
}

impl Selection {
    fn read(p: &Project, view: u32) -> Result<Self> {
        let current = p.parts.get::<MapViews>()?.get(view)?;
        let maps = p
            .parts
            .get::<MapSession>()?
            .maps()
            .iter()
            .filter(|m| m.view() == view)
            .map(|m| (m.id(), p.documents().version(m.id()).unwrap_or_default()))
            .collect();
        Ok(Self { view, instance: current.instance(), maps, objects: current.objects().to_vec() })
    }

    fn check(&self, p: &Project) -> Result<()> {
        if *self != Self::read(p, self.view)? {
            return Err(AppError::conflict("The maps or the selection changed. Try again."));
        }
        Ok(())
    }

    fn each<T>(&self, p: &Project, mut read: impl FnMut(&OpenMap, u32) -> Result<Option<T>>) -> Result<Vec<T>> {
        let session = p.parts.get::<MapSession>()?;
        let mut items = Vec::new();
        for &object in &self.objects {
            let map = session.map_of(object)?;
            if map.view() != self.view {
                return Err(AppError::conflict("The selection spans multiple views"));
            }
            if let Some(item) = read(map, object)? {
                items.push(item);
            }
        }
        Ok(items)
    }

    fn placed(&self, p: &Project) -> Result<Vec<(u32, Transform)>> {
        let placements = self.each(p, |map, id| {
            if !map.entity(id)?.kind().has_transform() {
                return Ok(None);
            }
            Ok(Some((id, Places::of(p, map).local_transform(id)?)))
        })?;
        if placements.is_empty() {
            return Err(AppError::invalid("Select objects with a transform"));
        }
        Ok(placements)
    }
}

fn run(p: &mut Project, step: Option<MapStep>, description: &str) -> Result<bool> {
    let Some(step) = step else { return Ok(false) };
    step.described(Description::new(description.to_owned())).run(p)?;
    Ok(true)
}

fn finite(v: Vector3) -> bool {
    [v.x, v.y, v.z].into_iter().all(f32::is_finite)
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/transform", register);
}
