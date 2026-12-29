//! Room and graph overlays, including an in-progress vertex brush stroke.

use indexmap::IndexSet;
use sb_io::Vector3;
use sb_nav::nvm::{triangle_flags::GATE, Triangle};

use super::{indices, neighbours, NvmMap};
use crate::nav_model::overlay::{
    ray_triangle, FaceHit, Overlay, OverlayBatch, OverlayLayer as L, OverlayLayers, GATE_SIZE, LIFT,
};
use crate::nav_rules::corner;

#[derive(Debug, Default, Clone, Copy)]
pub struct Selection {
    pub entity: Option<(usize, usize)>,
    pub node: Option<usize>,
    pub edge: Option<usize>,
}

pub type Vertices<'a> = dyn Fn(usize) -> Option<&'a [Vector3]> + 'a;
pub type Filter<'a> = dyn Fn(usize) -> bool + 'a;

fn triangle(t: &Triangle, vertices: &[Vector3]) -> Option<[Vector3; 3]> {
    let [a, b, c] = indices(t).map(|i| vertices.get(i as usize).copied());
    Some([a?, b?, c?])
}

pub fn build(
    map: &NvmMap,
    layers: OverlayLayers,
    vertices: Option<&Vertices>,
    include: Option<&Filter>,
    selection: Selection,
) -> Overlay {
    let mut overlay = Overlay::default();
    let lift = Vector3::UNIT_Y * LIFT;
    for (room, r) in map.rooms.iter().enumerate() {
        if include.is_some_and(|f| !f(room)) {
            continue;
        }
        let Some(nvm) = map.nvm(room) else { continue };
        let local = vertices.and_then(|f| f(room)).unwrap_or(&nvm.vertices);
        let placed: Vec<_> = local.iter().map(|v| v.transform(&r.part.world) + lift).collect();
        for (i, t) in nvm.triangles.iter().enumerate() {
            let Some([a, b, c]) = triangle(t, &placed) else { continue };
            if layers.contains(L::Faces) {
                let batch = overlay.batch(L::Faces, t.flags as u32);
                batch.triangles.push([a, b, c]);
                batch.face_count += 1;
            }
            for (n, line) in neighbours(t).into_iter().zip([[a, b], [b, c], [a, c]]) {
                if n as usize >= nvm.triangles.len() {
                    if layers.contains(L::OpenEdges) {
                        overlay.batch(L::OpenEdges, 0).lines.push(line)
                    }
                } else if n as usize > i && layers.contains(L::InnerEdges) {
                    overlay.batch(L::InnerEdges, 0).lines.push(line);
                }
            }
            if t.flags & GATE != 0 && layers.contains(L::NvmGates) {
                outline(overlay.batch(L::NvmGates, 0), [a, b, c], lift);
            }
        }
        if layers.contains(L::NvmEntities) {
            for (i, entity) in nvm.entities.iter().enumerate() {
                let layer = if selection.entity == Some((room, i)) { L::Highlight } else { L::NvmEntities };
                for &index in &entity.triangle_indices {
                    if let Some(t) = nvm.triangles.get(index as usize).and_then(|t| triangle(t, &placed)) {
                        outline(overlay.batch(layer, 0), t, lift);
                    }
                }
            }
        }
    }
    // With no hidden parts, draw orphaned MCP rooms and their MCG edges too. The editor always supplies a filter.
    let include = include.filter(|visible| !(0..map.rooms.len()).all(*visible));
    if let Some(mcp) = map.mcp.as_ref().filter(|_| layers.contains(L::McpRooms)) {
        for room in &mcp.rooms {
            let local = room.local_index as usize;
            if room.map_id != map.map_uid || include.is_some_and(|f| local >= map.rooms.len() || !f(local)) {
                continue;
            }
            let c = |i| corner(room.bounding_box_min, room.bounding_box_max, i);
            let batch = overlay.batch(L::McpRooms, 0);
            for axis in [1, 2, 4] {
                batch.lines.extend((0..8).filter(|i| i & axis == 0).map(|i| [c(i), c(i | axis)]));
            }
        }
    }
    if let Some(mcg) = map.mcg.as_ref().filter(|_| layers.contains(L::McgNodes) || layers.contains(L::McgEdges)) {
        let node = |i: usize| mcg.nodes.get(i).map(|n| n.position + lift * 4.);
        let mut shown = IndexSet::new();
        for (i, edge) in mcg.edges.iter().enumerate() {
            let (a, b) = (edge.node_index_a as usize, edge.node_index_b as usize);
            let (Some(p), Some(q)) = (node(a), node(b)) else { continue };
            if edge.map_id != map.map_uid
                || include.is_some_and(|f| !map.room_of_mcp(edge.mcp_room_index as usize).is_some_and(f))
            {
                continue;
            }
            shown.extend([a, b]);
            if layers.contains(L::McgEdges) && selection.edge != Some(i) {
                overlay.batch(L::McgEdges, 0).lines.push([p, q]);
            }
        }
        if layers.contains(L::McgNodes) {
            for i in shown {
                if selection.node != Some(i) {
                    if let Some(p) = node(i) {
                        cross(overlay.batch(L::McgNodes, 0), p, GATE_SIZE)
                    }
                }
            }
        }
        if let Some(p) = selection.node.and_then(node) {
            cross(overlay.batch(L::McgSelected, 0), p, GATE_SIZE * 1.5);
        }
        if let Some(e) = selection.edge.and_then(|i| mcg.edges.get(i)) {
            if let (Some(a), Some(b)) = (node(e.node_index_a as usize), node(e.node_index_b as usize)) {
                overlay.batch(L::McgSelected, 0).lines.push([a, b]);
            }
        }
    }
    overlay
}

pub(crate) fn outline(batch: &mut OverlayBatch, triangle: [Vector3; 3], lift: Vector3) {
    let [a, b, c] = triangle.map(|v| v + lift);
    batch.lines.extend([[a, b], [b, c], [c, a]]);
}

pub(crate) fn cross(batch: &mut OverlayBatch, p: Vector3, size: f32) {
    let x = Vector3::UNIT_X * (size / 2.);
    let z = Vector3::UNIT_Z * (size / 2.);
    batch.lines.extend([[p - x, p + x], [p - z, p + z], [p, p + Vector3::UNIT_Y * size]]);
}

pub fn highlight(map: &NvmMap, hit: FaceHit, vertices: Option<&[Vector3]>) -> Overlay {
    let mut overlay = Overlay::default();
    if let Some(nvm) = map.nvm(hit.entry) {
        let world = &map.rooms[hit.entry].part.world;
        if let Some(t) = nvm.triangles.get(hit.face).and_then(|t| triangle(t, vertices.unwrap_or(&nvm.vertices))) {
            outline(overlay.batch(L::Highlight, 0), t.map(|p| p.transform(world)), Vector3::UNIT_Y * (LIFT * 2.));
        }
    }
    overlay
}

pub fn pick(
    map: &NvmMap,
    origin: Vector3,
    direction: Vector3,
    vertices: Option<&Vertices>,
    include: Option<&Filter>,
) -> Option<FaceHit> {
    let mut best: Option<FaceHit> = None;
    for (entry, r) in map.rooms.iter().enumerate() {
        if include.is_some_and(|f| !f(entry)) {
            continue;
        }
        let Some(nvm) = map.nvm(entry) else { continue };
        let Some(inverse) = r.part.world.invert() else { continue };
        let local = vertices.and_then(|f| f(entry)).unwrap_or(&nvm.vertices);
        let start = origin.transform(&inverse);
        let dir = direction.transform_normal(&inverse);
        for (face, t) in nvm.triangles.iter().enumerate() {
            let Some(points) = triangle(t, local) else { continue };
            let Some(d) = ray_triangle(start, dir, points) else { continue };
            let point = (start + dir * d).transform(&r.part.world);
            let distance = origin.distance(point);
            if distance.is_finite() && best.as_ref().is_none_or(|hit| distance < hit.distance) {
                best = Some(FaceHit { entry, face, distance, point });
            }
        }
    }
    best
}

pub fn pick_node(map: &NvmMap, origin: Vector3, direction: Vector3, within: f32) -> Option<usize> {
    let mcg = map.mcg.as_ref()?;
    let dir = direction.normalize();
    let mut best = None;
    let mut along = f32::MAX;
    let own: IndexSet<_> = mcg
        .edges
        .iter()
        .filter(|e| e.map_id == map.map_uid)
        .flat_map(|e| [e.node_index_a as usize, e.node_index_b as usize])
        .collect();
    for i in own {
        let Some(node) = mcg.nodes.get(i) else { continue };
        let d = (node.position - origin).dot(dir);
        if d >= 0. && d < along && (origin + dir * d).distance(node.position) <= within {
            along = d;
            best = Some(i);
        }
    }
    best
}
