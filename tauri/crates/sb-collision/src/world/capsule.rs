//! Contacts of an upright capsule, positioned at the player's feet, against collision triangles.

use super::{finite, is_slide, tree::ray_triangle, CollisionSet};
use sb_io::Vector3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    pub radius: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub depth: f32,
    pub normal: Vector3,
    pub face: Vector3,
    pub point: Vector3,
    pub material: u32,
}

impl Capsule {
    pub fn new(radius: f32, height: f32) -> Self {
        let radius = radius.max(0.01);
        Self { radius, height: height.max(radius * 2.) }
    }
    pub fn bottom(&self, feet: Vector3) -> Vector3 {
        feet + Vector3::new(0., self.radius, 0.)
    }
    pub fn top(&self, feet: Vector3) -> Vector3 {
        feet + Vector3::new(0., self.height - self.radius, 0.)
    }

    pub fn penetration(&self, set: &CollisionSet, feet: Vector3) -> f32 {
        let (bottom, top) = (self.bottom(feet), self.top(feet));
        let r = Vector3::splat(self.radius);
        let mut depth = 0f32;
        set.overlap(bottom.min(top) - r, bottom.max(top) + r, |_, _, triangle| {
            let (d, _, _) = segment_triangle(bottom, top, triangle);
            depth = depth.max(self.radius - d.sqrt());
        });
        depth
    }
    pub fn overlaps(&self, set: &CollisionSet, feet: Vector3, allowance: f32) -> bool {
        self.penetration(set, feet) > allowance
    }

    pub fn depenetrate(&self, set: &CollisionSet, feet: &mut Vector3, allowance: f32, rounds: usize) -> bool {
        for _ in 0..rounds {
            let Some(hit) = self.deepest(set, *feet, allowance, None) else { return true };
            let push = hit.normal * (hit.depth - allowance * 0.5);
            if push == Vector3::ZERO {
                return true;
            }
            if !finite(*feet + push) {
                return false;
            }
            *feet += push;
        }
        !self.overlaps(set, *feet, allowance)
    }

    /// With a minimum ground slope cosine, ignore steep and sideways contacts and optionally slippery materials.
    pub fn deepest(
        &self,
        set: &CollisionSet,
        feet: Vector3,
        allowance: f32,
        ground: Option<(f32, bool)>,
    ) -> Option<Contact> {
        let (bottom, top) = (self.bottom(feet), self.top(feet));
        let r = Vector3::splat(self.radius);
        let mut best = allowance;
        let mut result = None;
        set.overlap(bottom.min(top) - r, bottom.max(top) + r, |mesh, t, triangle| {
            let (d, on_segment, point) = segment_triangle(bottom, top, triangle);
            let distance = d.sqrt();
            let depth = self.radius - distance;
            if depth <= best {
                return;
            }
            let [a, b, c] = triangle;
            let mut face = (b - a).cross(c - a);
            let length = face.length();
            if length < 1e-12 || !length.is_finite() {
                return;
            }
            face /= length;
            if face.y < 0. {
                face = -face
            }
            let normal = if distance > 1e-5 { (on_segment - point) / distance } else { face };
            let material = mesh.tree.material(t);
            if let Some((cos, slide)) = ground {
                if cos > -1. && (!is_ground(normal, face, cos) || slide && is_slide(material)) {
                    return;
                }
            }
            best = depth;
            result = Some(Contact { depth, normal, face, point, material });
        });
        result.filter(|hit| hit.normal != Vector3::ZERO)
    }
}

pub fn is_ground(contact: Vector3, face: Vector3, slope_cos: f32) -> bool {
    face.y >= slope_cos && contact.y >= 0.05
}

pub fn closest_point_on_triangle(p: Vector3, [a, b, c]: [Vector3; 3]) -> Vector3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return b + (c - b) * ((d4 - d3) / (d4 - d3 + (d5 - d6)));
    }
    let denominator = 1. / (va + vb + vc);
    a + ab * (vb * denominator) + ac * (vc * denominator)
}

/// Squared distance and the closest point on each segment, including zero-length segments.
pub fn segment_segment(p0: Vector3, p1: Vector3, q0: Vector3, q1: Vector3) -> (f32, Vector3, Vector3) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (mut s, mut t);
    if a <= 1e-12 && e <= 1e-12 {
        return (p0.distance_squared(q0), p0, q0);
    }
    if a <= 1e-12 {
        s = 0.;
        t = (f / e).clamp(0., 1.);
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            t = 0.;
            s = (-c / a).clamp(0., 1.);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            s = if denom > 1e-12 { ((b * f - c * e) / denom).clamp(0., 1.) } else { 0. };
            t = (b * s + f) / e;
            if t < 0. {
                t = 0.;
                s = (-c / a).clamp(0., 1.)
            } else if t > 1. {
                t = 1.;
                s = ((b - c) / a).clamp(0., 1.)
            }
        }
    }
    let (p, q) = (p0 + d1 * s, q0 + d2 * t);
    (p.distance_squared(q), p, q)
}

/// Squared distance followed by the nearest points on the segment and triangle.
pub fn segment_triangle(p0: Vector3, p1: Vector3, triangle: [Vector3; 3]) -> (f32, Vector3, Vector3) {
    let direction = p1 - p0;
    if let Some(t) = ray_triangle(p0, direction, triangle).filter(|&t| t <= 1.) {
        let q = p0 + direction * t;
        return (0., q, q);
    }
    let [a, b, c] = triangle;
    let mut best = (f32::MAX, p0, a);
    for p in [p0, p1] {
        let q = closest_point_on_triangle(p, triangle);
        let d = p.distance_squared(q);
        if d < best.0 {
            best = (d, p, q)
        }
    }
    for (x, y) in [(a, b), (b, c), (c, a)] {
        let pair = segment_segment(p0, p1, x, y);
        if pair.0 < best.0 {
            best = pair
        }
    }
    best
}
