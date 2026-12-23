//! Clips encoded from the same samples as in C#: the same bytes, and the same numbers.

use crate::motion::MotionClip;
use crate::{hash, json, list, number};
use sb_anim::spline::{encode, ClipShape, EncodedClip, RotationFormat, SplineEncodeSettings};
use sb_io::Result;
use serde_json::{json, Value};

fn settings(settings: &Value) -> SplineEncodeSettings {
    let tolerance = |name| number(&settings[name]) as f32;
    let count = |name: &str| settings[name].as_u64().unwrap() as usize;
    SplineEncodeSettings {
        max_frames_per_block: count("MaxFramesPerBlock"),
        position_tolerance: tolerance("PositionTolerance"),
        rotation_tolerance: tolerance("RotationTolerance"),
        scale_tolerance: tolerance("ScaleTolerance"),
        float_tolerance: tolerance("FloatTolerance"),
        samples_per_frame: count("SamplesPerFrame"),
        rotation_format: match count("RotationQuantization") {
            1 => RotationFormat::ThreeComp40,
            5 => RotationFormat::Uncompressed,
            other => panic!("rotation quantization {other}"),
        },
    }
}

fn numbers(values: &[u32]) -> String {
    values.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}

fn encode_motion(clip: &MotionClip, settings: &SplineEncodeSettings) -> Result<EncodedClip> {
    encode(clip.shape(), |track, frame| clip.transform(track, frame), |track, frame| clip.float(track, frame), settings)
}

#[test]
fn encoded_clips_match() {
    for case in list(&json("encoded.json")) {
        let name = case["Name"].as_str().unwrap();
        let encoded = encode_motion(&MotionClip::new(&case["Clip"]), &settings(&case["Settings"])).unwrap();
        let mut expected = case["Result"].as_object().unwrap().clone();

        // It comes from an arc tangent, whose last bit isn't the same on every system
        let (ratio, actual) = (number(&expected.remove("WorstErrorRatio").unwrap()), encoded.worst_error_ratio);
        let same = ratio == actual || (ratio - actual).abs() <= ratio * 1e-12 || ratio.is_nan() && actual.is_nan();
        assert!(same, "{name}: an error of {ratio} in C#, {actual} here");

        let content = &encoded.content;
        for (field, value) in [
            ("Duration", content.duration),
            ("FrameDuration", content.frame_duration),
            ("BlockDuration", content.block_duration),
            ("BlockInverseDuration", content.block_inverse_duration),
        ] {
            let expected = number(&expected.remove(field).unwrap()) as f32;
            assert_eq!(expected.to_bits(), value.to_bits(), "{name}: {field}");
        }
        let actual = json!({
            "TransformTrackCount": content.transform_track_count,
            "FloatTrackCount": content.float_track_count,
            "FrameCount": content.frame_count,
            "BlockCount": content.block_count,
            "MaxFramesPerBlock": content.max_frames_per_block,
            "MaskAndQuantizationSize": content.mask_and_quantization_size,
            "MissedGroups": encoded.missed_groups,
            "DataSize": content.data.len(),
            "Data": hash(&content.data),
            "BlockOffsets": numbers(&content.block_offsets),
            "FloatBlockOffsets": numbers(&content.float_block_offsets),
        });
        assert_eq!(Value::Object(expected), actual, "{name}");
    }
}

#[test]
fn impossible_clips_are_refused() {
    let mut clip = json("encoded.json")[0]["Clip"].take();
    for max_frames_per_block in [0, 1, 257] {
        let settings = SplineEncodeSettings { max_frames_per_block, ..Default::default() };
        let error = encode_motion(&MotionClip::new(&clip), &settings).unwrap_err();
        assert_eq!(error.to_string(), "MaxFramesPerBlock must be 2 to 256.");
    }
    clip["FrameCount"] = 0.into();
    let error = encode_motion(&MotionClip::new(&clip), &Default::default()).unwrap_err();
    assert_eq!(error.to_string(), "A clip needs at least one frame.");
}

#[test]
fn clips_have_a_largest_size() {
    for (frame_count, track_count, float_count) in
        [(usize::MAX, 0, 0), (usize::MAX, usize::MAX, usize::MAX), (1 << 20, 33, 0), (1 << 20, 0, 33)]
    {
        let shape = ClipShape { frame_count, track_count, float_count, frame_duration: 1.0 };
        let result = encode(shape, |_, _| panic!("sampled"), |_, _| panic!("sampled"), &Default::default());
        let expected = format!("A clip of {frame_count} frames and {track_count} tracks is too large.");
        assert_eq!(result.unwrap_err().to_string(), expected);
    }
}
