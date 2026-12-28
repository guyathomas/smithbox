//! Edits return independent copies so the editor can undo a change to several files as a unit.

use std::collections::{HashMap, HashSet};

use sb_io::{Error, Matrix4x4, Result, Vector3};
use sb_nav::mcg::{Edge, Node};
use sb_nav::mcp::Room;
use sb_nav::nvm::Entity;
use sb_nav::{Mcg, Mcp, Nvm};

use super::{boxes, centre, gate_triangles_near, NvmMap};

fn finite(p: Vector3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

pub fn with_flags(nvm: &Nvm, flags: impl IntoIterator<Item = (usize, u16)>) -> Result<Nvm> {
    let mut copy = nvm.clone();
    for (i, value) in flags {
        copy.triangles.get_mut(i).ok_or_else(|| Error::invalid_data("Triangle outside NVM"))?.flags = value;
    }
    Ok(copy)
}

pub fn with_vertices(nvm: &Nvm, vertices: &[Vector3]) -> Result<Nvm> {
    if vertices.len() != nvm.vertices.len() || !vertices.iter().copied().all(finite) {
        return Err(Error::invalid_data("Unexpected number of vertices or non-finite NVM position"));
    }
    let mut copy = nvm.clone();
    copy.vertices.copy_from_slice(vertices);
    boxes::rebuild_boxes(&mut copy, boxes::root_padding(nvm))?;
    Ok(copy)
}

/// An absent slot creates an entity. An existing slot with no triangle list deletes one.
/// Never turn a stale update into an insertion.
pub fn with_entity(nvm: &Nvm, entity: Option<usize>, entity_id: i32, triangles: Option<&[i32]>) -> Result<Nvm> {
    if entity.is_some_and(|i| i >= nvm.entities.len()) || (entity.is_none() && triangles.is_none()) {
        return Err(Error::invalid_data("Entity outside NVM"));
    }
    if triangles.is_some_and(|list| list.iter().any(|&t| t as usize >= nvm.triangles.len())) {
        return Err(Error::invalid_data("Entity triangle outside NVM"));
    }
    let mut copy = nvm.clone();
    if let Some(triangles) = triangles {
        let mut triangle_indices = triangles.to_vec();
        triangle_indices.sort_unstable();
        triangle_indices.dedup();
        let value = Entity { entity_id, triangle_indices };
        if let Some(i) = entity {
            copy.entities[i] = value;
        } else {
            copy.entities.push(value);
        }
    } else if let Some(i) = entity {
        copy.entities.remove(i);
    }
    Ok(copy)
}

/// Keep custom vertical margins on MCP rooms whose boxes still fit the original placed NVM.
pub fn with_room_boxes<'a>(map: &NvmMap, mcp: &Mcp, rooms: impl IntoIterator<Item = (usize, &'a Nvm, &'a Nvm)>) -> Mcp {
    let mut copy = mcp.clone();
    for (room, before, after) in rooms {
        let Some(current) = map.mcp_index(room).and_then(|i| copy.rooms.get_mut(i)) else { continue };
        let Some(part) = map.rooms.get(room).map(|r| &r.part) else { continue };
        let (lo, hi) = boxes::placed(before.root_box.min_value_corner, before.root_box.max_value_corner, &part.world);
        let min = current.bounding_box_min;
        let max = current.bounding_box_max;
        let below = lo.y - min.y;
        let above = max.y - hi.y;
        let fits = (lo.x - min.x).abs() < 0.1
            && (hi.x - max.x).abs() < 0.1
            && (lo.z - min.z).abs() < 0.1
            && (hi.z - max.z).abs() < 0.1
            && (0.0..=3.).contains(&below)
            && (0.0..=3.).contains(&above);
        (current.bounding_box_min, current.bounding_box_max) =
            boxes::room_box(after, &part.world, if fits { below } else { 1. }, if fits { above } else { 1. });
    }
    copy
}

pub fn node_triangles(map: &NvmMap, node: usize) -> Vec<(usize, usize)> {
    let mut list = Vec::new();
    let Some(mcg) = &map.mcg else { return list };
    let Some(n) = mcg.nodes.get(node) else { return list };
    for &e in &n.connected_edge_indices {
        let Some(edge) = mcg.edges.get(e as usize) else { continue };
        let Some(room) = map.room_of_mcp(edge.mcp_room_index as usize) else { continue };
        let Some(nvm) = map.nvm(room) else { continue };
        let triangles = if edge.node_index_a as usize == node {
            &edge.unk_indices_a
        } else if edge.node_index_b as usize == node {
            &edge.unk_indices_b
        } else {
            continue;
        };
        for &t in triangles {
            let triangle = (room, t as usize);
            if triangle.1 < nvm.triangles.len() && !list.contains(&triangle) {
                list.push(triangle);
            }
        }
    }
    list
}

pub(super) fn position(mcg: &Mcg, index: usize) -> Result<Vector3> {
    mcg.nodes.get(index).map(|n| n.position).ok_or_else(|| Error::invalid_data("Node outside MCG"))
}

fn with_positions(mcg: &Mcg, moved: &HashMap<usize, Vector3>) -> Result<Mcg> {
    let mut copy = mcg.clone();
    for (&i, &position) in moved {
        if !finite(position) {
            return Err(Error::invalid_data("Non-finite MCG node position"));
        }
        copy.nodes.get_mut(i).ok_or_else(|| Error::invalid_data("Node outside MCG"))?.position = position;
    }
    for (i, edge) in mcg.edges.iter().enumerate() {
        let (a, b) = (edge.node_index_a as usize, edge.node_index_b as usize);
        if moved.contains_key(&a) || moved.contains_key(&b) {
            let before = position(mcg, a)?.distance(position(mcg, b)?);
            if before > 1e-4 {
                let now = position(&copy, a)?.distance(position(&copy, b)?);
                copy.edges[i].unk20 *= now / before;
                if !copy.edges[i].unk20.is_finite() {
                    return Err(Error::invalid_data("Non-finite MCG edge cost"));
                }
            }
        }
    }
    Ok(copy)
}

/// Carry each gate node by the mean displacement of its distinct triangles. Stationary rooms count too.
pub fn with_nodes_following(map: &NvmMap, mcg: &Mcg, after: &HashMap<usize, &Nvm>) -> Result<(Mcg, usize)> {
    let mut moved = HashMap::new();
    for (i, node) in mcg.nodes.iter().enumerate() {
        let mut sum = Vector3::ZERO;
        let triangles = node_triangles(map, i);
        if triangles.is_empty() {
            continue;
        }
        for &(room, t) in &triangles {
            if let Some(edited) = after.get(&room) {
                let world = &map.rooms[room].part.world;
                let original = map.nvm(room).ok_or_else(|| Error::invalid_data("No NVM for MCG node"))?;
                sum += centre(edited, t)?.transform(world) - centre(original, t)?.transform(world);
            }
        }
        let delta = sum / triangles.len() as f32;
        if delta.length_squared() > 1e-12 {
            moved.insert(i, node.position + delta);
        }
    }
    Ok((with_positions(mcg, &moved)?, moved.len()))
}

pub fn with_node_position(mcg: &Mcg, node: usize, value: Vector3) -> Result<Mcg> {
    with_positions(mcg, &HashMap::from([(node, value)]))
}

pub fn with_edge_cost(mcg: &Mcg, edge: usize, cost: f32) -> Result<Mcg> {
    if !cost.is_finite() {
        return Err(Error::invalid_data("Non-finite MCG edge cost"));
    }
    let mut copy = mcg.clone();
    copy.edges.get_mut(edge).ok_or_else(|| Error::invalid_data("Edge outside MCG"))?.unk20 = cost;
    Ok(copy)
}

/// Reindex both parallel incidence arrays in one pass, preserving the original order.
fn filter_edges(mcg: &mut Mcg, mut keep: impl FnMut(usize, &Edge) -> bool) -> Result<()> {
    let mut remap = Vec::with_capacity(mcg.edges.len());
    let mut next = 0;
    mcg.edges.retain(|e| {
        let retain = keep(remap.len(), e);
        remap.push(retain.then_some(next));
        next += i32::from(retain);
        retain
    });
    for node in &mut mcg.nodes {
        let edges = std::mem::take(&mut node.connected_edge_indices);
        let nodes = std::mem::take(&mut node.connected_node_indices);
        if edges.len() != nodes.len() {
            return Err(Error::invalid_data("Mismatched MCG node and edge arrays"));
        }
        for (e, n) in edges.into_iter().zip(nodes) {
            if let Some(&Some(index)) = remap.get(e as usize) {
                node.connected_edge_indices.push(index);
                node.connected_node_indices.push(n);
            } else if e as usize >= remap.len() {
                return Err(Error::invalid_data("Edge outside MCG"));
            }
        }
    }
    Ok(())
}

pub fn without_edge(mcg: &Mcg, edge: usize) -> Result<Mcg> {
    if edge >= mcg.edges.len() {
        return Err(Error::invalid_data("Edge outside MCG"));
    }
    let mut copy = mcg.clone();
    filter_edges(&mut copy, |i, _| i != edge)?;
    Ok(copy)
}

pub(super) fn add_edge(map: &NvmMap, mcg: &mut Mcg, a: usize, b: usize, mcp_room: usize, cost: f32) -> Result<()> {
    if !cost.is_finite() || mcp_room > i32::MAX as usize {
        return Err(Error::invalid_data("Invalid MCG edge"));
    }
    let (a, b) = (a.min(b), a.max(b));
    let room = map.room_of_mcp(mcp_room);
    let gates = |node| {
        let point = position(mcg, node)?;
        room.map_or_else(|| Ok(Vec::new()), |r| gate_triangles_near(map, r, point, 2.))
    };
    let map_id = map.mcp.as_ref().and_then(|m| m.rooms.get(mcp_room)).map_or(map.map_uid, |r| r.map_id);
    let index = mcg.edges.len() as i32;
    mcg.edges.push(Edge {
        node_index_a: a as i32,
        node_index_b: b as i32,
        map_id,
        mcp_room_index: mcp_room as i32,
        unk20: cost,
        unk_indices_a: gates(a)?,
        unk_indices_b: gates(b)?,
    });
    for (i, j) in [(a, b), (b, a)] {
        mcg.nodes[i].connected_node_indices.push(j as i32);
        mcg.nodes[i].connected_edge_indices.push(index);
    }
    Ok(())
}

pub fn with_edge(map: &NvmMap, mcg: &Mcg, a: usize, b: usize, mcp_room: usize, cost: f32) -> Result<Mcg> {
    let mut copy = mcg.clone();
    add_edge(map, &mut copy, a, b, mcp_room, cost)?;
    Ok(copy)
}

pub fn with_node(mcg: &Mcg, position: Vector3) -> Result<Mcg> {
    if !finite(position) {
        return Err(Error::invalid_data("Non-finite MCG node position"));
    }
    let mut copy = mcg.clone();
    copy.nodes.push(Node { position, ..Default::default() });
    Ok(copy)
}

pub fn without_node(mcg: &Mcg, node: usize) -> Result<Mcg> {
    if node >= mcg.nodes.len() {
        return Err(Error::invalid_data("Node outside MCG"));
    }
    let mut copy = mcg.clone();
    let id = node as i32;
    filter_edges(&mut copy, |_, e| e.node_index_a != id && e.node_index_b != id)?;
    copy.nodes.remove(node);
    for edge in &mut copy.edges {
        edge.node_index_a -= i32::from(edge.node_index_a > id);
        edge.node_index_b -= i32::from(edge.node_index_b > id);
    }
    for n in &mut copy.nodes {
        for index in &mut n.connected_node_indices {
            *index -= i32::from(*index > id);
        }
        n.unk18 -= i32::from(n.unk18 > id);
    }
    Ok(copy)
}

/// The new room follows the last local room, before any trailing rooms of neighbouring maps.
pub fn with_room_added(map: &NvmMap, nvm: &Nvm, world: &Matrix4x4) -> (Option<Mcp>, Option<Mcg>) {
    let mut mcg = map.mcg.clone();
    let Some(mut mcp) = map.mcp.clone() else { return (None, mcg) };
    let at = mcp.rooms.iter().rposition(|r| r.map_id == map.map_uid).map_or(0, |i| i + 1);
    for room in &mut mcp.rooms {
        for i in &mut room.connected_room_indices {
            if *i >= at as i32 {
                *i = i.saturating_add(1)
            }
        }
    }
    let (bounding_box_min, bounding_box_max) = if nvm.vertices.is_empty() {
        (world.translation(), world.translation())
    } else {
        boxes::room_box(nvm, world, 1., 1.)
    };
    mcp.rooms.insert(
        at,
        Room {
            map_id: map.map_uid,
            local_index: map.rooms.len() as i32,
            bounding_box_min,
            bounding_box_max,
            connected_room_indices: Vec::new(),
        },
    );
    if let Some(graph) = &mut mcg {
        for e in &mut graph.edges {
            if e.mcp_room_index >= at as i32 {
                e.mcp_room_index = e.mcp_room_index.saturating_add(1)
            }
        }
    }
    (Some(mcp), mcg)
}

pub fn with_room_removed(map: &NvmMap, room: usize) -> Result<(Option<Mcp>, Option<Mcg>)> {
    if room >= map.rooms.len() {
        return Err(Error::invalid_data("Room outside NVM map"));
    }
    let mut mcp = map.mcp.clone();
    let mut mcg = map.mcg.clone();
    if let (Some(data), Some(at)) = (&mut mcp, map.mcp_index(room)) {
        data.rooms.remove(at);
        let at = at as i32;
        for r in &mut data.rooms {
            if r.map_id == map.map_uid && r.local_index > room as i32 {
                r.local_index -= 1
            }
            r.connected_room_indices.retain(|&i| i != at);
            for i in &mut r.connected_room_indices {
                *i -= i32::from(*i > at);
            }
        }
        if let Some(graph) = &mut mcg {
            filter_edges(graph, |_, e| e.mcp_room_index != at)?;
            for e in &mut graph.edges {
                e.mcp_room_index -= i32::from(e.mcp_room_index > at);
            }
        }
    }
    Ok((mcp, mcg))
}

pub fn with_connections_of(mcp: &Mcp, mcg: &Mcg, room: usize) -> Mcp {
    let mut copy = mcp.clone();
    if room >= copy.rooms.len() {
        return copy;
    }
    let nodes: HashSet<_> = mcg
        .edges
        .iter()
        .filter(|e| e.mcp_room_index as usize == room)
        .flat_map(|e| [e.node_index_a, e.node_index_b])
        .collect();
    for e in &mcg.edges {
        let other = e.mcp_room_index as usize;
        if other == room
            || other >= copy.rooms.len()
            || !(nodes.contains(&e.node_index_a) || nodes.contains(&e.node_index_b))
        {
            continue;
        }
        if copy.rooms[room].connected_room_indices.contains(&(other as i32))
            && copy.rooms[other].connected_room_indices.contains(&(room as i32))
        {
            continue;
        }
        for (i, j) in [(room, other), (other, room)] {
            let indices = &mut copy.rooms[i].connected_room_indices;
            if !indices.contains(&(j as i32)) {
                indices.push(j as i32)
            }
            indices.sort_unstable();
        }
    }
    copy
}
