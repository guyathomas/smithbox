use std::collections::HashSet;

use sb_contract::{Project, Result};
use sb_fields::{FieldPath, Value};
use sb_settings::Localization;

use super::places::{check_own, placed_objects};
use super::rows::removals;
use super::step::{Change, MapStep};
use super::texts;
use crate::entities::{references_to, Use};
use crate::session::{EntityData, MapSession, OpenMap};

/// Deletes objects with everything under them (`EntDeleteAction`), also of several maps. `None` when none of them can
/// be deleted.
///
/// References to them stay, and then mean nothing: the map can't be saved until they are gone. With `clear_references`
/// they are emptied in the same step. [`broken_by_deleting`] has them, to ask the user first.
pub fn delete(project: &Project, objects: &[u32], clear_references: bool) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let objects = placed_objects(session, objects)?;
    let Some(first) = objects.first() else { return Ok(None) };
    let deleted: HashSet<_> = objects.iter().copied().collect();
    let mut changes = Vec::new();
    for (map, objects) in by_map(session, &objects)? {
        for object in &objects {
            let entity = map.entity(*object)?;
            // One mesh of a nav mesh goes with the whole
            if !matches!(entity.data(), EntityData::Inside { of, .. } if deleted.contains(of)) {
                check_own(entity)?;
            }
        }
        let below: Vec<_> = objects.iter().flat_map(|object| map.below(*object)).collect();
        changes.push(Change::Remove { map: map.id(), objects });
        changes.extend(removals(project, map, &below)?);
    }
    let name = texts::about(project, "MAP_History_Delete", &objects)?;
    let cleared = if clear_references { broken_by_deleting(session, &objects)? } else { Vec::new() };
    let step = with_cleared(project, session.map_of(*first)?.view(), &cleared, changes, name);
    Ok(step.map(|step| step.selecting(Vec::new(), objects).keeping_references([])))
}

/// The references that mean something no longer when these objects are deleted.
pub fn broken_by_deleting(session: &MapSession, objects: &[u32]) -> Result<Vec<Use>> {
    let objects = placed_objects(session, objects)?;
    let deleted: HashSet<_> = objects.iter().copied().collect();
    let mut broken = Vec::new();
    for (map, objects) in by_map(session, &objects)? {
        broken.extend(references_to(map, &objects));
    }
    broken.retain(|reference| !deleted.contains(&reference.object));
    Ok(broken)
}

/// Empties references, so that they mean nothing (`ClearReferencesAction`). `None` without any.
pub fn clear_references(project: &Project, references: &[(u32, FieldPath)]) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let Some((first, _)) = references.first() else { return Ok(None) };
    let changes = references.iter().map(|(object, path)| cleared(*object, path)).collect();
    Ok(MapStep::new(session.map_of(*first)?.view(), changes, cleared_name(project, references.len())))
}

/// The references for a question to the user, one in a line: `c1000_0000.CollisionName → h000100`.
pub fn describe_references(session: &MapSession, references: &[Use]) -> String {
    const MAX_LINES: usize = 10;
    let name_of = |id: u32| session.map_of(id).map(|map| map.name_of(id)).unwrap_or_default();
    let line = |Use { object, path, name, .. }: &Use| format!("{}.{path} → {name}", name_of(*object));
    let mut lines: Vec<_> = references.iter().take(MAX_LINES).map(line).collect();
    if references.len() > MAX_LINES {
        lines.push(format!("… (+{})", references.len() - MAX_LINES));
    }
    lines.join("\n")
}

/// A step that also empties references.
pub(super) fn with_cleared(
    project: &Project,
    view: u32,
    references: &[Use],
    mut changes: Vec<Change>,
    name: String,
) -> Option<MapStep> {
    if references.is_empty() {
        return MapStep::new(view, changes, name);
    }
    let name = texts::with_more(project, &cleared_name(project, references.len()), 1);
    // At the end, because objects that move are put in with what they had before
    changes.extend(references.iter().map(|reference| cleared(reference.object, &reference.path)));
    MapStep::new(view, changes, name)
}

fn cleared(object: u32, path: &FieldPath) -> Change {
    Change::Set { object, path: path.clone(), value: Value::Null }
}

fn cleared_name(project: &Project, count: usize) -> String {
    project.shared.get::<Localization>().format("MAP_History_Clear_References", &[&count])
}

/// The objects by the map they are in, in the order they were given.
pub(super) fn by_map<'a>(session: &'a MapSession, objects: &[u32]) -> Result<Vec<(&'a OpenMap, Vec<u32>)>> {
    let mut maps: Vec<(&OpenMap, Vec<u32>)> = Vec::new();
    for object in objects {
        let map = session.map_of(*object)?;
        match maps.iter_mut().find(|(other, _)| other.id() == map.id()) {
            Some((_, objects)) => objects.push(*object),
            None => maps.push((map, vec![*object])),
        }
    }
    Ok(maps)
}
