//! CameraClip.cs. The file stores positions and rotations in the space of the recorded map.
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};
use sb_settings::json;
use sb_viewport::Transform;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub time: f32,
    pub position: Vector3,
    pub rotation: Quaternion,
}

impl Sample {
    pub fn from_view(time: f32, transform: Transform, to_map: &Matrix4x4) -> Self {
        Self { time, position: transform.position, rotation: transform.rotation.normalize() }.transformed(to_map)
    }

    /// A map may be turned or scaled. Transform two directions, then restore a perpendicular basis.
    pub fn transformed(mut self, matrix: &Matrix4x4) -> Self {
        self.position = self.position.transform(matrix);
        let [forward, up] = self.directions().map(|v| v.transform_normal(matrix));
        self.rotation = rotation_from_view(forward, up, self.rotation);
        self
    }

    fn directions(&self) -> [Vector3; 2] {
        [Vector3::UNIT_Z, Vector3::UNIT_Y].map(|v| v.rotate(self.rotation).normalize())
    }
}

pub fn rotation_from_view(forward: Vector3, up: Vector3, fallback: Quaternion) -> Quaternion {
    let forward_length = forward.length_squared();
    if !forward_length.is_finite() || forward_length < 1e-8 {
        return fallback;
    }
    let z = forward.normalize();
    let x = up.cross(z);
    let side_length = x.length_squared();
    if !side_length.is_finite() || side_length < 1e-8 {
        return fallback;
    }
    let x = x.normalize();
    let y = z.cross(x);
    let basis = Matrix4x4::from_rows([x.extend(0.0), y.extend(0.0), z.extend(0.0), Vector4::UNIT_W]);
    Quaternion::from_rotation_matrix(&basis).normalize()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct CameraClip {
    pub version: u32,
    #[serde(deserialize_with = "text_or_empty")]
    pub name: String,
    #[serde(deserialize_with = "text_or_empty")]
    pub game: String,
    #[serde(deserialize_with = "text_or_empty")]
    pub map_id: String,
    #[serde(deserialize_with = "text_or_empty")]
    pub created: String,
    pub capture_rate: f32,
    pub fov_degrees: f32,
    pub aspect: f32,
    pub smoothed_seconds: f32,
    #[serde(with = "samples")]
    pub samples: Vec<Sample>,
}

// Some C# recordings have an explicit null for an absent name or map.
fn text_or_empty<'de, D: serde::Deserializer<'de>>(input: D) -> std::result::Result<String, D::Error> {
    Ok(Option::<String>::deserialize(input)?.unwrap_or_default())
}

impl Default for CameraClip {
    fn default() -> Self {
        Self {
            version: 1,
            name: String::new(),
            game: String::new(),
            map_id: String::new(),
            created: String::new(),
            capture_rate: 30.0,
            fov_degrees: 60.0,
            aspect: 16.0 / 9.0,
            smoothed_seconds: 0.0,
            samples: Vec::new(),
        }
    }
}

mod samples {
    use super::*;
    use serde::{ser::SerializeSeq, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(samples: &[Sample], serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(samples.len()))?;
        for sample in samples {
            let p = sample.position;
            let q = sample.rotation;
            sequence.serialize_element(&[sample.time, p.x, p.y, p.z, q.x, q.y, q.z, q.w])?;
        }
        sequence.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(reader: D) -> std::result::Result<Vec<Sample>, D::Error> {
        let entries = Vec::<Option<Vec<f32>>>::deserialize(reader)?;
        let mut samples: Vec<_> = entries
            .into_iter()
            .flatten()
            .filter_map(|v| {
                let [time, px, py, pz, x, y, z, w, ..] = v[..] else { return None };
                let rotation = Quaternion::new(x, y, z, w);
                let norm = rotation.length_squared();
                if !norm.is_finite() || norm < 1e-8 || !v.iter().take(8).all(|v| v.is_finite()) {
                    return None;
                }
                Some(Sample { time, position: Vector3::new(px, py, pz), rotation: rotation.normalize() })
            })
            .collect();
        samples.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(samples)
    }
}

impl CameraClip {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let clip: Self = json::from_str(&json::decode(bytes))?;
        if clip.version != 1 {
            return Err(AppError::unsupported("Unsupported camera clip version"));
        }
        Ok(clip)
    }

    pub fn bytes(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|error| AppError::internal(error.to_string()))
    }

    pub fn duration(&self) -> f32 {
        self.samples.last().map_or(0.0, |s| s.time)
    }

    pub fn fov_radians(&self) -> f32 {
        self.fov_degrees * std::f32::consts::PI / 180.0
    }

    /// A cutscene imports the identity pose when a recording has no camera samples.
    pub fn sample_or_origin(&self, time: f32) -> Sample {
        self.sample(time).unwrap_or(Sample { time: 0.0, position: Vector3::ZERO, rotation: Quaternion::IDENTITY })
    }

    /// The opening pose wins at the first timestamp. At repeated interior times use the last sample.
    pub fn sample(&self, time: f32) -> Option<Sample> {
        let first = *self.samples.first()?;
        if !time.is_finite() || time <= first.time {
            return Some(first);
        }
        if time >= self.duration() {
            return self.samples.last().copied();
        }
        let hi = self.samples.partition_point(|sample| sample.time <= time);
        let a = self.samples[hi - 1];
        let b = self.samples[hi];
        let u = (time - a.time) / (b.time - a.time);
        Some(Sample {
            time,
            position: a.position.lerp(b.position, u),
            rotation: a.rotation.slerp(b.rotation, u).normalize(),
        })
    }

    /// Symmetric moving window. It narrows to zero at each end so smoothing never shortens the move.
    pub fn smooth(&mut self, seconds: f32) {
        if self.samples.len() < 3 || !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let radius = seconds / 2.0;
        let original = &self.samples;
        let start = original[0].time;
        let end = self.duration();
        let dirs: Vec<_> = original.iter().map(Sample::directions).collect();
        let averaged = original
            .iter()
            .enumerate()
            .map(|(i, sample)| {
                let time = sample.time;
                let reach = radius.min((time - start).min(end - time));
                let mut position = Vector3::ZERO;
                let mut forward = Vector3::ZERO;
                let mut up = Vector3::ZERO;
                let mut count = 0;
                let before = (0..=i).rev().take_while(|&j| time - original[j].time <= reach);
                let after = (i + 1..original.len()).take_while(|&j| original[j].time - time <= reach);
                for j in before.chain(after) {
                    position += original[j].position;
                    forward += dirs[j][0];
                    up += dirs[j][1];
                    count += 1;
                }
                Sample {
                    time,
                    position: position / count as f32,
                    rotation: rotation_from_view(forward, up, sample.rotation),
                }
            })
            .collect();
        self.samples = averaged;
        self.smoothed_seconds = seconds;
    }
}
