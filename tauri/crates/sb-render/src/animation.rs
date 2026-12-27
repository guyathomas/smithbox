//! Models that play animations. C#: `ModelAnimator`. See `docs/formats/renderer-animation.md`.
//!
//! An [`Animator`] works out where the nodes of a model are, and gives the graphics card their matrices. A
//! [`MeshProxy`](crate::mesh_proxies::MeshProxy) draws a model so once its source has [`Animator::pose`].

use std::sync::Arc;

use parking_lot::Mutex;
use sb_io::{Matrix4x4, Vector3};
use sb_resources::animation_data::{
    product, AnimationPackage, Clip, MeshRig, MeshSkin, ModelPose, ModelRig, PoseLayer, RootMotionScale, SkeletonData,
    SkinVertex,
};

use crate::flver_model::NODE_SIZE;
use crate::gpu_core::{BufferSlot, OutOfMemory};
use crate::mesh_proxies::{MeshPose, PosedMesh};
use crate::scene_core::SceneResources;

const SKIN_VERTEX_SIZE: u64 = size_of::<SkinVertex>() as u64;
/// That the rest of a skin reference is where the skin of the vertices is
const IS_SKINNED: u32 = 1 << 31;
/// The skin reference of vertices that are each in the space of a node
const NODE_IN_NORMAL: u32 = 1;

/// Where the root of a model is while it plays a clip. It moves all nodes, so everything that hangs on them comes along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RootPlacement {
    /// Whether it goes where the clip says. Without that the model stays in its place.
    pub follows_clip: bool,
    pub scale: RootMotionScale,
    /// Turns it around where it is then, in radians, such as a character that follows its target
    pub turn: f32,
    /// Where the clip begins, such as where the last clip of a combo has left the character
    pub offset: Matrix4x4,
}

impl Default for RootPlacement {
    fn default() -> Self {
        Self { follows_clip: false, scale: RootMotionScale::ONE, turn: 0.0, offset: Matrix4x4::IDENTITY }
    }
}

/// Plays clips on a model
pub struct Animator {
    rig: Arc<ModelRig>,
    package: Option<Arc<AnimationPackage>>,
    nodes: Nodes,
    drawn: Arc<DrawnPose>,
    animation: Option<usize>,
    clip: Option<Arc<Clip>>,
    time: f32,
    is_playing: bool,
    layers: Vec<PoseLayer>,
    root: RootPlacement,
    root_motion: Matrix4x4,
    is_changed: bool,
    pub speed: f32,
    pub is_looping: bool,
}

enum Nodes {
    Posed(ModelPose),
    /// A part of a character, which has the bones of the character and no pose of its own
    Following {
        /// The node of the leader that each node moves with
        leaders: Vec<Option<usize>>,
        world: Vec<Matrix4x4>,
    },
}

impl Animator {
    /// Without `resources` it can't be drawn, and is only there for where the nodes are. `skeleton` and `retarget` are those of
    /// [`ModelPose::new`].
    pub fn new(
        resources: Option<&SceneResources>,
        rig: Arc<ModelRig>,
        skeleton: &SkeletonData,
        retarget: Option<&SkeletonData>,
    ) -> Result<Self, OutOfMemory> {
        let pose = ModelPose::new(rig.clone(), skeleton, retarget);
        Self::with(resources, rig, None, Nodes::Posed(pose))
    }

    /// For the animations of a character or asset
    pub fn of_package(
        resources: Option<&SceneResources>,
        rig: Arc<ModelRig>,
        package: Arc<AnimationPackage>,
    ) -> Result<Self, OutOfMemory> {
        let retarget = package.retarget_skeleton().map(|skeleton| &**skeleton);
        let pose = ModelPose::new(rig.clone(), package.skeleton(), retarget);
        Self::with(resources, rig, Some(package), Nodes::Posed(pose))
    }

    /// For a part of a character, such as its armor. It moves when [`follow`](Self::follow) is called. A node that the leader doesn't have
    /// moves with the first one above it that the leader has.
    pub fn following(
        resources: Option<&SceneResources>,
        rig: Arc<ModelRig>,
        leader: &Animator,
    ) -> Result<Self, OutOfMemory> {
        let mut leaders = vec![None; rig.nodes().len()];
        for &index in rig.node_order() {
            let node = &rig.nodes()[index];
            let above = || node.parent.and_then(|parent| leaders.get(parent).copied().flatten());
            leaders[index] = leader.rig.find_node(&node.name).or_else(above);
        }
        let world = rig.nodes().iter().map(|node| node.reference_world).collect();
        Self::with(resources, rig, None, Nodes::Following { leaders, world })
    }

    fn with(
        resources: Option<&SceneResources>,
        rig: Arc<ModelRig>,
        package: Option<Arc<AnimationPackage>>,
        nodes: Nodes,
    ) -> Result<Self, OutOfMemory> {
        Ok(Self {
            drawn: Arc::new(DrawnPose::new(resources, &rig)?),
            rig,
            package,
            nodes,
            animation: None,
            clip: None,
            time: 0.0,
            is_playing: false,
            layers: Vec::new(),
            root: RootPlacement::default(),
            root_motion: Matrix4x4::IDENTITY,
            is_changed: true,
            speed: 1.0,
            is_looping: true,
        })
    }

    pub fn rig(&self) -> &Arc<ModelRig> {
        &self.rig
    }

    pub fn package(&self) -> Option<&Arc<AnimationPackage>> {
        self.package.as_ref()
    }

    /// For the sources of proxies that draw the model. After the nodes have moved,
    /// [refresh](crate::mesh_proxies::MeshProxy::refresh) the proxies if [`has_rigid_meshes`](Self::has_rigid_meshes) says so.
    pub fn pose(&self) -> Arc<dyn MeshPose> {
        self.drawn.clone()
    }

    /// Whether meshes hang on a node as a whole. Where those are is with their instances, which have to be told of each pose. All others
    /// find their nodes by themselves.
    pub fn has_rigid_meshes(&self) -> bool {
        self.rig.meshes.iter().any(|mesh| mesh.skin == MeshSkin::RigidMesh)
    }

    /// The number in the package of what [`play_animation`](Self::play_animation) began
    pub fn animation(&self) -> Option<usize> {
        self.animation
    }

    pub fn clip(&self) -> Option<&Arc<Clip>> {
        self.clip.as_ref()
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    /// In seconds
    pub fn time(&self) -> f32 {
        self.time
    }

    /// In seconds
    pub fn duration(&self) -> f32 {
        self.clip.as_ref().map_or(0.0, |clip| clip.duration)
    }

    pub fn frame(&self) -> f32 {
        let length = self.clip.as_ref().map_or(0.0, |clip| clip.frame_duration);
        if length > 0.0 {
            self.time / length
        } else {
            0.0
        }
    }

    /// How many nodes have a bone in the skeleton
    pub fn mapped_node_count(&self) -> usize {
        match &self.nodes {
            Nodes::Posed(pose) => pose.mapped_node_count(),
            Nodes::Following { .. } => 0,
        }
    }

    /// Where each node is in the model, as of the last [`update`](Self::update) or [`follow`](Self::follow)
    pub fn node_world(&self) -> &[Matrix4x4] {
        match &self.nodes {
            Nodes::Posed(pose) => pose.node_world(),
            Nodes::Following { world, .. } => world,
        }
    }

    /// How a node has moved from where it is without an animation
    pub fn node_delta(&self, node: usize) -> Matrix4x4 {
        product(&self.rig.nodes()[node].inverse_reference_world, &self.node_world()[node])
    }

    /// How the whole model was moved by its [root](Self::set_root)
    pub fn root_motion(&self) -> Matrix4x4 {
        self.root_motion
    }

    pub fn root(&self) -> RootPlacement {
        self.root
    }

    pub fn set_root(&mut self, root: RootPlacement) {
        self.is_changed |= self.root != root;
        self.root = root;
    }

    /// Clips over and under the one that is played. See [`layer_frame`] for their frames.
    pub fn set_layers(&mut self, layers: Vec<PoseLayer>) {
        if self.layers != layers {
            self.layers = layers;
            self.is_changed = true;
        }
    }

    /// Shows the start of a clip, bound to the skeleton of this animator. It stands still until [`set_playing`](Self::set_playing).
    pub fn show_clip(&mut self, clip: Arc<Clip>) {
        self.animation = None;
        self.begin(clip, false);
    }

    /// Plays an animation of the package. False if there is none that can be read: what was there before goes on.
    pub fn play_animation(&mut self, animation: usize) -> bool {
        let Some(clip) = self.package.as_ref().and_then(|package| package.clip(animation)) else { return false };
        self.animation = Some(animation);
        self.begin(clip, true);
        true
    }

    fn begin(&mut self, clip: Arc<Clip>, is_playing: bool) {
        self.clip = Some(clip);
        self.time = 0.0;
        self.is_playing = is_playing;
        self.is_changed = true;
    }

    pub fn set_playing(&mut self, is_playing: bool) {
        self.is_playing = is_playing && self.clip.is_some();
    }

    /// Goes to a time of the clip
    pub fn seek(&mut self, time: f32) {
        self.time = within(time, self.duration());
        self.is_changed = true;
    }

    /// Lets time go on. True if the nodes have moved.
    pub fn update(&mut self, seconds: f32) -> bool {
        if self.is_playing {
            self.advance(seconds * self.speed);
        }
        let is_changed = std::mem::take(&mut self.is_changed);
        if is_changed {
            self.apply();
        }
        is_changed
    }

    fn advance(&mut self, seconds: f32) {
        let duration = self.duration();
        if duration.is_nan() || duration <= 0.0 {
            return;
        }
        self.time += seconds;
        self.is_changed = true;
        if self.is_looping {
            self.time %= duration;
            if self.time < 0.0 {
                self.time += duration;
            }
        } else if self.time >= duration || self.time < 0.0 {
            self.time = within(self.time, duration);
            self.is_playing = false;
        }
    }

    fn apply(&mut self) {
        let last = self.clip.as_ref().map_or(0, |clip| clip.frame_count.saturating_sub(1));
        let frame = self.frame().min(last as f32);
        let Nodes::Posed(pose) = &mut self.nodes else { return };
        pose.apply(self.clip.as_deref(), frame, &self.layers);

        let RootPlacement { follows_clip, scale, turn, offset } = self.root;
        let of_clip = self.clip.as_ref().and_then(|clip| clip.root_motion.as_ref()).filter(|_| follows_clip);
        let mut root = of_clip.map_or(Matrix4x4::IDENTITY, |motion| motion.sample(self.time, scale));
        if turn != 0.0 {
            let place = root.translation();
            let turned = Matrix4x4::from_translation(Vector3::ZERO - place) * Matrix4x4::from_rotation_y(turn);
            root = root * (turned * Matrix4x4::from_translation(place));
        }
        if offset != Matrix4x4::IDENTITY {
            root = root * offset;
        }
        if root != Matrix4x4::IDENTITY {
            pose.node_world_mut().iter_mut().for_each(|world| *world = product(world, &root));
        }
        self.root_motion = root;
        let nodes = self.rig.nodes().iter().zip(pose.node_world());
        let deltas: Vec<_> = nodes.map(|(node, world)| product(&node.inverse_reference_world, world)).collect();
        self.drawn.write(&self.rig, &deltas, pose.node_world());
    }

    /// Takes the pose of the character that this is a part of. Call it whenever that has moved.
    pub fn follow(&mut self, leader: &Animator) {
        let Nodes::Following { leaders, world } = &mut self.nodes else { return };
        let moved = |leading: &Option<usize>| leading.map_or(Matrix4x4::IDENTITY, |leading| leader.node_delta(leading));
        let deltas: Vec<_> = leaders.iter().map(moved).collect();
        for ((world, node), delta) in world.iter_mut().zip(self.rig.nodes()).zip(&deltas) {
            *world = product(&node.reference_world, delta);
        }
        self.drawn.write(&self.rig, &deltas, world);
    }
}

/// The frame of a clip at a time, for a [`PoseLayer`]
pub fn layer_frame(clip: &Clip, time: f32) -> f32 {
    if clip.frame_duration > 0.0 {
        within(time / clip.frame_duration, clip.frame_count.saturating_sub(1) as f32)
    } else {
        0.0
    }
}

/// A file can say that a clip has no length, or less
fn within(time: f32, end: f32) -> f32 {
    time.min(end).max(0.0)
}

/// What is on the graphics card of a pose. The proxies have it too, so it stays there while they draw it.
struct DrawnPose {
    /// How each node has moved, and then where each is
    bones: Option<BufferSlot>,
    skin: Option<BufferSlot>,
    node_count: usize,
    meshes: Vec<PosedKind>,
    /// Where the nodes are that whole meshes hang on, by the number of the mesh
    rigid: Mutex<Vec<Option<Matrix4x4>>>,
}

#[derive(Debug, Clone, Copy)]
enum PosedKind {
    /// Where its skin begins, in vertices
    Skinned(u32),
    NodeInNormal,
    Rigid,
}

impl DrawnPose {
    fn new(resources: Option<&SceneResources>, rig: &ModelRig) -> Result<Self, OutOfMemory> {
        let mut skin = Vec::new();
        let kind = |mesh: &MeshSkin| match mesh {
            MeshSkin::Skinned(vertices) => {
                let start = skin.len() as u32;
                skin.extend_from_slice(vertices);
                PosedKind::Skinned(start)
            }
            MeshSkin::RigidNormalW => PosedKind::NodeInNormal,
            MeshSkin::RigidMesh => PosedKind::Rigid,
        };
        let meshes = rig.meshes.iter().map(|mesh| &mesh.skin).map(kind).collect();
        let slot = |bytes: &[u8]| -> Result<_, OutOfMemory> {
            let Some(resources) = resources.filter(|_| !bytes.is_empty()) else { return Ok(None) };
            let slot = resources.bones.allocate(bytes.len() as u64, NODE_SIZE)?;
            slot.write(bytes);
            Ok(Some(slot))
        };
        let skin: Vec<u8> = skin
            .iter()
            .flat_map(|v| [v.indices01, v.indices23, v.weights, v.padding])
            .flat_map(u32::to_le_bytes)
            .collect();
        let node_count = rig.nodes().len();
        let world: Vec<_> = rig.nodes().iter().map(|node| node.reference_world).collect();
        let bones = bytes_of(&vec![Matrix4x4::IDENTITY; node_count], &world);
        Ok(Self {
            bones: slot(&bones)?,
            skin: slot(&skin)?,
            node_count,
            meshes,
            rigid: Mutex::new(rigid_places(rig, &world)),
        })
    }

    fn write(&self, rig: &ModelRig, deltas: &[Matrix4x4], world: &[Matrix4x4]) {
        if let Some(bones) = &self.bones {
            bones.write(&bytes_of(deltas, world));
        }
        *self.rigid.lock() = rigid_places(rig, world);
    }
}

fn rigid_places(rig: &ModelRig, world: &[Matrix4x4]) -> Vec<Option<Matrix4x4>> {
    let place = |mesh: &MeshRig| {
        let node = usize::try_from(mesh.node).ok().filter(|_| mesh.skin == MeshSkin::RigidMesh)?;
        world.get(node).copied()
    };
    rig.meshes.iter().map(place).collect()
}

fn bytes_of(deltas: &[Matrix4x4], world: &[Matrix4x4]) -> Vec<u8> {
    let rows = deltas.iter().chain(world).flat_map(Matrix4x4::rows);
    rows.flat_map(|row| [row.x, row.y, row.z, row.w]).flat_map(f32::to_le_bytes).collect()
}

impl MeshPose for DrawnPose {
    fn mesh(&self, number: usize, first_vertex: u32) -> Option<PosedMesh> {
        let first_bone = self.bones.as_ref()?.index(NODE_SIZE);
        Some(match self.meshes.get(number)? {
            PosedKind::Skinned(start) => {
                // The shader adds the number of the vertex, in which its place in the buffer is already. The sum only has to be right
                // without the highest bit.
                let start = self.skin.as_ref()?.index(SKIN_VERTEX_SIZE) + start;
                PosedMesh { first_bone, skin: start.wrapping_sub(first_vertex) | IS_SKINNED, transform: None }
            }
            PosedKind::NodeInNormal => {
                PosedMesh { first_bone: first_bone + self.node_count as u32, skin: NODE_IN_NORMAL, transform: None }
            }
            PosedKind::Rigid => PosedMesh { first_bone: 0, skin: 0, transform: self.rigid.lock()[number] },
        })
    }
}
