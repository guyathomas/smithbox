use sb_io::{Matrix4x4, Vector3};

use super::BoundingBox;

/// A line from a point in one direction. C#: `Veldrid.Utilities.Ray`, and the ray functions of `ViewportUtils`.
///
/// The tests return the distance as a multiple of the direction's length. It is never NaN.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vector3,
    pub direction: Vector3,
}

impl Ray {
    pub const fn new(origin: Vector3, direction: Vector3) -> Self {
        Self { origin, direction }
    }

    /// The ray in the space of an object. `to_object` is the inverse of the object's world matrix. The direction isn't
    /// made 1 long again, so a distance means the same point in both spaces.
    pub fn transform(&self, to_object: &Matrix4x4) -> Self {
        Self::new(self.origin.transform(to_object), self.direction.transform_normal(to_object))
    }

    /// Where the ray enters the box, or leaves it when it starts inside. A box behind the ray is hit as well, as in C#:
    /// the distance is negative then. The corners may be swapped. C#: `RayBoxIntersection`, and `Ray.Intersects` for
    /// only yes or no.
    ///
    /// A ray that runs along a side touches it, and NaN hits nothing. C# has NaN in both cases, and can then also say
    /// yes when the ray passes the box by.
    pub fn hit_box(&self, bounds: &BoundingBox) -> Option<f32> {
        let (from, to, origin, direction) = (bounds.min, bounds.max, self.origin, self.direction);
        let (mut enter, mut leave) = (f32::NEG_INFINITY, f32::INFINITY);
        for (from, to, origin, direction) in [
            (from.x, to.x, origin.x, direction.x),
            (from.y, to.y, origin.y, direction.y),
            (from.z, to.z, origin.z, direction.z),
        ] {
            if direction == 0.0 {
                if (from <= origin && origin <= to) || (to <= origin && origin <= from) {
                    continue;
                }
                return None;
            }
            let (a, b) = ((from - origin) / direction, (to - origin) / direction);
            let (a, b) = if a > b { (b, a) } else { (a, b) };
            // The other way around, NaN would be a hit
            if !(enter <= b && a <= leave) {
                return None;
            }
            enter = if a > enter { a } else { enter };
            leave = if b < leave { b } else { leave };
        }
        Some(if enter < 0.0 { leave } else { enter })
    }

    /// Where the ray enters the sphere. A ray that starts inside misses it, as in C#. C#: `RaySphereIntersection`.
    pub fn hit_sphere(&self, center: Vector3, radius: f32) -> Option<f32> {
        let from_center = self.origin - center;
        let a = self.direction.dot(self.direction);
        let b = 2.0 * from_center.dot(self.direction);
        let c = from_center.dot(from_center) - (radius * radius);
        let discriminant = (b * b) - (4.0 * a * c);
        if discriminant < 0.0 {
            return None;
        }
        let distance = (-b - discriminant.sqrt()) / (2.0 * a);
        (distance >= 0.0).then_some(distance)
    }

    /// Where the line crosses the plane, also behind the ray. C#: `RayPlaneIntersection`.
    pub fn hit_plane(&self, point: Vector3, normal: Vector3) -> Option<f32> {
        let slope = self.direction.dot(normal);
        let distance = (point - self.origin).dot(normal) / slope;
        (slope != 0.0 && !distance.is_nan()).then_some(distance)
    }

    /// Where the ray hits the triangle, from either side. C#: `Ray.Intersects`.
    pub fn hit_triangle(&self, [v1, v2, v3]: [Vector3; 3]) -> Option<f32> {
        const EPSILON: f32 = 1e-6;
        let (e1, e2) = (v2 - v1, v3 - v1);
        let p = self.direction.cross(e2);
        let determinant = e1.dot(p);
        if determinant > -EPSILON && determinant < EPSILON {
            return None;
        }
        let inverse = 1.0 / determinant;

        let t = self.origin - v1;
        let u = t.dot(p) * inverse;
        if u < 0.0 || u > 1.0 {
            return None;
        }
        let q = t.cross(e1);
        let v = self.direction.dot(q) * inverse;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let distance = e2.dot(q) * inverse;
        (distance > EPSILON).then_some(distance)
    }
}
