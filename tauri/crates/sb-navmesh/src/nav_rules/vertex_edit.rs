//! Moving the vertices of navmeshes. Faces, edges and every number that something else uses stay as they are.

use std::collections::HashSet;
use std::sync::Arc;

use sb_havok::HavokDocument;
use sb_hkgeom::nav::NavMesh;
use sb_io::{Matrix4x4, Result, Vector3};

use super::document::OpenMesh;
use super::moving::{bounds, MovingVertices, VertexHit};
use super::{clearance, cost_graph};
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::overlay::ray_triangle;
use crate::nav_model::{max, min, NavigationMap, NavmeshFile};

/// A navmesh whose vertices are being moved.
#[derive(Debug, Clone)]
pub struct VertexFile {
    /// The position of its entry in the NVA's list
    pub entry: usize,
    /// The name of its file
    pub name: String,
    document: Arc<HavokDocument>,
    mesh: NavMesh,
    pub vertices: MovingVertices,
}

impl VertexFile {
    /// `None` for an entry without a mesh.
    pub fn new(map: &NavigationMap, entry: usize, world: &Matrix4x4) -> Option<Self> {
        let NavmeshFile { name, document, mesh, .. } = map.file_of(map.navmeshes().get(entry)?)?;
        let mesh = mesh.clone()?;
        let vertices = MovingVertices::new(mesh.vertices.iter().map(|vertex| vertex.xyz()).collect(), world);
        Some(Self { entry, name: name.clone(), document: document.clone(), mesh, vertices })
    }

    pub fn document(&self) -> &Arc<HavokDocument> {
        &self.document
    }

    /// The vertices of a face. Those that aren't there are left out.
    pub fn face_corners(&self, face: usize) -> Vec<usize> {
        let Some(face) = self.mesh.faces.get(face) else { return Vec::new() };
        let count = self.mesh.vertices.len();
        let corner = |k| usize::try_from(edge(&self.mesh, k).ok()?.a).ok().filter(|&vertex| vertex < count);
        edges_of(face).filter_map(corner).collect()
    }

    /// The first face on a ray in the world.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3) -> Option<VertexHit> {
        self.vertices.ray_cast(origin, direction, |origin, direction| {
            let margin = Vector3::splat(0.01);
            let (low, high) = self.vertices.local_bounds();
            if !ray_hits_box(origin, direction, low - margin, high + margin) {
                return None;
            }
            let mut best: Option<(usize, f32)> = None;
            for face in 0..self.mesh.faces.len() {
                let corners = self.face_corners(face);
                for i in 1..corners.len().saturating_sub(1) {
                    let triangle = [corners[0], corners[i], corners[i + 1]].map(|v| self.vertices.now()[v]);
                    if let Some(t) = ray_triangle(origin, direction, triangle) {
                        if t < best.map_or(f32::MAX, |(_, t)| t) {
                            best = Some((face, t));
                        }
                    }
                }
            }
            best
        })
    }

    /// The corner of a face that is nearest to a point in the world.
    pub fn nearest_corner(&self, face: usize, point: Vector3) -> Option<usize> {
        self.vertices.nearest(self.face_corners(face), point)
    }

    /// The mesh with its vertices where they are now, to be drawn.
    pub fn preview_mesh(&self) -> NavMesh {
        with_vertices(&self.mesh, self.vertices.now())
    }
}

fn with_vertices(mesh: &NavMesh, vertices: &[Vector3]) -> NavMesh {
    let vertices = mesh.vertices.iter().zip(vertices).map(|(old, new)| new.extend(old.w)).collect();
    NavMesh { vertices, ..mesh.clone() }
}

fn ray_hits_box(origin: Vector3, direction: Vector3, low: Vector3, high: Vector3) -> bool {
    let (mut near, mut far) = (0.0, f32::MAX);
    let axes = [
        [origin.x, direction.x, low.x, high.x],
        [origin.y, direction.y, low.y, high.y],
        [origin.z, direction.z, low.z, high.z],
    ];
    for [origin, direction, low, high] in axes {
        if direction.abs() < 1e-12 {
            if origin < low || origin > high {
                return false;
            }
            continue;
        }
        let (a, b) = ((low - origin) / direction, (high - origin) / direction);
        let (first, last) = if a > b { (b, a) } else { (a, b) };
        (near, far) = (max(near, first), min(far, last));
        if near > far {
            return false;
        }
    }
    true
}

/// A document of a navmesh with its vertices elsewhere, and what else follows them: the bounds, the face trees, the cost
/// graph and the clearances. `None` if the mesh has another number of vertices.
pub fn build(
    document: &HavokDocument,
    vertices: &[Vector3],
) -> Result<Option<(HavokDocument, clearance::ClearanceResult)>> {
    let Some(mut file) = OpenMesh::new(document)? else { return Ok(None) };
    let before = file.mesh.clone();
    if before.vertices.len() != vertices.len() {
        return Ok(None);
    }
    let mut mesh = with_vertices(&before, vertices);
    let old: Vec<_> = before.vertices.iter().map(|vertex| vertex.xyz()).collect();
    let moved: HashSet<_> = (0..old.len()).filter(|&i| old[i] != vertices[i]).map(|i| i as i32).collect();
    if !vertices.is_empty() {
        let ((old_low, old_high), (low, high)) = (bounds(&old), bounds(vertices));
        // An axis that didn't grow or shrink keeps the game's numbers, without rounding
        let follow = |bound: f32, old: f32, new: f32, padding: f32, sign: f32| {
            if new == old {
                bound
            } else {
                new + sign * max(0.0, padding)
            }
        };
        let (min, max) = (mesh.aabb.min, mesh.aabb.max);
        let min_of = |bound: f32, old: f32, new: f32| follow(bound, old, new, old - bound, -1.0);
        let max_of = |bound: f32, old: f32, new: f32| follow(bound, old, new, bound - old, 1.0);
        mesh.aabb.min = Vector3::new(
            min_of(min.x, old_low.x, low.x),
            min_of(min.y, old_low.y, low.y),
            min_of(min.z, old_low.z, low.z),
        )
        .extend(min.w);
        mesh.aabb.max = Vector3::new(
            max_of(max.x, old_high.x, high.x),
            max_of(max.y, old_high.y, high.y),
            max_of(max.z, old_high.z, high.z),
        )
        .extend(max.w);
    }

    if let Some(graph) = file.graph.as_mut().filter(|_| !moved.is_empty()) {
        cost_graph::follow_moved_vertices(graph, &mesh, &before)?;
    }
    let result = clearance::recalculate(&mesh, &mut file.caches, &before, &moved)?;
    file.mesh = mesh;
    Ok(Some((file.finish()?, result)))
}
