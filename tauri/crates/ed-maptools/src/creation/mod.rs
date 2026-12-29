//! Blank objects, model grids and placement templates for one map view.
mod input;
mod mass;
mod point;
mod targets;
mod template;

use ed_map::{
    actions::{self, IdOptions, PartNumbers, UsedNames},
    entities::Places,
    scene,
    session::{EntityData, EntityKind, MapSession, MapViews, NewEntity, OpenMap},
};
use sb_contract::{AppError, Description, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::{encoding::to_lower_invariant, Matrix4x4, Vector3};
use sb_maps::read::MapEntry;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    template::register(r);
    r.edit("map/create/point", point::apply);
    r.query("map/create/maps", maps);
    r.query("map/create/targets", targets::list);
    r.edit("map/create/blank", targets::create);
    r.query("map/create/catalog", mass::catalog);
    r.task("map/create/grid", mass::create);
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
struct CreationTarget {
    view: u32,
    instance: u32,
    map: DocId,
    version: u32,
}

impl CreationTarget {
    fn check(self, p: &Project) -> Result<&OpenMap> {
        let ui = p.parts.get::<MapViews>()?.get(self.view)?;
        let map = p.parts.get::<MapSession>()?.map(self.map)?;
        if ui.instance() != self.instance || map.view() != self.view {
            return Err(stale());
        }
        p.check_version(self.map, self.version)?;
        Ok(map)
    }

    fn inverse(&self, p: &Project, map: &OpenMap) -> Result<Matrix4x4> {
        Places::of(p, map).world_matrix(map.root())?.invert().ok_or_else(|| AppError::invalid("Invalid map transform"))
    }

    fn origin(&self, p: &Project) -> Result<Vector3> {
        if scene::stage(p, self.view).is_ok() {
            crate::transfer::placement(p, self.view)
        } else {
            Ok(Vector3::ZERO)
        }
    }
}

#[derive(Serialize, TS)]
struct MapChoice {
    target: CreationTarget,
    name: String,
    active: bool,
    parts: Vec<String>,
    regions: Vec<String>,
}

fn maps(p: &Project, view: u32) -> Result<Vec<MapChoice>> {
    let ui = p.parts.get::<MapViews>()?.get(view)?;
    let maps = p.parts.get::<MapSession>()?;
    maps.maps()
        .iter()
        .filter(|m| m.view() == view)
        .map(|map| {
            let version = p.documents().version(map.id()).ok_or_else(stale)?;
            let classes = |kind| actions::classes(map, kind).into_iter().map(str::to_string).collect();
            Ok(MapChoice {
                target: CreationTarget { view, instance: ui.instance(), map: map.id(), version },
                name: map.name().into(),
                active: Some(map.name()) == ui.map(),
                parts: classes(EntityKind::Part),
                regions: classes(EntityKind::Region),
            })
        })
        .collect()
}

fn stale() -> AppError {
    AppError::conflict("The map, view or models changed. Refresh before creating objects.")
}

fn check_position(v: Vector3) -> Result<Vector3> {
    if [v.x, v.y, v.z].into_iter().all(f32::is_finite) {
        Ok(v)
    } else {
        Err(AppError::invalid("Use finite placement coordinates"))
    }
}

fn blank(map: &OpenMap, kind: EntityKind, class: &str) -> Result<Arc<dyn MapEntry>> {
    let EntityData::Entry(entry) = actions::new_object(map, kind, class)?.data else { return Err(stale()) };
    Ok(entry)
}

fn writable(entry: &mut Arc<dyn MapEntry>) -> Result<&mut (dyn MapEntry + 'static)> {
    if Arc::get_mut(entry).is_none() {
        *entry = entry.copy_entry();
    }
    Arc::get_mut(entry).ok_or_else(stale)
}

/// CreateAtPointTool and MassCreateTool compare the whole map's names
/// case-insensitively, while names used for MSB references keep their case.
fn names(map: &OpenMap) -> UsedNames {
    map.objects().iter().map(|id| to_lower_invariant(&map.name_of(*id))).collect()
}

fn part_name(entry: &mut dyn MapEntry, model: &str, numbers: &mut PartNumbers, used: &mut UsedNames) -> Result<()> {
    let folded = to_lower_invariant(model);
    let mut number = numbers.reserve(&folded, used);
    if let Some((field, value)) = number.field {
        sb_fields::set(entry, field, Value::I64(value))?;
    }
    number.name.replace_range(..folded.len(), model);
    sb_fields::set(entry, "Name", number.name.into())?;
    Ok(())
}

fn object(kind: EntityKind, entry: Arc<dyn MapEntry>) -> NewEntity {
    NewEntity { kind, data: EntityData::Entry(entry), children: Vec::new() }
}

fn insert(p: &mut Project, target: CreationTarget, objects: Vec<NewEntity>, operation: String) -> Result<Vec<u32>> {
    p.take_back()?;
    let root = target.check(p)?.root();
    let added = actions::add(p, target.map, objects, Some(root), &IdOptions::default())?.ok_or_else(stale)?;
    added.step.described(Description::new(operation)).run(p)?;
    Ok(added.objects)
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/creation", register);
}
