//! Playback and per-instance FLVER skinning (`Renderer/Animation/ModelAnimator.cs`).
//!
//! The animator works without graphics too, for editors that only need attachments or the path of a bone.
//! A viewport attaches a [Skin] to the source of a mesh proxy. After [ModelAnimator::update], upload the new
//! matrices with [Skin::update] and refresh the proxy if it has whole meshes that follow a node.
mod skin;
pub use skin::Skin;

use sb_io::Matrix4x4;
use sb_resources::animation_data::{
    product, AnimationPackage, Clip, ModelPose, ModelRig, PoseLayer, RootMotionScale, SkeletonData,
};
use std::sync::Arc;

/// The transforms applied to the whole character, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Movement {
    pub apply_root: bool,
    pub scale: RootMotionScale,
    /// Turn on the spot, in radians.
    pub turn: f32,
    /// Where the last animation left the actor.
    pub offset: Matrix4x4,
}

impl Default for Movement {
    fn default() -> Self {
        Self { apply_root: false, scale: RootMotionScale::ONE, turn: 0.0, offset: Matrix4x4::IDENTITY }
    }
}

impl Movement {
    fn sample(&self, clip: Option<&Clip>, time: f32) -> Matrix4x4 {
        let mut moved = clip
            .filter(|_| self.apply_root)
            .and_then(|clip| clip.root_motion.as_ref())
            .map_or(Matrix4x4::IDENTITY, |root| root.sample(time, self.scale));
        if self.turn != 0.0 {
            let pivot = moved.translation();
            moved = moved
                * (Matrix4x4::from_translation(-pivot)
                    * Matrix4x4::from_rotation_y(self.turn)
                    * Matrix4x4::from_translation(pivot));
        }
        if self.offset != Matrix4x4::IDENTITY {
            moved = moved * self.offset;
        }
        moved
    }
}

/// An animation layer, with the same clock in seconds as playback. The owner advances its clock.
#[derive(Debug, Clone)]
pub struct Layer {
    pub clip: Arc<Clip>,
    pub time: f32,
    pub weight: f32,
    pub additive: bool,
    pub bone_weights: Option<Arc<[f32]>>,
    pub underlay: bool,
}

impl Layer {
    pub fn pose(&self) -> PoseLayer {
        PoseLayer {
            clip: self.clip.clone(),
            frame: frame_of(&self.clip, self.time),
            weight: self.weight,
            additive: self.additive,
            bone_weights: self.bone_weights.clone(),
            underlay: self.underlay,
        }
    }
}

fn frame_of(clip: &Clip, time: f32) -> f32 {
    if clip.frame_duration > 0.0 {
        (time / clip.frame_duration).clamp(0.0, clip.frame_count.saturating_sub(1) as f32)
    } else {
        0.0
    }
}

/// The clock, layers and sampled pose of one instance. A package may be shared by any number of instances.
pub struct ModelAnimator {
    package: Option<Arc<AnimationPackage>>,
    animation: Option<usize>,
    clip: Option<Arc<Clip>>,
    pose: ModelPose,
    layers: Vec<PoseLayer>,
    movement: Movement,
    root_motion: Matrix4x4,
    time: f32,
    pub speed: f32,
    pub looping: bool,
    playing: bool,
    dirty: bool,
}

impl ModelAnimator {
    pub fn new(rig: Arc<ModelRig>, skeleton: &SkeletonData, retarget: Option<&SkeletonData>) -> Self {
        Self {
            package: None,
            animation: None,
            clip: None,
            pose: ModelPose::new(rig, skeleton, retarget),
            layers: Vec::new(),
            movement: Movement::default(),
            root_motion: Matrix4x4::IDENTITY,
            time: 0.0,
            speed: 1.0,
            looping: true,
            playing: false,
            dirty: true,
        }
    }

    pub fn with_package(rig: Arc<ModelRig>, package: Arc<AnimationPackage>) -> Self {
        let mut animator = Self::new(rig, package.skeleton(), package.retarget_skeleton().map(Arc::as_ref));
        animator.package = Some(package);
        animator
    }

    pub fn package(&self) -> Option<&Arc<AnimationPackage>> {
        self.package.as_ref()
    }
    pub fn animation(&self) -> Option<usize> {
        self.animation
    }
    pub fn clip(&self) -> Option<&Arc<Clip>> {
        self.clip.as_ref()
    }
    pub fn duration(&self) -> f32 {
        self.clip.as_ref().map_or(0.0, |clip| clip.duration.max(0.0))
    }
    pub fn time(&self) -> f32 {
        self.time
    }
    pub fn frame(&self) -> f32 {
        self.clip.as_ref().filter(|c| c.frame_duration > 0.0).map_or(0.0, |clip| self.time / clip.frame_duration)
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn rig(&self) -> &Arc<ModelRig> {
        self.pose.rig()
    }
    pub fn mapped_node_count(&self) -> usize {
        self.pose.mapped_node_count()
    }
    pub fn nodes(&self) -> &[Matrix4x4] {
        self.pose.node_world()
    }
    pub fn root_motion(&self) -> Matrix4x4 {
        self.root_motion
    }
    pub fn movement(&self) -> Movement {
        self.movement
    }

    pub fn node_delta(&self, index: usize) -> Option<Matrix4x4> {
        Some(product(&self.rig().nodes().get(index)?.inverse_reference_world, &self.nodes()[index]))
    }

    pub fn dummy(&self, id: i32) -> Option<Matrix4x4> {
        let dummy = self.rig().find_dummy(id)?;
        Some(dummy.node.and_then(|i| self.nodes().get(i)).map_or(dummy.offset, |world| dummy.offset * *world))
    }

    /// Shows a clip given directly, paused at its start.
    pub fn show(&mut self, clip: Option<Arc<Clip>>) {
        self.clip = clip;
        self.animation = None;
        self.time = 0.0;
        self.playing = false;
        self.dirty = true;
    }

    /// Decoding a clip for the first time can take a while. Call on a loading thread, before rendering it.
    /// A missing animation leaves the current one alone.
    pub fn play(&mut self, index: usize) -> bool {
        let Some(clip) = self.package.as_ref().and_then(|package| package.clip(index)) else { return false };
        self.show(Some(clip));
        self.animation = Some(index);
        self.playing = true;
        true
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing && self.clip.is_some();
    }

    pub fn seek(&mut self, seconds: f32) {
        self.time = seconds.max(0.0).min(self.duration());
        self.dirty = true;
    }

    pub fn set_movement(&mut self, movement: Movement) {
        if self.movement != movement {
            self.movement = movement;
            self.dirty = true;
        }
    }

    pub fn set_layers(&mut self, layers: &[Layer]) {
        self.set_pose_layers(layers.iter().map(Layer::pose).collect());
    }

    pub fn set_pose_layers(&mut self, layers: Vec<PoseLayer>) {
        if self.layers != layers {
            self.layers = layers;
            self.dirty = true;
        }
    }

    /// Advances playback by real seconds. Returns whether a new pose was produced.
    pub fn update(&mut self, elapsed: f32) -> bool {
        let duration = self.duration();
        if self.playing && duration > 0.0 {
            let time = self.time + elapsed * self.speed;
            if time.is_finite() {
                self.time = if self.looping {
                    time.rem_euclid(duration)
                } else {
                    if time < 0.0 || time >= duration {
                        self.playing = false
                    }
                    time.clamp(0.0, duration)
                };
                self.dirty = true;
            }
        }
        if !std::mem::take(&mut self.dirty) {
            return false;
        }
        let clip = self.clip.as_deref();
        self.pose.apply(clip, clip.map_or(0.0, |clip| frame_of(clip, self.time)), &self.layers);
        self.root_motion = self.movement.sample(clip, self.time);
        if self.root_motion != Matrix4x4::IDENTITY {
            for node in self.pose.node_world_mut() {
                *node = product(node, &self.root_motion)
            }
        }
        true
    }
}

/// An outfit part shares model space with its character, but not necessarily bone lengths or local frames.
pub struct Follower {
    rig: Arc<ModelRig>,
    leader: Arc<ModelRig>,
    mapping: Vec<Option<usize>>,
    nodes: Vec<Matrix4x4>,
    deltas: Vec<Matrix4x4>,
}

impl Follower {
    pub fn new(rig: Arc<ModelRig>, leader: &ModelAnimator) -> Self {
        let mut mapping = vec![None; rig.nodes().len()];
        for &index in rig.node_order() {
            let node = &rig.nodes()[index];
            mapping[index] = leader.rig().find_node(&node.name).or_else(|| node.parent.and_then(|p| mapping[p]));
        }
        let nodes = rig.nodes().iter().map(|n| n.reference_world).collect();
        let deltas = vec![Matrix4x4::IDENTITY; mapping.len()];
        let mut follower = Self { rig, leader: leader.rig().clone(), mapping, nodes, deltas };
        follower.follow(leader);
        follower
    }

    pub fn rig(&self) -> &Arc<ModelRig> {
        &self.rig
    }
    pub fn nodes(&self) -> &[Matrix4x4] {
        &self.nodes
    }
    pub fn deltas(&self) -> &[Matrix4x4] {
        &self.deltas
    }

    /// Returns false if the character's rig was replaced. Its mapping must be made again.
    pub fn follow(&mut self, leader: &ModelAnimator) -> bool {
        if !Arc::ptr_eq(&self.leader, leader.rig()) {
            return false;
        }
        for (i, &mapped) in self.mapping.iter().enumerate() {
            let delta = mapped.and_then(|index| leader.node_delta(index)).unwrap_or(Matrix4x4::IDENTITY);
            self.nodes[i] = product(&self.rig.nodes()[i].reference_world, &delta);
            self.deltas[i] = delta;
        }
        true
    }
}
