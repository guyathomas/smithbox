//! Moving the outline of new faces: past a ledge, or onto the border with another map.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_io::{Vector2, Vector3};

use super::grid::{Solids, Surface, Triangle};
use super::polygon::{area, flat, place, push_convex, sides, Place, Polygon};
use crate::nav_model::{max, min, NavGenParameters};

/// The edges that only one polygon has, with that polygon.
fn border_edges(polygons: &[Polygon]) -> impl Iterator<Item = (&Polygon, [Vector3; 2])> {
    let all = polygons.iter().flat_map(|polygon| sides(polygon));
    let edges: HashSet<_> = all.map(|edge| edge.map(place)).collect();
    let all = polygons.iter().flat_map(|polygon| sides(polygon).map(move |edge| (polygon, edge)));
    all.filter(move |(_, [a, b])| !edges.contains(&[place(*b), place(*a)]))
}

/// Moves corners. Polygons that have none of them stay as they are.
fn move_corners(polygons: Vec<Polygon>, moves: &HashMap<Place, Vector3>) -> Vec<Polygon> {
    let mut result = Vec::with_capacity(polygons.len());
    for mut polygon in polygons {
        let mut is_moved = false;
        for corner in &mut polygon {
            if let Some(&to) = moves.get(&place(*corner)) {
                *corner = to;
                is_moved = true;
            }
        }
        if !is_moved {
            result.push(polygon);
        } else if area(&polygon) > 1e-4 {
            push_convex(&mut result, polygon);
        }
    }
    result
}

/// Moves the edges near a border with another map onto it, so that the navmeshes can be joined there. Returns how many
/// corners moved.
pub(super) fn snap_to_borders(polygons: Vec<Polygon>, parameters: &NavGenParameters) -> (Vec<Polygon>, usize) {
    /// How straight along the border an edge must run.
    const ALONG: f32 = 0.9;
    let reach = parameters.agent_radius + parameters.max_edge_error + parameters.cell_size * 1.5;
    let height = parameters.max_climb * 1.5;
    let borders = parameters.borders.iter().filter_map(|&(a, b)| {
        let along = Vector2::new(b.x - a.x, b.z - a.z);
        (along.length_squared() > 1e-6).then(|| (a, b, along.normalize(), flat(a).distance(flat(b))))
    });
    let borders: Vec<_> = borders.collect();
    // The nearest place on a border that runs like an edge
    let onto = |at: Vector3, direction: Vector2| {
        let q = flat(at);
        let mut best = (None, reach);
        for &(a, b, along, length) in &borders {
            let t = (q - flat(a)).dot(along);
            if along.dot(direction).abs() < ALONG || t < -reach || t > length + reach {
                continue;
            }
            let y = a.y + (b.y - a.y) * (t / length).clamp(0.0, 1.0);
            if (at.y - y).abs() > height {
                continue;
            }
            let foot = flat(a) + along * t;
            let distance = q.distance(foot);
            if distance < best.1 {
                best = (Some(Vector3::new(foot.x, at.y, foot.y)), distance);
            }
        }
        best.0
    };

    let mut moves = HashMap::new();
    let mut moved = 0;
    for (_, [a, b]) in border_edges(&polygons) {
        let direction = Vector2::new(b.x - a.x, b.z - a.z);
        if direction.length_squared() < 1e-8 {
            continue;
        }
        let direction = direction.normalize();
        // Both ends or neither, so that the edge stays along the border
        let (Some(to_a), Some(to_b)) = (onto(a, direction), onto(b, direction)) else { continue };
        for (from, to) in [(a, to_a), (b, to_b)] {
            moves.entry(place(from)).or_insert_with(|| {
                moved += usize::from(from.distance_squared(to) > 1e-8);
                to
            });
        }
    }
    (move_corners(polygons, &moves), moved)
}

/// Moves the outline past ledges, unless something is in the way. Returns how many corners moved.
pub(super) fn spill_over_ledges(
    polygons: Vec<Polygon>,
    surface: &Surface,
    solids: &[Triangle],
    parameters: &NavGenParameters,
) -> (Vec<Polygon>, usize) {
    // The ways out at each corner
    let mut outwards = IndexMap::<_, (Vector3, Vec<Vector2>)>::new();
    for (polygon, [a, b]) in border_edges(&polygons) {
        let along = Vector2::new(b.x - a.x, b.z - a.z);
        if along.length_squared() < 1e-8 {
            continue;
        }
        let centre = polygon.iter().fold(Vector3::ZERO, |sum, &corner| sum + corner) / polygon.len() as f32;
        let mut outward = Vector2::new(along.y, -along.x).normalize();
        let middle = (a + b) / 2.0;
        if outward.dot(Vector2::new(middle.x - centre.x, middle.z - centre.z)) < 0.0 {
            outward = -outward;
        }
        for end in [a, b] {
            outwards.entry(place(end)).or_insert((end, Vec::new())).1.push(outward);
        }
    }

    let solids = Solids::new(solids);
    let step = max(0.02, parameters.cell_size * 0.5);
    let search = parameters.agent_radius + parameters.max_edge_error + parameters.cell_size;
    let middle = parameters.agent_height * 0.5;
    let heights = [min(parameters.max_climb + parameters.cell_height, middle), middle];
    let mut moves = HashMap::new();
    for (key, (vertex, outwards)) in outwards {
        let sum = outwards.iter().fold(Vector2::ZERO, |sum, &outward| sum + outward);
        // Where the outline touches itself there is no one way out
        if sum.length() < 0.3 {
            continue;
        }
        let out = sum.normalize();
        let cosine = max(outwards.iter().fold(1.0, |cosine, &outward| min(cosine, out.dot(outward))), 0.5);
        let out = Vector3::new(out.x, 0.0, out.y);
        let mut distance = step;
        let mut ledge = None;
        while distance <= search + 1e-4 {
            if surface.nearest(vertex + out * distance, parameters.max_climb).is_none() {
                ledge = Some(distance - step * 0.5);
                break;
            }
            distance += step;
        }
        let Some(ledge) = ledge else { continue };
        let target = vertex + out * (ledge + parameters.spill / cosine);
        let up = |height: f32| Vector3::new(0.0, height, 0.0);
        if !heights.iter().any(|&height| solids.block(vertex + up(height), target + up(height))) {
            moves.insert(key, target);
        }
    }
    (move_corners(polygons, &moves), moves.len())
}
