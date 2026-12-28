use sb_io::Vector3;

use super::reader::{is_slide, NO_MATERIAL};
use super::set::CollisionSet;
use super::tree::ray_triangle;

/// The shape of a player: an upright capsule, placed by the point below its feet (`FirstPersonCapsule`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    radius: f32,
    height: f32,
}

/// Where a capsule is deepest in collision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub depth: f32,
    /// The way out.
    pub normal: Vector3,
    /// The normal of the triangle, on its upper side.
    pub face: Vector3,
    pub point: Vector3,
    pub material: u32,
}

/// Which contacts are looked at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Contacts {
    All,
    /// Those that can be stood on: not steeper than this cosine, and without slides if those can't be.
    Ground {
        slope: f32,
        without_slides: bool,
    },
}

impl Capsule {
    pub fn new(radius: f32, height: f32) -> Self {
        let radius = radius.max(0.01);
        Self { radius, height: height.max(radius * 2.0) }
    }

    pub fn radius(&self) -> f32 {
        self.radius
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// The line in its middle, from the lower to the upper centre.
    fn segment(&self, feet: Vector3) -> [Vector3; 2] {
        [self.radius, self.height - self.radius].map(|y| feet + Vector3::new(0.0, y, 0.0))
    }

    fn bounds(&self, [bottom, top]: [Vector3; 2]) -> (Vector3, Vector3) {
        let reach = Vector3::splat(self.radius);
        (bottom.min(top) - reach, bottom.max(top) + reach)
    }

    /// Whether it is deeper in collision than `allowance`.
    pub fn overlaps(&self, set: &CollisionSet, feet: Vector3, allowance: f32) -> bool {
        let segment = self.segment(feet);
        let mut depth = 0.0_f32;
        set.overlap(self.bounds(segment), |_, _, triangle| {
            depth = depth.max(self.radius - segment_triangle(segment, triangle).distance);
        });
        depth > allowance
    }

    /// Pushes it out of what it is in, the deepest first. Gives where it got to, and whether that is free.
    pub fn depenetrate(&self, set: &CollisionSet, mut feet: Vector3, allowance: f32, rounds: usize) -> (Vector3, bool) {
        for _ in 0..rounds {
            let segment = self.segment(feet);
            let mut depth = allowance;
            let mut push = Vector3::ZERO;
            set.overlap(self.bounds(segment), |_, _, triangle| {
                let nearest = segment_triangle(segment, triangle);
                let deep = self.radius - nearest.distance;
                if deep > depth {
                    depth = deep;
                    push = nearest.away(|| upwards(normal_of(triangle).normalize())) * (deep - allowance * 0.5);
                }
            });
            if push == Vector3::ZERO {
                return (feet, true);
            }
            feet += push;
        }
        (feet, !self.overlaps(set, feet, allowance))
    }

    /// The contact that is deepest, of those deeper than `allowance`.
    pub fn deepest(&self, set: &CollisionSet, feet: Vector3, allowance: f32, contacts: Contacts) -> Option<Contact> {
        let segment = self.segment(feet);
        let mut best = Contact {
            depth: allowance,
            normal: Vector3::ZERO,
            face: Vector3::UNIT_Y,
            point: feet,
            material: NO_MATERIAL,
        };
        set.overlap(self.bounds(segment), |mesh, index, triangle| {
            let nearest = segment_triangle(segment, triangle);
            let depth = self.radius - nearest.distance;
            if depth <= best.depth {
                return;
            }
            let face = normal_of(triangle);
            let length = face.length();
            if length < 1e-12 {
                return;
            }
            let face = upwards(face / length);
            let contact = Contact {
                depth,
                normal: nearest.away(|| face),
                face,
                point: nearest.on_triangle,
                material: mesh.tree.material(index),
            };
            let is_wanted = match contacts {
                Contacts::All => true,
                Contacts::Ground { slope, without_slides } => {
                    contact.is_ground(slope) && !(without_slides && is_slide(contact.material))
                }
            };
            if is_wanted {
                best = contact;
            }
        });
        (best.normal != Vector3::ZERO).then_some(best)
    }
}

impl Contact {
    /// The face says how steep it is. The way out has to point up as well, or the side of a floor would hold.
    pub fn is_ground(&self, slope: f32) -> bool {
        self.face.y >= slope && self.normal.y >= 0.05
    }
}

fn normal_of([a, b, c]: [Vector3; 3]) -> Vector3 {
    (b - a).cross(c - a)
}

fn upwards(normal: Vector3) -> Vector3 {
    if normal.y < 0.0 {
        -normal
    } else {
        normal
    }
}

/// Where a line and something else are nearest to each other.
#[derive(Debug, Clone, Copy)]
pub(super) struct Nearest {
    pub distance: f32,
    pub on_segment: Vector3,
    pub on_triangle: Vector3,
}

impl Nearest {
    /// From the triangle to the line. `through` says where to go when they cross.
    fn away(&self, through: impl FnOnce() -> Vector3) -> Vector3 {
        if self.distance > 1e-5 {
            (self.on_segment - self.on_triangle) / self.distance
        } else {
            through()
        }
    }
}

pub(super) fn segment_triangle([start, end]: [Vector3; 2], triangle @ [a, b, c]: [Vector3; 3]) -> Nearest {
    let direction = end - start;
    if let Some(t) = ray_triangle(start, direction, triangle).filter(|t| *t <= 1.0) {
        let point = start + direction * t;
        return Nearest { distance: 0.0, on_segment: point, on_triangle: point };
    }
    let ends = [start, end].map(|point| (point, closest_point(point, triangle)));
    let sides = [(a, b), (b, c), (c, a)].map(|(a, b)| segment_segment([start, end], [a, b]));
    let mut best = (f32::MAX, (start, a));
    for (on_segment, on_triangle) in ends.into_iter().chain(sides) {
        let distance = on_segment.distance_squared(on_triangle);
        if distance < best.0 {
            best = (distance, (on_segment, on_triangle));
        }
    }
    let (distance, (on_segment, on_triangle)) = best;
    Nearest { distance: distance.sqrt(), on_segment, on_triangle }
}

/// The point of a triangle that is nearest to a point.
pub(super) fn closest_point(point: Vector3, [a, b, c]: [Vector3; 3]) -> Vector3 {
    let (ab, ac) = (b - a, c - a);
    let to_a = point - a;
    let (d1, d2) = (ab.dot(to_a), ac.dot(to_a));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let to_b = point - b;
    let (d3, d4) = (ab.dot(to_b), ac.dot(to_b));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let to_c = point - c;
    let (d5, d6) = (ab.dot(to_c), ac.dot(to_c));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / (d4 - d3 + (d5 - d6)));
    }
    let scale = 1.0 / (va + vb + vc);
    a + ab * (vb * scale) + ac * (vc * scale)
}

/// The points of two lines that are nearest to each other.
pub(super) fn segment_segment([p0, p1]: [Vector3; 2], [q0, q1]: [Vector3; 2]) -> (Vector3, Vector3) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    if a <= 1e-12 && e <= 1e-12 {
        return (p0, q0);
    }
    let (s, t) = if a <= 1e-12 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denominator = a * e - b * b;
            let s = if denominator > 1e-12 { ((b * f - c * e) / denominator).clamp(0.0, 1.0) } else { 0.0 };
            let t = (b * s + f) / e;
            if t < 0.0 {
                ((-c / a).clamp(0.0, 1.0), 0.0)
            } else if t > 1.0 {
                (((b - c) / a).clamp(0.0, 1.0), 1.0)
            } else {
                (s, t)
            }
        }
    };
    (p0 + d1 * s, q0 + d2 * t)
}
