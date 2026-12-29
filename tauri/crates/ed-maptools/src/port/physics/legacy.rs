//! DS1R hkp bodies. Gather all transformed child vertices before hulling a compound.
//! Cylinders and capsules are sampled in rings; a flat hull receives 1 cm thickness.
use sb_contract::{AppError, Result};
use sb_havok::{ObjectGraph, ObjectId};
use sb_hkgeom::{
    collision,
    hull::{spread, Hull},
    shapes::Shape,
};
use sb_io::{Matrix4x4, Vector3};
use std::collections::BTreeSet;

fn direction(v: Vector3) -> Vector3 {
    if v.length_squared() > 1e-12 {
        v.normalize()
    } else {
        Vector3::UNIT_Y
    }
}

fn ring(points: &mut Vec<Vector3>, transform: &Matrix4x4, a: Vector3, b: Vector3, radius: f32) {
    let dir = direction(b - a);
    let u = if dir.x.abs() < 0.9 { Vector3::UNIT_X } else { Vector3::UNIT_Y }.cross(dir).normalize();
    let v = dir.cross(u);
    for i in 0..16 {
        let angle = (i as f32) * std::f32::consts::PI * 2. / 16.;
        let d = (u * angle.cos() + v * angle.sin()) * radius;
        points.push((a + d).transform(transform));
        points.push((b + d).transform(transform));
    }
}

#[derive(Default)]
struct Points {
    points: Vec<Vector3>,
    active: BTreeSet<ObjectId>,
    visits: usize,
}
impl Points {
    fn collect(&mut self, graph: &ObjectGraph, id: ObjectId, transform: &Matrix4x4) -> Result<()> {
        self.visits += 1;
        if self.visits > 100_000 || self.points.len() > 4_000_000 || self.active.len() >= 128 || !self.active.insert(id)
        {
            return Err(AppError::invalid("Cyclic or excessive compound collision."));
        }
        match Shape::read(graph, id)? {
            Some(Shape::Compound(instances)) => {
                for child in instances {
                    self.collect(graph, child.shape, &(child.transform * *transform))?;
                }
            }
            Some(Shape::Box { half_extents: h }) => {
                for c in 0..8 {
                    let q = |n, x: f32| if c & n == 0 { x } else { -x };
                    self.points.push(Vector3::new(q(1, h.x), q(2, h.y), q(4, h.z)).transform(transform));
                }
            }
            Some(Shape::ConvexPoints(points)) => self.points.extend(points.iter().map(|p| p.transform(transform))),
            Some(Shape::Cylinder { a, b, radius }) => ring(&mut self.points, transform, a, b, radius),
            Some(Shape::Capsule { a, b, radius }) => {
                let dir = direction(b - a);
                ring(&mut self.points, transform, a, b, radius);
                for lat in [0.5f32, 0.85] {
                    let r = radius * (1. - lat * lat).sqrt();
                    ring(&mut self.points, transform, a - dir * radius * lat, b + dir * radius * lat, r);
                }
                self.points.push((a - dir * radius).transform(transform));
                self.points.push((b + dir * radius).transform(transform));
            }
            Some(Shape::Sphere { radius }) => {
                for i in (0..27).filter(|&i| i != 13) {
                    let d = Vector3::new((i % 3 - 1) as f32, (i / 3 % 3 - 1) as f32, (i / 9 - 1) as f32);
                    self.points.push((d.normalize() * radius).transform(transform));
                }
            }
            _ => {
                collision::append_triangles(graph, id, transform, &mut self.points)?;
            }
        }
        self.active.remove(&id);
        Ok(())
    }
}

fn thicken(points: &[Vector3]) -> Vec<Vector3> {
    let largest = |old: Vector3, new: Vector3| if new.length_squared() > old.length_squared() { new } else { old };
    let edge = points.iter().map(|p| *p - points[0]).fold(Vector3::ZERO, largest);
    let n = points.iter().map(|p| edge.cross(*p - points[0])).fold(Vector3::ZERO, largest);
    let normal = if n.length_squared() > 1e-12 {
        n.normalize()
    } else {
        (if edge == Vector3::ZERO { Vector3::UNIT_X } else { edge }.cross(Vector3::UNIT_Y) + Vector3::UNIT_Z * 0.001)
            .normalize()
    };
    points.iter().flat_map(|p| [*p + normal * 0.005, *p - normal * 0.005]).collect()
}

pub fn hull(
    graph: &ObjectGraph,
    id: ObjectId,
    simplify: bool,
    notes: &mut Vec<String>,
) -> Result<Option<(Hull, bool)>> {
    let mut sample = Points::default();
    sample.collect(graph, id, &Matrix4x4::IDENTITY)?;
    let points = sample.points;
    let mut hull = Hull::build(&points)?;
    if hull.is_none() && points.len() >= 3 {
        hull = Hull::build(&thicken(&points))?;
        if hull.is_some() {
            notes.push("Gave a flat shape 1 cm thickness.".into());
        }
    }
    let Some(mut hull) = hull else { return Ok(None) };
    let mut simplified = points.len() > 96;
    if simplify && (hull.vertices.len() > 252 || hull.faces.len() > 255) {
        if let Some(smaller) = Hull::build(&spread(&hull.vertices, 48)?)?.filter(|h| h.faces.len() <= 255) {
            hull = smaller;
            simplified = true;
            notes.push("Reduced a hull to 48 corners.".into());
        }
    }
    let reach = hull.vertices.iter().map(|p| p.length()).fold(0., f32::max) + 0.001;
    let outside =
        !simplified && points.iter().any(|p| hull.faces.iter().any(|f| f.normal.dot(*p) + f.d > reach * 0.02));
    if !hull.is_closed() || outside {
        notes.push("Check this body's convex hull for missing faces or outlying vertices.".into());
    }
    Ok(Some((hull, simplified)))
}
