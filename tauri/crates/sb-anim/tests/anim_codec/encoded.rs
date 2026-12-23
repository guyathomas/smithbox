//! Clips encoded from the same samples as in C#: the same bytes, and the same numbers.

use crate::motion::MotionClip;
use crate::{fixture, hash, json, list, number};
use sb_anim::spline::{encode, ClipShape, EncodedClip, RotationFormat, SplineEncodeSettings};
use sb_anim::{replace_clip, ClipFormat, ClipOptions, QsTransform};
use sb_havok::{profile, HavokDocument};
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
fn default_settings_match() {
    // The first two cases have the settings that C# makes for a camera and for a character
    let cases = json("encoded.json");
    assert_eq!(settings(&cases[0]["Settings"]), SplineEncodeSettings::default());
    assert_eq!(settings(&cases[1]["Settings"]), SplineEncodeSettings::for_character_clips());
}

#[test]
fn a_clip_at_its_tolerance_stays_a_spline() {
    let cases = json("encoded.json");
    let case = list(&cases).iter().find(|case| case["Name"] == "an error of exactly the tolerance").unwrap();
    let clip = MotionClip::new(&case["Clip"]);
    let options = ClipOptions { settings: settings(&case["Settings"]), ..Default::default() };
    let mut document = HavokDocument::read(&fixture("er.hkx"), &profile::ER, None).unwrap();
    let transform = |track, frame| clip.transform(track, frame);
    let float = |track, frame| clip.float(track, frame);
    let written = replace_clip(&mut document, Some("third"), clip.shape(), transform, float, options).unwrap();
    assert_eq!((written.format, written.worst_error_ratio), (ClipFormat::Spline, 1.0));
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

#[test]
fn samples_are_taken_at_even_times() {
    // Each time is rounded once, however far into the clip its block starts
    let shape = ClipShape { frame_count: 600, track_count: 0, float_count: 1, frame_duration: 1.0 };
    let settings = SplineEncodeSettings { samples_per_frame: 3, ..Default::default() };
    let mut times = Vec::new();
    let float = |_, time: f32| {
        times.push(time.to_bits());
        0.0
    };
    encode(shape, |_, _| QsTransform::IDENTITY, float, &settings).unwrap();
    times.sort_unstable();
    times.dedup();
    let expected: Vec<u32> = (0..=599 * 3).map(|third| ((f64::from(third) / 3.0) as f32).to_bits()).collect();
    assert_eq!(expected, times);
}
