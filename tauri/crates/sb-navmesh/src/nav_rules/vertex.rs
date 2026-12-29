//! Editing positions without changing topology. The brush and picking code is shared by Havok, NVM and NGP.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use sb_havok::HavokDocument;
use sb_hkgeom::nav::{self, ClearanceCache, DirectedGraph, NavMesh};
use sb_io::{Error, Matrix4x4, Result, Vector3};

use super::clearance::{self, ClearanceResult};
use super::{bounds, corner, cost_graph};
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::overlay::ray_triangle;
use crate::nav_model::{edit, max, min, tree};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub face: usize,
    pub distance: f32,
    pub point: Vector3,
}

/// Vertices in file space. Store one copy per mesh participating in a brush operation.
#[derive(Debug, Clone)]
pub struct VertexEdit {
    original: Vec<Vector3>,
    vertices: Vec<Vector3>,
    faces: Vec<Vec<usize>>,
    touched: HashSet<usize>,
    revision: u64,
    world: Matrix4x4,
    inverse: Matrix4x4,
    bounds: OnceLock<(Vector3, Vector3)>,
    havok: bool,
}

impl VertexEdit {
    pub fn new(mesh: &NavMesh, world: Matrix4x4) -> Result<Self> {
        let mut faces = Vec::with_capacity(mesh.faces.len());
        for face in &mesh.faces {
            let mut corners = Vec::new();
            for k in edges_of(face) {
                let v = edge(mesh, k)?.a as usize;
                if v >= mesh.vertices.len() {
                    return Err(bad_vertex());
                }
                corners.push(v);
            }
            faces.push(corners);
        }
        let mut edit = Self::with_faces(mesh.vertices.iter().map(|v| v.xyz()).collect(), faces, world)?;
        edit.havok = true;
        Ok(edit)
    }

    /// Legacy triangle formats can have malformed triangles. Picking skips them.
    pub fn triangles(
        vertices: &[Vector3],
        triangles: impl IntoIterator<Item = [usize; 3]>,
        world: Matrix4x4,
    ) -> Result<Self> {
        Self::with_faces(vertices.to_vec(), triangles.into_iter().map(Vec::from).collect(), world)
    }

    fn with_faces(vertices: Vec<Vector3>, faces: Vec<Vec<usize>>, world: Matrix4x4) -> Result<Self> {
        let inverse = checked_inverse(world).ok_or_else(|| Error::invalid_data("Invalid navmesh placement"))?;
        Ok(Self {
            original: vertices.clone(),
            vertices,
            faces,
            world,
            inverse,
            revision: 0,
            touched: HashSet::new(),
            bounds: OnceLock::new(),
            havok: false,
        })
    }

    pub fn set_world(&mut self, world: Matrix4x4) -> bool {
        let Some(inverse) = checked_inverse(world) else { return false };
        self.world = world;
        self.inverse = inverse;
        true
    }

    pub fn original(&self) -> &[Vector3] {
        &self.original
    }
    pub fn vertices(&self) -> &[Vector3] {
        &self.vertices
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn moved_count(&self) -> usize {
        self.touched.iter().filter(|&&v| self.original[v] != self.vertices[v]).count()
    }
    pub fn is_edited(&self) -> bool {
        self.touched.iter().any(|&v| self.original[v] != self.vertices[v])
    }
    pub fn world(&self) -> Matrix4x4 {
        self.world
    }
    pub fn world_vertex(&self, index: usize) -> Option<Vector3> {
        self.vertices.get(index).map(|v| v.transform(&self.world))
    }
    pub fn face_corners(&self, index: usize) -> &[usize] {
        self.faces.get(index).map_or(&[], Vec::as_slice)
    }

    fn local_bounds(&self) -> (Vector3, Vector3) {
        *self.bounds.get_or_init(|| bounds(self.vertices.iter().copied()))
    }

    pub fn world_bounds(&self) -> (Vector3, Vector3) {
        let (lo, hi) = self.local_bounds();
        bounds((0..8).map(|i| corner(lo, hi, i).transform(&self.world)))
    }

    pub fn ray_cast(&self, origin: Vector3, direction: Vector3) -> Option<Hit> {
        if self.vertices.is_empty() || self.faces.is_empty() {
            return None;
        }
        let o = origin.transform(&self.inverse);
        let d = direction.transform_normal(&self.inverse);
        if self.havok {
            let (lo, hi) = self.local_bounds();
            let pad = Vector3::splat(0.01);
            if !hits_box(o, d, lo - pad, hi + pad) {
                return None;
            }
        }
        let mut best = f32::MAX;
        let mut result = None;
        for (face, indices) in self.faces.iter().enumerate() {
            let Some(&a) = indices.first().and_then(|&v| self.vertices.get(v)) else { continue };
            for pair in indices[1..].windows(2) {
                let (Some(&b), Some(&c)) = (self.vertices.get(pair[0]), self.vertices.get(pair[1])) else { continue };
                let Some(t) = ray_triangle(o, d, [a, b, c]) else { continue };
                let point = (o + d * t).transform(&self.world);
                let distance = origin.distance(point);
                let metric = if self.havok { t } else { distance };
                if metric < best {
                    best = metric;
                    result = Some(Hit { face, distance, point });
                }
            }
        }
        result
    }

    pub fn nearest_corner(&self, face: usize, point: Vector3) -> Option<usize> {
        let mut best = f32::MAX;
        let mut result = None;
        for &i in self.face_corners(face) {
            let d = self.world_vertex(i)?.distance_squared(point);
            if d < best {
                best = d;
                result = Some(i)
            }
        }
        result
    }

    /// The centre follows fully, and a smoothstep covers the remainder of the brush.
    pub fn falloff(&self, point: Vector3, inner: f32, radius: f32) -> Vec<(usize, f32)> {
        let inner = max(0.0, inner);
        let radius = max(0.0, radius);
        let reach = inner + radius;
        let mut result = Vec::new();
        if self.havok && !self.vertices.is_empty() {
            let (lo, hi) = self.world_bounds();
            if point.clamp(lo, hi).distance_squared(point) > reach * reach {
                return result;
            }
        }
        for (v, p) in self.vertices.iter().enumerate() {
            let d = p.transform(&self.world).distance(point);
            if d <= inner {
                result.push((v, 1.0));
            } else if radius > 0.0 && d < reach {
                let x = 1.0 - (d - inner) / radius;
                result.push((v, x * x * (3.0 - 2.0 * x)));
            }
        }
        result
    }

    pub fn move_world(&mut self, weights: &[(usize, f32)], offset: Vector3) -> Result<()> {
        let local = offset.transform_normal(&self.inverse);
        self.apply(weights, |weight| local * weight)
    }

    pub fn offset_world(&mut self, offsets: &[(usize, Vector3)]) -> Result<()> {
        let inverse = self.inverse;
        self.apply(offsets, |offset| offset.transform_normal(&inverse))
    }

    fn apply<T: Copy>(&mut self, items: &[(usize, T)], local: impl Fn(T) -> Vector3) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        // Stage all moves including repeated indices. A malformed last offset cannot leave the first ones applied.
        let mut changes = HashMap::with_capacity(items.len());
        for &(v, x) in items {
            let position = changes.entry(v).or_insert(*self.vertices.get(v).ok_or_else(bad_vertex)?);
            *position += local(x);
            if !finite(*position) || !finite(position.transform(&self.world)) {
                return Err(Error::invalid_data("Vertex move has a non-finite result"));
            }
        }
        for (v, position) in changes {
            self.vertices[v] = position;
            self.touched.insert(v);
        }
        self.bounds.take();
        self.revision += 1;
        Ok(())
    }

    pub fn reset(&mut self) {
        self.vertices.clone_from(&self.original);
        self.touched.clear();
        self.bounds.take();
        self.revision += 1;
    }

    pub fn preview(&self, mesh: &NavMesh) -> Result<NavMesh> {
        if mesh.vertices.len() != self.vertices.len() {
            return Err(bad_vertex());
        }
        let mut mesh = mesh.clone();
        for (old, new) in mesh.vertices.iter_mut().zip(&self.vertices) {
            *old = new.extend(old.w);
        }
        Ok(mesh)
    }
}

fn finite(p: Vector3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn checked_inverse(world: Matrix4x4) -> Option<Matrix4x4> {
    let valid = |m: &Matrix4x4| m.rows().iter().all(|r| finite(r.xyz()) && r.w.is_finite());
    if !valid(&world) {
        return None;
    }
    world.invert().filter(valid)
}

fn bad_vertex() -> Error {
    Error::invalid_data("Vertex outside the edited mesh")
}

fn hits_box(o: Vector3, d: Vector3, lo: Vector3, hi: Vector3) -> bool {
    let (mut near, mut far) = (0.0, f32::MAX);
    for (o, d, lo, hi) in [(o.x, d.x, lo.x, hi.x), (o.y, d.y, lo.y, hi.y), (o.z, d.z, lo.z, hi.z)] {
        if d.abs() < 1e-12 {
            if o < lo || o > hi {
                return false;
            }
        } else {
            let (a, b) = ((lo - o) / d, (hi - o) / d);
            near = max(near, min(a, b));
            far = min(far, max(a, b));
            if near > far {
                return false;
            }
        }
    }
    true
}

/// Keep the original box padding. Unmoved axes must retain their exact bits.
pub(crate) fn update_bounds(mesh: &mut NavMesh, old: &[Vector3]) {
    if mesh.vertices.is_empty() {
        return;
    }
    let (lo, hi) = bounds(mesh.vertices.iter().map(|v| v.xyz()));
    let (old_lo, old_hi) = bounds(old.iter().copied());
    let (mut a, mut b) = (mesh.aabb.min, mesh.aabb.max);
    let pad_lo = Vector3::ZERO.max(old_lo - a.xyz());
    let pad_hi = Vector3::ZERO.max(b.xyz() - old_hi);
    macro_rules! adjust {
        ($axis:ident) => {
            if lo.$axis != old_lo.$axis {
                a.$axis = lo.$axis - pad_lo.$axis;
            }
            if hi.$axis != old_hi.$axis {
                b.$axis = hi.$axis + pad_hi.$axis;
            }
        };
    }
    adjust!(x);
    adjust!(y);
    adjust!(z);
    mesh.aabb.min = a;
    mesh.aabb.max = b;
}

/// Commit positions in mesh space on a fresh copy. Rebuild spatial indexes, cost graph positions and local clearances.
pub fn build(document: &HavokDocument, vertices: &[Vector3]) -> Result<Option<(HavokDocument, ClearanceResult)>> {
    if vertices.iter().any(|&v| !finite(v)) {
        return Err(Error::invalid_data("Non-finite navigation vertex"));
    }
    let mut copy = edit::reload(document)?;
    let Some(id) = tree::meshes(&copy.objects).next() else { return Ok(None) };
    let mut mesh = NavMesh::read(&copy.objects, id)?;
    if vertices.len() != mesh.vertices.len() {
        return Ok(None);
    }
    let before: Vec<_> = mesh.vertices.iter().map(|v| v.xyz()).collect();
    let mut moved = HashSet::new();
    for (i, (&v, old)) in vertices.iter().zip(&mut mesh.vertices).enumerate() {
        if v != before[i] {
            moved.insert(i as i32);
        }
        *old = v.extend(old.w);
    }
    update_bounds(&mut mesh, &before);
    mesh.write(&mut copy.objects, id)?;
    if !mesh.faces.is_empty() {
        let trees = tree::trees_of(&copy, id)?;
        if !trees.is_empty() {
            let new = tree::build(&mesh)?;
            for tree in trees {
                new.write(&mut copy.objects, tree)?;
            }
        }
    }
    if !moved.is_empty() {
        if let Some(graph) = cost_graph::graph_of(&copy) {
            let mut data = DirectedGraph::read(&copy.objects, graph)?;
            cost_graph::follow_moved_vertices(&mut data, &mesh, &before)?;
            data.write(&mut copy.objects, graph)?;
        }
    }
    let ids = nav::clearance_caches(&copy.objects, id)?;
    let mut caches = ids.iter().map(|&id| ClearanceCache::read(&copy.objects, id)).collect::<Result<Vec<_>>>()?;
    let result = clearance::recalculate(&mesh, &mut caches, &before, &moved)?;
    for (id, cache) in ids.into_iter().zip(caches) {
        cache.write(&mut copy.objects, id)?;
    }
    Ok(Some((copy, result)))
}
