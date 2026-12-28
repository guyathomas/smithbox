//! Sekiro EDGE authoring shared by the Map Editor and Model Editor.
//! Pure operations return a new file for one undo step. Invalid operations
//! either return None or leave the file unchanged.
mod checks;
mod handles;
#[cfg(test)]
mod tests;

use crate::edge::{Edge, EdgeEntry, EdgeType};
use sb_io::Vector3;
use std::collections::HashSet;

pub use checks::*;
pub use handles::*;

pub const GRAPPLE_DIRECTION_LENGTH: f32 = 0.04;
pub const PULL_POINT_HEIGHT: f32 = 0.5;
pub const OBJECT_FILE_ID: i32 = 1300;

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn key(v: Vector3) -> [u32; 3] {
    [v.x, v.y, v.z].map(|x| if x == 0. { 0 } else { x.to_bits() })
}

fn unit(v: Vector3) -> Option<Vector3> {
    let d = v.length_squared();
    (d > 0. && d.is_finite()).then(|| v.normalize())
}

pub fn default_variation(kind: EdgeType) -> u8 {
    u8::from(kind == EdgeType::Hug)
}

pub fn object_variation(kind: EdgeType) -> u8 {
    u8::from(kind == EdgeType::Grapple)
}

fn number(model: &str) -> Option<i32> {
    model.get(1..)?.trim().parse().ok()
}

/// The empty name means the model has no numeric ID.
pub fn object_file_name(model: &str) -> String {
    number(model)
        .map_or_else(String::new, |n| format!("e{}{n:06}.edge", if n < 0 { "-" } else { "" }, n = n.unsigned_abs()))
}

pub fn create_file(model: &str) -> Option<Edge> {
    Some(Edge { id: number(model)?, edges: Vec::new() })
}

pub fn next_chain_id(edge: &Edge) -> i32 {
    edge.edges.iter().map(|e| e.unk30).max().unwrap_or(0).wrapping_add(1).max(1)
}

pub fn add_grapple(edge: &Edge, position: Vector3, direction: Vector3, variation: Option<u8>) -> Option<(Edge, usize)> {
    let v2 = position + unit(direction)? * GRAPPLE_DIRECTION_LENGTH;
    if !finite(v2) {
        return None;
    }
    let entry = EdgeEntry {
        r#type: EdgeType::Grapple,
        v1: position,
        v2,
        unk30: next_chain_id(edge),
        variation_id: variation.unwrap_or_else(|| default_variation(EdgeType::Grapple)),
        ..Default::default()
    };
    let index = edge.edges.iter().rposition(|e| e.r#type == EdgeType::Grapple).map_or(0, |i| i + 1);
    let mut out = edge.clone();
    out.edges.insert(index, entry);
    Some((out, index))
}

pub fn set_pull_point(edge: &Edge, index: usize, has: bool, up: Vector3) -> Edge {
    let mut out = edge.clone();
    let Some(e) = out.edges.get_mut(index).filter(|e| e.r#type == EdgeType::Grapple) else { return out };
    if has {
        let Some(normal) = unit(up) else { return out };
        let point = e.v1 + normal * PULL_POINT_HEIGHT;
        if !finite(point) {
            return out;
        }
        e.v3 = point;
        e.unk2c = 1.;
    } else {
        e.v3 = Vector3::ZERO;
        e.unk2c = 0.;
    }
    out
}

pub fn is_segment(e: &EdgeEntry) -> bool {
    matches!(e.r#type, EdgeType::Hang | EdgeType::Hug)
}

pub fn chain_of(edge: &Edge, index: usize) -> Vec<usize> {
    let Some(first) = edge.edges.get(index).filter(|e| is_segment(e)) else { return Vec::new() };
    edge.edges
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (e.r#type == first.r#type && e.unk30 == first.unk30).then_some(i))
        .collect()
}

pub fn add_chain(
    edge: &Edge,
    kind: EdgeType,
    start: Vector3,
    end: Vector3,
    variation: Option<u8>,
) -> Option<(Edge, usize)> {
    if kind == EdgeType::Grapple || start == end || !finite(start) || !finite(end) {
        return None;
    }
    let mut out = edge.clone();
    out.edges.push(EdgeEntry {
        r#type: kind,
        v1: start,
        v2: end,
        unk30: next_chain_id(edge),
        variation_id: variation.unwrap_or_else(|| default_variation(kind)),
        ..Default::default()
    });
    Some((out, edge.edges.len()))
}

pub fn extend(edge: &Edge, end: &Handle, position: Vector3) -> Option<(Edge, usize)> {
    if !finite(position) || end.position == position {
        return None;
    }
    let at = end.entry()?;
    let mut segment = *edge.edges.get(at).filter(|e| is_segment(e))?;
    let (v1, v2, index) = match end.end()? {
        ChainEnd::Tail if segment.v2 == end.position => (end.position, position, at + 1),
        ChainEnd::Head if segment.v1 == end.position => (position, end.position, at),
        _ => return None,
    };
    segment.v1 = v1;
    segment.v2 = v2;
    segment.v3 = Vector3::ZERO;
    let mut out = edge.clone();
    out.edges.insert(index, segment);
    Some((out, index))
}

pub fn split(edge: &Edge, index: usize, at: f32) -> Edge {
    let mut out = edge.clone();
    let Some(first) = out.edges.get_mut(index).filter(|e| is_segment(e) && e.v1 != e.v2 && at.is_finite()) else {
        return out;
    };
    let mut second = *first;
    let mid = first.v1.lerp(first.v2, at.clamp(0.01, 0.99));
    if !finite(mid) {
        return out;
    }
    first.v2 = mid;
    second.v1 = mid;
    out.edges.insert(index + 1, second);
    out
}

/// The index is the connecting segment, or the tail when a bridge isn't needed.
pub fn join(edge: &Edge, tail: &Handle, head: &Handle) -> Option<(Edge, usize)> {
    if tail.end() != Some(ChainEnd::Tail) || head.end() != Some(ChainEnd::Head) {
        return None;
    }
    let at = tail.entry()?;
    let start = head.entry()?;
    let a = edge.edges.get(at)?;
    let b = edge.edges.get(start)?;
    if !is_segment(a) || a.r#type != b.r#type || a.v2 != tail.position || b.v1 != head.position {
        return None;
    }
    let same = a.unk30 == b.unk30;
    if same && tail.position == head.position {
        return None;
    }
    let moved = |e: &EdgeEntry| !same && e.r#type == b.r#type && e.unk30 == b.unk30;
    let mut edges = Vec::with_capacity(edge.edges.len() + 1);
    let mut index = None;
    for (i, e) in edge.edges.iter().enumerate() {
        if moved(e) {
            continue;
        }
        edges.push(*e);
        if i == at {
            if tail.position != head.position {
                edges.push(EdgeEntry { v1: tail.position, v2: head.position, v3: Vector3::ZERO, ..*a });
            }
            index = Some(edges.len() - 1);
            edges.extend(edge.edges.iter().filter(|e| moved(e)).map(|e| EdgeEntry { unk30: a.unk30, ..*e }));
        }
    }
    Some((Edge { id: edge.id, edges }, index?))
}

pub fn delete_point(edge: &Edge, handle: &Handle) -> Edge {
    let Some(index) = handle.entry() else { return edge.clone() };
    match handle.kind {
        HandleKind::Grapple => return delete_entries(edge, &[index]),
        HandleKind::Pull => return set_pull_point(edge, index, false, Vector3::UNIT_Y),
        HandleKind::Vertex if handle.points.len() == 1 => return delete_entries(edge, &[index]),
        HandleKind::Vertex if handle.points.len() != 2 => return edge.clone(),
        HandleKind::Vertex => (),
    }
    let at = |point| handle.points.iter().find(|r| r.point == point && r.entry < edge.edges.len()).map(|r| r.entry);
    let (Some(end), Some(start)) = (at(2), at(1)) else { return edge.clone() };
    let mut out = edge.clone();
    if end != start {
        out.edges[end].v2 = out.edges[start].v2;
        out.edges.remove(start);
    }
    out
}

pub fn delete_chain(edge: &Edge, index: usize) -> Edge {
    delete_entries(edge, &chain_of(edge, index))
}

pub fn delete_entries(edge: &Edge, indices: &[usize]) -> Edge {
    let remove: HashSet<_> = indices.iter().copied().collect();
    let edges = edge.edges.iter().enumerate().filter_map(|(i, e)| (!remove.contains(&i)).then_some(*e)).collect();
    Edge { id: edge.id, edges }
}
