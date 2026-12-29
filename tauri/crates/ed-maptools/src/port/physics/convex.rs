//! DS3 and Bloodborne moving bodies retain their native convex polygons, sphere centres
//! and skin radii. ER additionally requires unit planes, edge links and penetration.
use sb_contract::{AppError, Result};
use sb_havok::{ObjectGraph, ObjectId, Record};
use sb_hkgeom::{
    builders::{
        convex,
        polytope::{Connectivity, FaceEdge},
    },
    hull::{max_allowed_penetration, unit_plane, Hull},
};
use sb_io::Vector4;

fn edges(graph: &ObjectGraph, values: &[FaceEdge]) -> Result<Vec<Record>> {
    values
        .iter()
        .map(|value| {
            let mut edge = graph.new_record("hknpConvexPolytopeShape::Connectivity::Edge")?;
            edge.set("faceIndex", value.face)?;
            edge.set("edgeIndex", value.edge)?;
            Ok(edge)
        })
        .collect()
}

pub fn shape(source: &Record, graph: &mut ObjectGraph, mass: f32) -> Result<Option<ObjectId>> {
    let sphere = source.ty().is_a("hknpSphereShape");
    if !sphere && !source.ty().is_a("hknpConvexPolytopeShape") {
        return Ok(None);
    }
    let vertices = source.list::<Vector4>("vertices")?;
    if !sphere && vertices.len() > 255 {
        return Ok(None);
    }
    let points = vertices.iter().map(|v| v.xyz()).collect::<Vec<_>>();
    if !sphere {
        if let Some(bounds) = Hull::build(&points)?.and_then(|h| h.as_box()) {
            return Ok(Some(convex::build_box(graph, &bounds, mass)?));
        }
    }
    let mut shape = graph.new_record(if sphere { "hknpSphereShape" } else { "hknpConvexPolytopeShape" })?;
    let flags = source.int::<u16>("flags")?;
    // NO_GET_SHAPE_KEYS_ON_SPU and SHAPE_NOT_SUPPORTED_ON_SPU disappeared.
    let mut flags = (flags & 0x1ff) | ((flags & 0x1800) >> 2);
    if !sphere {
        flags &= !128;
    }
    let radius = source.f32("convexRadius")?;
    shape.set("flags", flags)?;
    shape.set("type", if sphere { 2u8 } else { 1u8 })?;
    shape.set("dispatchType", 2u8)?;
    shape.set("numShapeKeyBits", source.int::<u8>("numShapeKeyBits")?)?;
    shape.set("convexRadius", radius)?;
    shape.set("userData", source.int::<u64>("userData")?)?;
    shape.set("vertices", vertices.to_vec())?;
    if sphere {
        shape.set("maxAllowedPenetration", radius / 3.)?;
    } else {
        let indices = source.list::<u8>("indices")?;
        let planes = source.list::<Vector4>("planes")?;
        let mut faces = vec![];
        let mut spans = vec![];
        for old in source.list::<Record>("faces")? {
            let mut face = graph.new_record("hknpConvexPolytopeShape::Face")?;
            let start = old.int::<u16>("firstIndex")?;
            let count = old.int::<u8>("numIndices")?;
            if usize::from(start) + usize::from(count) > indices.len() {
                return Err(AppError::invalid("Malformed convex shape face."));
            }
            face.set("firstIndex", start)?;
            face.set("numIndices", count)?;
            face.set("minHalfAngle", old.int::<u8>("minHalfAngle")?)?;
            faces.push(face);
            spans.push((start, count));
        }
        let topology = Connectivity::new(&spans, indices, &points)?;
        let mut links = graph.new_record("hknpConvexPolytopeShape::Connectivity")?;
        links.set("vertexEdges", edges(graph, &topology.vertex_edges)?)?;
        links.set("faceLinks", edges(graph, &topology.face_links)?)?;
        shape.set("planes", planes.iter().take(faces.len()).copied().map(unit_plane).collect::<Vec<_>>())?;
        shape.set("faces", faces)?;
        shape.set("indices", indices.to_vec())?;
        shape.set("connectivity", graph.add(links))?;
        shape.set("maxAllowedPenetration", max_allowed_penetration(&points, planes, radius))?;
    }
    let id = graph.add(shape);
    convex::set_mass_properties(graph, id, mass)?;
    Ok(Some(id))
}
