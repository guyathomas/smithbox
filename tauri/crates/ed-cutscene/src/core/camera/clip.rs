//! Camera clips that the Map Editor recorded, as the keys of a camera.

use ed_preview::clips::CameraClip;
use sb_io::{Matrix4x4, Vector3};

use super::{Axes, CameraKeys, CameraMode, CameraPose};

/// How a clip is put into a cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placing {
    pub start_frame: i32,
    /// Changes the speed so that it ends with the cut. Without it the clip keeps its speed, and what is after the end of the
    /// cut is left out.
    pub fit: bool,
    /// The frames from one key to the next.
    pub key_step: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedKeys {
    pub keys: CameraKeys,
    pub first_frame: i32,
    pub last_frame: i32,
    /// Whether some of the clip was left out.
    pub is_cut_off: bool,
}

/// The step with which there is about one key for each sample.
pub fn default_key_step(clip: &CameraClip, framerate: f32) -> i32 {
    ((framerate / clip.capture_rate.max(1.0)).round_ties_even() as i32).max(1)
}

/// Makes a clip the keys of a camera.
///
/// - `cut_root`: where the camera's animation is in the world at a frame.
/// - `pose`: the camera as it is now, and `base` as it is in the game.
/// - `fov`: what the file has for the clip's field of view, in radians. See [`file_fov`](super::file_fov).
#[allow(clippy::too_many_arguments)]
pub fn import(
    clip: &CameraClip,
    placing: Placing,
    (last_frame, framerate): (i32, f32),
    cut_root: impl Fn(f32) -> Matrix4x4,
    base: impl Fn(f32) -> CameraPose,
    current: Option<&CameraKeys>,
    fov: f32,
    axes: &Axes,
) -> ImportedKeys {
    let last = last_frame.max(0);
    let start = placing.start_frame.clamp(0, last);
    let step = placing.key_step.max(1);
    let recorded_end = start as f32 + clip.duration() * framerate;
    let end = if placing.fit { last } else { last.min(recorded_end.ceil() as i32) };
    let time_at = |frame: i32| match placing.fit {
        false => (frame - start) as f32 / framerate,
        true if end > start => (frame - start) as f32 / (end - start) as f32 * clip.duration(),
        true => 0.0,
    };
    let format = current.map_or_else(Default::default, |keys| keys.format);
    let mut keys = CameraKeys::new(CameraMode::Keyed, format, Vec::new());
    let mut list = Vec::new();
    let mut frame = start;
    loop {
        let sample = clip.sample_or_origin(time_at(frame));
        let at = frame as f32;
        // A cut that is squashed flat has no way back. C# writes NaN then
        let to_cut = cut_root(at).invert().unwrap_or(Matrix4x4::IDENTITY);
        let direction = |axis: Vector3| axis.rotate(sample.rotation).normalize().transform_normal(&to_cut).normalize();
        let base = base(at);
        let mut bone = current.map_or(base, |keys| keys.evaluate(at, base, axes)).bone;
        bone.translation = sample.position.transform(&to_cut);
        bone.rotation = axes.from_view(direction(Vector3::UNIT_Z), direction(Vector3::UNIT_Y));
        list.push(keys.key_for(frame, CameraPose { bone, fov }, base, list.last(), axes));
        if frame >= end {
            break;
        }
        frame = frame.saturating_add(step).min(end);
    }
    keys.set_keys(list);
    let is_cut_off = !placing.fit && recorded_end > last as f32 + 0.5;
    ImportedKeys { keys, first_frame: start, last_frame: end, is_cut_off }
}
