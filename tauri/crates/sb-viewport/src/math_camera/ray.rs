use sb_io::Vector3;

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

    /// Where the ray enters the box, or leaves it when it starts inside. A box behind the ray is hit as well, as in C#:
    /// the distance is negative then. C#: `RayBoxIntersection`, and `Ray.Intersects` for only yes or no.
    ///
    /// A ray that runs along a side touches it. C# calculates with NaN then, and also says yes when it passes the box
    /// by.
    pub fn hit_box(&self, bounds: &BoundingBox) -> Option<f32> {
        let slab = |min: f32, max: f32, origin: f32, direction: f32| {
            let (a, b) = ((min - origin) / direction, (max - origin) / direction);
            if a.is_nan() || b.is_nan() {
                (f32::NEG_INFINITY, f32::INFINITY)
            } else if a > b {
                (b, a)
            } else {
                (a, b)
            }
        };
        let (min, max) = (bounds.min, bounds.max);
        let (mut enter, mut leave) = slab(min.x, max.x, self.origin.x, self.direction.x);
        for (a, b) in
            [slab(min.y, max.y, self.origin.y, self.direction.y), slab(min.z, max.z, self.origin.z, self.direction.z)]
        {
            if enter > b || a > leave {
                return None;
            }
            enter = enter.max(a);
            leave = leave.min(b);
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
