//! Convex blocker outlines and X/Z grid subdivision. Preserve the walkable (clockwise) winding when clipping.

use sb_io::{Error, Result, Vector2, Vector3};

use super::Polygon;
use crate::nav_model::compare_floats;
use crate::nav_rules::NavBlocker;

fn hull(mut points: Vec<Vector2>) -> Vec<Vector2> {
    points.sort_by(|a, b| compare_floats(a.x, b.x).then_with(|| compare_floats(a.y, b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: Vector2, a: Vector2, b: Vector2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut result = Vec::new();
    for _ in 0..2 {
        let start = result.len();
        for &p in &points {
            while result.len() >= start + 2 && cross(result[result.len() - 2], result[result.len() - 1], p) <= 0. {
                result.pop();
            }
            result.push(p);
        }
        result.pop();
        points.reverse();
    }
    result
}

pub(super) fn outline(points: &[Vector3], margin: f32) -> Vec<Vector3> {
    let mut corners = hull(points.iter().map(|v| Vector2::new(v.x, v.z)).collect());
    if margin > 0. {
        let mut expanded = Vec::new();
        for corner in corners {
            for k in 0..8 {
                let theta = k as f32 * std::f32::consts::PI / 4.;
                expanded
                    .push(corner + Vector2::new(theta.cos(), theta.sin()) * margin / (std::f32::consts::PI / 8.).cos());
            }
        }
        corners = hull(expanded);
    }
    corners.into_iter().map(|v| Vector3::new(v.x, 0., v.y)).collect()
}

pub(super) fn area(polygon: &[Vector3]) -> f32 {
    let mut area = 0.;
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        area += a.x * b.z - b.x * a.z;
    }
    area.abs() / 2.
}

fn directions(a: Vector3, b: Vector3, c: Vector3) -> (f64, f64, f64, f64) {
    (b.x as f64 - a.x as f64, b.z as f64 - a.z as f64, c.x as f64 - b.x as f64, c.z as f64 - b.z as f64)
}

pub(super) fn turn_sine(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    let (x, z, u, v) = directions(a, b, c);
    let lengths = ((x * x + z * z) * (u * u + v * v)).sqrt();
    if lengths > 1e-12 {
        ((x * v - z * u) / lengths) as f32
    } else {
        0.
    }
}
pub(super) fn turn(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    let (x, z, u, v) = directions(a, b, c);
    (x * v - z * u) as f32
}

pub(super) fn convex(polygon: &[Vector3]) -> bool {
    let n = polygon.len();
    (0..n).all(|i| turn_sine(polygon[i], polygon[(i + 1) % n], polygon[(i + 2) % n]) <= 1e-3)
}

/// Remove one unoccupied convex ear per pass, leaving any irreducible remainder for the final validity check.
pub(super) fn ear_clip(mut rest: Polygon) -> Vec<Polygon> {
    let mut result = Vec::new();
    while rest.len() > 3 {
        let n = rest.len();
        let mut cut = false;
        for i in 0..n {
            let (a, b, c) = (rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]);
            if turn_sine(a, b, c) > -1e-3 {
                continue;
            }
            if rest.iter().any(|&q| {
                q != a && q != b && q != c && turn(a, b, q) <= 0. && turn(b, c, q) <= 0. && turn(c, a, q) <= 0.
            }) {
                continue;
            }
            result.push(vec![a, b, c]);
            rest.remove(i);
            cut = true;
            break;
        }
        if !cut {
            break;
        }
    }
    if rest.len() >= 3 && area(&rest) > 1e-6 {
        result.push(rest)
    }
    result
}

pub(super) fn split_by_grid(polygons: Vec<Polygon>, size: f32) -> Result<Vec<Polygon>> {
    let mut result = Vec::new();
    let snap = |v: f32| {
        let rounded = (v / size).round_ties_even() * size;
        if (v - rounded).abs() < 0.02 {
            rounded
        } else {
            v
        }
    };
    for mut polygon in polygons {
        for p in &mut polygon {
            p.x = snap(p.x);
            p.z = snap(p.z)
        }
        let pieces = if convex(&polygon) { vec![polygon] } else { ear_clip(polygon) };
        for piece in pieces {
            for column in split_axis(piece, size, |p| p.x)? {
                for p in split_axis(column, size, |p| p.z)? {
                    if p.len() >= 3 && area(&p) > 1e-4 {
                        result.push(p);
                        super::check_count(result.len())?
                    }
                }
            }
        }
    }
    Ok(result)
}

fn split_axis(mut rest: Polygon, size: f32, axis: impl Fn(Vector3) -> f32) -> Result<Vec<Polygon>> {
    let mut pieces = Vec::new();
    let (lo, hi) = rest.iter().copied().map(&axis).fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let mut line = ((lo / size).floor() + 1.) * size;
    while line < hi - 1e-4 && rest.len() >= 3 {
        if line > lo + 1e-4 {
            let (below, above) = NavBlocker::split(rest, |q| line - axis(q));
            if below.len() >= 3 {
                pieces.push(below);
                super::check_count(pieces.len())?
            }
            rest = above;
        }
        let next = line + size;
        if next <= line {
            return Err(Error::invalid_data("Navigation grid spacing is below float precision"));
        }
        line = next;
    }
    if rest.len() >= 3 {
        pieces.push(rest)
    }
    Ok(pieces)
}
