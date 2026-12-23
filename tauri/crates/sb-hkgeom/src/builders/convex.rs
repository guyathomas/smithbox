//! Convex shapes of hknp files, made from a [`Hull`] or a box, with their mass properties. C# has a class for each SDK:
//! `ConvexShapeBuilder2014`, `ConvexShapeBuilder` (2016 and 2018) and `ConvexShapeBuilder2019`.

use sb_havok::{ObjectGraph, ObjectId, Record};
use sb_io::{Result, Vector3, Vector4};

use super::mass::{PackedMassProperties, MASS_PROPERTIES_KEY};
use super::polytope::{Connectivity, FaceEdge};
use crate::hull::{max_allowed_penetration, Face, Hull, OrientedBox};
use crate::{object, object_mut};

/// The flags (hknpShape::FlagsEnum) used here. They are the same in every SDK.
mod flags {
    pub const IS_CONVEX_SHAPE: u16 = 1;
    pub const IS_CONVEX_POLYTOPE_SHAPE: u16 = 2;
    pub const SUPPORTS_COLLISIONS_WITH_INTERIOR_TRIANGLES: u16 = 64;
    pub const USE_NORMAL_TO_FIND_SUPPORT_PLANE: u16 = 128;
    pub const USE_SMALL_FACE_INDICES: u16 = 256;
    /// Not in 2014.
    pub const IS_SDF_EDGE_COLLISION_ENABLED: u16 = 2048;
    /// What all shapes made here have.
    pub const CONVEX: u16 = IS_CONVEX_SHAPE
        | IS_CONVEX_POLYTOPE_SHAPE
        | SUPPORTS_COLLISIONS_WITH_INTERIOR_TRIANGLES
        | USE_SMALL_FACE_INDICES;
}

/// How an SDK stores convex shapes.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    /// A box is a polytope with a flag. The planes are filled up to a multiple of four.
    Hk2014,
    /// 2016 and 2018.
    Hk2016,
    /// The polygons are in a hull inside the shape, and nothing is filled up.
    Hk2019,
}

impl Layout {
    fn of(graph: &ObjectGraph) -> Self {
        let has = |identity: &str| graph.registry().get(identity).is_some();
        match (has("hknpConvexHull"), has("hknpBoxShape")) {
            (true, _) => Self::Hk2019,
            (false, true) => Self::Hk2016,
            (false, false) => Self::Hk2014,
        }
    }
}

/// What fills up the planes in 2014: a plane that no point is outside of.
const FILLER_PLANE: Vector4 = Vector4::new(0.0, 0.0, 0.0, f32::from_bits(0xFF7F_FFEE));

/// Adds a shape with the faces of a hull, a convex radius of zero, and mass properties for a mass (none if the hull has
/// no volume): an hknpConvexPolytopeShape, or in 2019 an hknpConvexShape.
///
/// The flags are the ones most of the game's shapes have, unless given. USE_NORMAL_TO_FIND_SUPPORT_PLANE is always left
/// out: it is for boxes, and a polytope with it crashes Elden Ring.
///
/// Files store the indices of vertices as bytes. [`Hull::build`] never makes more than 96 vertices, but another hull
/// with more than 256 gets wrong indices, as in C#.
pub fn build_convex(graph: &mut ObjectGraph, hull: &Hull, mass: f32, flags: Option<u16>) -> Result<ObjectId> {
    let layout = Layout::of(graph);
    let default = if layout == Layout::Hk2016 { flags::IS_SDF_EDGE_COLLISION_ENABLED } else { 0 } | flags::CONVEX;
    let flags = flags.unwrap_or(default) & !flags::USE_NORMAL_TO_FIND_SUPPORT_PLANE;
    let (class, shape_type) = match layout {
        Layout::Hk2014 | Layout::Hk2016 => ("hknpConvexPolytopeShape", 1),
        Layout::Hk2019 => ("hknpConvexShape", 0),
    };
    let mut shape = graph.new_record(class)?;
    set_common(&mut shape, layout, flags, shape_type)?;
    add_shape(graph, layout, shape, hull, mass, |face| hull.min_half_angle(face))
}

/// Adds a box with a convex radius of zero, and mass properties for a mass (none if it has no volume): an hknpBoxShape,
/// or in 2014 an hknpConvexPolytopeShape.
pub fn build_box(graph: &mut ObjectGraph, bounds: &OrientedBox, mass: f32) -> Result<ObjectId> {
    let layout = Layout::of(graph);
    let OrientedBox { centre, axes: [a, b, c], half } = *bounds;

    let sdf = if layout == Layout::Hk2014 { 0 } else { flags::IS_SDF_EDGE_COLLISION_ENABLED };
    let flags = flags::CONVEX | flags::USE_NORMAL_TO_FIND_SUPPORT_PLANE | sdf;
    let (class, shape_type) = match layout {
        Layout::Hk2014 => ("hknpConvexPolytopeShape", 1),
        Layout::Hk2016 => ("hknpBoxShape", 6),
        Layout::Hk2019 => ("hknpBoxShape", 5),
    };
    let mut shape = graph.new_record(class)?;
    set_common(&mut shape, layout, flags, shape_type)?;
    if layout != Layout::Hk2014 {
        shape.set("obb", [a.extend(half[0]), b.extend(half[1]), c.extend(half[2]), centre.extend(0.5)])?;
    }
    add_shape(graph, layout, shape, &bounds.to_hull(), mass, |_| 127)
}

/// The fields whose values differ between SDKs or kinds of shape. The others are zero.
fn set_common(shape: &mut Record, layout: Layout, flags: u16, shape_type: u8) -> Result<()> {
    shape.set("flags", flags)?;
    if layout == Layout::Hk2014 {
        return shape.set("dispatchType", 1u8);
    }
    shape.set("type", shape_type)?;
    shape.set("dispatchType", 2u8)
}

/// Fills in the polygons and what follows from them, and adds the shape.
fn add_shape(
    graph: &mut ObjectGraph,
    layout: Layout,
    mut shape: Record,
    hull: &Hull,
    mass: f32,
    half_angle: impl Fn(&Face) -> u8,
) -> Result<ObjectId> {
    let mass_properties = PackedMassProperties::of_hull(hull, mass)?;

    // Indices and counts that don't fit are cut off, as in C#
    let mut indices: Vec<u8> = Vec::new();
    let mut spans = Vec::with_capacity(hull.faces.len());
    let mut faces = Vec::with_capacity(hull.faces.len());
    let face_class = if layout == Layout::Hk2019 { "hknpConvexHull::Face" } else { "hknpConvexPolytopeShape::Face" };
    for face in &hull.faces {
        let (first, count) = (indices.len() as u16, face.corners.len() as u8);
        indices.extend(face.corners.iter().map(|&corner| corner as u8));
        spans.push((first, count));
        let mut record = graph.new_record(face_class)?;
        record.set("firstIndex", first)?;
        record.set("numIndices", count)?;
        record.set("minHalfAngle", half_angle(face))?;
        faces.push(record);
    }
    let mut planes: Vec<_> = hull.faces.iter().map(|face| face.normal.extend(face.d)).collect();

    let mut vertices = hull.vertices.clone();
    if layout == Layout::Hk2019 {
        let connectivity = Connectivity::new(&spans, &indices, &vertices)?;
        let penetration = max_allowed_penetration(&vertices, &planes, 0.0);
        shape.set("maxAllowedPenetration", round_to_half(penetration))?;
        let edge = "hknpConvexHull::Edge";
        let vertex_edges = edges(graph, edge, &connectivity.vertex_edges)?;
        let face_links = edges(graph, edge, &connectivity.face_links)?;
        let points = vertices.iter().map(|v| {
            let mut point = graph.new_record("hkFloat3")?;
            point.set("x", v.x)?;
            point.set("y", v.y)?;
            point.set("z", v.z)?;
            Ok(point)
        });
        let points = points.collect::<Result<Vec<_>>>()?;
        let polygons = shape.record_mut("hull")?;
        polygons.set("vertices", points)?;
        polygons.set("planes", planes)?;
        polygons.set("faces", faces)?;
        polygons.set("indices", indices)?;
        polygons.set("vertexEdges", vertex_edges)?;
        polygons.set("faceLinks", face_links)?;
    } else {
        // Copies of the last vertex fill up a group of four
        let last = vertices.len().saturating_sub(1);
        if let Some(&vertex) = vertices.last() {
            vertices.resize(vertices.len().next_multiple_of(4), vertex);
        }
        if layout == Layout::Hk2014 {
            planes.resize(planes.len().next_multiple_of(4), FILLER_PLANE);
        } else {
            let connectivity = Connectivity::new(&spans, &indices, &vertices)?;
            let mut record = graph.new_record("hknpConvexPolytopeShape::Connectivity")?;
            let edge = "hknpConvexPolytopeShape::Connectivity::Edge";
            record.set("vertexEdges", edges(graph, edge, &connectivity.vertex_edges)?)?;
            record.set("faceLinks", edges(graph, edge, &connectivity.face_links)?)?;
            shape.set("maxAllowedPenetration", max_allowed_penetration(&vertices, &planes, 0.0))?;
            shape.set("connectivity", graph.add(record))?;
        }
        // The fourth component holds the vertex's index
        let vertex = |(i, v): (usize, &Vector3)| v.extend(f32::from_bits(0x3F00_0000 | i.min(last) as u32));
        shape.set("vertices", vertices.iter().enumerate().map(vertex).collect::<Vec<_>>())?;
        shape.set("planes", planes)?;
        shape.set("faces", faces)?;
        shape.set("indices", indices)?;
    }

    let shape = graph.add(shape);
    if let Some(properties) = mass_properties {
        store_mass_properties(graph, shape, &properties)?;
    }
    Ok(shape)
}

fn edges(graph: &ObjectGraph, class: &str, edges: &[FaceEdge]) -> Result<Vec<Record>> {
    let edge = |edge: &FaceEdge| {
        let mut record = graph.new_record(class)?;
        record.set("faceIndex", edge.face)?;
        record.set("edgeIndex", edge.edge)?;
        Ok(record)
    };
    edges.iter().map(edge).collect()
}

/// Gives a convex shape or a sphere the mass properties its geometry has with this mass, in place of all properties it
/// has. Shapes without volume, and of other kinds, stay as they are. So do spheres of 2019: C# only does
/// this for older SDKs.
pub fn set_mass_properties(graph: &mut ObjectGraph, shape: ObjectId, mass: f32) -> Result<()> {
    let record = object(graph, shape)?;
    let properties = if record.ty().is_a("hknpConvexPolytopeShape") {
        let vertices = record.list::<Vector4>("vertices")?.iter().map(|v| v.xyz()).collect();
        PackedMassProperties::of_hull(&stored_hull(record, vertices)?, mass)?
    } else if record.get("hull").is_some() {
        let polygons = record.record("hull")?;
        let vertices = polygons.list::<Record>("vertices")?.iter();
        let vertices = vertices.map(|v| Ok(Vector3::new(v.f32("x")?, v.f32("y")?, v.f32("z")?)));
        PackedMassProperties::of_hull(&stored_hull(polygons, vertices.collect::<Result<_>>()?)?, mass)?
    } else if record.ty().is_a("hknpSphereShape") {
        let centre = record.list::<Vector4>("vertices")?.first();
        let radius = record.f32("convexRadius")?;
        centre.and_then(|centre| PackedMassProperties::of_sphere(centre.xyz(), radius, mass))
    } else {
        None
    };
    properties.map_or(Ok(()), |properties| store_mass_properties(graph, shape, &properties))
}

fn stored_hull(polygons: &Record, vertices: Vec<Vector3>) -> Result<Hull> {
    let faces = polygons.list::<Record>("faces")?.iter();
    let faces = faces.map(|face| Ok((face.int("firstIndex")?, face.int("numIndices")?)));
    let faces = faces.collect::<Result<Vec<_>>>()?;
    Hull::from_polytope(vertices, polygons.list("planes")?, faces, polygons.list("indices")?)
}

fn store_mass_properties(graph: &mut ObjectGraph, shape: ObjectId, packed: &PackedMassProperties) -> Result<()> {
    let mut properties = graph.new_record("hknpShapeMassProperties")?;
    let compressed = properties.record_mut("compressedMassProperties")?;
    for (field, values) in [("centerOfMass", packed.center_of_mass), ("inertia", packed.inertia)] {
        // An array in 2014, and an hkPackedVector3 after that
        match compressed.record_mut(field) {
            Ok(vector) => vector.set("values", values.to_vec())?,
            Err(_) => compressed.set(field, values.to_vec())?,
        }
    }
    compressed.set("majorAxisSpace", packed.major_axis_space.to_vec())?;
    compressed.set("mass", packed.mass)?;
    compressed.set("volume", packed.volume)?;

    let mut entry = graph.new_record("hkRefCountedProperties::Entry")?;
    entry.set("key", MASS_PROPERTIES_KEY)?;
    let mut list = graph.new_record("hkRefCountedProperties")?;
    entry.set("object", graph.add(properties))?;
    list.set("entries", vec![entry])?;
    let list = graph.add(list);
    object_mut(graph, shape)?.set("properties", list)
}

/// A float's top 16 bits, rounded to the nearest. The games of 2019 store the margin so.
fn round_to_half(value: f32) -> f32 {
    f32::from_bits(value.to_bits().wrapping_add(0x8000) & 0xFFFF_0000)
}
