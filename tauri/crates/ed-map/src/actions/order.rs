use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Project, Result};
use serde::Deserialize;
use ts_rs::TS;

use super::delete::by_map;
use super::places::placed_objects;
use super::step::{Change, MapStep};
use super::texts::{self, text};
use crate::session::{EntityKind, MapSession, OpenMap};

/// Which way objects go in the list of their class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename = "MapOrderDirection")]
pub enum Direction {
    Up,
    Down,
    Top,
    Bottom,
}

/// Moves parts, regions and events among those of their class (`EntReorderAction`), which is their order in the file.
/// Several go together, and objects of other classes stay where they are. Refused when none of the objects has an
/// order; `None` when they are there already.
pub fn reorder(project: &Project, objects: &[u32], direction: Direction) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let mut objects = placed_objects(session, objects)?;
    let has_order = |id: &u32| {
        let kind = session.entity(*id).map(|entity| entity.kind());
        matches!(kind, Ok(EntityKind::Part | EntityKind::Region | EntityKind::Event))
    };
    objects.retain(has_order);
    let Some(first) = objects.first() else {
        return Err(AppError::refused(text(project, "MAP_Actions_Reorder_Nothing_Reorderable")));
    };
    let mut changes = Vec::new();
    for (map, objects) in by_map(session, &objects)? {
        let order = reordered(map, &objects.into_iter().collect(), direction);
        if order != map.objects() {
            changes.push(Change::Order { map: map.id(), order });
        }
    }
    let name = texts::about(project, "MAP_History_Reorder", &objects)?;
    let step = MapStep::new(session.map_of(*first)?.view(), changes, name);
    Ok(step.map(|step| step.keeping_references([])))
}

fn reordered(map: &OpenMap, moved: &HashSet<u32>, direction: Direction) -> Vec<u32> {
    let class = |id: u32| map.entity(id).ok()?.entry().map(|entry| (entry.param(), entry.kind_index()));
    let classes: HashSet<_> = moved.iter().filter_map(|id| class(*id)).collect();
    let mut order = map.objects().to_vec();
    let mut places: HashMap<_, Vec<usize>> = HashMap::new();
    for (index, id) in order.iter().enumerate() {
        if let Some(class) = class(*id).filter(|class| classes.contains(class)) {
            places.entry(class).or_default().push(index);
        }
    }
    for places in places.into_values() {
        let mut sequence: Vec<_> = places.iter().filter_map(|place| order.get(*place).copied()).collect();
        shift(&mut sequence, moved, direction);
        for (place, id) in places.into_iter().zip(sequence) {
            if let Some(slot) = order.get_mut(place) {
                *slot = id;
            }
        }
    }
    order
}

/// Moves some items past others, which keep their order, as do the moved ones.
fn shift(sequence: &mut [u32], moved: &HashSet<u32>, direction: Direction) {
    let is_moved = |id: &u32| moved.contains(id);
    match direction {
        // Each goes past the one before it. When the first is moved itself, it stops those right behind it
        Direction::Up => {
            for at in 1..sequence.len() {
                if is_moved(&sequence[at]) && !is_moved(&sequence[at - 1]) {
                    sequence.swap(at - 1, at);
                }
            }
        }
        Direction::Down => {
            for at in (1..sequence.len()).rev() {
                if is_moved(&sequence[at - 1]) && !is_moved(&sequence[at]) {
                    sequence.swap(at - 1, at);
                }
            }
        }
        // The sort is stable
        Direction::Top => sequence.sort_by_key(|id| !is_moved(id)),
        Direction::Bottom => sequence.sort_by_key(is_moved),
    }
}
