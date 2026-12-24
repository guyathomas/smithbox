use super::from_model::FULL_ALPHA;
use super::indices::IndexList;
use super::vertex::{channel, pack_uv, sign, PackedVertex, SpeedTreeVertex};
use super::{
    can_be_animation_column, is_tex_coord4, needs_of, node_transforms, tex_coord_slot, uv_scale, GeometryOptions,
    MeshNeeds, ModelGeometry, Parts, VertexFormat,
};
use half::f16;
use sb_assets::flver::flver2::{BufferEntry, MeshIndices, Tables};
use sb_assets::flver::{LayoutMember, LayoutSemantic, LayoutType};
use sb_io::{Error, Reader, Result, Vector2, Vector3, Vector4};
use wgpu::IndexFormat;

/// A model file since Dark Souls, whose vertices are read right into what the graphics card gets
pub struct ModelFile<'a> {
    pub tables: Tables,
    data: &'a [u8],
}

impl<'a> ModelFile<'a> {
    /// Reads all but the vertices and indices. The file must not be compressed.
    pub fn open(data: &'a [u8]) -> Result<Self> {
        Ok(Self { tables: Tables::read(&mut Reader::new(false, data))?, data })
    }

    fn reader(&self, data: &'a [u8]) -> Reader<'a> {
        Reader::new(self.tables.header.big_endian, data)
    }

    /// The buffers of a mesh and the members of their layouts that are in the file
    fn buffers(&self, mesh: &MeshIndices) -> Result<Vec<Buffer<'_>>> {
        let find = |&index: &i32| {
            let entry = item(&self.tables.vertex_buffers, index, "vertex buffer")?;
            let layout = item(&self.tables.buffer_layouts, entry.buffer.layout_index, "buffer layout")?;
            Ok(Buffer { entry, members: layout.0.iter().filter(|member| member.is_stored()).collect() })
        };
        mesh.vertex_buffers.iter().map(find).collect()
    }

    /// See [`fading_materials`](super::fading_materials)
    pub fn fading_materials(&self) -> Result<Vec<bool>> {
        let mut fading = vec![false; self.tables.materials.len()];
        for (mesh, indices) in &self.tables.meshes {
            let Some(fades) = usize::try_from(mesh.material_index).ok().and_then(|i| fading.get_mut(i)) else {
                continue;
            };
            for buffer in self.buffers(indices)? {
                *fades = *fades || self.has_fading_alpha(&buffer)?;
            }
        }
        Ok(fading)
    }

    fn has_fading_alpha(&self, buffer: &Buffer) -> Result<bool> {
        let color = buffer.color_index();
        let is_color = |m: &&LayoutMember| m.semantic == LayoutSemantic::VertexColor && m.index == color;
        let Some(place) = buffer.members.iter().position(is_color) else { return Ok(false) };
        let start: i32 = buffer.members[..place].iter().map(|m| m.size()).sum();
        let is_float = match buffer.members[place].r#type {
            LayoutType::Float4 => true,
            kind if is_four_bytes(kind) => false,
            _ => return Ok(false),
        };
        if buffer.entry.buffer.edge_compressed || buffer.entry.vertex_size <= 0 {
            return Ok(false);
        }

        let mut br = self.reader(self.data);
        let alpha = i64::from(start) + if is_float { 12 } else { 3 };
        let (mut low, mut high) = (false, false);
        for vertex in 0..i64::from(buffer.entry.vertex_count) {
            let place = buffer.entry.data_offset + vertex * i64::from(buffer.entry.vertex_size) + alpha;
            let is_low = if is_float { br.at(place, Reader::read_f32)? < FULL_ALPHA } else { br.get_u8(place)? < 255 };
            low |= is_low;
            high |= !is_low;
            if low && high {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Makes the meshes. `needs` has what each of the materials needs.
    pub fn geometry(&self, needs: &[MeshNeeds], options: GeometryOptions) -> Result<ModelGeometry> {
        let tables = &self.tables;
        let is_speed_tree = options.has_speed_tree_vertices && tables.is_speedtree();
        let mut geometry = ModelGeometry::new(node_transforms(&tables.nodes));

        for (mesh, places) in &tables.meshes {
            let needs = needs_of(needs, mesh.material_index)?;
            let buffers = self.buffers(places)?;
            let vertex_count = buffers.first().map_or(0, |b| b.entry.vertex_count);
            let vertex_count = usize::try_from(vertex_count)
                .map_err(|_| Error::invalid_data(format!("A mesh has {vertex_count} vertices")))?;
            for buffer in &buffers {
                buffer.check_length(vertex_count, self.data.len())?;
            }

            let mut fill = Fill {
                needs,
                uv_scale: uv_scale(tables.header.version),
                bone_indices: &mesh.bone_indices,
                animation_column: buffers.iter().filter_map(|buffer| buffer.animation_column(needs)).max(),
                has_node_in_normal: false,
                uv_sets_filled: 0,
                uv_sets_seen: 0,
            };
            let mut vertices = vec![fill.empty_vertex(); vertex_count];
            for buffer in &buffers {
                fill.has_node_in_normal |= buffer.members.iter().any(|m| {
                    m.semantic == LayoutSemantic::Normal
                        && matches!(m.r#type, LayoutType::Color | LayoutType::UByte4 | LayoutType::Byte4E)
                });
                let mut br = self.reader(self.data);
                br.at(buffer.entry.data_offset, |br| {
                    if is_speed_tree {
                        fill.speed_tree(br, buffer, &mut vertices)
                    } else {
                        fill.buffer(br, buffer, &mut vertices)
                    }
                })?;
            }

            let mut face_sets = Vec::new();
            for &index in &places.face_sets {
                let face_set = item(&tables.face_sets, index, "face set")?;
                // The levels of a SpeedTree model are whole meshes, which would be drawn over each other
                if (options.all_face_sets && !is_speed_tree) || IndexList::is_full_detail(face_set.flags) {
                    face_sets.push(face_set);
                }
            }
            let is_long = (tables.header.version > 0x20005 && vertex_count > 0xFFFF)
                || face_sets.iter().any(|face_set| face_set.index_size == 32);
            let mut indices = IndexList::new(if is_long { IndexFormat::Uint32 } else { IndexFormat::Uint16 });
            for face_set in face_sets {
                let list = face_set.read_indices(&mut self.reader(self.data))?;
                let has_short_restart = face_set.index_size == 16;
                indices.add(face_set.flags, face_set.triangle_strip, face_set.cull_backfaces, &list, has_short_restart);
            }

            let has_node_in_normal = fill.has_node_in_normal;
            let is_static = !mesh.use_bone_weights;
            let parts = Parts { needs, vertices, indices, is_static, has_node_in_normal, node: mesh.node_index };
            let (mesh, detail) = parts.build(&geometry.nodes);
            geometry.add(mesh, detail);
        }
        Ok(geometry)
    }
}

fn item<'a, T>(list: &'a [T], index: i32, what: &str) -> Result<&'a T> {
    let found = usize::try_from(index).ok().and_then(|i| list.get(i));
    found.ok_or_else(|| Error::invalid_data(format!("The model has no {what} {index}")))
}

fn is_four_bytes(kind: LayoutType) -> bool {
    use LayoutType::{Byte4, Byte4E, Byte4Norm, Color, UByte4, UByte4Norm};
    matches!(kind, Color | UByte4 | UByte4Norm | Byte4 | Byte4Norm | Byte4E)
}

struct Buffer<'a> {
    entry: &'a BufferEntry,
    members: Vec<&'a LayoutMember>,
}

impl Buffer<'_> {
    /// Which of its vertex colors is taken: the lowest. Map pieces of Dark Souls 3 have only the second.
    fn color_index(&self) -> i32 {
        let colors = self.members.iter().filter(|m| m.semantic == LayoutSemantic::VertexColor);
        colors.map(|m| m.index).min().unwrap_or(0)
    }

    fn animation_column(&self, needs: &MeshNeeds) -> Option<i32> {
        let members = self.members.iter().filter(|m| needs.has_animation_column && can_be_animation_column(m));
        members.map(|m| m.index).max()
    }

    /// Fails if the file ends before the last vertex, before the vertices take up memory
    fn check_length(&self, vertex_count: usize, file_length: usize) -> Result<()> {
        let is_edge_data = self.members.iter().any(|m| m.r#type == LayoutType::EdgeCompressed);
        let size = self.members.iter().map(|m| m.size() as u64).sum::<u64>().max(1);
        let rest = (file_length as i64 - self.entry.data_offset).max(0) as u64;
        if !is_edge_data && vertex_count as u64 * size > rest {
            return Err(Error::invalid_data(format!("The file ends before the last of {vertex_count} vertices")));
        }
        Ok(())
    }
}

/// Reads the vertices of one mesh, which can be split across buffers
struct Fill<'a> {
    needs: &'a MeshNeeds,
    uv_scale: f32,
    bone_indices: &'a [i32],
    /// The index of the TEXCOORD that has it
    animation_column: Option<i32>,
    has_node_in_normal: bool,
    /// How many UV sets the buffers before this one put into the first two slots
    uv_sets_filled: usize,
    /// How many they have
    uv_sets_seen: usize,
}

impl Fill<'_> {
    fn has_color(&self) -> bool {
        self.needs.format != VertexFormat::Standard || self.needs.reads_vertex_color
    }

    fn empty_vertex(&self) -> PackedVertex {
        let is_white = self.needs.format == VertexFormat::Standard && self.needs.reads_vertex_color;
        PackedVertex { color: if is_white { PackedVertex::WHITE } else { [0; 4] }, ..PackedVertex::EMPTY }
    }

    fn buffer(&mut self, br: &mut Reader, buffer: &Buffer, vertices: &mut [PackedVertex]) -> Result<()> {
        let color_index = buffer.color_index();
        let (filled, seen) = (self.uv_sets_filled, self.uv_sets_seen);
        for vertex in vertices {
            (self.uv_sets_filled, self.uv_sets_seen) = (filled, seen);
            self.vertex(br, &buffer.members, color_index, vertex)?;
        }
        Ok(())
    }

    fn vertex(
        &mut self,
        br: &mut Reader,
        members: &[&LayoutMember],
        color_index: i32,
        vertex: &mut PackedVertex,
    ) -> Result<()> {
        let format = self.needs.format;
        let mut column = None;
        for member in members {
            let kind = member.r#type;
            match member.semantic {
                // Edge-compressed positions are a second copy
                LayoutSemantic::Position if kind == LayoutType::EdgeCompressed => {}
                LayoutSemantic::Position => vertex.position = read_position(br, kind)?,
                LayoutSemantic::Normal => {
                    let (normal, w) = read_normal(br, kind)?;
                    // The number is a place in the mesh's list, and the shaders want the node itself
                    let node = usize::try_from(w).ok().and_then(|w| self.bone_indices.get(w));
                    vertex.set_normal(normal, node.copied().filter(|_| self.has_node_in_normal).unwrap_or(w));
                }
                LayoutSemantic::UV if format == VertexFormat::Standard && member.index == 0 => {
                    vertex.uvs[0] = self.read_uv(br, kind)?.0;
                }
                LayoutSemantic::UV if format == VertexFormat::Uv2 => self.fill_uv(br, kind, vertex)?,
                LayoutSemantic::UV if format == VertexFormat::Uv3 => self.fill_three_uvs(br, kind, vertex)?,
                LayoutSemantic::UV if format == VertexFormat::Deform => {
                    let slot = tex_coord_slot(member, self.needs.blend_tex_coords);
                    if self.needs.is_laser && is_tex_coord4(member) {
                        vertex.set_swelling(read_bytes(br)?);
                    } else if can_be_animation_column(member) && self.animation_column == Some(member.index) {
                        let bytes = read_bytes(br)?;
                        if let Some(slot) = slot {
                            vertex.set_tex_coord(slot, bytes);
                        }
                        column = Some(bytes);
                    } else if slot.is_some() && kind == LayoutType::Half4 {
                        vertex.half_tex_coord = [br.read_u16()?, br.read_u16()?, br.read_u16()?, br.read_u16()?];
                    } else if let Some(slot) = slot {
                        vertex.set_tex_coord(slot, read_bytes(br)?);
                    } else {
                        self.fill_uv(br, kind, vertex)?;
                    }
                }
                LayoutSemantic::VertexColor if member.index == color_index && self.has_color() => {
                    if kind == LayoutType::Float4 {
                        let Vector4 { x, y, z, w } = br.read_vector4()?;
                        vertex.color = [x, y, z, w].map(channel);
                    } else if is_four_bytes(kind) {
                        vertex.color = read_bytes(br)?;
                    } else {
                        skip(br, kind)?;
                    }
                }
                LayoutSemantic::Tangent if member.index == 0 && format != VertexFormat::Sky => {
                    vertex.set_tangent(read_tangent(br, kind)?);
                }
                _ => skip(br, kind)?,
            }
        }
        // A mesh with one UV set has it in both places, as materials that blend expect
        if self.uv_sets_filled == 1 && !self.needs.is_laser {
            vertex.uvs[1] = vertex.uvs[0];
        }
        if let Some(column) = column {
            vertex.set_animation_column(column);
        }
        Ok(())
    }

    /// Reads a member with one or two UV sets
    fn read_uv(&self, br: &mut Reader, kind: LayoutType) -> Result<([i16; 2], Option<[i16; 2]>)> {
        let short = |br: &mut Reader| Ok::<_, Error>([br.read_i16()?, br.read_i16()?]);
        let float = |br: &mut Reader, scale: f32| {
            let Vector2 { x, y } = br.read_vector2()?;
            Ok::<_, Error>(pack_uv(x, y, scale))
        };
        Ok(match kind {
            // Whole numbers at the scale of the file, as the short ones
            LayoutType::Float2 => (float(br, 1.0)?, None),
            LayoutType::Float3 => {
                let Vector3 { x, y, .. } = br.read_vector3()?;
                (pack_uv(x, y, self.uv_scale), None)
            }
            LayoutType::Float4 => (float(br, self.uv_scale)?, Some(float(br, self.uv_scale)?)),
            LayoutType::UByte4Norm => {
                let [a, b, c, d] = read_bytes(br)?.map(|byte| f32::from(byte) / 255.0);
                (pack_uv(a, b, self.uv_scale), Some(pack_uv(c, d, self.uv_scale)))
            }
            LayoutType::Color | LayoutType::UByte4 | LayoutType::Byte4 | LayoutType::Short2 | LayoutType::Half2 => {
                (short(br)?, None)
            }
            LayoutType::Short4 | LayoutType::Half4 => (short(br)?, Some(short(br)?)),
            _ => return Err(unsupported("UV", kind)),
        })
    }

    /// Puts a member into the first two slots, if there is place
    fn fill_uv(&mut self, br: &mut Reader, kind: LayoutType, vertex: &mut PackedVertex) -> Result<()> {
        let most = if self.needs.is_laser { 1 } else { self.needs.max_uv_sets };
        if self.uv_sets_filled >= most {
            return skip(br, kind);
        }
        let uvs = self.read_uv(br, kind)?;
        self.put_uv(uvs, vertex);
        Ok(())
    }

    fn put_uv(&mut self, (first, second): ([i16; 2], Option<[i16; 2]>), vertex: &mut PackedVertex) {
        if self.uv_sets_filled > 0 {
            vertex.uvs[1] = first;
            self.uv_sets_filled += 1;
            return;
        }
        vertex.uvs[0] = first;
        self.uv_sets_filled = 1;
        if let Some(second) = second {
            vertex.uvs[1] = second;
            self.uv_sets_filled = 2;
        }
    }

    fn fill_three_uvs(&mut self, br: &mut Reader, kind: LayoutType, vertex: &mut PackedVertex) -> Result<()> {
        let uvs = self.read_uv(br, kind)?;
        if self.uv_sets_filled < self.needs.max_uv_sets {
            self.put_uv(uvs, vertex);
        }

        // The third slot has the set it is for, or the last until that one comes
        let seen = self.uv_sets_seen;
        let after = seen + uv_sets_in(&uvs);
        if self.needs.third_uv >= seen {
            vertex.uvs[2] = if self.needs.third_uv > seen { uvs.1.unwrap_or(uvs.0) } else { uvs.0 };
        }
        if let Some(fade) = self.needs.fade_uv.filter(|fade| (seen..after).contains(fade)) {
            let [u, _] = if fade > seen { uvs.1.unwrap_or(uvs.0) } else { uvs.0 };
            vertex.fade = Some(channel(f32::from(u) / self.uv_scale));
        }
        self.uv_sets_seen = after;
        Ok(())
    }

    /// The layouts of SpeedTree models don't describe their vertices. What they call the position and the first two UVs comes from
    /// the game, and isn't in the file. The rest are called UVs: half floats for the position and the UV, what the wind needs, and
    /// bytes for the normal with the handedness, and the tangent. Billboards start with floats instead. They need a picture that
    /// isn't in the file, so they stay empty.
    fn speed_tree(&self, br: &mut Reader, buffer: &Buffer, vertices: &mut [PackedVertex]) -> Result<()> {
        if buffer.members.first().is_none_or(|member| member.r#type != LayoutType::Half4) {
            vertices.fill(PackedVertex::ZERO);
            return Ok(());
        }
        let half = |br: &mut Reader| Ok::<_, Error>(f16::from_bits(br.read_u16()?).to_f32());
        for (place, vertex) in (0i64..).zip(vertices) {
            let size = i64::from(buffer.entry.vertex_size);
            let start = buffer.entry.data_offset + place * size;
            let (position, uv) = br.at(start, |br| {
                let position = Vector3::new(half(br)?, half(br)?, half(br)?);
                half(br)?;
                Ok((position, Vector2::new(half(br)?, half(br)?)))
            })?;
            let (normal, tangent) =
                br.at(start + size - 8, |br| Ok((read_four(br, byte_norm)?, read_four(br, byte_norm)?)))?;
            let handedness = sign(normal.w);
            let read = SpeedTreeVertex { position, uv, normal: normal.xyz(), tangent: tangent.xyz(), handedness };
            *vertex = PackedVertex::speed_tree(&read, self.uv_scale, self.needs.format);
        }
        Ok(())
    }
}

fn uv_sets_in(uvs: &([i16; 2], Option<[i16; 2]>)) -> usize {
    1 + usize::from(uvs.1.is_some())
}

fn unsupported(what: &str, kind: LayoutType) -> Error {
    Error::unsupported(format!("A {what} of the type {kind:?} can't be read"))
}

fn skip(br: &mut Reader, kind: LayoutType) -> Result<()> {
    br.read_bytes(kind.size() as usize).map(|_| ())
}

fn read_bytes(br: &mut Reader) -> Result<[u8; 4]> {
    Ok([br.read_u8()?, br.read_u8()?, br.read_u8()?, br.read_u8()?])
}

fn read_position(br: &mut Reader, kind: LayoutType) -> Result<Vector3> {
    match kind {
        LayoutType::Float3 => br.read_vector3(),
        LayoutType::Float4 => {
            let position = br.read_vector3()?;
            br.assert_f32(&[0.0])?;
            Ok(position)
        }
        _ => Err(unsupported("position", kind)),
    }
}

type ReadValue = fn(&mut Reader) -> Result<f32>;

fn read_three(br: &mut Reader, read: ReadValue) -> Result<Vector3> {
    Ok(Vector3::new(read(br)?, read(br)?, read(br)?))
}

fn read_four(br: &mut Reader, read: ReadValue) -> Result<Vector4> {
    Ok(Vector4::new(read(br)?, read(br)?, read(br)?, read(br)?))
}

fn byte_norm(br: &mut Reader) -> Result<f32> {
    Ok((i32::from(br.read_u8()?) - 127) as f32 / 127.0)
}

fn signed_byte_norm(br: &mut Reader) -> Result<f32> {
    Ok(f32::from(br.read_i8()?) / 127.0)
}

fn short_norm(br: &mut Reader) -> Result<f32> {
    Ok(f32::from(br.read_i16()?) / 32767.0)
}

/// A normal and the number after it
fn read_normal(br: &mut Reader, kind: LayoutType) -> Result<(Vector3, i32)> {
    Ok(match kind {
        LayoutType::Float3 => (br.read_vector3()?, 0),
        LayoutType::Float4 => {
            let normal = br.read_vector3()?;
            let w = br.read_f32()?;
            if w != w as i32 as f32 {
                return Err(Error::invalid_data(format!("The fourth number of a normal isn't whole: {w}")));
            }
            (normal, w as i32)
        }
        LayoutType::Color | LayoutType::UByte4 | LayoutType::UByte4Norm | LayoutType::Byte4E => {
            (read_three(br, byte_norm)?, br.read_u8()?.into())
        }
        LayoutType::Byte4 => {
            let w = br.read_u8()?.into();
            let Vector3 { x: z, y, z: x } = read_three(br, signed_byte_norm)?;
            (Vector3::new(x, y, z), w)
        }
        LayoutType::Short4Norm => (read_three(br, short_norm)?, br.read_i16()?.into()),
        LayoutType::Half4 => {
            let value = |br: &mut Reader| Ok((i32::from(br.read_u16()?) - 32767) as f32 / 32767.0);
            (read_three(br, value)?, br.read_i16()?.into())
        }
        // Armored Core VI
        LayoutType::UShort4 => {
            let value = |br: &mut Reader| Ok(f32::from(br.read_i16()?) / 127.0 - 1.0);
            (read_three(br, value)?, br.read_i16()?.into())
        }
        _ => return Err(unsupported("normal", kind)),
    })
}

fn read_tangent(br: &mut Reader, kind: LayoutType) -> Result<Vector4> {
    match kind {
        LayoutType::Float4 => br.read_vector4(),
        LayoutType::Color | LayoutType::UByte4 | LayoutType::UByte4Norm | LayoutType::Byte4E => {
            read_four(br, byte_norm)
        }
        LayoutType::Byte4Norm => {
            let Vector4 { x: w, y: z, z: y, w: x } = read_four(br, signed_byte_norm)?;
            Ok(Vector4::new(x, y, z, w))
        }
        LayoutType::Short4Norm => read_four(br, short_norm),
        _ => Err(unsupported("tangent", kind)),
    }
}
