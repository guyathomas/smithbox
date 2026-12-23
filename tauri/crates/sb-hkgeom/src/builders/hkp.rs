//! The older games' (hkp: DES, DS1, DS2, DS2S, DS1R) mesh collision: reading its triangles, and making shapes with
//! changed or new ones.
//!
//! Such a shape is an hkpMoppBvTreeShape around FromSoftware's CustomParamStorageExtendedMeshShape, or, for some
//! objects, around a plain hkpStorageExtendedMeshShape. Either keeps one mesh storage per collision material. A
//! triangle's shape key is its storage in the top bits and its index below.
//!
//! [`rebuild`] and [`build_new`] add a new shape to the graph and leave the old one as it was, so that an edit can be
//! undone: put it on a body with [`set_body_shape`]. If they fail, the graph may be left with objects nothing refers
//! to, which aren't written.

use std::collections::{HashMap, HashSet};

use sb_havok::reflection::{Type, TypeRegistry};
use sb_havok::{Element, Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Error, Result, Vector3, Vector4};

use super::mopp::{self, Triangle};
use crate::shapes::{self, TriangleMesh};
use crate::{object, object_mut};

/// The most vertices a storage has, as its indices are 16-bit.
const MAX_STORAGE_VERTICES: usize = 65535;

/// The mesh of a shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub storages: Vec<Storage>,
    /// How many low bits of a shape key are the triangle's index.
    pub key_shift: i32,
}

/// The triangles of one material.
#[derive(Debug, Clone, PartialEq)]
pub struct Storage {
    pub vertices: Vec<Vector3>,
    /// Not checked against the vertices.
    pub triangles: Vec<[i32; 3]>,
    pub material: u32,
}

/// A shape made from new triangles.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltMesh {
    pub shape: ObjectId,
    /// The shape key of each triangle given, or `None` for those left out because they have no area.
    pub keys: Vec<Option<u32>>,
}

impl Mesh {
    /// The shape key of a triangle.
    pub fn key(&self, storage: usize, triangle: usize) -> u32 {
        shape_key(self.key_shift, storage, triangle)
    }

    /// The storage and the triangle in it that a shape key stands for. They may not exist.
    pub fn from_key(&self, key: u32) -> (usize, usize) {
        let shift = self.key_shift as u32;
        (key.wrapping_shr(shift) as usize, (key & 1u32.wrapping_shl(shift).wrapping_sub(1)) as usize)
    }
}

/// Shifts wrap as they do in C#, for files whose number of bits makes no sense.
fn shape_key(key_shift: i32, storage: usize, triangle: usize) -> u32 {
    (storage as u32).wrapping_shl(key_shift as u32) | triangle as u32
}

/// How many bits of a mesh's shape keys are below the storage's.
fn key_shift(mesh: &Record) -> Result<i32> {
    Ok(32i32.wrapping_sub(mesh.int("numBitsForSubpartIndex")?))
}

/// Whether [`read`], [`rebuild`] and [`build_new`] work on a shape: a MOPP tree over a mesh with a storage per material
/// and no other shapes.
pub fn is_supported(graph: &ObjectGraph, shape: ObjectId) -> bool {
    supported(graph, shape).is_some()
}

/// The tree and the mesh of a supported shape.
fn supported(graph: &ObjectGraph, shape: ObjectId) -> Option<(&Record, &Record)> {
    let tree = graph.get(shape).filter(|tree| &*tree.ty().identity == "hkpMoppBvTreeShape")?;
    let mesh = graph.get(tree.record("child").ok()?.pointer("childShape").ok()??)?;
    let count = |field: &str| mesh.items(field).map(Items::len);
    if !matches!((count("shapestorage"), count("meshstorage")), (Ok(0), Ok(1..))) {
        return None;
    }
    let is_supported = match &*mesh.ty().identity {
        "CustomParamStorageExtendedMeshShape" => true,
        // With more than one material in a storage, a triangle's material wouldn't be its storage's
        "hkpStorageExtendedMeshShape" => all_pointers(mesh, "meshstorage").ok()?.into_iter().all(|id| {
            let storage = id.and_then(|id| graph.get(id));
            storage.is_some_and(|storage| storage.items("materials").is_ok_and(|materials| materials.len() <= 1))
        }),
        _ => false,
    };
    is_supported.then_some((tree, mesh))
}

/// Whether a supported mesh is Havok's own, whose materials are in its storages. FromSoftware's has a parameter each.
fn is_plain(mesh: &Record) -> bool {
    &*mesh.ty().identity == "hkpStorageExtendedMeshShape"
}

/// The mesh of a shape, or `None` if it isn't [supported](is_supported).
pub fn read(graph: &ObjectGraph, shape: ObjectId) -> Result<Option<Mesh>> {
    let Some((_, mesh)) = supported(graph, shape) else { return Ok(None) };
    let parameters = if is_plain(mesh) { Vec::new() } else { all_pointers(mesh, "materialArray")? };
    let storages = all_pointers(mesh, "meshstorage")?.into_iter().enumerate().map(|(i, id)| {
        let storage = not_null(graph, id)?;
        let TriangleMesh { vertices, triangles } = shapes::storage_mesh(storage)?;
        let material = if is_plain(mesh) {
            material_of(storage.list::<Record>("materials")?.first())?
        } else {
            match parameters.get(i).copied().flatten() {
                Some(parameter) => parameter_material(object(graph, parameter)?)?,
                None => 0,
            }
        };
        Ok(Storage { vertices: vertices.iter().map(|v| v.xyz()).collect(), triangles, material })
    });
    Ok(Some(Mesh { storages: storages.collect::<Result<_>>()?, key_shift: key_shift(mesh)? }))
}

/// Makes a shape like another one, but with other vertices: as many for each storage as it had. Everything else stays,
/// so the shape keys do too. The triangles whose keys are in `skip` (those with no area left) aren't put in the tree,
/// and neither are those with vertices past the end. `None` if the shape isn't supported or a count differs.
pub fn rebuild(
    graph: &mut ObjectGraph,
    shape: ObjectId,
    vertices: &[Vec<Vector3>],
    skip: &HashSet<u32>,
) -> Result<Option<ObjectId>> {
    let Some(mesh) = read(graph, shape)? else { return Ok(None) };
    if !vertices.iter().map(Vec::len).eq(mesh.storages.iter().map(|storage| storage.vertices.len())) {
        return Ok(None);
    }
    let Some((_, old)) = supported(graph, shape) else { return Ok(None) };

    let mut storages = Vec::with_capacity(vertices.len());
    for (id, vertices) in all_pointers(old, "meshstorage")?.into_iter().zip(vertices) {
        let mut storage = copy(not_null(graph, id)?)?;
        let old = storage.list::<Vector4>("vertices")?;
        let vertices: Vec<Vector4> = vertices.iter().zip(old).map(|(v, old)| v.extend(old.w)).collect();
        storage.set("vertices", vertices)?;
        storages.push(storage);
    }

    let mut triangles = Vec::new();
    for (s, (storage, vertices)) in mesh.storages.iter().zip(vertices).enumerate() {
        for (t, corners) in storage.triangles.iter().enumerate() {
            let key = mesh.key(s, t);
            if skip.contains(&key) || corners.iter().any(|&i| i64::from(i) >= vertices.len() as i64) {
                continue;
            }
            triangles.push(Triangle { vertices: triangle_corners(vertices, corners)?, key });
        }
    }

    let mesh = copy(old)?;
    finish(graph, shape, mesh, storages, &triangles).map(Some)
}

/// Makes a shape from triangles, with a material each (the last one, if there are too few), on the model of another
/// shape of the same file. To use one of another file, [copy](copy_object) it first.
///
/// There is one storage per material, or more if it has over 65535 vertices. Its parameter (or mesh material, in a
/// plain mesh) is the model's of the same material, or else the model's first one with the material changed. `None` if
/// the model isn't supported, no triangle has an area, or there are more storages than shape keys can tell apart.
pub fn build_new(
    graph: &mut ObjectGraph,
    model: ObjectId,
    vertices: &[Vector3],
    triangles: &[[i32; 3]],
    materials: &[u32],
) -> Result<Option<BuiltMesh>> {
    let Some((_, old)) = supported(graph, model) else { return Ok(None) };
    let key_shift = key_shift(old)?;
    let Some(old_subpart) = old.list::<Record>("trianglesSubparts")?.first() else { return Ok(None) };
    let old_storages = all_pointers(old, "meshstorage")?;
    let old_parameters = if is_plain(old) { Vec::new() } else { all_pointers(old, "materialArray")? };
    if !is_plain(old) && old_parameters.is_empty() {
        return Ok(None);
    }

    let mut keys = vec![None; triangles.len()];
    let groups = group_by_material(vertices, triangles, materials, key_shift)?;
    if groups.is_empty() || groups.len() as i64 > i64::from(1i32.wrapping_shl(32i32.wrapping_sub(key_shift) as u32)) {
        return Ok(None);
    }

    // Every field of a storage is a list, which starts empty
    let storage_type = not_null(graph, old_storages.first().copied().flatten())?.ty();
    let mut storages = Vec::with_capacity(groups.len());
    let mut parameters = Vec::new();
    let mut subparts = Vec::with_capacity(groups.len());
    let mut placed = Vec::new();
    for (s, group) in groups.iter().enumerate() {
        for (i, &(t, corners)) in group.triangles.iter().enumerate() {
            let key = shape_key(key_shift, s, i);
            keys[t] = Some(key);
            placed.push(Triangle { vertices: corners, key });
        }

        let mut storage = Record::new(storage_type)?;
        storage.set("vertices", group.vertices.iter().map(|v| v.extend(0.0)).collect::<Vec<_>>())?;
        storage.set("indices16", group.indices.clone())?;
        let mut subpart = copy(old_subpart)?;
        subpart.set("numTriangleShapes", group.triangles.len() as i32)?;
        subpart.set("numVertices", group.vertices.len() as i32)?;

        if is_plain(old) {
            storage.set("materials", vec![mesh_material(graph, &old_storages, storage_type, group.material)?])?;
            storage.set("materialIndices", vec![0u8; group.triangles.len()])?;
            // 2012 and later don't count them
            if subpart.get("numMaterials").is_some() {
                subpart.set("numMaterials", 1)?;
            }
        } else {
            parameters.push(new_parameter(graph, &old_parameters, group)?);
        }
        storages.push(storage);
        subparts.push(subpart);
    }

    let mut mesh = copy(old)?;
    mesh.set("embeddedTrianglesSubpart", copy(&subparts[0])?)?;
    mesh.set("trianglesSubparts", subparts)?;
    mesh.set("weldingInfo", Vec::<u16>::new())?;
    // The markers for "not cached" stay
    if !matches!(mesh.int("cachedNumChildShapes")?, 0 | i32::MIN) {
        mesh.set("cachedNumChildShapes", placed.len() as i32)?;
    }
    if !is_plain(&mesh) {
        let parameters = add_all(graph, parameters);
        mesh.set("materialArray", parameters)?;
    }
    let shape = finish(graph, model, mesh, storages, &placed)?;
    Ok(Some(BuiltMesh { shape, keys }))
}

/// The triangles that go into one storage.
#[derive(Default)]
struct Group {
    material: u32,
    /// The place of each among those given, and its corners.
    triangles: Vec<(usize, [Vector3; 3])>,
    /// Four a triangle, the fourth padding.
    indices: Vec<u16>,
    /// The ones used, in the order of their first use.
    vertices: Vec<Vector3>,
    local: HashMap<i32, u16>,
}

/// The triangles with an area by material, split where a storage would be too large.
fn group_by_material(
    vertices: &[Vector3],
    triangles: &[[i32; 3]],
    materials: &[u32],
    key_shift: i32,
) -> Result<Vec<Group>> {
    let max_triangles = i64::from(1i32.wrapping_shl(key_shift as u32).wrapping_sub(1));
    let mut groups: Vec<Group> = Vec::new();
    // The last group of each material
    let mut open = HashMap::new();
    for (t, triangle) in triangles.iter().enumerate() {
        let corners = triangle_corners(vertices, triangle)?;
        let [a, b, c] = corners;
        if (b - a).cross(c - a).length_squared() < 1e-12 {
            continue;
        }
        let material = materials.get(t).or(materials.last()).copied().unwrap_or(0);
        let fits = |group: &Group| {
            group.vertices.len() + 3 <= MAX_STORAGE_VERTICES && (group.triangles.len() as i64) < max_triangles
        };
        let at = open.get(&material).copied().filter(|&at: &usize| groups.get(at).is_some_and(fits));
        let at = at.unwrap_or_else(|| {
            groups.push(Group { material, ..Group::default() });
            groups.len() - 1
        });
        open.insert(material, at);

        let group = &mut groups[at];
        group.triangles.push((t, corners));
        for (&index, vertex) in triangle.iter().zip(corners) {
            let local = *group.local.entry(index).or_insert_with(|| {
                group.vertices.push(vertex);
                (group.vertices.len() - 1) as u16
            });
            group.indices.push(local);
        }
        group.indices.push(0);
    }
    Ok(groups)
}

/// The mesh material for a plain mesh's new storage: that of the model's storage with the same material if there is
/// one, so that it keeps every field, else of its first.
fn mesh_material(
    graph: &ObjectGraph,
    storages: &[Option<ObjectId>],
    storage_type: Type<'static>,
    material: u32,
) -> Result<Record> {
    let mut model = None;
    for (i, &storage) in storages.iter().enumerate() {
        let own = not_null(graph, storage)?.list::<Record>("materials")?.first();
        let is_same = material_of(own)? == material;
        if i == 0 || is_same {
            model = own;
        }
        if is_same {
            break;
        }
    }
    let mut result = match model {
        Some(model) => copy(model)?,
        None => {
            let field = storage_type.field_index("materials").map(|i| &storage_type.fields()[i]);
            let element = field.and_then(|field| storage_type.field_type(field).inherited_sub_type());
            Record::new(element.ok_or_else(|| Error::invalid_operation("The storages have no materials."))?)?
        }
    };
    result.set("filterInfo", material)?;
    Ok(result)
}

/// The material a plain mesh's storage has, given its mesh material.
fn material_of(mesh_material: Option<&Record>) -> Result<u32> {
    mesh_material.map_or(Ok(0), |material| material.int("filterInfo"))
}

/// The parameter for a new storage: the model's of the same material if it has one, so that it keeps every byte the
/// games put in it, else its first with the material changed.
fn new_parameter(graph: &ObjectGraph, parameters: &[Option<ObjectId>], group: &Group) -> Result<Record> {
    let mut same = None;
    for &parameter in parameters.iter().flatten() {
        let parameter = object(graph, parameter)?;
        if parameter_material(parameter)? == group.material {
            same = Some(parameter);
            break;
        }
    }
    let mut parameter = match same {
        Some(same) => copy(same)?,
        None => copy(not_null(graph, parameters.first().copied().flatten())?)?,
    };
    if parameter_material(&parameter)? != group.material {
        if let Some([_, _, third, fourth]) = primitive_material(&parameter)? {
            let [.., high, low] = group.material.to_be_bytes();
            parameter.set("primitiveDataBuffer", vec![high, low, third, fourth])?;
        } else {
            parameter.set("materialNameData", group.material)?;
        }
    }
    // One byte a vertex where the model has them, 0xFF as most of the games' vertices have
    let bytes = if parameter.int::<i64>("vertexDataStride")? == 1 { group.vertices.len() } else { 0 };
    parameter.set("vertexDataBuffer", vec![0xFFu8; bytes])?;
    Ok(parameter)
}

/// The material of a CustomMeshParameter: in its name data (DES, DS1 and DS1R), or in its primitive data (DS2S).
fn parameter_material(parameter: &Record) -> Result<u32> {
    Ok(match primitive_material(parameter)? {
        Some([high, low, ..]) => u32::from(u16::from_be_bytes([high, low])),
        None => parameter.int("materialNameData")?,
    })
}

/// The primitive data of a parameter that keeps its material there: a big-endian 16-bit value, then 00 0B. Its name
/// data is 0.
fn primitive_material(parameter: &Record) -> Result<Option<[u8; 4]>> {
    let is_unnamed = parameter.int::<u32>("materialNameData")? == 0;
    Ok(parameter.list::<u8>("primitiveDataBuffer")?.try_into().ok().filter(|_| is_unnamed))
}

/// Adds the shape around a new mesh: its bounds, its container and a MOPP tree over the triangles.
fn finish(
    graph: &mut ObjectGraph,
    old: ObjectId,
    mut mesh: Record,
    storages: Vec<Record>,
    triangles: &[Triangle],
) -> Result<ObjectId> {
    let mut min = Vector3::splat(f32::MAX);
    let mut max = Vector3::splat(f32::MIN);
    for storage in &storages {
        for vertex in storage.list::<Vector4>("vertices")? {
            min = min.min(vertex.xyz());
            max = max.max(vertex.xyz());
        }
    }
    if min.x <= max.x {
        // Widened by the triangle radius, which w holds too
        let radius = mesh.f32("triangleRadius")?;
        mesh.set("aabbHalfExtents", ((max - min) / 2.0 + Vector3::splat(radius)).extend(radius))?;
        mesh.set("aabbCenter", ((max + min) / 2.0).extend(0.0))?;
    }

    let mut tree = copy(object(graph, old)?)?;
    let mut code = copy(not_null(graph, tree.pointer("code")?)?)?;
    let compiled = mopp::compile(triangles);
    let mut info = copy(code.record("info")?)?;
    info.set("offset", compiled.offset)?;
    code.set("info", info)?;
    code.set("data", compiled.code)?;
    // Built without chunks. DES and DS1R don't say
    if code.get("buildType").is_some() {
        code.set("buildType", 1)?;
    }

    let storages = add_all(graph, storages);
    mesh.set("meshstorage", storages)?;
    let mut container = copy(tree.record("child")?)?;
    container.set("childShape", graph.add(mesh))?;
    tree.set("child", container)?;
    tree.set("code", graph.add(code))?;
    Ok(graph.add(tree))
}

/// Puts a shape on an hkpRigidBody. False if the body isn't one, or the shape isn't an hkp shape.
pub fn set_body_shape(graph: &mut ObjectGraph, body: ObjectId, shape: ObjectId) -> Result<bool> {
    let is_shape = graph.get(shape).is_some_and(|shape| shape.ty().is_a("hkpShape"));
    if !is_shape || !is_rigid_body(graph, body) {
        return Ok(false);
    }
    object_mut(graph, body)?.record_mut("collidable")?.set("shape", shape)?;
    Ok(true)
}

/// The name of an hkpRigidBody.
pub fn body_name(graph: &ObjectGraph, body: ObjectId) -> Option<&str> {
    graph.get(body).filter(|_| is_rigid_body(graph, body))?.str("name").ok()?
}

/// Names an hkpRigidBody. The games name a file's body after its model, with the file's layer letter: h0029B1,
/// l01_0200. False if the body isn't one.
pub fn set_body_name(graph: &mut ObjectGraph, body: ObjectId, name: &str) -> Result<bool> {
    if !is_rigid_body(graph, body) {
        return Ok(false);
    }
    object_mut(graph, body)?.set("name", name)?;
    Ok(true)
}

fn is_rigid_body(graph: &ObjectGraph, body: ObjectId) -> bool {
    graph.get(body).is_some_and(|body| &*body.ty().identity == "hkpRigidBody")
}

/// Copies an object of another file of the same game, with everything it refers to.
pub fn copy_object(from: &ObjectGraph, id: ObjectId, to: &mut ObjectGraph) -> Result<ObjectId> {
    let registry = to.registry();
    if from.registry().sdk_version() != registry.sdk_version() {
        return Err(Error::invalid_operation("The files are of different games."));
    }
    let new_id = |place: usize| ObjectId((to.len() + place) as u32);
    let mut order = vec![id];
    let mut new_ids = HashMap::from([(id, new_id(0))]);
    let mut copies = Vec::new();
    while let Some(&next) = order.get(copies.len()) {
        let mut copy = with_types_of(registry, object(from, next)?)?;
        copy.visit_pointers_mut(&mut |pointer| {
            if let Some(id) = pointer {
                *id = *new_ids.entry(*id).or_insert_with(|| {
                    order.push(*id);
                    new_id(order.len() - 1)
                });
            }
        });
        copies.push(copy);
    }
    let first = new_id(0);
    for copy in copies {
        to.add(copy);
    }
    Ok(first)
}

/// A copy of a record, with the type of the same name in another registry. DES has two registries, as a few of its files
/// are from Havok 5.1. C# has one class for both.
fn with_types_of(registry: &'static TypeRegistry, record: &Record) -> Result<Record> {
    let old = record.ty();
    let new = registry.get(&old.identity);
    let new = new.ok_or_else(|| Error::invalid_operation(format!("The file can't have a {old}.")))?;
    let mut copy = Record::new(new)?;
    for (field, value) in record.fields() {
        copy.set(field, value.clone())?;
    }
    for member in old.fields().iter().filter(|member| !member.is_serialized()) {
        copy.set_unserialized(&member.name, record.unserialized(&member.name).unwrap_or_default())?;
    }
    Ok(copy)
}

/// A copy of a record that refers to the same objects. Like C#'s, it is without the bytes of members that aren't
/// serialized, while the records in it keep theirs.
fn copy(record: &Record) -> Result<Record> {
    let mut copy = record.clone();
    for member in record.ty().fields().iter().filter(|member| !member.is_serialized()) {
        copy.set_unserialized(&member.name, &[])?;
    }
    Ok(copy)
}

fn add_all(graph: &mut ObjectGraph, records: Vec<Record>) -> Vec<Value> {
    records.into_iter().map(|record| graph.add(record).into()).collect()
}

fn triangle_corners(vertices: &[Vector3], [a, b, c]: &[i32; 3]) -> Result<[Vector3; 3]> {
    let corner = |index: i32| {
        let vertex = usize::try_from(index).ok().and_then(|index| vertices.get(index));
        vertex.copied().ok_or_else(|| Error::invalid_data(format!("A triangle has no vertex {index}.")))
    };
    Ok([corner(*a)?, corner(*b)?, corner(*c)?])
}

fn not_null(graph: &ObjectGraph, id: Option<ObjectId>) -> Result<&Record> {
    object(graph, id.ok_or_else(|| Error::invalid_data("An object the mesh needs is missing."))?)
}

/// A list of pointers, null ones included.
fn all_pointers(record: &Record, field: &str) -> Result<Vec<Option<ObjectId>>> {
    let items = record.items(field)?;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let pointers = Value::slice(items).unwrap_or_default().iter().map(|value| match value {
        Value::Pointer(pointer) => Ok(*pointer),
        _ => Err(Error::invalid_data(format!("{}.{field} isn't a list of pointers.", record.ty()))),
    });
    pointers.collect()
}
