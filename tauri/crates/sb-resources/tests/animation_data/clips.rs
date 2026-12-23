//! The skeletons, clips and root motions of every Havok version.

use crate::{
    assert_same, file, float, floats, game, integer, json, list, number, numbers, reader, text, transform, vector,
    Match, Values,
};
use sb_contract::ProjectType;
use sb_io::{Quaternion, Vector3, Vector4};
use sb_resources::animation_data::{
    BlendMode, Bone, Clip, FloatSlot, Frames, QsTransform, RootMotion, RootMotionScale, SkeletonData, TrackBinding,
};
use serde_json::Value;
use std::sync::Arc;

/// Compares a skeleton with the lines the C# wrote for it. Parents that don't exist are none here.
pub fn check_skeleton(skeleton: &SkeletonData, expected: &Value) {
    assert_eq!(skeleton.name, text(&expected["Name"]));
    let bones = list(&expected["Bones"]);
    assert_eq!(skeleton.bones.len(), bones.len(), "{}", skeleton.name);
    for (bone, expected) in skeleton.bones.iter().zip(bones) {
        let [name, parent, pose] = text(expected).split('/').collect::<Vec<_>>()[..] else { panic!("{expected}") };
        let parent = parent.parse().ok().filter(|&parent: &usize| parent < bones.len());
        assert_eq!((&*bone.name, bone.parent), (name, parent));
        assert_same(&transform(&bone.reference_pose), &floats(&pose.into()), Match::Exact, || name.to_owned());
    }
    let slots = list(&expected["Slots"]);
    assert_eq!(skeleton.float_slots.len(), slots.len());
    for (slot, expected) in skeleton.float_slots.iter().zip(slots) {
        assert_eq!(format!("{}/{}", slot.name, slot.reference), text(expected));
    }
}

/// Compares a clip and its samples with those of the C#, which are null for no clip.
pub fn check_clip(clip: Option<&Clip>, skeleton: &SkeletonData, expected: &Value, values: &mut Values, name: &str) {
    let Some(clip) = clip else {
        assert!(expected.is_null(), "{name} has no clip.");
        return;
    };
    assert_eq!(expected["IsSpline"], clip.is_spline(), "{name}");
    assert_same(&[clip.duration], &[float(&expected["Duration"])], Match::Exact, || format!("{name}: duration"));
    assert_same(&[clip.frame_duration], &[float(&expected["FrameDuration"])], Match::Exact, || {
        format!("{name}: frames")
    });
    assert_eq!(clip.frame_count as i64, integer(&expected["FrameCount"]), "{name}");
    assert_eq!(format!("{:?}", clip.blend_mode), text(&expected["BlendMode"]), "{name}");
    assert_eq!(numbers(clip.bone_tracks()), text(&expected["BoneToTrack"]), "{name}");
    assert_eq!(numbers(clip.float_slot_tracks()), text(&expected["SlotToFloatTrack"]), "{name}");

    for time in floats(&expected["Times"]) {
        for (bone, track) in clip.bone_tracks().enumerate() {
            assert_eq!(clip.track_of(bone), track);
            if let Some(track) = track {
                let sample = clip.sample(track, time);
                values.check(&transform(&sample), Match::Exact, || format!("{name}: track {track} at {time}"));
            }
        }
        // Also of a slot the skeleton doesn't have
        for slot in 0..=skeleton.float_slots.len() {
            let value = clip.sample_slot(skeleton, slot, time);
            values.check(&[value], Match::Exact, || format!("{name}: slot {slot} at {time}"));
        }
    }
    match (&clip.root_motion, expected["RootMotion"].as_u64()) {
        (None, None) => {}
        (Some(motion), Some(count)) => {
            assert_eq!(motion.samples().len() as u64, count, "{name}");
            values.check(&vector(motion.sample_raw(0.3)), Match::Exact, || format!("{name}: root motion"));
            let up = motion.up();
            assert_same(&[up.x, up.y, up.z], &floats(&expected["Up"]), Match::Exact, || format!("{name}: up"));
        }
        (motion, _) => panic!("{name} has the root motion {motion:?}."),
    }
}

#[test]
fn files_of_every_version() {
    let mut values = Values::read("clips.bin");
    for expected in list(&json("clips.json")) {
        let name = text(&expected["File"]);
        let data = file(&format!("clips/{name}.hkx.dcx"));
        let reader = reader(game(&expected["Game"]));

        let skeleton = reader.skeleton(&data, None).unwrap().unwrap();
        check_skeleton(&skeleton, &expected["Skeleton"]);
        assert_eq!(reader.finest_skeleton(&data).unwrap().unwrap().name, text(&expected["Ragdoll"]));
        let clip = reader.clip(&data, None, &skeleton).unwrap();
        check_clip(clip.as_ref(), &skeleton, &expected["Clip"], &mut values, name);

        let scene = reader.scene(&data, None).unwrap();
        assert_eq!(scene.len(), list(&expected["Scene"]).len(), "{name}");
        for (track, expected) in scene.iter().zip(list(&expected["Scene"])) {
            check_skeleton(&track.skeleton, &expected["Skeleton"]);
            let name = format!("{name}, {}", track.skeleton.name);
            check_clip(track.clip.as_ref(), &track.skeleton, &expected["Clip"], &mut values, &name);
        }
    }
    values.finish();
}

/// Of skeletons with as many bones the first one counts, as with .NET's `MaxBy`.
#[test]
fn finest_of_equal_skeletons() {
    let data = file("poses.hkx.dcx");
    let reader = reader(ProjectType::DS3);
    let scene = reader.scene(&data, None).unwrap();
    assert_eq!(scene[0].skeleton.bones.len(), scene[1].skeleton.bones.len());
    assert_eq!(reader.finest_skeleton(&data).unwrap().unwrap(), scene[0].skeleton);
}

#[test]
fn root_motions() {
    let expected = json("root_motions.json");
    let mut values = Values::read("root_motions.bin");
    let scales: Vec<_> = list(&expected["Scales"])
        .iter()
        .map(|scale| {
            let [ground, up, turn] = floats(scale)[..] else { panic!("{scale}") };
            RootMotionScale { ground, up, turn }
        })
        .collect();
    assert_eq!(scales[0], RootMotionScale::ONE);
    assert!(scales[0].is_one() && !scales[1].is_one());

    for motion in list(&expected["Motions"]) {
        let name = || motion.to_string();
        let samples = list(&motion["Samples"]).iter().map(|sample| {
            let [x, y, z, w] = floats(sample)[..] else { panic!("{sample}") };
            Vector4::new(x, y, z, w)
        });
        let [x, y, z] = floats(&motion["Up"])[..] else { panic!("{}", name()) };
        let duration = floats(&motion["Duration"])[0];
        let times = floats(&motion["Times"]);

        let motion = RootMotion::new(samples.collect(), duration, Vector3::new(x, y, z));
        let up = motion.up();
        values.check(&[up.x, up.y, up.z], Match::Exact, name);
        for time in times {
            values.check(&vector(motion.sample_raw(time)), Match::Exact, name);
            for &scale in &scales {
                values.check_matrix(&motion.sample(time, scale), Match::Sines, name);
            }
        }
        for &scale in &scales {
            for position in motion.path(scale) {
                values.check(&[position.x, position.y, position.z], Match::Exact, name);
            }
        }
    }
    values.finish();
}

fn skeleton(bones: usize, slots: usize) -> SkeletonData {
    let bone = |index| Bone { name: format!("{index}"), parent: None, reference_pose: QsTransform::IDENTITY };
    let slot = |index| FloatSlot { name: format!("{index}"), reference: 7.0 };
    SkeletonData {
        name: String::new(),
        bones: (0..bones).map(bone).collect(),
        float_slots: (0..slots).map(slot).collect(),
    }
}

fn at(x: f32) -> QsTransform {
    QsTransform { translation: Vector3::new(x, 0.0, 0.0), ..QsTransform::IDENTITY }
}

/// The C# takes the tracks a binding has beyond those of the clip, and then plays the tracks of the next frame.
#[test]
fn tracks_the_clip_lacks_move_nothing() {
    let frames = || Frames {
        transforms: (0..6).map(|x| at(x as f32)).collect(),
        track_count: 2,
        floats: vec![1.0, 2.0, 3.0],
        float_track_count: 1,
    };
    let binding =
        TrackBinding { bones: &[1, 0, 2, 3], float_slots: &[-1, 0], blend_mode: BlendMode::AdditiveChildSpace };
    let mut clip = Clip::from_frames(frames(), 1.0, &binding, &skeleton(4, 1)).unwrap();
    assert_eq!(numbers(clip.bone_tracks()), "1 0 -1 -1");
    assert_eq!(numbers(clip.float_slot_tracks()), "-1");
    assert_eq!((clip.frame_count, clip.frame_duration, clip.blend_mode), (3, 0.5, BlendMode::AdditiveChildSpace));
    assert_eq!(clip.sample(1, 0.5), at(2.0));
    assert_eq!(clip.sample(2, 0.5), QsTransform::IDENTITY);
    assert_eq!((clip.sample_float(0, 1.5), clip.sample_float(1, 1.5)), (Some(2.5), None));
    assert_eq!(number(clip.track_of(4)), -1);

    // What the caller changes afterwards doesn't lead out of the frames
    clip.frame_count = 100;
    assert_eq!(clip.sample(0, 50.0), at(4.0));

    let few = Frames { transforms: vec![at(1.0)], ..frames() };
    assert_eq!(Clip::from_frames(few, 1.0, &binding, &skeleton(4, 1)), None);
    let none = Frames { track_count: 0, ..frames() };
    assert_eq!(Clip::from_frames(none, 1.0, &binding, &skeleton(4, 1)), None);
    let few_floats = Frames { floats: vec![1.0, 2.0], ..frames() };
    let clip = Clip::from_frames(few_floats, 1.0, &TrackBinding::default(), &skeleton(1, 1)).unwrap();
    assert_eq!((clip.sample_float(0, 0.0), clip.sample_slot(&skeleton(1, 1), 0, 0.0)), (None, 7.0));
}

/// Only the parts of a spline clip that aren't finite are replaced. Interleaved clips keep theirs, as in the C#.
#[test]
fn parts_that_are_not_finite() {
    let data = file("clips/ds3_scene.hkx.dcx");
    let scene = reader(ProjectType::DS3).scene(&data, None).unwrap();
    let clip = scene[0].clip.as_ref().unwrap();
    for frame in [0.0, 10.0, 20.0] {
        assert_eq!(clip.sample(1, frame), QsTransform::IDENTITY);
    }
    // Nor does a track that the clip doesn't have move anything
    assert_eq!(clip.sample(100, 0.0), QsTransform::IDENTITY);
    // At no time at all, the parts that move are lost and the others stay
    for track in 0..6 {
        let QsTransform { translation: t, rotation: r, scale: s } = clip.sample(track, f32::NAN);
        assert!([t.x, t.y, t.z, r.x, r.y, r.z, r.w, s.x, s.y, s.z].iter().all(|part| part.is_finite()));
    }

    let nan = QsTransform { rotation: Quaternion::new(f32::NAN, 0.0, 0.0, 1.0), ..at(1.0) };
    let frames = Frames { transforms: vec![nan], track_count: 1, ..Frames::default() };
    let clip = Clip::from_frames(frames, 1.0, &TrackBinding::default(), &skeleton(1, 0)).unwrap();
    assert!(clip.sample(0, 0.0).rotation.x.is_nan());
}

#[test]
fn clips_are_shared_between_threads() {
    let data = file("clips/er_scene.hkx.dcx");
    let scene = reader(ProjectType::ER).scene(&data, None).unwrap();
    let clip = Arc::new(scene.into_iter().next().unwrap().clip.unwrap());
    let sample = |clip: &Clip| (0..600).map(|i| clip.sample(i % 6, i as f32 / 30.0)).collect::<Vec<_>>();
    let expected = sample(&clip);
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let clip = Arc::clone(&clip);
            std::thread::spawn(move || sample(&clip))
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), expected);
    }
}
