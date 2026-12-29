//! The same characters, edits, work files and exports as in the C# program.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use common::*;
use ed_animation::bank::{add_clip, compared_clip, delete_clip, edit_clip, CompareWith, OpenCharacter};
use ed_animation::names::{animation_id, animation_name};
use ed_animation::retarget::{file_skeleton_key, Preset, PresetOf};
use sb_clip::editable::EditableClip;
use sb_containers::binder::FileFlags;
use sb_containers::dcx::{is_dcx, unwrap_dcx};
use sb_containers::{BinderFile, Bnd3, Bnd4, DcxType};
use sb_contract::ProjectType;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_settings::json::NEWLINE;
use serde::Deserialize;
use serde_json::{json, Value as Json};

fn flag(value: bool) -> char {
    char::from(b'0' + u8::from(value))
}

fn clip_lines(open: &OpenCharacter) -> Vec<String> {
    let line = |clip: &std::sync::Arc<ed_animation::bank::ClipSource>| {
        let state = open.state(clip.id);
        let flags: String =
            [clip.is_new(), state.is_edited, state.is_unsaved, state.is_unexported].into_iter().map(flag).collect();
        let used = flag(open.is_used(clip.animation_id));
        let (name, id, binder_id, file) = (&clip.name, clip.animation_id, clip.binder_id, &clip.file_name);
        format!("{name}|{id}|{binder_id}|{}|{file}|{flags}|{used}", clip.binder.as_str())
    };
    open.clips().iter().map(line).collect()
}

/// The animations with an entry. The C# program has no names for the events of the remaster.
fn event_lines(open: &OpenCharacter) -> Vec<String> {
    let acts = &open.time_acts;
    let line = |id: i64| {
        let events = acts.events(id)?.iter().map(|event| {
            let name = acts.event_name(event.event_type).filter(|_| open.character.game() != ProjectType::DS1R);
            let name = name.map(|name| format!(" {name}")).unwrap_or_default();
            let first = event.first_field.map(|value| value.to_string()).unwrap_or_default();
            format!("[{}]{name} {}-{} {first}", event.event_type, event.start, event.end)
        });
        let source = acts.imported_from(id).map(|id| id.to_string()).unwrap_or_default();
        Some(format!("{id}<{source}: {}", events.collect::<Vec<_>>().join(", ")))
    };
    (0..2_000_000).filter_map(line).collect()
}

fn content(clip: &EditableClip) -> String {
    let baked = clip.baked();
    let frames = &baked.frames;
    let count = frames.count();
    let pose = [0, count / 2, count - 1].into_iter().flat_map(|frame| frames.pose(frame)).map(|t| {
        let (a, b) = (t.translation, t.rotation);
        [a.x, a.y, a.z, b.x, b.y, b.z, b.w, t.scale.x].map(|value| value.to_string()).join(",")
    });
    let motion = frames.root_motion().map_or("-".to_owned(), |motion| {
        motion
            .iter()
            .map(|m| [m.x, m.y, m.z, m.w].map(|value| value.to_string()).join(","))
            .collect::<Vec<_>>()
            .join(";")
    });
    let bones = baked.track_to_bone.iter().map(i16::to_string).collect::<Vec<_>>().join(",");
    format!(
        "{count}|{}|{}|{:?}|{bones}|{}|{}|{}|{motion}",
        baked.track_count(),
        baked.frame_duration,
        baked.blend_mode,
        clip.layers.len(),
        clip.active_layer,
        pose.collect::<Vec<_>>().join(";")
    )
}

/// The same but for the last digits of numbers.
#[track_caller]
fn assert_close(ours: Option<String>, theirs: &Option<String>, what: &str) {
    let (Some(ours), Some(theirs)) = (&ours, theirs) else {
        assert_eq!(&ours, theirs, "{what}");
        return;
    };
    let split = |text: &str| text.split(['|', ',', ';']).map(str::to_owned).collect::<Vec<_>>();
    let (a, b) = (split(ours), split(theirs));
    let is_close = |(a, b): (&String, &String)| {
        a == b
            || matches!((a.parse::<f32>(), b.parse::<f32>()), (Ok(a), Ok(b)) if (a - b).abs() <= 1e-5 * a.abs().max(1.0))
    };
    assert!(a.len() == b.len() && a.iter().zip(&b).all(is_close), "{what}\n{ours}\n{theirs}");
}

fn assert_state(world: &World, theirs: &State, what: &str) {
    let clips = world.read(|project, open| {
        let character = &open.character;
        assert_eq!((&character.name, &character.set), (&theirs.name, &theirs.set_name), "{what}");
        let binders: Vec<_> = character.binders.iter().map(|path| path.as_str().to_owned()).collect();
        assert_eq!(binders, theirs.binder_paths, "{what}");
        assert_eq!(clip_lines(open), theirs.clips, "{what}");
        assert_eq!(open.deleted().iter().map(|clip| clip.name.clone()).collect::<Vec<_>>(), theirs.deleted, "{what}");
        assert_eq!(project.documents().is_unsaved(open.doc), theirs.has_unsaved_changes, "{what}");
        assert_eq!(!open.unexported_binders().is_empty(), theirs.has_unexported_changes, "{what}");
        let behaviors = character.behavior_clips.as_ref().map(|clips| clips.iter().copied().collect());
        assert_eq!(behaviors, theirs.behaviors, "{what}");
        assert_eq!(event_lines(open), theirs.events, "{what}");
        open.clips().to_vec()
    });
    for (at, clip) in clips.iter().enumerate() {
        let what = format!("{what}: {}", clip.name);
        assert_close(world.content(clip.id).map(|clip| content(&clip)), &theirs.contents[at], &what);
        let vanilla = compared_clip(&world.cx(), clip.id, CompareWith::Vanilla).unwrap();
        assert_close(vanilla.map(|clip| content(&clip)), &theirs.vanilla[at], &format!("{what} of the game"));
    }
}

fn assert_gravity(world: &World, clip: u32, theirs: &GravityCase, what: &str) {
    let content = world.content(clip).unwrap();
    let (check, acts, animation) =
        world.read(|_, open| (open.gravity, open.time_acts.clone(), open.source(clip).unwrap().animation_id));
    assert_eq!(check.flag.is_some(), theirs.supported, "{what}");
    if !theirs.supported {
        return;
    }
    let result = check.check(&acts, animation, &content);
    let ours = match result.problem {
        Some(problem) => format!("{problem:?}"),
        None => "Fine".to_owned(),
    };
    // C# has another word for a clip that stays down
    if let Some(rise) = result.rise {
        assert_eq!(ours, theirs.result, "{what}");
        let (frames, height) = theirs.rise.split_once(' ').unwrap();
        assert_eq!(format!("{}-{}", rise.first, rise.peak), frames, "{what}");
        assert!((rise.height - height.parse::<f32>().unwrap()).abs() < 1e-3, "{what}: {}", rise.height);
    } else {
        assert!(result.problem.is_none() && !theirs.result.contains("Disabled"), "{what}: {}", theirs.result);
    }
    assert_eq!(ed_animation::checks::suggested_window(&content), theirs.suggested, "{what}");
    let state = world.get("animation/clip/gravity", json!({ "clip": clip }));
    assert_eq!(state.is_null(), result.problem.is_none(), "{what}");
    if let Some(windows) = state["windows"].as_array() {
        let text: Vec<_> = windows.iter().map(|window| format!("{}-{}", window[0], window[1])).collect();
        assert_eq!(text.join(", "), theirs.windows, "{what}");
    }
}

/// The work files, those of the frames without their compression.
fn work_files(world: &World) -> BTreeMap<String, String> {
    fn add(folder: &Path, prefix: &str, files: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{prefix}{}", entry.file_name().to_str().unwrap());
            if entry.path().is_dir() {
                add(&entry.path(), &format!("{name}/"), files);
                continue;
            }
            let data = fs::read(entry.path()).unwrap();
            let text = if name.ends_with(".bin") {
                let mut plain = Vec::new();
                flate2::read::GzDecoder::new(data.as_slice()).read_to_end(&mut plain).unwrap();
                hash(&plain)
            } else {
                String::from_utf8(data).unwrap()
            };
            files.insert(name, text);
        }
    }
    let mut files = BTreeMap::new();
    add(&world.folder.join("project/.smithbox/Animations"), "", &mut files);
    files
}

fn assert_work(world: &World, theirs: &BTreeMap<String, String>, what: &str) {
    let ours = work_files(world);
    assert_eq!(ours.keys().collect::<Vec<_>>(), theirs.keys().collect::<Vec<_>>(), "{what}");
    for (name, text) in theirs {
        let text = if name.ends_with(".bin") { hash(&from_base64(text)) } else { text.replace('\n', NEWLINE) };
        assert_eq!(ours[name], text, "{what}: {name}");
    }
}

/// A binder's files with a hash of each, as `Files` of the generator has them.
fn binder_lines(data: &[u8]) -> Vec<String> {
    fn files(data: &[u8]) -> Vec<BinderFile> {
        let plain = unwrap_dcx(data, &Default::default()).unwrap().0;
        if plain.starts_with(b"BND3") {
            Bnd3::from_bytes(&plain).unwrap().files
        } else {
            Bnd4::from_bytes(&plain).unwrap().files
        }
    }
    fn add(data: &[u8], indent: &str, lines: &mut Vec<String>) {
        for file in files(data) {
            assert_eq!(file.flags, FileFlags::FLAG1);
            let (plain, kind) = unwrap_dcx(&file.bytes, &Default::default()).unwrap();
            let is_binder = plain.starts_with(b"BND");
            let hash = if is_binder { String::new() } else { hash(&plain) };
            let kind = if is_dcx(&file.bytes) { kind } else { DcxType::None };
            lines.push(format!(
                "{indent}{}|{}|Flag1|{}|{hash}",
                file.id,
                file.name.as_deref().unwrap(),
                kind_name(kind)
            ));
            if is_binder {
                add(&file.bytes, &format!("{indent}  "), lines);
            }
        }
    }
    let kind = unwrap_dcx(data, &Default::default()).unwrap().1;
    let mut lines = vec![kind_name(kind)];
    add(data, "", &mut lines);
    lines
}

fn kind_name(kind: DcxType) -> String {
    serde_json::to_value(kind).unwrap().as_str().unwrap().to_owned()
}

fn check(name: &str) {
    let theirs = session(name);
    let world = World::of(&theirs);
    assert_eq!(world.get("animation/characters", Json::Null), json!(theirs.characters), "{name}");
    world.get("animation/assets/scan", Json::Null);
    assert_eq!(world.get("animation/assets", Json::Null), json!({ "names": theirs.assets, "done": true }), "{name}");
    world.open(&theirs.character);
    assert_state(&world, &theirs.opened, &format!("{name}, opened"));

    let source = world.clip(&theirs.edited);
    let edited = with_keys(&world.content(source).unwrap());
    let risen = rising(&edited);
    let created = world.edit(|project| {
        edit_clip(project, source, edited, "Edit")?;
        let created = add_clip(project, source, "a00_3500", risen.clone().into(), |_| "Add".to_owned())?;
        add_clip(project, created, "A001_003501", risen.into(), |_| "Add".to_owned())
    });
    assert!(world.is_unsaved());
    let _ = created;
    world.read(|_, open| {
        for case in &theirs.names {
            let ours = open.new_id(&case.name);
            assert_eq!(ours.as_ref().err().map(|error| &error.message), case.problem.as_ref(), "{name}: {}", case.name);
            if let (Ok(id), Some(clip)) = (ours, &case.clip) {
                let start = format!("{}|{id}|", animation_name(theirs.game, id));
                assert!(clip.starts_with(&start), "{name}: {start} {clip}");
            }
        }
        let free: Vec<_> = open.clips().iter().map(|clip| open.free_name(clip)).collect();
        assert_eq!(free, theirs.free, "{name}");
    });
    let deleted = world.clip(&theirs.deleted);
    world.edit(|project| delete_clip(project, deleted));

    for case in theirs.gravity.iter().flatten() {
        assert_gravity(&world, world.clip(&case.name), case, &format!("{name}, gravity of {}", case.name));
    }
    assert_state(&world, &theirs.work, &format!("{name}, edited"));

    let report = world.save();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(!world.is_unsaved());
    assert_work(&world, &theirs.saved, &format!("{name}, saved"));
    let binders =
        world.read(|_, open| open.unexported_binders().iter().map(|path| path.as_str().to_owned()).collect::<Vec<_>>());
    assert_eq!(binders, theirs.binders, "{name}");

    let done = world.get("animation/export", Json::Null);
    assert_eq!((&done["failures"], &done["binders"]), (&json!([]), &json!(theirs.binders)), "{name}");
    assert_work(&world, &theirs.exported_work, &format!("{name}, exported"));
    for (path, lines) in &theirs.exported {
        assert_eq!(&binder_lines(&world.disk(&format!("project{path}"))), lines, "{name}: {path}");
    }
    assert_state(&world, &theirs.again, &format!("{name}, exported"));

    // Another session goes on from the files
    world.reload();
    world.open(&theirs.character);
    assert_state(&world, &theirs.again, &format!("{name}, opened again"));
}

#[test]
fn demons_souls() {
    check("des");
}

#[test]
fn dark_souls_remastered() {
    check("ds1r");
}

#[test]
fn dark_souls_3() {
    check("ds3");
}

#[test]
fn sekiro() {
    check("sdt");
}

#[test]
fn elden_ring() {
    check("er");
}

#[test]
fn an_object() {
    check("object");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Presets {
    empty: String,
    full: String,
    keys: Vec<KeyCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct KeyCase {
    joints: Vec<String>,
    key: String,
}

#[test]
fn presets() {
    let theirs: Presets = fixture("presets.json");
    for case in &theirs.keys {
        assert_eq!(file_skeleton_key(&case.joints), case.key);
    }

    let world = World::of(&session("ds3"));
    world.open("c2050");
    let of = json!({ "kind": "Character", "game": ProjectType::ER, "set": "c2000" });
    let empty = world.get("animation/retarget/preset", of.clone());
    assert_eq!(empty, serde_json::to_value(Preset::default()).unwrap());
    let full = json!({
        "bones": { "R_Hand": "RightHand", "Pelvis": "", "Ä": "骨" }, "scale": 1.05, "rootMotion": false,
        "masterOffset": [0.0, -0.5, 1e-7], "levelFirstFrame": true,
    });
    let path = PresetOf::Character { game: ProjectType::ER, set: "c2000" }.path("c2050").unwrap();
    assert_eq!(path.as_str(), "/.smithbox/Animations/Retarget/ER_c2000-c2050.json");
    let file = format!("project{}", path.as_str());
    for (preset, text) in [(&empty, &theirs.empty), (&full, &theirs.full)] {
        world.get("animation/retarget/preset/save", json!({ "of": of, "preset": preset }));
        assert_eq!(String::from_utf8(world.disk(&file)).unwrap(), text.replace('\n', NEWLINE));
        assert_eq!(world.get("animation/retarget/preset", of.clone()), *preset);
    }
    // Whatever is wrong with the file, the page gets one to begin with
    world.put(&file, b"{ \"Bones\": 3 }");
    assert_eq!(world.get("animation/retarget/preset", of), empty);
    let outside = json!({ "kind": "Character", "game": ProjectType::ER, "set": "../../c2000" });
    assert!(world.call("animation/retarget/preset", outside).is_err());
    assert_eq!(animation_id(ProjectType::ER, "a000_003000"), Some(3000));
}

#[test]
fn a_cancelled_character_read_keeps_the_previous_selection() {
    use ed_animation::bank::{open_while, Open};
    use sb_contract::{AppError, ErrorCode};
    use std::cell::Cell;
    let fixture = session("ds3");
    let world = World::of(&fixture);
    world.open(&fixture.character);
    let selected = || world.read(|_, open| (open.doc, open.selected().map(|s| s.id)));
    let before = selected();
    let wanted = Open { name: fixture.character, clip: Some(fixture.edited), kind: None, discard: false };
    let reading = Cell::new(false);
    let error =
        open_while(&world.cx(), &wanted, |_| if reading.replace(true) { Err(AppError::cancelled()) } else { Ok(()) })
            .unwrap_err();
    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(selected(), before);
}

#[test]
fn a_character_open_retries_after_an_external_animation_write_during_read() {
    use ed_animation::bank::{open_while, AnimationBank, Open};
    use std::cell::Cell;
    let fixture = session("ds3");
    let world = World::of(&fixture);
    let wanted = Open { name: fixture.character, clip: Some(fixture.edited.clone()), kind: None, discard: false };
    let checks = Cell::new(0);
    open_while(&world.cx(), &wanted, |project| {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            // The first read finished, but another editor published its files before this install.
            AnimationBank::sources_changed(project);
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(checks.get(), 4);
    assert_eq!(world.read(|_, open| open.selected().unwrap().name.clone()), fixture.edited);
}
