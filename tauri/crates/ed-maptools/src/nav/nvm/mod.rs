//! Demon's Souls and DS1 room entities and route graph. A connection edits the MCG and
//! the paired MCP adjacency in one snapshot, including rooms shared with other maps.

pub(super) mod models;
use super::{
    data::{stale, Edited},
    display::{point, xyz, Hit, Mode},
    Session,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Vector3;
use sb_navmesh::nav_nvm::{self as nvm, NvmMap};
use sb_settings::Localization;
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Default, Clone)]
pub struct State {
    pub selection: nvm::overlay::Selection,
    pub remove: bool,
}

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum NvmAction {
    ChooseEntity { entity: Option<usize> },
    AddEntity { id: i32 },
    SetEntity { id: i32 },
    Membership { remove: bool },
    DeleteEntity,
    Node { node: usize, frame: bool },
    AddNode,
    DeleteNode,
    MoveNode { position: [f32; 3] },
    Connect { node: usize },
    Highlight { edge: Option<usize> },
    Cost { edge: usize, cost: f32 },
    DeleteEdge { edge: usize },
    Refresh,
    LinkRoom,
    MarkGates { room: usize, tolerance: f32 },
}

#[derive(Serialize, TS)]
pub struct GraphEdge {
    index: usize,
    other: i32,
    room: i32,
    name: Option<String>,
    map: u32,
    cost: Option<f32>,
    distance: Option<f32>,
}

#[derive(Serialize, TS)]
pub struct GraphNode {
    index: usize,
    position: [f32; 3],
    unknowns: [i32; 2],
    edges: Vec<GraphEdge>,
    gates: Vec<(usize, usize)>,
}

#[derive(Serialize, TS)]
pub struct RoomBox {
    index: usize,
    min: [f32; 3],
    max: [f32; 3],
    connections: Vec<String>,
}

#[derive(Serialize, TS)]
pub struct NvmInfo {
    entities: Vec<(i32, usize)>,
    entity: Option<usize>,
    remove: bool,
    node: Option<GraphNode>,
    edge: Option<usize>,
    room: Option<RoomBox>,
    graph: bool,
}

pub fn page(s: &Session) -> Option<NvmInfo> {
    let map = s.source.nvm().ok()?;
    let selected = s.nvm.selection;
    let picked = s.pick.map(|hit| hit.face.entry);
    let name = |i: i32| map.room_of_mcp(i as usize).map(|r| map.rooms[r].part.name.clone());
    let room = picked.and_then(|r| {
        let i = map.mcp_index(r)?;
        let room = map.mcp.as_ref()?.rooms.get(i)?;
        Some(RoomBox {
            index: i,
            min: xyz(room.bounding_box_min),
            max: xyz(room.bounding_box_max),
            connections: room
                .connected_room_indices
                .iter()
                .map(|&v| name(v).unwrap_or_else(|| v.to_string()))
                .collect(),
        })
    });
    let node = selected.node.and_then(|index| {
        let mcg = map.mcg.as_ref()?;
        let node = mcg.nodes.get(index)?;
        let edges = node
            .connected_edge_indices
            .iter()
            .filter_map(|&i| {
                let edge = mcg.edges.get(i as usize)?;
                let other = if edge.node_index_a as usize == index { edge.node_index_b } else { edge.node_index_a };
                let distance =
                    mcg.nodes.get(other as usize).map(|n| n.position.distance(node.position)).filter(|v| v.is_finite());
                Some(GraphEdge {
                    index: i as usize,
                    other,
                    room: edge.mcp_room_index,
                    name: name(edge.mcp_room_index),
                    map: edge.map_id,
                    cost: edge.unk20.is_finite().then_some(edge.unk20),
                    distance,
                })
            })
            .collect();
        Some(GraphNode {
            index,
            position: xyz(node.position),
            unknowns: [node.unk18, node.unk1c],
            edges,
            gates: nvm::node_triangles(map, index),
        })
    });
    let entities = picked
        .and_then(|r| map.nvm(r))
        .map(|room| room.entities.iter().map(|e| (e.entity_id, e.triangle_indices.len())).collect())
        .unwrap_or_default();
    Some(NvmInfo {
        entities,
        entity: selected.entity.filter(|(r, _)| Some(*r) == picked).map(|(_, i)| i),
        remove: s.nvm.remove,
        node,
        edge: selected.edge,
        room,
        graph: map.mcg.is_some(),
    })
}

pub fn prune(s: &mut Session) {
    let Ok(map) = s.source.nvm() else { return };
    let selected = &mut s.nvm.selection;
    selected.entity = selected.entity.filter(|&(room, index)| {
        s.pick.is_some_and(|h| h.face.entry == room) && map.nvm(room).is_some_and(|data| index < data.entities.len())
    });
    selected.node = selected.node.filter(|&node| map.mcg.as_ref().is_some_and(|g| node < g.nodes.len()));
    selected.edge = selected.edge.filter(|&edge| belongs(map, selected.node, edge));
    if (s.display.mode == Mode::Entity && selected.entity.is_none())
        || (s.display.mode == Mode::Connect && selected.node.is_none())
        || (s.display.mode == Mode::Node && map.mcg.is_none())
    {
        s.display.mode = Mode::Off
    }
}

fn belongs(map: &NvmMap, node: Option<usize>, edge: usize) -> bool {
    let Some(index) = node else { return false };
    let Some(graph) = &map.mcg else { return false };
    graph.edges.get(edge).is_some_and(|e| index == e.node_index_a as usize || index == e.node_index_b as usize)
        && graph.nodes.get(index).is_some_and(|n| n.connected_edge_indices.contains(&(edge as i32)))
}

fn replace_entity(
    map: &NvmMap,
    room: usize,
    entity: Option<usize>,
    id: i32,
    triangles: Option<&[i32]>,
) -> Result<Edited> {
    let file = map.rooms.get(room).and_then(|r| r.file.as_ref()).ok_or_else(stale)?;
    let changed = nvm::with_entity(map.nvm(room).ok_or_else(stale)?, entity, id, triangles)?;
    let mut next = map.clone();
    next.files.insert(file.clone(), changed);
    Ok(Edited::Nvm(Box::new(next)))
}

pub fn membership(cx: &TaskContext, s: &mut Session, hit: Hit) -> Result<Option<Edited>> {
    let (room, index) = s.nvm.selection.entity.ok_or_else(stale)?;
    if room != hit.face.entry {
        return Err(AppError::invalid(cx.shared().get::<Localization>().get("MAP_Navigation_Nvm_Entity_Other_Room")));
    }
    s.pick(Some(hit))?;
    let map = s.source.nvm()?;
    let e = map.nvm(room).and_then(|n| n.entities.get(index)).ok_or_else(stale)?;
    let t = i32::try_from(hit.face.face).map_err(|_| stale())?;
    let mut triangles = e.triangle_indices.clone();
    if triangles.contains(&t) != s.nvm.remove {
        return Ok(None);
    }
    if s.nvm.remove {
        triangles.retain(|i| *i != t)
    } else {
        triangles.push(t)
    }
    replace_entity(map, room, Some(index), e.entity_id, Some(&triangles)).map(Some)
}

pub fn apply(
    cx: &TaskContext,
    s: &mut Session,
    edit: NvmAction,
    frame: &mut Option<BoundingBox>,
) -> Result<Option<Edited>> {
    let map = s.source.nvm()?;
    let graph = || map.mcg.as_ref().ok_or_else(stale);
    let text = cx.shared().get::<Localization>();
    let picked = s.pick;
    let room = || picked.map(|p| p.face.entry).filter(|&r| map.nvm(r).is_some()).ok_or_else(stale);
    let sel = &mut s.nvm.selection;
    match edit {
        NvmAction::ChooseEntity { entity } => {
            let r = room()?;
            if entity.is_some_and(|i| map.nvm(r).is_none_or(|mesh| i >= mesh.entities.len())) {
                return Err(stale());
            }
            sel.entity = entity.map(|i| (r, i));
            return Ok(None);
        }
        NvmAction::Membership { remove } => {
            if sel.entity.is_none() {
                return Err(stale());
            }
            s.nvm.remove = remove;
            return Ok(None);
        }
        NvmAction::AddEntity { id } => {
            let r = room()?;
            let face = picked.ok_or_else(stale)?.face.face as i32;
            let change = replace_entity(map, r, None, id, Some(&[face]))?;
            sel.entity = Some((r, map.nvm(r).ok_or_else(stale)?.entities.len()));
            return Ok(Some(change));
        }
        NvmAction::SetEntity { id } => {
            let (r, index) = sel.entity.ok_or_else(stale)?;
            let entity = map.nvm(r).and_then(|m| m.entities.get(index)).ok_or_else(stale)?;
            return replace_entity(map, r, Some(index), id, Some(&entity.triangle_indices)).map(Some);
        }
        NvmAction::DeleteEntity => {
            let (r, index) = sel.entity.take().ok_or_else(stale)?;
            return replace_entity(map, r, Some(index), 0, None).map(Some);
        }
        NvmAction::Node { node, frame: look } => {
            let p = graph()?.nodes.get(node).ok_or_else(stale)?.position;
            point(xyz(p))?;
            sel.node = Some(node);
            sel.edge = None;
            if look {
                let d = Vector3::ONE;
                *frame = Some(BoundingBox::new(p - d, p + d));
            }
            return Ok(None);
        }
        NvmAction::Highlight { edge } => {
            if edge.is_some_and(|e| !belongs(map, sel.node, e)) {
                return Err(stale());
            }
            sel.edge = edge;
            return Ok(None);
        }
        NvmAction::Cost { edge, .. } | NvmAction::DeleteEdge { edge } if !belongs(map, sel.node, edge) => {
            return Err(stale())
        }
        _ => {}
    }
    let mut next = map.clone();
    let node = sel.node;
    match edit {
        NvmAction::AddNode => {
            let p = point(picked.ok_or_else(stale)?.point)?;
            let after = nvm::with_node(graph()?, p)?;
            sel.node = Some(after.nodes.len() - 1);
            sel.edge = None;
            next.mcg = Some(after);
        }
        NvmAction::DeleteNode => {
            next.mcg = Some(nvm::without_node(graph()?, node.ok_or_else(stale)?)?);
            sel.edge = None;
            sel.node = None;
        }
        NvmAction::MoveNode { position } => {
            next.mcg = Some(nvm::with_node_position(graph()?, node.ok_or_else(stale)?, point(position)?)?)
        }
        NvmAction::Connect { node: other } => {
            let (a, b) = (node.ok_or_else(stale)?, other);
            let mcg = graph()?;
            let from = mcg.nodes.get(a).ok_or_else(stale)?;
            let to = mcg.nodes.get(b).ok_or_else(stale)?;
            if a == b {
                return Err(stale());
            }
            if mcg.edges.iter().any(|e| {
                let pair = (e.node_index_a as usize, e.node_index_b as usize);
                pair == (a, b) || pair == (b, a)
            }) {
                return Err(AppError::invalid(text.format("MAP_Navigation_Nvm_Connect_Exists", &[&a, &b])));
            }
            let rooms = nvm::node_triangles(map, a).into_iter().map(|(r, _)| r).collect::<HashSet<_>>();
            let shared = nvm::node_triangles(map, b)
                .into_iter()
                .map(|(r, _)| r)
                .find(|r| rooms.contains(r))
                .or_else(|| room().ok());
            let (room, mcp_room) = shared
                .and_then(|r| Some((r, map.mcp_index(r)?)))
                .ok_or_else(|| AppError::invalid(text.get("MAP_Navigation_Nvm_Connect_No_Room")))?;
            let after = nvm::with_edge(map, mcg, a, b, mcp_room, from.position.distance(to.position))?;
            next.mcp = Some(nvm::with_connections_of(map.mcp.as_ref().ok_or_else(stale)?, &after, mcp_room));
            next.mcg = Some(after);
            s.message = Some(text.format("MAP_Navigation_Nvm_Connected", &[&a, &b, &map.rooms[room].part.name]));
        }
        NvmAction::Cost { edge, cost } => next.mcg = Some(nvm::with_edge_cost(graph()?, edge, cost)?),
        NvmAction::DeleteEdge { edge } => {
            next.mcg = Some(nvm::without_edge(graph()?, edge)?);
            sel.edge = None;
        }
        NvmAction::Refresh => {
            let mcp = map.mcp.as_ref().ok_or_else(stale)?;
            let after = nvm::with_room_boxes(
                map,
                mcp,
                (0..map.rooms.len()).filter_map(|i| map.nvm(i).map(|mesh| (i, mesh, mesh))),
            );
            let count = mcp.rooms.iter().zip(&after.rooms).filter(|(a, b)| a != b).count();
            if count == 0 {
                s.message = Some(text.get("MAP_Navigation_Nvm_Refresh_Rooms_None").to_owned());
                return Ok(None);
            }
            s.message = Some(text.format("MAP_Navigation_Nvm_Refresh_Rooms_Done", &[&count]));
            next.mcp = Some(after);
        }
        NvmAction::LinkRoom => {
            graph()?;
            let room = room()?;
            let name = &map.rooms[room].part.name;
            let (mcp, mcg, count) = nvm::with_room_linked(map, room, 2.)?;
            if count == 0 && mcp == map.mcp {
                s.message = Some(text.format("MAP_Navigation_Nvm_Room_Link_None", &[name]));
                return Ok(None);
            }
            s.message = Some(text.format("MAP_Navigation_Nvm_Room_Linked", &[name, &count]));
            next.mcp = mcp;
            next.mcg = mcg;
        }
        NvmAction::MarkGates { room, tolerance } => {
            let target = map.rooms.get(room).filter(|_| map.nvm(room).is_some()).ok_or_else(stale)?;
            let (changes, count) = nvm::mark_gates(map, room, tolerance)?;
            if changes.is_empty() {
                s.message = Some(text.format("MAP_Navigation_Nvm_Mark_Gates_None", &[&target.part.name]));
                return Ok(None);
            }
            s.message = Some(text.format("MAP_Navigation_Nvm_Mark_Gates_Done", &[&count, &changes.len()]));
            next.files.extend(changes);
        }
        _ => return Err(stale()),
    }
    Ok(Some(Edited::Nvm(Box::new(next))))
}
