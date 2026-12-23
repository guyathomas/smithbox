//! Exports compared with C#'s, and round trips.

use crate::common::{assert_same_text, bytes, has_same_math, hash, text};
use crate::dump;
use crate::make::{input, Input};
use sb_fbx::interchange::{
    InterchangeClip, InterchangeHandedness, InterchangeJoint, InterchangeMesh, InterchangeSkeleton,
    InterchangeTransform,
};
use sb_fbx::{
    export, FbxDocument, FbxExportResult, FbxExportSettings, FbxImportSettings, FbxImportedTake, FbxScene,
    FbxTimestamp, Matrix4x4,
};
use sb_io::Vector3;

fn export_input(input: &Input) -> (FbxDocument, FbxExportResult) {
    let settings = FbxExportSettings {
        handedness: input.handedness,
        root_motion_node: input.root_motion_node,
        creator: input.creator.to_owned(),
        meshes: &input.meshes,
        created: FbxTimestamp { year: 2026, month: 12, day: 23, hour: 17, minute: 45, second: 9, millisecond: 321 },
    };
    export(&input.skeleton, &input.clips, &settings).unwrap()
}

fn sample(file: &[u8], settings: &FbxImportSettings) -> FbxImportedTake {
    FbxImportedTake::sample(&FbxScene::from_bytes(file).unwrap(), settings).unwrap()
}

#[test]
fn exports_have_the_same_bytes() {
    for line in text("exports/hashes.txt").lines() {
        let [seed, length, file, take, result] = line.splitn(5, ' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let input = input(seed.parse().unwrap());
        let (document, actual_result) = export_input(&input);
        assert_eq!(dump::result(&actual_result), result, "seed {seed}");

        let actual = document.to_bytes().unwrap();
        if seed.len() == 1 && seed < "5" {
            let expected = bytes(&format!("exports/{seed}.fbx"));
            let nodes = |file: &[u8]| dump::document(&FbxDocument::from_bytes(file).unwrap());
            if has_same_math() {
                assert_same_text(seed, &nodes(&actual), &nodes(&expected));
                assert!(actual == expected, "seed {seed}");
            } else {
                assert_eq!(nodes(&actual).lines().count(), nodes(&expected).lines().count(), "seed {seed}");
            }
        }
        if has_same_math() {
            assert_eq!((&*actual.len().to_string(), &*hash(&actual)), (length, file), "seed {seed}");
            let clip = input.clips.last().unwrap();
            let settings = FbxImportSettings {
                handedness: input.handedness,
                take: Some(clip.name.clone()),
                frame_rate: clip.frame_rate,
                ..FbxImportSettings::default()
            };
            let actual = dump::take(&sample(&actual, &settings));
            assert_eq!(hash(actual.as_bytes()), take, "seed {seed}");
        }
    }
}

fn assert_near(actual: &Matrix4x4, expected: &Matrix4x4, what: &str) {
    let numbers = |m: &Matrix4x4| m.rows.concat();
    let size = numbers(expected).iter().fold(1f32, |size, v| size.max(v.abs()));
    let is_near = numbers(actual).iter().zip(numbers(expected)).all(|(a, b)| (a - b).abs() < 2e-5 * size);
    assert!(is_near, "{what}:\n  is {actual:?}\n not {expected:?}");
}

/// The world matrices of a clip's frame.
fn world_of(skeleton: &InterchangeSkeleton, clip: &InterchangeClip, frame: usize) -> Vec<Matrix4x4> {
    let mut posed = skeleton.clone();
    for (joint, track) in posed.joints.iter_mut().zip(&clip.tracks) {
        if let Some(track) = track {
            joint.rest = track[frame];
        }
    }
    posed.rest_world().unwrap()
}

/// Exported and imported, every take of a file is the clip it was, whichever way it is mirrored.
#[test]
fn clips_survive_a_round_trip() {
    for seed in 0..60 {
        for handedness in [InterchangeHandedness::FlipZ, InterchangeHandedness::FlipX] {
            let mut input = input(seed);
            input.handedness = handedness;
            input.root_motion_node = true;
            for (index, clip) in input.clips.iter_mut().enumerate() {
                clip.name = format!("clip {index}");
            }
            let file = export_input(&input).0.to_bytes().unwrap();
            for clip in &input.clips {
                assert_round_trip(&input, clip, &file, &format!("seed {seed}, {handedness:?}, {}", clip.name));
            }
        }
    }
}

fn assert_round_trip(input: &Input, clip: &InterchangeClip, file: &[u8], what: &str) {
    let settings = FbxImportSettings {
        handedness: input.handedness,
        take: Some(clip.name.clone()),
        frame_rate: clip.frame_rate,
        ..FbxImportSettings::default()
    };
    let take = sample(file, &settings);
    assert_eq!((&take.take, take.frame_count), (&clip.name, clip.frame_count), "{what}");
    let comments = input.clips.iter().map(|c| &*c.comment).filter(|c| !c.is_empty()).collect::<Vec<_>>();
    assert_eq!(take.comment, comments.join(" | "), "{what}");

    let rest = input.skeleton.rest_world().unwrap();
    assert_eq!((take.joints.len(), take.rest_from_bind_pose), (rest.len(), !rest.is_empty()), "{what}");
    for (joint, rest) in input.skeleton.joints.iter().zip(&rest) {
        let imported = take.joints.iter().find(|j| j.name == joint.name).unwrap();
        let parent = imported.parent.map(|p| &take.joints[p].name);
        assert_eq!(parent, joint.parent.map(|p| &input.skeleton.joints[p].name), "{what}");
        assert_near(&imported.rest, rest, &format!("{what}, rest pose of {}", joint.name));
    }
    for frame in 0..clip.frame_count {
        for (joint, expected) in input.skeleton.joints.iter().zip(world_of(&input.skeleton, clip, frame)) {
            let world = &take.world_of(&joint.name).unwrap()[frame];
            assert_near(world, &expected, &format!("{what}, {} in frame {frame}", joint.name));
        }
    }
    for (joint, track) in input.skeleton.joints.iter().zip(&clip.tracks) {
        assert_eq!(take.is_animated(&joint.name), track.is_some(), "{what}, {}", joint.name);
    }

    match clip.root_motion.as_ref().filter(|frames| !frames.is_empty()) {
        Some(frames) => {
            for (actual, expected) in take.animated_root_motion().unwrap().iter().zip(frames) {
                assert_near(actual, &expected.to_matrix(), &format!("{what}, root motion"));
            }
        }
        None => assert!(take.animated_root_motion().is_none(), "{what}"),
    }
    for (slot, values) in clip.floats.iter().filter(|(_, values)| !values.is_empty()) {
        assert_eq!(&take.floats[slot], values, "{what}, {slot}");
    }
}

/// C# writes no curves for a scale of 1, so a joint with a scaled rest pose has the scale of that pose instead.
#[test]
fn unscaled_frames_of_scaled_joints_stay_unscaled() {
    let joint = |name: &str, parent| {
        let rest = InterchangeTransform { scale: Vector3::new(2.0, 2.0, 2.0), ..InterchangeTransform::IDENTITY };
        InterchangeJoint { name: name.to_owned(), parent, rest }
    };
    let mut input = input(0);
    input.skeleton.joints = vec![joint("Animated", None), joint("Still", Some(0))];
    input.meshes = Vec::new();
    let clip = InterchangeClip {
        name: "clip".to_owned(),
        frame_count: 3,
        tracks: vec![Some(vec![InterchangeTransform::IDENTITY; 3]), None],
        ..InterchangeClip::default()
    };
    input.clips = vec![clip.clone()];
    let (document, result) = export_input(&input);
    assert_eq!(result.curves, 9);
    assert_round_trip(&input, &clip, &document.to_bytes().unwrap(), "scaled rest pose");
}

/// C# fails with an error of its own for some of these and writes a file that doesn't fit together for others.
#[test]
fn input_that_does_not_fit_together_is_an_error() {
    let base = (0..)
        .map(input)
        .find(|i| i.skeleton.joints.len() > 3 && !i.meshes.is_empty() && i.clips[0].frame_count > 1)
        .unwrap();
    let export_with = |change: &dyn Fn(&mut InterchangeSkeleton, &mut Vec<InterchangeClip>, &mut InterchangeMesh)| {
        let (mut skeleton, mut clips, mut mesh) = (base.skeleton.clone(), base.clips.clone(), base.meshes[0].clone());
        mesh.triangles.push([0, 1, 2]);
        change(&mut skeleton, &mut clips, &mut mesh);
        let settings = FbxExportSettings { meshes: &[mesh], ..FbxExportSettings::default() };
        export(&skeleton, &clips, &settings).map(|_| ())
    };
    assert!(export_with(&|_, _, _| {}).is_ok());
    assert!(export_with(&|_, clips, _| clips.clear()).is_err());
    assert!(export_with(&|_, clips, _| clips[0].frame_count = 0).is_err());
    assert!(export_with(&|_, clips, _| clips[0].frame_count += 1).is_err());
    assert!(export_with(&|_, clips, _| _ = clips[0].floats.insert("x".to_owned(), vec![1.0])).is_err());
    assert!(export_with(&|_, clips, _| clips[0].tracks = vec![Some(vec![])]).is_err());
    assert!(export_with(&|skeleton, _, _| skeleton.joints[0].parent = Some(100)).is_err());
    assert!(export_with(&|skeleton, _, _| skeleton.joints[0].parent = Some(0)).is_err());
    assert!(export_with(&|_, _, mesh| mesh.triangles[0][2] = 1000).is_err());
    assert!(export_with(&|_, _, mesh| _ = mesh.normals.pop()).is_err());
    assert!(export_with(&|_, _, mesh| _ = mesh.weights.pop()).is_err());
    assert!(export_with(&|_, _, mesh| mesh.uvs = Some(vec![])).is_err());
}

/// Curves of 10,000 frames, whose arrays are compressed in more than one step. The frames run forwards and
/// backwards in turn: a rotation that keeps going around becomes an angle too large for an exact `f32`.
#[test]
fn long_clips_survive_a_round_trip() {
    let mut input = (0..).map(input).find(|i| i.skeleton.joints.len() == 2 && i.clips[0].frame_count > 1).unwrap();
    input.root_motion_node = true;
    let first = input.clips[0].clone();
    let last = first.frame_count - 1;
    let turn = |frame: usize| last - (frame % (2 * last)).abs_diff(last);
    let repeat = |track: &Vec<_>| (0..10_000).map(|frame| track[turn(frame)]).collect::<Vec<_>>();
    let clip = InterchangeClip {
        name: "long".to_owned(),
        frame_count: 10_000,
        tracks: first.tracks.iter().map(|track| track.as_ref().map(repeat)).collect(),
        root_motion: None,
        floats: Default::default(),
        ..first
    };
    input.clips = vec![clip.clone()];
    let file = export_input(&input).0.to_bytes().unwrap();
    assert_round_trip(&input, &clip, &file, "long clip");
}
