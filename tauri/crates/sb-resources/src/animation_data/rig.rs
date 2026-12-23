//! The bones and skin of a model, and its dummy polys.

use sb_assets::flver::flver0::{self, Flver0};
use sb_assets::flver::flver2::Flver2;
use sb_assets::flver::{Dummy, LayoutSemantic, LayoutType, Node, Vertex};
use sb_containers::{is_file, read_file_with, unwrap_dcx, ReadOptions};
use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;
use sb_io::numerics::Matrix4x4;
use sb_io::{Error, Result, Vector3};

use super::anibnd::{base_name, file_name, same_name, stem};
use super::{parents_first, GameBinder};

/// How the vertices of a mesh follow the skeleton.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshSkin {
    /// The vertices are in model space and follow up to four nodes each.
    Skinned(Vec<SkinVertex>),
    /// Each vertex is in the space of the one node that the W of its normal gives.
    RigidNormalW,
    /// The whole mesh is in the space of the mesh's node.
    RigidMesh,
}

/// What the vertex shader needs to skin a vertex. It gets these beside the bone matrices rather than in the vertices,
/// so that models that aren't animated do without.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SkinVertex {
    /// Nodes 0 and 1, with 16 bits each.
    pub indices01: u32,
    /// Nodes 2 and 3.
    pub indices23: u32,
    /// The weights of the four nodes, from 0 to 255 with 8 bits each.
    pub weights: u32,
    pub padding: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshRig {
    pub skin: MeshSkin,
    /// The node the mesh belongs to, as the file has it: -1 for none.
    pub node: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RigNode {
    pub name: String,
    pub parent: Option<usize>,
    /// The transform from the space of the node to that of its parent.
    pub local: Matrix4x4,
    /// The transform from the space of the node to that of the model, in the reference pose.
    pub reference_world: Matrix4x4,
    /// All NaN if the reference pose can't be inverted, as in .NET.
    pub inverse_reference_world: Matrix4x4,
}

/// A dummy poly, a point that effects and hitboxes refer to by its reference ID.
#[derive(Debug, Clone, PartialEq)]
pub struct RigDummy {
    /// What events call the dmypolyId.
    pub reference_id: i32,
    /// The node the dummy follows.
    pub node: Option<usize>,
    /// The transform to the space of the node, or to that of the model if the dummy follows none. Followed by the
    /// node's world matrix, it is the dummy's place in the model.
    pub offset: Matrix4x4,
}

/// The nodes and skin of one FLVER.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelRig {
    nodes: Vec<RigNode>,
    order: Vec<usize>,
    pub meshes: Vec<MeshRig>,
    pub dummies: Vec<RigDummy>,
}

/// The model of a binder, in either format.
#[derive(Debug, Clone, PartialEq)]
pub enum Model {
    Flver0(Flver0),
    Flver2(Flver2),
}

impl Model {
    /// The model with a name from its binder, or else the binder's first. `None` when it has no model.
    pub fn read(game: ProjectType, container: Vec<u8>, name: &str, options: &ReadOptions) -> Result<Option<Self>> {
        let binder = GameBinder::open(game, container, options)?;
        // Not every name with .flver: the binder of a face also has its fg_a_7001.flver2tri
        let is_model = |name: &str| name.ends_with(".flver") || name.ends_with(".flver.dcx");
        let mut models = binder.files().iter().filter(|file| is_model(&to_lower_invariant(file_name(file))));
        let first = models.clone().next();
        let Some(file) = models.find(|file| same_name(stem(base_name(file_name(file))), name)).or(first) else {
            return Ok(None);
        };

        let data = binder.read_file(file)?;
        let (data, _) = unwrap_dcx(&data, options)?;
        Ok(Some(if is_file::<Flver2>(&data, options) {
            Self::Flver2(read_file_with(&data, options)?.0)
        } else {
            Self::Flver0(read_file_with(&data, options)?.0)
        }))
    }
}

impl ModelRig {
    /// The rig of a model in a binder. See [`Model::read`].
    pub fn read(game: ProjectType, container: Vec<u8>, name: &str, options: &ReadOptions) -> Result<Option<Self>> {
        match Model::read(game, container, name, options)? {
            Some(Model::Flver0(model)) => Self::from_flver0(&model).map(Some),
            Some(Model::Flver2(model)) => Self::from_flver2(&model).map(Some),
            None => Ok(None),
        }
    }

    /// Fails if a node's parent doesn't exist or is below the node itself.
    pub fn from_flver2(flver: &Flver2) -> Result<Self> {
        // In older versions the bone indices of the vertices refer to the bone table of the mesh
        let has_bone_tables = flver.header.version <= 0x2000D;
        let mut rig = Self::from_nodes(&flver.nodes, &flver.dummies)?;
        let mesh_rig = |mesh: &sb_assets::flver::flver2::Mesh| {
            let layouts = mesh.vertex_buffers.iter().filter_map(|buffer| {
                usize::try_from(buffer.layout_index).ok().and_then(|index| flver.buffer_layouts.get(index))
            });
            let members: Vec<_> = layouts.flat_map(|layout| &layout.0).collect();
            let skin = if mesh.use_bone_weights {
                let has_indices = members.iter().any(|member| member.semantic == LayoutSemantic::BoneIndices);
                let bone_table = has_bone_tables.then_some(&mesh.bone_indices[..]);
                MeshSkin::Skinned(rig.skin(&mesh.vertices, has_indices, |index| match bone_table {
                    Some(table) => usize::try_from(index).ok().and_then(|index| table.get(index)).copied(),
                    None => Some(index),
                }))
            } else if members.iter().any(|member| {
                member.semantic == LayoutSemantic::Normal
                    && matches!(member.r#type, LayoutType::UByte4 | LayoutType::Byte4E | LayoutType::Color)
            }) {
                MeshSkin::RigidNormalW
            } else {
                MeshSkin::RigidMesh
            };
            MeshRig { skin, node: mesh.node_index }
        };
        rig.meshes = flver.meshes.iter().map(mesh_rig).collect();
        Ok(rig)
    }

    /// Fails if a node's parent doesn't exist or is below the node itself.
    pub fn from_flver0(flver: &Flver0) -> Result<Self> {
        let mut rig = Self::from_nodes(&flver.nodes, &flver.dummies)?;
        let mesh_rig = |mesh: &flver0::Mesh| {
            let skin = if mesh.dynamic == 0 {
                // Follows the one node that places the vertex in the reference pose, whatever its weights are
                let has_indices = has_bone_indices(flver, mesh);
                let vertex = |vertex| {
                    let node = rigid_vertex_node(mesh, vertex, has_indices);
                    rig.pack(node.map_or([(-1, 0.0); 4], |node| [(node, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]))
                };
                mesh.vertices.iter().map(vertex).collect()
            } else {
                rig.skin(&mesh.vertices, mesh.dynamic == 1, |index| {
                    let index = usize::try_from(index).ok()?;
                    mesh.bone_indices.get(index).map(|&node| node.into())
                })
            };
            MeshRig { skin: MeshSkin::Skinned(skin), node: mesh.node_index.into() }
        };
        rig.meshes = flver.meshes.iter().map(mesh_rig).collect();
        Ok(rig)
    }

    fn from_nodes(nodes: &[Node], dummies: &[Dummy]) -> Result<Self> {
        let parents = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| match usize::try_from(node.parent_index) {
                Ok(parent) if parent < nodes.len() => Ok(Some(parent)),
                Err(_) if node.parent_index == -1 => Ok(None),
                _ => Err(Error::invalid_data(format!(
                    "The model's node {index} has a parent that doesn't exist, {}.",
                    node.parent_index
                ))),
            })
            .collect::<Result<Vec<_>>>()?;
        let order = parents_first(parents.iter().copied());
        let mut position = vec![0; nodes.len()];
        for (at, &node) in order.iter().enumerate() {
            position[node] = at;
        }
        if let Some(node) = (0..nodes.len()).find(|&node| parents[node].is_some_and(|p| position[p] >= position[node]))
        {
            return Err(Error::invalid_data(format!("The model's node {node} is below itself.")));
        }

        let locals: Vec<_> = nodes.iter().map(node_local_transform).collect();
        let mut worlds = vec![Matrix4x4::IDENTITY; nodes.len()];
        for &node in &order {
            worlds[node] = world_matrix(node, &parents, &locals, &worlds);
        }
        let nan = Matrix4x4::from_rows([sb_io::Vector4::splat(f32::NAN); 4]);
        let rig_node = |(index, node): (usize, &Node)| RigNode {
            name: node.name.clone(),
            parent: parents[index],
            local: locals[index],
            reference_world: worlds[index],
            inverse_reference_world: worlds[index].invert().unwrap_or(nan),
        };
        let mut rig = Self {
            nodes: nodes.iter().enumerate().map(rig_node).collect(),
            order,
            meshes: Vec::new(),
            dummies: Vec::new(),
        };
        rig.dummies = dummies.iter().map(|dummy| rig.dummy(dummy)).collect();
        Ok(rig)
    }

    pub fn nodes(&self) -> &[RigNode] {
        &self.nodes
    }

    /// The nodes in an order in which parents come before their children.
    pub fn node_order(&self) -> &[usize] {
        &self.order
    }

    /// The first node with a name.
    pub fn find_node(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }

    /// The first dummy with a reference ID. Several can share one, and the games use them all.
    pub fn find_dummy(&self, reference_id: i32) -> Option<&RigDummy> {
        self.dummies.iter().find(|dummy| dummy.reference_id == reference_id)
    }

    fn node(&self, index: i16) -> Option<(usize, &RigNode)> {
        let index = usize::try_from(index).ok()?;
        Some((index, self.nodes.get(index)?))
    }

    /// A dummy is placed in the reference space of its parent bone, and then follows the bone it is attached to, or the
    /// parent if that is none.
    fn dummy(&self, dummy: &Dummy) -> RigDummy {
        let forward = if dummy.forward == Vector3::ZERO { Vector3::UNIT_Z } else { dummy.forward.normalize() };
        let has_up = dummy.use_upward_vector && dummy.upward != Vector3::ZERO;
        let mut up = if has_up { dummy.upward.normalize() } else { Vector3::UNIT_Y };
        // The two have to span a plane
        if forward.dot(up).abs() > 0.999 {
            up = if forward.y.abs() < 0.9 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
        }

        let parent = self.node(dummy.parent_bone_index);
        let mut offset = create_world(dummy.position, forward, up);
        if let Some((_, parent)) = parent {
            offset = offset * parent.reference_world;
        }
        let followed = self.node(dummy.attach_bone_index).or(parent);
        if let Some((_, node)) = followed {
            offset = offset * node.inverse_reference_world;
        }
        RigDummy { reference_id: dummy.reference_id.into(), node: followed.map(|(index, _)| index), offset }
    }

    /// The skin of vertices with weights. `node_of` gives the node that a bone index of a vertex stands for.
    fn skin(&self, vertices: &[Vertex], has_indices: bool, node_of: impl Fn(i32) -> Option<i32>) -> Vec<SkinVertex> {
        let vertex = |vertex: &Vertex| {
            let mut weights = vertex.bone_weights;
            let mut indices = vertex.bone_indices;
            if !has_indices {
                // Such a vertex gives its one bone in the W of its normal
                indices[0] = vertex.normal_w;
                weights = [1.0, 0.0, 0.0, 0.0];
            } else if weights == [0.0; 4] {
                weights[0] = 1.0;
            }
            self.pack(std::array::from_fn(|i| (node_of(indices[i]).unwrap_or(-1), weights[i])))
        };
        vertices.iter().map(vertex).collect()
    }

    /// Nodes that don't exist get no weight.
    fn pack(&self, bones: [(i32, f32); 4]) -> SkinVertex {
        let bones = bones.map(|(node, weight)| match usize::try_from(node) {
            Ok(index) if index < self.nodes.len() => (node as u32, weight),
            _ => (0, 0.0),
        });
        let [a, b, c, d] = bones;
        let total = a.1 + b.1 + c.1 + d.1;
        let scale = if total > 0.0 { 255.0 / total } else { 0.0 };
        let weight = |(_, weight): (u32, f32)| (weight * scale).round_ties_even() as u8;
        SkinVertex {
            indices01: a.0 | b.0 << 16,
            indices23: c.0 | d.0 << 16,
            weights: u32::from_le_bytes(bones.map(weight)),
            padding: 0,
        }
    }
}

/// Whether the vertices of a FLVER0 mesh have bone indices.
pub fn has_bone_indices(flver: &Flver0, mesh: &flver0::Mesh) -> bool {
    mesh.layout(&flver.materials)
        .is_ok_and(|layout| layout.0.iter().any(|member| member.semantic == LayoutSemantic::BoneIndices))
}

/// The node a vertex of a rigid FLVER0 mesh is attached to, whose space it is in: that of its first bone index through
/// the mesh's bone table, or the mesh's own node if the vertices have no bone indices. `None` if the index is outside
/// the table, and then the vertex stays where it is. The node can be one the model doesn't have.
pub fn rigid_vertex_node(mesh: &flver0::Mesh, vertex: &Vertex, has_bone_indices: bool) -> Option<i32> {
    if !has_bone_indices {
        return Some(mesh.node_index.into());
    }
    let used = mesh.bone_indices.iter().take_while(|&&node| node >= 0);
    used.copied().nth(usize::try_from(vertex.bone_indices[0]).ok()?).map(i32::from)
}

/// The transform from the space of a node to that of its parent, with the rounding of .NET.
pub fn node_local_transform(node: &Node) -> Matrix4x4 {
    Matrix4x4::from_scale(node.scale)
        * Matrix4x4::from_rotation_x(node.rotation.x)
        * Matrix4x4::from_rotation_z(node.rotation.z)
        * Matrix4x4::from_rotation_y(node.rotation.y)
        * Matrix4x4::from_translation(node.translation)
}

/// How far up a node's own matrices are multiplied. No model is anywhere near as deep.
const MAX_DEPTH: usize = 256;

/// Multiplies from the node up. The world matrix of the parent would give the same with less work but for the rounding,
/// so it is only used where the work would get out of hand. `worlds` has those of the nodes above.
fn world_matrix(node: usize, parents: &[Option<usize>], locals: &[Matrix4x4], worlds: &[Matrix4x4]) -> Matrix4x4 {
    let mut world = locals[node];
    let mut above = parents[node];
    for _ in 0..MAX_DEPTH {
        let Some(parent) = above else { return world };
        world = world * locals[parent];
        above = parents[parent];
    }
    above.map_or(world, |parent| world * worlds[parent])
}

/// `Matrix4x4.CreateWorld`
fn create_world(position: Vector3, forward: Vector3, up: Vector3) -> Matrix4x4 {
    let z = (-forward).normalize();
    let x = up.cross(z).normalize();
    let y = z.cross(x);
    Matrix4x4::from_rows([x.extend(0.0), y.extend(0.0), z.extend(0.0), position.extend(1.0)])
}
