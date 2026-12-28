//! First-person collision and shared geometry queries. Trees store world-space coordinates and retain the
//! source part and material of each hit, including those on assets. The editor owns loading and invalidation.

pub mod capsule;
pub mod controller;
pub mod reader;
pub mod tree;
pub use capsule::Capsule;
pub use controller::{Controller, Input, MoveSettings};
pub use tree::TriangleTree;

use sb_io::{Matrix4x4, Vector3};
use std::sync::Arc;

pub const NO_MATERIAL: u32 = u32::MAX;

pub fn is_slide(material: u32) -> bool {
    material != NO_MATERIAL && matches!(material / 100 % 10, 4 | 5)
}

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Triangles {
    pub vertices: Vec<Vector3>,
    /// One per triangle, or empty when the source carries no material data.
    pub materials: Vec<u32>,
}

impl Triangles {
    pub fn add(&mut self, corners: [Vector3; 3], material: u32) {
        self.vertices.extend(corners);
        self.materials.push(material)
    }
    pub fn add_unknown(&mut self, vertices: &[Vector3]) {
        self.vertices.extend_from_slice(vertices);
        self.materials.extend(std::iter::repeat_n(NO_MATERIAL, vertices.len() / 3))
    }
    pub fn place(&self, world: &Matrix4x4) -> Self {
        Self { vertices: self.vertices.iter().map(|v| v.transform(world)).collect(), materials: self.materials.clone() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Map,
    Asset,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub kind: Kind,
    pub map_id: String,
    /// The part that places this mesh. Members of one prefab share its entity id.
    pub entity: u32,
    pub part_name: String,
    pub source: String,
    pub world: Matrix4x4,
    pub tree: Arc<TriangleTree>,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub point: Vector3,
    pub normal: Vector3,
    pub distance: f32,
    pub mesh: Arc<Mesh>,
    pub triangle: usize,
    pub material: u32,
}

#[derive(Debug, Clone, Default)]
pub struct CollisionSet {
    meshes: Vec<Arc<Mesh>>,
    triangle_count: usize,
    memory_bytes: usize,
}

impl CollisionSet {
    pub fn meshes(&self) -> &[Arc<Mesh>] {
        &self.meshes
    }
    pub fn triangle_count(&self) -> usize {
        self.triangle_count
    }
    pub fn memory_bytes(&self) -> usize {
        self.memory_bytes
    }

    pub fn add(&mut self, mesh: impl Into<Arc<Mesh>>) {
        let mesh = mesh.into();
        if mesh.tree.triangle_count() == 0 {
            return;
        }
        self.triangle_count += mesh.tree.triangle_count();
        self.memory_bytes += mesh.tree.memory_bytes();
        self.meshes.push(mesh)
    }

    pub fn clear(&mut self) {
        self.meshes.clear();
        self.triangle_count = 0;
        self.memory_bytes = 0;
    }

    pub fn ray_cast(&self, origin: Vector3, direction: Vector3, max_distance: f32) -> Option<Hit> {
        self.ray_cast_where(origin, direction, max_distance, |_| true)
    }

    pub fn ray_cast_excluding(
        &self,
        origin: Vector3,
        direction: Vector3,
        max_distance: f32,
        excluded: &[u32],
    ) -> Option<Hit> {
        self.ray_cast_where(origin, direction, max_distance, |mesh| !excluded.contains(&mesh.entity))
    }

    /// Downward probe from an arbitrary world point, excluding the parts being moved.
    pub fn project_to_terrain(&self, point: Vector3, max_distance: f32, excluded: &[u32]) -> Option<Hit> {
        self.ray_cast_excluding(point, -Vector3::UNIT_Y, max_distance, excluded)
    }

    /// Normalizes the ray for world distances and turns the hit normal toward the ray's origin.
    pub fn ray_cast_where(
        &self,
        origin: Vector3,
        direction: Vector3,
        max_distance: f32,
        accept: impl Fn(&Mesh) -> bool,
    ) -> Option<Hit> {
        let length = direction.length();
        if length < 1e-8 || !length.is_finite() || !finite(origin) || max_distance.is_nan() {
            return None;
        }
        let direction = direction / length;
        let inverse = Vector3::ONE / direction;
        let mut limit = max_distance;
        let mut closest = None;
        for mesh in &self.meshes {
            let (min, max) = mesh.tree.bounds();
            if tree::ray_box(origin, inverse, min, max, limit).is_none() || !accept(mesh) {
                continue;
            }
            if let Some((d, i)) = mesh.tree.ray_cast(origin, direction, limit) {
                limit = d;
                closest = Some((mesh, i))
            }
        }
        let (mesh, triangle) = closest?;
        let mut normal = mesh.tree.normal(triangle);
        if normal.dot(direction) > 0. {
            normal = -normal
        }
        Some(Hit {
            point: origin + direction * limit,
            normal,
            distance: limit,
            mesh: mesh.clone(),
            triangle,
            material: mesh.tree.material(triangle),
        })
    }

    /// No triangle data is copied. The controller retains just nearby shared trees for its substeps.
    pub fn copy_nearby(&self, min: Vector3, max: Vector3, into: &mut Self) {
        into.clear();
        for mesh in &self.meshes {
            let (a, b) = mesh.tree.bounds();
            if tree::box_box(min, max, a, b) {
                into.add(mesh.clone())
            }
        }
    }

    pub fn overlap(&self, min: Vector3, max: Vector3, mut visit: impl FnMut(&Mesh, usize, [Vector3; 3])) {
        for mesh in &self.meshes {
            let (a, b) = mesh.tree.bounds();
            if tree::box_box(min, max, a, b) {
                mesh.tree.overlap(min, max, |t, points| visit(mesh, t, points))
            }
        }
    }

    pub fn bounds(&self) -> Option<(Vector3, Vector3)> {
        self.meshes.iter().map(|m| m.tree.bounds()).reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)))
    }
}
