//! Skeletons in an HKT carry their actor's name on every bone. Only
//! that exact prefix comes off for matching the model's FLVER nodes.
//! Effects can sample the same actor at times other than the current frame.
use super::timing::Visibility;
use crate::core::{
    cast::CastEntry,
    placement::{root_of, Placement},
};
use crate::ui::scene::{Actor, Scene};
use sb_io::Matrix4x4;
use sb_resources::animation_data::{ModelRig, SceneTrack, SkeletonData};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone)]
pub(super) struct Role {
    pub id: u32,
    pub event: Option<u32>,
    pub name: String,
    pub model: Option<String>,
    pub track: Option<Arc<SceneTrack>>,
    pub visible: Visibility,
    pub cast: Option<CastEntry>,
    pub dress_as_player: bool,
    pub chara_init: i32,
    pub animation: Option<u32>,
}
impl Role {
    pub fn of(actor: &Actor<'_>, scene: &Scene<'_>) -> Self {
        let resource = actor.resource;
        let visible = scene.cut.events().filter(|event| event.resource.id() == Some(resource.id)).collect();
        Self {
            id: resource.id,
            event: scene.cut.events().find(|e| e.resource.id() == Some(resource.id)).map(|e| e.id),
            name: resource.data.name.clone(),
            model: actor.model.clone(),
            track: actor.track.cloned(),
            visible,
            cast: actor.cast.cloned(),
            dress_as_player: actor.is_human() && actor.equip.map_or_else(|| actor.is_player(), |value| value != 2),
            chara_init: actor.cast.filter(|_| actor.equip.is_none()).map_or(-1, |c| c.chara_init),
            animation: resource.parent.id(),
        }
    }
    pub fn cut_root(&self, placements: &[Placement], frame: f32) -> Matrix4x4 {
        root_of(placements, self.animation, frame)
    }
    pub fn root(&self, frame: f32, cut_root: Matrix4x4) -> Matrix4x4 {
        self.track.as_ref().map_or(cut_root, |track| bone_world(track, 0, frame) * cut_root)
    }
}
pub(super) fn without_prefix(track: &SceneTrack) -> SkeletonData {
    let mut skeleton = track.skeleton.clone();
    let prefix = format!("{}_", skeleton.name);
    for bone in &mut skeleton.bones {
        if let Some(name) = bone.name.strip_prefix(&prefix) {
            bone.name = name.to_owned();
        }
    }
    skeleton
}

/// Rotation and translation propagate down the chain. Scale accumulates
/// separately, as in CutsceneSkeletonPose.BoneWorld and ModelPose.
pub(super) fn bone_world(track: &SceneTrack, bone: usize, frame: f32) -> Matrix4x4 {
    let bones = &track.skeleton.bones;
    let mut chain = [0usize; 256];
    let mut count = 0;
    let mut next = Some(bone);
    while let Some(i) = next.filter(|i| *i < bones.len() && count < chain.len().min(bones.len())) {
        chain[count] = i;
        count += 1;
        next = bones[i].parent;
    }
    let clip = track.clip.as_ref();
    let last = clip.map_or(0, |c| c.frame_count.saturating_sub(1)) as f32;
    let mut local = Matrix4x4::IDENTITY;
    let mut scale = sb_io::Vector3::ONE;
    for &i in chain[..count].iter().rev() {
        let pose =
            clip.and_then(|c| Some(c.sample(c.track_of(i)?, frame.clamp(0., last)))).unwrap_or(bones[i].reference_pose);
        local = pose.matrix() * local;
        scale *= pose.scale;
    }
    Matrix4x4::from_scale(scale) * local
}

#[derive(Clone)]
pub(super) struct Anchors {
    rig: Arc<ModelRig>,
    bones: Vec<Option<usize>>,
}
impl Anchors {
    pub fn for_rig(rig: Arc<ModelRig>, skeleton: &SkeletonData) -> Self {
        let mut by_name = HashMap::new();
        for (i, bone) in skeleton.bones.iter().enumerate() {
            by_name.entry(&bone.name).or_insert(i);
        }
        let bones = rig.nodes().iter().map(|node| by_name.get(&node.name).copied()).collect();
        Self { rig, bones }
    }
    pub fn mesh_world(&self, actor: &Role, frame: f32, root: Matrix4x4) -> Matrix4x4 {
        if self.bones.iter().all(Option::is_none) {
            actor.root(frame, root)
        } else {
            root
        }
    }
    pub fn at(&self, actor: &Role, dummy: i32, frame: f32, root: Matrix4x4) -> Matrix4x4 {
        let Some((d, track)) = self.rig.find_dummy(dummy).filter(|_| dummy >= 0).zip(actor.track.as_ref()) else {
            return actor.root(frame, root);
        };
        let mesh = self.mesh_world(actor, frame, root);
        let Some(node) = d.node else {
            return d.offset * mesh;
        };
        if let Some(&Some(bone)) = self.bones.get(node) {
            d.offset * bone_world(track, bone, frame) * root
        } else {
            let rest = self.rig.nodes().get(node).map_or(Matrix4x4::IDENTITY, |n| n.reference_world);
            d.offset * rest * mesh
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_anim::QsTransform;
    use sb_io::Vector3;
    use sb_resources::animation_data::Bone;
    #[test]
    fn roots_keep_their_name_and_parent_scale_does_not_move_the_child() {
        let parent = Bone {
            name: "c1000_0000".to_owned(),
            parent: None,
            reference_pose: QsTransform {
                translation: Vector3::UNIT_X,
                scale: Vector3::ONE * 3.,
                ..QsTransform::IDENTITY
            },
        };
        let child = Bone {
            name: "c1000_0000_L_Hand".into(),
            parent: Some(0),
            reference_pose: QsTransform {
                translation: Vector3::UNIT_Y,
                scale: Vector3::ONE * 2.,
                ..QsTransform::IDENTITY
            },
        };
        let mut track = SceneTrack {
            skeleton: SkeletonData { name: parent.name.clone(), bones: vec![parent, child], ..Default::default() },
            clip: None,
        };
        let clean = without_prefix(&track);
        assert_eq!(clean.bones[0].name, "c1000_0000");
        assert_eq!(clean.bones[1].name, "L_Hand");
        let world = bone_world(&track, 1, 100.);
        assert_eq!(world.translation(), Vector3::new(1., 1., 0.));
        assert_eq!(Vector3::UNIT_X.transform_normal(&world), Vector3::UNIT_X * 6.);
        track.skeleton.bones[0].parent = Some(1);
        assert_eq!(bone_world(&track, 1, 100.), world);
        assert_eq!(bone_world(&track, 2, 100.), Matrix4x4::IDENTITY);
    }
}
