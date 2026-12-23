//! The shape of a collision file's body: what kind it is, how it moves, and putting a new one of the same game in its
//! place. The hknp games (BB, DS3, SDT, ER, NR, DB_NT and AC6) have FromSoftware compressed meshes and convex shapes,
//! the hkp ones (DES, DS1, DS1R, DS2 and DS2S) a MOPP tree over a mesh with a storage for each material.

use std::collections::{HashMap, HashSet};

use sb_havok::{HavokSdk, ObjectGraph, ObjectId, Record};
use sb_hkgeom::builders::compressed_mesh::{self, DEFAULT_CONVEX_RADIUS};
use sb_hkgeom::builders::mesh_shape::{add_compressed_mesh, Variant2014, NO_GET_SHAPE_KEYS_ON_SPU};
use sb_hkgeom::builders::{convex, hkp};
use sb_hkgeom::collision::{bodies, Body, BodyRef};
use sb_hkgeom::hull::Hull;
use sb_io::{Error, Quaternion, Result, Vector3, Vector4};

use crate::corners;

/// hknpShape::FlagsEnum::USE_NORMAL_TO_FIND_SUPPORT_PLANE, which the boxes of 2014 have.
const USE_NORMAL_TO_FIND_SUPPORT_PLANE: u16 = 1 << 7;

/// The motion type of a dynamic body from 2016 on. Static ones have 0, keyframed ones 1.
const DYNAMIC: u32 = 2;

/// A new shape, not yet on a body.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltShape {
    pub shape: ObjectId,
    /// The shape key each triangle got, as it is stored, or `None` for one that was left out as it has no area. Convex
    /// shapes have no triangles, so this is empty for them.
    pub keys: Vec<Option<u32>>,
}

/// The kinds of shape that can take the place of a body's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// A FromSoftware compressed mesh, or a MOPP mesh in the hkp games.
    CompressedMesh,
    /// One box around the triangles.
    Box,
    /// The convex hull of the triangles.
    ConvexHull,
}

/// How a body's shape can be replaced by a mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replaceable {
    /// With [`build_mesh`].
    FromItsOwn,
    /// It is an hkp body whose shape is no mesh, which leaves nothing to model one on: another file of the game has to
    /// give one, with [`build_shape_from_template`].
    FromTemplate,
}

fn is_a(graph: &ObjectGraph, shape: ObjectId, class: &str) -> bool {
    graph.get(shape).is_some_and(|shape| shape.ty().is_a(class))
}

fn is_exactly(graph: &ObjectGraph, shape: ObjectId, class: &str) -> bool {
    graph.get(shape).is_some_and(|shape| &*shape.ty().identity == class)
}

fn object(graph: &ObjectGraph, id: ObjectId) -> Result<&Record> {
    graph.get(id).ok_or_else(|| Error::invalid_operation("The shape isn't in the file."))
}

fn sdk(graph: &ObjectGraph) -> HavokSdk {
    HavokSdk::from_version_string(graph.registry().sdk_version())
}

fn is_hknp(graph: &ObjectGraph, shape: ObjectId) -> bool {
    is_a(graph, shape, "hknpShape")
}

/// Whether the vertices of a shape can be moved and its triangles repainted: a FromSoftware compressed mesh, or a MOPP
/// tree over a mesh.
pub fn is_supported(graph: &ObjectGraph, shape: ObjectId) -> bool {
    is_compressed_mesh(graph, shape) || hkp::is_supported(graph, shape)
}

/// Whether a shape is a FromSoftware compressed mesh.
pub fn is_compressed_mesh(graph: &ObjectGraph, shape: ObjectId) -> bool {
    is_a(graph, shape, "fsnpCustomParamCompressedMeshShape")
}

/// Whether a shape is a compressed mesh: FromSoftware's, or Havok's own as some DS3 objects have, which has no materials
/// and is rebuilt as a FromSoftware one with material 0.
pub fn is_decodable_mesh(graph: &ObjectGraph, shape: ObjectId) -> bool {
    is_compressed_mesh(graph, shape) || is_a(graph, shape, "hknpCompressedMeshShape")
}

/// Whether [`build_mesh`] can make a mesh in a shape's place: of any hknp shape, and of an hkp mesh, whose storages the
/// new one's are modelled on.
pub fn can_replace_shape(graph: &ObjectGraph, shape: ObjectId) -> bool {
    hkp::is_supported(graph, shape) || is_hknp(graph, shape)
}

/// Whether and how a body's shape can be replaced by a mesh.
pub fn can_replace_body(graph: &ObjectGraph, body: &Body) -> Option<Replaceable> {
    if can_replace_shape(graph, body.shape?) {
        return Some(Replaceable::FromItsOwn);
    }
    rigid_body_name(graph, body.at).map(|_| Replaceable::FromTemplate)
}

fn single_body(graph: &ObjectGraph) -> Result<Option<Body>> {
    let mut bodies = bodies(graph)?;
    Ok(if bodies.len() == 1 { bodies.pop() } else { None })
}

/// The body of a file with only one, if its shape can only be replaced by a mesh on the model of another file's: see
/// [`Replaceable::FromTemplate`]. Most objects of the hkp games have such a box, hull or list of them.
pub fn body_needing_template(graph: &ObjectGraph) -> Result<Option<Body>> {
    let needs_template = |body: &Body| {
        rigid_body_name(graph, body.at).is_some() && !body.shape.is_some_and(|shape| can_replace_shape(graph, shape))
    };
    Ok(single_body(graph)?.filter(needs_template))
}

/// The body of a file with only one, if a mesh can take the place of its shape: see [`can_replace_shape`].
pub fn replaceable_body(graph: &ObjectGraph) -> Result<Option<Body>> {
    Ok(single_body(graph)?.filter(|body| body.shape.is_some_and(|shape| can_replace_shape(graph, shape))))
}

/// The body of a file that can be made into a [new collision](make_new_collision): its only one, with a
/// [supported](is_supported) mesh.
pub fn template_body(graph: &ObjectGraph) -> Result<Option<Body>> {
    Ok(single_body(graph)?.filter(|body| body.shape.is_some_and(|shape| is_supported(graph, shape))))
}

fn rigid_body_name(graph: &ObjectGraph, body: BodyRef) -> Option<&str> {
    if let BodyRef::RigidBody(id) = body {
        hkp::body_name(graph, id)
    } else {
        None
    }
}

/// A body's name in the file.
pub fn body_name(graph: &ObjectGraph, body: BodyRef) -> Option<&str> {
    match body {
        BodyRef::RigidBody(id) => hkp::body_name(graph, id),
        BodyRef::System { .. } => body.record(graph)?.str("name").ok()?,
    }
}

/// The motion types of an hkp SDK by number. 2015's have none in C#, which shows their numbers.
fn motion_names(sdk: HavokSdk) -> &'static [&'static str] {
    match sdk {
        HavokSdk::Hk5x => &[
            "MOTION_INVALID",
            "MOTION_DYNAMIC",
            "MOTION_SPHERE_INERTIA",
            "MOTION_STABILIZED_SPHERE_INERTIA",
            "MOTION_BOX_INERTIA",
            "MOTION_STABILIZED_BOX_INERTIA",
            "MOTION_KEYFRAMED",
            "MOTION_FIXED",
            "MOTION_THIN_BOX_INERTIA",
            "MOTION_CHARACTER",
            "MOTION_MAX_ID",
        ],
        HavokSdk::Hk2010 | HavokSdk::Hk2012 | HavokSdk::Hk2014 => &[
            "MOTION_INVALID",
            "MOTION_DYNAMIC",
            "MOTION_SPHERE_INERTIA",
            "MOTION_BOX_INERTIA",
            "MOTION_KEYFRAMED",
            "MOTION_FIXED",
            "MOTION_THIN_BOX_INERTIA",
            "MOTION_CHARACTER",
            "MOTION_MAX_ID",
        ],
        _ => &[],
    }
}

/// How a body moves, to tell bodies apart by: a motion type such as MOTION_FIXED for an hkp body, and the number of its
/// motion for an hknp one.
pub fn body_motion(graph: &ObjectGraph, body: BodyRef) -> Option<String> {
    let record = body.record(graph)?;
    let BodyRef::RigidBody(_) = body else {
        return record.int::<u32>("motionId").ok().map(|motion| motion.to_string());
    };
    let motion = record.record("motion").ok()?.int::<u8>("type").ok()?;
    let name = motion_names(sdk(graph)).get(usize::from(motion));
    Some(name.map_or_else(|| motion.to_string(), |name| (*name).into()))
}

/// Whether physics moves a body, and not only scripts or animations.
pub fn is_dynamic(graph: &ObjectGraph, body: BodyRef) -> bool {
    dynamic_inverse_mass(graph, body).is_some()
}

/// The mass that a new convex shape of a body gets. That is a dynamic body's own, from its shape's mass properties or
/// else its motion, and 1 for others, as in the games.
pub fn body_mass(graph: &ObjectGraph, body: &Body) -> f32 {
    let Some(inverse_mass) = dynamic_inverse_mass(graph, body.at) else { return 1.0 };
    match body.shape.and_then(|shape| shape_mass(graph, shape)) {
        Some(mass) if mass > 0.0 => mass,
        _ if inverse_mass > 0.0 => 1.0 / inverse_mass,
        _ => 1.0,
    }
}

/// The mass in a shape's mass properties.
fn shape_mass(graph: &ObjectGraph, shape: ObjectId) -> Option<f32> {
    let properties = graph.get(graph.get(shape)?.pointer("properties").ok()??)?;
    let mass = |entry: &Record| {
        let value = graph.get(entry.pointer("object").ok()??)?;
        value.record("compressedMassProperties").ok()?.f32("mass").ok()
    };
    properties.list::<Record>("entries").ok()?.iter().filter_map(mass).find(|mass| mass.is_finite())
}

/// The inverse mass of a dynamic body's motion, or 0 if the file doesn't tell. `None` for other bodies.
fn dynamic_inverse_mass(graph: &ObjectGraph, body: BodyRef) -> Option<f32> {
    let record = body.record(graph)?;
    let BodyRef::System { system, .. } = body else {
        // 2015 has the numbers of 2010 to 2014
        let sdk = if sdk(graph) == HavokSdk::Hk2015 { HavokSdk::Hk2014 } else { sdk(graph) };
        let motion = record.record("motion").ok()?.int::<u8>("type").ok()?;
        let name = motion_names(sdk).get(usize::from(motion)).copied().unwrap_or_default();
        return (!matches!(name, "MOTION_FIXED" | "MOTION_KEYFRAMED")).then_some(0.0);
    };

    // Only 2014 keeps motions beside the bodies, and has a body without one be static
    if let Ok(motion_type) = record.int::<u32>("motionType") {
        return (motion_type == DYNAMIC).then_some(0.0);
    }
    let motion = record.int::<usize>("motionId").ok()?;
    let motions = graph.get(system)?.list::<Record>("motionCinfos").ok()?;
    motions.get(motion)?.f32("inverseMass").ok().filter(|&inverse| inverse > 0.0)
}

/// The collision material of each triangle of a FromSoftware compressed mesh, by the [used bits] of its shape key. Other
/// shapes have none.
///
/// [used bits]: sb_hkgeom::shapes::CompressedMesh::bits_per_key
pub fn materials_by_key(graph: &ObjectGraph, shape: ObjectId, bits_per_key: i32) -> Result<HashMap<u32, u32>> {
    let mut materials = HashMap::new();
    if !is_compressed_mesh(graph, shape) {
        return Ok(materials);
    }
    let shape = object(graph, shape)?;
    let Some(param) = shape.pointer("pParam")?.and_then(|param| graph.get(param)) else { return Ok(materials) };
    let groups = param.list::<Record>("primitiveDataArray")?;
    let triangles = param.list::<Record>("triangleDataArray")?;
    for (&key, triangle) in shape.list::<u32>("triangleIndexToShapeKey")?.iter().zip(triangles) {
        if let Some(group) = groups.get(triangle.int::<u32>("primitiveDataIndex")? as usize) {
            materials.insert(key.wrapping_shr(32u32.wrapping_sub(bits_per_key as u32)), group.int("materialNameData")?);
        }
    }
    Ok(materials)
}

/// Triangles as the shape builders take them: the indices of their vertices, and a collision material for each.
#[derive(Debug, Clone, Copy)]
pub struct Mesh<'a> {
    pub vertices: &'a [Vector3],
    pub triangles: &'a [[i32; 3]],
    pub materials: &'a [u32],
}

/// Makes a mesh on the model of another file's, for a body whose [own shape](Replaceable::FromTemplate) is none. `None`
/// if the other shape isn't an hkp mesh, or no triangle has an area.
pub fn build_shape_from_template(
    graph: &mut ObjectGraph,
    template_graph: &ObjectGraph,
    template_shape: ObjectId,
    mesh: Mesh,
) -> Result<Option<BuiltShape>> {
    if !hkp::is_supported(template_graph, template_shape) {
        return Ok(None);
    }
    let model = hkp::copy_object(template_graph, template_shape, graph)?;
    build_hkp_mesh(graph, model, mesh)
}

fn build_hkp_mesh(graph: &mut ObjectGraph, model: ObjectId, mesh: Mesh) -> Result<Option<BuiltShape>> {
    let built = hkp::build_new(graph, model, mesh.vertices, mesh.triangles, mesh.materials)?;
    Ok(built.map(|built| BuiltShape { shape: built.shape, keys: built.keys }))
}

/// Makes an hkp mesh with the vertices of another one moved. Each triangle is given by its shape key, which it keeps,
/// and puts its corners where they are to be. Triangles that aren't given (those with no area left) aren't put in the
/// MOPP tree. `None` if the shape isn't an hkp mesh, or doesn't have one of the keys.
pub fn move_hkp_vertices(
    graph: &mut ObjectGraph,
    shape: ObjectId,
    vertices: &[Vector3],
    triangles: &[[i32; 3]],
    keys: &[u32],
) -> Result<Option<BuiltShape>> {
    let Some(mesh) = hkp::read(graph, shape)? else { return Ok(None) };
    let mut storages: Vec<_> = mesh.storages.iter().map(|storage| storage.vertices.clone()).collect();
    let mut skip = HashSet::new();
    for (s, storage) in mesh.storages.iter().enumerate() {
        skip.extend((0..storage.triangles.len()).map(|t| mesh.key(s, t)));
    }

    for (&key, &triangle) in keys.iter().zip(triangles) {
        let (s, t) = mesh.from_key(key);
        let Some(stored) = mesh.storages.get(s).and_then(|storage| storage.triangles.get(t)) else { return Ok(None) };
        for (&stored, corner) in stored.iter().zip(corners(triangle, vertices.len())?) {
            let stored = usize::try_from(stored).ok().and_then(|stored| storages[s].get_mut(stored));
            *stored.ok_or_else(|| Error::invalid_data("A triangle has no vertices in its storage."))? =
                vertices[corner];
        }
        skip.remove(&key);
    }

    let shape = hkp::rebuild(graph, shape, &storages, &skip)?;
    Ok(shape.map(|shape| BuiltShape { shape, keys: keys.iter().copied().map(Some).collect() }))
}

/// Makes a mesh to replace a shape, of the same game. A mesh hands on its convex radius, its flags, its user data and
/// its properties, and an hkp one all its settings. `None` if the shape is [no such one](can_replace_shape).
pub fn build_mesh(graph: &mut ObjectGraph, old: ObjectId, mesh: Mesh) -> Result<Option<BuiltShape>> {
    if hkp::is_supported(graph, old) {
        return build_hkp_mesh(graph, old, mesh);
    }
    if !is_hknp(graph, old) {
        return Ok(None);
    }

    // The radius of a convex shape is its own rounding, not one for a mesh. Its flags describe a convex shape, and its
    // properties hold its mass, which none of ER's 27,600 meshes have: one with them crashed the game
    let old_shape = object(graph, old)?;
    let is_2014 = sdk(graph) == HavokSdk::Hk2014;
    let (mut convex_radius, mut flags_2014) = (DEFAULT_CONVEX_RADIUS, 0);
    let mut handed_on = Vec::new();
    if is_decodable_mesh(graph, old) {
        convex_radius = old_shape.f32("convexRadius")?;
        if is_2014 {
            flags_2014 = old_shape.int("flags")?;
        }
        handed_on.extend(["userData", "properties"].map(|field| (field, old_shape.get(field).cloned())));
    } else if is_2014 {
        // DS3's shapes have this flag, BB's don't
        let is_ds3 = old_shape.int::<u16>("flags")? & NO_GET_SHAPE_KEYS_ON_SPU != 0;
        let variant = if is_ds3 { Variant2014::DS3 } else { Variant2014::BB };
        (convex_radius, flags_2014) = (variant.convex_radius, variant.flags);
    }

    let default_material = mesh.materials.first().copied().unwrap_or(0);
    let built = compressed_mesh::build(mesh.vertices, mesh.triangles, mesh.materials, default_material, convex_radius)?;
    let shape = add_compressed_mesh(graph, &built, flags_2014)?;
    for (field, value) in handed_on {
        if let Some(value) = value {
            graph[shape].set(field, value)?;
        }
    }
    Ok(Some(BuiltShape { shape, keys: built.stored_keys().map(Some).collect() }))
}

/// Makes a shape of a kind to replace another one, of the same game. The convex kinds are only
/// [there](buildable_kinds) for hknp shapes: they are made of the vertices the triangles use, get mass properties for
/// this mass, and keep the old shape's user data. `None` if the old shape can't be replaced by this kind, or the
/// vertices span no volume. A hull is made of at most 96 vertices, the most spread ones.
pub fn build_shape(
    graph: &mut ObjectGraph,
    old: ObjectId,
    kind: ShapeKind,
    mesh: Mesh,
    mass: f32,
) -> Result<Option<BuiltShape>> {
    if kind == ShapeKind::CompressedMesh {
        return build_mesh(graph, old, mesh);
    }
    if !is_hknp(graph, old) {
        return Ok(None);
    }

    let mut seen = HashSet::new();
    let mut points = Vec::new();
    for &triangle in mesh.triangles {
        let used = corners(triangle, mesh.vertices.len())?.into_iter().filter(|&corner| seen.insert(corner));
        points.extend(used.map(|corner| mesh.vertices[corner]));
    }
    let Some(hull) = Hull::build(&points)? else { return Ok(None) };
    let shape = if kind == ShapeKind::Box {
        let fitted = if let Some(bounds) = hull.as_box() { Some(bounds) } else { hull.fit_box()? };
        let Some(bounds) = fitted else { return Ok(None) };
        convex::build_box(graph, &bounds, mass)?
    } else {
        convex::build_convex(graph, &hull, mass, None)?
    };
    let user_data = object(graph, old)?.get("userData").cloned();
    if let Some(user_data) = user_data {
        graph[shape].set("userData", user_data)?;
    }
    Ok(Some(BuiltShape { shape, keys: Vec::new() }))
}

/// The kinds that [`build_shape`] can put in place of a shape.
pub fn buildable_kinds(graph: &ObjectGraph, old: ObjectId) -> &'static [ShapeKind] {
    if is_hknp(graph, old) {
        &[ShapeKind::CompressedMesh, ShapeKind::Box, ShapeKind::ConvexHull]
    } else {
        &[ShapeKind::CompressedMesh]
    }
}

/// The kind of a body's shape, to begin with when replacing it. That is a compressed mesh for anything that is neither a
/// box nor another convex polytope of an hknp game, since it can replace all of them.
pub fn shape_kind(graph: &ObjectGraph, shape: ObjectId) -> Result<ShapeKind> {
    if is_a(graph, shape, "hknpBoxShape") {
        return Ok(ShapeKind::Box);
    }
    if is_a(graph, shape, "hknpConvexPolytopeShape") {
        // DS3's and BB's boxes are polytopes with this flag
        let shape = object(graph, shape)?;
        let is_box = sdk(graph) == HavokSdk::Hk2014
            && shape.int::<u16>("flags")? & USE_NORMAL_TO_FIND_SUPPORT_PLANE != 0
            && shape.list::<Record>("faces")?.len() == 6;
        return Ok(if is_box { ShapeKind::Box } else { ShapeKind::ConvexHull });
    }
    // AC6 has no polytopes: its hulls are of the class that its spheres and capsules derive from
    let is_hull = sdk(graph) == HavokSdk::Hk2019 && is_exactly(graph, shape, "hknpConvexShape");
    Ok(if is_hull { ShapeKind::ConvexHull } else { ShapeKind::CompressedMesh })
}

/// Turns a file that was just read into a new collision with these triangles: its body gets a mesh of them in place of its
/// own, sits unrotated at the origin, and is named after the new model, as the games name a file's body. An hkp body, which
/// is at the origin already, gets the given name if there is one. False if the file is no [template](template_body), or
/// the mesh can't be built.
pub fn make_new_collision(
    graph: &mut ObjectGraph,
    model_number: &str,
    mesh: Mesh,
    rigid_body_name: Option<&str>,
) -> Result<bool> {
    let Some(Body { at, shape: Some(shape), .. }) = template_body(graph)? else { return Ok(false) };
    let Some(built) = build_mesh(graph, shape, mesh)? else { return Ok(false) };
    if !set_shape(graph, at, built.shape)? {
        return Ok(false);
    }

    if let BodyRef::RigidBody(id) = at {
        return rigid_body_name.map_or(Ok(true), |name| hkp::set_body_name(graph, id, name));
    }
    let Some(body) = at.record_mut(graph) else { return Ok(false) };
    let position = Vector4::new(0.0, 0.0, 0.0, body.vector4("position")?.w);
    body.set("position", position)?;
    body.set("orientation", Quaternion::IDENTITY)?;
    if let Some(name) = body.str("name")?.and_then(|name| renamed(name, model_number)) {
        body.set("name", name)?;
    }
    Ok(true)
}

/// A body's name with the model number at its end replaced by another of the same length: h000100 becomes h001234.
fn renamed(name: &str, model_number: &str) -> Option<String> {
    let start = name.len().checked_sub(model_number.len())?;
    let number = name.get(start..)?;
    number.bytes().all(|c| c.is_ascii_digit()).then(|| format!("{}{model_number}", &name[..start]))
}

/// Gives a body a shape of its own file, and leaves other bodies with the old one as they are. False if it is of another
/// kind than the body. The [`Body`]s listed before still have the old shape.
pub fn set_shape(graph: &mut ObjectGraph, body: BodyRef, shape: ObjectId) -> Result<bool> {
    if let BodyRef::RigidBody(id) = body {
        return hkp::set_body_shape(graph, id, shape);
    }
    if !is_hknp(graph, shape) {
        return Ok(false);
    }
    let Some(body) = body.record_mut(graph) else { return Ok(false) };
    body.set("shape", shape)?;
    Ok(true)
}
