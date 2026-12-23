use crate::util::{check_depth, count, file_enum, len16, len32, read_list, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// The enemy navigation file of a DS2 map: navmeshes, the gates between them, and a graph of the gates.
/// Extension: .ngp
///
/// Coordinates are local to the map; the game adds the map offset (the MSB's MapOffset event) when it loads the file.
/// Each mesh belongs to the MSB's navmesh part of the same index. For ids and references see [`ids`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ngp {
    pub big_endian: bool,
    pub version: NgpVersion,
    /// The map index in the top byte, and 0xFFFFFF.
    pub map_id: u32,
    pub gates: Vec<Gate>,
    /// For each side of a gate, a link to every other gate of the mesh on that side.
    pub gate_links: Vec<GateLink>,
    /// The edges of the gates, as references: for each gate side A, then side B.
    pub gate_edge_refs: Vec<u32>,
    /// For each mesh the gates that touch it, ascending. Every gate is in here twice.
    pub mesh_gate_indices: Vec<i16>,
    pub meshes: Vec<Mesh>,
}

file_enum! {
    NgpVersion: u16 {
        /// DS2: 32-bit offsets, and the meshes before the gates.
        Vanilla = 1,
        /// DS2 SOTFS: 64-bit offsets, and the meshes after the gates. The only one its executable loads.
        Scholar = 2,
    }
}

/// The ids and references used throughout the file. Each has the map index in its top byte.
pub mod ids {
    /// No edge or face, in any 15-bit index.
    pub const NONE: i16 = 0x7FFF;

    pub fn map(map: u8) -> u32 {
        u32::from(map) << 24 | 0xFFFFFF
    }

    pub fn mesh(map: u8, mesh: u32) -> u32 {
        u32::from(map) << 24 | mesh << 17 | 0x1FFFF
    }

    pub fn edge_ref(map: u8, mesh: u32, edge: u32) -> u32 {
        u32::from(map) << 24 | mesh << 17 | 0x8000 | edge
    }

    pub fn gate(map: u8, mesh_a: u32, mesh_b: u32, gate: u32) -> u32 {
        (0x40 | u32::from(map)) << 24 | mesh_a << 17 | mesh_b << 10 | gate
    }

    /// The map index of a mesh id or a reference. Not of a gate id, which has 0x40 added.
    pub fn map_of(id: u32) -> u8 {
        (id >> 24) as u8
    }

    /// The mesh index of a mesh id or a reference, or of mesh A of a gate.
    pub fn mesh_of(id: u32) -> u32 {
        id >> 17 & 0x7F
    }

    /// The edge or face index of a reference.
    pub fn index_of(id: u32) -> u32 {
        id & 0x7FFF
    }
}

/// A connection between two meshes: a run of boundary edges they share. An edge on side A and the one at the same place
/// on side B are the same edge, seen from each mesh in the opposite direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    /// The middle of the first edge of side A.
    pub position: Vector3,
    pub id: u32,
    /// The number of edges on each side.
    pub edge_count: i32,
    /// The first of side A's edges in `gate_edge_refs`.
    pub side_a_edge_start: i16,
    /// The first of side B's edges in `gate_edge_refs`; always `side_a_edge_start + edge_count`.
    pub side_b_edge_start: i16,
    /// The mesh with the lower index.
    pub mesh_a_id: u32,
    pub mesh_b_id: u32,
    /// The number of links in `gate_links`: those of side A, then those of side B.
    pub link_count: i16,
    /// The first link in `gate_links`, or -1 if there are none.
    pub link_start: i16,
}

/// A way from one side of a gate to another gate of the same mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateLink {
    /// The first edge of the side this link leaves from.
    pub edge_ref: u32,
    pub target_gate: i32,
    /// The highest possible value in every retail file; the game computes the costs itself.
    pub cost: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub id: u32,
    /// Where the game keeps a pointer. Files have leftover pointers of the tool that made them.
    pub runtime_slot: i32,
    pub bounding_box_min: Vector3,
    pub bounding_box_max: Vector3,
    /// The number of gates in `mesh_gate_indices` for this mesh.
    pub gate_count: i16,
    /// The first gate in `mesh_gate_indices`, or -1 if there are none.
    pub gate_start: i16,
    pub vertices: Vec<Vector3>,
    /// For each face, by bits:
    ///
    /// - 0-2: only enemies with a body size below this can use it, everyone if 7.
    /// - 3-6: the type: 0x00 ground, 0x10 door threshold, 0x20 ladder, 0x30 rope, 0x40 one-way drop, 0x48 area that
    ///   events can switch, 0x58 water.
    /// - 7-10: 0x80 unknown, 0x100 blocked (locked door, fog wall, script barrier), 0x200 door closed, 0x400 closed door
    ///   can be passed.
    pub face_flags: Vec<u32>,
    /// Must be as many as the face flags.
    pub faces: Vec<Face>,
    /// In the order of the faces; the first face to use a pair of vertices is `face0`.
    pub edges: Vec<Edge>,
    /// The search tree of the faces. Splits by X at the root, by Z below it, and so on in turn.
    pub split_tree_root: SplitNode,
}

/// A triangle. Each of its half-edges is an edge index in the upper 15 bits, and 0 if this face is the edge's `face0` or
/// 1 if it is `face1`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Face {
    pub v1: i16,
    pub v2: i16,
    pub v3: i16,
    /// From `v1` to `v2`.
    pub half_edge1: u16,
    /// From `v2` to `v3`.
    pub half_edge2: u16,
    /// From `v3` to `v1`.
    pub half_edge3: u16,
}

/// An edge and the faces on each side. A boundary edge has no `face1`, so its indices are [`ids::NONE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    /// The start of the edge, as `face0` sees it.
    pub vertex_a: i16,
    pub vertex_b: i16,
    /// The edges after and before this one in `face0`.
    pub face0_next: i16,
    pub face0_prev: i16,
    /// The edges after and before this one in `face1`.
    pub face1_next: i16,
    pub face1_prev: i16,
    pub face0: i16,
    pub face1: i16,
}

/// A node of the search tree. One with faces is a leaf. Faces across a split are on both sides of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SplitNode {
    /// Where the node is split. The game doesn't use it in leaves, but there it is somewhere within their faces.
    pub split: f32,
    /// The side above the split.
    pub left: Option<Box<SplitNode>>,
    /// The side at or below the split.
    pub right: Option<Box<SplitNode>>,
    /// The faces of a leaf.
    pub face_indices: Option<Vec<i16>>,
}

impl Default for Ngp {
    fn default() -> Self {
        Self {
            big_endian: false,
            version: NgpVersion::Scholar,
            map_id: ids::map(0),
            gates: Vec::new(),
            gate_links: Vec::new(),
            gate_edge_refs: Vec::new(),
            mesh_gate_indices: Vec::new(),
            meshes: Vec::new(),
        }
    }
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            position: Vector3::default(),
            id: 0,
            edge_count: 0,
            side_a_edge_start: 0,
            side_b_edge_start: 0,
            mesh_a_id: 0,
            mesh_b_id: 0,
            link_count: 0,
            link_start: -1,
        }
    }
}

impl Default for GateLink {
    fn default() -> Self {
        Self { edge_ref: 0, target_gate: 0, cost: f32::MAX }
    }
}

impl Default for Mesh {
    fn default() -> Self {
        Self {
            id: 0,
            runtime_slot: 0,
            bounding_box_min: Vector3::default(),
            bounding_box_max: Vector3::default(),
            gate_count: 0,
            gate_start: -1,
            vertices: Vec::new(),
            face_flags: Vec::new(),
            faces: Vec::new(),
            edges: Vec::new(),
            split_tree_root: SplitNode::default(),
        }
    }
}

impl Default for Edge {
    fn default() -> Self {
        Self {
            vertex_a: 0,
            vertex_b: 0,
            face0_next: 0,
            face0_prev: 0,
            face1_next: ids::NONE,
            face1_prev: ids::NONE,
            face0: 0,
            face1: ids::NONE,
        }
    }
}

impl Ngp {
    /// The top byte of every id in the file, which is different for every map.
    pub fn map_index(&self) -> u8 {
        ids::map_of(self.map_id)
    }

    fn write_meshes(&self, bw: &mut Writer) -> Result<()> {
        for (i, mesh) in self.meshes.iter().enumerate() {
            fill_offset(bw, format!("MeshOffset{i}"))?;
            mesh.write(bw, self.version)?;
        }
        Ok(())
    }
}

/// Fills an offset with the position, once that is aligned.
fn fill_offset(bw: &mut Writer, name: impl Into<String>) -> Result<()> {
    bw.pad(bw.varint_size())?;
    let position = bw.position();
    bw.fill_varint(name, position)
}

impl SoulsFile for Ngp {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.get_ascii_len(0, 4)? == "NVG2")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let big_endian = [0x100, 0x200].contains(&br.get_i16(4)?);
        br.big_endian = big_endian;

        br.assert_ascii(&["NVG2"])?;
        let version = NgpVersion::try_from(br.read_u16()?)?;
        br.assert_i16(&[0])?;
        let mesh_count = count(br.read_i32()?)?;
        let gate_count = count(br.read_i32()?)?;
        let link_count = count(br.read_i32()?)?;
        let edge_ref_count = count(br.read_i32()?)?;
        let gate_index_count = count(br.read_i32()?)?;
        let map_id = br.read_u32()?;

        br.varint_long = version == NgpVersion::Scholar;
        let gates_offset = br.read_varint()?;
        let links_offset = br.read_varint()?;
        let edge_refs_offset = br.read_varint()?;
        let gate_indices_offset = br.read_varint()?;
        let mesh_offsets = br.read_varints(mesh_count)?;

        br.set_position(gates_offset);
        let gates = read_list(gate_count, || Gate::read(br))?;
        br.set_position(links_offset);
        let gate_links = read_list(link_count, || {
            Ok(GateLink { edge_ref: br.read_u32()?, target_gate: br.read_i32()?, cost: br.read_f32()? })
        })?;
        let gate_edge_refs = br.get_u32s(edge_refs_offset, edge_ref_count)?;
        let mesh_gate_indices = br.get_i16s(gate_indices_offset, gate_index_count)?;

        let budget = &mut Budget::new(br);
        let mut meshes = Vec::new();
        for offset in mesh_offsets {
            br.set_position(offset);
            meshes.push(Mesh::read(br, budget, version)?);
        }
        Ok(Self { big_endian, version, map_id, gates, gate_links, gate_edge_refs, mesh_gate_indices, meshes })
    }

    /// The file has one count for both lists, so SoulsFormats writes a file that is read wrongly if they differ.
    fn validate(&self) -> Result<()> {
        for (i, mesh) in self.meshes.iter().enumerate() {
            if mesh.faces.len() != mesh.face_flags.len() {
                return Err(Error::invalid_operation(format!(
                    "Mesh {i} has {} faces, but flags for {}",
                    mesh.faces.len(),
                    mesh.face_flags.len()
                )));
            }
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.varint_long = self.version == NgpVersion::Scholar;

        bw.write_ascii("NVG2", false);
        bw.write_u16(self.version as u16);
        bw.write_i16(0);
        bw.write_i32s(&[len32(&self.meshes)?, len32(&self.gates)?, len32(&self.gate_links)?]);
        bw.write_i32s(&[len32(&self.gate_edge_refs)?, len32(&self.mesh_gate_indices)?]);
        bw.write_u32(self.map_id);
        for name in ["GatesOffset", "LinksOffset", "EdgeRefsOffset", "GateIndicesOffset"] {
            bw.reserve_varint(name)?;
        }
        for i in 0..self.meshes.len() {
            bw.reserve_varint(format!("MeshOffset{i}"))?;
        }

        if self.version == NgpVersion::Vanilla {
            self.write_meshes(bw)?;
        }
        fill_offset(bw, "GatesOffset")?;
        for gate in &self.gates {
            gate.write(bw);
        }
        fill_offset(bw, "LinksOffset")?;
        for link in &self.gate_links {
            bw.write_u32(link.edge_ref);
            bw.write_i32(link.target_gate);
            bw.write_f32(link.cost);
        }
        fill_offset(bw, "EdgeRefsOffset")?;
        bw.write_u32s(&self.gate_edge_refs);
        fill_offset(bw, "GateIndicesOffset")?;
        bw.write_i16s(&self.mesh_gate_indices);
        if self.version == NgpVersion::Scholar {
            self.write_meshes(bw)?;
        }
        Ok(())
    }
}

impl Gate {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            position: br.read_vector3()?,
            id: br.read_u32()?,
            edge_count: br.read_i32()?,
            side_a_edge_start: br.read_i16()?,
            side_b_edge_start: br.read_i16()?,
            mesh_a_id: br.read_u32()?,
            mesh_b_id: br.read_u32()?,
            link_count: br.read_i16()?,
            link_start: br.read_i16()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_vector3(self.position);
        bw.write_u32(self.id);
        bw.write_i32(self.edge_count);
        bw.write_i16s(&[self.side_a_edge_start, self.side_b_edge_start]);
        bw.write_u32s(&[self.mesh_a_id, self.mesh_b_id]);
        bw.write_i16s(&[self.link_count, self.link_start]);
    }
}

impl Mesh {
    fn read(br: &mut Reader, budget: &mut Budget, version: NgpVersion) -> Result<Self> {
        let id = br.read_u32()?;
        br.read_i32()?; // Length of the mesh
        let runtime_slot = br.read_i32()?;
        if version == NgpVersion::Scholar {
            br.assert_i32(&[0])?;
        }
        let bounding_box_min = br.read_vector3()?;
        let bounding_box_max = br.read_vector3()?;
        let vertex_count = count(br.read_i32()?)?;
        let face_count = count(br.read_i16()?)?;
        let edge_count = count(br.read_i16()?)?;
        let gate_count = br.read_i16()?;
        let gate_start = br.read_i16()?;
        for expected in [1, 0, 0, 0] {
            br.assert_u8(&[expected])?;
        }
        if version == NgpVersion::Scholar {
            br.assert_i64(&[0])?;
        }
        let vertices_offset = br.read_varint()?;
        let face_flags_offset = br.read_varint()?;
        let faces_offset = br.read_varint()?;
        let edges_offset = br.read_varint()?;
        let nodes_offset = br.read_varint()?;
        let node_faces_offset = br.read_varint()?;

        budget.take(1, 0x50)?;
        budget.take(vertex_count, 0xC)?;
        budget.take(face_count, 0x10)?;
        budget.take(edge_count, 0x10)?;
        br.set_position(vertices_offset);
        let vertices = read_list(vertex_count, || br.read_vector3())?;
        let face_flags = br.get_u32s(face_flags_offset, face_count)?;
        br.set_position(faces_offset);
        let faces = read_list(face_count, || Face::read(br))?;
        br.set_position(edges_offset);
        let edges = read_list(edge_count, || Edge::read(br))?;
        br.set_position(nodes_offset);
        let split_tree_root = SplitNode::read(br, budget, nodes_offset, node_faces_offset, 1)?;
        Ok(Self {
            id,
            runtime_slot,
            bounding_box_min,
            bounding_box_max,
            gate_count,
            gate_start,
            vertices,
            face_flags,
            faces,
            edges,
            split_tree_root,
        })
    }

    fn write(&self, bw: &mut Writer, version: NgpVersion) -> Result<()> {
        let start = bw.position();
        bw.write_u32(self.id);
        bw.reserve_i32("MeshLength")?;
        bw.write_i32(self.runtime_slot);
        if version == NgpVersion::Scholar {
            bw.write_i32(0);
        }
        bw.write_vector3(self.bounding_box_min);
        bw.write_vector3(self.bounding_box_max);
        bw.write_i32(len32(&self.vertices)?);
        bw.write_i16s(&[len16(&self.faces, "faces")?, len16(&self.edges, "edges")?]);
        bw.write_i16s(&[self.gate_count, self.gate_start]);
        bw.write_bytes(&[1, 0, 0, 0]);
        if version == NgpVersion::Scholar {
            bw.write_i64(0);
        }
        for name in
            ["VerticesOffset", "FaceFlagsOffset", "FacesOffset", "EdgesOffset", "NodesOffset", "NodeFacesOffset"]
        {
            bw.reserve_varint(name)?;
        }

        fill_offset(bw, "VerticesOffset")?;
        for &vertex in &self.vertices {
            bw.write_vector3(vertex);
        }
        fill_offset(bw, "FaceFlagsOffset")?;
        bw.write_u32s(&self.face_flags);
        fill_offset(bw, "FacesOffset")?;
        for face in &self.faces {
            face.write(bw);
        }
        fill_offset(bw, "EdgesOffset")?;
        for edge in &self.edges {
            edge.write(bw);
        }

        let mut nodes = Vec::new();
        let mut node_faces = Vec::new();
        self.split_tree_root.flatten(&mut nodes, &mut node_faces, 1)?;
        fill_offset(bw, "NodesOffset")?;
        for node in nodes {
            bw.write_f32(node.split);
            bw.write_i16s(&[node.left, node.right, node.face_count]);
            bw.write_u16(node.face_start);
        }
        fill_offset(bw, "NodeFacesOffset")?;
        bw.write_i16s(&node_faces);
        bw.pad(bw.varint_size())?;

        let length = i32::try_from(bw.position() - start)
            .map_err(|_| Error::invalid_operation("A mesh is too large for the format"))?;
        bw.fill_i32("MeshLength", length)
    }
}

impl Face {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            v1: br.read_i16()?,
            v2: br.read_i16()?,
            v3: br.read_i16()?,
            half_edge1: br.read_u16()?,
            half_edge2: br.read_u16()?,
            half_edge3: br.read_u16()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i16s(&[self.v1, self.v2, self.v3]);
        bw.write_u16s(&[self.half_edge1, self.half_edge2, self.half_edge3]);
    }
}

impl Edge {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            vertex_a: br.read_i16()?,
            vertex_b: br.read_i16()?,
            face0_next: br.read_i16()?,
            face0_prev: br.read_i16()?,
            face1_next: br.read_i16()?,
            face1_prev: br.read_i16()?,
            face0: br.read_i16()?,
            face1: br.read_i16()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i16s(&[self.vertex_a, self.vertex_b, self.face0_next, self.face0_prev]);
        bw.write_i16s(&[self.face1_next, self.face1_prev, self.face0, self.face1]);
    }
}

/// A node as it is in the file. -1 stands for no child.
struct FlatNode {
    split: f32,
    left: i16,
    right: i16,
    face_count: i16,
    face_start: u16,
}

impl SplitNode {
    fn read(
        br: &mut Reader,
        budget: &mut Budget,
        nodes_offset: i64,
        node_faces_offset: i64,
        depth: usize,
    ) -> Result<Self> {
        check_depth(depth)?;
        budget.take(1, 0xC)?;
        let split = br.read_f32()?;
        let left = br.read_i16()?;
        let right = br.read_i16()?;
        let face_count = br.read_i16()?;
        let face_start = br.read_u16()?;

        let mut read_child = |index: i16| -> Result<Option<Box<Self>>> {
            if index == -1 {
                return Ok(None);
            }
            br.set_position(nodes_offset.saturating_add(i64::from(index) * 0xC));
            Ok(Some(Box::new(Self::read(br, budget, nodes_offset, node_faces_offset, depth + 1)?)))
        };
        let (left, right) = (read_child(left)?, read_child(right)?);

        let mut face_indices = None;
        if let Ok(face_count @ 1..) = usize::try_from(face_count) {
            budget.take(face_count, 2)?;
            let offset = node_faces_offset.saturating_add(i64::from(face_start) * 2);
            face_indices = Some(br.get_i16s(offset, face_count)?);
        }
        Ok(Self { split, left, right, face_indices })
    }

    /// Lists the nodes and their faces in the order they are written in: each node before its children.
    fn flatten(&self, nodes: &mut Vec<FlatNode>, node_faces: &mut Vec<i16>, depth: usize) -> Result<()> {
        check_depth(depth)?;
        let this = nodes.len();
        let mut node = FlatNode { split: self.split, left: -1, right: -1, face_count: 0, face_start: 0 };
        if let Some(face_indices) = &self.face_indices {
            node.face_count = len16(face_indices, "faces of a node")?;
            node.face_start = u16::try_from(node_faces.len())
                .map_err(|_| Error::invalid_operation("The nodes of a mesh have too many faces for the format"))?;
            node_faces.extend(face_indices);
        }
        nodes.push(node);

        if let Some(left) = &self.left {
            nodes[this].left = len16(nodes, "nodes")?;
            left.flatten(nodes, node_faces, depth + 1)?;
        }
        if let Some(right) = &self.right {
            nodes[this].right = len16(nodes, "nodes")?;
            right.flatten(nodes, node_faces, depth + 1)?;
        }
        Ok(())
    }
}
