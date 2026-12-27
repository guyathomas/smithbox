//! What the viewport draws of an [`NvmMap`], and what is under the cursor.

use sb_io::{Matrix4x4, Vector3};
use sb_nav::{Mcg, Nvm};

use super::geometry::{corners, is_gate, neighbours_of, triangle};
use super::NvmMap;
use crate::nav_model::overlay::{
    ray_triangle, FaceHit, Overlay, OverlayBatch, OverlayLayer, OverlayLayers, GATE_SIZE, LIFT,
};

/// Other places for the vertices of a room, while they are being moved.
pub type MovedVertices<'a> = dyn Fn(usize) -> Option<&'a [Vector3]> + 'a;

/// What is chosen, to be drawn over the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NvmSelection {
    /// A room, and the number of an entity in its file
    pub entity: Option<(usize, usize)>,
    pub node: Option<usize>,
    pub edge: Option<usize>,
}

/// The overlay of the rooms that `is_shown` allows.
pub fn build(
    map: &NvmMap,
    layers: OverlayLayers,
    vertices: &MovedVertices,
    is_shown: &dyn Fn(usize) -> bool,
    selection: &NvmSelection,
) -> Overlay {
    let mut overlay = Overlay::default();
    let lift = Vector3::new(0.0, LIFT, 0.0);
    for (r, room, nvm) in map.meshes().filter(|&(r, ..)| is_shown(r)) {
        let local = vertices(r).unwrap_or(&nvm.vertices);
        let placed: Vec<_> = local.iter().map(|vertex| vertex.transform(&room.world) + lift).collect();
        draw_triangles(&mut overlay, layers, nvm, &placed);
        if layers.contains(OverlayLayer::NvmEntities) {
            for (e, entity) in nvm.entities.iter().enumerate() {
                let is_chosen = selection.entity == Some((r, e));
                let layer = if is_chosen { OverlayLayer::Highlight } else { OverlayLayer::NvmEntities };
                for corners in entity.triangle_indices.iter().filter_map(|&t| corners(triangle(nvm, t)?, &placed)) {
                    outline(overlay.batch(layer, 0), corners, lift);
                }
            }
        }
    }
    if layers.contains(OverlayLayer::McpRooms) {
        for room in map.mcp.iter().flat_map(|mcp| &mcp.rooms).filter(|room| room.map_id == map.map_uid) {
            let local = usize::try_from(room.local_index).ok().filter(|&local| local < map.rooms.len());
            // A room without a part is drawn too as long as all are
            if local.map_or_else(|| (0..map.rooms.len()).all(is_shown), is_shown) {
                draw_box(overlay.batch(OverlayLayer::McpRooms, 0), room.bounding_box_min, room.bounding_box_max);
            }
        }
    }
    if let Some(mcg) = &map.mcg {
        draw_graph(&mut overlay, layers, map, mcg, is_shown, selection);
    }
    overlay
}

fn draw_triangles(overlay: &mut Overlay, layers: OverlayLayers, nvm: &Nvm, placed: &[Vector3]) {
    for (t, triangle) in nvm.triangles.iter().enumerate() {
        let Some([a, b, c]) = corners(triangle, placed) else { continue };
        if layers.contains(OverlayLayer::Faces) {
            let batch = overlay.batch(OverlayLayer::Faces, u32::from(triangle.flags));
            batch.triangles.push([a, b, c]);
            batch.face_count += 1;
        }
        for (ends, neighbour) in [[a, b], [b, c], [a, c]].into_iter().zip(neighbours_of(triangle)) {
            let neighbour = usize::try_from(neighbour).ok().filter(|&other| other < nvm.triangles.len());
            let layer = match neighbour {
                None => OverlayLayer::OpenEdges,
                // An inner edge is drawn once
                Some(other) if other > t => OverlayLayer::InnerEdges,
                Some(_) => continue,
            };
            if layers.contains(layer) {
                overlay.batch(layer, 0).lines.push(ends);
            }
        }
        if is_gate(triangle) && layers.contains(OverlayLayer::NvmGates) {
            outline(overlay.batch(OverlayLayer::NvmGates, 0), [a, b, c], Vector3::new(0.0, LIFT, 0.0));
        }
    }
}

/// The edges through the shown rooms and their nodes, and those that are chosen.
fn draw_graph(
    overlay: &mut Overlay,
    layers: OverlayLayers,
    map: &NvmMap,
    mcg: &Mcg,
    is_shown: &dyn Fn(usize) -> bool,
    selection: &NvmSelection,
) {
    let (has_nodes, has_edges) = (layers.contains(OverlayLayer::McgNodes), layers.contains(OverlayLayer::McgEdges));
    if !has_nodes && !has_edges {
        return;
    }
    let lift = Vector3::new(0.0, LIFT, 0.0) * 4.0;
    let shows_all = (0..map.rooms.len()).all(is_shown);
    let mut nodes = Vec::new();
    for (e, edge) in mcg.edges.iter().enumerate().filter(|(_, edge)| edge.map_id == map.map_uid) {
        let Some(ends) = ends_of(mcg, edge) else { continue };
        if !map.room_of_mcp(edge.mcp_room_index).map_or(shows_all, is_shown) {
            continue;
        }
        nodes.extend(ends);
        if has_edges && selection.edge != Some(e) {
            let line = ends.map(|n| mcg.nodes[n].position + lift);
            overlay.batch(OverlayLayer::McgEdges, 0).lines.push(line);
        }
    }
    if has_nodes {
        for n in distinct(nodes, mcg.nodes.len()).into_iter().filter(|&n| selection.node != Some(n)) {
            let batch = overlay.batch(OverlayLayer::McgNodes, 0);
            draw_node(batch, mcg.nodes[n].position + lift, GATE_SIZE);
        }
    }
    if let Some(node) = selection.node.and_then(|n| mcg.nodes.get(n)) {
        draw_node(overlay.batch(OverlayLayer::McgSelected, 0), node.position + lift, GATE_SIZE * 1.5);
    }
    if let Some(ends) = selection.edge.and_then(|e| ends_of(mcg, mcg.edges.get(e)?)) {
        let line = ends.map(|n| mcg.nodes[n].position + lift);
        overlay.batch(OverlayLayer::McgSelected, 0).lines.push(line);
    }
}

/// The nodes of an edge. `None` if one isn't there.
pub(crate) fn ends_of(mcg: &Mcg, edge: &sb_nav::mcg::Edge) -> Option<[usize; 2]> {
    let node = |n: i32| usize::try_from(n).ok().filter(|&n| n < mcg.nodes.len());
    Some([node(edge.node_index_a)?, node(edge.node_index_b)?])
}

/// Numbers below `count`, each only where it comes first.
fn distinct(numbers: Vec<usize>, count: usize) -> Vec<usize> {
    let mut seen = vec![false; count];
    numbers.into_iter().filter(|&n| !std::mem::replace(&mut seen[n], true)).collect()
}

/// The outline of a triangle.
pub fn highlight(map: &NvmMap, room: usize, triangle: usize, vertices: Option<&[Vector3]>) -> Overlay {
    let mut overlay = Overlay::default();
    let Some(nvm) = map.nvm(room) else { return overlay };
    let corners = nvm.triangles.get(triangle).and_then(|t| corners(t, vertices.unwrap_or(&nvm.vertices)));
    if let Some(corners) = corners {
        let lift = Vector3::new(0.0, LIFT * 2.0, 0.0);
        let placed = corners.map(|corner| corner.transform(&map.rooms[room].world) + lift);
        outline(overlay.batch(OverlayLayer::Highlight, 0), placed, Vector3::ZERO);
    }
    overlay
}

/// The nearest triangle of the shown rooms on a ray. The hit's entry is the room.
pub fn pick(
    map: &NvmMap,
    origin: Vector3,
    direction: Vector3,
    vertices: &MovedVertices,
    is_shown: &dyn Fn(usize) -> bool,
) -> Option<FaceHit> {
    let mut best: Option<FaceHit> = None;
    for (r, room, nvm) in map.meshes().filter(|&(r, ..)| is_shown(r)) {
        let Some(inverse) = room.world.invert() else { continue };
        let vertices = vertices(r).unwrap_or(&nvm.vertices);
        let Some(hit) = pick_in(nvm, vertices, &room.world, &inverse, origin, direction) else { continue };
        if best.is_none_or(|best| hit.distance < best.distance) {
            best = Some(FaceHit { entry: r, ..hit });
        }
    }
    best
}

/// The nearest triangle of an NVM on a ray in the world.
pub(crate) fn pick_in(
    nvm: &Nvm,
    vertices: &[Vector3],
    world: &Matrix4x4,
    inverse: &Matrix4x4,
    origin: Vector3,
    direction: Vector3,
) -> Option<FaceHit> {
    let (local_origin, local_direction) = (origin.transform(inverse), direction.transform_normal(inverse));
    let mut best: Option<FaceHit> = None;
    for (face, triangle) in nvm.triangles.iter().enumerate() {
        let t = corners(triangle, vertices).and_then(|corners| ray_triangle(local_origin, local_direction, corners));
        let Some(t) = t else { continue };
        let point = (local_origin + local_direction * t).transform(world);
        let distance = origin.distance(point);
        if best.is_none_or(|best| distance < best.distance) {
            best = Some(FaceHit { entry: 0, face, distance, point });
        }
    }
    best
}

/// The first node of the map's edges that a ray passes within a distance of.
pub fn pick_node(map: &NvmMap, origin: Vector3, direction: Vector3, within: f32) -> Option<usize> {
    let mcg = map.mcg.as_ref()?;
    let direction = direction.normalize();
    let own = mcg.edges.iter().filter(|edge| edge.map_id == map.map_uid);
    let own = own.flat_map(|edge| [edge.node_index_a, edge.node_index_b]);
    let own = own.filter_map(|n| usize::try_from(n).ok().filter(|&n| n < mcg.nodes.len()));
    let mut best = (None, f32::MAX);
    for n in distinct(own.collect(), mcg.nodes.len()) {
        let at = mcg.nodes[n].position;
        let along = (at - origin).dot(direction);
        if along >= 0.0 && along < best.1 && (origin + direction * along).distance(at) <= within {
            best = (Some(n), along);
        }
    }
    best.0
}

fn outline(batch: &mut OverlayBatch, corners: [Vector3; 3], lift: Vector3) {
    let [a, b, c] = corners.map(|corner| corner + lift);
    batch.lines.extend([[a, b], [b, c], [c, a]]);
}

/// A cross on the ground with a line up from it.
fn draw_node(batch: &mut OverlayBatch, at: Vector3, size: f32) {
    let half = size / 2.0;
    let (x, z) = (Vector3::new(half, 0.0, 0.0), Vector3::new(0.0, 0.0, half));
    batch.lines.extend([[at - x, at + x], [at - z, at + z], [at, at + Vector3::new(0.0, size, 0.0)]]);
}

fn draw_box(batch: &mut OverlayBatch, low: Vector3, high: Vector3) {
    let corner = |k: usize| {
        let on = |bit: usize, low: f32, high: f32| if k & bit != 0 { high } else { low };
        Vector3::new(on(1, low.x, high.x), on(2, low.y, high.y), on(4, low.z, high.z))
    };
    for bit in [1, 2, 4] {
        let starts = (0..8).filter(|k| k & bit == 0);
        batch.lines.extend(starts.map(|k| [corner(k), corner(k | bit)]));
    }
}
