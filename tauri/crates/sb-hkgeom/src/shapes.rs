//! Collision shapes as data, the same for every SDK. A [`Shape`] borrows its lists from the object it was read from.

use sb_havok::{Element, Items, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Error, Matrix4x4, Quaternion, Result, Vector3, Vector4};

use crate::{object, within, POINT_LIMIT};

/// A shape `CollisionGeometry` can turn into triangles.
#[derive(Debug, Clone)]
pub enum Shape<'a> {
    /// Shapes placed within another: hknpCompoundShape, and hkp's list, transform, translate and MOPP shapes.
    Compound(Vec<Instance>),
    /// hknpCompressedMeshShape and fsnpCustomParamCompressedMeshShape.
    CompressedMesh(CompressedMesh<'a>),
    /// hkpStorageExtendedMeshShape: the older (hkp) games' mesh collision.
    MeshStorages(Vec<TriangleMesh<'a>>),
    /// hkpBoxShape, about the origin. The half extents include the convex radius.
    Box { half_extents: Vector3 },
    /// hkpCylinderShape
    Cylinder { a: Vector3, b: Vector3, radius: f32 },
    /// hkpCapsuleShape
    Capsule { a: Vector3, b: Vector3, radius: f32 },
    /// hkpSphereShape, about the origin.
    Sphere { radius: f32 },
    /// hkpConvexVerticesShape: only its points; the hull is made from them.
    ConvexPoints(Vec<Vector3>),
    /// hknpExternMeshShape's default geometry.
    Triangles(TriangleMesh<'a>),
    /// hknpConvexPolytopeShape, or hknpConvexShape's hull in 2019.
    Polygons(ConvexPolygons<'a>),
}

/// A shape placed within another one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Instance {
    pub shape: ObjectId,
    /// Scale included.
    pub transform: Matrix4x4,
}

/// One section of a compressed mesh, with the counts the SDKs store in different ways normalised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshSection {
    pub offset: Vector3,
    pub scale: Vector3,
    pub first_packed_vertex: i32,
    pub packed_vertex_count: i32,
    pub first_shared_vertex_index: i32,
    pub first_primitive: i32,
    pub primitive_count: i32,
}

/// The mesh tree of a compressed mesh. All empty when the shape has no data.
#[derive(Debug, Clone, Default)]
pub struct CompressedMesh<'a> {
    pub sections: Vec<MeshSection>,
    /// Four vertex indices each: a triangle when the last two are equal, else a quad.
    pub primitives: Vec<[u8; 4]>,
    /// 11/11/10-bit vertices, relative to their section's offset and scale.
    pub packed_vertices: &'a [u32],
    /// 21/21/22-bit vertices, relative to the domain.
    pub shared_vertices: &'a [u64],
    /// Where each section's shared vertices are, past its packed ones.
    pub shared_vertices_index: &'a [u16],
    pub domain_min: Vector3,
    pub domain_max: Vector3,
    /// How many of a shape key's top bits are used.
    pub bits_per_key: i32,
    /// Convex shapes placed with the mesh, such as the boxes and cylinders of some AC6 assets (2018 and 2019).
    pub extern_shapes: Vec<Instance>,
}

/// A plain triangle list.
#[derive(Debug, Clone, Default)]
pub struct TriangleMesh<'a> {
    pub vertices: &'a [Vector4],
    /// Not checked against the vertices.
    pub triangles: Vec<[i32; 3]>,
}

/// A convex hull stored as polygons.
#[derive(Debug, Clone, Default)]
pub struct ConvexPolygons<'a> {
    pub vertices: Vec<Vector3>,
    /// The first index and the number of indices of each face.
    pub faces: Vec<(i32, i32)>,
    pub indices: &'a [u8],
}

impl<'a> Shape<'a> {
    /// Reads a shape object, or gives `None` when it is of a class that has no triangles here.
    pub fn read(graph: &'a ObjectGraph, id: ObjectId) -> Result<Option<Self>> {
        let record = object(graph, id)?;
        let is = |identity: &str| record.ty().is_a(identity);

        Ok(Some(if is("hknpCompoundShape") {
            let elements = record.record("instances")?.list::<Record>("elements")?;
            // Free list slots without a shape are unused
            Self::Compound(instances(elements, |e| scaled(e, matrix(e, "transform")?))?)
        } else if is("hknpCompressedMeshShape") {
            Self::CompressedMesh(CompressedMesh::of(graph, record)?)
        } else if is("hknpExternMeshShape") {
            Self::Triangles(extern_geometry(graph, record)?)
        } else if is("hknpConvexShape") && record.get("hull").is_some() {
            // 2019 keeps the polygons in the convex shape's hull
            let hull = record.record("hull")?;
            let vertices = hull.list::<Record>("vertices")?.iter();
            let vertices = vertices.map(|v| Ok(Vector3::new(v.f32("x")?, v.f32("y")?, v.f32("z")?)));
            Self::Polygons(ConvexPolygons::of(hull, vertices.collect::<Result<_>>()?)?)
        } else if is("hknpConvexPolytopeShape") {
            let vertices = record.list::<Vector4>("vertices")?.iter().map(|v| v.xyz()).collect();
            Self::Polygons(ConvexPolygons::of(record, vertices)?)
        } else if is("hkpStorageExtendedMeshShape") {
            Self::MeshStorages(mesh_storages(graph, record)?)
        } else if is("hkpBoxShape") {
            let half_extents = vector3(record, "halfExtents")? + Vector3::splat(record.f32("radius")?);
            Self::Box { half_extents }
        } else if is("hkpCylinderShape") {
            let radius = record.f32("cylRadius")? + record.f32("radius")?;
            Self::Cylinder { a: vector3(record, "vertexA")?, b: vector3(record, "vertexB")?, radius }
        } else if is("hkpCapsuleShape") {
            let (a, b) = (vector3(record, "vertexA")?, vector3(record, "vertexB")?);
            Self::Capsule { a, b, radius: record.f32("radius")? }
        } else if is("hkpSphereShape") {
            Self::Sphere { radius: record.f32("radius")? }
        } else if is("hkpConvexVerticesShape") {
            Self::ConvexPoints(rotated_vertices(record)?)
        } else if is("hkpConvexTranslateShape") {
            let offset = vector3(record, "translation")?;
            Self::Compound(single_child(record, "childShape", Matrix4x4::from_translation(offset))?)
        } else if is("hkpConvexTransformShape") {
            let transform = record.record("transform")?;
            let (translation, scale) = (transform.vector4("translation")?, transform.vector4("scale")?);
            let transform = qs_transform(translation, transform.quaternion("rotation")?, scale);
            Self::Compound(single_child(record, "childShape", transform)?)
        } else if is("hkpTransformShape") {
            Self::Compound(single_child(record, "childShape", without_padding(matrix(record, "transform")?))?)
        } else if is("hkpMoppBvTreeShape") {
            // The MOPP tree wraps the shape it speeds up
            Self::Compound(single_child(record, "child", Matrix4x4::IDENTITY)?)
        } else if is("hkpListShape") {
            Self::Compound(instances(record.list::<Record>("childInfo")?, |_| Ok(Matrix4x4::IDENTITY))?)
        } else {
            return Ok(None);
        }))
    }
}

impl<'a> CompressedMesh<'a> {
    /// The mesh of an hknpCompressedMeshShape.
    pub fn read(graph: &'a ObjectGraph, id: ObjectId) -> Result<Self> {
        Self::of(graph, object(graph, id)?)
    }

    fn of(graph: &'a ObjectGraph, shape: &'a Record) -> Result<Self> {
        let extern_shapes = match shape.get("externShapes") {
            Some(_) => {
                let used = shape.list::<Record>("externShapes")?.iter().filter(|e| matches!(e.int("isEmpty"), Ok(0u8)));
                instances(used, |e| scaled(e, without_padding(matrix(e, "transform")?)))?
            }
            None => Vec::new(),
        };

        let data = shape.pointer("data")?.map(|id| object(graph, id)).transpose()?;
        let Some(data) = data.filter(|d| d.ty().is_a("hknpCompressedMeshShapeData")) else {
            return Ok(Self { extern_shapes, ..Self::default() });
        };
        let tree = data.record("meshTree")?;
        let domain = tree.record("domain")?;
        let primitives = tree.list::<Record>("primitives")?.iter().map(|primitive| {
            let indices = primitive.list::<u8>("indices")?;
            <[u8; 4]>::try_from(indices).map_err(|_| Error::invalid_data("A primitive doesn't have four indices."))
        });
        Ok(Self {
            sections: tree.list::<Record>("sections")?.iter().map(MeshSection::of).collect::<Result<_>>()?,
            primitives: primitives.collect::<Result<_>>()?,
            packed_vertices: tree.list("packedVertices")?,
            shared_vertices: tree.list("sharedVertices")?,
            shared_vertices_index: tree.list("sharedVerticesIndex")?,
            domain_min: vector3(domain, "min")?,
            domain_max: vector3(domain, "max")?,
            bits_per_key: tree.int("bitsPerKey")?,
            extern_shapes,
        })
    }
}

impl MeshSection {
    fn of(section: &Record) -> Result<Self> {
        let &[ox, oy, oz, sx, sy, sz] = section.list::<f32>("codecParms")? else {
            return Err(Error::invalid_data("A mesh section doesn't have six codec parameters."));
        };
        let int = |record: &Record, field: &str| -> Result<i32> { Ok(record.int::<u32>(field)? as i32) };
        let (offset, scale) = (Vector3::new(ox, oy, oz), Vector3::new(sx, sy, sz));

        if section.get("firstPackedVertexIndex").is_some() {
            return Ok(Self {
                offset,
                scale,
                first_packed_vertex: int(section, "firstPackedVertexIndex")?,
                packed_vertex_count: section.int("numPackedVertices")?,
                first_shared_vertex_index: int(section, "firstSharedVertexIndex")?,
                first_primitive: int(section, "firstPrimitiveIndex")?,
                primitive_count: section.int("numPrimitives")?,
            });
        }

        // 2014 and 2016 pack their counts: (first shared vertex index << 8 | packed vertex count), and
        // (first primitive << 8 | primitive count)
        let shared: u32 = section.record("sharedVertices")?.int("data")?;
        let primitives: u32 = section.record("primitives")?.int("data")?;
        Ok(Self {
            offset,
            scale,
            first_packed_vertex: int(section, "firstPackedVertex")?,
            packed_vertex_count: (shared & 0xFF) as i32,
            first_shared_vertex_index: (shared >> 8) as i32,
            first_primitive: (primitives >> 8) as i32,
            primitive_count: (primitives & 0xFF) as i32,
        })
    }
}

impl<'a> ConvexPolygons<'a> {
    fn of(owner: &'a Record, vertices: Vec<Vector3>) -> Result<Self> {
        let faces = owner.list::<Record>("faces")?.iter();
        let faces = faces.map(|face| Ok((face.int("firstIndex")?, face.int("numIndices")?)));
        Ok(Self { vertices, faces: faces.collect::<Result<_>>()?, indices: owner.list("indices")? })
    }
}

/// The entries that have a shape, placed.
fn instances<'r>(
    entries: impl IntoIterator<Item = &'r Record>,
    transform: impl Fn(&Record) -> Result<Matrix4x4>,
) -> Result<Vec<Instance>> {
    let mut result = Vec::new();
    for entry in entries {
        if let Some(shape) = entry.pointer("shape")? {
            result.push(Instance { shape, transform: transform(entry)? });
        }
    }
    Ok(result)
}

/// The shape in an hkpSingleShapeContainer field, placed.
fn single_child(record: &Record, field: &str, transform: Matrix4x4) -> Result<Vec<Instance>> {
    let child = record.record(field)?.pointer("childShape")?;
    Ok(child.map(|shape| Instance { shape, transform }).into_iter().collect())
}

/// An instance's scale (none if zero) before its transform.
fn scaled(instance: &Record, transform: Matrix4x4) -> Result<Matrix4x4> {
    let scale = vector3(instance, "scale")?;
    let scale = if scale == Vector3::ZERO { Vector3::ONE } else { scale };
    Ok(Matrix4x4::from_scale(scale) * transform)
}

fn extern_geometry<'a>(graph: &'a ObjectGraph, shape: &Record) -> Result<TriangleMesh<'a>> {
    let holder = shape.pointer("geometry")?.map(|id| object(graph, id)).transpose()?;
    let holder = holder.filter(|h| h.ty().is_a("hknpDefaultExternMeshShapeGeometry"));
    let geometry = holder.map(|h| h.pointer("geometry")).transpose()?.flatten();
    let Some(geometry) = geometry.map(|id| object(graph, id)).transpose()? else {
        return Ok(TriangleMesh::default());
    };
    let triangles = geometry.list::<Record>("triangles")?.iter();
    let triangles = triangles.map(|t| Ok([t.int("a")?, t.int("b")?, t.int("c")?]));
    Ok(TriangleMesh { vertices: geometry.list("vertices")?, triangles: triangles.collect::<Result<_>>()? })
}

fn mesh_storages<'a>(graph: &'a ObjectGraph, shape: &Record) -> Result<Vec<TriangleMesh<'a>>> {
    let mut points = 0;
    let mesh = |id| {
        let mesh = storage_mesh(object(graph, id)?)?;
        points += 3 * mesh.triangles.len();
        within(points, POINT_LIMIT)?;
        Ok(mesh)
    };
    pointers(shape, "meshstorage")?.map(mesh).collect()
}

/// The mesh of an hkpStorageExtendedMeshShape's storage.
pub(crate) fn storage_mesh(storage: &Record) -> Result<TriangleMesh<'_>> {
    /// A triangle is four indices; the fourth is padding.
    fn triangles<T: Element + Copy>(indices: &[T], as_int: impl Fn(T) -> i32) -> Vec<[i32; 3]> {
        indices.as_chunks::<4>().0.iter().map(|&[a, b, c, _]| [as_int(a), as_int(b), as_int(c)]).collect()
    }

    // The narrowest index list that has any. Havok 5.5 has none of bytes
    let bytes = if storage.get("indices8").is_some() { storage.list::<u8>("indices8")? } else { &[] };
    let shorts = storage.list::<u16>("indices16")?;
    let triangles = if !bytes.is_empty() {
        triangles(bytes, i32::from)
    } else if !shorts.is_empty() {
        triangles(shorts, i32::from)
    } else {
        triangles(storage.list::<u32>("indices32")?, |i| i as i32)
    };
    Ok(TriangleMesh { vertices: storage.list("vertices")?, triangles })
}

/// The points of hkpConvexVerticesShape: blocks of four, their x, y and z in a vector each.
fn rotated_vertices(shape: &Record) -> Result<Vec<Vector3>> {
    let blocks: Vec<[Vector4; 3]> = match shape.items("rotatedVertices")? {
        // 2012 has a fixed array of three vectors, 5.5 a field for each
        Items::Records(blocks) => blocks
            .iter()
            .map(|block| match block.get("vertices") {
                Some(_) => <[Vector4; 3]>::try_from(block.list::<Vector4>("vertices")?)
                    .map_err(|_| Error::invalid_data("A block of convex vertices doesn't have three vectors.")),
                None => Ok([block.vector4("x")?, block.vector4("y")?, block.vector4("z")?]),
            })
            .collect::<Result<_>>()?,
        Items::Values(blocks) => blocks
            .iter()
            .map(|block| match block {
                Value::Matrix3(rows) => Ok(**rows),
                _ => Err(Error::invalid_data("A block of convex vertices isn't a matrix.")),
            })
            .collect::<Result<_>>()?,
        items if items.is_empty() => Vec::new(),
        _ => return Err(Error::invalid_data("The convex vertices aren't in blocks.")),
    };

    let points = blocks.iter().flat_map(|[x, y, z]| {
        [(x.x, y.x, z.x), (x.y, y.y, z.y), (x.z, y.z, z.z), (x.w, y.w, z.w)].map(|(x, y, z)| Vector3::new(x, y, z))
    });
    // C# makes a list of this capacity, which fails for a negative count
    let count = usize::try_from(shape.int::<i32>("numVertices")?)
        .map_err(|_| Error::invalid_data("The number of convex vertices is negative."))?;
    Ok(points.take(count).collect())
}

/// The objects a list of pointers refers to, without the null ones.
pub(crate) fn pointers<'a>(record: &'a Record, field: &str) -> Result<impl Iterator<Item = ObjectId> + 'a> {
    let values: &[Value] = match record.items(field)? {
        Items::Values(values) => values,
        items if items.is_empty() => &[],
        _ => return Err(Error::invalid_data(format!("{}.{field} isn't a list of pointers.", record.ty()))),
    };
    Ok(values.iter().filter_map(|value| match value {
        Value::Pointer(pointer) => *pointer,
        _ => None,
    }))
}

pub(crate) fn vector3(record: &Record, field: &str) -> Result<Vector3> {
    Ok(record.vector4(field)?.xyz())
}

pub(crate) fn matrix(record: &Record, field: &str) -> Result<Matrix4x4> {
    Ok(Matrix4x4::from_rows(*record.matrix4(field)?))
}

/// An hkTransform with its fourth column cleared: files keep the vectors' w there, and a zero `m44` drops the
/// translation when matrices are combined.
pub fn without_padding(mut m: Matrix4x4) -> Matrix4x4 {
    (m.m14, m.m24, m.m34, m.m44) = (0.0, 0.0, 0.0, 1.0);
    m
}

/// An hkQsTransform as a matrix: scale (none if zero), then rotation, then translation.
pub fn qs_transform(translation: Vector4, rotation: Quaternion, scale: Vector4) -> Matrix4x4 {
    let scale = if scale.xyz() == Vector3::ZERO { Vector3::ONE } else { scale.xyz() };
    let rotation = if rotation.length_squared() < 1e-6 { Quaternion::IDENTITY } else { rotation };
    Matrix4x4::from_scale(scale)
        * Matrix4x4::from_quaternion(rotation.normalize())
        * Matrix4x4::from_translation(translation.xyz())
}

/// The rotation of an hkTransform as read.
pub fn rotation(m: Matrix4x4) -> Quaternion {
    let mut rotation = without_padding(m);
    rotation.set_translation(Vector3::ZERO);
    let q = Quaternion::from_rotation_matrix(&rotation);
    if q.x.is_finite() && q.length_squared() > 1e-6 {
        q.normalize()
    } else {
        Quaternion::IDENTITY
    }
}
