//! Polygons seen from above: their area, whether they bend in, and cutting them up.

use sb_io::{Vector2, Vector3};

use crate::nav_model::{max, min};
use crate::nav_rules::blocker::split;

/// The corners of a face, in order. Faces that meet have corners at exactly the same places.
pub type Polygon = Vec<Vector3>;

/// A place to look something up by. 0 and -0 are the same.
pub(super) type Place = [u32; 3];

pub(super) fn place(at: Vector3) -> Place {
    [at.x, at.y, at.z].map(|value| (value + 0.0).to_bits())
}

/// Both ends of an edge in a fixed order, so that the faces on it get the same point in its middle.
pub(super) fn ordered(a: Vector3, b: Vector3) -> [Vector3; 2] {
    let is_first = a.x < b.x || (a.x == b.x && (a.z < b.z || (a.z == b.z && a.y <= b.y)));
    if is_first {
        [a, b]
    } else {
        [b, a]
    }
}

/// The edges of a polygon, from each corner to the next.
pub(super) fn sides(polygon: &[Vector3]) -> impl Iterator<Item = [Vector3; 2]> + '_ {
    polygon.iter().enumerate().map(|(k, &a)| [a, polygon[(k + 1) % polygon.len()]])
}

pub(super) fn flat(v: Vector3) -> Vector2 {
    Vector2::new(v.x, v.z)
}

/// How far two points are from each other, seen from above.
pub(super) fn flat_distance(a: Vector3, b: Vector3) -> f32 {
    Vector2::new(b.x - a.x, b.z - a.z).length()
}

/// Twice the area of a triangle seen from above, below 0 if it is wound the other way.
pub(super) fn cross(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x)
}

pub(super) fn sign(value: f32) -> i32 {
    i32::from(value > 0.0) - i32::from(value < 0.0)
}

/// The smallest angle of a triangle seen from above, in degrees.
pub(super) fn min_angle([a, b, c]: [Vector3; 3]) -> f32 {
    let angle = |p: Vector3, q: Vector3, r: Vector3| {
        let (u, w) = (Vector2::new(q.x - p.x, q.z - p.z), Vector2::new(r.x - p.x, r.z - p.z));
        let lengths = u.length() * w.length();
        if lengths < 1e-9 {
            0.0
        } else {
            (u.dot(w) / lengths).clamp(-1.0, 1.0).acos() * 180.0 / std::f32::consts::PI
        }
    };
    min(angle(a, b, c), min(angle(b, c, a), angle(c, a, b)))
}

pub(super) fn area(polygon: &[Vector3]) -> f32 {
    let area = sides(polygon).fold(0.0, |area, [a, b]| area + (a.x * b.z - b.x * a.z));
    area.abs() / 2.0
}

/// The sine of the turn at the second of three corners. In `f64`, as far from the origin a step of an `f32` is enough to tip
/// a corner that is nearly straight.
fn turn_sine(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    let [abx, abz, bcx, bcz] =
        [(b.x, a.x), (b.z, a.z), (c.x, b.x), (c.z, b.z)].map(|(to, from)| f64::from(to) - f64::from(from));
    let lengths = ((abx * abx + abz * abz) * (bcx * bcx + bcz * bcz)).sqrt();
    if lengths > 1e-12 {
        ((abx * bcz - abz * bcx) / lengths) as f32
    } else {
        0.0
    }
}

/// Above 0 if three corners turn the wrong way.
pub(super) fn turn(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    let [abx, abz, bcx, bcz] =
        [(b.x, a.x), (b.z, a.z), (c.x, b.x), (c.z, b.z)].map(|(to, from)| f64::from(to) - f64::from(from));
    (abx * bcz - abz * bcx) as f32
}

pub(super) fn is_convex(polygon: &[Vector3]) -> bool {
    let corner = |k: usize| polygon[k % polygon.len()];
    // `!` and `>`, as NaN is no bend
    !(0..polygon.len()).any(|k| turn_sine(corner(k), corner(k + 1), corner(k + 2)) > 1e-3)
}

/// Cuts a polygon into triangles of its own corners. What can't be cut stays as one piece.
pub(super) fn clip_ears(polygon: &[Vector3]) -> Vec<Polygon> {
    let mut result = Vec::new();
    let mut rest = polygon.to_vec();
    for _ in 0..polygon.len() * polygon.len() {
        let count = rest.len();
        if count <= 3 {
            break;
        }
        let ear = (0..count).find_map(|i| {
            let [a, b, c] = [rest[(i + count - 1) % count], rest[i], rest[(i + 1) % count]];
            // The winding of a corner that is nearly straight is noise
            let is_ear = turn_sine(a, b, c) <= -1e-3;
            let is_in = |q: Vector3| turn(a, b, q) <= 0.0 && turn(b, c, q) <= 0.0 && turn(c, a, q) <= 0.0;
            let is_empty = || !rest.iter().any(|&q| q != a && q != b && q != c && is_in(q));
            (is_ear && is_empty()).then(|| (i, vec![a, b, c]))
        });
        let Some((i, triangle)) = ear else { break };
        result.push(triangle);
        rest.remove(i);
    }
    if rest.len() >= 3 && area(&rest) > 1e-6 {
        result.push(rest);
    }
    result
}

/// A polygon as it is if it's convex, and otherwise its triangles.
pub(super) fn push_convex(polygons: &mut Vec<Polygon>, polygon: Polygon) {
    if is_convex(&polygon) {
        polygons.push(polygon);
    } else {
        polygons.extend(clip_ears(&polygon));
    }
}

/// Cuts polygons along the lines of a grid.
pub(super) fn split_by_grid(polygons: &[Polygon], size: f32) -> Vec<Polygon> {
    // A corner near a line goes onto it. That depends on the corner alone, so that all faces with it agree, and no sliver is
    // left beside it
    let snapped = |at: f32| {
        let line = (at / size).round_ties_even() * size;
        if (at - line).abs() < 0.02 {
            line
        } else {
            at
        }
    };
    let mut convex = Vec::new();
    for polygon in polygons {
        let snapped = polygon.iter().map(|&at| Vector3::new(snapped(at.x), at.y, snapped(at.z)));
        push_convex(&mut convex, snapped.collect());
    }
    let columns = convex.into_iter().flat_map(|polygon| split_axis(polygon, size, |at| at.x));
    let pieces = columns.flat_map(|column| split_axis(column, size, |at| at.z));
    pieces.filter(|piece| piece.len() >= 3 && area(piece) > 1e-4).collect()
}

fn split_axis(polygon: Polygon, size: f32, axis: impl Fn(Vector3) -> f32) -> Vec<Polygon> {
    let values = || polygon.iter().map(|&at| axis(at));
    let (low, high) = (values().fold(f32::INFINITY, min), values().fold(f32::NEG_INFINITY, max));
    let mut pieces = Vec::new();
    let mut rest = polygon;
    let mut line = ((low / size).floor() + 1.0) * size;
    while line < high - 1e-4 && rest.len() >= 3 {
        if line > low + 1e-4 {
            let (below, above) = split(rest, |at| line - axis(at));
            if below.len() >= 3 {
                pieces.push(below);
            }
            rest = above;
        }
        line += size;
    }
    if rest.len() >= 3 {
        pieces.push(rest);
    }
    pieces
}

/// The convex outline around points seen from above, wider by a margin.
pub(super) fn outline(points: &[Vector3], margin: f32) -> Vec<Vector2> {
    let around = hull(points.iter().map(|&at| flat(at)).collect());
    if margin <= 0.0 {
        return around;
    }
    let eighth = std::f32::consts::PI / 8.0;
    let circle = |k: usize| {
        let angle = k as f32 * std::f32::consts::PI / 4.0;
        Vector2::new(angle.cos(), angle.sin()) * margin / eighth.cos()
    };
    hull(around.into_iter().flat_map(|corner| (0..8).map(move |k| corner + circle(k))).collect())
}

fn hull(mut points: Vec<Vector2>) -> Vec<Vector2> {
    points.sort_by(|a, b| crate::nav_model::compare_floats(a.x, b.x).then(crate::nav_model::compare_floats(a.y, b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |o: Vector2, a: Vector2, b: Vector2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut hull: Vec<Vector2> = Vec::new();
    let mut walk = |points: &mut dyn Iterator<Item = &Vector2>| {
        let start = hull.len();
        for &point in points {
            while hull.len() >= start + 2 && turn(hull[hull.len() - 2], hull[hull.len() - 1], point) <= 0.0 {
                hull.pop();
            }
            hull.push(point);
        }
        hull.pop();
    };
    walk(&mut points.iter());
    walk(&mut points.iter().rev());
    hull
}
