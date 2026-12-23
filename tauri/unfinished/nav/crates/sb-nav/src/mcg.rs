use crate::util::{check_index, count, get_i32s, len32, pos32, read_list, trailing_data, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// A coarse graph for moving around the map in DeS and DS1. Extension: .mcg
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mcg {
    /// True for DeS, false for DS1.
    pub big_endian: bool,
    /// Possibly uninitialized memory, as are `unk18` and `unk1c`.
    pub unk04: i32,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub unk18: i32,
    pub unk1c: i32,
    /// Stale data after the last structure, which some DeS files have.
    pub trailing_data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub position: Vector3,
    /// Parallel to `connected_edge_indices`.
    pub connected_node_indices: Vec<i32>,
    /// The edges that lead to the connected nodes.
    pub connected_edge_indices: Vec<i32>,
    /// Possibly the index of another node. May be -1.
    pub unk18: i32,
    pub unk1c: i32,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            position: Vector3::default(),
            connected_node_indices: Vec::new(),
            connected_edge_indices: Vec::new(),
            unk18: -1,
            unk1c: 0,
        }
    }
}

/// A connection between two nodes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub node_index_a: i32,
    /// Not indices of anything in the MCG or MCP.
    pub unk_indices_a: Vec<i32>,
    pub node_index_b: i32,
    /// Not indices of anything in the MCG or MCP.
    pub unk_indices_b: Vec<i32>,
    /// The room of the MCP file that the edge is in.
    pub mcp_room_index: i32,
    /// The map the edge is in: mAA_BB_CC_DD as 0xAABBCCDD.
    pub map_id: u32,
    /// Presumably a weight.
    pub unk20: f32,
}

/// Where a list stored elsewhere in the file ends.
fn list_end(offset: i32, count: i32) -> i64 {
    i64::from(offset) + i64::from(count) * 4
}

impl SoulsFile for Mcg {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("MCG files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = true;
        let big_endian = br.assert_i32(&[1, 0x1000000])? == 1;
        br.big_endian = big_endian;
        let unk04 = br.read_i32()?;
        let node_count = count(br.read_i32()?)?;
        let nodes_offset = br.read_i32()?;
        let edge_count = count(br.read_i32()?)?;
        let edges_offset = br.read_i32()?;
        let unk18 = br.read_i32()?;
        let unk1c = br.read_i32()?;

        let budget = &mut Budget::new(br);
        let mut end = 0x20;
        br.set_position(nodes_offset.into());
        let nodes = read_list(node_count, || {
            let connection_count = br.read_i32()?;
            let position = br.read_vector3()?;
            let node_indices_offset = br.read_i32()?;
            let edge_indices_offset = br.read_i32()?;
            end = end
                .max(list_end(node_indices_offset, connection_count))
                .max(list_end(edge_indices_offset, connection_count));
            Ok(Node {
                position,
                connected_node_indices: get_i32s(br, budget, node_indices_offset, connection_count)?,
                connected_edge_indices: get_i32s(br, budget, edge_indices_offset, connection_count)?,
                unk18: br.read_i32()?,
                unk1c: br.read_i32()?,
            })
        })?;
        end = end.max(br.position());

        br.set_position(edges_offset.into());
        let edges = read_list(edge_count, || {
            let node_index_a = br.read_i32()?;
            let (count_a, offset_a) = (br.read_i32()?, br.read_i32()?);
            let node_index_b = br.read_i32()?;
            let (count_b, offset_b) = (br.read_i32()?, br.read_i32()?);
            end = end.max(list_end(offset_a, count_a)).max(list_end(offset_b, count_b));
            Ok(Edge {
                node_index_a,
                unk_indices_a: get_i32s(br, budget, offset_a, count_a)?,
                node_index_b,
                unk_indices_b: get_i32s(br, budget, offset_b, count_b)?,
                mcp_room_index: br.read_i32()?,
                map_id: br.read_u32()?,
                unk20: br.read_f32()?,
            })
        })?;
        end = end.max(br.position());

        Ok(Self { big_endian, unk04, nodes, edges, unk18, unk1c, trailing_data: trailing_data(br, end)? })
    }

    fn validate(&self) -> Result<()> {
        for (i, node) in self.nodes.iter().enumerate() {
            if node.connected_node_indices.len() != node.connected_edge_indices.len() {
                return Err(Error::invalid_operation(format!(
                    "Node {i} has other counts of connected nodes and edges"
                )));
            }
            for (&node_index, &edge_index) in node.connected_node_indices.iter().zip(&node.connected_edge_indices) {
                check_index(self.nodes.len(), node_index, || format!("Connected node of node {i}"))?;
                check_index(self.edges.len(), edge_index, || format!("Connected edge of node {i}"))?;
            }
        }
        for (i, edge) in self.edges.iter().enumerate() {
            check_index(self.nodes.len(), edge.node_index_a, || format!("Node A of edge {i}"))?;
            check_index(self.nodes.len(), edge.node_index_b, || format!("Node B of edge {i}"))?;
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.write_i32s(&[1, self.unk04, len32(&self.nodes)?]);
        bw.reserve_i32("NodesOffset")?;
        bw.write_i32(len32(&self.edges)?);
        bw.reserve_i32("EdgesOffset")?;
        bw.write_i32s(&[self.unk18, self.unk1c]);

        let mut edge_offsets = Vec::with_capacity(self.edges.len());
        for edge in &self.edges {
            let offset_a = pos32(bw)?;
            bw.write_i32s(&edge.unk_indices_a);
            let offset_b = pos32(bw)?;
            bw.write_i32s(&edge.unk_indices_b);
            edge_offsets.push((offset_a, offset_b));
        }

        let mut node_offsets = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            // Unlike those of the edges, the empty lists of a node have no offset
            let mut write_indices = |indices: &[i32]| -> Result<i32> {
                let offset = if indices.is_empty() { 0 } else { pos32(bw)? };
                bw.write_i32s(indices);
                Ok(offset)
            };
            node_offsets
                .push((write_indices(&node.connected_node_indices)?, write_indices(&node.connected_edge_indices)?));
        }

        let edges_offset = pos32(bw)?;
        bw.fill_i32("EdgesOffset", edges_offset)?;
        for (edge, (offset_a, offset_b)) in self.edges.iter().zip(edge_offsets) {
            bw.write_i32s(&[edge.node_index_a, len32(&edge.unk_indices_a)?, offset_a]);
            bw.write_i32s(&[edge.node_index_b, len32(&edge.unk_indices_b)?, offset_b]);
            bw.write_i32(edge.mcp_room_index);
            bw.write_u32(edge.map_id);
            bw.write_f32(edge.unk20);
        }

        let nodes_offset = pos32(bw)?;
        bw.fill_i32("NodesOffset", nodes_offset)?;
        for (node, (node_indices_offset, edge_indices_offset)) in self.nodes.iter().zip(node_offsets) {
            bw.write_i32(len32(&node.connected_node_indices)?);
            bw.write_vector3(node.position);
            bw.write_i32s(&[node_indices_offset, edge_indices_offset, node.unk18, node.unk1c]);
        }
        bw.write_bytes(&self.trailing_data);
        Ok(())
    }
}
