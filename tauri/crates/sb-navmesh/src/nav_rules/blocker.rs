//! A box that no navmesh goes into, for a generated navmesh.

use sb_io::Vector3;

use crate::nav_model::compare_floats;

/// A box, turned any way: a corner and the three edges from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavBlocker {
    pub origin: Vector3,
    pub axes: [Vector3; 3],
}

impl NavBlocker {
    /// From eight corners, in the order [`corners`](Self::corners) has them.
    pub fn from_corners(corners: &[Vector3; 8]) -> Self {
        let origin = corners[0];
        Self { origin, axes: [1, 2, 4].map(|i| corners[i] - origin) }
    }

    /// The bits of a corner's place say which edges lead to it.
    pub fn corners(&self) -> [Vector3; 8] {
        std::array::from_fn(|i| {
            let along = |axis: usize| if i & 1 << axis != 0 { self.axes[axis] } else { Vector3::ZERO };
            self.origin + along(0) + along(1) + along(2)
        })
    }

    /// The box as twelve triangles.
    pub fn triangles(&self) -> [[Vector3; 3]; 12] {
        let c = self.corners();
        let quads = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        std::array::from_fn(|i| {
            let [a, b, d, e] = quads[i / 2];
            if i % 2 == 0 { [a, b, d] } else { [a, d, e] }.map(|corner| c[corner])
        })
    }

    /// The box with a margin on its sides, and reaching further down.
    pub fn widened(&self, margin: f32, depth_below: f32) -> Self {
        let slope = |axis: Vector3| axis.normalize().y.abs();
        // The first of the steepest edges
        let up = (1..3).fold(
            0,
            |up, i| {
                if compare_floats(slope(self.axes[i]), slope(self.axes[up])).is_gt() {
                    i
                } else {
                    up
                }
            },
        );
        let mut wide = *self;
        for (i, axis) in self.axes.into_iter().enumerate() {
            let direction = if axis.length_squared() > 1e-12 { axis.normalize() } else { Vector3::ZERO };
            if i == up {
                wide.axes[i] = axis + direction * depth_below;
                if direction.y >= 0.0 {
                    wide.origin -= direction * depth_below;
                }
            } else {
                wide.axes[i] = axis + direction * 2.0 * margin;
                wide.origin -= direction * margin;
            }
        }
        wide
    }

    /// Whether a point is in the box, or less than a tolerance away from it. With a negative one it must be that far inside.
    pub fn contains(&self, point: Vector3, tolerance: f32) -> bool {
        let to_point = point - self.origin;
        self.axes.iter().all(|&axis| {
            let length = axis.length();
            let along = to_point.dot(axis / length);
            // Not `contains` of a range: NaN is inside
            !(length < 1e-6 || along < -tolerance || along > length + tolerance)
        })
    }

    /// The parts of a convex polygon outside of the box, or `None` if it isn't touched. A box without a volume blocks nothing.
    pub fn outside(&self, polygon: &[Vector3]) -> Option<Vec<Vec<Vector3>>> {
        let bounds = |points: &[Vector3]| {
            points.iter().fold((Vector3::splat(f32::MAX), Vector3::splat(f32::MIN)), |(low, high), &point| {
                (low.min(point), high.max(point))
            })
        };
        let ((low, high), (box_low, box_high)) = (bounds(polygon), bounds(&self.corners()));
        let is_apart = |low: f32, high: f32, box_low: f32, box_high: f32| high < box_low || low > box_high;
        if is_apart(low.x, high.x, box_low.x, box_high.x)
            || is_apart(low.y, high.y, box_low.y, box_high.y)
            || is_apart(low.z, high.z, box_low.z, box_high.z)
        {
            return None;
        }

        let mut is_whole = true;
        let mut pieces = Vec::new();
        let mut rest = polygon.to_vec();
        for axis in self.axes {
            let length = axis.length();
            if length < 1e-6 {
                return None;
            }
            let normal = axis / length;
            let start = self.origin.dot(normal);
            for (normal, offset) in [(-normal, -start), (normal, start + length)] {
                let (outside, inside) = split(rest, |point| point.dot(normal) - offset);
                if is_whole && inside.is_empty() && outside.len() >= 3 {
                    return None;
                }
                is_whole &= outside.is_empty();
                if outside.len() >= 3 {
                    pieces.push(outside);
                }
                rest = inside;
                if rest.len() < 3 {
                    return Some(pieces);
                }
            }
        }
        Some(pieces)
    }
}

/// Splits a convex polygon where a distance changes its sign: what is above zero, and the rest.
pub(crate) fn split(polygon: Vec<Vector3>, distance: impl Fn(Vector3) -> f32) -> (Vec<Vector3>, Vec<Vector3>) {
    const EPSILON: f32 = 1e-5;
    let (mut above, mut rest) = (Vec::new(), Vec::new());
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let (da, db) = (distance(a), distance(b));
        if da > EPSILON {
            above.push(a);
        } else if da < -EPSILON {
            rest.push(a);
        } else {
            above.push(a);
            rest.push(a);
        }
        if (da > EPSILON && db < -EPSILON) || (da < -EPSILON && db > EPSILON) {
            let crossing = a + (b - a) * (da / (da - db));
            above.push(crossing);
            rest.push(crossing);
        }
    }
    // One that is all on one side keeps its corners there only
    if above.len() >= 3 && rest.len() < 3 {
        (polygon, Vec::new())
    } else if rest.len() >= 3 && above.len() < 3 {
        (Vec::new(), polygon)
    } else {
        (above, rest)
    }
}
