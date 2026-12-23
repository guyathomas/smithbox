//! Models from Armored Core: For Answer to Demon's Souls and Another Century's Episode R. Extension: .flv, .flver

use super::{BufferLayout, Dummy, Flver, FlverMaterial, FlverMesh, FlverTexture, Node, Vertex, WriteQueue};
use crate::util::{assert_zeros, count, fill_position, get_text, item, len32, pos32, to_i32, write_text};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// 3D models from Armored Core: For Answer to Another Century's Episode R.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Flver0 {
    pub header: Header,
    pub dummies: Vec<Dummy>,
    /// Usually one per mesh.
    pub materials: Vec<Material>,
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
}

/// General metadata about a FLVER0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub big_endian: bool,
    /// Version of the format, which decides the features present.
    pub version: i32,
    pub bounding_box_min: Vector3,
    pub bounding_box_max: Vector3,
    /// The length of each vertex index in bits, 16 or 32.
    pub vertex_index_size: u8,
    /// Whether strings are UTF-16 or Shift JIS.
    pub unicode: bool,
    pub unk4a: u8,
    pub unk4b: u8,
    /// Possibly the primitive restart constant.
    pub unk4c: i32,
    pub unk5c: u8,
}

impl Default for Header {
    fn default() -> Self {
        Self {
            big_endian: false,
            version: 0,
            bounding_box_min: Vector3::default(),
            bounding_box_max: Vector3::default(),
            vertex_index_size: 0,
            unicode: true,
            unk4a: 0,
            unk4b: 0,
            unk4c: 0xFFFF,
            unk5c: 0,
        }
    }
}

/// Determines rendering properties of a mesh.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Material {
    /// Mostly non-functional but may include special flags.
    pub name: String,
    /// Name of an MTD file which configures the shader to use.
    pub mtd: String,
    pub textures: Vec<Texture>,
    /// How the vertices of the meshes using this material may be stored.
    pub layouts: Vec<BufferLayout>,
}

/// A single texture map used by a material.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Texture {
    /// Matches a parameter of the material file. Older models have none.
    pub param_name: Option<String>,
    /// Only the file name without its extension is used.
    pub path: String,
}

/// An individual chunk of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    /// If 1, the mesh is in bind pose and skinned with the bone indices and weights of its vertices. If 0, each vertex
    /// is transformed by the single node in its `normal_w`. One known mesh has 2.
    pub dynamic: u8,
    pub material_index: u8,
    /// Whether triangles can be seen through from behind.
    pub cull_backfaces: bool,
    /// Whether vertices are defined as a triangle strip or individual triangles.
    pub triangle_strip: bool,
    /// Index of the node representing this mesh.
    pub node_index: i16,
    /// Bones which may be used by vertices in this mesh; -1 where unused.
    pub bone_indices: [i16; Mesh::MAX_BONE_COUNT],
    pub indices: Vec<i32>,
    pub vertices: Vec<Vertex>,
    /// Index in the layouts of the mesh's material.
    pub layout_index: i32,
}

impl Default for Mesh {
    fn default() -> Self {
        Self {
            dynamic: 0,
            material_index: 0,
            cull_backfaces: true,
            triangle_strip: false,
            node_index: 0,
            bone_indices: [-1; Self::MAX_BONE_COUNT],
            indices: Vec::new(),
            vertices: Vec::new(),
            layout_index: 0,
        }
    }
}

// 10002, 10003 - Another Century's Episode R
const VERSIONS: [i32; 10] = [0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x10002, 0x10003];

/// Some big-endian models have little-endian offsets and counts, which show by being far too large.
fn is_reversed(br: &Reader, value: i32) -> bool {
    value < 0 || i64::from(value) > br.length()
}

fn read_reversible(br: &mut Reader) -> Result<i32> {
    let value = br.read_i32()?;
    Ok(if is_reversed(br, value) { value.swap_bytes() } else { value })
}

/// Reads a pair of which both are reversed if either looks it.
fn read_reversible_pair(br: &mut Reader) -> Result<(i32, i32)> {
    let (a, b) = (br.read_i32()?, br.read_i32()?);
    Ok(if is_reversed(br, a) || is_reversed(br, b) { (a.swap_bytes(), b.swap_bytes()) } else { (a, b) })
}

/// Versions up to 0x10 have neither a layout header nor vertex buffer lists. A material with more than one layout needs
/// the former all the same, and a mesh with another layout than the first the latter, and the read supports it.
fn has_lists(version: i32) -> bool {
    version > 0x10
}

/// The divisor of integer UVs. Big-endian (PS3 Demon's Souls) models have 1024 at every version: with 2048 for version
/// 0x12 and up, the UVs of over 1200 of them only cover half of their textures.
fn uv_factor(big_endian: bool) -> f32 {
    if big_endian {
        1024.0
    } else {
        2048.0
    }
}

impl SoulsFile for Flver0 {
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() < 0xC {
            return Ok(false);
        }
        let magic = br.read_ascii_len(6)?;
        br.big_endian = br.read_ascii_len(2)? == "B\0";
        Ok(magic == "FLVER\0" && (0..0x20000).contains(&br.read_i32()?))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["FLVER\0"])?;
        let mut header = Header { big_endian: br.assert_ascii(&["L\0", "B\0"])? == "B\0", ..Header::default() };
        br.big_endian = header.big_endian;
        header.version = br.assert_i32(&VERSIONS)?;

        let data_offset = br.read_i32()?;
        br.read_i32()?; // Data length
        let dummy_count = count(br.read_i32()?)?;
        let material_count = count(br.read_i32()?)?;
        let bone_count = count(br.read_i32()?)?;
        let mesh_count = count(br.read_i32()?)?;
        br.read_i32()?; // Vertex buffer count
        header.bounding_box_min = br.read_vector3()?;
        header.bounding_box_max = br.read_vector3()?;
        br.read_i32()?; // Face count not including motion blur meshes or degenerate faces
        br.read_i32()?; // Total face count
        header.vertex_index_size = br.assert_u8(&[16, 32])?;
        // Without asserts as well: the indices would be lost
        if !matches!(header.vertex_index_size, 16 | 32) {
            return Err(Error::invalid_data(format!("Unknown vertex index size: {}", header.vertex_index_size)));
        }
        header.unicode = br.read_bool()?;
        header.unk4a = br.read_u8()?;
        header.unk4b = br.read_u8()?;
        header.unk4c = br.read_i32()?;
        assert_zeros(br, 3)?;
        header.unk5c = br.read_u8()?;
        for _ in 0..3 {
            br.assert_u8(&[0])?;
        }
        br.assert_pattern(0x20, 0)?;

        let dummies = (0..dummy_count).map(|_| Dummy::read(br, header.version)).collect::<Result<_>>()?;
        let materials = (0..material_count).map(|_| Material::read(br, header.unicode)).collect::<Result<Vec<_>>>()?;
        let nodes = (0..bone_count).map(|_| Node::read(br, header.unicode)).collect::<Result<_>>()?;
        let meshes = (0..mesh_count)
            .map(|_| Mesh::read(br, data_offset, header.vertex_index_size, header.version, &materials))
            .collect::<Result<_>>()?;
        Ok(Self { header, dummies, materials, nodes, meshes })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let header = &self.header;
        bw.big_endian = header.big_endian;
        bw.write_ascii("FLVER\0", false);
        bw.write_ascii(if header.big_endian { "B\0" } else { "L\0" }, false);
        bw.write_i32(header.version);

        bw.reserve_i32("DataOffset")?;
        bw.reserve_i32("DataSize")?;
        bw.write_i32(len32(&self.dummies)?);
        bw.write_i32(len32(&self.materials)?);
        bw.write_i32(len32(&self.nodes)?);
        bw.write_i32(len32(&self.meshes)?);
        bw.write_i32(len32(&self.meshes)?); // Vertex buffer count; there is only ever one per mesh
        bw.write_vector3(header.bounding_box_min);
        bw.write_vector3(header.bounding_box_max);

        // Face counts, as every Demon's Souls model has them: the first is strip faces without degenerate or restart
        // triangles; the second is indices - 2 per mesh before 0x15 and strip faces with degenerates from 0x15
        let face_count = |include_degenerate: bool| -> i64 {
            self.meshes.iter().map(|m| m.face_count(header.version, include_degenerate) as i64).sum()
        };
        let total_face_count = if header.version >= 0x15 {
            face_count(true)
        } else {
            self.meshes.iter().map(|m| (m.indices.len() as i64 - 2).max(0)).sum()
        };
        bw.write_i32(to_i32(face_count(false))?);
        bw.write_i32(to_i32(total_face_count)?);

        // Keep the header's index size unless an index no longer fits in 16 bits
        let is_long = header.vertex_index_size == 32 || self.meshes.iter().any(Mesh::has_long_indices);
        let vertex_index_size: u8 = if is_long { 32 } else { 16 };

        bw.write_u8(vertex_index_size);
        bw.write_bool(header.unicode);
        bw.write_u8(header.unk4a);
        bw.write_u8(header.unk4b);
        bw.write_i32(header.unk4c);
        bw.write_i32s(&[0, 0, 0]);
        bw.write_bytes(&[header.unk5c, 0, 0, 0]);
        bw.write_pattern(0x20, 0);

        for dummy in &self.dummies {
            dummy.write(bw, header.version);
        }
        for (i, material) in self.materials.iter().enumerate() {
            material.write(bw, i)?;
        }
        for (i, node) in self.nodes.iter().enumerate() {
            node.write(bw, i)?;
        }
        for (i, mesh) in self.meshes.iter().enumerate() {
            mesh.write(bw, mesh.layout(&self.materials)?, header.version, vertex_index_size, i)?;
        }
        for (i, material) in self.materials.iter().enumerate() {
            material.write_sub_structs(bw, header.unicode, i, header.version)?;
        }
        for (i, node) in self.nodes.iter().enumerate() {
            node.write_strings(bw, header.unicode, i)?;
        }
        for (i, mesh) in self.meshes.iter().enumerate() {
            mesh.write_vertex_buffer_header(bw, mesh.layout(&self.materials)?, header.version, i)?;
        }

        bw.pad(0x20)?;
        let data_offset = pos32(bw)?;
        bw.fill_i32("DataOffset", data_offset)?;
        for (i, mesh) in self.meshes.iter().enumerate() {
            let position = pos32(bw)? - data_offset;
            bw.fill_i32(format!("VertexIndicesOffset{i}"), position)?;
            if is_long {
                bw.write_i32s(&mesh.indices);
            } else {
                mesh.indices.iter().for_each(|&index| bw.write_u16(index as u16));
            }
            bw.pad(0x20)?;

            let position = pos32(bw)? - data_offset;
            bw.fill_i32(format!("VertexBufferOffset{i}"), position)?;
            if mesh.has_vertex_buffer_list(header.version) {
                bw.fill_i32(format!("VertexBufferOffset{i}_0"), position)?;
            }
            let layout = mesh.layout(&self.materials)?;
            for vertex in &mesh.vertices {
                vertex.write(bw, &layout.0, uv_factor(bw.big_endian), &mut WriteQueue::default())?;
            }
            bw.pad(0x20)?;
        }

        let data_size = pos32(bw)? - data_offset;
        bw.fill_i32("DataSize", data_size)
    }
}

impl Flver for Flver0 {
    fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    fn dummies(&self) -> &[Dummy] {
        &self.dummies
    }

    fn materials(&self) -> Vec<&dyn FlverMaterial> {
        self.materials.iter().map(|m| m as _).collect()
    }

    fn meshes(&self) -> Vec<&dyn FlverMesh> {
        self.meshes.iter().map(|m| m as _).collect()
    }

    fn is_speedtree(&self) -> bool {
        false
    }
}

impl Material {
    fn read(br: &mut Reader, unicode: bool) -> Result<Self> {
        let name_offset = br.read_i32()?;
        let mtd_offset = br.read_i32()?;
        let textures_offset = br.read_i32()?;
        let layouts_offset = br.read_i32()?;
        br.read_i32()?; // Data length from name offset to end of buffer layouts
        let layout_header_offset = read_reversible(br)?;
        assert_zeros(br, 2)?;

        let name = get_text(br, unicode, name_offset)?;
        let mtd = get_text(br, unicode, mtd_offset)?;
        let textures = br.at(textures_offset.into(), |br| {
            let texture_count = br.read_u8()?;
            for _ in 0..3 {
                br.assert_u8(&[0])?;
            }
            assert_zeros(br, 3)?;
            (0..texture_count).map(|_| Texture::read(br, unicode)).collect()
        })?;

        let layouts = if layout_header_offset != 0 {
            br.at(layout_header_offset.into(), |br| {
                let layout_count = count(read_reversible(br)?)?;
                let offsets_offset = to_i32(br.position() + 0xC)?;
                br.assert_i32(&[offsets_offset, offsets_offset.swap_bytes()])?;
                assert_zeros(br, 2)?;
                let read = |_| {
                    let layout_offset = read_reversible(br)?;
                    br.at(layout_offset.into(), read_layout)
                };
                (0..layout_count).map(read).collect()
            })?
        } else {
            vec![br.at(layouts_offset.into(), read_layout)?]
        };
        Ok(Self { name, mtd, textures, layouts })
    }

    fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.reserve_i32(format!("MaterialName{index}"))?;
        bw.reserve_i32(format!("MaterialMTD{index}"))?;
        bw.reserve_i32(format!("TextureOffset{index}"))?;
        bw.reserve_i32(format!("LayoutsOffset{index}"))?;
        bw.reserve_i32(format!("MatOffsetDataLength{index}"))?;
        bw.reserve_i32(format!("LayoutHeaderOffset{index}"))?;
        bw.write_i32s(&[0, 0]);
        Ok(())
    }

    fn write_sub_structs(&self, bw: &mut Writer, unicode: bool, index: usize, version: i32) -> Result<()> {
        let name_offset = pos32(bw)?;
        fill_position(bw, format!("MaterialName{index}"))?;
        write_text(bw, unicode, &self.name);
        fill_position(bw, format!("MaterialMTD{index}"))?;
        write_text(bw, unicode, &self.mtd);

        fill_position(bw, format!("TextureOffset{index}"))?;
        let texture_count = u8::try_from(self.textures.len())
            .map_err(|_| Error::invalid_operation("A FLVER0 material can't have more than 255 textures"))?;
        bw.write_bytes(&[texture_count, 0, 0, 0]);
        bw.write_i32s(&[0, 0, 0]);
        for i in 0..self.textures.len() {
            bw.reserve_i32(format!("Path_Offset{index}_{i}"))?;
            bw.reserve_i32(format!("Type_Offset{index}_{i}"))?;
            bw.write_i32s(&[0, 0]);
        }
        for (i, texture) in self.textures.iter().enumerate() {
            fill_position(bw, format!("Path_Offset{index}_{i}"))?;
            write_text(bw, unicode, &texture.path);
            if let Some(param_name) = &texture.param_name {
                fill_position(bw, format!("Type_Offset{index}_{i}"))?;
                write_text(bw, unicode, param_name);
            } else {
                bw.fill_i32(format!("Type_Offset{index}_{i}"), 0)?;
            }
        }

        if has_lists(version) || self.layouts.len() > 1 {
            fill_position(bw, format!("LayoutHeaderOffset{index}"))?;
            bw.write_i32(len32(&self.layouts)?);
            bw.write_i32(pos32(bw)? + 0xC);
            bw.write_i32s(&[0, 0]);
            for i in 0..self.layouts.len() {
                bw.reserve_i32(format!("LayoutOffset_{index}_{i}"))?;
            }
            fill_position(bw, format!("LayoutsOffset{index}"))?;
            for (i, layout) in self.layouts.iter().enumerate() {
                fill_position(bw, format!("LayoutOffset_{index}_{i}"))?;
                write_layout(bw, layout);
            }
        } else {
            bw.fill_i32(format!("LayoutHeaderOffset{index}"), 0)?;
            fill_position(bw, format!("LayoutsOffset{index}"))?;
            write_layout(bw, self.layouts.first().unwrap_or(&BufferLayout::default()));
        }
        let length = pos32(bw)? - name_offset;
        bw.fill_i32(format!("MatOffsetDataLength{index}"), length)
    }
}

fn read_layout(br: &mut Reader) -> Result<BufferLayout> {
    let member_count = count(br.read_i16()?.into())?;
    let struct_size = br.read_i16()?;
    assert_zeros(br, 3)?;
    let layout = BufferLayout::read_members(br, member_count, false)?;
    if layout.size() != i32::from(struct_size) {
        return Err(Error::invalid_data("Mismatched buffer layout size."));
    }
    Ok(layout)
}

fn write_layout(bw: &mut Writer, layout: &BufferLayout) {
    bw.write_u16(layout.0.len() as u16);
    bw.write_u16(layout.size() as u16);
    bw.write_i32s(&[0, 0, 0]);
    layout.write_members(bw, false);
}

impl FlverMaterial for Material {
    fn name(&self) -> &str {
        &self.name
    }

    fn mtd(&self) -> &str {
        &self.mtd
    }

    fn textures(&self) -> Vec<FlverTexture<'_>> {
        self.textures.iter().map(|t| FlverTexture { param_name: t.param_name.as_deref(), path: &t.path }).collect()
    }
}

impl Texture {
    fn read(br: &mut Reader, unicode: bool) -> Result<Self> {
        let path_offset = br.read_i32()?;
        let type_offset = br.read_i32()?;
        assert_zeros(br, 2)?;
        Ok(Self {
            path: get_text(br, unicode, path_offset)?,
            param_name: if type_offset > 0 { Some(get_text(br, unicode, type_offset)?) } else { None },
        })
    }
}

/// Where a mesh's vertices are and how they are stored.
struct VertexBuffer {
    layout_index: i32,
    buffer_length: i32,
    buffer_offset: i32,
}

impl VertexBuffer {
    fn read(br: &mut Reader) -> Result<Self> {
        let layout_index = br.read_i32()?;
        let (buffer_length, buffer_offset) = read_reversible_pair(br)?;
        assert_zeros(br, 1)?;
        Ok(Self { layout_index, buffer_length, buffer_offset })
    }

    fn read_list(br: &mut Reader, offset: i32) -> Result<Vec<Self>> {
        br.at(offset.into(), |br| {
            let (buffer_count, buffers_offset) = read_reversible_pair(br)?;
            assert_zeros(br, 2)?;
            let buffer_count = count(buffer_count)?;
            br.at(buffers_offset.into(), |br| (0..buffer_count).map(|_| Self::read(br)).collect())
        })
    }
}

impl Mesh {
    pub const MAX_BONE_COUNT: usize = 28;

    fn read(
        br: &mut Reader,
        data_offset: i32,
        vertex_index_size: u8,
        version: i32,
        materials: &[Material],
    ) -> Result<Self> {
        let mut mesh = Self {
            dynamic: br.read_u8()?,
            material_index: br.read_u8()?,
            cull_backfaces: br.read_bool()?,
            triangle_strip: br.read_bool()?,
            ..Self::default()
        };
        let vertex_index_count = count(br.read_i32()?)?;
        let vertex_count = br.read_i32()?;
        mesh.node_index = br.read_i16()?;
        for index in &mut mesh.bone_indices {
            *index = br.read_i16()?;
        }

        let used_bone_count = br.read_i16()?;
        if version >= 0x10002 {
            let used = usize::try_from(used_bone_count).ok().filter(|&c| c <= Self::MAX_BONE_COUNT);
            let is_valid = used.is_some_and(|used| {
                mesh.bone_indices[..used].iter().all(|&i| i >= 0) && mesh.bone_indices[used..].iter().all(|&i| i < 0)
            });
            if !is_valid {
                return Err(Error::invalid_data(format!(
                    "The used bone count {used_bone_count} doesn't go with the bone indices"
                )));
            }
        }
        // In older versions the count is mostly but not always 0. SoulsFormats drops it and writes 0

        br.read_i32()?; // Vertex indices length
        let vertex_indices_offset = br.read_i32()?;
        let buffer_length = br.read_i32()?;
        let buffer_offset = br.read_i32()?;
        let (list_offset1, list_offset2) = read_reversible_pair(br)?;
        assert_zeros(br, 1)?;

        let indices_offset = i64::from(data_offset) + i64::from(vertex_indices_offset);
        mesh.indices = if vertex_index_size == 32 {
            br.get_i32s(indices_offset, vertex_index_count)?
        } else {
            br.get_u16s(indices_offset, vertex_index_count)?.into_iter().map(i32::from).collect()
        };

        // Old models (up to version 0x10) have no lists; for example DeS o9993
        let buffer = if list_offset1 == 0 {
            VertexBuffer { layout_index: 0, buffer_length, buffer_offset }
        } else {
            let mut buffers = VertexBuffer::read_list(br, list_offset1)?.into_iter();
            let first = buffers.next().ok_or_else(|| {
                Error::unsupported("First vertex buffer list is expected to contain at least 1 buffer.")
            })?;
            if buffers.any(|b| b.buffer_length != 0) {
                return Err(Error::unsupported(
                    "Vertex buffers after the first one in the first buffer list are expected to be empty.",
                ));
            }
            first
        };
        if list_offset2 != 0 && !VertexBuffer::read_list(br, list_offset2)?.is_empty() {
            return Err(Error::unsupported("Second vertex buffer list is expected to contain exactly 0 buffers."));
        }

        mesh.layout_index = buffer.layout_index;
        let layout = mesh.layout(materials)?;
        // Every vertex takes up some bytes, except those of an empty layout
        if i64::from(vertex_count) > br.length() {
            return Err(Error::invalid_data(format!("The file is too short for {vertex_count} vertices")));
        }
        let uv_factor = uv_factor(br.big_endian);
        let mut vertices = vec![Vertex::default(); count(vertex_count)?];
        br.at(i64::from(data_offset) + i64::from(buffer.buffer_offset), |br| {
            vertices.iter_mut().try_for_each(|v| v.read(br, &layout.0, uv_factor))
        })?;
        mesh.vertices = vertices;
        Ok(mesh)
    }

    fn write(
        &self,
        bw: &mut Writer,
        layout: &BufferLayout,
        version: i32,
        vertex_index_size: u8,
        index: usize,
    ) -> Result<()> {
        bw.write_u8(self.dynamic);
        bw.write_u8(self.material_index);
        bw.write_bool(self.cull_backfaces);
        bw.write_bool(self.triangle_strip);
        bw.write_i32(len32(&self.indices)?);
        bw.write_i32(len32(&self.vertices)?);
        bw.write_i16(self.node_index);
        bw.write_i16s(&self.bone_indices);
        let used_bone_count = self.bone_indices.iter().take_while(|&&i| i != -1).count();
        bw.write_i16(if version >= 0x10002 { used_bone_count as i16 } else { 0 });
        bw.write_i32(to_i32(self.indices.len() as i64 * i64::from(vertex_index_size / 8))?);
        bw.reserve_i32(format!("VertexIndicesOffset{index}"))?;
        bw.write_i32(self.buffer_length(layout)?);
        bw.reserve_i32(format!("VertexBufferOffset{index}"))?;
        bw.reserve_i32(format!("VertexBufferListOffset{index}"))?;
        bw.write_i32s(&[0, 0]); // There is never a second vertex buffer list
        Ok(())
    }

    fn write_vertex_buffer_header(
        &self,
        bw: &mut Writer,
        layout: &BufferLayout,
        version: i32,
        index: usize,
    ) -> Result<()> {
        if !self.has_vertex_buffer_list(version) {
            return bw.fill_i32(format!("VertexBufferListOffset{index}"), 0);
        }
        fill_position(bw, format!("VertexBufferListOffset{index}"))?;
        bw.write_i32(1);
        bw.write_i32(pos32(bw)? + 0xC);
        bw.write_i32s(&[0, 0]);

        bw.write_i32(self.layout_index);
        bw.write_i32(self.buffer_length(layout)?);
        bw.reserve_i32(format!("VertexBufferOffset{index}_0"))?;
        bw.write_i32(0);
        Ok(())
    }

    fn has_vertex_buffer_list(&self, version: i32) -> bool {
        has_lists(version) || self.layout_index != 0
    }

    fn buffer_length(&self, layout: &BufferLayout) -> Result<i32> {
        to_i32(i64::from(layout.size()) * self.vertices.len() as i64)
    }

    /// The layout of the mesh's vertices, from its material.
    pub fn layout<'a>(&self, materials: &'a [Material]) -> Result<&'a BufferLayout> {
        let material = item(materials, self.material_index.into(), "Material")?;
        item(&material.layouts, self.layout_index, "Buffer layout")
    }

    /// Whether an index doesn't fit in 16 bits.
    pub fn has_long_indices(&self) -> bool {
        self.indices.iter().any(|&i| i > 0xFFFF)
    }

    /// Before version 0x15, every mesh is a triangle strip, whatever it says.
    fn is_triangle_list(&self, version: i32) -> bool {
        version >= 0x15 && !self.triangle_strip
    }

    /// Counts the mesh's triangles as the header has them.
    pub fn face_count(&self, version: i32, include_degenerate_faces: bool) -> usize {
        if self.is_triangle_list(version) {
            return self.indices.len() / 3;
        }
        let faces = self.indices.windows(3).filter(|f| !f.contains(&0xFFFF));
        faces.filter(|f| include_degenerate_faces || !is_degenerate(f)).count()
    }

    /// The indices as a list of triangles.
    ///
    /// Some models don't restart their triangle strips in the same direction every time. `check_flip` finds the
    /// direction of each from the vertex normals, which goes wrong in some Armored Core: For Answer maps.
    pub fn triangulate(&self, version: i32, include_degenerate_faces: bool, check_flip: bool) -> Result<Vec<i32>> {
        if self.is_triangle_list(version) {
            return Ok(self.indices.clone());
        }
        let mut triangles = Vec::new();
        let mut restarted = false;
        let mut flip = false;
        for face in self.indices.windows(3) {
            if face.contains(&0xFFFF) {
                restarted = true;
                flip = false;
                continue;
            }
            if include_degenerate_faces || !is_degenerate(face) {
                if check_flip && restarted {
                    flip = self.faces_along_normals(face)?;
                    restarted = false;
                }
                triangles.extend(if flip { [face[2], face[1], face[0]] } else { [face[0], face[1], face[2]] });
            }
            flip = !flip;
        }
        Ok(triangles)
    }

    /// Whether the face's own normal points the same way as its vertices' normals.
    fn faces_along_normals(&self, face: &[i32]) -> Result<bool> {
        let vertex = |i: usize| item(&self.vertices, face[i], "Vertex");
        let (v1, v2, v3) = (vertex(0)?, vertex(1)?, vertex(2)?);
        let add = |a: Vector3, b: Vector3| Vector3::new(a.x + b.x, a.y + b.y, a.z + b.z);
        let subtract = |a: Vector3, b: Vector3| Vector3::new(a.x - b.x, a.y - b.y, a.z - b.z);
        let dot = |a: Vector3, b: Vector3| a.x * b.x + a.y * b.y + a.z * b.z;
        let sum = add(add(v1.normal, v2.normal), v3.normal);
        let (a, b) = (subtract(v2.position, v1.position), subtract(v3.position, v1.position));
        let cross = Vector3::new(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
        // The angle's sign is all that matters. Without a direction (a length of zero) C# gets NaN, which isn't >= 0
        let has_direction = dot(sum, sum) > 0.0 && dot(cross, cross) > 0.0;
        Ok(has_direction && dot(cross, sum) >= 0.0)
    }
}

fn is_degenerate(face: &[i32]) -> bool {
    face[0] == face[1] || face[0] == face[2] || face[1] == face[2]
}

impl FlverMesh for Mesh {
    fn dynamic(&self) -> u8 {
        self.dynamic
    }

    fn material_index(&self) -> i32 {
        self.material_index.into()
    }

    fn node_index(&self) -> i32 {
        self.node_index.into()
    }

    fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }
}
