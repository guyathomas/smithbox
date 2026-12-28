use super::super::{
    data::{stale, Edited},
    display::{point, xyz},
    generate::groups,
    legacy_parts::{self, Change, LegacyModel},
    Session,
};
use ed_map::{
    entities::Role,
    session::{EntityKind, MapSession},
};
use sb_contract::{AppError, Result, TaskContext};
use sb_fields::{set, Value};
use sb_io::Vector3;
use sb_nav::ngp::Mesh;
use sb_navmesh::nav_ngp::{self as ngp, NgpMap};
use sb_settings::Localization;

fn add(
    cx: &TaskContext,
    s: &Session,
    mesh: Mesh,
    source: Option<usize>,
    group: Option<usize>,
    done: &str,
) -> Result<Change> {
    let map = s.source.ngp()?;
    let loc = cx.shared().get::<Localization>();
    let entry = map.ngp.meshes.len();
    if entry != map.parts.len() || entry >= ngp::MAX_MESHES {
        return Err(AppError::invalid(
            loc.format("MAP_Navigation_Ngp_Models_Cannot_Add", &[&map.parts.len(), &entry, &ngp::MAX_MESHES]),
        ));
    }
    let template = match source {
        Some(i) => Some(map.parts.get(i).and_then(|p| p.object).ok_or_else(stale)?),
        None => map.parts.first().and_then(|p| p.object),
    };
    let (step, name) = cx.read(|p| {
        legacy_parts::add(p, s, template, |open, part| {
            let used: Vec<_> = open.objects().iter().map(|&id| open.name_of(id).into_owned()).collect();
            let (model, name) = ngp::new_names(map, &used)
                .ok_or_else(|| AppError::invalid(loc.get("MAP_Navigation_Nvm_Models_No_Name")))?;
            set(part, "Name", Value::String(name.clone()))?;
            set(part, "ModelName", Value::String(model))?;
            set(part, "Rotation", Value::Vector3(Vector3::ZERO))?;
            if template.is_none() {
                set(part, "Position", Value::Vector3(point(xyz(map.world.translation()))?))?;
            }
            for (i, bits) in group.map_or([0; 4], ngp::group_of).iter().enumerate() {
                set(part, &format!("NavmeshGroup{i}"), Value::I32(*bits as i32))?;
            }
            Ok(name)
        })
    })?;
    let count = mesh.faces.len();
    let mut next = map.clone();
    next.ngp = ngp::with_mesh_added(&map.ngp, mesh)?;
    let message =
        loc.format(done, &[&name, &count, &next.ngp.meshes[entry].gate_count, &group.map_or(-1, |g| g as i32)]);
    Ok(Change { data: Edited::Ngp(Box::new(next)), step: Some(step), entry: Some(entry), message })
}

pub fn edit(cx: &TaskContext, s: &Session, action: LegacyModel) -> Result<Change> {
    let map = s.source.ngp()?;
    match action {
        LegacyModel::Duplicate { entry, offset, .. } => {
            let part = map.parts.get(entry).and_then(|p| p.object).ok_or_else(stale)?;
            let mesh = ngp::moved(map.ngp.meshes.get(entry).ok_or_else(stale)?, point(offset)?);
            for v in &mesh.vertices {
                point(xyz(*v))?;
            }
            let group = cx.read(|p| {
                let open = p.parts.get::<MapSession>()?.map(s.source.id)?;
                Ok(ngp::group_bit(&groups(open, part, "NavmeshGroup")))
            })?;
            add(cx, s, mesh, Some(entry), group, "MAP_Navigation_Ngp_Duplicated")
        }
        LegacyModel::Remove { entry } => {
            let loc = cx.shared().get::<Localization>();
            if map.parts.len() != map.ngp.meshes.len() || entry >= map.parts.len() {
                return Err(AppError::invalid(loc.format("MAP_Navigation_Ngp_Remove_No_Part", &[&map.label(entry)])));
            }
            let step = legacy_parts::remove(cx, s, entry)?;
            let mut next = map.clone();
            next.ngp = ngp::with_mesh_removed(&map.ngp, entry)?;
            let removed = map.ngp.gates.len().saturating_sub(next.ngp.gates.len());
            let message = loc.format("MAP_Navigation_Ngp_Removed", &[&map.label(entry), &removed]);
            Ok(Change { data: Edited::Ngp(Box::new(next)), step: Some(step), entry: None, message })
        }
    }
}

fn group_bit(cx: &TaskContext, s: &Session, map: &NgpMap, inputs: &[[u32; 4]]) -> Result<Option<(usize, bool)>> {
    cx.read(|p| {
        if !s.source.body.matches(p) {
            return Err(stale());
        }
        let open = p.parts.get::<MapSession>()?.map(s.source.id)?;
        let nav: Vec<_> =
            map.parts.iter().filter_map(|part| part.object.map(|id| groups(open, id, "NavmeshGroup"))).collect();
        let collisions: Vec<_> = open
            .of_kind(EntityKind::Part)
            .filter(|(_, e)| e.role() == Some(Role::Collision))
            .map(|(id, _)| groups(open, id, "NvmGroup"))
            .collect();
        Ok(ngp::new_group_bit(inputs, &nav, &collisions))
    })
}

pub fn generate(
    cx: &TaskContext,
    s: &Session,
    replace: Option<usize>,
    mut polygons: Vec<Vec<Vector3>>,
    inputs: &[[u32; 4]],
) -> Result<Change> {
    let map = s.source.ngp()?;
    let local = map.world.invert().ok_or_else(stale)?;
    for vertex in polygons.iter_mut().flatten() {
        *vertex = point(xyz(vertex.transform(&local)))?;
    }
    let slot = map.ngp.meshes.first().map_or(0, |m| m.runtime_slot);
    let loc = cx.shared().get::<Localization>();
    let mesh = ngp::from_polygons(&polygons, slot)
        .ok_or_else(|| AppError::invalid(loc.get("MAP_Navigation_Ngp_Generate_Too_Big")))?;
    let Some(entry) = replace else {
        let bit = group_bit(cx, s, map, inputs)?;
        let done = if bit.is_some_and(|(_, source)| source) {
            "MAP_Navigation_Ngp_Generated"
        } else {
            "MAP_Navigation_Ngp_Generated_New_Group"
        };
        return add(cx, s, mesh, None, bit.map(|v| v.0), done);
    };
    if entry >= map.ngp.meshes.len() {
        return Err(stale());
    }
    let count = mesh.faces.len();
    let mut next = map.clone();
    next.ngp = ngp::with_mesh_replaced(&map.ngp, entry, mesh)?;
    let message =
        loc.format("MAP_Navigation_Ngp_Regenerated", &[&map.label(entry), &count, &next.ngp.meshes[entry].gate_count]);
    Ok(Change { data: Edited::Ngp(Box::new(next)), step: None, entry: Some(entry), message })
}
