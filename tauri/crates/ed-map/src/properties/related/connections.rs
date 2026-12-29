//! The connected maps, model and transform comparisons and return
//! candidates of an Elden Ring collision. Only physical mesh bounds count.
use super::*;
use crate::placement_rules::{
    self,
    connects::{Bounds, Targets},
};
use crate::scene;
use sb_msb::er::parts::{Collision, ConnectCollision, Part, PartData};
use sb_settings::Localization;
use std::collections::HashSet;

#[derive(Serialize, TS)]
pub(super) struct Connection {
    pub object: u32,
    name: String,
    target: Option<String>,
    pub mismatch: bool,
}

#[derive(Serialize, TS)]
pub(super) struct CollisionInfo {
    pub connections: Vec<Connection>,
    suggestions: Vec<Destination>,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct Candidate {
    pub object: u32,
    name: String,
    linked: bool,
    overlap: f32,
    gap: f32,
    pub has_groups: bool,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct Reciprocal {
    back: Vec<Connection>,
    pub candidates: Option<Vec<Candidate>>,
    pub problem: Option<String>,
    max_gap: f32,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct ConnectionInfo {
    pub destination: Option<Destination>,
    collision_name: Option<String>,
    pub collision: Option<u32>,
    pub mismatch: bool,
    groups: u32,
    load_level: Option<u8>,
    load_problem: bool,
    gate: String,
    targets: usize,
    areas: usize,
    max_targets: usize,
    max_areas: usize,
    pub reciprocal: Option<Reciprocal>,
}

pub(super) fn part(map: &OpenMap, object: u32) -> Result<&Part> {
    map.entity(object)?.data().downcast_ref::<Part>().ok_or_else(stale)
}
pub(super) fn target(map: &OpenMap, object: u32) -> Option<String> {
    let PartData::ConnectCollision(c) = &part(map, object).ok()?.data else { return None };
    connects::target_name(c.map_id)
}
pub(super) fn solid(map: &OpenMap, object: u32) -> Result<&Collision> {
    let PartData::Collision(c) = &part(map, object)?.data else { return Err(stale()) };
    Ok(c)
}
pub(super) fn ground(c: &Collision) -> [u32; 8] {
    let display = &c.display_group_struct;
    let mut words = display.disp_groups;
    if let Ok(bit @ 0..256) = usize::try_from(display.condition) {
        words[bit / 32] |= 1 << (bit % 32);
    }
    if words == [0; 8] {
        c.display_data_struct.display_groups
    } else {
        words
    }
}

pub(super) fn collision(project: &Project, map: &OpenMap, object: u32) -> Result<CollisionInfo> {
    let owner = part(map, object)?;
    solid(map, object)?;
    let connections = connects::connects_of(map, &owner.name)
        .map(|(id, p, c)| Connection {
            object: id,
            name: p.name.clone(),
            target: connects::target_name(c.map_id),
            mismatch: !connects::fits(p, owner),
        })
        .collect();
    let maps = project.parts.get::<MapSession>()?;
    let mut seen = HashSet::from([map.name().to_owned()]);
    let loaded = maps.maps().iter().map(|m| m.name().to_owned());
    let related = placement_rules::related_maps(project, map.name())?.into_iter().map(|m| m.map);
    let suggestions = loaded
        .chain(related)
        .filter(|name| seen.insert(name.clone()))
        .map(|name| Destination::of(project, name))
        .collect::<Result<_>>()?;
    Ok(CollisionInfo { connections, suggestions })
}

fn gate(words: &Localization, c: &ConnectCollision) -> String {
    match c.unk_t0a {
        bit @ (0 | 10 | 30) => {
            let key = if c.unk_t0b { "MAP_ConnectCollision_Gate_Off" } else { "MAP_ConnectCollision_Gate_On" };
            words.format(key, &[&(300 + i32::from(bit))])
        }
        11 | 12 if !c.unk_t0b => words.get("MAP_ConnectCollision_Gate_Never").into(),
        _ => words.get("MAP_ConnectCollision_Gate_Always").into(),
    }
}

fn bounds(project: &Project, map: &OpenMap, object: u32) -> Option<Bounds> {
    let view = map.view();
    let local = scene::local_bounds(project, view, object)?;
    if local.min == local.max {
        return None;
    }
    let world = crate::entities::Places::of(project, map).world_matrix(object).ok()?;
    let b = local.transform(&world);
    (b.min != b.max && b.min.distance_squared(b.max).is_finite()).then_some(Bounds { min: b.min, max: b.max })
}

fn reciprocal(project: &Project, map: &OpenMap, collision: Option<u32>, target: &OpenMap) -> Result<Reciprocal> {
    let back = connects::connects(target)
        .filter_map(|(object, part, c)| {
            let name = connects::target_name(c.map_id)?;
            name.eq_ignore_ascii_case(map.name()).then(|| Connection {
                object,
                name: part.name.clone(),
                target: Some(name),
                mismatch: false,
            })
        })
        .collect();
    let candidates = collision.and_then(|id| bounds(project, map, id)).map(|origin| {
        connects::ways_back(map, origin, target, 6, |id| bounds(project, target, id))
            .into_iter()
            .map(|candidate| {
                let object = candidate.collision;
                Candidate {
                    object,
                    name: target.name_of(object).into_owned(),
                    linked: candidate.is_linked,
                    overlap: candidate.overlap,
                    gap: candidate.gap,
                    has_groups: solid(target, object).is_ok_and(|c| ground(c) != [0; 8]),
                }
            })
            .collect()
    });
    let problem = connects::problem_with(target, map.name(), &project.shared.get::<Localization>());
    Ok(Reciprocal { back, candidates, problem, max_gap: connects::MAX_GAP })
}

pub(super) fn connection(project: &Project, map: &OpenMap, stamp: Stamp) -> Result<ConnectionInfo> {
    let holder = part(map, stamp.object)?;
    let PartData::ConnectCollision(c) = &holder.data else { return Err(stale()) };
    let destination = connects::target_name(c.map_id).map(|name| Destination::of(project, name)).transpose()?;
    let collision_name = c.collision_name.clone().filter(|name| !name.is_empty());
    let collision = collision_name.as_ref().and_then(|name| {
        map.of_kind(EntityKind::Part).find_map(|(id, _)| {
            let owner = part(map, id).ok()?;
            (owner.name == *name && matches!(owner.data, PartData::Collision(_))).then_some(id)
        })
    });
    let mismatch = collision.is_some_and(|id| part(map, id).is_ok_and(|owner| !connects::fits(holder, owner)));
    let used = Targets::of(map, None);
    let open_world = destination.is_some() && connects::is_open_world(c.map_id[0]);
    let load_level = open_world.then(|| connects::load_level(c));
    let load_problem = open_world && !connects::LOAD_LEVELS.contains(&c.unk_t08);
    let gate = gate(&project.shared.get::<Localization>(), c);
    let reciprocal = stamp
        .target
        .map(|(doc, _)| reciprocal(project, map, collision, project.parts.get::<MapSession>()?.map(doc)?))
        .transpose()?;
    Ok(ConnectionInfo {
        destination,
        collision_name,
        collision,
        mismatch,
        groups: connects::group_count(c),
        load_level,
        load_problem,
        gate,
        targets: used.maps.len(),
        areas: used.areas.len(),
        max_targets: connects::MAX_TARGETS,
        max_areas: connects::MAX_FOREIGN_AREAS,
        reciprocal,
    })
}
