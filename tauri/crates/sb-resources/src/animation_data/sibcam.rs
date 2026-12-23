//! The camera animations of the older games' rumbles.

use sb_io::numerics::Matrix4x4;
use sb_io::{Error, Reader, Result, Vector3};

const FRAME_DURATION: f32 = 1.0 / 30.0;

/// The indices of the frame data have flags in their top bits.
const INDEX_MASK: i32 = 0x7FF_FFFF;

const CAMERAS_OFFSET: i32 = 0x84;

/// A camera animation (`other/rumble/camera_NNN.sibcam` in Demon's Souls, Dark Souls and Dark Souls III). Only the
/// movement of the camera is read. The field of view and what nobody knows the meaning of are left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Sibcam {
    keys: Vec<Key>,
    last_frame: i32,
}

/// Most rumbles have a key on every frame, and long ones have fewer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    frame: i32,
    transform: Matrix4x4,
}

/// Cameras play one after another.
struct Camera {
    translation: Vector3,
    rotation: Vector3,
    keys: Vec<KeyIndices>,
}

struct KeyIndices {
    frame: i32,
    position: i32,
    rotation: i32,
}

impl Sibcam {
    /// `None` if the data isn't a SIBCAM.
    pub fn read(data: &[u8]) -> Result<Option<Self>> {
        let mut br = Reader::new(false, data);
        br.big_endian = match br.read_i32()? {
            1 => false,
            0x100_0000 => true,
            _ => return Ok(None),
        };
        for expected in [8, 0xC, 0x2005_1014] {
            if br.read_i32()? != expected {
                return Ok(None);
            }
        }
        br.read_i32()?;
        let last_frame = br.read_i32()?;
        let cameras_offset = br.read_i32()?;
        let camera_count = br.read_i32()?;
        let points_offset = br.read_i32()?;
        br.read_i32()?;
        let point_count = br.read_i32()?;
        if cameras_offset != CAMERAS_OFFSET || camera_count < 0 || point_count < 0 {
            return Ok(None);
        }

        br.set_position(cameras_offset.into());
        // Cameras can share keys, but a damaged file could give every camera all of them
        let mut keys_left = data.len() / 4;
        let mut cameras = Vec::new();
        for _ in 0..camera_count {
            cameras.push(Camera::read(&mut br, &mut keys_left)?);
        }

        br.set_position(points_offset.into());
        let mut points = Vec::new();
        for _ in 0..point_count {
            points.push(br.read_vector3()?);
        }

        let mut keys = Vec::new();
        let mut start = 0_i32;
        for camera in &cameras {
            let mut end = start;
            for indices in &camera.keys {
                let point = |index: i32| {
                    let index = (index & INDEX_MASK) as usize;
                    let last = points.last().ok_or_else(|| Error::invalid_data("The camera animation has no data."))?;
                    Ok::<_, Error>(points.get(index).unwrap_or(last))
                };
                let frame = start.wrapping_add(indices.frame.max(0));
                keys.push(Key {
                    frame,
                    transform: camera.transform(*point(indices.position)?, *point(indices.rotation)?),
                });
                end = end.max(frame);
            }
            start = end.wrapping_add(1);
        }
        keys.sort_by_key(|key| key.frame);
        Ok(Some(Self { keys, last_frame }))
    }

    /// The last frame, as the file has it.
    pub fn last_frame(&self) -> i32 {
        self.last_frame
    }

    /// In seconds.
    pub fn duration(&self) -> f32 {
        self.last_frame as f32 * FRAME_DURATION
    }

    pub fn key_count(&self) -> usize {
        self.keys.len()
    }

    /// The frame of the last key, or 0 if there are none.
    pub fn last_key_frame(&self) -> i32 {
        self.keys.last().map_or(0, |key| key.frame)
    }

    /// Where the camera is at a time in seconds, between the keys on either side of it.
    pub fn sample(&self, time: f32) -> Matrix4x4 {
        let frame = time / FRAME_DURATION;
        // A time that is NaN is past the end, as in the C#
        let next = self.keys.partition_point(|key| frame > key.frame as f32 || frame.is_nan());
        match (next.checked_sub(1).map(|last| &self.keys[last]), self.keys.get(next)) {
            (Some(last), Some(next)) => {
                let span = next.frame.wrapping_sub(last.frame);
                if span > 0 {
                    interpolate(&last.transform, &next.transform, (frame - last.frame as f32) / span as f32)
                } else {
                    next.transform
                }
            }
            (Some(key), None) | (None, Some(key)) => key.transform,
            (None, None) => Matrix4x4::IDENTITY,
        }
    }
}

impl Camera {
    fn read(br: &mut Reader, keys_left: &mut usize) -> Result<Self> {
        br.read_bytes(0x14)?; // The name, the camera's index and that of the next one
        let translation = br.read_vector3()?;
        let rotation = br.read_vector3()?;
        br.read_vector3()?; // Scale
        let animation_offset = br.read_u32()?;
        br.read_bytes(3 * 4 + 43 * 4)?;

        let mut keys = Vec::new();
        br.at(animation_offset.into(), |br| {
            let keys_offset = br.read_u32()?;
            let key_count = br.read_i32()?;
            br.at(keys_offset.into(), |br| {
                for _ in 0..key_count {
                    *keys_left = keys_left
                        .checked_sub(1)
                        .ok_or_else(|| Error::invalid_data("The camera animation has more keys than fit in it."))?;
                    let values = br.read_i32s(8)?;
                    keys.push(KeyIndices { frame: values[0], position: values[1], rotation: values[4] });
                }
                Ok(())
            })
        })?;
        Ok(Self { translation, rotation, keys })
    }

    /// Z is flipped, and the Euler angles are applied in the order X, Z, Y.
    fn transform(&self, position: Vector3, rotation: Vector3) -> Matrix4x4 {
        let own = self.rotation;
        let translation = (position + self.translation * Vector3::new(1.0, 1.0, 0.0)) * Vector3::new(1.0, 1.0, -1.0);
        Matrix4x4::from_rotation_x(-(rotation.x - own.x))
            * Matrix4x4::from_rotation_z(rotation.z + own.z)
            * Matrix4x4::from_rotation_y(-rotation.y - own.y)
            * Matrix4x4::from_translation(translation)
    }
}

fn interpolate(a: &Matrix4x4, b: &Matrix4x4, amount: f32) -> Matrix4x4 {
    if amount <= 0.0 {
        return *a;
    }
    let (from, to) = (a.decompose(), b.decompose());
    match (from.rotation, to.rotation) {
        (Some(from_rotation), Some(to_rotation)) => {
            Matrix4x4::from_quaternion(from_rotation.slerp(to_rotation, amount))
                * Matrix4x4::from_translation(from.translation.lerp(to.translation, amount))
        }
        _ => *a,
    }
}
