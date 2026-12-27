//! Evaluates clips into the matrices of a model's nodes.

use std::collections::HashMap;
use std::sync::Arc;

use sb_anim::QsTransform;
use sb_io::numerics::Matrix4x4;
use sb_io::{Quaternion, Vector3};

use super::{BlendMode, Clip, ModelRig, SkeletonData};

/// A clip laid over the one a model plays.
#[derive(Debug, Clone)]
pub struct PoseLayer {
    /// Bound to the same skeleton.
    pub clip: Arc<Clip>,
    pub frame: f32,
    /// How much of the layer there is, from 0 to 1. More than 1 only strengthens the movement of an additive layer.
    pub weight: f32,
    /// Whether the movement adds to the pose, as for a breathing or flinch layer, rather than the pose crossfading to
    /// it.
    pub additive: bool,
    /// How much of the layer each bone of the skeleton takes, from 0 to 1, as the bone mask of a Havok behavior. Bones
    /// past the end take none. `None` for every bone in full.
    pub bone_weights: Option<Arc<[f32]>>,
    /// The layer lies under the playing clip and poses only the bones the clip has no track for, as a behavior layer
    /// before the one that plays the clip does.
    pub underlay: bool,
}

impl PoseLayer {
    /// The layer's weight on a bone.
    pub fn weight_of(&self, bone: usize) -> f32 {
        match &self.bone_weights {
            None => self.weight,
            Some(weights) => weights.get(bone).map_or(0.0, |weight| self.weight * weight),
        }
    }
}

/// Compares the clips and masks by their address, so that finding out whether a pose has to be made again is cheap.
impl PartialEq for PoseLayer {
    fn eq(&self, other: &Self) -> bool {
        let same_mask = match (&self.bone_weights, &other.bone_weights) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        Arc::ptr_eq(&self.clip, &other.clip)
            && same_mask
            && self.frame == other.frame
            && self.weight == other.weight
            && self.additive == other.additive
            && self.underlay == other.underlay
    }
}

/// The pose of a model. The nodes of a FLVER follow the bones of the Havok skeleton with the same names. All others
/// hang off their parents.
#[derive(Debug, Clone)]
pub struct ModelPose {
    rig: Arc<ModelRig>,
    /// Parents come before their children.
    bones: Vec<PosedBone>,
    /// Which of `bones` each node follows.
    node_bones: Vec<Option<usize>>,
    node_world: Vec<Matrix4x4>,
}

#[derive(Debug, Clone)]
struct PosedBone {
    /// The bone's index in the skeleton.
    index: usize,
    /// The parent's place in the order. `None` also if it isn't before the bone, which takes a loop of parents.
    parent: Option<usize>,
    reference: QsTransform,
    /// From the reference pose of the clips' skeleton to that of the model's own.
    translation_offset: Vector3,
    /// The model space transform without the scale, which adds up apart from the rest so that it doesn't shear the
    /// bones below.
    rotation_translation: Matrix4x4,
    scale: Vector3,
}

impl ModelPose {
    /// `skeleton` is the one the clips are bound to. `retarget` is the model's own if the clips are those of another
    /// character: then the bones keep the lengths they have in it, so that the model isn't stretched to the proportions
    /// of the other.
    pub fn new(rig: Arc<ModelRig>, skeleton: &SkeletonData, retarget: Option<&SkeletonData>) -> Self {
        let order = skeleton.order();
        let mut place = vec![usize::MAX; skeleton.bones.len()];
        let mut bones: Vec<PosedBone> = Vec::with_capacity(order.len());
        for index in order {
            place[index] = bones.len();
            let bone = &skeleton.bones[index];
            let parent = bone.parent.and_then(|parent| place.get(parent).copied());
            bones.push(PosedBone {
                index,
                parent: parent.filter(|&parent| parent < bones.len()),
                reference: bone.reference_pose,
                translation_offset: Vector3::ZERO,
                rotation_translation: Matrix4x4::IDENTITY,
                scale: Vector3::ONE,
            });
        }

        let mut by_name = HashMap::new();
        for (index, bone) in skeleton.bones.iter().enumerate() {
            by_name.entry(&*bone.name).or_insert(place[index]);
        }
        for own in retarget.iter().flat_map(|skeleton| &skeleton.bones) {
            if let Some(&bone) = by_name.get(&*own.name) {
                let bone = &mut bones[bone];
                bone.translation_offset = own.reference_pose.translation - bone.reference.translation;
                bone.reference.translation += bone.translation_offset;
            }
        }

        let node_bones = rig.nodes().iter().map(|node| by_name.get(&*node.name).copied()).collect();
        let node_world = rig.nodes().iter().map(|node| node.reference_world).collect();
        Self { rig, bones, node_bones, node_world }
    }

    pub fn rig(&self) -> &Arc<ModelRig> {
        &self.rig
    }

    /// The model space matrix of every node of the model. The reference pose until the first [`apply`](Self::apply).
    pub fn node_world(&self) -> &[Matrix4x4] {
        &self.node_world
    }

    /// To move nodes on top of the pose, until the next [`apply`](Self::apply).
    pub fn node_world_mut(&mut self) -> &mut [Matrix4x4] {
        &mut self.node_world
    }

    /// How many nodes have a bone with their name.
    pub fn mapped_node_count(&self) -> usize {
        self.node_bones.iter().flatten().count()
    }

    /// Poses the model with a clip, and with other clips laid over it in order: normal layers crossfade the pose so far
    /// toward them, additive ones add their movement on top. Without a clip, the layers go over the reference pose.
    pub fn apply(&mut self, clip: Option<&Clip>, frame: f32, layers: &[PoseLayer]) {
        for at in 0..self.bones.len() {
            let (above, rest) = self.bones.split_at_mut(at);
            let bone = &mut rest[0];
            let mut local = bone.sample(clip, frame);
            if !layers.is_empty() {
                if clip.is_none_or(|clip| clip.track_of(bone.index).is_none()) {
                    local = bone.apply_underlays(local, layers);
                }
                local = bone.apply_layers(local, layers);
            }

            let rotation = Matrix4x4::from_quaternion(local.rotation.normalize());
            bone.rotation_translation = product(&rotation, &Matrix4x4::from_translation(local.translation));
            bone.scale = local.scale;
            if let Some(parent) = bone.parent {
                bone.rotation_translation = product(&bone.rotation_translation, &above[parent].rotation_translation);
                bone.scale *= above[parent].scale;
            }
        }

        for &index in self.rig.node_order() {
            let node = &self.rig.nodes()[index];
            self.node_world[index] = match (self.node_bones[index], node.parent) {
                (Some(bone), _) => {
                    let bone = &self.bones[bone];
                    product(&Matrix4x4::from_scale(bone.scale), &bone.rotation_translation)
                }
                (None, Some(parent)) => product(&node.local, &self.node_world[parent]),
                (None, None) => node.local,
            };
        }
    }
}

impl PosedBone {
    /// The bones a clip has no track for take the underlays, crossfaded in order from the reference pose.
    fn apply_underlays(&self, mut local: QsTransform, layers: &[PoseLayer]) -> QsTransform {
        for layer in layers.iter().filter(|layer| layer.underlay && !layer.additive) {
            let weight = at_most_one(layer.weight_of(self.index));
            // A weight that is NaN counts, as in the C#
            if weight <= 0.0 || layer.clip.track_of(self.index).is_none() {
                continue;
            }
            local = crossfade(&local, &self.sample(Some(&layer.clip), layer.frame), weight);
        }
        local
    }

    /// In order, as the layers of a behavior: a crossfade from the last clip comes first, so that additive movement
    /// goes on the blended pose.
    fn apply_layers(&self, mut local: QsTransform, layers: &[PoseLayer]) -> QsTransform {
        for layer in layers.iter().filter(|layer| !layer.underlay) {
            let weight = layer.weight_of(self.index);
            let Some(track) = layer.clip.track_of(self.index) else { continue };
            if weight <= 0.0 {
                continue;
            }
            if !layer.additive {
                local = crossfade(&local, &self.sample(Some(&layer.clip), layer.frame), at_most_one(weight));
                continue;
            }

            let delta = self.movement(&layer.clip, track, layer.frame);
            let rotation = Quaternion::IDENTITY.slerp(delta.rotation, at_most_one(weight));
            local = QsTransform {
                translation: local.translation + delta.translation * weight,
                rotation: match layer.clip.blend_mode {
                    BlendMode::AdditiveParentSpace => rotation * local.rotation,
                    _ => local.rotation * rotation,
                },
                scale: local.scale * Vector3::ONE.lerp(delta.scale, at_most_one(weight)),
            };
        }
        local
    }

    /// How far a clip moves the bone from its rest pose. An additive clip has just that. A normal one is taken relative
    /// to the reference pose.
    fn movement(&self, clip: &Clip, track: usize, frame: f32) -> QsTransform {
        let sampled = clip.sample(track, frame);
        if clip.blend_mode != BlendMode::Normal {
            return sampled;
        }
        let reference = &self.reference;
        let ratio = |value: f32, reference: f32| if reference != 0.0 { value / reference } else { 1.0 };
        QsTransform {
            translation: sampled.translation + self.translation_offset - reference.translation,
            rotation: reference.rotation.inverse() * sampled.rotation,
            scale: Vector3::new(
                ratio(sampled.scale.x, reference.scale.x),
                ratio(sampled.scale.y, reference.scale.y),
                ratio(sampled.scale.z, reference.scale.z),
            ),
        }
    }

    /// The local transform a clip gives the bone, or its rest pose if the clip has no track for it.
    fn sample(&self, clip: Option<&Clip>, frame: f32) -> QsTransform {
        let reference = &self.reference;
        let Some((clip, track)) = clip.and_then(|clip| Some((clip, clip.track_of(self.index)?))) else {
            return *reference;
        };
        let sampled = clip.sample(track, frame);
        let rotation = match clip.blend_mode {
            BlendMode::Normal => {
                return QsTransform { translation: sampled.translation + self.translation_offset, ..sampled }
            }
            BlendMode::AdditiveChildSpace => reference.rotation * sampled.rotation,
            BlendMode::AdditiveParentSpace => sampled.rotation * reference.rotation,
        };
        QsTransform {
            translation: reference.translation + sampled.translation,
            rotation,
            scale: reference.scale * sampled.scale,
        }
    }
}

fn crossfade(from: &QsTransform, to: &QsTransform, weight: f32) -> QsTransform {
    QsTransform {
        translation: from.translation.lerp(to.translation, weight),
        rotation: from.rotation.slerp(to.rotation, weight),
        scale: from.scale.lerp(to.scale, weight),
    }
}

/// `a * b`, with the same bits. These products are most of the work of a pose, and `f32::mul_add` in them is a slow
/// call of a function where the compiler can't count on the instruction for it. Nearly every x86 processor has it,
/// though.
pub fn product(a: &Matrix4x4, b: &Matrix4x4) -> Matrix4x4 {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("fma") {
        // SAFETY: the processor has the feature that the function needs.
        return unsafe { product_fma(a, b) };
    }
    *a * *b
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "fma")]
fn product_fma(a: &Matrix4x4, b: &Matrix4x4) -> Matrix4x4 {
    let [first, second, third, fourth] = b.rows().map(|row| [row.x, row.y, row.z, row.w]);
    Matrix4x4::from_rows(a.rows().map(|row| {
        let column = |i: usize| {
            let sum = second[i].mul_add(row.y, first[i] * row.x);
            fourth[i].mul_add(row.w, third[i].mul_add(row.z, sum))
        };
        sb_io::Vector4::new(column(0), column(1), column(2), column(3))
    }))
}

/// NaN stays NaN, unlike with `f32::min`.
fn at_most_one(weight: f32) -> f32 {
    if weight > 1.0 {
        1.0
    } else {
        weight
    }
}
