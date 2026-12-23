//! A body's collision as welded vertices that can be moved and triangles whose material can be changed.

use std::collections::{BTreeMap, HashMap};

use sb_havok::ObjectGraph;
use sb_hkgeom::builders::hkp;
use sb_hkgeom::collision::{compressed_triangles, Body, BodyRef};
use sb_hkgeom::shapes::CompressedMesh;
use sb_io::{Matrix4x4, Result, Vector3};

use crate::shapes::{self, Mesh};

/// Triangles per chunk. The viewport has a mesh for each, so that moving a vertex only rebuilds those near it.
pub const CHUNK_TRIANGLES: usize = 4096;

/// The mesh of one body of a collision file. Positions are in the space of the body's shape.
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionBody {
    body: BodyRef,
    transform: Matrix4x4,
    vertices: Vec<Vector3>,
    original_vertices: Vec<Vector3>,
    triangles: Vec<[i32; 3]>,
    materials: Vec<u32>,
    original_materials: Vec<u32>,
    keys: Vec<u32>,
    /// The chunks of each vertex's triangles: `vertex_chunks[start[v]..start[v + 1]]`, one entry for each corner.
    vertex_chunk_start: Vec<usize>,
    vertex_chunks: Vec<u32>,
    bounds: (Vector3, Vector3),
    is_geometry_edited: bool,
    repainted: usize,
    material_counts: BTreeMap<u32, usize>,
    geometry_versions: Vec<u32>,
    material_versions: Vec<u32>,
}

/// What a shape is made from again after an edit: see [`CollisionBody::build_input`].
#[derive(Debug, Clone, PartialEq)]
pub struct BuildInput {
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
    pub materials: Vec<u32>,
    pub keys: Vec<u32>,
}

impl BuildInput {
    pub fn mesh(&self) -> Mesh<'_> {
        Mesh { vertices: &self.vertices, triangles: &self.triangles, materials: &self.materials }
    }
}

/// The bits of a position, equal for positions C# takes for the same: zeroes of either sign, and any NaN.
fn weld_key(p: Vector3) -> [u32; 3] {
    [p.x, p.y, p.z].map(|v| {
        if v == 0.0 {
            0
        } else if v.is_nan() {
            u32::MAX
        } else {
            v.to_bits()
        }
    })
}

/// Vertices, with those at the same position made one.
#[derive(Default)]
struct Weld {
    vertices: Vec<Vector3>,
    index_of: HashMap<[u32; 3], i32>,
}

impl Weld {
    fn add(&mut self, p: Vector3) -> i32 {
        *self.index_of.entry(weld_key(p)).or_insert_with(|| {
            self.vertices.push(p);
            self.vertices.len() as i32 - 1
        })
    }
}

impl CollisionBody {
    /// Decodes a body's mesh, with the vertices at the same position welded into one, since those that sections or
    /// materials share are stored once for each. A triangle's material is the one its shape key has in the FromSoftware
    /// parameters, or its storage's in the older games. A plain Havok mesh has material 0 throughout.
    ///
    /// `None` if the body has another kind of shape, or a mesh without triangles.
    pub fn decode(graph: &ObjectGraph, body: &Body) -> Result<Option<Self>> {
        let Some(shape) = body.shape else { return Ok(None) };
        let mut weld = Weld::default();
        let (mut triangles, mut materials, mut keys) = (Vec::new(), Vec::new(), Vec::new());

        if let Some(mesh) = hkp::read(graph, shape)? {
            for (s, storage) in mesh.storages.iter().enumerate() {
                for (t, corners) in storage.triangles.iter().enumerate() {
                    let corners = corners.map(|i| usize::try_from(i).ok().and_then(|i| storage.vertices.get(i)));
                    let [Some(&a), Some(&b), Some(&c)] = corners else { continue };
                    triangles.push([a, b, c].map(|p| weld.add(p)));
                    materials.push(storage.material);
                    keys.push(mesh.key(s, t));
                }
            }
        } else if shapes::is_decodable_mesh(graph, shape) {
            let mesh = CompressedMesh::read(graph, shape)?;
            let material_of_key = shapes::materials_by_key(graph, shape, mesh.bits_per_key)?;
            let unused_bits = 32u32.wrapping_sub(mesh.bits_per_key as u32);
            for triangle in compressed_triangles(&mesh)? {
                triangles.push(triangle.vertices.map(|p| weld.add(p)));
                materials.push(material_of_key.get(&triangle.key.wrapping_shr(unused_bits)).copied().unwrap_or(0));
                keys.push(triangle.key);
            }
        }

        if triangles.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self::new(body.at, body.transform(), weld.vertices, triangles, materials, keys)))
    }

    fn new(
        body: BodyRef,
        transform: Matrix4x4,
        vertices: Vec<Vector3>,
        triangles: Vec<[i32; 3]>,
        materials: Vec<u32>,
        keys: Vec<u32>,
    ) -> Self {
        let mut material_counts = BTreeMap::new();
        for &material in &materials {
            *material_counts.entry(material).or_insert(0) += 1;
        }

        // Count each vertex's corners, then fill in their chunks from the end
        let mut vertex_chunk_start = vec![0; vertices.len() + 1];
        for &vertex in triangles.iter().flatten() {
            vertex_chunk_start[vertex as usize] += 1;
        }
        let mut end = 0;
        for start in &mut vertex_chunk_start {
            end += *start;
            *start = end;
        }
        let mut vertex_chunks = vec![0; end];
        for (t, corners) in triangles.iter().enumerate().rev() {
            for &vertex in corners {
                let start = &mut vertex_chunk_start[vertex as usize];
                *start -= 1;
                vertex_chunks[*start] = (t / CHUNK_TRIANGLES) as u32;
            }
        }

        let chunks = triangles.len().div_ceil(CHUNK_TRIANGLES);
        let mut body = Self {
            body,
            transform,
            original_vertices: vertices.clone(),
            vertices,
            triangles,
            original_materials: materials.clone(),
            materials,
            keys,
            vertex_chunk_start,
            vertex_chunks,
            bounds: Default::default(),
            is_geometry_edited: false,
            repainted: 0,
            material_counts,
            geometry_versions: vec![0; chunks],
            material_versions: vec![0; chunks],
        };
        body.update_bounds();
        body
    }

    /// Where the body is in the file.
    pub fn body(&self) -> BodyRef {
        self.body
    }

    /// Places the shape in the part.
    pub fn transform(&self) -> &Matrix4x4 {
        &self.transform
    }

    pub fn vertices(&self) -> &[Vector3] {
        &self.vertices
    }

    pub fn original_vertices(&self) -> &[Vector3] {
        &self.original_vertices
    }

    /// The vertices of each triangle.
    pub fn triangles(&self) -> &[[i32; 3]] {
        &self.triangles
    }

    /// The material of each triangle.
    pub fn materials(&self) -> &[u32] {
        &self.materials
    }

    /// The material each triangle was decoded with, which [`reset`](Self::reset) puts back.
    pub fn original_materials(&self) -> &[u32] {
        &self.original_materials
    }

    /// Each triangle's shape key as it is stored, which Sekiro's wall files mark triangles by.
    pub fn keys(&self) -> &[u32] {
        &self.keys
    }

    /// The least and greatest corner.
    pub fn bounds(&self) -> (Vector3, Vector3) {
        self.bounds
    }

    /// How many triangles have each material.
    pub fn material_counts(&self) -> &BTreeMap<u32, usize> {
        &self.material_counts
    }

    /// Whether a vertex has been moved since the body was decoded or reset.
    pub fn is_geometry_edited(&self) -> bool {
        self.is_geometry_edited
    }

    /// How many triangles have another material than they were decoded with.
    pub fn repainted_count(&self) -> usize {
        self.repainted
    }

    /// Whether there is anything to save.
    pub fn is_edited(&self) -> bool {
        self.is_geometry_edited || self.repainted > 0
    }

    /// Raised for a [chunk](CHUNK_TRIANGLES) of triangles whenever a vertex of it moves.
    pub fn geometry_versions(&self) -> &[u32] {
        &self.geometry_versions
    }

    /// Raised for a [chunk](CHUNK_TRIANGLES) of triangles whenever a vertex of it moves or a triangle is repainted.
    pub fn material_versions(&self) -> &[u32] {
        &self.material_versions
    }

    /// The corners of a triangle.
    pub fn triangle(&self, triangle: usize) -> Option<[Vector3; 3]> {
        self.triangles.get(triangle).map(|corners| corners.map(|v| self.vertices[v as usize]))
    }

    fn corners(&self) -> impl Iterator<Item = [Vector3; 3]> + '_ {
        self.triangles.iter().map(|corners| corners.map(|v| self.vertices[v as usize]))
    }

    /// The nearest triangle a ray hits, on either side, and how far along the ray.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3) -> Option<(usize, f32)> {
        if !ray_hits_box(origin, direction, self.bounds) {
            return None;
        }
        let mut nearest = None;
        let mut distance = f32::MAX;
        for (t, corners) in self.corners().enumerate() {
            if let Some(hit) = ray_hits_triangle(origin, direction, corners).filter(|&hit| hit < distance) {
                distance = hit;
                nearest = Some((t, hit));
            }
        }
        nearest
    }

    /// The vertex of a triangle nearest a point.
    pub fn nearest_corner(&self, triangle: usize, point: Vector3) -> Option<usize> {
        let corners = self.triangles.get(triangle)?.map(|v| v as usize);
        let distance = |v: usize| self.vertices[v].distance_squared(point);
        let mut best = corners[0];
        for v in [corners[1], corners[2]] {
            if distance(v) < distance(best) {
                best = v;
            }
        }
        Some(best)
    }

    /// The vertices a brush at a point reaches, with their weights: 1 at the point, falling smoothly to 0 at the
    /// radius. A vertex with a NaN is out of reach here and in [`linked_falloff`](Self::linked_falloff), while the C#
    /// takes it along and makes the rest of it NaN.
    pub fn brush_falloff(&self, center: Vector3, radius: f32) -> Vec<(usize, f32)> {
        if radius <= 0.0 || !self.is_near(center, radius) {
            return Vec::new();
        }
        let distances = self.vertices.iter().map(|v| v.distance_squared(center)).enumerate();
        distances.filter(|(_, d)| *d < radius * radius).map(|(v, d)| (v, smoothstep(1.0 - d.sqrt() / radius))).collect()
    }

    /// The vertices of this layer that follow an edit of another one at a point. Those within the link distance follow
    /// fully, as the layers' surfaces only lie that close where they are the same ground. Past it the radius fades them
    /// out as it does on the edited layer. Empty if nothing is that close: the layers don't cover the same ground
    /// everywhere.
    pub fn linked_falloff(&self, point: Vector3, link_distance: f32, radius: f32) -> Vec<(usize, f32)> {
        let reach = link_distance + 0f32.max(radius);
        if reach <= 0.0 {
            return Vec::new();
        }
        let distances = self.vertices.iter().map(|v| v.distance_squared(point)).enumerate();
        distances
            .filter(|(_, d)| *d < reach * reach)
            .map(|(v, d)| {
                let d = d.sqrt();
                (v, if d <= link_distance { 1.0 } else { smoothstep(1.0 - (d - link_distance) / radius) })
            })
            .collect()
    }

    /// The triangles with a corner, or their centre, within a radius of a point.
    pub fn triangles_near(&self, center: Vector3, radius: f32) -> Vec<usize> {
        if !self.is_near(center, radius) {
            return Vec::new();
        }
        let is_near = |p: Vector3| p.distance_squared(center) <= radius * radius;
        let triangles = self.corners().enumerate();
        triangles
            .filter(|(_, [a, b, c])| [*a, *b, *c, (*a + *b + *c) / 3.0].into_iter().any(is_near))
            .map(|t| t.0)
            .collect()
    }

    /// Whether the box around a sphere touches the body's.
    fn is_near(&self, center: Vector3, radius: f32) -> bool {
        let reach = Vector3::splat(radius);
        let ((min, max), (low, high)) = (self.bounds, (center - reach, center + reach));
        !(max.x < low.x || min.x > high.x || max.y < low.y || min.y > high.y || max.z < low.z || min.z > high.z)
    }

    /// Moves vertices by an offset times their weight.
    pub fn move_vertices(&mut self, vertices: &[(usize, f32)], offset: Vector3) {
        for &(v, weight) in vertices {
            self.change_vertex(v, |p| p + offset * weight);
        }
        self.geometry_edited();
    }

    /// Moves each vertex by its own offset.
    pub fn offset_vertices(&mut self, offsets: &[(usize, Vector3)]) {
        if offsets.is_empty() {
            return;
        }
        for &(v, offset) in offsets {
            self.change_vertex(v, |p| p + offset);
        }
        self.geometry_edited();
    }

    /// Puts a vertex at a position.
    pub fn set_vertex(&mut self, vertex: usize, position: Vector3) {
        self.change_vertex(vertex, |_| position);
        self.geometry_edited();
    }

    /// Puts every vertex back where it was decoded, and every triangle back to its decoded material.
    pub fn reset(&mut self) {
        self.vertices.clone_from(&self.original_vertices);
        self.materials.clone_from(&self.original_materials);
        self.repainted = 0;
        self.material_counts.clear();
        for &material in &self.materials {
            *self.material_counts.entry(material).or_insert(0) += 1;
        }
        let versions = self.geometry_versions.iter_mut().chain(&mut self.material_versions);
        versions.for_each(|version| *version = version.wrapping_add(1));
        self.is_geometry_edited = false;
        self.update_bounds();
    }

    /// Gives a triangle a material. Returns whether that changed it.
    pub fn set_material(&mut self, triangle: usize, material: u32) -> bool {
        let Some(current) = self.materials.get_mut(triangle).filter(|current| **current != material) else {
            return false;
        };
        let old = std::mem::replace(current, material);
        let original = self.original_materials[triangle];
        if old == original {
            self.repainted += 1;
        } else if material == original {
            self.repainted -= 1;
        }

        if let Some(count) = self.material_counts.get_mut(&old) {
            *count -= 1;
            if *count == 0 {
                self.material_counts.remove(&old);
            }
        }
        *self.material_counts.entry(material).or_insert(0) += 1;
        let version = &mut self.material_versions[triangle / CHUNK_TRIANGLES];
        *version = version.wrapping_add(1);
        true
    }

    fn change_vertex(&mut self, vertex: usize, change: impl Fn(Vector3) -> Vector3) {
        let Some(position) = self.vertices.get_mut(vertex) else { return };
        *position = change(*position);
        let chunks = self.vertex_chunk_start[vertex]..self.vertex_chunk_start[vertex + 1];
        for &chunk in &self.vertex_chunks[chunks] {
            for versions in [&mut self.geometry_versions, &mut self.material_versions] {
                versions[chunk as usize] = versions[chunk as usize].wrapping_add(1);
            }
        }
    }

    fn geometry_edited(&mut self) {
        self.is_geometry_edited = true;
        self.update_bounds();
    }

    fn update_bounds(&mut self) {
        let Some(&first) = self.vertices.first() else { return };
        // Only a first vertex that is NaN makes the bounds NaN
        let (mut min, mut max) = (first, first);
        for v in &self.vertices {
            for (value, min, max) in
                [(v.x, &mut min.x, &mut max.x), (v.y, &mut min.y, &mut max.y), (v.z, &mut min.z, &mut max.z)]
            {
                if *min > value {
                    *min = value;
                }
                if *max < value {
                    *max = value;
                }
            }
        }
        self.bounds = (min, max);
    }

    /// Every vertex, and the triangles that still have an area to collide with.
    pub fn build_input(&self) -> BuildInput {
        let mut input = BuildInput {
            vertices: self.vertices.clone(),
            triangles: Vec::with_capacity(self.triangles.len()),
            materials: Vec::with_capacity(self.triangles.len()),
            keys: Vec::with_capacity(self.triangles.len()),
        };
        for (t, [a, b, c]) in self.corners().enumerate() {
            if (b - a).cross(c - a).length_squared() < 1e-12 {
                continue;
            }
            input.triangles.push(self.triangles[t]);
            input.materials.push(self.materials[t]);
            input.keys.push(self.keys[t]);
        }
        input
    }
}

fn smoothstep(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

fn ray_hits_box(origin: Vector3, direction: Vector3, (min, max): (Vector3, Vector3)) -> bool {
    let axis = |origin: f32, direction: f32, min: f32, max: f32| {
        let (near, far) = ((min - origin) / direction, (max - origin) / direction);
        if near > far {
            (far, near)
        } else {
            (near, far)
        }
    };
    let (mut near, mut far) = axis(origin.x, direction.x, min.x, max.x);
    for (axis_near, axis_far) in [axis(origin.y, direction.y, min.y, max.y), axis(origin.z, direction.z, min.z, max.z)]
    {
        if near > axis_far || axis_near > far {
            return false;
        }
        if axis_near > near {
            near = axis_near;
        }
        if axis_far < far {
            far = axis_far;
        }
    }
    true
}

/// How far along the ray the triangle is (Möller-Trumbore).
fn ray_hits_triangle(origin: Vector3, direction: Vector3, [a, b, c]: [Vector3; 3]) -> Option<f32> {
    let (edge1, edge2) = (b - a, c - a);
    let p = direction.cross(edge2);
    let determinant = edge1.dot(p);
    if determinant.abs() < 1e-8 {
        return None;
    }
    let inverse = 1.0 / determinant;
    let s = origin - a;
    let u = s.dot(p) * inverse;
    if u < 0.0 || u > 1.0 {
        return None;
    }
    let q = s.cross(edge1);
    let v = direction.dot(q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(edge2.dot(q) * inverse).filter(|&t| t > 0.0)
}
