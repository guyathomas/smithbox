//! Edge-compressed index and vertex buffers of PS3 models. Only read: the writer stores plain ones.

use crate::flver::edge_geom::{decompress_indexes, Fixed3};
use crate::util::{assert_zeros, count};
use sb_io::{Error, Reader, Result, Vector4};

/// How the Edge library processes a segment of geometry on an SPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeGeomSpuConfigInfo {
    /// Bit 0: static geometry fast path, bit 3: extra uniform table.
    pub flags: u8,
    pub uniform_table_count: u8,
    pub command_buffer_hole_size: u8,
    pub input_vertex_format_id: u8,
    pub secondary_input_vertex_format_id: u8,
    pub output_vertex_format_id: u8,
    pub vertex_delta_format_id: u8,
    /// 0 and 1: clockwise and counterclockwise 16-bit indices, 2 and 3: the same, compressed.
    pub index_mode: u8,
    pub skinning_mode: u8,
    pub skinning_matrix_format: u8,
    pub num_vertexes: u16,
    pub num_indexes: u16,
    pub indexes_offset: i32,
}

impl EdgeGeomSpuConfigInfo {
    pub fn read(br: &mut Reader) -> Result<Self> {
        let flags_and_uniform_table_count = br.read_u8()?;
        let command_buffer_hole_size = br.read_u8()?;
        let input_vertex_format_id = br.read_u8()?;
        let secondary_input_vertex_format_id = br.read_u8()?;
        let output_vertex_format_id = br.read_u8()?;
        let vertex_delta_format_id = br.read_u8()?;
        let index_and_skinning_mode = br.read_u8()?;
        Ok(Self {
            flags: flags_and_uniform_table_count >> 4,
            uniform_table_count: (flags_and_uniform_table_count & 0xF) + 1,
            command_buffer_hole_size,
            input_vertex_format_id,
            secondary_input_vertex_format_id,
            output_vertex_format_id,
            vertex_delta_format_id,
            index_mode: index_and_skinning_mode >> 4,
            skinning_mode: index_and_skinning_mode & 0xF,
            skinning_matrix_format: br.read_u8()?,
            num_vertexes: br.read_u16()?,
            num_indexes: br.read_u16()?,
            indexes_offset: br.read_i32()?,
        })
    }
}

/// A header for several edge-compressed index buffers.
#[derive(Debug)]
pub(super) struct EdgeIndexGroup {
    group_base_index: i32,
    /// Offset of the next group from the end of this one's headers, if there is one.
    next_group_offset: Option<i32>,
    index_buffers: Vec<EdgeIndexBuffer>,
}

#[derive(Debug)]
struct EdgeIndexBuffer {
    edge_indexes_offset: i32,
    base_index: u16,
    edge_vertex_buffer_offset: i32,
    spu_config_info: EdgeGeomSpuConfigInfo,
}

/// Positions of the vertices one index buffer uses.
pub(super) struct EdgeVertexBuffer {
    pub multiplier: Vector4,
    pub offset: Vector4,
    pub vertices: Vec<Fixed3>,
}

impl EdgeIndexBuffer {
    fn read(br: &mut Reader) -> Result<Self> {
        br.read_i32()?; // Length of the indices
        let edge_indexes_offset = br.read_i32()?;
        assert_zeros(br, 2)?;
        br.read_bytes(4)?; // Four unknown bytes
        let base_index = br.read_u16()?;
        br.read_i16()?;
        br.read_i32()?; // Length of the vertex buffer
        let edge_vertex_buffer_offset = br.read_i32()?;
        br.read_i32s(2)?;
        assert_zeros(br, 2)?;
        let spu_config_info = EdgeGeomSpuConfigInfo::read(br)?;
        Ok(Self { edge_indexes_offset, base_index, edge_vertex_buffer_offset, spu_config_info })
    }
}

impl EdgeIndexGroup {
    fn read(br: &mut Reader) -> Result<Self> {
        let buffer_count = count(br.read_i16()?.into())?;
        br.read_bytes(5)?; // Two unknown shorts and a byte
        let has_next_group = br.read_bool()?;
        let group_base_index = br.read_i32()?;
        let next_group_offset = br.read_i32()?;
        Ok(Self {
            group_base_index,
            next_group_offset: has_next_group.then_some(next_group_offset),
            index_buffers: (0..buffer_count).map(|_| EdgeIndexBuffer::read(br)).collect::<Result<_>>()?,
        })
    }

    /// The number of vertices in the buffers.
    pub fn vertex_count(&self) -> i64 {
        self.index_buffers.iter().map(|b| i64::from(b.spu_config_info.num_vertexes)).sum()
    }

    pub fn read_vertex_buffers(&self, br: &mut Reader, start: i64) -> Result<Vec<EdgeVertexBuffer>> {
        let read = |buffer: &EdgeIndexBuffer| {
            br.at(start + i64::from(buffer.edge_vertex_buffer_offset), |br| {
                EdgeVertexBuffer::read(br, buffer.spu_config_info.num_vertexes.into())
            })
        };
        self.index_buffers.iter().map(read).collect()
    }
}

/// Reads the groups at the position and the triangle indices of their buffers.
pub(super) fn read_indices(br: &mut Reader, length: i32) -> Result<(Vec<EdgeIndexGroup>, Vec<i32>)> {
    let start = br.position();
    let end = start + i64::from(length);
    let mut groups: Vec<EdgeIndexGroup> = Vec::new();
    while br.position() < end {
        let group_start = br.position();
        let group = EdgeIndexGroup::read(br)?;
        let next = group.next_group_offset;
        groups.push(group);
        let Some(offset) = next else { break };
        br.skip(offset.into());
        if br.position() <= group_start {
            return Err(Error::invalid_data("Edge index groups don't follow one another"));
        }
    }

    let mut indices = Vec::new();
    for group in &groups {
        for buffer in &group.index_buffers {
            let count = usize::from(buffer.spu_config_info.num_indexes);
            let indexes = br.at(start + i64::from(buffer.edge_indexes_offset), |br| decompress_indexes(br, count))?;
            if indexes.len() != count {
                return Err(Error::invalid_data(format!("{count} edge indices don't make whole triangles")));
            }
            let base = i32::from(buffer.base_index).wrapping_add(group.group_base_index);
            indices.extend(indexes.iter().map(|&i| i32::from(i).wrapping_add(base)));
        }
    }
    Ok((groups, indices))
}

impl EdgeVertexBuffer {
    fn read(br: &mut Reader, vertex_count: usize) -> Result<Self> {
        let multiplier = br.read_vector4()?;
        let offset = br.read_vector4()?;
        let length = br.read_i32()?; // Of the vertices with this header and padding
        let total_length = br.read_i32()?; // Including bone indices
        let bone_index_bit_size = br.read_u8()?;
        br.read_u8()?; // Bone indices per vertex
        br.assert_u16(&[0])?;
        br.assert_u32(&[0])?;
        if total_length < length || (bone_index_bit_size == 0 && total_length != length) {
            return Err(Error::invalid_data(format!(
                "The edge vertex buffer length {length} doesn't go with the total length {total_length}"
            )));
        }
        // Bit-packed bone indices follow the vertices in some models. SoulsFormats doesn't use them either
        let vertices = (0..vertex_count).map(|_| Fixed3::read(br)).collect::<Result<_>>()?;
        Ok(Self { multiplier, offset, vertices })
    }
}
