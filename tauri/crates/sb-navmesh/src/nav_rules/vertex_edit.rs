//! Moving the vertices of navmeshes. Faces, edges and every number that something else uses stay as they are.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use sb_havok::HavokDocument;
use sb_hkgeom::nav::{self, ClearanceCache, DirectedGraph, NavMesh};
use sb_io::{Matrix4x4, Result, Vector3};

use super::{clearance, cost_graph};
use crate::nav_model::edit::{cost_graphs, reload};
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::overlay::ray_triangle;
use crate::nav_model::{max, min, tree, NavigationMap, NavmeshFile};

/// A navmesh whose vertices are being moved.
#[derive(Debug, Clone)]
pub struct VertexFile {
    /// The position of its entry in the NVA's list
    pub entry: usize,
    /// The name of its file
    pub name: String,
    document: Arc<HavokDocument>,
    mesh: NavMesh,
    original: Vec<Vector3>,
    vertices: Vec<Vector3>,
    world: Matrix4x4,
    inverse: Matrix4x4,
    touched: BTreeSet<usize>,
    /// The bounds of the vertices, in the mesh's own space
    bounds: (Vector3, Vector3),
    revision: u32,
}

/// Where a ray meets a navmesh, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexHit {
    pub face: usize,
    pub distance: f32,
    pub point: Vector3,
}

fn bounds(points: &[Vector3]) -> (Vector3, Vector3) {
    points.iter().fold((Vector3::splat(f32::MAX), Vector3::splat(f32::MIN)), |(low, high), &point| {
        (low.min(point), high.max(point))
    })
}

impl VertexFile {
    /// `None` for an entry without a mesh.
    pub fn new(map: &NavigationMap, entry: usize, world: &Matrix4x4) -> Option<Self> {
        let NavmeshFile { name, document, mesh, .. } = map.file_of(map.navmeshes().get(entry)?)?;
        let mesh = mesh.clone()?;
        let original: Vec<_> = mesh.vertices.iter().map(|vertex| vertex.xyz()).collect();
        let mut file = Self {
            entry,
            name: name.clone(),
            document: document.clone(),
            mesh,
            vertices: original.clone(),
            bounds: bounds(&original),
            original,
            world: Matrix4x4::IDENTITY,
            inverse: Matrix4x4::IDENTITY,
            touched: BTreeSet::new(),
            revision: 0,
        };
        file.set_world(world);
        Some(file)
    }

    /// Where the navmesh is in the world. One that can't be undone, such as a size of 0, is left out.
    pub fn set_world(&mut self, world: &Matrix4x4) -> bool {
        let Some(inverse) = world.invert() else { return false };
        (self.world, self.inverse) = (*world, inverse);
        true
    }

    pub fn document(&self) -> &Arc<HavokDocument> {
        &self.document
    }

    /// Where the vertices are now, in the mesh's own space.
    pub fn vertices(&self) -> &[Vector3] {
        &self.vertices
    }

    /// Counts the changes.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn moved_count(&self) -> usize {
        self.touched.iter().filter(|&&i| self.vertices[i] != self.original[i]).count()
    }

    pub fn is_edited(&self) -> bool {
        self.moved_count() > 0
    }

    pub fn world_vertex(&self, vertex: usize) -> Vector3 {
        self.vertices[vertex].transform(&self.world)
    }

    /// The vertices of a face. Those that aren't there are left out.
    pub fn face_corners(&self, face: usize) -> Vec<usize> {
        let Some(face) = self.mesh.faces.get(face) else { return Vec::new() };
        let corner = |k| usize::try_from(edge(&self.mesh, k).ok()?.a).ok().filter(|&v| v < self.vertices.len());
        edges_of(face).filter_map(corner).collect()
    }

    /// The bounds of the box around the vertices, in the world.
    pub fn world_bounds(&self) -> (Vector3, Vector3) {
        let (low, high) = self.bounds;
        let corner = |i: usize| {
            let on = |bit: usize, low: f32, high: f32| if i & bit != 0 { high } else { low };
            Vector3::new(on(1, low.x, high.x), on(2, low.y, high.y), on(4, low.z, high.z)).transform(&self.world)
        };
        bounds(&std::array::from_fn::<_, 8, _>(corner))
    }

    /// The first face on a ray in the world.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3) -> Option<VertexHit> {
        if self.vertices.is_empty() || self.mesh.faces.is_empty() {
            return None;
        }
        let local_origin = origin.transform(&self.inverse);
        let local_direction = direction.transform_normal(&self.inverse);
        let margin = Vector3::splat(0.01);
        if !ray_hits_box(local_origin, local_direction, self.bounds.0 - margin, self.bounds.1 + margin) {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for face in 0..self.mesh.faces.len() {
            let corners = self.face_corners(face);
            for i in 1..corners.len().saturating_sub(1) {
                let triangle = [corners[0], corners[i], corners[i + 1]].map(|v| self.vertices[v]);
                if let Some(t) = ray_triangle(local_origin, local_direction, triangle) {
                    if t < best.map_or(f32::MAX, |(_, t)| t) {
                        best = Some((face, t));
                    }
                }
            }
        }
        let (face, t) = best?;
        let point = (local_origin + local_direction * t).transform(&self.world);
        Some(VertexHit { face, distance: origin.distance(point), point })
    }

    /// The corner of a face that is nearest to a point in the world.
    pub fn nearest_corner(&self, face: usize, point: Vector3) -> Option<usize> {
        let mut best = (None, f32::MAX);
        for vertex in self.face_corners(face) {
            let distance = self.world_vertex(vertex).distance_squared(point);
            if distance < best.1 {
                best = (Some(vertex), distance);
            }
        }
        best.0
    }

    /// The vertices around a point in the world, with how much of a movement each takes: all of it within `inner`, and
    /// smoothly less over the radius beyond.
    pub fn falloff(&self, point: Vector3, inner: f32, radius: f32) -> Vec<(usize, f32)> {
        let (inner, radius) = (max(0.0, inner), max(0.0, radius));
        let reach = inner + radius;
        let (low, high) = self.world_bounds();
        if point.clamp(low, high).distance_squared(point) > reach * reach {
            return Vec::new();
        }
        let weight = |vertex: usize| {
            let distance = self.world_vertex(vertex).distance(point);
            if distance <= inner {
                Some(1.0)
            } else if radius > 0.0 && distance < reach {
                let x = 1.0 - (distance - inner) / radius;
                Some(x * x * (3.0 - 2.0 * x))
            } else {
                None
            }
        };
        (0..self.vertices.len()).filter_map(|vertex| Some((vertex, weight(vertex)?))).collect()
    }

    /// Moves vertices by their part of an offset in the world.
    pub fn move_world(&mut self, vertices: &[(usize, f32)], offset: Vector3) {
        let local = offset.transform_normal(&self.inverse);
        self.shift(vertices.iter().map(|&(vertex, weight)| (vertex, local * weight)));
    }

    /// Moves each vertex by an offset of its own in the world.
    pub fn offset_world(&mut self, offsets: &[(usize, Vector3)]) {
        let inverse = self.inverse;
        self.shift(offsets.iter().map(|&(vertex, offset)| (vertex, offset.transform_normal(&inverse))));
    }

    fn shift(&mut self, offsets: impl ExactSizeIterator<Item = (usize, Vector3)>) {
        if offsets.len() == 0 {
            return;
        }
        for (vertex, offset) in offsets {
            self.vertices[vertex] += offset;
            self.touched.insert(vertex);
        }
        self.changed();
    }

    fn changed(&mut self) {
        self.bounds = bounds(&self.vertices);
        self.revision += 1;
    }

    /// Puts all vertices back.
    pub fn reset(&mut self) {
        self.vertices.clone_from(&self.original);
        self.touched.clear();
        self.changed();
    }

    /// The mesh with its vertices where they are now, to be drawn.
    pub fn preview_mesh(&self) -> NavMesh {
        with_vertices(&self.mesh, &self.vertices)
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
    let mut copy = reload(document)?;
    let Some(id) = tree::meshes(&copy.objects).next() else { return Ok(None) };
    let before = NavMesh::read(&copy.objects, id)?;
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

    if !mesh.faces.is_empty() {
        let trees = tree::trees_of(&copy, id)?;
        if !trees.is_empty() {
            let built = tree::build(&mesh)?;
            for tree in trees {
                built.write(&mut copy.objects, tree)?;
            }
        }
    }
    if let Some(graph_id) = cost_graphs(&copy).first().copied().filter(|_| !moved.is_empty()) {
        let mut graph = DirectedGraph::read(&copy.objects, graph_id)?;
        cost_graph::follow_moved_vertices(&mut graph, &mesh, &before)?;
        graph.write(&mut copy.objects, graph_id)?;
    }

    let cache_ids = nav::clearance_caches(&copy.objects, id)?;
    let mut caches =
        cache_ids.iter().map(|&cache| ClearanceCache::read(&copy.objects, cache)).collect::<Result<Vec<_>>>()?;
    let result = clearance::recalculate(&mesh, &mut caches, &before, &moved)?;
    for (cache, id) in caches.iter().zip(cache_ids) {
        cache.write(&mut copy.objects, id)?;
    }
    mesh.write(&mut copy.objects, id)?;
    Ok(Some((copy, result)))
}
