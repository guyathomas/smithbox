//! Triangles of about the same size: long edges are halved, and pairs of triangles turned to have wider angles.

use std::collections::HashMap;

use sb_io::Vector3;

use super::grid::Surface;
use super::polygon::{area, cross, flat_distance, min_angle, ordered, place, sides, sign, Polygon};
use crate::nav_model::{max, min, Corners, NavGenParameters};

/// The polygons as triangles without edges longer than the limit. Returns how many edges were halved and how many turned.
pub(super) fn refine(
    polygons: Vec<Polygon>,
    surface: Option<&Surface>,
    parameters: &NavGenParameters,
) -> (Vec<Polygon>, [usize; 2]) {
    let range = parameters.surface_range();
    let mut halved = 0;
    let mut triangles = triangulate(polygons);
    if parameters.triangle_edge > 0.0 {
        let limit = max(0.5, parameters.triangle_edge);
        for _ in 0..12 {
            let mut middles = HashMap::new();
            for [a, b] in triangles.iter().flat_map(|triangle| sides(triangle)) {
                let [a, b] = ordered(a, b);
                if flat_distance(a, b) > limit {
                    let middle = (a + b) / 2.0;
                    let middle = surface.map_or(middle, |surface| surface.drop_onto(middle, range));
                    middles.entry([a, b].map(place)).or_insert(middle);
                }
            }
            if middles.is_empty() {
                break;
            }
            halved += middles.len();
            let middle = |a: Vector3, b: Vector3| middles.get(&ordered(a, b).map(place)).copied();
            triangles = triangles.into_iter().flat_map(|triangle| subdivide(triangle, &middle)).collect();
        }
    }
    let (triangles, turned) = flip(&triangles, surface, parameters);
    (triangles, [halved, turned])
}

/// Cuts polygons into triangles from their first corner. Triangles stay as they are.
pub(super) fn triangulate(polygons: Vec<Polygon>) -> Vec<Polygon> {
    let mut result = Vec::with_capacity(polygons.len());
    for polygon in polygons {
        if polygon.len() == 3 {
            result.push(polygon);
        } else if let Some((&first, others)) = polygon.split_first() {
            let triangles = others.windows(2).map(|pair| vec![first, pair[0], pair[1]]);
            result.extend(triangles.filter(|triangle| cross(triangle[0], triangle[1], triangle[2]).abs() / 2.0 > 1e-6));
        }
    }
    result
}

/// Cuts a triangle at the middles of its edges.
fn subdivide(triangle: Polygon, middle: &dyn Fn(Vector3, Vector3) -> Option<Vector3>) -> Vec<Polygon> {
    let corner = |k: usize| triangle[k % 3];
    let middles = [0, 1, 2].map(|k| middle(corner(k), corner(k + 1)));
    match middles {
        [None, None, None] => vec![triangle],
        [Some(m0), Some(m1), Some(m2)] => {
            vec![vec![corner(0), m0, m2], vec![m0, corner(1), m1], vec![m2, m1, corner(2)], vec![m0, m1, m2]]
        }
        _ => {
            let is_one = middles.iter().flatten().count() == 1;
            // The edge that is halved alone, or that alone isn't
            let k = middles.iter().position(|middle| middle.is_some() == is_one).unwrap_or(0);
            let [a, b, c] = [corner(k), corner(k + 1), corner(k + 2)];
            match [middles[k], middles[(k + 1) % 3], middles[(k + 2) % 3]] {
                [Some(m), ..] => vec![vec![a, m, c], vec![m, b, c]],
                [None, Some(mbc), Some(mca)] => {
                    // What is left of it is cut where that is shorter
                    let quad = if flat_distance(a, mbc) <= flat_distance(b, mca) {
                        [vec![a, b, mbc], vec![a, mbc, mca]]
                    } else {
                        [vec![a, b, mca], vec![b, mbc, mca]]
                    };
                    let mut pieces = vec![vec![mbc, c, mca]];
                    pieces.extend(quad);
                    pieces
                }
                _ => vec![triangle],
            }
        }
    }
}

/// Turns the edge between two triangles where the other two corners make wider angles and the new edge stays on the
/// collision. Returns how many.
pub(super) fn flip(
    triangles: &[Polygon],
    surface: Option<&Surface>,
    parameters: &NavGenParameters,
) -> (Vec<Polygon>, usize) {
    let range = parameters.surface_range();
    let error = max(0.15, parameters.contour_error);
    let max_edge = if parameters.triangle_edge > 0.0 { parameters.triangle_edge * 1.5 } else { f32::MAX };
    let is_on_collision = |at: Vector3| {
        surface.is_none_or(|surface| surface.nearest(at, range).is_some_and(|y| (y - at.y).abs() <= error))
    };

    let mut corners = Corners::default();
    let faces = triangles.iter().map(|triangle| [0, 1, 2].map(|k| corners.add(triangle[k])));
    let mut faces: Vec<_> = faces.filter(|&[a, b, c]| a != b && b != c && a != c).collect();
    let points = corners.points;
    let sign_of = |&[a, b, c]: &[usize; 3]| sign(cross(points[a], points[b], points[c]));
    let mut signs: Vec<_> = faces.iter().map(sign_of).collect();
    let edges = |[a, b, c]: [usize; 3]| [(a, b), (b, c), (c, a)];
    let mut owners = HashMap::new();
    for (f, &face) in faces.iter().enumerate() {
        owners.extend(edges(face).map(|edge| (edge, f)));
    }

    let mut turned = 0;
    for _ in 0..6 {
        let before = turned;
        for f1 in 0..faces.len() {
            for k in 0..3 {
                let [s, t, c] = [0, 1, 2].map(|i| faces[f1][(k + i) % 3]);
                let Some(&f2) = owners.get(&(t, s)).filter(|&&f2| f2 != f1) else { continue };
                let other = faces[f2];
                let after_t = other.iter().position(|&v| v == t).map_or(0, |j| j + 1);
                let d = other[(after_t + 1) % 3];
                if other[after_t % 3] != s || c == d || owners.contains_key(&(c, d)) || owners.contains_key(&(d, c)) {
                    continue;
                }
                let [ps, pt, pc, pd] = [s, t, c, d].map(|v| points[v]);
                let now = min(min_angle([ps, pt, pc]), min_angle([pt, ps, pd]));
                let then = min(min_angle([pc, ps, pd]), min_angle([pd, pt, pc]));
                if then <= now + 1.0 {
                    continue;
                }
                // Both must be wound as before, and have an area
                let is_right = |area: f32| sign(area) == signs[f1] && area.abs() >= 1e-4;
                if !is_right(cross(pc, ps, pd)) || !is_right(cross(pd, pt, pc)) {
                    continue;
                }
                let inside = [(pc + pd) / 2.0, (pc + ps + pd) / 3.0, (pd + pt + pc) / 3.0];
                if flat_distance(pc, pd) > max_edge || !inside.into_iter().all(is_on_collision) {
                    continue;
                }
                for f in [f1, f2] {
                    for edge in edges(faces[f]) {
                        if owners.get(&edge) == Some(&f) {
                            owners.remove(&edge);
                        }
                    }
                }
                (faces[f1], faces[f2]) = ([c, s, d], [d, t, c]);
                signs[f2] = signs[f1];
                for f in [f1, f2] {
                    owners.extend(edges(faces[f]).map(|edge| (edge, f)));
                }
                turned += 1;
            }
        }
        if turned == before {
            break;
        }
    }
    (faces.into_iter().map(|face| face.map(|v| points[v]).to_vec()).collect(), turned)
}

/// Splits faces where the collision under them is higher or lower than they are, so that they follow the ground. Returns how
/// many were split.
pub(super) fn follow_ground(
    mut polygons: Vec<Polygon>,
    surface: &Surface,
    parameters: &NavGenParameters,
) -> (Vec<Polygon>, usize) {
    let range = parameters.surface_range();
    let min_split = max(0.05, parameters.contour_min_edge) * 2.0;
    let is_off = |at: Vector3| surface.nearest(at, range).is_some_and(|y| (y - at.y).abs() > parameters.contour_error);
    // A corner on the other side of a step would make a wall of the face
    let steepest = (parameters.max_slope.clamp(1.0, 89.0) * std::f32::consts::PI / 180.0).tan();
    let is_walkable = |from: Vector3, to: Vector3| (to.y - from.y).abs() <= steepest * flat_distance(from, to) + 1e-4;
    // Whether the ground under a line is one surface, without a step or a ledge
    let is_continuous = |a: Vector3, b: Vector3| {
        const STEPS: u8 = 8;
        let step = flat_distance(a, b) / f32::from(STEPS);
        let mut last = None;
        (0..=STEPS).all(|i| {
            let at = a.lerp(b, f32::from(i) / f32::from(STEPS));
            let Some(y) = surface.nearest(at, range) else { return false };
            let is_break = last.is_some_and(|last: f32| (y - last).abs() > steepest * step + parameters.cell_height);
            last = Some(y);
            !is_break
        })
    };

    let mut split = 0;
    for _ in 0..8 {
        let mut middles = HashMap::new();
        for [a, b] in polygons.iter().flat_map(|polygon| sides(polygon)).map(|[a, b]| ordered(a, b)) {
            let key = [a, b].map(place);
            if middles.contains_key(&key) || flat_distance(a, b) < min_split {
                continue;
            }
            let middle = (a + b) / 2.0;
            if is_off(middle) {
                let placed = surface.drop_onto(middle, range);
                if is_walkable(a, placed) && is_walkable(placed, b) && is_continuous(a, b) {
                    middles.insert(key, placed);
                }
            }
        }

        let before = split;
        let mut next = Vec::with_capacity(polygons.len());
        for polygon in polygons {
            let centre = polygon.iter().fold(Vector3::ZERO, |sum, &corner| sum + corner) / polygon.len() as f32;
            let on_ground = surface.drop_onto(centre, range);
            let is_off = area(&polygon) >= min_split * min_split / 4.0 && is_off(centre);
            let can_follow = polygon.iter().all(|&corner| is_walkable(corner, on_ground))
                && (!is_off || polygon.iter().all(|&corner| is_continuous(corner, centre)));
            let is_off = is_off && can_follow;

            let mut outline = Vec::with_capacity(polygon.len() * 2);
            let mut splits = Vec::new();
            for (k, [a, b]) in sides(&polygon).enumerate() {
                outline.push(a);
                if let Some(&middle) = middles.get(&ordered(a, b).map(place)) {
                    outline.push(middle);
                    splits.push((k, middle));
                }
            }
            if splits.is_empty() && !is_off {
                next.push(polygon);
                continue;
            }
            split += 1;
            if let (3, false, &[(k, middle)]) = (polygon.len(), is_off, &splits[..]) {
                let [a, b, c] = [0, 1, 2].map(|i| polygon[(k + i) % 3]);
                next.extend([vec![a, middle, c], vec![middle, b, c]]);
                continue;
            }
            let hub = if can_follow { on_ground } else { centre };
            next.extend(sides(&outline).map(|[a, b]| vec![a, b, hub]).filter(|triangle| area(triangle) > 1e-5));
        }
        polygons = next;
        if split == before {
            break;
        }
    }
    (polygons, split)
}
