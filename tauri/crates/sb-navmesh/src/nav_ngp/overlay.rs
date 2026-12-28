//! Placed NGP geometry, gate chains and the selected gate's incident links.

use std::collections::HashSet;

use sb_io::Vector3;
use sb_nav::ngp::ids;

use super::{ends, flags::ColorBy, triangle, NgpMap};
use crate::nav_model::overlay::{ray_triangle, FaceHit, Overlay, OverlayLayer as L, OverlayLayers, GATE_SIZE, LIFT};
use crate::nav_nvm::overlay::{cross, outline, Filter, Vertices};

pub fn build(
    map: &NgpMap,
    layers: OverlayLayers,
    by: ColorBy,
    include: Option<&Filter>,
    selected: Option<usize>,
    vertices: Option<&Vertices>,
) -> Overlay {
    let mut overlay = Overlay::default();
    let lift = Vector3::UNIT_Y * LIFT;
    let ngp = &map.ngp;
    let gate_edges: HashSet<_> =
        ngp.gate_edge_refs.iter().map(|&r| (ids::mesh_of(r) as usize, ids::index_of(r) as usize)).collect();
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        if include.is_some_and(|f| !f(m)) {
            continue;
        }
        let local = vertices.and_then(|v| v(m)).unwrap_or(&mesh.vertices);
        let placed: Vec<_> = local.iter().map(|p| p.transform(&map.world) + lift).collect();
        if layers.contains(L::Faces) {
            for (f, face) in mesh.faces.iter().enumerate() {
                let Some(points) = triangle(face, &placed) else { continue };
                let flags = mesh.face_flags.get(f).copied().unwrap_or_default();
                let batch = overlay.batch(L::Faces, by.key(flags));
                batch.triangles.push(points);
                batch.face_count += 1;
            }
        }
        for (i, e) in mesh.edges.iter().enumerate() {
            let layer = if gate_edges.contains(&(m, i)) {
                L::ConnectedInMap
            } else if e.face1 == ids::NONE {
                L::OpenEdges
            } else {
                L::InnerEdges
            };
            if layers.contains(layer) {
                if let (Some(&a), Some(&b)) = (placed.get(e.vertex_a as usize), placed.get(e.vertex_b as usize)) {
                    overlay.batch(layer, 0).lines.push([a, b]);
                }
            }
        }
    }
    let drawn = |id| {
        let i = ids::mesh_of(id) as usize;
        include.is_none_or(|f| i < ngp.meshes.len() && f(i))
    };
    for (g, gate) in ngp.gates.iter().enumerate() {
        if !drawn(gate.mesh_a_id) && !drawn(gate.mesh_b_id) {
            continue;
        }
        let point = gate.position.transform(&map.world) + lift * 4.;
        if Some(g) == selected {
            let batch = overlay.batch(L::GateSelected, 0);
            cross(batch, point, GATE_SIZE * 1.5);
            batch.lines.extend(gate_edge_lines(map, g, lift * 2.));
        } else if layers.contains(L::GateNodes) {
            cross(overlay.batch(L::GateNodes, 0), point, GATE_SIZE);
        }
        for k in 0..gate.link_count {
            let Some(link) = ngp.gate_links.get((i32::from(gate.link_start) + i32::from(k)) as usize) else { continue };
            let target = link.target_gate as usize;
            let Some(to) = ngp.gates.get(target) else { continue };
            let line = [point, to.position.transform(&map.world) + lift * 4.];
            if selected == Some(g) || selected == Some(target) {
                overlay.batch(L::GateSelected, 0).lines.push(line)
            } else if target > g && layers.contains(L::GateCosts) {
                overlay.batch(L::GateCosts, 0).lines.push(line)
            }
        }
    }
    overlay
}

pub fn gate_edge_lines(map: &NgpMap, gate: usize, lift: Vector3) -> Vec<[Vector3; 2]> {
    let ngp = &map.ngp;
    let Some(gate) = ngp.gates.get(gate) else { return Vec::new() };
    let start = i32::from(gate.side_a_edge_start);
    let end = start.saturating_add(gate.edge_count).max(0) as usize;
    let Some(indices) = ngp.gate_edge_refs.get(start.max(0) as usize..end.min(ngp.gate_edge_refs.len())) else {
        return Vec::new();
    };
    indices
        .iter()
        .filter_map(|&r| {
            let mesh = ngp.meshes.get(ids::mesh_of(r) as usize)?;
            let edge = mesh.edges.get(ids::index_of(r) as usize)?;
            Some(ends(mesh, edge)?.map(|p| p.transform(&map.world) + lift))
        })
        .collect()
}

pub fn highlight(map: &NgpMap, hit: FaceHit, vertices: Option<&[Vector3]>) -> Overlay {
    let mut overlay = Overlay::default();
    if let Some(mesh) = map.ngp.meshes.get(hit.entry) {
        if let Some(t) = mesh.faces.get(hit.face).and_then(|face| triangle(face, vertices.unwrap_or(&mesh.vertices))) {
            outline(overlay.batch(L::Highlight, 0), t.map(|p| p.transform(&map.world)), Vector3::UNIT_Y * (2. * LIFT));
        }
    }
    overlay
}

pub fn pick(
    map: &NgpMap,
    origin: Vector3,
    direction: Vector3,
    include: Option<&Filter>,
    vertices: Option<&Vertices>,
) -> Option<FaceHit> {
    let inverse = map.world.invert()?;
    let start = origin.transform(&inverse);
    let dir = direction.transform_normal(&inverse);
    let mut best: Option<FaceHit> = None;
    let margin = Vector3::splat(0.1);
    for (entry, mesh) in map.ngp.meshes.iter().enumerate() {
        if include.is_some_and(|f| !f(entry)) {
            continue;
        }
        let edited = vertices.and_then(|f| f(entry));
        if edited.is_none() && !ray_box(start, dir, mesh.bounding_box_min - margin, mesh.bounding_box_max + margin) {
            continue;
        }
        let local = edited.unwrap_or(&mesh.vertices);
        for (face, f) in mesh.faces.iter().enumerate() {
            let Some(t) = triangle(f, local) else { continue };
            let Some(d) = ray_triangle(start, dir, t) else { continue };
            let point = (start + dir * d).transform(&map.world);
            let distance = origin.distance(point);
            if distance.is_finite() && best.as_ref().is_none_or(|b| distance < b.distance) {
                best = Some(FaceHit { entry, face, distance, point })
            }
        }
    }
    best
}

pub fn pick_gate(map: &NgpMap, origin: Vector3, direction: Vector3, within: f32) -> Option<usize> {
    let dir = direction.normalize();
    let mut best = None;
    let mut along = f32::MAX;
    for (i, gate) in map.ngp.gates.iter().enumerate() {
        let p = gate.position.transform(&map.world);
        let d = (p - origin).dot(dir);
        if d >= 0. && d < along && p.distance(origin + dir * d) <= within {
            along = d;
            best = Some(i)
        }
    }
    best
}

fn ray_box(origin: Vector3, dir: Vector3, min: Vector3, max: Vector3) -> bool {
    let (mut start, mut end) = (f32::NEG_INFINITY, f32::INFINITY);
    for (o, d, lo, hi) in
        [(origin.x, dir.x, min.x, max.x), (origin.y, dir.y, min.y, max.y), (origin.z, dir.z, min.z, max.z)]
    {
        if d.abs() < 1e-9 {
            if o < lo || o > hi {
                return false;
            }
        } else {
            let (t1, t2) = ((lo - o) / d, (hi - o) / d);
            start = start.max(t1.min(t2));
            end = end.min(t1.max(t2));
            if start > end {
                return false;
            }
        }
    }
    end >= 0.
}
