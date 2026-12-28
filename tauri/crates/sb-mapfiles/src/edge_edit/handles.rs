//! Picking and movement in the space of the part. Points are numbered 1, 2, 3.
use super::{finite, key, Edge, EdgeType};
use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandleKind {
    Grapple,
    Pull,
    Vertex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointRef {
    pub entry: usize,
    pub point: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Handle {
    pub kind: HandleKind,
    pub position: Vector3,
    pub points: Vec<PointRef>,
}

impl Handle {
    pub fn entry(&self) -> Option<usize> {
        self.points.first().map(|p| p.entry)
    }

    pub fn end(&self) -> Option<ChainEnd> {
        match (self.kind, self.points.as_slice()) {
            (HandleKind::Vertex, [PointRef { point: 1, .. }]) => Some(ChainEnd::Head),
            (HandleKind::Vertex, [PointRef { point: 2, .. }]) => Some(ChainEnd::Tail),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChainEnd {
    Head,
    Tail,
}

/// All grapples first, then vertices by first occurrence. Coincident handles only
/// travel together if both the chain and the edge type are the same.
pub fn handles(edge: &Edge) -> Vec<Handle> {
    let mut out = Vec::new();
    let mut indices = HashMap::new();
    let mut vertices = Vec::new();
    for (entry, e) in edge.edges.iter().enumerate() {
        let reference = |point| PointRef { entry, point };
        if e.r#type == EdgeType::Grapple {
            out.push(Handle { kind: HandleKind::Grapple, position: e.v1, points: vec![reference(1), reference(2)] });
            if e.v3 != Vector3::ZERO {
                out.push(Handle { kind: HandleKind::Pull, position: e.v3, points: vec![reference(3)] });
            }
        } else {
            for (point, position) in [(1, e.v1), (2, e.v2)] {
                let i = *indices.entry((e.r#type, e.unk30, key(position))).or_insert_with(|| {
                    vertices.push(Handle { kind: HandleKind::Vertex, position, points: Vec::new() });
                    vertices.len() - 1
                });
                vertices[i].points.push(reference(point));
            }
        }
    }
    out.extend(vertices);
    out
}

pub fn find(handles: &[Handle], kind: HandleKind, point: PointRef) -> Option<&Handle> {
    handles.iter().find(|h| h.kind == kind && h.points.contains(&point))
}

pub fn move_handle(edge: &Edge, handle: &Handle, position: Vector3) -> Edge {
    let mut moved = edge.clone();
    if !finite(position) {
        return moved;
    }
    for point in &handle.points {
        let Some(e) = moved.edges.get_mut(point.entry) else { continue };
        match (handle.kind, point.point) {
            (HandleKind::Grapple, 1) => {
                e.v2 += position - e.v1;
                if !finite(e.v2) {
                    return edge.clone();
                }
                e.v1 = position;
            }
            (HandleKind::Grapple, 2) => (),
            (_, 1) => e.v1 = position,
            (_, 2) => e.v2 = position,
            (_, 3) => e.v3 = position,
            _ => (),
        }
    }
    moved
}

/// The depth of the closest point on a unit ray, matching the editor's pick order.
pub fn ray_sphere(origin: Vector3, direction: Vector3, centre: Vector3, radius: f32) -> Option<f32> {
    let r2 = radius * radius;
    if origin.distance_squared(centre) <= r2 {
        return Some(0.);
    }
    let t = (centre - origin).dot(direction);
    (t >= 0. && (origin + direction * t).distance_squared(centre) <= r2).then_some(t)
}

pub fn ray_segment(origin: Vector3, direction: Vector3, a: Vector3, b: Vector3, radius: f32) -> Option<f32> {
    let u = b - a;
    let w = origin - a;
    let uu = u.dot(u);
    let ud = u.dot(direction);
    let uw = u.dot(w);
    let dw = direction.dot(w);
    let den = uu - ud * ud;
    if uu < 1e-12 || den.abs() < 1e-9 {
        return ray_sphere(origin, direction, a, radius);
    }
    let from_origin = (w.dot(u) / uu).clamp(0., 1.);
    if origin.distance_squared(a + u * from_origin) <= radius * radius {
        return Some(0.);
    }
    let s = ((uw - ud * dw) / den).clamp(0., 1.);
    let point = a + u * s;
    let t = (point - origin).dot(direction);
    (t >= 0. && (origin + direction * t).distance_squared(point) <= radius * radius).then_some(t)
}
