//! Expand only the open edges at a ledge, then bring nearly parallel boundary edges onto a stitch line.

use super::{
    geometry::{area, convex, ear_clip},
    surface::{Solids, Surface},
    triangles::xz,
    GenerateStats, Polygon,
};
use crate::nav_model::NavGenParameters;
use crate::nav_nvm::model::point_key;
use sb_io::{Vector2, Vector3};
use std::collections::{HashMap, HashSet};

type Moves = HashMap<[u32; 3], Vector3>;

fn boundary(polygons: &[Polygon], mut visit: impl FnMut(Vector3, Vector3, Vector3, Vector2)) {
    let mut edges = HashSet::new();
    for face in polygons {
        for (i, &a) in face.iter().enumerate() {
            edges.insert((point_key(a), point_key(face[(i + 1) % face.len()])));
        }
    }
    for face in polygons {
        let centre = face.iter().copied().fold(Vector3::ZERO, |s, v| s + v) / face.len() as f32;
        for (i, &a) in face.iter().enumerate() {
            let b = face[(i + 1) % face.len()];
            if edges.contains(&(point_key(b), point_key(a))) {
                continue;
            }
            let along = xz(b - a);
            if along.length_squared() >= 1e-8 {
                visit(a, b, centre, along)
            }
        }
    }
}

fn apply(polygons: Vec<Polygon>, moves: Moves) -> Vec<Polygon> {
    if moves.is_empty() {
        return polygons;
    }
    let mut result = Vec::with_capacity(polygons.len());
    for mut face in polygons {
        let mut changed = false;
        for point in &mut face {
            if let Some(&to) = moves.get(&point_key(*point)) {
                *point = to;
                changed = true;
            }
        }
        if !changed {
            result.push(face)
        } else if area(&face) > 1e-4 {
            if convex(&face) {
                result.push(face)
            } else {
                result.extend(ear_clip(face))
            }
        }
    }
    result
}

pub(super) fn borders(polygons: Vec<Polygon>, p: &NavGenParameters, stats: &mut GenerateStats) -> Vec<Polygon> {
    let reach = p.agent_radius + p.max_edge_error + p.cell_size * 1.5;
    let height = p.max_climb * 1.5;
    let lines: Vec<_> = p
        .borders
        .iter()
        .filter_map(|&(a, b)| {
            let dir = xz(b - a);
            (dir.length_squared() > 1e-6).then(|| (a, b, dir.normalize(), dir.length()))
        })
        .collect();
    let onto = |v: Vector3, edge: Vector2| {
        let mut best = None;
        let mut distance = reach;
        for &(a, b, dir, len) in &lines {
            if dir.dot(edge).abs() < 0.9 {
                continue;
            }
            let t = xz(v - a).dot(dir);
            if t < -reach || t > len + reach {
                continue;
            }
            let y = a.y + (b.y - a.y) * (t / len).clamp(0., 1.);
            if (v.y - y).abs() > height {
                continue;
            }
            let foot = xz(a) + dir * t;
            let d = xz(v).distance(foot);
            if d < distance {
                distance = d;
                best = Some(Vector3::new(foot.x, v.y, foot.y));
            }
        }
        best
    };
    let mut moves = Moves::new();
    boundary(&polygons, |a, b, _, along| {
        let dir = along.normalize();
        if let (Some(ta), Some(tb)) = (onto(a, dir), onto(b, dir)) {
            for (q, to) in [(a, ta), (b, tb)] {
                moves.entry(point_key(q)).or_insert_with(|| {
                    if q.distance_squared(to) > 1e-8 {
                        stats.border_vertices += 1
                    }
                    to
                });
            }
        }
    });
    apply(polygons, moves)
}

pub(super) fn spill(
    polygons: Vec<Polygon>,
    surface: &Surface,
    solids: &[Vector3],
    p: &NavGenParameters,
    stats: &mut GenerateStats,
) -> Vec<Polygon> {
    let mut normals = HashMap::new();
    boundary(&polygons, |a, b, centre, along| {
        let mut outward = Vector2::new(along.y, -along.x).normalize();
        if outward.dot(xz((a + b) / 2. - centre)) < 0. {
            outward = -outward
        }
        for end in [a, b] {
            normals.entry(point_key(end)).or_insert_with(|| (end, Vec::new())).1.push(outward);
        }
    });
    let mut collision = Solids::new(solids);
    let step = (p.cell_size * 0.5).max(0.02);
    let search = p.agent_radius + p.max_edge_error + p.cell_size;
    let centre = p.agent_height * 0.5;
    let heights = [(p.max_climb + p.cell_height).min(centre), centre].map(|y| Vector3::new(0., y, 0.));
    let mut moves = Moves::new();
    for (key, (vertex, list)) in normals {
        let sum = list.iter().copied().fold(Vector2::ZERO, |s, n| s + n);
        if sum.length() < 0.3 {
            continue;
        }
        let mitre = sum.normalize();
        let cos = list.iter().fold(1f32, |c, &n| c.min(mitre.dot(n))).max(0.5);
        let out = Vector3::new(mitre.x, 0., mitre.y);
        let mut d = step;
        while d <= search + 1e-4 {
            if surface.nearest(vertex + out * d, p.max_climb).is_none() {
                let ledge = d - step * 0.5;
                let target = vertex + out * (ledge + p.spill / cos);
                if !heights.iter().any(|&h| collision.hits(vertex + h, target + h)) {
                    moves.insert(key, target);
                }
                break;
            }
            if d + step <= d {
                break;
            }
            d += step;
        }
    }
    stats.spilled_vertices = moves.len();
    apply(polygons, moves)
}
