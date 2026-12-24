//! A camera as the cut's Havok file has it.

use std::f32::consts::PI;

use sb_anim::QsTransform;
use sb_resources::animation_data::{Clip, SceneTrack, SkeletonData};
use sb_settings::Settings;

use super::CameraPose;

/// The skeleton and the clip of a camera. It has one bone, and its field of view in a float slot like `cam0010_FOV`.
#[derive(Debug, Clone, Copy)]
pub struct BaseCamera<'a> {
    skeleton: &'a SkeletonData,
    clip: Option<&'a Clip>,
    fov_slot: Option<usize>,
    /// In radians, for a camera that has none.
    default_fov: f32,
}

impl<'a> BaseCamera<'a> {
    pub fn new(track: &'a SceneTrack, default_fov: f32) -> Self {
        let fov_slot = fov_slot(&track.skeleton);
        Self { skeleton: &track.skeleton, clip: track.clip.as_ref(), fov_slot, default_fov }
    }

    pub fn pose(&self, frame: f32) -> CameraPose {
        let last = self.clip.map_or(0, |clip| clip.frame_count.saturating_sub(1));
        let frame = frame.clamp(0.0, last as f32);
        let moved = self.clip.and_then(|clip| Some(clip.sample(clip.track_of(0)?, frame)));
        let still = || self.skeleton.bones.first().map_or(QsTransform::IDENTITY, |bone| bone.reference_pose);
        let fov = self.clip.zip(self.fov_slot).map(|(clip, slot)| clip.sample_slot(self.skeleton, slot, frame));
        CameraPose { bone: moved.unwrap_or_else(still), fov: fov.unwrap_or(self.default_fov) }
    }
}

pub(super) fn fov_slot(skeleton: &SkeletonData) -> Option<usize> {
    let is_fov = |name: &str| name.len() >= 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b"_FOV");
    skeleton.float_slots.iter().position(|slot| is_fov(&slot.name))
}

fn is_horizontal(settings: &Settings, aspect: f32) -> bool {
    settings.cutscene_editor.CutsceneEditor_Camera_Fov_Is_Horizontal && aspect > 0.0
}

/// The vertical field of view that a file's one is in a picture of this aspect ratio, in radians.
pub fn vertical_fov(fov: Option<f32>, aspect: f32, settings: &Settings) -> f32 {
    let fov = fov.filter(|fov| *fov > 0.001 && *fov < PI);
    let fov = fov.unwrap_or(settings.viewport.Viewport_Camera_FOV * PI / 180.0);
    if is_horizontal(settings, aspect) {
        2.0 * ((fov / 2.0).tan() / aspect).atan()
    } else {
        fov
    }
}

/// The other way round: what a file has for a vertical field of view.
pub fn file_fov(vertical: f32, aspect: f32, settings: &Settings) -> f32 {
    if is_horizontal(settings, aspect) {
        2.0 * ((vertical / 2.0).tan() * aspect).atan()
    } else {
        vertical
    }
}
