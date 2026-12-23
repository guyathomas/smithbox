//! Delta and wavelet compressed clips, and hkaQuantizedAnimation, of random content.

use crate::{append, assert_same, floats, hash, items, Values};
use sb_anim::quantized::des::{self, Codec, Layout};
use sb_anim::quantized::{hk2014, Poses};
use sb_anim::QsTransform;
use sb_io::{Quaternion, Result, Vector3};

pub struct QuantizedCase {
    /// The fields of the layout, or None for an hkaQuantizedAnimation.
    pub des: Option<(Codec, [i32; 13])>,
    pub data: Vec<u8>,
}

/// The reference pose of the tests: something else for each track.
fn reference(track: usize) -> QsTransform {
    QsTransform {
        translation: Vector3::new(track as f32, 0.5, -1.0),
        rotation: Quaternion { x: 0.5, y: 0.5, z: -0.5, w: 0.5 },
        scale: Vector3::new(1.0, 2.0, track as f32),
    }
}

impl QuantizedCase {
    pub fn all() -> impl Iterator<Item = Self> {
        items("quantized.bin").into_iter().map(|item| {
            let mut values = Values(&item);
            let codec = match values.byte() {
                0 => None,
                1 => Some(Codec::Delta),
                _ => Some(Codec::Wavelet),
            };
            let des = codec.map(|codec| (codec, std::array::from_fn(|_| values.i32())));
            Self { des, data: values.bytes().to_vec() }
        })
    }

    pub fn decode(&self) -> Result<Poses> {
        let Some((codec, fields)) = self.des else { return hk2014::decode(&self.data, reference) };
        let [transform_tracks, poses, block_size, preserved, dynamic_count, offset_idx, scale_idx, rest @ ..] = fields;
        let [bit_width_idx, static_mask_idx, static_dofs_idx, quantized_data_idx, block_index_idx, block_index_size] =
            rest;
        let transforms = des::decode(&Layout {
            codec,
            transform_tracks,
            poses,
            block_size,
            preserved: preserved as u8,
            dynamic_count,
            offset_idx,
            scale_idx,
            bit_width_idx,
            static_mask_idx,
            static_dofs_idx,
            quantized_data_idx,
            block_index_idx,
            block_index_size,
            data: &self.data,
        })?;
        Ok(Poses { transforms, floats: Vec::new() })
    }
}

/// The hash of all that C# writes for a clip: the transforms after their number, then the floats.
pub fn hash_of(poses: &Poses) -> u32 {
    let mut values = (poses.transforms.len() as u32).to_le_bytes().to_vec();
    append(&mut values, poses.transforms.iter().flat_map(floats));
    append(&mut values, poses.floats.iter().copied());
    hash(&values)
}

#[test]
fn decoded_poses_match() {
    for (number, (case, expected)) in QuantizedCase::all().zip(items("quantized_values.bin")).enumerate() {
        let poses = case.decode().unwrap();
        let mut values = Values(&expected);
        let hash = values.u32();
        assert_eq!(values.u32() as usize, poses.transforms.len());
        // The file has only the first few
        for (i, transform) in poses.transforms.iter().enumerate().take(values.0.len() / 40) {
            assert_same(&floats(&values.transform()), &floats(transform), &format!("clip {number}, transform {i}"));
        }
        assert_eq!(hash, hash_of(&poses), "clip {number}");
    }
}
