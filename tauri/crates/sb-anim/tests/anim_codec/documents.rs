//! Files of every game: what is read from them, and what they become when their clips are edited.

use crate::motion::MotionClip;
use crate::{fixture, floats, hash, json, list, number, same};
use sb_anim::edit::{self, AnimationContent, NewBone, NewSkeleton, ReferenceFrameContent};
use sb_anim::spline::{ClipShape, SplineEncodeSettings};
use sb_anim::views::{bindings, reference_frames, skeletons, Animation, Binding, ReferenceFrame, Skeleton};
use sb_anim::{replace_clip, ClipFormat, ClipOptions, QsTransform, WrittenClip};
use sb_havok::file::read_compendium;
use sb_havok::{profile, HavokDocument, HavokProfile, ObjectGraph, ObjectId};
use sb_io::{Quaternion, Result, Vector3, Vector4};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::Arc;

const PROFILES: [(&str, &HavokProfile); 12] = [
    ("des", &profile::DES),
    ("des_51", &profile::DES_51),
    ("ds1", &profile::DS1),
    ("ds2", &profile::DS2),
    ("ds3", &profile::DS3),
    ("bb", &profile::BB),
    ("ds1r", &profile::DS1R),
    ("sdt", &profile::SDT),
    ("er", &profile::ER),
    ("nr", &profile::NR),
    ("db_nt", &profile::DB_NT),
    ("ac6", &profile::AC6),
];

/// Goes through the files with the fixture's results for each: one of every game, those whose parts are shared, and one
/// with its types in a compendium.
fn for_each_file(mut check: impl FnMut(&str, HavokDocument, &Value)) {
    let results = json("documents.json");
    let files = list(&results["Files"]);
    assert_eq!(files.len(), PROFILES.len());
    let compendium = Arc::new(read_compendium(&fixture("er.compendium"), &profile::ER).unwrap());
    for result in files.iter().chain(list(&results["Shared"])).chain([&results["Compendium"]]) {
        let name = result["Name"].as_str().unwrap();
        let game = name.trim_end_matches("_shared").trim_end_matches("_compendium");
        let (_, profile) = PROFILES.into_iter().find(|&(name, _)| name == game).unwrap();
        let document = HavokDocument::read(&fixture(&format!("{name}.hkx")), profile, Some(&compendium)).unwrap();
        check(name, document, result);
    }
}

fn text<T: Display>(values: impl IntoIterator<Item = T>) -> String {
    values.into_iter().map(|value| value.to_string()).collect::<Vec<_>>().join(" ")
}

fn vector(v: Vector4) -> String {
    text([v.x, v.y, v.z, v.w])
}

fn skeleton(skeleton: Skeleton) -> Value {
    let bones = 0..skeleton.bone_count();
    json!({
        "Name": skeleton.name,
        "Bones": bones.map(|bone| json!({
            "Name": skeleton.bone_name(bone),
            "Parent": skeleton.parent(bone),
            "Pose": text(floats(&skeleton.reference_pose(bone).unwrap())),
        })).collect::<Vec<_>>(),
        "FloatSlots": (0..skeleton.float_slot_count()).map(|slot| json!({
            "Name": skeleton.float_slot_name(slot),
            "Value": skeleton.reference_float(slot),
        })).collect::<Vec<_>>(),
    })
}

fn animation(objects: &ObjectGraph, id: ObjectId) -> Value {
    let animation = Animation::of(objects, id).unwrap();
    let (duration, tracks) = (animation.duration(), animation.transform_track_count());
    let float_tracks = animation.float_track_count();
    match animation {
        Animation::Spline(spline) => json!({
            "Kind": "Spline",
            "Duration": duration,
            "TransformTrackCount": tracks,
            "FloatTrackCount": float_tracks,
            "FrameCount": spline.frame_count,
            "BlockCount": spline.block_count,
            "MaxFramesPerBlock": spline.max_frames_per_block,
            "FrameDuration": spline.frame_duration,
            "Data": hash(spline.data),
            "BlockOffsets": text(spline.block_offsets),
            "FloatBlockOffsets": text(spline.float_block_offsets),
        }),
        Animation::Interleaved(interleaved) => {
            assert_eq!(interleaved.transform_count(), interleaved.transforms().len());
            json!({
                "Kind": "Interleaved",
                "Duration": duration,
                "TransformTrackCount": tracks,
                "FloatTrackCount": float_tracks,
                "Transforms": interleaved.transforms().map(|t| text(floats(&t))).collect::<Vec<_>>(),
                "Floats": text(interleaved.floats),
            })
        }
        Animation::Quantized(quantized) => {
            let reference = |track| QsTransform {
                translation: Vector3::new(track as f32, track as f32, track as f32),
                ..QsTransform::IDENTITY
            };
            let poses = quantized.decode(reference).unwrap();
            json!({
                "Kind": "Quantized",
                "Duration": duration,
                "TransformTrackCount": tracks,
                "FloatTrackCount": float_tracks,
                "PoseCount": quantized.pose_count().unwrap(),
                "Transforms": poses.transforms.iter().map(|t| text(floats(t))).collect::<Vec<_>>(),
                "Floats": text(poses.floats),
            })
        }
    }
}

fn binding(objects: &ObjectGraph, binding: Binding) -> Value {
    json!({
        "OriginalSkeletonName": binding.original_skeleton_name,
        "TransformTracks": text(binding.transform_track_to_bone_indices),
        "FloatTracks": text(binding.float_track_to_float_slot_indices),
        "BlendHint": binding.blend_hint,
        "Animation": binding.animation.map(|id| animation(objects, id)),
    })
}

fn reference_frame(frame: ReferenceFrame) -> Value {
    json!({
        "Up": vector(frame.up),
        "Forward": vector(frame.forward),
        "Duration": frame.duration,
        "Samples": frame.samples.iter().map(|&sample| vector(sample)).collect::<Vec<_>>(),
    })
}

/// Compares two values, where numbers are 32-bit floats, also those in a text with spaces between them.
fn compare(expected: &Value, actual: &Value, path: &str) {
    let numbers =
        |value: &Value| -> Option<Vec<f32>> { value.as_str()?.split(' ').map(|number| number.parse().ok()).collect() };
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            assert!(expected.keys().eq(actual.keys()), "{path}: {expected:?} in C#, {actual:?} here");
            expected.iter().for_each(|(name, value)| compare(value, &actual[name], &format!("{path}.{name}")));
        }
        (Value::Array(expected), Value::Array(actual)) => {
            assert_eq!(expected.len(), actual.len(), "{path}");
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"));
            }
        }
        (Value::Number(_), Value::Number(_)) => {
            assert_eq!(number(expected) as f32, number(actual) as f32, "{path}");
        }
        _ => match (numbers(expected), numbers(actual)) {
            (Some(a), Some(b)) => {
                assert!(
                    a.len() == b.len() && a.iter().zip(&b).all(|(&a, &b)| same(a, b)),
                    "{path}: {a:?} in C#, {b:?}"
                );
            }
            _ => assert_eq!(expected, actual, "{path}"),
        },
    }
}

#[test]
fn views_match() {
    for_each_file(|name, document, result| {
        let objects = &document.objects;
        let container = edit::container_bindings(&document).ok().map(|bindings| {
            json!({
                "Bindings": bindings.len(),
                "WritesSpline": edit::writes_spline(&document),
                "WritesInterleaved": edit::writes_interleaved(&document),
            })
        });
        let actual = json!({
            "Skeletons": skeletons(objects).map(skeleton).collect::<Vec<_>>(),
            "Bindings": bindings(objects).map(|b| binding(objects, b)).collect::<Vec<_>>(),
            "ReferenceFrames": reference_frames(objects).map(reference_frame).collect::<Vec<_>>(),
            "Container": container,
        });
        compare(&result["Views"], &actual, name);
    });
}

/// The last binding of the file, which is one of the second container's in the files whose parts are shared.
fn elsewhere(document: &HavokDocument) -> ObjectId {
    bindings(&document.objects).last().unwrap().id
}

/// The clip that goes into the files.
struct Edits {
    clip: MotionClip,
}

impl Edits {
    fn replace(
        &self,
        document: &mut HavokDocument,
        skeleton: Option<&str>,
        options: ClipOptions,
    ) -> Result<WrittenClip> {
        self.replace_with(document, skeleton, (20, 2), options)
    }

    fn replace_with(
        &self,
        document: &mut HavokDocument,
        skeleton: Option<&str>,
        (frame_count, track_count): (usize, usize),
        options: ClipOptions,
    ) -> Result<WrittenClip> {
        let shape = ClipShape { frame_count, track_count, ..self.clip.shape() };
        let transform = |track, frame| self.clip.transform(track, frame);
        replace_clip(document, skeleton, shape, transform, |track, frame| self.clip.float(track, frame), options)
    }

    fn apply(&self, name: &str, document: &mut HavokDocument) -> Result<Option<WrittenClip>> {
        let motion = || {
            Some(ReferenceFrameContent {
                forward: Vector4::new(1.0, 0.0, 0.0, 0.0),
                duration: 1.5,
                samples: vec![Vector4::default(), Vector4::new(1.0, 0.0, 2.0, 0.5)],
                ..Default::default()
            })
        };
        let spline = || ClipOptions { format: ClipFormat::Spline, ..Default::default() };
        let interleaved = || ClipOptions { format: ClipFormat::Interleaved, ..Default::default() };
        let auto = ClipOptions::default;
        let character = SplineEncodeSettings::for_character_clips();
        let written = match name {
            "unchanged" => return Ok(None),
            "spline" => self.replace(document, None, spline()),
            "spline with root motion" => {
                self.replace(document, None, ClipOptions { reference_frame: motion(), ..spline() })
            }
            "interleaved" => self.replace(document, None, interleaved()),
            "interleaved with root motion" => {
                self.replace(document, None, ClipOptions { reference_frame: motion(), ..interleaved() })
            }
            "auto" => self.replace(document, None, ClipOptions { settings: character, ..auto() }),
            "auto out of tolerance" => {
                let settings = SplineEncodeSettings { position_tolerance: 1e-7, ..character };
                self.replace(document, None, ClipOptions { settings, ..auto() })
            }
            "second skeleton" => self.replace(document, Some("second"), auto()),
            "second skeleton with root motion" => {
                self.replace(document, Some("second"), ClipOptions { reference_frame: motion(), ..auto() })
            }
            "no animation yet" => {
                self.replace(document, Some("third"), ClipOptions { reference_frame: motion(), ..auto() })
            }
            "unknown skeleton" => self.replace(document, Some("nobody"), auto()),
            "too many tracks" => self.replace_with(document, None, (20, 3), auto()),
            "no frames" => self.replace_with(document, None, (0, 2), interleaved()),
            "twice" => {
                self.replace(document, None, ClipOptions { reference_frame: motion(), ..auto() })?;
                self.replace(document, Some("second"), auto())
            }
            "new skeleton" => return add_actor(document, &mut Names::default()).map(|_| None),
            "new actor with root motion" => {
                add_actor(document, &mut Names::default())?;
                self.replace(document, Some("actor"), ClipOptions { reference_frame: motion(), ..auto() })
            }
            "new actor" => {
                let mut names = Names::default();
                let binding = add_actor(document, &mut names)?;
                let written = self.replace(document, Some("actor"), spline())?;
                edit::set_track_names(document, binding, &[names.get("root"), names.get("arm")])?;
                Ok(written)
            }
            "track names" => return set_names(document, 0, ["one", "two", "one"]),
            "track names without an animation" => return set_names(document, 2, ["one"]),
            "binding without a name" => self.replace(document, None, auto()),
            "binding without a name, with root motion" => {
                self.replace(document, None, ClipOptions { reference_frame: motion(), ..auto() })
            }
            "first of two bindings" => self.replace(document, Some("twice"), auto()),
            "both animations" => {
                self.replace(document, None, ClipOptions { reference_frame: motion(), ..auto() })?;
                self.replace(document, Some("twice"), ClipOptions { reference_frame: motion(), ..auto() })
            }
            "too many float slots" => self.replace(document, Some("floats"), auto()),
            "skeleton of another container" => self.replace(document, Some("elsewhere"), auto()),
            "binding of another container" => {
                let content = match edit::writes_spline(document) {
                    true => AnimationContent::Spline(Default::default()),
                    false => AnimationContent::Interleaved(Default::default()),
                };
                let binding = elsewhere(document);
                return edit::replace_animation(document, binding, content, None).map(|_| None);
            }
            "track names of another container" => {
                let binding = elsewhere(document);
                return edit::set_track_names(document, binding, &["one".into()]).map(|()| None);
            }
            other => panic!("no edit called {other}"),
        };
        written.map(Some)
    }
}

/// Names that are written once if they are used more than once, as the generator's are.
#[derive(Default)]
struct Names(BTreeMap<&'static str, Arc<str>>);

impl Names {
    fn get(&mut self, name: &'static str) -> Arc<str> {
        self.0.entry(name).or_insert_with(|| name.into()).clone()
    }
}

fn set_names<const N: usize>(
    document: &mut HavokDocument,
    binding: usize,
    names: [&'static str; N],
) -> Result<Option<WrittenClip>> {
    let id = edit::container_bindings(document)?[binding].id;
    let mut shared = Names::default();
    edit::set_track_names(document, id, &names.map(|name| shared.get(name))).map(|()| None)
}

fn add_actor(document: &mut HavokDocument, names: &mut Names) -> Result<ObjectId> {
    let root = QsTransform { translation: Vector3::new(1.0, 2.0, 3.0), ..QsTransform::IDENTITY };
    let arm = QsTransform {
        translation: Vector3::new(1.0, 0.0, 0.0),
        rotation: Quaternion::new(0.6, 0.0, 0.0, 0.8),
        scale: Vector3::new(1.0, 1.0, 2.0),
    };
    let bones = vec![
        NewBone { name: names.get("root"), parent: -1, reference_pose: root },
        NewBone { name: names.get("arm"), parent: 0, reference_pose: arm },
    ];
    edit::add_skeleton_binding(document, NewSkeleton { name: "actor".into(), bones })
}

#[test]
fn edited_files_match() {
    let edits = Edits { clip: MotionClip::new(&json("documents.json")["Clip"]) };
    for_each_file(|game, original, result| {
        for expected in list(&result["Edits"]) {
            let name = expected["Name"].as_str().unwrap();
            let mut document = original.clone();
            let mut actual = json!({ "Name": name });
            match edits.apply(name, &mut document) {
                Ok(written) => {
                    let file = document.write().unwrap();
                    actual["Written"] = match written {
                        Some(written) => json!({
                            "Format": format!("{:?}", written.format),
                            "DataBytes": written.data_bytes,
                            "WorstErrorRatio": written.worst_error_ratio,
                            "MaxFramesPerBlock": written.max_frames_per_block,
                        }),
                        None => Value::Null,
                    };
                    actual["Size"] = file.len().into();
                    actual["Hash"] = hash(&file).into();
                }
                Err(e) => actual["Error"] = e.to_string().into(),
            }
            // The ratio is compared as a 32-bit float, which hides the last bit of an arc tangent
            compare(expected, &actual, &format!("{game}, {name}"));
        }
    });
}

#[test]
fn clips_too_large_to_store_are_refused() {
    let mut document = HavokDocument::read(&fixture("er.hkx"), &profile::ER, None).unwrap();
    let shape = ClipShape { frame_count: 1 << 40, track_count: 1, float_count: 0, frame_duration: 1.0 };
    let options = ClipOptions { format: ClipFormat::Interleaved, ..Default::default() };
    let transform = |_, _| panic!("sampled");
    let result = replace_clip(&mut document, Some("third"), shape, transform, |_, _| 0.0, options);
    assert_eq!(result.unwrap_err().to_string(), "A clip of 1099511627776 frames and 1 tracks is too large.");
}

#[test]
fn unsigned_positions_are_cast_as_in_dotnet() {
    let mut document = HavokDocument::read(&fixture("des.hkx"), &profile::DES, None).unwrap();
    let (id, _) = document.objects.objects_of("hkaWaveletSkeletalAnimation").next().unwrap();
    let decode = |document: &HavokDocument| match Animation::of(&document.objects, id) {
        Some(Animation::Quantized(clip)) => clip.decode(|_| QsTransform::IDENTITY).map(|poses| poses.transforms.len()),
        other => panic!("{other:?}"),
    };
    assert!(decode(&document).unwrap() > 0);
    document.objects[id].set("staticMaskIdx", u32::MAX).unwrap();
    assert_eq!(decode(&document).unwrap_err().to_string(), "The quantized animation data ends early.");
}
