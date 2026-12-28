use std::sync::Arc;

use parking_lot::RwLock;
use sb_io::Matrix4x4;
use sb_resources::animation_data::{product, MeshSkin, ModelRig};

use super::{Follower, ModelAnimator};
use crate::flver_model::NODE_SIZE;
use crate::gpu_core::{BufferPool, BufferSlot, OutOfMemory};
use crate::mesh_proxies::{MeshPose, PosedMesh};

const SKIN_VERTEX: u64 = 16;

/// The ranges of the bone pool owned by a single animated instance. Clones of its Arc keep both ranges
/// alive while a proxy is still drawing them. The animator can be dropped or recreated independently.
pub struct Skin {
    rig: Arc<ModelRig>,
    bones: Option<BufferSlot>,
    skin: Option<BufferSlot>,
    starts: Vec<Option<u32>>,
    /// Only meshes that follow a whole bone have to read the matrices back into instance data.
    rigid: Option<RwLock<Vec<Matrix4x4>>>,
}

impl Skin {
    /// The pool is the `bones` of the scene's resources.
    pub fn new(pool: &Arc<BufferPool>, rig: Arc<ModelRig>) -> Result<Arc<Self>, OutOfMemory> {
        let nodes: Vec<_> = rig.nodes().iter().map(|node| node.reference_world).collect();
        let size = nodes.len() as u64 * 2 * NODE_SIZE;
        let bones = (size > 0).then(|| pool.allocate(size, NODE_SIZE)).transpose()?;
        let mut total = 0;
        let mut has_rigid = false;
        let mut starts = Vec::with_capacity(rig.meshes.len());
        for mesh in &rig.meshes {
            starts.push(match &mesh.skin {
                MeshSkin::Skinned(vertices) if !vertices.is_empty() => {
                    let start = total;
                    total += vertices.len() as u64;
                    Some(start as u32)
                }
                MeshSkin::RigidMesh => {
                    has_rigid = true;
                    None
                }
                _ => None,
            });
        }
        let skin = if total == 0 || bones.is_none() {
            None
        } else {
            let slot = pool.allocate(total * SKIN_VERTEX, NODE_SIZE)?;
            let mut bytes = Vec::with_capacity(slot.size() as usize);
            for mesh in &rig.meshes {
                if let MeshSkin::Skinned(vertices) = &mesh.skin {
                    for v in vertices {
                        bytes.extend(
                            [v.indices01, v.indices23, v.weights, v.padding].into_iter().flat_map(u32::to_le_bytes),
                        );
                    }
                }
            }
            slot.write(&bytes);
            Some(slot)
        };
        let rigid = has_rigid.then(|| RwLock::new(nodes.clone()));
        let result = Arc::new(Self { rig, bones, skin, starts, rigid });
        result.write(&nodes, None);
        Ok(result)
    }

    pub fn has_rigid_meshes(&self) -> bool {
        self.rigid.is_some()
    }

    /// Returns false if the rig has been replaced and a new skin is needed.
    pub fn update(&self, animator: &ModelAnimator) -> bool {
        if !Arc::ptr_eq(&self.rig, animator.rig()) {
            return false;
        }
        self.write(animator.nodes(), None);
        true
    }

    /// For followers the deltas come directly from the leader, even when the part's bind pose is singular.
    pub fn update_part(&self, part: &Follower) -> bool {
        if !Arc::ptr_eq(&self.rig, part.rig()) {
            return false;
        }
        self.write(part.nodes(), Some(part.deltas()));
        true
    }

    /// For a pose that is computed by an editor itself, such as a behavior graph.
    pub fn update_nodes(&self, nodes: &[Matrix4x4]) -> bool {
        if self.rig.nodes().len() != nodes.len() {
            return false;
        }
        self.write(nodes, None);
        true
    }

    fn write(&self, nodes: &[Matrix4x4], deltas: Option<&[Matrix4x4]>) {
        let Some(bones) = &self.bones else { return };
        let deltas = nodes.iter().enumerate().map(|(i, world)| {
            deltas.map_or_else(|| product(&self.rig.nodes()[i].inverse_reference_world, world), |deltas| deltas[i])
        });
        let rows = deltas.chain(nodes.iter().copied()).flat_map(|matrix| matrix.rows());
        let mut bytes = Vec::with_capacity(bones.size() as usize);
        bytes.extend(rows.flat_map(|row| [row.x, row.y, row.z, row.w]).flat_map(f32::to_le_bytes));
        bones.write(&bytes);
        if let Some(rigid) = &self.rigid {
            rigid.write().copy_from_slice(nodes);
        }
    }
}

impl MeshPose for Skin {
    fn mesh(&self, number: usize, first_vertex: u32) -> Option<PosedMesh> {
        let mesh = self.rig.meshes.get(number)?;
        let first_bone = self.bones.as_ref()?.index(NODE_SIZE);
        Some(match &mesh.skin {
            MeshSkin::Skinned(_) => {
                let start = self.skin.as_ref()?.index(SKIN_VERTEX) + self.starts[number]?;
                // The shader adds vertex_index, which includes the offset within the geometry pool.
                let skin = start.wrapping_sub(first_vertex) | 0x8000_0000;
                PosedMesh { first_bone, skin, transform: None }
            }
            MeshSkin::RigidNormalW => {
                PosedMesh { first_bone: first_bone + self.rig.nodes().len() as u32, skin: 1, transform: None }
            }
            MeshSkin::RigidMesh => {
                let transform = self.rigid.as_ref()?.read().get(mesh.node as usize).copied();
                PosedMesh { first_bone: 0, skin: 0, transform }
            }
        })
    }
}
