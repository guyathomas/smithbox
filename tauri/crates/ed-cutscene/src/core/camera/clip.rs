//! Camera clips that the Map Editor recorded, as the keys of a camera.

use std::f32::consts::PI;

use sb_contract::Result;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_settings::json;
use serde::Deserialize;

use super::{Axes, CameraKeys, CameraMode, CameraPose};

/// How the camera of the viewport was moved. It is in the space of the map it was recorded in, which is also that of a
/// cutscene in that map.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraClip {
    /// Samples a second.
    pub capture_rate: f32,
    /// The vertical field of view in degrees.
    pub fov: f32,
    pub aspect: f32,
    /// In the order of their times. The first one is at 0.
    pub samples: Vec<ClipSample>,
}

/// The camera looks along the +Z of its rotation with +Y above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipSample {
    /// In seconds.
    pub time: f32,
    pub position: Vector3,
    pub rotation: Quaternion,
}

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

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ClipJson {
    capture_rate: f32,
    fov_degrees: f32,
    aspect: f32,
    samples: Vec<Option<Vec<f32>>>,
}

impl Default for ClipJson {
    fn default() -> Self {
        Self { capture_rate: 30.0, fov_degrees: 60.0, aspect: 16.0 / 9.0, samples: Vec::new() }
    }
}

impl CameraClip {
    /// From a file of the folder `.smithbox/Camera Clips`.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let json: ClipJson = json::from_str(&json::decode(data))?;
        let samples = json.samples.iter().flatten().filter_map(|numbers| match numbers[..] {
            [time, px, py, pz, x, y, z, w, ..] => {
                let rotation = Quaternion::new(x, y, z, w).normalize();
                Some(ClipSample { time, position: Vector3::new(px, py, pz), rotation })
            }
            _ => None,
        });
        let mut samples: Vec<_> = samples.collect();
        samples.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(Self { capture_rate: json.capture_rate, fov: json.fov_degrees, aspect: json.aspect, samples })
    }

    /// In seconds.
    pub fn duration(&self) -> f32 {
        self.samples.last().map_or(0.0, |sample| sample.time)
    }

    /// The step with which there is about one key for each sample.
    pub fn default_key_step(&self, framerate: f32) -> i32 {
        ((framerate / self.capture_rate.max(1.0)).round_ties_even() as i32).max(1)
    }

    /// The camera at a time. Before the start and after the end it stands still.
    pub fn sample(&self, time: f32) -> ClipSample {
        let next = self.samples.partition_point(|sample| sample.time <= time);
        match (next.checked_sub(1).and_then(|last| self.samples.get(last)), self.samples.get(next)) {
            (Some(a), Some(b)) => {
                let amount = (time - a.time) / (b.time - a.time);
                ClipSample {
                    time,
                    position: a.position.lerp(b.position, amount),
                    rotation: a.rotation.slerp(b.rotation, amount).normalize(),
                }
            }
            (Some(only), None) | (None, Some(only)) => *only,
            (None, None) => ClipSample { time: 0.0, position: Vector3::ZERO, rotation: Quaternion::IDENTITY },
        }
    }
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
        let sample = clip.sample(time_at(frame));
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

impl CameraClip {
    /// The vertical field of view.
    pub fn fov_radians(&self) -> f32 {
        self.fov * PI / 180.0
    }
}
