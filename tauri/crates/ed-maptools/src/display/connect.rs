//! Display masks scoped by loaded map. On older layouts the back mask can
//! reveal nearby scenery even when the character mask is narrower.
use super::{
    board::{Board, Item},
    State,
};
use ed_map::{entities::Role, placement_rules::connects::names_map};
use indexmap::IndexMap;
use sb_contract::{AppError, DocId, ProjectType, Result};
use sb_viewport::{DisplayGroups, DisplayMask};
use serde::Serialize;
use ts_rs::TS;

pub(super) fn union(into: &mut [u32], from: &[u32]) {
    for (a, b) in into.iter_mut().zip(from) {
        *a |= *b;
    }
}

#[derive(Default, Serialize, TS)]
pub(super) struct Scope {
    pub collision: String,
    pub connect: Option<String>,
    pub shown: Vec<String>,
    pub extra: Vec<String>,
    #[serde(skip)]
    pub linked: Vec<u32>,
    pub navmeshes: usize,
    pub unplaced: usize,
}
type Masks = IndexMap<DocId, Vec<u32>>;

struct Connection {
    map: DocId,
    target: [u8; 4],
    wildcards: bool,
    collision: String,
    groups: Vec<u32>,
}
impl Connection {
    fn read(i: &Item) -> Option<Self> {
        if !i.connects() {
            return None;
        }
        let value = i.part.value("MapID")?;
        let mut target = [0u8; 4];
        for (n, b) in target.iter_mut().enumerate() {
            *b = value.item(n)?.as_integer()? as u8;
        }
        Some(Self {
            map: i.map,
            target,
            wildcards: !i.part.has("DisplayGroupStruct"),
            collision: i.part.value("CollisionName")?.as_str()?.to_string(),
            groups: i.part.connect()?.words,
        })
    }
    fn matches(&self, map: DocId, name: &str) -> bool {
        self.map != map && names_map(self.target, name, self.wildcards)
    }
    fn add(&self, board: &Board, masks: &mut Masks) {
        for (&map, groups) in masks.iter_mut() {
            if self.matches(map, &board.maps[&map]) {
                union(groups, &self.groups);
            }
        }
    }
}

pub(super) fn start(board: &Board, state: &mut State, connect: bool) -> Result<()> {
    let selected = if connect {
        board.selected().find(|i| i.connects())
    } else {
        board.selected().next().and_then(|i| board.items.get(&i.owner))
    }
    .ok_or_else(|| AppError::invalid("Select a collision or a part standing on it"))?;
    let origin = if connect {
        let link = Connection::read(selected).ok_or_else(|| AppError::invalid("This connect has no target mask"))?;
        if !board.maps.iter().any(|(&id, name)| link.matches(id, name)) {
            return Err(AppError::refused("Load the map named by this connection first"));
        }
        board
            .items
            .values()
            .find(|i| i.map == link.map && i.collision() && i.name == link.collision)
            .ok_or_else(|| AppError::not_found("The collision named by the connection is missing"))?
    } else {
        selected
    };
    let loaded = origin.loaded.as_ref().ok_or_else(|| AppError::refused("The selection has no display groups"))?;
    let shown = if origin.collision() {
        loaded.ground()
    } else {
        if origin.stored[1].is_none() {
            return Err(AppError::refused("The selection has no display groups"));
        }
        &loaded.display
    };
    state.shown.fill(0);
    union(&mut state.shown, shown);
    state.from = origin.collision().then_some((origin.id, connect.then_some(selected.id)));
    Ok(())
}

pub(super) fn resolve(board: &Board, state: &State) -> (DisplayGroups, Option<Scope>) {
    let mut display = DisplayGroups {
        mask: Some(DisplayMask { groups: state.shown.clone(), ..Default::default() }),
        ..Default::default()
    };
    let Some((id, link)) = state.from else { return (display, None) };
    let Some(origin) = board.items.get(&id).filter(|i| i.collision()) else { return (display, None) };
    if link.is_some_and(|id| !board.items.contains_key(&id)) {
        return (display, None);
    }
    let mut scope = Scope {
        collision: origin.name.clone(),
        connect: link.map(|id| board.items[&id].name.clone()),
        shown: vec![board.maps[&origin.map].clone()],
        ..Default::default()
    };
    let connections: Vec<_> = board.items.values().filter_map(Connection::read).collect();
    let mut draw: Masks = board
        .maps
        .keys()
        .map(|&id| (id, if id == origin.map { state.shown.clone() } else { vec![0; board.width] }))
        .collect();
    let add = |part: &Item, masks: &mut Masks| {
        for link in connections.iter().filter(|c| c.map == part.map && c.collision == part.name) {
            link.add(board, masks);
        }
    };
    add(origin, &mut draw);
    for (&map, groups) in &draw {
        if map != origin.map && groups.iter().any(|&v| v != 0) {
            scope.shown.push(board.maps[&map].clone());
        }
    }
    scope.shown[1..].sort();
    let use_back = origin.part.has("NvmGroups") && !matches!(board.game, ProjectType::DS2 | ProjectType::DS2S);
    let mut back = draw.clone();
    if use_back {
        if origin.bounds.min == origin.bounds.max {
            scope.unplaced += 1;
        } else {
            for &map in board.maps.keys() {
                let mut near = vec![0; board.width];
                for item in board.items.values().filter(|i| i.map == map && i.part.role == Some(Role::Navmesh)) {
                    let Some(groups) = item.part.array("NvmGroups") else { continue };
                    if item.bounds.min == item.bounds.max {
                        scope.unplaced += 1;
                        continue;
                    }
                    if super::nearby::gap(origin.bounds, item.bounds) > 20. {
                        continue;
                    }
                    scope.navmeshes += 1;
                    union(&mut near, &groups.words);
                }
                if near.iter().all(|&w| w == 0) {
                    continue;
                }
                for item in board.items.values().filter(|i| i.map == map && i.collision()) {
                    let Some(groups) = item.part.array("NvmGroups") else { continue };
                    if !groups.words.iter().zip(&near).any(|(a, b)| a & b != 0) {
                        continue;
                    }
                    let Some(loaded) = board.render(item) else { continue };
                    let shown = loaded.ground();
                    let held = &mut back[&map];
                    if item.id != id && held.iter().zip(shown).any(|(a, b)| b & !a != 0) {
                        scope.extra.push(item.name.clone());
                        scope.linked.push(item.id);
                    }
                    union(held, shown);
                    add(item, &mut back);
                }
            }
        }
    }
    for (map, groups) in back {
        if use_back || map != origin.map {
            display.overrides.insert(
                map.0,
                DisplayMask {
                    groups,
                    character_groups: use_back.then(|| draw[&map].clone()),
                    hides_all_when_empty: use_back,
                },
            );
        }
    }
    (display, Some(scope))
}

pub(super) fn stale(board: &Board, rebuilt: Option<DocId>) -> Vec<String> {
    board
        .items
        .values()
        .filter(|i| {
            let Some(link) = Connection::read(i) else { return false };
            link.groups.iter().any(|&w| w != 0)
                && board.maps.iter().any(|(&id, name)| rebuilt.is_none_or(|m| m == id) && link.matches(id, name))
        })
        .map(|i| i.name.clone())
        .collect()
}
