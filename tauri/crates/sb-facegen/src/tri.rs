use crate::util::{check_length, count, delta, has_start, len32, product, read_label, read_start, write_label};
use sb_io::{Error, Reader, Result, SoulsFile, Vector2, Vector3, Writer};
use serde::{Deserialize, Serialize};

const MAGIC: &str = "FRTRI003";

/// The flag of a mesh with texture coordinates.
const HAS_UVS: i32 = 1;

/// A FaceGen triangle mesh: the reference face that the EGM modes displace, with its texture coordinates and morphs.
/// Extension: .tri (.tribe big-endian, in Demon's Souls)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tri {
    pub big_endian: bool,
    /// The vertices of the mesh, followed by those of the stat morphs.
    pub vertices: Vec<Vector3>,
    /// How many of the vertices, at the end, belong to the stat morphs rather than the mesh.
    pub stat_morph_vertex_count: i32,
    /// Indices into the mesh's vertices.
    pub triangles: Vec<[i32; 3]>,
    /// Indices into the mesh's vertices.
    pub quads: Vec<[i32; 4]>,
    pub labelled_vertices: Vec<LabelledVertex>,
    pub labelled_surface_points: Vec<LabelledSurfacePoint>,
    /// Bit 0: the mesh has texture coordinates. They aren't written without it.
    pub extension_flags: i32,
    /// One for each vertex if `uv_triangles` is `None`, and used by the UV faces otherwise.
    pub uvs: Vec<Vector2>,
    /// The UV indices of each triangle.
    pub uv_triangles: Option<Vec<[i32; 3]>>,
    /// The UV indices of each quad.
    pub uv_quads: Option<Vec<[i32; 4]>>,
    /// Named morphs that move every mesh vertex (expressions and the like).
    pub difference_morphs: Vec<DifferenceMorph>,
    /// Named morphs that move some vertices to the extra ones at the end of `vertices`.
    pub stat_morphs: Vec<StatMorph>,
}

/// A named mesh vertex.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelledVertex {
    pub vertex_index: i32,
    pub label: String,
}

/// A named point on a triangle, in barycentric coordinates.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LabelledSurfacePoint {
    pub triangle_index: i32,
    pub barycentric: Vector3,
    pub label: String,
}

/// A morph that moves every mesh vertex.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DifferenceMorph {
    pub label: String,
    pub scale: f32,
    /// X, Y and Z for each mesh vertex, to be multiplied by the scale.
    pub deltas: Vec<i16>,
}

impl DifferenceMorph {
    pub fn delta(&self, vertex: usize) -> Option<Vector3> {
        delta(&self.deltas, vertex, self.scale)
    }
}

/// A morph that moves the listed mesh vertices onto the stat morph vertices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatMorph {
    pub label: String,
    pub vertex_indices: Vec<i32>,
}

impl Tri {
    /// The number of vertices without those of the stat morphs.
    pub fn mesh_vertex_count(&self) -> i64 {
        self.vertices.len() as i64 - i64::from(self.stat_morph_vertex_count)
    }
}

/// Reads a list without room for more than there is, as a damaged count could be anything.
fn read_list<T>(br: &mut Reader, count: usize, read: impl Fn(&mut Reader) -> Result<T>) -> Result<Vec<T>> {
    (0..count).map(|_| read(br)).collect()
}

fn read_face<const N: usize>(br: &mut Reader) -> Result<[i32; N]> {
    let mut face = [0; N];
    for index in &mut face {
        *index = br.read_i32()?;
    }
    Ok(face)
}

impl SoulsFile for Tri {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_start(br, MAGIC, 64)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let mut tri = Self { big_endian: read_start(br, MAGIC, 8)?, ..Self::default() };
        let vertex_count = br.read_i32()?;
        let triangle_count = count(br.read_i32()?)?;
        let quad_count = count(br.read_i32()?)?;
        let labelled_vertex_count = count(br.read_i32()?)?;
        let labelled_surface_point_count = count(br.read_i32()?)?;
        let uv_count = br.read_i32()?;
        tri.extension_flags = br.read_i32()?;
        let difference_morph_count = count(br.read_i32()?)?;
        let stat_morph_count = count(br.read_i32()?)?;
        tri.stat_morph_vertex_count = br.read_i32()?;
        br.assert_pattern(16, 0)?;

        let all_vertices = count(i64::from(vertex_count) + i64::from(tri.stat_morph_vertex_count))?;
        tri.vertices = read_list(br, all_vertices, |br| br.read_vector3())?;
        tri.triangles = read_list(br, triangle_count, read_face)?;
        tri.quads = read_list(br, quad_count, read_face)?;
        tri.labelled_vertices = read_list(br, labelled_vertex_count, |br| {
            Ok(LabelledVertex { vertex_index: br.read_i32()?, label: read_label(br)? })
        })?;
        tri.labelled_surface_points = read_list(br, labelled_surface_point_count, |br| {
            Ok(LabelledSurfacePoint {
                triangle_index: br.read_i32()?,
                barycentric: br.read_vector3()?,
                label: read_label(br)?,
            })
        })?;

        // Without the flag there can be a count too, which C# loses
        if tri.extension_flags & HAS_UVS != 0 {
            let per_face = uv_count > 0;
            let uv_count = if per_face { uv_count } else { vertex_count.max(0) };
            tri.uvs = read_list(br, count(uv_count)?, |br| br.read_vector2())?;
            if per_face {
                tri.uv_triangles = Some(read_list(br, triangle_count, read_face)?);
                tri.uv_quads = Some(read_list(br, quad_count, read_face)?);
            }
        }

        tri.difference_morphs = read_list(br, difference_morph_count, |br| {
            Ok(DifferenceMorph {
                label: read_label(br)?,
                scale: br.read_f32()?,
                deltas: br.read_i16s(product(&[vertex_count, 3])?)?,
            })
        })?;
        tri.stat_morphs = read_list(br, stat_morph_count, |br| {
            let label = read_label(br)?;
            let count = count(br.read_i32()?)?;
            Ok(StatMorph { label, vertex_indices: br.read_i32s(count)? })
        })?;
        Ok(tri)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        let vertex_count = self.mesh_vertex_count();
        let stored_vertex_count = i32::try_from(vertex_count);

        bw.write_ascii(MAGIC, false);
        bw.write_i32(stored_vertex_count.map_err(|_| Error::invalid_operation("The mesh has too many vertices."))?);
        bw.write_i32(len32(&self.triangles)?);
        bw.write_i32(len32(&self.quads)?);
        bw.write_i32(len32(&self.labelled_vertices)?);
        bw.write_i32(len32(&self.labelled_surface_points)?);
        bw.write_i32(if self.uv_triangles.is_some() { len32(&self.uvs)? } else { 0 });
        bw.write_i32(self.extension_flags);
        bw.write_i32(len32(&self.difference_morphs)?);
        bw.write_i32(len32(&self.stat_morphs)?);
        bw.write_i32(self.stat_morph_vertex_count);
        bw.write_pattern(16, 0);

        for &vertex in &self.vertices {
            bw.write_vector3(vertex);
        }
        bw.write_i32s(self.triangles.as_flattened());
        bw.write_i32s(self.quads.as_flattened());
        for vertex in &self.labelled_vertices {
            bw.write_i32(vertex.vertex_index);
            write_label(bw, &vertex.label, true)?;
        }
        for point in &self.labelled_surface_points {
            bw.write_i32(point.triangle_index);
            bw.write_vector3(point.barycentric);
            write_label(bw, &point.label, true)?;
        }

        if self.extension_flags & HAS_UVS != 0 {
            if self.uv_triangles.is_none() {
                check_length("Per-vertex UVs", vertex_count, &self.uvs)?;
            } else if self.uvs.is_empty() {
                // C# writes this, but a count of 0 means that every vertex has one
                return Err(Error::invalid_operation("The mesh has UV faces, but no UVs for them."));
            }
            for &uv in &self.uvs {
                bw.write_vector2(uv);
            }
            if let Some(triangles) = &self.uv_triangles {
                let quads = self.uv_quads.as_deref().unwrap_or_default();
                check_length("UV triangles", self.triangles.len() as i64, triangles)?;
                check_length("UV quads", self.quads.len() as i64, quads)?;
                bw.write_i32s(triangles.as_flattened());
                bw.write_i32s(quads.as_flattened());
            }
        }

        for morph in &self.difference_morphs {
            check_length(&format!("Deltas of morph {}", morph.label), vertex_count.saturating_mul(3), &morph.deltas)?;
            write_label(bw, &morph.label, true)?;
            bw.write_f32(morph.scale);
            bw.write_i16s(&morph.deltas);
        }
        for morph in &self.stat_morphs {
            write_label(bw, &morph.label, true)?;
            bw.write_i32(len32(&morph.vertex_indices)?);
            bw.write_i32s(&morph.vertex_indices);
        }
        Ok(())
    }
}
