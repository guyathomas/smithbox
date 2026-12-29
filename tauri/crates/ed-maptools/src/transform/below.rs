use super::*;
use ed_map::{
    entities::Role,
    session::{EntityKind, NewValue},
};
use sb_collision::world::CollisionSet;
use sb_fields::{Step, Value};
use std::collections::HashSet;

#[derive(Serialize, TS)]
pub(super) struct Assignment {
    changed: usize,
    missing: Vec<String>,
}

struct Target {
    object: u32,
    map: DocId,
    map_name: String,
    name: String,
    position: Vector3,
    previous: [Option<String>; 2],
}

fn target(p: &Project, map: &OpenMap, id: u32) -> Result<Option<Target>> {
    let part = map.entity(id)?;
    if part.kind() != EntityKind::Part || matches!(part.role(), Some(Role::Collision | Role::ConnectCollision)) {
        return Ok(None);
    }
    let Ok(Value::Array(names)) = map.value(id, "PartNames") else { return Ok(None) };
    if names.len() != 6 || names.iter().any(|n| !matches!(n, Value::Null | Value::String(_))) {
        return Ok(None);
    }
    let previous = [2, 4].map(|index| match &names[index] {
        Value::String(name) => Some(name.to_string()),
        _ => None,
    });
    let position = Places::of(p, map).world_matrix(id)?.translation();
    Ok(Some(Target {
        object: id,
        map: map.id(),
        map_name: map.name().to_owned(),
        name: map.name_of(id).into_owned(),
        position,
        previous,
    }))
}

fn find(world: &CollisionSet, position: Vector3, map: &str) -> Option<String> {
    let origin = position + Vector3::UNIT_Y * 0.5;
    let hit = world.ray_cast_where(origin, -Vector3::UNIT_Y, 1000.0, |mesh| mesh.map_id == map)?;
    (!hit.mesh.part_name.is_empty()).then(|| hit.mesh.part_name.clone())
}

pub(super) fn apply(cx: TaskContext, view: u32) -> Result<Assignment> {
    let (selection, parts) = cx.edit(|p| {
        p.take_back()?;
        let selection = Selection::read(p, view)?;
        let parts = selection.each(p, |map, id| target(p, map, id))?;
        if parts.is_empty() {
            return Err(AppError::invalid("Select parts with six Part Names"));
        }
        Ok((selection, parts))
    })?;
    let maps: HashSet<_> = parts.iter().map(|part| part.map).collect();
    let ground = crate::collision_world::ground(&cx, view, &maps)?;
    let mut values = Vec::new();
    let mut missing = Vec::new();
    for part in parts {
        cx.check()?;
        let Some(name) = find(&ground.set, part.position, &part.map_name) else {
            missing.push(part.name);
            continue;
        };
        if part.previous.iter().all(|v| v.as_deref() == Some(&name)) {
            continue;
        }
        for i in [2, 4] {
            values.push(NewValue {
                object: part.object,
                path: vec![Step::Field("PartNames".into()), Step::Index(i)].into(),
                value: name.clone().into(),
            });
        }
    }
    cx.edit(|p| {
        p.take_back()?;
        selection.check(p)?;
        ground.check(p, view, &maps)?;
        let changed = values.len() / 2;
        let step = actions::set_fields(p, values)?;
        run(p, step, "Assign collision below")?;
        Ok(Assignment { changed, missing })
    })
}
