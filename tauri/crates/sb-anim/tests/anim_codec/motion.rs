//! The clips the generator describes: functions of time made of sums and products only, which are the same everywhere.

use crate::{list, number};
use sb_anim::spline::ClipShape;
use sb_anim::QsTransform;
use sb_io::{Quaternion, Vector3};
use serde_json::Value;

pub struct MotionClip {
    frame_count: usize,
    frame_duration: f32,
    tracks: Vec<MotionTrack>,
    floats: Vec<Motion>,
}

struct MotionTrack {
    rotates: bool,
    /// Three for the position, four for the rotation, three for the scale.
    channels: [Motion; 10],
}

struct Motion {
    start: f64,
    slope: f64,
    height: f64,
    period: f64,
    noise: f64,
}

impl Motion {
    fn new(text: &Value) -> Self {
        let mut numbers = text.as_str().unwrap().split(' ').map(|number| number.parse().unwrap());
        let mut next = || numbers.next().unwrap();
        Self { start: next(), slope: next(), height: next(), period: next(), noise: next() }
    }

    fn at(&self, frame: f64) -> f64 {
        let part = frame / self.period;
        let part = part - part.floor();
        let period = ((self.period * 1000.0) as i32 as u32).wrapping_mul(40503);
        let step = ((frame * 4.0) as i32 as u32).wrapping_mul(2654435761) ^ period;
        let step = step ^ step >> 15;
        self.start
            + self.slope * frame
            + self.height * 4.0 * part * (1.0 - part)
            + self.noise * (f64::from(step & 0xFFFF) / 32768.0 - 1.0)
    }
}

impl MotionClip {
    pub fn new(clip: &Value) -> Self {
        let motions = |values: &Value| list(values).iter().map(Motion::new).collect::<Vec<_>>();
        let track = |track: &Value| MotionTrack {
            rotates: track["Rotates"].as_bool().unwrap(),
            channels: motions(&track["Channels"]).try_into().ok().unwrap(),
        };
        Self {
            frame_count: clip["FrameCount"].as_u64().unwrap() as usize,
            frame_duration: number(&clip["FrameDuration"]) as f32,
            tracks: list(&clip["Tracks"]).iter().map(track).collect(),
            floats: motions(&clip["Floats"]),
        }
    }

    pub fn shape(&self) -> ClipShape {
        ClipShape {
            frame_count: self.frame_count,
            track_count: self.tracks.len(),
            float_count: self.floats.len(),
            frame_duration: self.frame_duration,
        }
    }

    pub fn transform(&self, track: usize, frame: f32) -> QsTransform {
        let track = &self.tracks[track];
        let mut v = track.channels.each_ref().map(|channel| channel.at(frame.into()));
        if track.rotates {
            let mut length = (v[3] * v[3] + v[4] * v[4] + v[5] * v[5] + v[6] * v[6]).sqrt();
            // The other quaternion of the same rotation
            if frame as i32 % 3 == 2 {
                length = -length;
            }
            v[3..7].iter_mut().for_each(|v| *v /= length);
        }
        let [x, y, z, qx, qy, qz, qw, sx, sy, sz] = v.map(|v| v as f32);
        QsTransform {
            translation: Vector3::new(x, y, z),
            rotation: Quaternion { x: qx, y: qy, z: qz, w: qw },
            scale: Vector3::new(sx, sy, sz),
        }
    }

    pub fn float(&self, track: usize, frame: f32) -> f32 {
        self.floats[track].at(frame.into()) as f32
    }
}
