//! Spline data of random content, for what the encoder never writes.

use crate::{append, assert_same, floats, hash, items, json, list, Values};
use sb_anim::spline::layout::{self, Block, FloatTrack, RotationGroup, ScalarGroup, TransformTrack};
use sb_anim::spline::SplineBlocks;
use sb_anim::views::SplineAnimation;
use serde_json::Value;

/// A clip and the times it is looked at.
pub struct SplineCase {
    pub big_endian: bool,
    pub track_count: i32,
    pub float_count: i32,
    pub block_count: i32,
    pub data: Vec<u8>,
    pub block_offsets: Vec<u32>,
    pub float_block_offsets: Vec<u32>,
    pub times: Vec<f32>,
}

impl SplineCase {
    pub fn all() -> impl Iterator<Item = Self> {
        items("spline.bin").into_iter().map(|item| Self::read(&mut Values(&item)))
    }

    pub fn read(values: &mut Values) -> Self {
        Self {
            big_endian: values.byte() != 0,
            track_count: values.i32(),
            float_count: values.i32(),
            block_count: values.i32(),
            data: values.bytes().to_vec(),
            block_offsets: values.u32s(),
            float_block_offsets: values.u32s(),
            times: (0..values.u32()).map(|_| values.f32()).collect(),
        }
    }

    pub fn animation(&self) -> SplineAnimation<'_> {
        SplineAnimation {
            transform_track_count: self.track_count,
            float_track_count: self.float_count,
            block_count: self.block_count,
            data: &self.data,
            block_offsets: &self.block_offsets,
            float_block_offsets: &self.float_block_offsets,
            ..Default::default()
        }
    }

    /// The hash of all that C# writes for a clip: every track at every time, then every float track.
    pub fn hash(&self, blocks: &SplineBlocks) -> u32 {
        let mut values = self.block_count.max(0).to_le_bytes().to_vec();
        for block in 0..blocks.block_count() {
            for track in (0..).map_while(|track| blocks.transform_track(block, track)) {
                append(&mut values, self.times.iter().flat_map(|&time| floats(&track.sample(time))));
            }
        }
        for block in 0..blocks.float_block_count() {
            for track in (0..).map_while(|track| blocks.float_track(block, track)) {
                for value in self.times.iter().map(|&time| track.value(time)) {
                    values.extend(u32::from(value.is_some()).to_le_bytes());
                    append(&mut values, [value.unwrap_or(0.0)]);
                }
            }
        }
        hash(&values)
    }
}

#[test]
fn decoded_values_match() {
    for (number, (case, expected)) in SplineCase::all().zip(items("spline_values.bin")).enumerate() {
        let blocks = SplineBlocks::read(&case.animation(), case.big_endian).unwrap();
        let mut values = Values(&expected);
        assert_eq!(values.u32() as usize, blocks.block_count());
        for block in 0..blocks.block_count() {
            for track in 0..case.track_count as usize {
                let track = blocks.transform_track(block, track).unwrap();
                for &time in &case.times {
                    let what = format!("clip {number}, block {block} at {time}: {track:?}");
                    assert_same(&floats(&values.transform()), &floats(&track.sample(time)), &what);
                }
            }
        }
        for block in 0..blocks.float_block_count() {
            for track in 0..case.float_count as usize {
                let track = blocks.float_track(block, track).unwrap();
                for &time in &case.times {
                    let expected = (values.u32() != 0, values.f32());
                    let what = format!("clip {number}, block {block} at {time}: {track:?}");
                    let value = track.value(time);
                    assert_eq!(expected.0, value.is_some(), "{what}");
                    assert_same(&[expected.1], &[value.unwrap_or(0.0)], &what);
                }
            }
        }
        assert!(values.0.is_empty());
        assert!(blocks.transform_track(0, case.track_count as usize).is_none());
        assert!(blocks.transform_track(blocks.block_count(), 0).is_none());
        assert!(blocks.float_track(0, case.float_count as usize).is_none());
        assert!(blocks.float_track(blocks.float_block_count(), 0).is_none());
        assert_eq!(hash(&expected), case.hash(&blocks));
    }
}

#[test]
fn blocks_follow_on_each_other_without_offsets() {
    let clips = SplineCase::all().filter(|case| case.float_count == 0 && case.block_count > 1 && case.track_count > 0);
    let mut count = 0;
    for case in clips {
        let animation = case.animation();
        let blocks = SplineBlocks::read(&animation, case.big_endian).unwrap();
        let without = SplineAnimation { block_offsets: &[], float_block_offsets: &[], ..animation };
        assert_eq!(format!("{blocks:?}"), format!("{:?}", SplineBlocks::read(&without, case.big_endian).unwrap()));
        count += 1;
    }
    assert!(count > 2);
}

#[test]
fn float_tracks_need_both_offsets_of_each_block() {
    let clips = SplineCase::all().filter(|case| case.float_count > 0 && case.block_count > 1);
    let mut count = 0;
    for case in clips {
        let animation = case.animation();
        assert!(SplineBlocks::read(&animation, case.big_endian).unwrap().float_block_count() > 0);
        let without = SplineAnimation { float_block_offsets: &case.float_block_offsets[1..], ..animation };
        assert_eq!(SplineBlocks::read(&without, case.big_endian).unwrap().float_block_count(), 0);
        count += 1;
    }
    assert!(count > 2);
}

#[test]
fn layouts_are_written_back_as_they_were() {
    for case in SplineCase::all().filter(|case| !case.big_endian) {
        let blocks = layout::read(&case.animation()).unwrap();
        let written = layout::write(&blocks).unwrap();
        assert_eq!(written.data, case.data);
        assert_eq!(written.block_offsets, case.block_offsets);
        assert_eq!(written.float_block_offsets, case.float_block_offsets);
        assert_eq!(written.mask_and_quantization_size, (case.track_count * 4 + case.float_count + 3) as usize / 4 * 4);
    }
}

fn hex(value: &Value) -> Vec<u8> {
    let text = value.as_str().unwrap();
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

fn three(value: &Value) -> [f32; 3] {
    let numbers: Vec<f32> = value.as_str().unwrap().split(' ').map(|number| number.parse().unwrap()).collect();
    numbers.try_into().unwrap()
}

fn byte(value: &Value) -> u8 {
    value.as_u64().unwrap().try_into().unwrap()
}

fn scalars(group: &Value) -> ScalarGroup {
    let values: Vec<u16> =
        group["Values"].as_str().unwrap().split(' ').filter(|v| !v.is_empty()).map(|v| v.parse().unwrap()).collect();
    ScalarGroup {
        flags: byte(&group["Flags"]),
        bits16: group["Bits16"].as_bool().unwrap(),
        degree: byte(&group["Degree"]),
        knots: hex(&group["Knots"]),
        static_values: three(&group["StaticValues"]),
        min: three(&group["Min"]),
        max: three(&group["Max"]),
        values: values.as_chunks().0.to_vec(),
    }
}

fn block(block: &Value) -> Block {
    let transform = |track: &Value| {
        let rotation = &track["Rotation"];
        TransformTrack {
            position: scalars(&track["Position"]),
            rotation: RotationGroup {
                flags: byte(&rotation["Flags"]),
                quantization: byte(&rotation["Quantization"]),
                degree: byte(&rotation["Degree"]),
                knots: hex(&rotation["Knots"]),
                points: hex(&rotation["Points"]),
            },
            scale: scalars(&track["Scale"]),
        }
    };
    let float = |track: &Value| FloatTrack {
        mask: byte(&track["Mask"]),
        static_value: track["StaticValue"].as_f64().unwrap() as f32,
        spline: Some(&track["Spline"]).filter(|spline| !spline.is_null()).map(scalars),
    };
    Block {
        transforms: list(&block["Transforms"]).iter().map(transform).collect(),
        floats: list(&block["Floats"]).iter().map(float).collect(),
    }
}

#[test]
fn layouts_have_the_same_fields() {
    let little = SplineCase::all().filter(|case| !case.big_endian);
    for (case, expected) in little.zip(list(&json("layout.json"))) {
        let expected: Vec<Block> = list(expected).iter().map(block).collect();
        assert_eq!(expected, layout::read(&case.animation()).unwrap());
    }
}

#[test]
fn layouts_of_too_few_control_points_are_refused() {
    // The first odd clips have splines of -1 control points. For a rotation the C# takes that for none.
    let odd: Vec<_> = items("spline_odd.bin").iter().map(|item| SplineCase::read(&mut Values(item))).collect();
    let error = layout::read(&odd[0].animation()).unwrap_err();
    assert_eq!(error.to_string(), "A spline has a negative number of control points.");
    assert!(layout::read(&odd[1].animation()).unwrap()[0].transforms[0].rotation.points.is_empty());
}

#[test]
fn layouts_that_cannot_be_written_are_refused() {
    let rotation = RotationGroup { flags: 0x10, quantization: 1, degree: 1, knots: vec![0; 3], points: vec![0; 10] };
    let write = |rotation: RotationGroup| {
        let track = TransformTrack { rotation, ..Default::default() };
        layout::write(&[Block { transforms: vec![track], floats: Vec::new() }]).map_err(|e| e.to_string())
    };
    let error = write(rotation.clone()).unwrap_err();
    assert_eq!(error, "A spline with 2 control points of degree 1 needs 4 knots, not 3.");
    let error = write(RotationGroup { knots: vec![0; 5], ..rotation.clone() }).unwrap_err();
    assert_eq!(error, "A spline with 2 control points of degree 1 needs 4 knots, not 5.");
    let error = write(RotationGroup { knots: vec![0; 4], points: vec![0; 9], ..rotation.clone() }).unwrap_err();
    assert_eq!(error, "A rotation point has the wrong size for its quantization.");
    // Two for one static rotation
    let error = write(RotationGroup { flags: 1, ..rotation.clone() }).unwrap_err();
    assert_eq!(error, "A rotation point has the wrong size for its quantization.");
    // The file has 15 bits for the number of the last one
    let error = write(RotationGroup { knots: vec![0; 32771], points: vec![0; 32769 * 5], ..rotation }).unwrap_err();
    assert_eq!(error, "A spline can't have 32769 control points.");
}
