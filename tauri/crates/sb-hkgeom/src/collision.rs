//! Turns collision shapes into world-space triangles, the same way for every SDK (`CollisionGeometry`).
//!
//! Triangle lists have three vertices a triangle, in order. A primitive whose vertex can't be resolved is dropped,
//! and a body without a rotation is placed unrotated.

use std::collections::HashSet;

use sb_havok::{Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Error, Matrix4x4, Quaternion, Result, Vector3};

use crate::hull::convex_hull;
use crate::shapes::{self, CompressedMesh, MeshSection, Shape, TriangleMesh};
use crate::{nav, object, within, POINT_LIMIT};

/// How deep shapes may be placed within each other, and how many bodies and placed shapes a file may have. Files are far
/// below both. C# has no limits: shapes that hold themselves crash it.
const DEPTH_LIMIT: usize = 64;
const SHAPE_LIMIT: usize = 1 << 20;

/// What has been made of a file's shapes.
#[derive(Default)]
struct Made {
    shapes: usize,
    points: usize,
}

impl Made {
    fn add_points(&mut self, count: usize) -> Result<()> {
        self.points += count;
        within(self.points, POINT_LIMIT)
    }
}

/// Where a body is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyRef {
    /// An entry of an hknpPhysicsSystemData's `bodyCinfos`.
    System { system: ObjectId, index: usize },
    /// An hkpRigidBody.
    RigidBody(ObjectId),
}

impl BodyRef {
    /// The body's own record: an hknpBodyCinfo or an hkpRigidBody.
    pub fn record(self, graph: &ObjectGraph) -> Option<&Record> {
        match self {
            Self::System { system, index } => graph.get(system)?.list::<Record>("bodyCinfos").ok()?.get(index),
            Self::RigidBody(id) => graph.get(id),
        }
    }

    pub fn record_mut(self, graph: &mut ObjectGraph) -> Option<&mut Record> {
        match self {
            Self::System { system, index } => {
                graph.get_mut(system)?.list_mut::<Record>("bodyCinfos").ok()?.get_mut(index)
            }
            Self::RigidBody(id) => graph.get_mut(id),
        }
    }
}

/// A shape placed in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub at: BodyRef,
    pub shape: Option<ObjectId>,
    pub position: Vector3,
    pub orientation: Quaternion,
    /// Only the hknp games' bodies give one.
    pub name: Option<String>,
}

impl Body {
    /// The world transform. Bodies without a rotation leave it zeroed.
    pub fn transform(&self) -> Matrix4x4 {
        let unrotated = self.orientation.length_squared() < 1e-6;
        let orientation = if unrotated { Quaternion::IDENTITY } else { self.orientation };
        Matrix4x4::from_quaternion(orientation) * Matrix4x4::from_translation(self.position)
    }

    fn of_system(system: ObjectId, index: usize, body: &Record) -> Result<Self> {
        Ok(Self {
            at: BodyRef::System { system, index },
            shape: body.pointer("shape")?,
            position: shapes::vector3(body, "position")?,
            orientation: body.quaternion("orientation")?,
            name: body.str("name")?.map(Into::into),
        })
    }

    fn of_rigid_body(id: ObjectId, body: &Record) -> Result<Self> {
        let transform = shapes::matrix(body.record("motion")?.record("motionState")?, "transform")?;
        Ok(Self {
            at: BodyRef::RigidBody(id),
            shape: body.record("collidable")?.pointer("shape")?,
            position: transform.translation(),
            orientation: shapes::rotation(transform),
            name: None,
        })
    }
}

/// The bodies of a file: those of its first physics scene, else of its loose physics systems (BB), else its rigid
/// bodies (DeS, DS1, DS1R, DS2S).
pub fn bodies(graph: &ObjectGraph) -> Result<Vec<Body>> {
    let scene = graph.objects_of("hknpPhysicsSceneData").next();
    let systems: Vec<ObjectId> = match scene {
        Some((_, scene)) => shapes::pointers(scene, "systemDatas")?.collect(),
        None => graph.objects_of("hknpPhysicsSystemData").map(|(id, _)| id).collect(),
    };
    if scene.is_none() && systems.is_empty() {
        return rigid_bodies(graph);
    }

    let mut bodies = Vec::new();
    for system in systems {
        let records = object(graph, system)?.list::<Record>("bodyCinfos")?;
        within(bodies.len() + records.len(), SHAPE_LIMIT)?;
        for (index, body) in records.iter().enumerate() {
            bodies.push(Body::of_system(system, index, body)?);
        }
    }
    Ok(bodies)
}

fn rigid_bodies(graph: &ObjectGraph) -> Result<Vec<Body>> {
    graph.objects_of("hkpRigidBody").map(|(id, body)| Body::of_rigid_body(id, body)).collect()
}

/// A file's collision as triangle lists.
#[derive(Debug, Default)]
pub struct Submeshes {
    /// One per submesh that has triangles.
    pub meshes: Vec<Vec<Vector3>>,
    /// The shapes left out because they couldn't be decoded, and why.
    pub errors: Vec<(Option<ObjectId>, Error)>,
}

impl Submeshes {
    fn add(&mut self, shape: Option<ObjectId>, triangles: Result<Vec<Vector3>>) {
        match triangles {
            Ok(triangles) if triangles.is_empty() => {}
            Ok(triangles) => self.meshes.push(triangles),
            Err(error) => self.errors.push((shape, error)),
        }
    }

    fn add_bodies(&mut self, graph: &ObjectGraph, bodies: Result<Vec<Body>>, made: &mut Made) {
        match bodies {
            Ok(bodies) => bodies.iter().for_each(|body| self.add(body.shape, triangles_within(graph, body, made))),
            Err(error) => self.errors.push((None, error)),
        }
    }
}

/// A file's collision in world space, one triangle list per submesh: a body each for the hknp games, a mesh storage
/// each (untransformed) for the hkp games. Files of those without a mesh, which are objects, give a list per rigid
/// body. Meshes that an edit has replaced are left out.
pub fn submeshes(graph: &ObjectGraph) -> Submeshes {
    let mut result = Submeshes::default();
    let mut made = Made::default();
    let is_hknp = |identity| graph.objects_of(identity).next().is_some();
    if is_hknp("hknpPhysicsSceneData") || is_hknp("hknpPhysicsSystemData") {
        result.add_bodies(graph, bodies(graph), &mut made);
        return result;
    }

    let used = used_objects(graph);
    let meshes = graph.objects_of("hkpStorageExtendedMeshShape").map(|(id, _)| id);
    for id in meshes.filter(|id| used.is_empty() || used.contains(id)) {
        match Shape::read(graph, id) {
            Ok(Some(Shape::MeshStorages(storages))) => {
                for storage in storages {
                    let mut triangles = Vec::new();
                    append_mesh(&storage, &Matrix4x4::IDENTITY, &mut triangles);
                    result.add(Some(id), made.add_points(triangles.len()).map(|()| triangles));
                }
            }
            Ok(_) => {}
            Err(error) => result.errors.push((Some(id), error)),
        }
    }
    if result.meshes.is_empty() {
        result.add_bodies(graph, rigid_bodies(graph), &mut made);
    }
    result
}

/// The objects that the root container leads to, or none in a file without one.
fn used_objects(graph: &ObjectGraph) -> HashSet<ObjectId> {
    fn add_pointers(value: &Value, ids: &mut Vec<ObjectId>) {
        match value {
            Value::Pointer(Some(id)) => ids.push(*id),
            Value::Array(array) => {
                if let Items::Values(values) = &array.items {
                    values.iter().for_each(|value| add_pointers(value, ids));
                }
            }
            _ => {}
        }
    }

    let mut left: Vec<_> = graph.objects_of("hkRootLevelContainer").map(|(id, _)| id).collect();
    let mut used = HashSet::new();
    while let Some(id) = left.pop() {
        if let Some(record) = graph.get(id).filter(|_| used.insert(id)) {
            record.visit(&mut |record| record.fields().for_each(|(_, value)| add_pointers(value, &mut left)));
        }
    }
    used
}

/// The triangles of a body in world space.
pub fn body_triangles(graph: &ObjectGraph, body: &Body) -> Result<Vec<Vector3>> {
    triangles_within(graph, body, &mut Made::default())
}

fn triangles_within(graph: &ObjectGraph, body: &Body, made: &mut Made) -> Result<Vec<Vector3>> {
    let mut triangles = Vec::new();
    if let Some(shape) = body.shape {
        Appender { graph, triangles: &mut triangles, made }.append(shape, &body.transform(), DEPTH_LIMIT)?;
    }
    Ok(triangles)
}

/// Appends a shape's triangles, transformed. Gives false if the shape is of a class that has none here.
pub fn append_triangles(
    graph: &ObjectGraph,
    shape: ObjectId,
    transform: &Matrix4x4,
    triangles: &mut Vec<Vector3>,
) -> Result<bool> {
    Appender { graph, triangles, made: &mut Made::default() }.append(shape, transform, DEPTH_LIMIT)
}

struct Appender<'a> {
    graph: &'a ObjectGraph,
    triangles: &'a mut Vec<Vector3>,
    made: &'a mut Made,
}

impl Appender<'_> {
    fn append(&mut self, shape: ObjectId, transform: &Matrix4x4, depth: usize) -> Result<bool> {
        if depth == 0 {
            return Err(Error::invalid_data("The shapes are placed within each other too deeply."));
        }
        self.made.shapes += 1;
        within(self.made.shapes, SHAPE_LIMIT)?;
        let Some(shape) = Shape::read(self.graph, shape)? else { return Ok(false) };
        let start = self.triangles.len();
        match shape {
            Shape::Compound(instances) => return self.append_all(&instances, transform, depth),
            Shape::CompressedMesh(mesh) => {
                for triangle in compressed_triangles(&mesh)? {
                    self.add(triangle.vertices, transform)?;
                }
                return self.append_all(&mesh.extern_shapes, transform, depth);
            }
            Shape::MeshStorages(storages) => {
                storages.iter().for_each(|storage| append_mesh(storage, transform, self.triangles));
            }
            Shape::Box { half_extents } => append_box(half_extents, transform, self.triangles),
            Shape::Cylinder { a, b, radius } => append_cylinder(a, b, radius, transform, self.triangles, false),
            Shape::Capsule { a, b, radius } => append_cylinder(a, b, radius, transform, self.triangles, true),
            Shape::Sphere { radius } => {
                append_cylinder(Vector3::ZERO, Vector3::ZERO, radius, transform, self.triangles, true);
            }
            Shape::ConvexPoints(points) => append_hull(&points, transform, self.triangles),
            Shape::Triangles(mesh) => append_mesh(&mesh, transform, self.triangles),
            Shape::Polygons(hull) => {
                let index = |i: i32| -> Result<usize> {
                    let index = usize::try_from(i).ok().and_then(|i| hull.indices.get(i));
                    let index = index.ok_or_else(|| Error::invalid_data("A hull's face goes past its indices."))?;
                    Ok(usize::from(*index))
                };
                // Each face is a convex polygon: a fan around its first vertex
                for &(first, count) in &hull.faces {
                    for i in 1..count - 1 {
                        let corners = [index(first)?, index(first + i)?, index(first + i + 1)?];
                        let [Some(&a), Some(&b), Some(&c)] = corners.map(|i| hull.vertices.get(i)) else { continue };
                        self.add([a, b, c], transform)?;
                    }
                }
                return Ok(true);
            }
        }
        self.made.add_points(self.triangles.len() - start)?;
        Ok(true)
    }

    fn add(&mut self, corners: [Vector3; 3], transform: &Matrix4x4) -> Result<()> {
        self.made.add_points(3)?;
        self.triangles.extend(corners.map(|v| v.transform(transform)));
        Ok(())
    }

    fn append_all(&mut self, instances: &[shapes::Instance], transform: &Matrix4x4, depth: usize) -> Result<bool> {
        for instance in instances {
            self.append(instance.shape, &(instance.transform * *transform), depth - 1)?;
        }
        Ok(true)
    }
}

/// Triangles with a vertex that isn't there are left out.
pub fn append_mesh(mesh: &TriangleMesh, transform: &Matrix4x4, triangles: &mut Vec<Vector3>) {
    let vertex = |i: i32| usize::try_from(i).ok().and_then(|i| mesh.vertices.get(i));
    for corners in &mesh.triangles {
        if let [Some(a), Some(b), Some(c)] = corners.map(vertex) {
            triangles.extend([a, b, c].map(|v| v.xyz().transform(transform)));
        }
    }
}

/// A box about the origin: 12 triangles, wound outward.
pub fn append_box(half: Vector3, transform: &Matrix4x4, triangles: &mut Vec<Vector3>) {
    const X: Vector3 = Vector3::UNIT_X;
    const Y: Vector3 = Vector3::UNIT_Y;
    const Z: Vector3 = Vector3::UNIT_Z;
    const NEGATIVE_X: Vector3 = Vector3::new(-1.0, 0.0, 0.0);
    const NEGATIVE_Y: Vector3 = Vector3::new(0.0, -1.0, 0.0);
    const NEGATIVE_Z: Vector3 = Vector3::new(0.0, 0.0, -1.0);

    // Each face by its outward axis and two in-plane axes, as a quad of two triangles
    let faces = [(X, Y, Z), (NEGATIVE_X, Z, Y), (Y, Z, X), (NEGATIVE_Y, X, Z), (Z, X, Y), (NEGATIVE_Z, Y, X)];
    for (n, u, v) in faces {
        let p00 = (n - u - v) * half;
        let p10 = (n + u - v) * half;
        let p11 = (n + u + v) * half;
        let p01 = (n - u + v) * half;
        triangles.extend([p00, p10, p11, p00, p11, p01].map(|p| p.transform(transform)));
    }
}

/// A cylinder from a to b (16 sides), or with caps a capsule (half spheres on the ends, 4 rings each); a and b equal
/// with caps is a sphere.
pub fn append_cylinder(
    a: Vector3,
    b: Vector3,
    radius: f32,
    transform: &Matrix4x4,
    triangles: &mut Vec<Vector3>,
    caps: bool,
) {
    use std::f32::consts::{PI, TAU};
    const SIDES: u16 = 16;
    const RINGS: u16 = 4;

    if radius <= 0.0 {
        return;
    }

    let axis = b - a;
    let length = axis.length();
    let has_length = length > 1e-6;
    let direction = if has_length { axis / length } else { Vector3::UNIT_Y };
    let helper = if direction.y.abs() < 0.9 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
    let u = direction.cross(helper).normalize();
    let w = direction.cross(u);

    let ring = |i: u16| {
        let angle = f32::from(i) * TAU / f32::from(SIDES);
        u * angle.cos() + w * angle.sin()
    };
    let mut add = |points: [Vector3; 3]| triangles.extend(points.map(|p| p.transform(transform)));

    if has_length {
        for i in 0..SIDES {
            let (r0, r1) = (ring(i) * radius, ring(i + 1) * radius);
            add([a + r0, b + r1, b + r0]);
            add([a + r0, a + r1, b + r1]);
        }
    }

    if !caps {
        for i in 0..SIDES {
            add([a, a + ring(i + 1) * radius, a + ring(i) * radius]);
            add([b, b + ring(i) * radius, b + ring(i + 1) * radius]);
        }
        return;
    }

    // Half spheres: rings from the equator to the pole, on each end
    for (centre, pole) in [(b, direction), (a, -direction)] {
        for k in 0..RINGS {
            let angle = |k: u16| f32::from(k) * PI / 2.0 / f32::from(RINGS);
            let (t0, t1) = (angle(k), angle(k + 1));
            let point = |t: f32, side: u16| centre + (ring(side) * t.cos() + pole * t.sin()) * radius;
            for i in 0..SIDES {
                add([point(t0, i), point(t0, i + 1), point(t1, i + 1)]);
                add([point(t0, i), point(t1, i + 1), point(t1, i)]);
            }
        }
    }
}

/// The convex hull of a point set.
pub fn append_hull(points: &[Vector3], transform: &Matrix4x4, triangles: &mut Vec<Vector3>) {
    for face in convex_hull(points) {
        triangles.extend(face.map(|i| points[i].transform(transform)));
    }
}

/// A triangle of a compressed mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompressedTriangle {
    /// The shape key: see [`shape_key`].
    pub key: u32,
    pub vertices: [Vector3; 3],
}

/// A compressed mesh's triangles in local space, without those of its extern shapes. A quad gives two triangles: its
/// first, second and third vertices (key half 0), then its first, third and fourth (half 1). Marker primitives (DEAD)
/// and primitives with a vertex that isn't stored are skipped.
pub fn compressed_triangles(mesh: &CompressedMesh) -> Result<Vec<CompressedTriangle>> {
    let mut triangles = Vec::new();
    if mesh.packed_vertices.is_empty() && mesh.shared_vertices.is_empty() {
        return Ok(triangles);
    }

    for (s, section) in mesh.sections.iter().enumerate() {
        within(3 * triangles.len(), POINT_LIMIT)?;
        for p in 0..section.primitive_count {
            let index = section.first_primitive.wrapping_add(p);
            if index >= 0 && index as usize >= mesh.primitives.len() {
                break;
            }
            let index = usize::try_from(index).map_err(|_| out_of_range("primitive"))?;
            let [i0, i1, i2, i3] = mesh.primitives[index];
            if [i0, i1, i2, i3] == [0xDE, 0xAD, 0xDE, 0xAD] {
                continue;
            }
            let key = |half| shape_key(mesh.bits_per_key, s, p, half);

            // A convex piece: its triangles are its hull's, all under the primitive's one key
            if i1 == i2 && i2 == i3 {
                if let Some(points) = convex_vertices(mesh, section, i0) {
                    let faces = convex_hull(&points).into_iter();
                    triangles.extend(
                        faces.map(|face| CompressedTriangle { key: key(0), vertices: face.map(|i| points[i]) }),
                    );
                    continue;
                }
            }

            let mut corners = [Vector3::ZERO; 4];
            let count = if i2 == i3 { 3 } else { 4 };
            let mut complete = true;
            for (corner, i) in corners.iter_mut().zip([i0, i1, i2, i3]).take(count) {
                match vertex(mesh, section, i)? {
                    Some(v) => *corner = v,
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if !complete {
                continue;
            }
            let [a, b, c, d] = corners;
            triangles.push(CompressedTriangle { key: key(0), vertices: [a, b, c] });
            if count == 4 {
                triangles.push(CompressedTriangle { key: key(1), vertices: [a, c, d] });
            }
        }
    }
    Ok(triangles)
}

fn out_of_range(what: &str) -> Error {
    Error::invalid_data(format!("A mesh section's {what} index is out of range."))
}

/// A triangle's shape key: section, primitive within it and quad half, filled from the top bit down, with the unused
/// bits set.
pub fn shape_key(bits_per_key: i32, section: usize, primitive: i32, quad_half: u32) -> u32 {
    let key = (section as u32) << 8 | (primitive as u32) << 1 | quad_half;
    // C#'s shifts take their count modulo the width
    let unused = 32i32.wrapping_sub(bits_per_key) as u32;
    key.wrapping_shl(unused) | 1i64.wrapping_shl(unused).wrapping_sub(1) as u32
}

pub fn decompress_packed_vertex(vertex: u32, scale: Vector3, offset: Vector3) -> Vector3 {
    Vector3 {
        x: (vertex & 0x7FF) as f32 * scale.x + offset.x,
        y: (vertex >> 11 & 0x7FF) as f32 * scale.y + offset.y,
        z: (vertex >> 22) as f32 * scale.z + offset.z,
    }
}

pub fn decompress_shared_vertex(vertex: u64, min: Vector3, max: Vector3) -> Vector3 {
    let step = (max - min) / Vector3::new(((1 << 21) - 1) as f32, ((1 << 21) - 1) as f32, ((1 << 22) - 1) as f32);
    Vector3 {
        x: (vertex & 0x1F_FFFF) as f32 * step.x + min.x,
        y: (vertex >> 21 & 0x1F_FFFF) as f32 * step.y + min.y,
        z: (vertex >> 42) as f32 * step.z + min.z,
    }
}

/// A primitive's vertex, or `None` if it isn't stored.
fn vertex(mesh: &CompressedMesh, section: &MeshSection, index: u8) -> Result<Option<Vector3>> {
    let index = i32::from(index);
    if index < section.packed_vertex_count {
        let packed = section.first_packed_vertex.wrapping_add(index);
        let packed = usize::try_from(packed).map_err(|_| out_of_range("packed vertex"))?;
        let vertex = mesh.packed_vertices.get(packed);
        return Ok(vertex.map(|&v| decompress_packed_vertex(v, section.scale, section.offset)));
    }

    let at = section.first_shared_vertex_index.wrapping_add(index).wrapping_sub(section.packed_vertex_count);
    let shared = usize::try_from(at).ok().and_then(|at| mesh.shared_vertices_index.get(at));
    let vertex = shared.and_then(|&shared| mesh.shared_vertices.get(usize::from(shared)));
    Ok(vertex.map(|&v| decompress_shared_vertex(v, mesh.domain_min, mesh.domain_max)))
}

/// The vertices of a convex primitive (indices a, b, b, b), as DS3's object meshes store them: a indexes a descriptor
/// in the shared vertex index list, from the section's first shared index. Its first ushort is a flags byte (low) and
/// the vertex count (high), its second the first shared vertex entry of the vertices (and flags bit 0x40 adds a third
/// ushort, not needed for the shape). The vertices are 11/11/10-bit uint32s, two to an entry (low half first),
/// relative to the domain. `None` when the descriptor doesn't fit the lists.
fn convex_vertices(mesh: &CompressedMesh, section: &MeshSection, descriptor: u8) -> Option<Vec<Vector3>> {
    let at = usize::try_from(section.first_shared_vertex_index.wrapping_add(descriptor.into())).ok()?;
    let &[header, first] = mesh.shared_vertices_index.get(at..at.checked_add(2)?)? else { return None };
    let (count, first) = (usize::from(header >> 8), usize::from(first));
    if count < 4 {
        return None;
    }
    let pairs = mesh.shared_vertices.get(first..first + count.div_ceil(2))?;

    let (min, size) = (mesh.domain_min, mesh.domain_max - mesh.domain_min);
    let halves = pairs.iter().flat_map(|&pair| [pair as u32, (pair >> 32) as u32]).take(count);
    let points = halves.map(|q| {
        let unit = Vector3 {
            x: (q & 0x7FF) as f32 / 2047.0,
            y: (q >> 11 & 0x7FF) as f32 / 2047.0,
            z: (q >> 22) as f32 / 1023.0,
        };
        min + size * unit
    });
    Some(points.collect())
}

/// A navmesh's faces as a triangle list: each face is a convex polygon, fanned around its first edge's vertex.
pub fn nav_mesh_triangles(mesh: &nav::NavMesh) -> Result<Vec<Vector3>> {
    let start_of = |edge: i32| -> Result<Vector3> {
        let edge = usize::try_from(edge).ok().and_then(|i| mesh.edges.get(i));
        let vertex = edge.and_then(|edge| usize::try_from(edge.a).ok()).and_then(|i| mesh.vertices.get(i));
        Ok(vertex.ok_or_else(|| Error::invalid_data("A navmesh face goes past its edges or vertices."))?.xyz())
    };

    let mut triangles = Vec::new();
    for face in &mesh.faces {
        let (start, count) = (face.start_edge_index, i32::from(face.num_edges));
        within(triangles.len(), POINT_LIMIT)?;
        for t in 0..count - 2 {
            triangles.push(start_of(start)?);
            triangles.push(start_of(start.wrapping_add(t + 1))?);
            triangles.push(start_of(start.wrapping_add(t + 2))?);
        }
    }
    Ok(triangles)
}

/// A cost graph's edges as line segments (pairs of points), from each node to each of its targets.
pub fn graph_segments(graph: &nav::DirectedGraph) -> Result<Vec<Vector3>> {
    let past_end = || Error::invalid_data("A cost graph's node goes past its edges or positions.");
    let mut points = Vec::new();
    for (n, node) in graph.nodes.iter().enumerate() {
        within(points.len(), POINT_LIMIT)?;
        for e in 0..node.num_edges {
            let edge = usize::try_from(node.start_edge_index.wrapping_add(e)).ok().and_then(|e| graph.edges.get(e));
            let target = edge.and_then(|edge| graph.positions.get(edge.target as usize));
            points.push(graph.positions.get(n).ok_or_else(past_end)?.xyz());
            points.push(target.ok_or_else(past_end)?.xyz());
        }
    }
    Ok(points)
}
