//! Oriented boxes excluded from generated or stitched walkable space.

use super::bounds;
use crate::nav_model::compare_floats;
use sb_io::Vector3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavBlocker {
    pub origin: Vector3,
    /// Orthogonal axes, including their lengths.
    pub axes: [Vector3; 3],
}

impl NavBlocker {
    pub fn from_corners(c: &[Vector3; 8]) -> Self {
        Self { origin: c[0], axes: [c[1] - c[0], c[2] - c[0], c[4] - c[0]] }
    }

    pub fn corners(&self) -> [Vector3; 8] {
        std::array::from_fn(|i| {
            self.axes
                .iter()
                .enumerate()
                .fold(self.origin, |p, (bit, &axis)| p + if i & (1 << bit) != 0 { axis } else { Vector3::ZERO })
        })
    }

    pub fn triangles(&self) -> Vec<Vector3> {
        let c = self.corners();
        let quads = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)];
        quads.into_iter().flat_map(|(a, b, d, e)| [c[a], c[b], c[d], c[a], c[d], c[e]]).collect()
    }

    pub fn widened(&self, margin: f32, depth_below: f32) -> Self {
        let mut result = *self;
        let directions = self.axes.map(|v| (v.length_squared() > 1e-12).then(|| v.normalize()));
        let up = (0..3)
            .filter(|&i| directions[i].is_some())
            .min_by(|&a, &b| compare_floats(directions[b].unwrap().y.abs(), directions[a].unwrap().y.abs()));
        for (i, dir) in directions.into_iter().enumerate() {
            let Some(dir) = dir else { continue };
            if Some(i) == up {
                result.axes[i] += dir * depth_below;
                if dir.y >= 0.0 {
                    result.origin -= dir * depth_below;
                }
            } else {
                result.axes[i] += dir * 2.0 * margin;
                result.origin -= dir * margin;
            }
        }
        result
    }

    pub fn contains(&self, point: Vector3, tolerance: f32) -> bool {
        let d = point - self.origin;
        for axis in self.axes {
            let length = axis.length();
            if length < 1e-6 {
                return false;
            }
            let t = d.dot(axis / length);
            if t < -tolerance || t > length + tolerance {
                return false;
            }
        }
        true
    }

    /// Convex pieces of the polygon outside this box, retaining its winding.
    pub fn outside(&self, polygon: &[Vector3]) -> Vec<Vec<Vector3>> {
        self.clip(polygon).unwrap_or_else(|| vec![polygon.to_vec()])
    }

    /// None when the generator keeps the original polygon, including a complete miss on any one plane.
    pub(crate) fn clip(&self, polygon: &[Vector3]) -> Option<Vec<Vec<Vector3>>> {
        let (lo, hi) = bounds(self.corners());
        let (a, b) = bounds(polygon.iter().copied());
        if b.x < lo.x || a.x > hi.x || b.y < lo.y || a.y > hi.y || b.z < lo.z || a.z > hi.z {
            return None;
        }
        let mut pieces = Vec::new();
        let mut rest = polygon.to_vec();
        for axis in self.axes {
            let length = axis.length();
            if length < 1e-6 {
                return None;
            }
            let n = axis / length;
            let offset = self.origin.dot(n);
            for (normal, distance) in [(-n, -offset), (n, offset + length)] {
                let (outside, inside) = Self::split(rest, |p| p.dot(normal) - distance);
                if outside.len() >= 3 {
                    pieces.push(outside)
                }
                rest = inside;
                if rest.len() < 3 {
                    if pieces.len() == 1 && rest.is_empty() {
                        return None;
                    }
                    return Some(pieces);
                }
            }
        }
        Some(pieces)
    }

    /// Sutherland-Hodgman splitting, keeping vertices on the cutting plane on both sides.
    pub fn split(polygon: Vec<Vector3>, distance: impl Fn(Vector3) -> f32) -> (Vec<Vector3>, Vec<Vector3>) {
        const EPS: f32 = 1e-5;
        let (mut positive, mut rest) = (Vec::new(), Vec::new());
        for (i, &a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            let (da, db) = (distance(a), distance(b));
            if da > EPS {
                positive.push(a)
            } else if da < -EPS {
                rest.push(a)
            } else {
                positive.push(a);
                rest.push(a);
            }
            if (da > EPS && db < -EPS) || (da < -EPS && db > EPS) {
                let crossing = a + (b - a) * (da / (da - db));
                positive.push(crossing);
                rest.push(crossing);
            }
        }
        match (positive.len() >= 3, rest.len() >= 3) {
            (true, false) => (polygon, vec![]),
            (false, true) => (vec![], polygon),
            _ => (positive, rest),
        }
    }
}
