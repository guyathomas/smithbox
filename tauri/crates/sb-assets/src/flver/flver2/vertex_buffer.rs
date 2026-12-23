use super::edge::EdgeIndexGroup;
use crate::flver::{
    check_vertex_memory, check_vertices_fit, BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Vertex, WriteQueue,
};
use crate::util::{assert_zeros, count, item, to_i32};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// Represents a block of vertex data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VertexBuffer {
    /// Whether the buffer is marked as edge-compressed. Not written, as SoulsFormats doesn't.
    pub edge_compressed: bool,
    /// Place of the buffer in the mesh's vertices. The place in the list is written instead.
    pub buffer_index: i32,
    /// Index in the model's buffer layouts.
    pub layout_index: i32,
}

const EDGE_COMPRESSED: i32 = 0x6000_0000;

/// A buffer with where its data is.
#[derive(Debug, Clone)]
pub(super) struct RawBuffer {
    pub buffer: VertexBuffer,
    pub vertex_size: i32,
    pub vertex_count: i32,
    pub buffer_offset: i32,
}

impl RawBuffer {
    pub fn read(br: &mut Reader) -> Result<Self> {
        let buffer_index = br.read_i32()?;
        let layout_index = br.read_i32()?;
        let vertex_size = br.read_i32()?;
        let vertex_count = br.read_i32()?;
        assert_zeros(br, 2)?;
        br.read_i32()?; // Buffer length
        let buffer_offset = br.read_i32()?;
        let buffer = VertexBuffer {
            edge_compressed: buffer_index & EDGE_COMPRESSED != 0,
            buffer_index: buffer_index & !EDGE_COMPRESSED,
            layout_index,
        };
        Ok(Self { buffer, vertex_size, vertex_count, buffer_offset })
    }

    /// Fails if the buffer can't hold the vertices, before they take up memory.
    pub fn check_vertex_count(
        &self,
        br: &Reader,
        layouts: &[BufferLayout],
        vertex_count: i32,
        edge_index_groups: Option<&[EdgeIndexGroup]>,
        data_offset: i32,
    ) -> Result<()> {
        let layout = item(layouts, self.buffer.layout_index, "Buffer layout")?;
        if self.is_edge_data(layout) {
            let edge_count = edge_index_groups.unwrap_or_default().iter().map(EdgeIndexGroup::vertex_count).sum();
            return check_vertex_memory(br, vertex_count, edge_count);
        }
        let start = i64::from(data_offset) + i64::from(self.buffer_offset);
        check_vertices_fit(br, vertex_count, start, self.vertex_size)
    }

    /// The flag alone doesn't make the data edge geometry: DS1R's PC models keep it from the PS3 builds on buffers whose
    /// layouts and data are plain (the FaceGen head fg_a_0000). Only a layout with an edge-compressed member holds edge
    /// data.
    fn is_edge_data(&self, layout: &BufferLayout) -> bool {
        self.buffer.edge_compressed && layout.0.iter().any(|m| m.r#type == LayoutType::EdgeCompressed)
    }

    /// Adds the buffer's members to the vertices. The buffer may get another layout, new or not, when its own doesn't
    /// have the size of its vertices.
    #[allow(clippy::too_many_arguments)]
    pub fn read_vertices(
        &mut self,
        br: &mut Reader,
        layouts: &mut Vec<BufferLayout>,
        vertices: &mut [Vertex],
        edge_index_groups: Option<&[EdgeIndexGroup]>,
        data_offset: i32,
        version: i32,
        has_plain_positions: bool,
    ) -> Result<()> {
        let mut layout = item(layouts, self.buffer.layout_index, "Buffer layout")?;
        if self.vertex_size != layout.size() {
            // Only try this for DS1
            if !matches!(version, 0x2000B..=0x2000D) {
                return Err(Error::invalid_data("Mismatched vertex buffer and buffer layout sizes."));
            }
            let fitted = fit_dark_souls_vertex_size(layout, self.vertex_size).ok_or_else(|| {
                Error::invalid_data("Mismatched vertex buffer and buffer layout sizes for Dark Souls Remastered model.")
            })?;

            // Other meshes may use the layout from the file, so this buffer gets its own
            let index = layouts.iter().position(|other| *other == fitted).unwrap_or_else(|| {
                layouts.push(fitted);
                layouts.len() - 1
            });
            self.buffer.layout_index = to_i32(index as i64)?;
            layout = &layouts[index];
        }

        let is_edge_data = self.is_edge_data(layout);
        let start = i64::from(data_offset) + i64::from(self.buffer_offset);
        if !is_edge_data {
            let uv_factor = uv_factor(version);
            return br.at(start, |br| vertices.iter_mut().try_for_each(|v| v.read(br, &layout.0, uv_factor)));
        }

        // Edge-compressed models seem to always have an uncompressed copy of the positions, but just in case
        if has_plain_positions {
            return Ok(());
        }
        let groups = edge_index_groups
            .ok_or_else(|| Error::invalid_data("An edge-compressed vertex buffer has no edge-compressed indices"))?;
        let mut vertices = vertices.iter_mut();
        for group in groups {
            for buffer in group.read_vertex_buffers(br, start)? {
                for position in &buffer.vertices {
                    let vertex = vertices.next();
                    vertex
                        .ok_or_else(|| Error::invalid_data("There are more edge-compressed positions than vertices"))?
                        .position = position.decompress(buffer.multiplier, buffer.offset);
                }
            }
        }
        Ok(())
    }
}

/// The divisor of integer UVs.
fn uv_factor(version: i32) -> f32 {
    if version >= 0x2000E {
        2048.0
    } else {
        1024.0
    }
}

pub(super) fn read_layout(br: &mut Reader, is_speedtree: bool) -> Result<BufferLayout> {
    let member_count = count(br.read_i32()?)?;
    assert_zeros(br, 2)?;
    let member_offset = br.read_i32()?;
    br.at(member_offset.into(), |br| BufferLayout::read_members(br, member_count, is_speedtree))
}

/// Some Dark Souls models have a vertex size that differs from their layout's: tangents that were left out, or ones
/// the layout doesn't list. Returns the layout with those tangents removed or added, if that makes it fit.
fn fit_dark_souls_vertex_size(layout: &BufferLayout, vertex_size: i32) -> Option<BufferLayout> {
    let mut fitted = layout.clone();
    if vertex_size < layout.size() {
        if let Some(tangent) = fitted.0.iter().position(|m| m.semantic == LayoutSemantic::Tangent) {
            fitted.0.remove(tangent);
        }
    } else if vertex_size - layout.size() <= 28 {
        // Usually one. The vertices of three meshes in m0001B1A18 have seven more, most of them with the same value
        // everywhere
        if let Some(normal) = fitted.0.iter().rposition(|m| m.semantic == LayoutSemantic::Normal) {
            while fitted.size() < vertex_size {
                let tangent = LayoutMember::new(LayoutType::UByte4Norm, LayoutSemantic::Tangent, 0);
                fitted.0.insert(normal + 1, tangent);
            }
            let tangents = fitted.0.iter_mut().filter(|m| m.semantic == LayoutSemantic::Tangent);
            for (index, member) in (0..).zip(tangents) {
                member.index = index;
            }
        }
    }
    (fitted.size() == vertex_size).then_some(fitted)
}

impl VertexBuffer {
    pub fn new(layout_index: i32) -> Self {
        Self { layout_index, ..Self::default() }
    }

    pub(super) fn write(
        &self,
        bw: &mut Writer,
        version: i32,
        index: usize,
        buffer_index: i32,
        layouts: &[BufferLayout],
        vertex_count: usize,
    ) -> Result<()> {
        let vertex_size = item(layouts, self.layout_index, "Buffer layout")?.size();
        bw.write_i32(buffer_index);
        bw.write_i32(self.layout_index);
        bw.write_i32(vertex_size);
        bw.write_i32(to_i32(vertex_count as i64)?);
        bw.write_i32s(&[0, 0]);
        let length = to_i32(i64::from(vertex_size) * vertex_count as i64)?;
        bw.write_i32(if version > 0x20005 { length } else { 0 });
        bw.reserve_i32(format!("VertexBufferOffset{index}"))
    }

    /// Writes the vertices' members, and returns the queue for the mesh's next buffer.
    pub(super) fn write_vertices(
        &self,
        bw: &mut Writer,
        layouts: &[BufferLayout],
        vertices: &[Vertex],
        version: i32,
        queue: WriteQueue,
    ) -> Result<WriteQueue> {
        let layout = item(layouts, self.layout_index, "Buffer layout")?;
        let mut next_queue = queue;
        for vertex in vertices {
            next_queue = queue;
            vertex.write(bw, &layout.0, uv_factor(version), &mut next_queue)?;
        }
        Ok(next_queue)
    }
}
