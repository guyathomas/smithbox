//! Legacy MSBs own a part for each NVM room or NGP mesh. Prepare its changes against
//! the same map revision as the file edit. The caller applies both in one undo group.
use super::{
    data::{stale, Edited},
    Session,
};
use ed_map::{
    actions::{self, MapStep},
    session::{EntityData, EntityKind, MapSession, NewEntity, OpenMap},
};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_fields::{Object, Value};
use sb_io::Vector3;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum LegacyModel {
    Duplicate { entry: usize, offset: [f32; 3], tolerance: f32 },
    Remove { entry: usize },
}

pub struct Change {
    pub data: Edited,
    pub step: Option<MapStep>,
    pub entry: Option<usize>,
    pub message: String,
}

fn template(map: &OpenMap, object: Option<u32>) -> Result<NewEntity> {
    if let Some(id) = object {
        let entry = map.entity(id)?.entry().ok_or_else(stale)?.copy_entry();
        Ok(NewEntity { kind: EntityKind::Part, data: EntityData::Entry(entry), children: Vec::new() })
    } else {
        actions::new_object(map, EntityKind::Part, "Navmesh")
    }
}

pub fn add<R>(
    p: &Project,
    s: &Session,
    object: Option<u32>,
    init: impl FnOnce(&OpenMap, &mut dyn Object) -> Result<R>,
) -> Result<(MapStep, R)> {
    if !s.source.body.matches(p) {
        return Err(stale());
    }
    let map = p.parts.get::<MapSession>()?.map(s.source.id)?;
    let mut part = template(map, object)?;
    let EntityData::Entry(entry) = &mut part.data else { return Err(stale()) };
    let result = init(map, Arc::get_mut(entry).ok_or_else(stale)?)?;
    let added = actions::add(p, map.id(), vec![part], Some(map.root()), &Default::default())?.ok_or_else(stale)?;
    Ok((added.step, result))
}

pub fn vector(part: &dyn Object, field: &str) -> Result<Vector3> {
    let Value::Vector3(v) = sb_fields::get(part, field)? else { return Err(stale()) };
    super::display::point(super::display::xyz(v))
}

pub fn remove(cx: &TaskContext, s: &Session, entry: usize) -> Result<MapStep> {
    let id = s.source.entries.get(entry).and_then(|e| e.object).ok_or_else(stale)?;
    cx.read(|p| {
        if !s.source.body.matches(p) {
            return Err(stale());
        }
        actions::delete(p, &[id], true)?.ok_or_else(stale)
    })
}

pub fn ready(cx: &TaskContext, s: &Session) -> Result<()> {
    if let Some(w) = s.work.as_ref().filter(|w| w.has_edits()) {
        return Err(AppError::invalid(
            cx.shared()
                .get::<Localization>()
                .format("MAP_Navigation_Pending_Status", &[&w.pending().len(), &s.source.name]),
        ));
    }
    Ok(())
}
