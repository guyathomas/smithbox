use std::sync::Arc;

use sb_contract::DocId;
use sb_io::{Matrix4x4, Vector3};

use super::tree::{boxes_meet, inverse, ray_box, TriangleTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeshKind {
    /// Of a collision part.
    Map,
    /// Of an asset or an object.
    Asset,
}

/// The collision of one part, where it is in the world (`FirstPersonMesh`).
#[derive(Debug)]
pub struct CollisionMesh {
    pub kind: MeshKind,
    pub map: DocId,
    /// The part, by its object.
    pub part: u32,
    pub part_name: String,
    /// The name of the file that it was read from.
    pub source: String,
    pub world: Matrix4x4,
    pub tree: TriangleTree,
}

/// Where a ray meets collision (`FirstPersonHit`).
#[derive(Debug, Clone)]
pub struct Hit {
    pub point: Vector3,
    /// On the side that the ray comes from.
    pub normal: Vector3,
    pub distance: f32,
    pub mesh: Arc<CollisionMesh>,
    pub triangle: usize,
    /// [`NO_MATERIAL`](super::NO_MATERIAL) when it isn't known.
    pub material: u32,
}

/// Collision to walk on and to find what is below something (`FirstPersonCollisionSet`).
#[derive(Debug, Clone, Default)]
pub struct CollisionSet {
    meshes: Vec<Arc<CollisionMesh>>,
}

impl FromIterator<Arc<CollisionMesh>> for CollisionSet {
    fn from_iter<I: IntoIterator<Item = Arc<CollisionMesh>>>(meshes: I) -> Self {
        Self { meshes: meshes.into_iter().filter(|mesh| !mesh.tree.is_empty()).collect() }
    }
}

impl CollisionSet {
    pub fn meshes(&self) -> &[Arc<CollisionMesh>] {
        &self.meshes
    }

    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        self.meshes.iter().map(|mesh| mesh.tree.len()).sum()
    }

    pub fn memory(&self) -> usize {
        self.meshes.iter().map(|mesh| mesh.tree.memory()).sum()
    }

    /// The box around everything.
    pub fn bounds(&self) -> Option<(Vector3, Vector3)> {
        let bounds = self.meshes.iter().map(|mesh| mesh.tree.bounds());
        bounds.reduce(|all, mesh| (all.0.min(mesh.0), all.1.max(mesh.1)))
    }

    /// The nearest collision that a ray meets, from either side. `direction` can have any length but 0.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3, max_distance: f32) -> Option<Hit> {
        let length = direction.length();
        if length < 1e-8 {
            return None;
        }
        let direction = direction / length;
        let inverse = inverse(direction);
        let mut best = max_distance;
        let mut found = None;
        for mesh in &self.meshes {
            if ray_box(origin, inverse, mesh.tree.bounds(), best).is_none() {
                continue;
            }
            if let Some(hit) = mesh.tree.ray_cast(origin, direction, best) {
                best = hit.distance;
                found = Some((mesh, hit));
            }
        }
        let (mesh, hit) = found?;
        let normal = mesh.tree.normal(hit.triangle);
        Some(Hit {
            point: origin + direction * hit.distance,
            normal: if normal.dot(direction) > 0.0 { -normal } else { normal },
            distance: hit.distance,
            mesh: mesh.clone(),
            triangle: hit.triangle,
            material: mesh.tree.material(hit.triangle),
        })
    }

    /// The meshes that a box meets, so that many questions about one place don't each go over the whole map.
    pub fn near(&self, bounds: (Vector3, Vector3)) -> Self {
        let near = self.meshes.iter().filter(|mesh| boxes_meet(bounds, mesh.tree.bounds()));
        Self { meshes: near.cloned().collect() }
    }

    /// Visits the triangles whose boxes meet a box.
    pub fn overlap(&self, bounds: (Vector3, Vector3), mut visit: impl FnMut(&Arc<CollisionMesh>, usize, [Vector3; 3])) {
        for mesh in self.meshes.iter().filter(|mesh| boxes_meet(bounds, mesh.tree.bounds())) {
            mesh.tree.overlap(bounds, |triangle, corners| visit(mesh, triangle, corners));
        }
    }
}
