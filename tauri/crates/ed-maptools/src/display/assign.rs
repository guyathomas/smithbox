use super::{
    auto,
    board::{Board, Item},
    connect,
    fields::{self, EditSet, Field, Mode},
    nearby, Stamp,
};
use ed_map::{actions::NewGroups, entities::Role};
use sb_collision::world::{reader::is_player_hit_filter, Kind};
use sb_contract::{AppError, DocId, Result, TaskContext};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct AutoRequest {
    stamp: Stamp,
    map: Option<DocId>,
    settings: auto::Settings,
}

#[derive(Serialize, TS)]
pub(super) struct AutoResult {
    counts: auto::Counts,
    stale_connections: Vec<String>,
    characters: usize,
    alternate_ignored: usize,
    changed: bool,
}

fn automatic_target(item: &Item) -> bool {
    item.owner == item.id
        && item.stored[0].is_some()
        && !matches!(
            item.part.role,
            Some(Role::ConnectCollision | Role::Navmesh | Role::Player | Role::DummyEnemy | Role::DummyAsset)
        )
}

fn write(changes: &mut Vec<NewGroups>, i: &Item, field: &Field, words: Vec<u32>, alternate: bool) {
    if alternate {
        if let Some((alt, mask)) = field.alternate() {
            if let Some(a) = i.part.array(alt) {
                changes.extend(a.change(i.id, words.clone()));
            }
            if let Some(m) = i.part.array(mask) {
                changes.extend(m.change(i.id, vec![0; m.words.len()]));
            }
        }
    }
    changes.extend(field.change(i.id, words));
}

pub(super) fn assign(cx: TaskContext, args: AutoRequest) -> Result<AutoResult> {
    let AutoRequest { stamp, map, settings } = args;
    let view = stamp.view;
    let state = cx.edit(|p| {
        p.take_back()?;
        super::check(p, &stamp)
    })?;
    let set = crate::collision_world::build_view(&cx.part(0., 0.25), view, false)?;
    let mut occluders = Vec::new();
    let mut floors = HashMap::new();
    for mesh in set.meshes() {
        if mesh.kind == Kind::Map {
            let source = mesh.source.rsplit('|').next().unwrap_or_default();
            if source.starts_with(['f', 'F']) {
                continue;
            }
            floors.entry(mesh.entity).or_insert_with(|| mesh.tree.clone());
        }
        occluders.push(mesh.tree.clone());
    }
    let (ids, targets, words, alternate) = cx.read(|p| {
        super::check(p, &stamp)?;
        let board = Board::read(p, &state, stamp.clone())?;
        if map.is_some_and(|id| !board.maps.contains_key(&id)) {
            return Err(AppError::not_found("Map is no longer loaded in this view"));
        }
        let alternate = fields::loader_modes(board.game) && settings.alternate;
        let mut ids = Vec::new();
        let mut targets = Vec::new();
        for item in board.items.values().filter(|i| automatic_target(i)) {
            let [Some(draw), display] = &item.stored else { continue };
            let merged = if alternate { item.part.resolve(&item.stored, Mode::Merged) } else { None };
            let player = item.collision()
                && item
                    .part
                    .value("HitFilterID")
                    .and_then(|v| v.as_integer())
                    .is_none_or(|id| is_player_hit_filter(board.game.folder(), id as i32));
            let display = display
                .as_ref()
                .filter(|_| item.collision())
                .map(|d| merged.as_ref().map_or_else(|| d.words.clone(), |m| m.display.clone()));
            ids.push(item.id);
            targets.push(auto::Target {
                name: item.name.clone(),
                bounds: item.bounds,
                scope: map.is_none_or(|m| item.map == m),
                player,
                collision: item.collision(),
                draw: merged.map_or_else(|| draw.words.clone(), |m| m.draw),
                display,
                floor: floors.get(&item.id).cloned(),
            });
        }
        Ok((ids, targets, board.width, alternate))
    })?;
    if !targets.iter().any(|t| t.scope) {
        return Err(AppError::refused("No group owners in scope"));
    }
    let result = auto::compute(&targets, occluders, words, &settings, Some(&cx.part(0.25, 0.98)))?;
    if result.counts.samplers == 0 {
        return Err(AppError::refused("No walkable collision surfaces to sample"));
    }
    cx.edit(|p| {
        p.take_back()?;
        super::check(p, &stamp)?;
        if !crate::collision_world::current(p, view).is_some_and(|now| Arc::ptr_eq(&now, &set)) {
            return Err(AppError::conflict("Collision changed while sampling"));
        }
        let board = Board::read(p, &state, stamp)?;
        let mut changes = Vec::new();
        let mut ignored = 0;
        for assignment in result.assigned {
            let item = board.items.get(&ids[assignment.i]).ok_or_else(super::stale)?;
            if item.part.uses_alternate() && !alternate {
                ignored += 1;
            }
            if let Some(draw) = &item.stored[0] {
                write(&mut changes, item, draw, assignment.draw, alternate);
            }
            if let (Some(field), Some(groups)) = (&item.stored[1], assignment.display) {
                write(&mut changes, item, field, groups, alternate);
            }
        }
        let mut characters = 0;
        if !settings.fill {
            for i in board.items.values().filter(|i| {
                map.is_none_or(|m| i.map == m)
                    && matches!(i.part.role, Some(Role::Player | Role::Enemy | Role::DummyEnemy))
            }) {
                let mut cleared = false;
                for name in ["DrawGroups", "DisplayGroups", "AltDrawGroups", "AltDisplayGroups"] {
                    if !alternate && name.starts_with("Alt") {
                        continue;
                    }
                    let field = i.part.array(name).or_else(|| {
                        if name == "DisplayGroups" {
                            i.part.array("DispGroups")
                        } else {
                            None
                        }
                    });
                    let Some(field) = field else { continue };
                    if field.words.iter().all(|&w| w == 0) || field.words.iter().all(|&w| w == u32::MAX) {
                        continue;
                    }
                    changes.retain(|g| g.object != i.id || g.path != field.path);
                    changes.extend(field.change(i.id, vec![0; field.words.len()]));
                    cleared = true;
                }
                characters += usize::from(cleared);
            }
        }
        let stale_connections = if settings.fill { Vec::new() } else { connect::stale(&board, map) };
        cx.check()?;
        let changed = super::apply(p, changes)?;
        super::sync(p, view)?;
        Ok(AutoResult { counts: result.counts, stale_connections, characters, alternate_ignored: ignored, changed })
    })
}

#[derive(Serialize, TS)]
pub(super) struct Neighbour {
    name: String,
    draw: Option<nearby::Suggestion>,
    display: Option<nearby::Suggestion>,
}
pub(super) fn nearby(
    board: &Board,
    count: usize,
    agreement: f32,
    display: bool,
    changes: &mut Vec<NewGroups>,
) -> Result<Vec<Neighbour>> {
    if !(0.0..=1.0).contains(&agreement) || count == 0 {
        return Err(AppError::invalid("Invalid neighbour settings"));
    }
    let targets = board.targets(EditSet::Main);
    let excluded: HashSet<_> = targets.iter().map(|i| i.owner).chain(board.stamp.selection.iter().copied()).collect();
    let candidates: Vec<_> = board.items.values().filter(|i| i.id == i.owner && !excluded.contains(&i.id)).collect();
    let mut results = Vec::new();
    for target in targets {
        let owner = &board.items[&target.owner];
        let mut suggestions = [None, None];
        for (index, stored) in target.pair.iter().enumerate() {
            let Some(field) = stored else { continue };
            if index == 1 && (!display || !owner.collision()) {
                continue;
            }
            let possible = candidates.iter().filter_map(|i| {
                if i.map != owner.map || (index == 1 && !i.collision()) {
                    return None;
                }
                let words = i.stored[index].as_ref()?.words.as_slice();
                if words.iter().all(|&w| w == 0) || (index == 0 && words.iter().all(|&w| w == u32::MAX)) {
                    return None;
                }
                Some((i.bounds, words))
            });
            let Some(next) = nearby::suggest(owner.bounds, possible, count, agreement, field.words.len()) else {
                break;
            };
            changes.extend(field.change(owner.id, next.groups.clone()));
            suggestions[index] = Some(next);
        }
        let [draw, display] = suggestions;
        results.push(Neighbour { name: owner.name.clone(), draw, display });
    }
    Ok(results)
}
