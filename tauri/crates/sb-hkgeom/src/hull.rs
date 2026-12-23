//! The convex hull `CollisionGeometry.ConvexHull` makes, face for face.

use std::collections::HashSet;

use sb_io::Vector3;

/// The faces of the convex hull of a point set (indices into it, wound outward). Incremental: a starting
/// tetrahedron, then each point outside the hull replaces the faces it sees, joined to the edges around them.
/// Fewer than 4 points, or points all in a plane, give no faces.
pub fn convex_hull(points: &[Vector3]) -> Vec<[usize; 3]> {
    start(points).map_or_else(Vec::new, |start| start.grow())
}

struct Hull<'a> {
    points: &'a [Vector3],
    /// How far outside a face a point has to be.
    tolerance: f32,
    /// The points of the starting tetrahedron.
    corners: [usize; 4],
    faces: Vec<[usize; 3]>,
}

/// The first point furthest away, by a measure that must be above zero.
fn furthest(points: &[Vector3], measure: impl Fn(Vector3) -> f32) -> Option<(usize, f32)> {
    let mut best = None;
    let mut best_distance = 0.0;
    for (i, &point) in points.iter().enumerate() {
        let distance = measure(point);
        if distance > best_distance {
            best_distance = distance;
            best = Some((i, distance));
        }
    }
    best
}

fn start(points: &[Vector3]) -> Option<Hull<'_>> {
    if points.len() < 4 {
        return None;
    }

    let first = points[0];
    let low = points.iter().fold(first, |low, &p| low.min(p));
    let high = points.iter().fold(first, |high, &p| high.max(p));
    let size = (high - low).length() * 1e-5;
    let tolerance = if size.is_nan() { size } else { size.max(1e-6) };

    // Two far points, the point furthest from their line, and the one furthest from that plane
    let (i1, distance) = furthest(points, |p| p.distance_squared(first))?;
    if distance < tolerance * tolerance {
        return None;
    }
    let line = (points[i1] - first).normalize();
    let (i2, distance) = furthest(points, |p| {
        let v = p - first;
        (v - line * v.dot(line)).length_squared()
    })?;
    if distance < tolerance * tolerance {
        return None;
    }
    let normal = (points[i1] - first).cross(points[i2] - first).normalize();
    let (i3, distance) = furthest(points, |p| (p - first).dot(normal).abs())?;
    if distance < tolerance {
        return None;
    }

    let centroid = (first + points[i1] + points[i2] + points[i3]) / 4.0;
    let outward = |a: usize, b: usize, c: usize| {
        let normal = (points[b] - points[a]).cross(points[c] - points[a]);
        if normal.dot(points[a] - centroid) >= 0.0 {
            [a, b, c]
        } else {
            [a, c, b]
        }
    };
    let faces = vec![outward(0, i1, i2), outward(0, i1, i3), outward(0, i2, i3), outward(i1, i2, i3)];
    Some(Hull { points, tolerance, corners: [0, i1, i2, i3], faces })
}

impl Hull<'_> {
    fn sees(&self, [a, b, c]: [usize; 3], point: Vector3) -> bool {
        let a = self.points[a];
        let normal = (self.points[b] - a).cross(self.points[c] - a);
        let length = normal.length();
        length > 1e-12 && (normal / length).dot(point - a) > self.tolerance
    }

    fn grow(mut self) -> Vec<[usize; 3]> {
        for (i, &point) in self.points.iter().enumerate() {
            if self.corners.contains(&i) {
                continue;
            }
            let (visible, kept): (Vec<_>, Vec<_>) =
                self.faces.iter().copied().partition(|&face| self.sees(face, point));
            if visible.is_empty() {
                continue;
            }

            // The horizon: edges of visible faces whose twin (reversed) edge isn't on a visible face
            let mut seen = HashSet::new();
            let mut edges = Vec::new();
            for [a, b, c] in visible {
                edges.extend([(a, b), (b, c), (c, a)].into_iter().filter(|&edge| seen.insert(edge)));
            }

            // Kept faces and the new ones keep their winding: an edge (a, b) of a removed face becomes (a, b, i)
            self.faces = kept;
            self.faces.extend(edges.iter().filter(|&&(a, b)| !seen.contains(&(b, a))).map(|&(a, b)| [a, b, i]));
        }
        self.faces
    }
}
