//! What the viewport draws of an [`NgpMap`], and what is under the cursor.

use std::collections::HashSet;

use sb_io::Vector3;
use sb_nav::ngp::ids;

use super::flags::NgpColorBy;
use super::geometry::corners;
use super::NgpMap;
use crate::nav_model::overlay::{
    draw_node, outline, pick_triangle, ray_hits_box, FaceHit, Overlay, OverlayLayer, OverlayLayers, GATE_SIZE, LIFT,
};

/// Other places for the vertices of a mesh, while they are being moved.
pub type MovedVertices<'a> = dyn Fn(usize) -> Option<&'a [Vector3]> + 'a;

/// The overlay of the meshes that `is_shown` allows, with a gate chosen or not.
pub fn build(
    map: &NgpMap,
    layers: OverlayLayers,
    color_by: NgpColorBy,
    vertices: &MovedVertices,
    is_shown: &dyn Fn(usize) -> bool,
    selected_gate: Option<usize>,
) -> Overlay {
    let mut overlay = Overlay::default();
    let lift = Vector3::new(0.0, LIFT, 0.0);
    let refs = map.ngp.gate_edge_refs.iter();
    let gate_edges: HashSet<_> = refs.map(|&edge| (ids::mesh_of(edge), ids::index_of(edge))).collect();
    for (m, mesh) in map.shown(is_shown) {
        let local = vertices(m).unwrap_or(&mesh.vertices);
        let placed: Vec<_> = local.iter().map(|&vertex| map.place(vertex) + lift).collect();
        if layers.contains(OverlayLayer::Faces) {
            for (f, face) in mesh.faces.iter().enumerate() {
                let Some(corners) = corners(face, &placed) else { continue };
                let flags = mesh.face_flags.get(f).copied().unwrap_or(0);
                let batch = overlay.batch(OverlayLayer::Faces, color_by.key(flags));
                batch.triangles.push(corners);
                batch.face_count += 1;
            }
        }
        for (e, edge) in (0..).zip(&mesh.edges) {
            let end = |v: i16| placed.get(usize::try_from(v).ok()?).copied();
            let (Some(a), Some(b)) = (end(edge.vertex_a), end(edge.vertex_b)) else { continue };
            let layer = if gate_edges.contains(&(m as u32, e)) {
                OverlayLayer::ConnectedInMap
            } else if edge.face1 == ids::NONE {
                OverlayLayer::OpenEdges
            } else {
                OverlayLayer::InnerEdges
            };
            if layers.contains(layer) {
                overlay.batch(layer, 0).lines.push([a, b]);
            }
        }
    }
    draw_gates(&mut overlay, map, layers, is_shown, selected_gate);
    overlay
}

/// The gates of the shown meshes, with each link once and all links of the chosen gate.
fn draw_gates(
    overlay: &mut Overlay,
    map: &NgpMap,
    layers: OverlayLayers,
    is_shown: &dyn Fn(usize) -> bool,
    selected: Option<usize>,
) {
    let ngp = &map.ngp;
    let lift = Vector3::new(0.0, LIFT, 0.0);
    let count = ngp.meshes.len();
    // A gate of meshes that aren't there is drawn as long as all others are
    let shows_all = (0..count).all(is_shown);
    let is_drawn = |id: u32| {
        let mesh = ids::mesh_of(id) as usize;
        if mesh < count {
            is_shown(mesh)
        } else {
            shows_all
        }
    };
    let place = |position: Vector3| map.place(position) + lift * 4.0;
    for (g, gate) in ngp.gates.iter().enumerate() {
        if !is_drawn(gate.mesh_a_id) && !is_drawn(gate.mesh_b_id) {
            continue;
        }
        let point = place(gate.position);
        if selected == Some(g) {
            let batch = overlay.batch(OverlayLayer::GateSelected, 0);
            draw_node(batch, point, GATE_SIZE * 1.5);
            batch.lines.extend(gate_edge_lines(map, g, lift * 2.0));
        } else if layers.contains(OverlayLayer::GateNodes) {
            draw_node(overlay.batch(OverlayLayer::GateNodes, 0), point, GATE_SIZE);
        }
        for link in 0..i32::from(gate.link_count) {
            let link =
                usize::try_from(i32::from(gate.link_start) + link).ok().and_then(|link| ngp.gate_links.get(link));
            let target = link.and_then(|link| usize::try_from(link.target_gate).ok());
            let Some((target, other)) = target.and_then(|target| Some((target, ngp.gates.get(target)?))) else {
                continue;
            };
            let layer = if selected == Some(g) || selected == Some(target) {
                OverlayLayer::GateSelected
            } else if target > g && layers.contains(OverlayLayer::GateCosts) {
                OverlayLayer::GateCosts
            } else {
                continue;
            };
            overlay.batch(layer, 0).lines.push([point, place(other.position)]);
        }
    }
}

/// The edges of a gate, on the side of its first mesh.
pub fn gate_edge_lines(map: &NgpMap, gate: usize, lift: Vector3) -> Vec<[Vector3; 2]> {
    let ngp = &map.ngp;
    let Some(gate) = ngp.gates.get(gate) else { return Vec::new() };
    let line = |k: i32| {
        let edge = *ngp.gate_edge_refs.get(usize::try_from(i32::from(gate.side_a_edge_start) + k).ok()?)?;
        let mesh = ngp.meshes.get(ids::mesh_of(edge) as usize)?;
        let ends = super::rebuild::ends(mesh, mesh.edges.get(ids::index_of(edge) as usize)?)?;
        Some(ends.map(|end| map.place(end) + lift))
    };
    (0..gate.edge_count).filter_map(line).collect()
}

/// The outline of a face.
pub fn highlight(map: &NgpMap, mesh: usize, face: usize, vertices: Option<&[Vector3]>) -> Overlay {
    let mut overlay = Overlay::default();
    let corners = map.ngp.meshes.get(mesh).and_then(|mesh| {
        let face = mesh.faces.get(face)?;
        corners(face, vertices.unwrap_or(&mesh.vertices))
    });
    if let Some(corners) = corners {
        let lift = Vector3::new(0.0, LIFT * 2.0, 0.0);
        let placed = corners.map(|corner| map.place(corner) + lift);
        outline(overlay.batch(OverlayLayer::Highlight, 0), placed, Vector3::ZERO);
    }
    overlay
}

/// The nearest face of the shown meshes on a ray. The hit's entry is the mesh.
pub fn pick(
    map: &NgpMap,
    origin: Vector3,
    direction: Vector3,
    vertices: &MovedVertices,
    is_shown: &dyn Fn(usize) -> bool,
) -> Option<FaceHit> {
    let inverse = map.world.invert()?;
    let (local_origin, local_direction) = (origin.transform(&inverse), direction.transform_normal(&inverse));
    let margin = Vector3::splat(0.1);
    let mut best: Option<FaceHit> = None;
    for (m, mesh) in map.shown(is_shown) {
        // Moved vertices can be outside the box
        let moved = vertices(m);
        let (low, high) = (mesh.bounding_box_min - margin, mesh.bounding_box_max + margin);
        if moved.is_none() && !ray_hits_box(local_origin, local_direction, low, high) {
            continue;
        }
        let vertices = moved.unwrap_or(&mesh.vertices);
        let faces = mesh.faces.iter().map(|face| corners(face, vertices));
        let Some(hit) = pick_triangle(faces, &map.world, &inverse, origin, direction) else { continue };
        if best.is_none_or(|best| hit.distance < best.distance) {
            best = Some(FaceHit { entry: m, ..hit });
        }
    }
    best
}

/// The first gate that a ray passes within a distance of.
pub fn pick_gate(map: &NgpMap, origin: Vector3, direction: Vector3, within: f32) -> Option<usize> {
    let direction = direction.normalize();
    let mut best = (None, f32::MAX);
    for (g, gate) in map.ngp.gates.iter().enumerate() {
        let at = map.place(gate.position);
        let along = (at - origin).dot(direction);
        if along >= 0.0 && along < best.1 && (origin + direction * along).distance(at) <= within {
            best = (Some(g), along);
        }
    }
    best.0
}
