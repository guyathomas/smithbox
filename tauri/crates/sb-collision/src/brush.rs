//! World-space geometry and material brushes shared by the Map and Model editors.
//! Plain and linked layers have separate falloffs. A smooth sample fits one plane
//! to all participating bodies on a layer before moving any of them.
mod palette;
pub use palette::material_color;

use crate::{mesh::CollisionBody, plane::fit_plane};
use sb_hkgeom::collision::BodyRef;
use sb_io::{Error, Matrix4x4, Result, Vector3};

fn finite(p: Vector3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}
fn valid(m: &Matrix4x4) -> bool {
    m.rows().into_iter().all(|v| finite(v.xyz()) && v.w.is_finite())
}
fn invalid() -> Error {
    Error::invalid_data("Invalid collision brush input or changed body")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub triangle: usize,
    pub vertex: usize,
    pub point: Vector3,
    pub normal: Vector3,
    pub distance: f32,
}

/// The body's shape in its placed part. Singular placements cannot be picked or edited.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    body: BodyRef,
    world: Matrix4x4,
    inverse: Matrix4x4,
    scale: f32,
}

impl Placement {
    /// Pass identity for an unplaced file in the Model Editor.
    pub fn new(body: &CollisionBody, entity_world: &Matrix4x4) -> Option<Self> {
        let world = *body.transform() * *entity_world;
        let inverse = world.invert()?;
        if !valid(&world) || !valid(&inverse) {
            return None;
        }
        let scale = Vector3::UNIT_X.transform_normal(&world).length();
        if !scale.is_finite() {
            return None;
        }
        Some(Self { body: body.body(), world, inverse, scale: if scale > 1e-6 { scale } else { 1. } })
    }

    pub fn world(&self) -> &Matrix4x4 {
        &self.world
    }

    pub fn ray_cast(&self, body: &CollisionBody, origin: Vector3, direction: Vector3) -> Option<Hit> {
        if self.body != body.body() {
            return None;
        }
        let local = origin.transform(&self.inverse);
        let direction = direction.transform_normal(&self.inverse);
        let scale = direction.length();
        if scale < 1e-8 || !scale.is_finite() || !finite(local) {
            return None;
        }
        let (triangle, t) = body.ray_cast(local, direction / scale)?;
        let contact = local + direction / scale * t;
        let point = contact.transform(&self.world);
        let distance = t / scale;
        if !finite(point) || !distance.is_finite() {
            return None;
        }
        Some(Hit {
            triangle,
            vertex: body.nearest_corner(triangle, contact)?,
            point,
            normal: self.normal(body, triangle)?,
            distance,
        })
    }

    /// Use the transformed winding so that mirrored and nonuniformly scaled parts
    /// have the same facing in the brush and the viewport.
    pub fn normal(&self, body: &CollisionBody, triangle: usize) -> Option<Vector3> {
        if body.body() != self.body {
            return None;
        }
        let [a, b, c] = body.triangle(triangle)?.map(|p| p.transform(&self.world));
        let normal = (b - a).cross(c - a);
        let length = normal.length_squared();
        if !length.is_finite() {
            return None;
        }
        Some(if length < 1e-12 { Vector3::ZERO } else { normal.normalize() })
    }

    /// Only the directly hit body uses the nearest vertex if the brush reaches no vertices.
    pub fn moves(&self, body: &CollisionBody, point: Vector3, radius: f32, fallback: Option<usize>) -> Option<Moves> {
        let (local, reach) = self.sample(body, point, radius)?;
        let mut falloff = body.brush_falloff(local, reach);
        if falloff.is_empty() {
            let vertex = fallback?;
            body.vertices().get(vertex)?;
            falloff.push((vertex, 1.));
        }
        Moves::new(body, *self, falloff)
    }

    /// The linked layer only moves where it is close enough to the surface being edited.
    pub fn linked(&self, body: &CollisionBody, point: Vector3, radius: f32, link_distance: f32) -> Option<Moves> {
        if !link_distance.is_finite() || link_distance < 0. {
            return None;
        }
        let (local, reach) = self.sample(body, point, radius)?;
        let link = link_distance / self.scale;
        if !(reach + link).is_finite() {
            return None;
        }
        Moves::new(body, *self, body.linked_falloff(local, link, reach))
    }

    fn sample(&self, body: &CollisionBody, point: Vector3, radius: f32) -> Option<(Vector3, f32)> {
        let local = point.transform(&self.inverse);
        let reach = radius / self.scale;
        (self.body == body.body() && finite(local) && reach.is_finite() && reach >= 0.).then_some((local, reach))
    }

    /// Pass the triangle index only on the directly hit body. It is always painted,
    /// even when no other face is close enough or meets the facing limit.
    pub fn paint(&self, body: &mut CollisionBody, paint: Paint, primary: Option<usize>) -> usize {
        let Some((local, radius)) = self.sample(body, paint.point, paint.radius) else { return 0 };
        if primary.is_some_and(|i| i >= body.triangles().len()) {
            return 0;
        }
        let mut changed = usize::from(primary.is_some_and(|i| body.set_material(i, paint.material)));
        if radius > 0. {
            for t in body.triangles_near(local, radius) {
                if let Some(dot) = paint.min_dot {
                    let Some(n) = self.normal(body, t) else { continue };
                    if n == Vector3::ZERO || n.dot(paint.normal) < dot {
                        continue;
                    }
                }
                changed += usize::from(body.set_material(t, paint.material));
            }
        }
        changed
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    point: Vector3,
    normal: Vector3,
    min_dot: Option<f32>,
    material: u32,
    radius: f32,
}
impl Paint {
    pub fn new(hit: Hit, material: u32, radius: f32, limit_degrees: f32) -> Option<Self> {
        if !finite(hit.point) || !finite(hit.normal) || !radius.is_finite() || radius < 0. || !limit_degrees.is_finite()
        {
            return None;
        }
        let limit = limit_degrees.clamp(0., 180.);
        let min_dot = (limit < 180.).then(|| (limit * std::f32::consts::PI / 180.).cos());
        Some(Self { point: hit.point, normal: hit.normal, min_dot, material, radius })
    }
    /// For subsequent samples on the same body and triangle.
    pub fn moved(&self, point: Vector3) -> bool {
        self.radius > 0. && point.distance(self.point) > self.radius * 0.25
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub center: Vector3,
    pub normal: Vector3,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Moves {
    placement: Placement,
    falloff: Vec<(usize, f32)>,
    vertices: usize,
}

impl Moves {
    fn new(body: &CollisionBody, placement: Placement, falloff: Vec<(usize, f32)>) -> Option<Self> {
        if falloff.is_empty() || falloff.iter().any(|(_, w)| !(0.0..=1.).contains(w)) {
            return None;
        }
        Some(Self { placement, falloff, vertices: body.vertices().len() })
    }
    pub fn falloff(&self) -> &[(usize, f32)] {
        &self.falloff
    }
    fn matches(&self, body: &CollisionBody) -> bool {
        self.placement.body == body.body() && self.vertices == body.vertices().len()
    }
    fn apply(&self, body: &mut CollisionBody, offset: impl Fn(Vector3, f32) -> Option<Vector3>) -> Result<()> {
        if !self.matches(body) {
            return Err(invalid());
        }
        let mut changes = Vec::with_capacity(self.falloff.len());
        for &(i, w) in &self.falloff {
            let v = body.vertices()[i];
            let Some(d) = offset(v, w) else { continue };
            if !finite(v + d) || !finite((v + d).transform(&self.placement.world)) {
                return Err(invalid());
            }
            changes.push((i, d));
        }
        body.offset_vertices(&changes);
        Ok(())
    }

    /// Raise, lower or drag in world space. Keep the original falloff for an entire drag.
    pub fn translate(&self, body: &mut CollisionBody, delta: Vector3) -> Result<()> {
        let local = delta.transform_normal(&self.placement.inverse);
        self.apply(body, |_, w| Some(local * w))
    }

    pub fn smooth(&self, body: &mut CollisionBody, plane: Plane, strength: f32) -> Result<()> {
        if !strength.is_finite() || !finite(plane.normal) || !finite(plane.center) {
            return Err(invalid());
        }
        let strength = strength.clamp(0., 1.);
        self.apply(body, |v, w| {
            let distance = (v.transform(&self.placement.world) - plane.center).dot(plane.normal);
            if distance.abs() < 1e-6 {
                return None;
            }
            Some((-plane.normal * (distance * w * strength)).transform_normal(&self.placement.inverse))
        })
    }
}

/// Fit one plane in world space, retaining the ordering of files, bodies and vertices.
pub fn fit<'a>(bodies: impl IntoIterator<Item = (&'a CollisionBody, &'a Moves)>) -> Option<Plane> {
    let mut points = Vec::new();
    for (body, moves) in bodies {
        if !moves.matches(body) {
            return None;
        }
        for &(i, w) in &moves.falloff {
            let p = body.vertices()[i].transform(&moves.placement.world);
            if !finite(p) {
                return None;
            }
            points.push((p, w))
        }
    }
    let (center, normal) = fit_plane(&points)?;
    (finite(center) && finite(normal)).then_some(Plane { center, normal })
}
