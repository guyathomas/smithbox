//! Bone handles operate in model space. Root handles operate in world
//! space. All updates of one drag are relative to the same unedited clip.
use crate::{
    bank,
    keying::{self, ROOT},
};
use sb_clip::editable::{twist_angle, BoneOffset, EditableClip, IkChain, KeyTrack, OffsetKey};
use sb_contract::{DocId, Project, Result};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_resources::animation_data::SkeletonData;
use sb_settings::{GizmosMode, Localization};
use sb_viewport::{Drag, GizmoTarget, Transform};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) struct Target {
    doc: DocId,
    clip: u32,
    bone: i32,
    track: KeyTrack,
    pub frame: i32,
    root: Matrix4x4,
}

#[derive(Clone, Copy)]
pub(super) struct Ik {
    pub reach: bool,
    pub keep_end: bool,
}

impl Default for Ik {
    fn default() -> Self {
        Self { reach: false, keep_end: true }
    }
}

impl Target {
    pub fn for_bone(
        doc: DocId,
        id: u32,
        clip: &EditableClip,
        skeleton: &SkeletonData,
        bone: i32,
        frame: i32,
        root: Matrix4x4,
    ) -> Option<GizmoTarget<Self>> {
        let (track, place) = if bone == ROOT {
            let sample = clip.root_sample_at(frame as f32);
            (
                KeyTrack::Root,
                Transform::new(sample.xyz(), Quaternion::from_axis_angle(clip.up_axis(), sample.w), Vector3::ONE),
            )
        } else {
            let bone = usize::try_from(bone).ok()?;
            let track = clip.bone_tracks(skeleton.bones.len()).get(bone).copied().flatten()?;
            let pose = clip.model_pose(skeleton, frame as f32);
            let p = pose.get(bone)?;
            let rotation = Quaternion::from_rotation_matrix(&root) * p.rotation;
            (KeyTrack::Bone(track), Transform::new(p.translation.transform(&root), rotation, Vector3::ONE))
        };
        Some(GizmoTarget { what: Self { doc, clip: id, bone, track, frame, root }, place, can_be_scaled: false })
    }

    fn to_model(self, mut place: Transform) -> Transform {
        if self.track != KeyTrack::Root && self.root != Matrix4x4::IDENTITY {
            if let Some(inverse) = self.root.invert() {
                place.position = place.position.transform(&inverse);
                place.rotation = (Quaternion::from_rotation_matrix(&self.root).inverse() * place.rotation).normalize();
            }
        }
        place
    }

    fn result(
        self,
        start: &EditableClip,
        skeleton: &SkeletonData,
        others: &[i32],
        place: Transform,
        mode: GizmosMode,
        ik: Ik,
    ) -> Option<(EditableClip, bool)> {
        let place = self.to_model(place);
        let (move_to, turn) = match mode {
            GizmosMode::Translate => (Some(place.position), None),
            GizmosMode::Rotate => (None, Some(place.rotation)),
            _ => return None,
        };
        let frame = self.frame;
        let KeyTrack::Bone(track) = self.track else {
            return Some((start.keyed_root(frame, move_to, turn.map(|q| twist_angle(q, start.up_axis()))), false));
        };
        let bone = usize::try_from(self.bone).ok()?;
        if ik.reach && move_to.is_some() {
            if let Some(limb) = IkChain::new(start, skeleton, bone) {
                return Some((start.keyed_reach(skeleton, &limb, frame, place.position, ik.keep_end), true));
            }
        }
        let mut keyed = start.keyed_to_model_pose(skeleton, bone, track, frame, move_to, turn);
        if !others.is_empty() {
            let before = start.offset_at(self.track, frame as f32);
            let after = keyed.offset_at(self.track, frame as f32);
            let rotation = (after.rotation * before.rotation.inverse()).normalize();
            let shift = after.translation - before.translation;
            let tracks = start.bone_tracks(skeleton.bones.len());
            for &other in others {
                let Some(&Some(t)) = tracks.get(other as usize) else { continue };
                if t == track {
                    continue;
                }
                let t = KeyTrack::Bone(t);
                let offset = start.offset_at(t, frame as f32);
                let offset = BoneOffset {
                    rotation: (rotation * offset.rotation).normalize(),
                    translation: offset.translation + shift,
                };
                keyed = keyed.with_key(t, OffsetKey { frame, offset, ease: None });
            }
        }
        Some((keyed, false))
    }

    fn label(self, words: &Localization, skeleton: &SkeletonData, others: usize, mode: GizmosMode, ik: bool) -> String {
        let rotate = mode == GizmosMode::Rotate;
        if self.bone == ROOT {
            return words
                .format(if rotate { "ANIM_Action_Turn_Root" } else { "ANIM_Action_Move_Root" }, &[&self.frame]);
        }
        let name = &skeleton.bones[self.bone as usize].name;
        if ik {
            return words.format("ANIM_Action_Reach_Bone", &[name, &self.frame]);
        }
        let title = if others == 0 { name.clone() } else { words.format("ANIM_Bones_Several", &[name, &others]) };
        words.format(if rotate { "ANIM_Action_Rotate_Bone" } else { "ANIM_Action_Move_Bone" }, &[&title, &self.frame])
    }
}

/// A newer edit/undo or a changed selection wins over a late pointer
/// release. In particular, never take back another panel's live value.
pub(super) struct Stroke {
    start: Arc<EditableClip>,
    shown: Arc<EditableClip>,
    bones: Vec<i32>,
    ik: Ik,
}
impl Stroke {
    pub fn new(clip: Arc<EditableClip>, bones: Vec<i32>, ik: Ik) -> Self {
        Self { shown: clip.clone(), start: clip, bones, ik }
    }
    pub fn apply(&mut self, p: &mut Project, drag: &Drag<Target>) -> Result<bool> {
        let what = drag.what;
        let Ok(open) = bank::opened(p) else { return Ok(false) };
        if open.doc != what.doc
            || open.selected().map(|s| s.id) != Some(what.clip)
            || keying::selected_bones(p) != self.bones
            || self.bones.first() != Some(&what.bone)
            || !bank::decoded_clip(open, what.clip)?.is_some_and(|clip| Arc::ptr_eq(&clip, &self.shown))
        {
            return Ok(false);
        }
        let skeleton = open.character.skeleton();
        let others = &self.bones[1..];
        let Some((keyed, ik)) = what.result(&self.start, skeleton, others, drag.to, drag.mode, self.ik) else {
            return Ok(false);
        };
        if drag.is_over {
            let name = what.label(&p.shared.get::<Localization>(), skeleton, others.len(), drag.mode, ik);
            if drag.from == drag.to {
                if !Arc::ptr_eq(&self.start, &self.shown) {
                    p.take_back()?;
                }
                return Ok(false);
            }
            bank::edit_clip(p, what.clip, keyed, name)?;
        } else {
            bank::live_clip(p, what.clip, keyed)?;
            self.shown = bank::editable_clip(p, what.clip)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_contract::ProjectType;
    use sb_resources::animation_data::AnimationReader;

    fn fixture() -> (SkeletonData, EditableClip) {
        let hkx = include_bytes!("../../../sb-resources/tests/fixtures/animation_data/clips/ds3_interleaved.hkx.dcx");
        let reader = AnimationReader::new(ProjectType::DS3, Default::default()).unwrap();
        let skeleton = reader.skeleton(hkx, None).unwrap().unwrap();
        let clip = EditableClip::read(&reader, hkx, None, &skeleton).unwrap().unwrap();
        (skeleton, clip)
    }

    #[test]
    fn moving_a_key_under_root_travel_uses_model_space_and_carries_the_delta_to_other_bones() {
        let (s, c) = fixture();
        let tracked = c.bone_tracks(s.bones.len());
        let mut ids = tracked.iter().enumerate().filter_map(|(i, t)| Some((i, (*t)?)));
        let (bone, track) = ids.next().unwrap();
        let (other, other_track) = ids.next().unwrap();
        let root =
            Matrix4x4::from_axis_angle(Vector3::UNIT_Y, 1.1) * Matrix4x4::from_translation(Vector3::new(3., 1., 5.));
        let target = Target::for_bone(DocId(1), 42, &c, &s, bone as i32, 1, root).unwrap();
        let mut end = target.place;
        end.position += Vector3::new(0.5, -0.1, 1.);
        let (solo, _) = target.what.result(&c, &s, &[], end, GizmosMode::Translate, Ik::default()).unwrap();
        let reached = solo.model_pose(&s, 1.)[bone].translation.transform(&root);
        assert!((reached - end.position).length() < 0.0001);
        let (edited, ik) =
            target.what.result(&c, &s, &[other as i32], end, GizmosMode::Translate, Ik::default()).unwrap();
        assert!(!ik);
        let offset = |track| edited.offset_at(KeyTrack::Bone(track), 1.).translation;
        assert_eq!(offset(track), offset(other_track));
        assert_eq!(edited.key_count(), 2);
        assert_eq!(c.key_count(), 0);
    }

    #[test]
    fn root_handles_are_world_space_and_scale_is_not_a_key() {
        let (s, c) = fixture();
        let root = Matrix4x4::from_translation(Vector3::new(3., 1., 5.));
        let target = Target::for_bone(DocId(1), 42, &c, &s, ROOT, 1, root).unwrap();
        assert!(!target.can_be_scaled);
        let mut end = target.place;
        end.position = Vector3::new(2., 4., -3.);
        let (edited, _) = target.what.result(&c, &s, &[], end, GizmosMode::Translate, Ik::default()).unwrap();
        assert!((edited.root_sample_at(1.).xyz() - end.position).length() < 0.0001);
        assert!(target.what.result(&c, &s, &[], end, GizmosMode::Scale, Ik::default()).is_none());
    }
}
