//! Edits of NVM files, and what follows them in the MCP and the MCG.

use std::collections::{BTreeMap, HashMap};

use sb_io::Vector3;
use sb_nav::mcg::{Edge, Node};
use sb_nav::nvm::Entity;
use sb_nav::{Mcg, Nvm};

use super::geometry::{centre, is_gate, neighbours_of, placed_box, room_box, root_padding, triangle};
use super::{boxes, NvmMap};

/// An edge finds its gate triangles this far from its nodes, in metres.
const GATE_REACH: f32 = 2.0;

/// An NVM with its vertices elsewhere, and new boxes. `None` for another number of vertices.
pub fn with_vertices(nvm: &Nvm, vertices: &[Vector3]) -> Option<Nvm> {
    if nvm.vertices.len() != vertices.len() {
        return None;
    }
    let mut moved = Nvm { vertices: vertices.to_vec(), ..nvm.clone() };
    boxes::rebuild(&mut moved, root_padding(nvm));
    Some(moved)
}

/// Changes an entity's ID and triangles, or adds one if there is none with that number.
pub fn set_entity(nvm: &mut Nvm, entity: usize, entity_id: i32, triangles: &[i32]) {
    let mut triangle_indices = triangles.to_vec();
    triangle_indices.sort_unstable();
    triangle_indices.dedup();
    let changed = Entity { entity_id, triangle_indices };
    match nvm.entities.get_mut(entity) {
        Some(entity) => *entity = changed,
        None => nvm.entities.push(changed),
    }
}

/// Fits the boxes of MCP rooms to their NVMs after an edit: each room with its NVM as it was. A room keeps its own space
/// below and above if its box fitted before. Returns whether anything changed.
pub fn fit_room_boxes(map: &mut NvmMap, before: &[(usize, &Nvm)]) -> bool {
    let mut is_changed = false;
    for &(room, before) in before {
        let (Some(index), Some(after)) = (map.mcp_room_of(room), map.nvm(room)) else { continue };
        let world = &map.rooms[room].world;
        let Some(mcp) = &map.mcp else { continue };
        let current = &mcp.rooms[index];
        let (low, high) = placed_box(before, world);
        let (old_low, old_high) = (current.bounding_box_min, current.bounding_box_max);
        let (below, above) = (low.y - old_low.y, old_high.y - high.y);
        let fits =
            is_beside((low, high), (old_low, old_high)) && (0.0..=3.0).contains(&below) && (0.0..=3.0).contains(&above);
        let (low, high) = room_box(after, world, if fits { below } else { 1.0 }, if fits { above } else { 1.0 });
        if (low, high) != (old_low, old_high) {
            if let Some(mcp) = &mut map.mcp {
                (mcp.rooms[index].bounding_box_min, mcp.rooms[index].bounding_box_max) = (low, high);
            }
            is_changed = true;
        }
    }
    is_changed
}

/// Whether two boxes have the same sides, seen from above.
pub(crate) fn is_beside(a: (Vector3, Vector3), b: (Vector3, Vector3)) -> bool {
    let is_near = |a: f32, b: f32| (a - b).abs() < 0.1;
    is_near(a.0.x, b.0.x) && is_near(a.1.x, b.1.x) && is_near(a.0.z, b.0.z) && is_near(a.1.z, b.1.z)
}

/// The gate triangles that a node is on, with their rooms, as its edges name them.
pub fn node_triangles(map: &NvmMap, node: usize) -> Vec<(usize, i32)> {
    let mut found = Vec::new();
    let Some((mcg, edges)) = map.mcg.as_ref().and_then(|mcg| Some((mcg, &mcg.nodes.get(node)?.connected_edge_indices)))
    else {
        return found;
    };
    for edge in edges.iter().filter_map(|&e| mcg.edges.get(usize::try_from(e).ok()?)) {
        let room = map.room_of_mcp(edge.mcp_room_index);
        let Some((room, nvm)) = room.and_then(|room| Some((room, map.nvm(room)?))) else { continue };
        let triangles = if edge.node_index_a == node as i32 {
            &edge.unk_indices_a
        } else if edge.node_index_b == node as i32 {
            &edge.unk_indices_b
        } else {
            continue;
        };
        for &t in triangles {
            if triangle(nvm, t).is_some() && !found.contains(&(room, t)) {
                found.push((room, t));
            }
        }
    }
    found
}

/// Moves the nodes with the gate triangles they are on after an edit: each room with its NVM as it was. Returns how many
/// moved.
pub fn follow_gates(map: &mut NvmMap, before: &HashMap<usize, &Nvm>) -> usize {
    let mut moved = BTreeMap::new();
    let Some(mcg) = map.mcg.as_ref().filter(|_| !before.is_empty()) else { return 0 };
    for (n, node) in mcg.nodes.iter().enumerate() {
        let triangles = node_triangles(map, n);
        let mut sum = Vector3::ZERO;
        let mut is_changed = false;
        for &(room, t) in &triangles {
            let place = |nvm: &Nvm| Some(centre(triangle(nvm, t)?, &nvm.vertices)?.transform(&map.rooms[room].world));
            let Some(old) = before.get(&room) else { continue };
            if let (Some(now), Some(old)) = (map.nvm(room).and_then(place), place(old)) {
                sum += now - old;
                is_changed = true;
            }
        }
        let offset = sum / triangles.len() as f32;
        if is_changed && offset.length_squared() > 1e-12 {
            moved.insert(n, node.position + offset);
        }
    }
    if let Some(mcg) = &mut map.mcg {
        move_nodes(mcg, &moved);
    }
    moved.len()
}

/// Moves a node. The costs of its edges grow or shrink with their lengths.
pub fn move_node(mcg: &mut Mcg, node: usize, position: Vector3) {
    move_nodes(mcg, &BTreeMap::from([(node, position)]));
}

fn move_nodes(mcg: &mut Mcg, moved: &BTreeMap<usize, Vector3>) {
    let before: Vec<_> = mcg.nodes.iter().map(|node| node.position).collect();
    for (&node, &position) in moved {
        if let Some(node) = mcg.nodes.get_mut(node) {
            node.position = position;
        }
    }
    for edge in &mut mcg.edges {
        let ends =
            [edge.node_index_a, edge.node_index_b].map(|n| usize::try_from(n).ok().filter(|&n| n < before.len()));
        let [Some(a), Some(b)] = ends else { continue };
        let old = before[a].distance(before[b]);
        if (moved.contains_key(&a) || moved.contains_key(&b)) && old > 1e-4 {
            edge.unk20 *= mcg.nodes[a].position.distance(mcg.nodes[b].position) / old;
        }
    }
}

/// Removes an edge of the graph. Later ones move down.
pub fn remove_edge(mcg: &mut Mcg, edge: usize) {
    mcg.edges.remove(edge);
    let edge = edge as i32;
    for node in &mut mcg.nodes {
        while let Some(i) = node.connected_edge_indices.iter().position(|&e| e == edge) {
            node.connected_edge_indices.remove(i);
            if i < node.connected_node_indices.len() {
                node.connected_node_indices.remove(i);
            }
        }
        node.connected_edge_indices.iter_mut().for_each(|e| *e -= i32::from(*e > edge));
    }
}

/// Adds an edge between two nodes through a room of the MCP, with the gate triangles of the room near them.
pub fn add_edge(map: &mut NvmMap, nodes: [usize; 2], mcp_room: usize, cost: f32) {
    let [a, b] = [nodes[0].min(nodes[1]), nodes[0].max(nodes[1])];
    let room = map.room_of_mcp(mcp_room as i32);
    let Some(mcg) = map.mcg.as_ref().filter(|mcg| b < mcg.nodes.len()) else { return };
    let gates =
        |node: usize| room.map_or_else(Vec::new, |room| gate_triangles_near(map, room, mcg.nodes[node].position));
    let edge = Edge {
        node_index_a: a as i32,
        node_index_b: b as i32,
        mcp_room_index: mcp_room as i32,
        map_id: map.mcp.as_ref().and_then(|mcp| mcp.rooms.get(mcp_room)).map_or(map.map_uid, |room| room.map_id),
        unk20: cost,
        unk_indices_a: gates(a),
        unk_indices_b: gates(b),
    };
    let Some(mcg) = &mut map.mcg else { return };
    let index = mcg.edges.len() as i32;
    mcg.edges.push(edge);
    let connect = |node: &mut Node, other: usize| {
        node.connected_node_indices.push(other as i32);
        node.connected_edge_indices.push(index);
    };
    connect(&mut mcg.nodes[a], b);
    connect(&mut mcg.nodes[b], a);
}

/// The gate of a room that is nearest to a point, if it is within 2 metres: the gate triangle there and all that are joined
/// to it, in order.
pub fn gate_triangles_near(map: &NvmMap, room: usize, point: Vector3) -> Vec<i32> {
    let Some(nvm) = map.nvm(room) else { return Vec::new() };
    let mut best = (None, GATE_REACH);
    for (t, gate) in nvm.triangles.iter().enumerate().filter(|(_, t)| is_gate(t)) {
        let distance = centre(gate, &nvm.vertices).map(|at| at.transform(&map.rooms[room].world).distance(point));
        if let Some(distance) = distance.filter(|&distance| distance <= best.1) {
            best = (Some(t as i32), distance);
        }
    }
    let mut gate: Vec<_> = best.0.into_iter().collect();
    let mut next = 0;
    while let Some(t) = gate.get(next).and_then(|&t| triangle(nvm, t)) {
        for n in neighbours_of(t) {
            if triangle(nvm, n).is_some_and(is_gate) && !gate.contains(&n) {
                gate.push(n);
            }
        }
        next += 1;
    }
    gate.sort_unstable();
    gate
}
