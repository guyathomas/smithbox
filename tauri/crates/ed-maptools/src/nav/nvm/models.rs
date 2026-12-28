//! Keep the MCP rooms, MCG routes, NVM files and live MSB parts aligned through model edits.
use super::super::{
    data::{stale, Edited},
    display::{point, xyz},
    legacy_parts::{self, Change, LegacyModel},
    Session,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_fields::{set, Value};
use sb_io::{Matrix4x4, Vector3};
use sb_nav::{nvm::triangle_flags::GATE, Nvm};
use sb_navmesh::nav_nvm::{self as nvm, NvmMap};
use sb_settings::Localization;
use std::collections::HashSet;

fn mark(map: &mut NvmMap, room: usize, tolerance: Option<f32>) -> Result<usize> {
    let Some(tolerance) = tolerance else { return Ok(0) };
    if !(0.001..=2.).contains(&tolerance) {
        return Err(AppError::invalid("Invalid gate tolerance"));
    }
    let (changes, count) = nvm::mark_gates(map, room, tolerance)?;
    map.files.extend(changes);
    Ok(count)
}

enum Placement {
    Duplicate(usize, Vector3),
    New([u32; 4]),
}

fn add(cx: &TaskContext, s: &Session, file: Nvm, placement: Placement, tolerance: Option<f32>) -> Result<Change> {
    let map = s.source.nvm()?;
    let loc = cx.shared().get::<Localization>();
    let (model, file_name) =
        nvm::new_names(map, &[]).ok_or_else(|| AppError::invalid(loc.get("MAP_Navigation_Nvm_Models_No_Name")))?;
    let template = match placement {
        Placement::Duplicate(room, _) => Some(map.rooms.get(room).and_then(|r| r.part.object).ok_or_else(stale)?),
        Placement::New(_) => map.rooms.first().and_then(|room| room.part.object),
    };
    let (step, part) = cx.read(|p| {
        legacy_parts::add(p, s, template, |open, part| {
            let used: HashSet<_> = open.objects().iter().map(|&id| open.name_of(id).to_ascii_lowercase()).collect();
            let mut name = model.clone();
            for i in 0..=used.len() {
                if !used.contains(&name.to_ascii_lowercase()) {
                    break;
                }
                name = format!("{model}_{i:04}");
            }
            let (position, rotation) = match placement {
                Placement::Duplicate(_, offset) => (
                    point(xyz(legacy_parts::vector(part, "Position")? + offset))?,
                    legacy_parts::vector(part, "Rotation")?,
                ),
                Placement::New(groups) => {
                    for (i, group) in groups.iter().enumerate() {
                        set(part, &format!("NvmGroups[{i}]"), Value::U32(*group))?;
                    }
                    (Vector3::ZERO, Vector3::ZERO)
                }
            };
            set(part, "Name", Value::String(name.clone()))?;
            set(part, "ModelName", Value::String(model.clone()))?;
            set(part, "Position", Value::Vector3(position))?;
            set(part, "Rotation", Value::Vector3(rotation))?;
            let world = nvm::part_world(position, rotation, legacy_parts::vector(part, "Scale")?);
            if world.invert().is_none() {
                return Err(stale());
            }
            Ok(nvm::Part { object: None, model, name, world })
        })
    })?;
    let entry = map.rooms.len();
    let count = file.triangles.len();
    for v in &file.vertices {
        point(xyz(v.transform(&part.world)))?;
    }
    let (mcp, mcg) = nvm::with_room_added(map, &file, &part.world);
    let mut next = map.clone();
    next.mcp = mcp.or(next.mcp);
    next.mcg = mcg.or(next.mcg);
    next.files.insert(file_name.clone(), file);
    next.rooms.push(nvm::Room { part, file: Some(file_name.clone()) });
    let gates = mark(&mut next, entry, tolerance)?;
    let key = match placement {
        Placement::Duplicate(..) => "MAP_Navigation_Nvm_Duplicated",
        Placement::New(_) => "MAP_Navigation_Nvm_Generated",
    };
    let message = loc.format(key, &[&next.rooms[entry].part.name, &file_name, &count, &gates]);
    Ok(Change { data: Edited::Nvm(Box::new(next)), step: Some(step), entry: Some(entry), message })
}

pub fn edit(cx: &TaskContext, s: &Session, action: LegacyModel) -> Result<Change> {
    let map = s.source.nvm()?;
    match action {
        LegacyModel::Duplicate { entry, offset, tolerance } => {
            let mut file = map.nvm(entry).ok_or_else(stale)?.clone();
            file.entities.clear();
            for t in &mut file.triangles {
                t.flags &= !GATE
            }
            add(cx, s, file, Placement::Duplicate(entry, point(offset)?), Some(tolerance))
        }
        LegacyModel::Remove { entry } => {
            let room = map.rooms.get(entry).ok_or_else(stale)?;
            let step = legacy_parts::remove(cx, s, entry)?;
            let (mcp, mcg) = nvm::with_room_removed(map, entry)?;
            let mut next = map.clone();
            next.mcp = mcp.or(next.mcp);
            next.mcg = mcg.or(next.mcg);
            next.rooms.remove(entry);
            if let Some(name) = &room.file {
                if !next.rooms.iter().any(|r| r.file.as_ref().is_some_and(|n| name.eq_ignore_ascii_case(n))) {
                    next.files.shift_remove(name).ok_or_else(stale)?;
                }
            }
            let edges = map
                .mcg
                .as_ref()
                .map_or(0, |g| g.edges.len())
                .saturating_sub(next.mcg.as_ref().map_or(0, |g| g.edges.len()));
            let message = cx.shared().get::<Localization>().format(
                "MAP_Navigation_Nvm_Removed",
                &[&room.part.name, &(map.files.len() - next.files.len()), &edges],
            );
            Ok(Change { data: Edited::Nvm(Box::new(next)), step: Some(step), entry: None, message })
        }
    }
}

pub fn generate(
    cx: &TaskContext,
    s: &Session,
    replace: Option<usize>,
    mut polygons: Vec<Vec<Vector3>>,
    groups: [u32; 4],
    tolerance: Option<f32>,
) -> Result<Change> {
    let map = s.source.nvm()?;
    let local = match replace {
        Some(room) => map.rooms.get(room).and_then(|r| r.part.world.invert()).ok_or_else(stale)?,
        None => Matrix4x4::IDENTITY,
    };
    for vertex in polygons.iter_mut().flatten() {
        *vertex = point(xyz(vertex.transform(&local)))?;
    }
    let file = nvm::from_polygons(&polygons, map.profile.big_endian(), 0.5)?;
    let loc = cx.shared().get::<Localization>();
    if file.triangles.is_empty() {
        return Err(AppError::invalid(loc.get("MAP_Navigation_Generate_Error_Empty")));
    }
    let Some(room) = replace else { return add(cx, s, file, Placement::New(groups), tolerance) };
    let name = map.rooms[room].file.as_ref().ok_or_else(stale)?;
    let before = map.nvm(room).ok_or_else(stale)?;
    let mut next = map.clone();
    next.files.insert(name.clone(), file);
    let gates = mark(&mut next, room, tolerance)?;
    let after = next.nvm(room).ok_or_else(stale)?;
    let count = after.triangles.len();
    if let Some(mcp) = &map.mcp {
        let aliases = map
            .rooms
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.file.as_ref() == Some(name)).then_some((i, before, after)));
        next.mcp = Some(nvm::with_room_boxes(map, mcp, aliases));
    }
    if let Some(mcg) = &map.mcg {
        next.mcg = Some(nvm::with_edge_gates_found(&next, mcg, room)?);
    }
    let message = loc.format("MAP_Navigation_Nvm_Regenerated", &[&map.rooms[room].part.name, &count, &gates]);
    Ok(Change { data: Edited::Nvm(Box::new(next)), step: None, entry: Some(room), message })
}
