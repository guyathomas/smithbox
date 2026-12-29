//! `tests/fixtures/cutscene_core` is made by `parity-app/Generators/ScriptCutsceneCore.cs`: what C# makes of small cutscenes.

mod world;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ed_cutscene::core::actors::{self, ActorTemplate, NewActor};
use ed_cutscene::core::bank;
use ed_cutscene::core::camera::*;
use ed_cutscene::core::cuts::{self, CutClip};
use ed_cutscene::core::length::{change_length, LengthMode};
use ed_cutscene::core::placement::{self, placements, root_of, Stand};
use ed_cutscene::core::*;
use sb_anim::{ClipFormat, QsTransform};
use sb_containers::{Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_io::{Matrix4x4, Quaternion, SoulsFile, Vector3};
use sb_project::vfs::ProjectFiles;
use sb_resources::animation_data::{AnimationReader, SceneTrack};
use sb_settings::Settings;
use serde_json::Value as Json;
use world::*;

const NAME: &str = "s10_00_0010";

fn hash(data: &[u8]) -> String {
    let hash = data.iter().fold(0xcbf29ce484222325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

fn number(value: &Json) -> i32 {
    value.as_i64().unwrap() as i32
}

fn index(value: &Json) -> usize {
    value.as_u64().unwrap() as usize
}

fn float(value: &Json) -> f32 {
    f32::from_bits(value.as_u64().unwrap() as u32)
}

fn vector(values: &[Json]) -> Vector3 {
    Vector3::new(float(&values[0]), float(&values[1]), float(&values[2]))
}

fn quaternion(values: &[Json]) -> Quaternion {
    Quaternion::new(float(&values[0]), float(&values[1]), float(&values[2]), float(&values[3]))
}

/// The C runtime of macOS has other sines and angles than that of the fixtures, in C# as well.
const HAS_SAME_SINES: bool = cfg!(not(target_os = "macos"));

/// C# and Rust take the sines, cosines and angles of different libraries, which differ in the last bits.
#[track_caller]
fn assert_near(actual: &[f32], expected: &[Json], tolerance: f32, about: &str) {
    assert_eq!(actual.len(), expected.len(), "{about}");
    for (at, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        let expected = float(expected);
        let is_near = actual.to_bits() == expected.to_bits()
            || actual.is_nan() && expected.is_nan()
            || (actual - expected).abs() <= tolerance * expected.abs().max(1.0);
        assert!(is_near, "{about}: number {at} is {actual} and not {expected}");
    }
}

fn numbers3(value: Vector3) -> [f32; 3] {
    [value.x, value.y, value.z]
}

fn numbers4(value: Quaternion) -> [f32; 4] {
    [value.x, value.y, value.z, value.w]
}

// ---- A project

// ---- Runs of random edits

fn keys_of(value: &Json) -> CameraKeys {
    let mode = [CameraMode::Vanilla, CameraMode::Offset, CameraMode::Keyed];
    let format = [ClipFormat::Auto, ClipFormat::Spline, ClipFormat::Interleaved];
    let interpolation = [Interpolation::Smooth, Interpolation::Linear, Interpolation::Hold];
    let keys = list(&value["Keys"]).iter().map(|key| {
        let values = list(&key["Values"]);
        CameraKey {
            frame: number(&key["Frame"]),
            values: KeyValues { position: vector(values), rotation: vector(&values[3..]), fov: float(&values[6]) },
            interpolation: named(&interpolation, &key["Interpolation"]),
        }
    });
    CameraKeys::new(named(&mode, &value["Mode"]), named(&format, &value["Format"]), keys.collect())
}

fn named<T: Copy + std::fmt::Debug>(values: &[T], name: &Json) -> T {
    *values.iter().find(|value| format!("{value:?}") == text(name)).unwrap_or_else(|| panic!("{name}"))
}

fn assert_keys(actual: &CameraKeys, expected: &Json, about: &str) {
    let of_expected = keys_of(expected);
    assert_eq!((actual.mode, actual.format), (of_expected.mode, of_expected.format), "{about}");
    let kinds = |keys: &CameraKeys| keys.keys().iter().map(|key| (key.frame, key.interpolation)).collect::<Vec<_>>();
    assert_eq!(kinds(actual), kinds(&of_expected), "{about}");
    for (key, expected) in actual.keys().iter().zip(list(&expected["Keys"])) {
        assert_near(&key_numbers(&key.values), list(&expected["Values"]), 1e-4, &format!("{about}, key {}", key.frame));
    }
}

fn key_numbers(values: &KeyValues) -> Vec<f32> {
    [&numbers3(values.position)[..], &numbers3(values.rotation), &[values.fov]].concat()
}

fn bytes_of(content: &Content) -> Vec<u8> {
    content.to_mqb().to_bytes().unwrap()
}

fn animations(content: &Content) -> Vec<&Arc<Resource>> {
    let mut paths = Vec::new();
    let of_kind = content.resources.iter().filter(|resource| resource.kind() == resource_types::ANIMATION);
    of_kind
        .filter(|resource| {
            let is_new = !paths.contains(&&resource.data.path);
            paths.push(&resource.data.path);
            is_new
        })
        .collect()
}

/// The keys of cameras that clips were imported for can differ in their last bits, so they are compared on their own.
fn assert_state(content: &Content, expected: &Json, about: &str) {
    assert_eq!(hash(&bytes_of(content)), text(&expected["Mqb"]), "{about}: the MQB");
    let files = animations(content).into_iter().map(|animation| match content.havok_of(animation) {
        Some((_, file)) => Json::String(format!("{} {}", hash(&file.working), hash(&file.base))),
        None => Json::Null,
    });
    let (files, expected_files) = (files.collect::<Vec<_>>(), list(&expected["Havok"]));
    if HAS_SAME_SINES {
        assert_eq!(files, expected_files, "{about}: the Havok files");
    } else {
        let are_there = |files: &[Json]| files.iter().map(|file| !file.is_null()).collect::<Vec<_>>();
        assert_eq!(are_there(&files), are_there(expected_files), "{about}: the Havok files");
    }
    let mut cameras: Vec<_> = content.cameras.iter().filter(|(_, keys)| keys.is_used()).collect();
    cameras.sort_by_key(|(id, _)| id.to_ascii_lowercase());
    let expected = list(&expected["Cameras"]);
    let ids: Vec<_> = cameras.iter().map(|(id, _)| id.to_ascii_lowercase()).collect();
    assert_eq!(ids, expected.iter().map(|camera| text(&camera["Id"])).collect::<Vec<_>>(), "{about}: the cameras");
    for ((id, keys), expected) in cameras.iter().zip(expected) {
        assert_keys(keys, &expected["Keys"], &format!("{about}: {id}"));
    }
}

/// The scene of an animation's Havok file: as it is now, or what camera keys apply to.
fn scene(reader: &AnimationReader, content: &Content, animation: &Resource, is_base: bool) -> Vec<SceneTrack> {
    let (_, file) = content.havok_of(animation).unwrap();
    reader.scene(if is_base { &file.base } else { &file.working }, None).unwrap()
}

fn track<'a>(scene: &'a [SceneTrack], name: &str) -> Option<&'a SceneTrack> {
    scene.iter().find(|track| track.skeleton.name.eq_ignore_ascii_case(name))
}

/// C# goes through the Havok files in the order of a dictionary.
fn assert_same_lines(actual: &[String], expected: &Json, about: &str) {
    let mut actual: Vec<_> = actual.iter().map(String::as_str).collect();
    let mut expected: Vec<_> = list(expected).iter().map(text).collect();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected, "{about}");
}

/// The angles of imported clips can differ in their last digits.
fn assert_keys_file(actual: &str, expected: &str, about: &str) {
    assert_eq!(actual.lines().count(), expected.lines().count(), "{about}");
    for (actual, expected) in actual.lines().zip(expected.lines()) {
        let number = |line: &str| line.trim().trim_end_matches(',').parse::<f32>().ok();
        let is_near = match (number(actual), number(expected)) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-4 * b.abs().max(1.0),
            _ => actual == expected,
        };
        assert!(is_near, "{about}: {actual} and not {expected}");
    }
}

fn parent_of<'a>(content: &'a Content, resource: &Resource) -> &'a Arc<Resource> {
    let Link::To(parent) = resource.parent else { panic!("{} has no parent", resource.data.name) };
    content.resource(parent).unwrap()
}

struct Run {
    name: String,
    world: World,
    doc: DocId,
    reader: AnimationReader,
    copied: Option<CutClip>,
}

impl Run {
    /// One step as C# did it. The answer is whether it changed anything.
    fn step(&mut self, step: &Json, about: &str) -> Result<bool> {
        let content = self.world.content(self.doc);
        let cut = || &content.cuts[index(&step["Cut"])];
        let event = || cut().timelines[index(&step["Timeline"])].events[index(&step["Event"])].id;
        let resource = |key: &str| &content.resources[index(&step[key])];
        let name = || text(&step["Name"]);
        let reader = &self.reader;
        match text(&step["Kind"]) {
            "Duplicate" => {
                let copies = step["Copies"].as_bool().unwrap();
                self.edit(|content, new_id| events::duplicate_event(content, event(), copies, new_id))
            }
            "Delete" => self.edit(|content, _| events::delete_event(content, event())),
            "AddOffsets" => self.edit(|content, new_id| events::add_offsets(content, cut().id, new_id)),
            "SetDuration" => self.edit(|content, _| {
                let event = content.event_mut(event()).unwrap();
                events::set_duration(&mut event.data, number(&step["Duration"]));
                Ok(())
            }),
            "AddCut" => {
                assert_eq!(cuts::suggest_name(&content, Some(index(&step["Cut"]))), name(), "{about}");
                assert_eq!(cuts::name_refusal(&content, name(), None), None, "{about}");
                self.edit(|content, new_id| Ok(cuts::add_cut(content, index(&step["Cut"]) + 1, name(), new_id)))
            }
            "RenameCut" => {
                if cuts::name_refusal(&content, name(), Some(cut().id)).is_some() {
                    return Ok(false);
                }
                self.edit(|content, _| cuts::rename_cut(content, cut().id, name()))
            }
            "DeleteCut" => {
                if cuts::delete_refusal(&content).is_some() {
                    return Ok(false);
                }
                self.edit(|content, _| cuts::delete_cut(content, cut().id))
            }
            "Copy" => {
                self.copied = Some(cuts::copy_cut(&content, self.doc, &self.name, cut().id)?);
                Ok(false)
            }
            "Paste" => {
                let (clip, place) = (self.copied.as_ref().unwrap(), index(&step["Cut"]) + 1);
                self.edit(|content, new_id| {
                    Ok(cuts::paste_cut(content, (self.doc, &self.name), place, name(), clip, new_id))
                })
            }
            "SetLength" => {
                let mode = named(&[LengthMode::Hold, LengthMode::Loop, LengthMode::Stretch], &step["Mode"]);
                let last = number(&step["Last"]);
                let mut after = Content::clone(&content);
                let (preview, report) = change_length(&mut after, cut().id, last, mode, reader, None)?;
                let count = |key: &str| index(&step[key]);
                assert_eq!(preview.old_last, number(&step["OldLast"]), "{about}");
                assert_eq!(preview.extended, count("Extended"), "{about}");
                assert_eq!(preview.trimmed.len(), count("Trimmed"), "{about}");
                assert_eq!(preview.removed.len(), count("Removed"), "{about}");
                assert_eq!(preview.keys_dropped, count("KeysDropped"), "{about}");
                assert_eq!(preview.camera_keys_dropped, count("CameraKeysDropped"), "{about}");
                assert_same_lines(&report.problems, &step["Problems"], about);
                assert_same_lines(&report.written, &step["Written"], about);
                self.commit(content.clone(), after)
            }
            "SetEquipDispType" => self.edit(|content, _| {
                Ok(actors::set_equip_disp_type(content, resource("Resource").id, number(&step["Value"])))
            }),
            "RemoveActor" => self.edit(|content, _| actors::remove_actor(content, cut().id, resource("Resource").id)),
            "AddActor" => {
                let animation = content.resource_of(cut().event(event()).unwrap()).unwrap();
                let tracks = scene(reader, &content, animation, false);
                let names = tracks.iter().map(|track| &*track.skeleton.name);
                let second = track(&tracks, "second").unwrap();
                let actor = NewActor {
                    name: actors::suggest_name(&content, names, "c2130"),
                    skeleton: Arc::new(second.skeleton.clone()),
                    clip: Arc::new(second.clip.clone().unwrap()),
                    loops: step["Loops"].as_bool().unwrap(),
                };
                assert_eq!(actor.name, name(), "{about}");
                let stand = Stand { position: vector(list(&step["At"])), facing: float(&step["Facing"]) };
                let place = actor.place_at(number(&step["Frame"]) as f32 * (1.0 / 30.0), stand);
                let frames = index(&step["Frames"]);
                let template = ActorTemplate::find(&content, Some(cut())).unwrap();
                let equip = step["Equip"].as_i64().map(|value| value as i32);
                let mut after = Content::clone(&content);
                actors::change_havok(&mut after, animation.id, |data| {
                    Ok(actors::add_to_havok(reader, data, &actor, &place, frames, 1.0 / 30.0)?.0)
                })?;
                let mut ids = 1_000_000 + after.resources.len() as u32 * 1000;
                let mut new_id = || {
                    ids += 1;
                    ids
                };
                actors::add_actor(&mut after, event(), &actor.name, template, equip, &mut new_id)?;
                self.commit(content.clone(), after)
            }
            "MoveActor" => {
                let actor = resource("Resource");
                let by = Matrix4x4::from_rotation_y(float(&step["Turn"]))
                    * Matrix4x4::from_translation(vector(list(&step["By"])));
                let animation = parent_of(&content, actor).id;
                self.edit(|content, _| {
                    let change = |data: &[u8]| Ok(actors::move_in_havok(reader, data, &actor.data.name, &by)?.0);
                    actors::change_havok(content, animation, change)
                })
            }
            "MovePlayer" => {
                let Some((player, start)) = placement::player(&content, cut()) else { return Ok(false) };
                let animation = parent_of(&content, player);
                let placements = placements(&content, cut());
                let root = root_of(&placements, Some(animation.id), start as f32);
                // The Havok files of animations that the cut has no event of aren't read
                let is_shown = placements.iter().any(|placement| placement.animation == animation.id);
                let world = match content.havok_of(animation).filter(|_| is_shown) {
                    Some(_) => {
                        let tracks = scene(reader, &content, animation, false);
                        let track = track(&tracks, &player.data.name).unwrap();
                        placement::root_world(&track.skeleton, track.clip.as_ref(), start as f32) * root
                    }
                    None => root,
                };
                let from = placement::stand(&world);
                let tolerance = if HAS_SAME_SINES { 1e-4 } else { 1e-3 };
                assert_near(&numbers3(from.position), list(&step["At"]), tolerance, about);
                assert_near(&[from.facing], std::slice::from_ref(&step["AtFacing"]), 1e-3, about);
                // From where C# has it, so that the keys can be compared to the last bit
                let from = Stand { position: vector(list(&step["At"])), facing: float(&step["AtFacing"]) };
                let to = Stand { position: vector(list(&step["To"])), facing: float(&step["Facing"]) };
                self.edit(|content, _| placement::move_cut(content, cut().id, from, to))
            }
            "SetKeys" => {
                let keys = keys_of(&step["Keys"]);
                self.set_keys(&content, resource("Camera"), keys)
            }
            "Import" => {
                let camera = resource("Camera");
                let animation = parent_of(&content, camera);
                let tracks = scene(reader, &content, animation, true);
                let base = BaseCamera::new(track(&tracks, &camera.data.name).unwrap(), 1.0);
                let samples = list(&step["Samples"]).iter().map(|sample| {
                    let sample = list(sample);
                    ClipSample {
                        time: float(&sample[0]),
                        position: vector(&sample[1..]),
                        rotation: quaternion(&sample[4..]),
                    }
                });
                let clip = CameraClip {
                    capture_rate: float(&step["Rate"]),
                    fov_degrees: float(&step["Fov"]),
                    aspect: float(&step["Aspect"]),
                    samples: samples.collect(),
                    ..Default::default()
                };
                assert_eq!(default_key_step(&clip, content.framerate()), number(&step["DefaultStep"]), "{about}");
                let placing = Placing {
                    start_frame: number(&step["Start"]),
                    fit: step["Fit"].as_bool().unwrap(),
                    key_step: number(&step["Step"]),
                };
                let settings = Settings::default();
                let current = content.cameras.get(&camera_id(&content, camera));
                let placements = placements(&content, cut());
                let imported = import(
                    &clip,
                    placing,
                    (cut().duration, content.framerate()),
                    |frame| root_of(&placements, Some(animation.id), frame),
                    |frame| base.pose(frame),
                    current.map(|keys| &**keys),
                    file_fov(clip.fov_radians(), clip.aspect, &settings),
                    &Axes::from_settings(&settings),
                );
                let frames = (imported.first_frame, imported.last_frame);
                assert_eq!(frames, (number(&step["FirstFrame"]), number(&step["LastFrame"])), "{about}");
                assert_eq!(imported.is_cut_off, step["Truncated"].as_bool().unwrap(), "{about}");
                self.set_keys(&content, camera, imported.keys)
            }
            kind => panic!("{kind}"),
        }
    }

    fn set_keys(&self, content: &Content, camera: &Resource, keys: CameraKeys) -> Result<bool> {
        let id = camera_id(content, camera);
        self.edit(|content, _| {
            Arc::make_mut(&mut content.cameras).set(&id, Some(Arc::new(keys)));
            Ok(())
        })
    }

    fn edit<R>(&self, change: impl FnOnce(&mut Content, NewId) -> Result<R>) -> Result<bool> {
        let name = "CUTSCENE_Saved";
        Ok(self.world.project(|project| bank::edit(project, VIEW, self.doc, name, change))?.is_some())
    }

    fn commit(&self, before: Arc<Content>, after: Content) -> Result<bool> {
        let name = "CUTSCENE_Saved";
        let changes = self.world.project(|project| bank::commit(project, VIEW, self.doc, name, before, after))?;
        Ok(changes.is_some())
    }
}

fn camera_id(content: &Content, camera: &Resource) -> String {
    let (key, _) = content.havok_of(parent_of(content, camera)).unwrap();
    format!("{key}/{}", camera.data.name)
}

/// `s10_00_0010`, of a path.
/// The clips of cameras that are made from keys can differ from C#'s in the last bits, and everything else is the same.
fn assert_saved(world: &World, reader: &AnimationReader, path: &str, expected: &Json, about: &str) {
    let (saved, compression) = sb_containers::dcx::decompress(&world.saved(path).unwrap()).unwrap();
    assert_ne!(compression, DcxType::None, "{about}");
    let saved = Bnd4::from_bytes(&saved).unwrap();
    let names = saved.files.iter().map(|file| (file.id, file.name.clone().unwrap()));
    let expected = list(expected);
    let expected_names = expected.iter().map(|file| (number(&file["ID"]), text(&file["Name"]).to_owned()));
    assert_eq!(names.collect::<Vec<_>>(), expected_names.collect::<Vec<_>>(), "{about}");
    for (file, expected) in saved.files.iter().zip(expected) {
        let about = format!("{about}: {}", text(&expected["Name"]));
        let Some(poses) = expected["Camera"].as_array() else {
            let has_angles = about.ends_with(".hkx");
            if HAS_SAME_SINES || !has_angles {
                assert_eq!(hash(&file.bytes), text(&expected["Bytes"]), "{about}");
            }
            continue;
        };
        let tracks = reader.scene(&file.bytes, None).unwrap();
        let camera = track(&tracks, "first").unwrap();
        let last = camera.clip.as_ref().unwrap().frame_count - 1;
        let base = BaseCamera::new(camera, 1.0);
        let frames = (0..=last).filter(|frame| frame % 3 == 0 || *frame == last);
        for (frame, expected) in frames.zip(poses) {
            assert_near(&pose_numbers(&base.pose(frame as f32)), list(expected), 1e-4, &format!("{about}, {frame}"));
        }
    }
}

/// Every edit gives what C# has after it, is undone and redone, and is saved as C# saves it.
fn play(run: &Json, which: usize) {
    let game = game_of(text(&run["Game"]));
    let path = text(&run["Path"]);
    let world = World::new(game, &[(&format!("game/{path}"), &from_base64(text(&run["Data"])))]);
    let name = name_of(path);
    let doc = world.open(&name);
    let reader = world.reader();
    let mut run_of = Run { name: name.clone(), world, doc, reader, copied: None };
    let first = run_of.world.content(doc);
    assert_state(&first, &run["Before"], &format!("run {which}, as it was read"));
    let mut states = vec![first];
    for (at, step) in list(&run["Steps"]).iter().enumerate() {
        let about = format!("run {which}, step {at}, {}", step["Step"]);
        let is_changed = run_of.step(&step["Step"], &about).unwrap_or_else(|error| panic!("{about}: {error}"));
        assert!(!is_changed || step["IsDone"].as_bool().unwrap(), "{about}: C# does nothing");
        let content = run_of.world.content(doc);
        assert_state(&content, &step["After"], &about);
        if is_changed {
            states.push(content);
        }
    }

    let world = &run_of.world;
    for state in states.iter().rev().skip(1) {
        assert!(world.undo());
        assert!(world.content(doc) == *state, "run {which}: undone");
    }
    assert!(!world.undo());
    assert_eq!(world.unsaved(), [""; 0], "run {which}");
    for state in &states[1..] {
        assert!(world.redo());
        assert!(world.content(doc) == *state, "run {which}: redone");
    }

    let is_edited = !world.unsaved().is_empty();
    let report = world.save();
    assert!(report.failed.is_empty(), "run {which}: {report:?}");
    assert_eq!(world.unsaved(), [""; 0], "run {which}");
    if !is_edited {
        return;
    }
    assert_saved(world, &reader, path, &run["SavedFiles"], &format!("run {which}"));
    let keys = world.saved(keys_path(&name).unwrap().as_str().trim_start_matches('/'));
    if let Some(keys) = keys {
        assert_keys_file(&String::from_utf8(keys).unwrap(), text(&run["Keys"]), &format!("run {which}: the keys file"));
    }
}

#[test]
fn edits_are_as_in_csharp() {
    let runs = fixture("runs.json");
    std::thread::scope(|scope| {
        for (which, run) in runs.iter().enumerate() {
            scope.spawn(move || play(run, which));
        }
    });
}

// ---- Cameras

fn pose_of(values: &[Json]) -> CameraPose {
    let bone =
        QsTransform { translation: vector(values), rotation: quaternion(&values[3..]), scale: vector(&values[7..]) };
    CameraPose { bone, fov: float(&values[10]) }
}

fn pose_numbers(pose: &CameraPose) -> Vec<f32> {
    let bone = &pose.bone;
    [&numbers3(bone.translation)[..], &numbers4(bone.rotation), &numbers3(bone.scale), &[pose.fov]].concat()
}

#[test]
fn keys_move_a_camera_as_in_csharp() {
    let axes = Axes::from_settings(&Settings::default());
    for (number, case) in fixture("keys.json").iter().enumerate() {
        let keys = keys_of(&case["Keys"]);
        let base = pose_of(list(&case["Base"]));
        for expected in list(&case["Poses"]) {
            let frame = float(&expected["Frame"]);
            let about = format!("case {number}, frame {frame}");
            let pose = keys.evaluate(frame, base, &axes);
            assert_near(&pose_numbers(&pose), list(&expected["Pose"]), 1e-5, &about);
            let pose = pose_of(list(&expected["Pose"]));
            let key = keys.key_for(frame as i32, pose, base, keys.keys().first(), &axes);
            assert_near(&key_numbers(&key.values), list(&expected["Key"]), 1e-3, &about);
            let nearest = keys.nearest(frame as i32).map(|key| i64::from(key.frame));
            assert_eq!(nearest, expected["Nearest"].as_i64(), "{about}");
        }
    }
}

#[test]
fn angles_are_as_in_csharp() {
    let axes = Axes::from_settings(&Settings::default());
    for (number, case) in fixture("angles.json").iter().enumerate() {
        let (rotation, degrees) = (quaternion(list(&case["Rotation"])), vector(list(&case["Degrees"])));
        let check = |actual: &[f32], key: &str, tolerance| {
            let expected = &case[key];
            let expected = expected.as_array().map_or(std::slice::from_ref(expected), |values| values);
            assert_near(actual, expected, tolerance, &format!("case {number}, {key}"));
        };
        check(&numbers4(axes.from_angles(degrees)), "FromAngles", 1e-6);
        check(&numbers3(axes.to_angles(rotation)), "ToAngles", 1e-4);
        check(&numbers4(axes.from_local_angles(degrees)), "FromLocal", 1e-6);
        check(&numbers3(axes.to_local_angles(rotation)), "ToLocal", 1e-4);
        let view = axes.from_view(vector(list(&case["Forward"])), vector(list(&case["Up"])));
        check(&numbers4(view), "FromView", 1e-6);
        check(&[placement::wrap_radians(degrees.x)], "Wrap", 1e-6);
        check(&[placement::normalize_degrees(degrees.y * 30.0)], "Normalize", 1e-6);
        check(&[placement::facing_of(&Matrix4x4::from_quaternion(rotation))], "Facing", 1e-5);
    }
}

// ---- Names

#[test]
fn names_are_as_in_csharp() {
    let names = fixture_value("names.json");
    for case in list(&names["Folders"]) {
        let path = text(&case["Path"]);
        assert_eq!(paths::cut_folder(path).as_deref(), case["Folder"].as_str(), "{path}");
        assert_eq!(paths::replace_folder(path, "cut0010", "cut0077"), text(&case["Replaced"]), "{path}");
    }
    for case in list(&names["Cuts"]) {
        let name = text(&case["Name"]);
        assert_eq!(paths::cut_number(name).map(i64::from), case["Number"].as_i64(), "{name}");
    }
    for case in list(&names["Actors"]) {
        let name = text(&case["Name"]);
        assert_eq!(cast::part_names(name), list(&case["Parts"]), "{name}");
    }
    for case in list(&names["Names"]) {
        let name = text(&case["Name"]);
        assert_eq!(paths::is_cutscene_name(name), case["IsMatch"].as_bool().unwrap(), "{name}");
    }
}

// ---- Files

/// Without those that the lists of the games' files have, and that aren't here.
fn names(world: &World) -> Vec<String> {
    let is_here = |cutscene: &&bank::Cutscene| {
        cutscene.origin != bank::Origin::Game || world.folder.join("game").join(&cutscene.path.as_str()[1..]).exists()
    };
    world.read(|_, bank| bank.cutscenes().filter(is_here).map(|cutscene| cutscene.name.clone()).collect())
}

/// What is in the cutscenes, by name.
fn contents(world: &World) -> Vec<(String, Option<Arc<Content>>, bool)> {
    let one = |cutscene: &bank::Cutscene| (cutscene.name.clone(), cutscene.content().cloned(), cutscene.is_reverting);
    world.read(|_, bank| bank.cutscenes().map(one).collect())
}

/// An edit that is easy to tell.
fn lengthen(world: &World, doc: DocId) {
    let change = |content: &mut Content, _: NewId<'_>| {
        let cut = content.cuts[0].id;
        content.cut_mut(cut).unwrap().duration += 100;
        Ok(())
    };
    world.project(|project| bank::edit(project, VIEW, doc, "CUTSCENE_Saved", change)).unwrap().unwrap();
}

#[test]
fn new_cutscenes_are_as_in_csharp() {
    for case in fixture("files.json") {
        let (world, doc) = world_of(&case);
        let reader = world.reader();
        let content = world.content(doc);
        let has_file = |path: &sb_project::vfs::VfsPath| {
            let path = path.as_str().trim_start_matches('/');
            ["game", "project"].iter().any(|part| world.folder.join(part).join(path).exists())
        };
        let suggested = world.read(|_, bank| bank.suggest_name(doc, has_file).unwrap());
        assert_eq!(suggested, text(&case["Suggested"]));
        let others = content.cuts.iter().map(|cut| Json::from(starter::describe(&content, cut)));
        assert_eq!(others.collect::<Vec<_>>(), list(&case["OtherActors"]));

        let name = name_of(text(&case["Path"]));
        let copied = cuts::copy_cut(&content, doc, &name, content.cuts[1].id).unwrap();
        let starter = starter::strip(&copied).unwrap();
        let cx = world.cx();
        let mut renamed = doc;
        for made in list(&case["Made"]) {
            let name = text(&made["Name"]);
            match text(&made["Kind"]) {
                "Blank" => drop(bank::add_blank(&cx, VIEW, doc, name).unwrap()),
                "Starter" => drop(bank::add_starter(&cx, VIEW, doc, name, &starter).unwrap()),
                "Copy" => drop(bank::paste(&cx, VIEW, doc, name).unwrap()),
                "Rename" => renamed = bank::rename(&cx, VIEW, doc, name).unwrap().unwrap(),
                kind => panic!("{kind}"),
            }
            assert_eq!(world.unsaved(), [text(&made["Path"])]);
            let report = world.save();
            assert!(report.failed.is_empty(), "{report:?}");
            let path = text(&made["Path"]).trim_start_matches('/');
            assert_saved(&world, &reader, path, &made["Files"], name);
        }
        assert_eq!(names(&world), list(&case["Listed"]));
        for refusal in list(&case["Refusals"]) {
            let name = text(&refusal["Name"]);
            let actual = world.read(|_, bank| bank.name_refusal(renamed, name, has_file));
            assert_eq!(actual, refusal["Refusal"].as_str(), "{name}");
        }

        // As the project is opened again
        let made: Vec<_> =
            contents(&world).into_iter().filter_map(|(name, content, _)| Some((name, content?))).collect();
        let again = World::in_folder(game_of(text(&case["Game"])), world.folder.clone(), false);
        for (name, content) in made {
            let read = again.content(again.open(&name));
            assert_eq!(bytes_of(&read), bytes_of(&content), "{name}");
            let files = |content: &Content| {
                let mut files: Vec<_> =
                    content.havok.iter().map(|(key, file)| (key.clone(), hash(&file.working))).collect();
                files.sort();
                files
            };
            assert_eq!(files(&read), files(&content), "{name}");
        }
    }
}

#[test]
fn whole_cutscenes_are_undone() {
    let case = &fixture("files.json")[0];
    let (world, doc) = world_of(case);
    let cx = world.cx();
    lengthen(&world, doc);
    let mut states = vec![contents(&world)];
    let copy = bank::paste(&cx, VIEW, doc, "s10_00_8001").unwrap();
    states.push(contents(&world));
    lengthen(&world, copy);
    states.push(contents(&world));
    // With what isn't saved yet. The game's own one is in the list again, as the game has it
    let renamed = bank::rename(&cx, VIEW, doc, "s10_00_8002").unwrap().unwrap();
    states.push(contents(&world));
    assert_eq!(names(&world), [NAME, "s10_00_8001", "s10_00_8002"]);
    lengthen(&world, renamed);
    states.push(contents(&world));
    bank::delete(&cx, VIEW, copy).unwrap();
    states.push(contents(&world));
    assert_eq!(names(&world), [NAME, "s10_00_8002"]);

    for _ in 0..2 {
        for state in states.iter().rev().skip(1) {
            assert!(world.undo());
            assert!(contents(&world) == *state);
        }
        for state in &states[1..] {
            assert!(world.redo());
            assert!(contents(&world) == *state);
        }
    }

    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(world.unsaved(), [""; 0]);
    assert!(world.saved("cutscene/s10_00_8002.cutscenebnd.dcx").is_some());
    assert!(world.saved("cutscene/s10_00_8001.cutscenebnd.dcx").is_none(), "it was made and deleted");
    assert!(world.saved(text(&case["Path"])).is_none(), "only the new name is saved");
}

/// What a save does with the files of deleted cutscenes, and what an undo after it gives.
#[test]
fn deleted_files_go_to_the_backup() {
    let case = &fixture("files.json")[0];
    let path = text(&case["Path"]);
    let (world, doc) = world_of(case);
    let cx = world.cx();
    assert!(bank::delete(&cx, VIEW, doc).is_err(), "only the game has it");

    // The game has it too: then its file is used again
    lengthen(&world, doc);
    let edited = bytes_of(&world.content(doc));
    assert!(world.save().failed.is_empty());
    assert!(world.saved(path).is_some());
    bank::delete(&cx, VIEW, doc).unwrap();
    assert!(world.read(|_, bank| bank.cutscene(doc).unwrap().is_reverting));
    assert!(world.project(|project| bank::snapshot(project, doc)).is_err(), "it can't be edited");
    assert!(bank::rename(&cx, VIEW, doc, "s10_00_8001").is_err());
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.saved(path).is_none());
    assert_eq!(names(&world), [NAME]);
    let doc = world.open(NAME);
    assert_ne!(bytes_of(&world.content(doc)), edited, "as the game has it");

    // Of the project alone
    let copy = bank::paste(&cx, VIEW, doc, "s10_00_8001").unwrap();
    assert!(world.save().failed.is_empty());
    let copy_path = "cutscene/s10_00_8001.cutscenebnd.dcx";
    assert!(world.saved(copy_path).is_some());
    bank::delete(&cx, VIEW, copy).unwrap();
    assert_eq!(names(&world), [NAME]);
    assert!(world.saved(copy_path).is_some(), "until the save");
    assert!(world.undo());
    assert_eq!(names(&world), [NAME, "s10_00_8001"]);
    assert_eq!(world.unsaved(), [""; 0]);
    assert!(world.redo());
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.saved(copy_path).is_none());
    assert_eq!(world.unsaved(), [""; 0]);
}

#[test]
fn recovery_reports_deletion_and_revert_but_saves_other_cutscenes() {
    let case = &fixture("files.json")[0];
    let (world, doc) = world_of(case);
    let cx = world.cx();
    lengthen(&world, doc);
    let copy = bank::paste(&cx, VIEW, doc, "s10_00_8001").unwrap();
    assert!(world.save().failed.is_empty());
    let original = text(&case["Path"]);
    let copied = "cutscene/s10_00_8001.cutscenebnd.dcx";
    let before = [original, copied].map(|path| world.saved(path).unwrap());

    bank::paste(&cx, VIEW, doc, "s10_00_8002").unwrap();
    bank::delete(&cx, VIEW, doc).unwrap(); // Revert the game's cutscene.
    bank::delete(&cx, VIEW, copy).unwrap(); // Remove a project-only cutscene.
    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().redirect_writes(&folder).unwrap());
    let report = world.save();
    assert_eq!(report.failed.len(), 2, "{report:?}");
    assert!(report.failed.iter().all(|file| file.error.code == ErrorCode::Refused));
    assert_eq!(world.unsaved(), [format!("/{original}"), format!("/{copied}")]);
    assert!(world.read(|_, bank| bank.cutscene(doc).unwrap().is_reverting));
    for (path, bytes) in [original, copied].into_iter().zip(before) {
        assert_eq!(world.saved(path).unwrap(), bytes);
        assert!(!folder.join(path).exists());
    }
    let new = "cutscene/s10_00_8002.cutscenebnd.dcx";
    assert!(folder.join(new).is_file());
    assert!(world.saved(new).is_none());
}

fn clip<'a>(binder: &'a Bnd4, key: &str) -> &'a [u8] {
    let file = binder.files.iter().find(|file| file.name.as_deref().and_then(paths::havok_key).as_deref() == Some(key));
    &file.unwrap().bytes
}

#[test]
fn a_duration_edit_preserves_new_and_replaced_clips_and_does_not_claim_them() {
    let case = &fixture("files.json")[0];
    let (world, doc) = world_of(case);
    let path = text(&case["Path"]);
    let live = world.folder.join("project").join(path);
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    let (mut binder, _) = sb_containers::read_file::<Bnd4>(&from_base64(text(&case["Data"]))).unwrap();
    let first = "cut0010/a1000";
    let newer = clip(&binder, "cut0020/a2000").to_vec();
    let original = binder.files.iter_mut().find(|file| file.name.as_ref().unwrap().ends_with("a1000.hkx")).unwrap();
    assert!(original.bytes != newer);
    let mut extra = original.clone();
    extra.name = Some(r"cut0030\a3000.hkx".to_owned());
    extra.id += 30_000;
    original.bytes.clone_from(&newer);
    binder.files.push(extra.clone());
    fs::write(&live, binder.to_bytes().unwrap()).unwrap();
    lengthen(&world, doc);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let saved = fs::read(&live).unwrap();
    let (on_disk, _) = sb_containers::read_file::<Bnd4>(&saved).unwrap();
    assert_eq!(clip(&on_disk, first), newer);
    assert_eq!(clip(&on_disk, "cut0030/a3000"), extra.bytes);

    // The in-memory clip still has the old bytes. A later edit to it conflicts.
    let local = world.content(doc).havok["cut0020/a2001"].working.clone();
    let change = |content: &mut Content, _: NewId<'_>| {
        Arc::make_mut(&mut content.havok).get_mut(first).unwrap().working = local.clone();
        Ok(())
    };
    world.project(|project| bank::edit(project, VIEW, doc, "CUTSCENE_Saved", change)).unwrap().unwrap();
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&live).unwrap(), saved);
    assert_eq!(world.unsaved(), [format!("/{path}")]);

    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().redirect_writes(&folder).unwrap());
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let (copy, _) = sb_containers::read_file::<Bnd4>(&fs::read(folder.join(path)).unwrap()).unwrap();
    assert_eq!(clip(&copy, first), &*local);
    assert_eq!(clip(&copy, "cut0030/a3000"), extra.bytes);
    assert_eq!(fs::read(&live).unwrap(), saved);
}

#[test]
fn a_changed_mqb_or_ambiguous_clip_stops_the_save() {
    let case = &fixture("files.json")[0];
    let (world, doc) = world_of(case);
    let path = text(&case["Path"]);
    let live = world.folder.join("project").join(path);
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    lengthen(&world, doc);
    for scenario in ["mqb", "duplicate", "missing"] {
        let (mut binder, _) = sb_containers::read_file::<Bnd4>(&from_base64(text(&case["Data"]))).unwrap();
        match scenario {
            "mqb" => binder.files[0].bytes.push(0),
            "duplicate" => {
                let mut duplicate = binder.files[1].clone();
                duplicate.id += 30_000;
                binder.files.push(duplicate);
            }
            _ => {
                binder.files.remove(1);
            }
        }
        let external = binder.to_bytes().unwrap();
        fs::write(&live, &external).unwrap();
        let report = world.save();
        assert_eq!(report.failed.len(), 1, "{scenario}: {report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&live).unwrap(), external);
        assert_eq!(world.unsaved(), [format!("/{path}")]);
    }
}

#[test]
fn a_new_cutscene_does_not_replace_a_file_created_after_paste() {
    let case = &fixture("files.json")[0];
    let (world, doc) = world_of(case);
    bank::paste(&world.cx(), VIEW, doc, "s10_00_8001").unwrap();
    let path = "cutscene/s10_00_8001.cutscenebnd.dcx";
    let live = world.folder.join("project").join(path);
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    fs::write(&live, b"from another tool").unwrap();
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&live).unwrap(), b"from another tool");
    assert_eq!(world.unsaved(), [format!("/{path}")]);
}

#[test]
fn two_views_edit_one_cutscene() {
    let case = &fixture("files.json")[0];
    let (world, doc) = world_of(case);
    let first = world.content(doc);
    let edit = |view: u32, change: &dyn Fn(&mut Content)| {
        let change = |content: &mut Content, _: NewId<'_>| {
            change(content);
            Ok(())
        };
        world.project(|project| bank::edit(project, view, doc, "CUTSCENE_Saved", change)).unwrap().unwrap()
    };
    let cuts: Vec<_> = first.cuts.iter().map(|cut| cut.id).collect();
    edit(0, &|content| content.cut_mut(cuts[0]).unwrap().duration = 77);
    edit(1, &|content| content.cut_mut(cuts[1]).unwrap().duration = 88);
    // Each view undoes its own step, and the other one stays
    assert!(world.undo());
    let durations = |content: &Content| content.cuts.iter().map(|cut| cut.duration).collect::<Vec<_>>();
    assert_eq!(durations(&world.content(doc)), [first.cuts[0].duration, 88]);
    assert!(world.redo());
    assert_eq!(durations(&world.content(doc)), [77, 88]);

    // Not when the other view changed the same since
    edit(1, &|content| content.cut_mut(cuts[0]).unwrap().duration = 99);
    assert!(world.project(|project| project.undo(bank::history(0))).is_err());
    assert_eq!(durations(&world.content(doc)), [99, 88]);
}

#[test]
fn camera_keys_always_apply_to_the_clip_of_the_game() {
    let case = &fixture("files.json")[0];
    let game = game_of(text(&case["Game"]));
    let path = text(&case["Path"]);
    let (world, doc) = world_of(case);
    let reader = world.reader();
    let first = world.content(doc);
    let camera = first.resources.iter().find(|resource| resource.kind() == resource_types::CAMERA).unwrap();
    let id = camera_id(&first, camera);
    let key = first.havok_of(parent_of(&first, camera)).unwrap().0.to_owned();
    let set = |world: &World, doc: DocId, keys: Option<CameraKeys>| {
        let change = |content: &mut Content, _: NewId<'_>| {
            Arc::make_mut(&mut content.cameras).set(&id, keys.map(Arc::new));
            Ok(())
        };
        world.project(|project| bank::edit(project, VIEW, doc, "CUTSCENE_Saved", change)).unwrap().unwrap();
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
    };
    let up = KeyValues { position: Vector3::new(0.0, 5.0, 0.0), ..KeyValues::default() };
    let up = CameraKey { frame: 0, values: up, interpolation: Interpolation::Hold };
    let keys = CameraKeys::new(CameraMode::Offset, ClipFormat::Interleaved, vec![up]);
    let clip_of = |data: &[u8]| {
        let tracks = reader.scene(data, None).unwrap();
        let base = BaseCamera::new(track(&tracks, &camera.data.name).unwrap(), 1.0);
        base.pose(3.0).bone.translation
    };
    let saved = || {
        let (saved, _) = sb_containers::dcx::decompress(&world.saved(path).unwrap()).unwrap();
        let files = Bnd4::from_bytes(&saved).unwrap().files;
        let file = files.into_iter().find(|file| paths::havok_key(file.name.as_ref().unwrap()).as_ref() == Some(&key));
        file.unwrap().bytes
    };
    let of_game = first.havok[&key].working.clone();
    let expected = clip_of(&of_game) + Vector3::new(0.0, 5.0, 0.0);

    set(&world, doc, Some(keys.clone()));
    assert!((clip_of(&saved()) - expected).length() < 1e-4);
    assert_eq!(world.content(doc).havok[&key].working, of_game, "only what is written has the camera");

    // With the project opened again the keys are there, and another save doesn't move the camera once more
    let again = World::in_folder(game, world.folder.clone(), false);
    let doc = again.open(NAME);
    let read = again.content(doc);
    assert_eq!(**read.cameras.get(&id).unwrap(), keys);
    assert_eq!(read.havok[&key].base, of_game);
    lengthen(&again, doc);
    assert!(again.save().failed.is_empty());
    assert!((clip_of(&saved()) - expected).length() < 1e-4);

    // Without the keys it is as in the game
    set(&again, doc, None);
    assert_eq!(saved(), *of_game);
}

#[test]
fn a_racing_camera_file_cannot_leave_a_partially_saved_binder() {
    let case = &fixture("files.json")[0];
    let path = text(&case["Path"]);
    let (world, doc) = world_of(case);
    let content = world.content(doc);
    let camera = content.resources.iter().find(|resource| resource.kind() == resource_types::CAMERA).unwrap();
    let id = camera_id(&content, camera);
    let up = KeyValues { position: Vector3::new(0.0, 5.0, 0.0), ..KeyValues::default() };
    let up = CameraKey { frame: 0, values: up, interpolation: Interpolation::Hold };
    let keys = CameraKeys::new(CameraMode::Offset, ClipFormat::Interleaved, vec![up]);
    let change = |content: &mut Content, _: NewId<'_>| {
        Arc::make_mut(&mut content.cameras).set(&id, Some(Arc::new(keys.clone())));
        Ok(())
    };
    world.project(|project| bank::edit(project, VIEW, doc, "CUTSCENE_Saved", change)).unwrap().unwrap();
    let target = keys_path(NAME).unwrap();
    let live = world.folder.join("project").join(target.relative());
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let other = live.clone();
    files.before_write(move |_| {
        fs::write(&other, b"{}").unwrap();
        Ok(())
    });
    assert_eq!(world.save().failed.len(), 1);
    files.before_write(|_| Ok(()));
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert!(world.saved(path).is_none());
    assert_eq!(world.unsaved(), [format!("/{path}")]);

    let folder = world.folder.join("recovered");
    files.redirect_writes(&folder).unwrap();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let recovered = parse(&fs::read(folder.join(target.relative())).unwrap()).unwrap();
    assert!(recovered.iter().any(|(camera, saved)| camera == &id && **saved == keys));
    assert!(folder.join(path).is_file());
    assert!(world.saved(path).is_none());
    assert_eq!(fs::read(&live).unwrap(), b"{}");
}

#[test]
fn parameters_are_described_as_in_csharp() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/CUTSCENE/MQB Meta.json");
    let meta = meta::Meta::load(&path, |pattern| panic!("{pattern}")).unwrap();
    for case in fixture("meta.json") {
        let parameter = text(&case["Parameter"]);
        let found = meta.find(parameter).unwrap_or_default();
        assert_eq!(found.name, case["Name"].as_str().unwrap_or_default(), "{parameter}");
        assert_eq!(found.description, text(&case["Description"]), "{parameter}");
    }
}

#[test]
fn new_events_and_cuts_are_made_from_what_there_is() {
    let (world, doc) = world_of(&fixture("files.json")[0]);
    let content = world.content(doc);
    let index = bank::index(&world.cx()).unwrap();
    let mut kinds: Vec<_> = index.templates.iter().map(|template| template.kind).collect();
    kinds.sort_unstable();
    let mut expected: Vec<_> = content.cuts.iter().flat_map(|cut| cut.events()).collect::<Vec<_>>();
    expected.retain(|event| resource_types::can_template(content.resource_of(event).unwrap().kind()));
    let mut expected: Vec<_> = expected.iter().map(|event| content.resource_of(event).unwrap().kind()).collect();
    expected.sort_unstable();
    expected.dedup();
    assert_eq!(kinds, expected);
    assert_eq!(index.templates[0].source, format!("{NAME} cut0010"));
    let starters: Vec<_> = index.starters.iter().map(|starter| starter.other_actors).collect();
    assert_eq!(starters, [1, 2], "the simplest first");
}

#[test]
fn actors_are_parts_of_the_map() {
    use sb_maps::read::MapFile;
    use sb_msb::ds3::parts::{EnemyBase, Part, PartData};
    use sb_msb::Entry;
    let map = |parts: &[(&str, i32)]| {
        let mut file = sb_msb::ds3::MapFile::default();
        for (name, npc_param_id) in parts {
            let enemy = EnemyBase { npc_param_id: *npc_param_id, ..EnemyBase::default() };
            let mut part = Part::new_of(0);
            (part.name, part.data) = ((*name).to_owned(), PartData::Enemy(enemy));
            file.parts.entries.push(part);
        }
        MapFile::DS3(file)
    };
    let maps = [
        ("m30_00_00_00".to_owned(), map(&[("c1430_0001", 10), ("c1430_9002", 11)])),
        ("m30_00_01_00".to_owned(), map(&[("C1430_0002", 12), ("c0000_0001", 13)])),
    ];
    let find = |actor: &str| cast::find(&maps, actor).map(|found| (found.map, found.part, found.npc_param));
    let entry = |map: &str, part: &str, param| Some((map.to_owned(), part.to_owned(), param));
    assert_eq!(find("c1430_0001"), entry("m30_00_00_00", "c1430_0001", 10));
    assert_eq!(find("c1430_0002"), entry("m30_00_01_00", "C1430_0002", 12), "in any map before the other name");
    assert_eq!(find("c1430_0003"), None);
    assert_eq!(find("c0000_0001"), entry("m30_00_01_00", "c0000_0001", 13));
    assert_eq!(find("o1430_0001"), None);

    let names = ["m30_00_01_00", "m30_00_00_00", "m30_01_00_00", "m31_00_00_00"];
    assert_eq!(cast::candidate_maps(&names, "s30_00_0010", None), ["m30_00_00_00", "m30_00_01_00"]);
    let shown = cast::candidate_maps(&names, "s30_00_0010", Some("M31_00_00_00"));
    assert_eq!(shown, ["m31_00_00_00", "m30_00_00_00", "m30_00_01_00"]);
}
