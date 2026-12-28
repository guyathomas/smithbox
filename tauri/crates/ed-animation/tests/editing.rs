//! Steps, unsaved work, what is wrong with work files, and clips from elsewhere.

mod common;

use std::fs;
use std::sync::Arc;

use common::*;
use ed_animation::bank::{edit_clip, live_clip, navigate, opened, AnimationBank, AnimationEditor, HISTORY};
use sb_clip::editable::KeyTrack;
use sb_contract::{Descriptor, Editor, ErrorCode, ProjectType};
use sb_core::app_host::Projects;
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use serde_json::{json, Value as Json};

const MANIFEST: &str = "project/.smithbox/Animations/c2050/Work.json";

/// A character with three clips, of which `a000_003001` has root motion.
fn world() -> World {
    let world = World::of(&session("ds3"));
    world.open("c2050");
    world
}

/// Gives a clip keys and gives its id.
fn add_keys(world: &World, name: &str) -> u32 {
    let clip = world.clip(name);
    let edited = with_keys(&world.content(clip).unwrap());
    world.edit(|project| edit_clip(project, clip, edited, "Keys"));
    clip
}

fn undo(world: &World) {
    world.get("edit/undo", serde_json::to_value(HISTORY).unwrap());
}

fn redo(world: &World) {
    world.get("edit/redo", serde_json::to_value(HISTORY).unwrap());
}

fn entry(world: &World, name: &str) -> Json {
    let clips = world.get("animation/clips", Json::Null);
    let clips = clips["clips"].as_array().unwrap();
    clips.iter().find(|clip| clip["name"] == name).cloned().unwrap_or(Json::Null)
}

fn state(world: &World) -> Json {
    world.get("animation/state", Json::Null)["open"].clone()
}

#[test]
fn every_step_can_be_undone() {
    let world = world();
    let names = world.names();
    let clip = add_keys(&world, "a000_003001");
    assert_eq!(entry(&world, "a000_003001")["unsaved"], true);
    let keys = world.get("animation/clip/info", json!({ "clip": clip }))["keys"].clone();
    assert_eq!(keys, 7);

    let copy = world.get("animation/clip/duplicate", json!({ "clip": clip, "name": "a000_004000" }));
    assert_eq!(state(&world)["selected"], copy);
    // The copy is a clip of its own, with the keys
    assert_eq!(world.get("animation/clip/info", json!({ "clip": copy }))["keys"], keys);
    let renamed = world.get("animation/clip/rename", json!({ "clip": clip, "name": "a000_004001" }));
    assert_eq!(entry(&world, "a000_003001"), Json::Null);
    assert_eq!(state(&world)["deleted"], json!(["a000_003001"]));
    world.get("animation/clip/delete", json!({ "clip": copy }));
    // It was in no file
    assert_eq!(state(&world)["deleted"], json!(["a000_003001"]));
    let after = world.names();

    for _ in 0..4 {
        undo(&world);
    }
    assert_eq!(world.names(), names);
    assert!(!world.is_unsaved());
    assert_eq!(world.get("animation/clip/info", json!({ "clip": clip }))["keys"], 0);
    for _ in 0..4 {
        redo(&world);
    }
    assert_eq!(world.names(), after);
    assert_eq!(json!(world.clip("a000_004001")), renamed);

    // A clip can have the name of a deleted one again
    let again = world.get("animation/clip/rename", json!({ "clip": renamed, "name": "a000_003001" }));
    assert_ne!(again, json!(clip));
    assert!(world.call("animation/clip/rename", json!({ "clip": again, "name": "a000_003000" })).is_err());
}

#[test]
fn a_dragged_version_is_taken_back() {
    let world = world();
    let clip = world.clip("a000_003001");
    let before = world.content(clip).unwrap();
    let dragged = with_keys(&before);
    world.edit(|project| live_clip(project, clip, dragged));
    assert!(world.content(clip).unwrap().has_offsets());
    world.edit(|project| project.cancel_live(HISTORY));
    assert_eq!(world.content(clip).unwrap(), before);
    assert!(!world.is_unsaved());
}

#[test]
fn reverting_goes_back_to_the_file() {
    let world = world();
    let clip = add_keys(&world, "a000_003001");
    assert!(world.save().failed.is_empty());
    assert!(!world.is_unsaved());
    world.get("animation/clip/revert", json!({ "clip": clip }));
    assert!(world.is_unsaved());
    assert_eq!(entry(&world, "a000_003001")["edited"], false);
    assert!(!world.content(clip).unwrap().has_offsets());
    assert!(world.save().failed.is_empty());
    assert!(!world.folder.join("project/.smithbox/Animations/c2050/a000_003001.keys.json").exists());
    undo(&world);
    assert!(world.content(clip).unwrap().has_offsets());
    assert!(world.is_unsaved());
}

#[test]
fn unsaved_work_isnt_dropped_unasked() {
    let world = world();
    let clip = add_keys(&world, "a000_003001");
    let other = |discard| json!({ "name": "c5000", "kind": null, "discard": discard, "clip": null });
    assert_eq!(world.call("animation/open", other(false)).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.clip("a000_003001"), clip);
    let unsaved = world.edit(|project| Ok(AnimationEditor.unsaved(project)));
    assert_eq!(unsaved.len(), 1);
    assert_eq!(unsaved[0].name, "/.smithbox/Animations/c2050");

    // One that can't be opened leaves the open one alone
    assert!(world
        .call("animation/open", json!({ "name": "c9999", "kind": null, "discard": true, "clip": null }))
        .is_err());
    assert_eq!(world.clip("a000_003001"), clip);
    world.get("animation/open", other(true));
    assert_eq!(state(&world)["name"], "c5000");
    world.open("c2050");
    assert!(!world.content(world.clip("a000_003001")).unwrap().has_offsets());
}

#[test]
fn a_link_selects_a_clip() {
    let world = world();
    world.edit(|project| navigate(project, &["open", "C2050", "3001"]));
    assert_eq!(state(&world)["selected"], world.clip("a000_003001"));
    world.edit(|project| navigate(project, &["open", "c5000", "a000_000000"]));
    assert_eq!(state(&world)["name"], "c2050");
    let wanted = world.get("animation/state", Json::Null)["wanted"].clone();
    assert_eq!(wanted, json!({ "name": "c5000", "clip": "a000_000000" }));
    world.get("animation/open", json!({ "name": "c5000", "kind": null, "discard": false, "clip": wanted["clip"] }));
    assert_eq!(state(&world)["selected"], world.clip("a000_000000"));
    assert_eq!(world.get("animation/state", Json::Null)["wanted"], Json::Null);
}

#[test]
fn recovery_writes_every_loaded_clip_in_the_manifest_when_the_work_folder_is_gone() {
    let world = world();
    let names = ["a000_003000", "a000_003001"];
    for name in names {
        add_keys(&world, name);
    }
    assert!(world.save().failed.is_empty());
    world.reload();
    world.open("c2050");

    let clip = world.clip(names[1]);
    let changed = rising(&world.content(clip).unwrap());
    world.edit(|project| edit_clip(project, clip, changed, "Rise"));
    let expected = names.map(|name| world.content(world.clip(name)).unwrap());
    assert_eq!(entry(&world, names[0])["unsaved"], false);
    assert_eq!(entry(&world, names[1])["unsaved"], true);

    let work = ".smithbox/Animations/c2050";
    let old = world.folder.join("project").join(work);
    fs::rename(&old, world.folder.join("prior-work")).unwrap();
    let folder = world.folder.join("recovered");
    let files = world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.clone());
    files.redirect_writes(&folder).unwrap();
    let report = world.save();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(!world.is_unsaved());
    assert!(!old.exists());
    let copy = folder.join(work);
    let manifest: Json = serde_json::from_slice(&fs::read(copy.join("Work.json")).unwrap()).unwrap();
    assert_eq!(manifest["Clips"].as_array().unwrap().len(), names.len());
    for name in names {
        assert!(copy.join(format!("{name}.base.bin")).is_file());
        assert!(copy.join(format!("{name}.keys.json")).is_file());
    }

    // Open just the recovered folder. Neither the character nor its work can
    // fall back to the old in-memory clips.
    fs::rename(copy, old).unwrap();
    world.reload();
    world.open("c2050");
    for (name, expected) in names.into_iter().zip(expected) {
        assert_eq!(entry(&world, name)["edited"], true);
        assert_eq!(world.content(world.clip(name)).unwrap(), expected, "{name}");
    }
}

#[test]
fn recovery_reports_an_unavailable_clip_and_still_writes_the_other_edits() {
    let world = world();
    add_keys(&world, "a000_003000");
    assert!(world.save().failed.is_empty());
    let work = ".smithbox/Animations/c2050";
    let old = world.folder.join("project").join(work);
    fs::rename(old.join("a000_003000.base.bin"), world.folder.join("prior-base")).unwrap();
    world.reload();
    world.open("c2050");
    assert_eq!(entry(&world, "a000_003000")["edited"], false);
    add_keys(&world, "a000_003001");

    let folder = world.folder.join("recovered");
    let files = world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.clone());
    files.redirect_writes(&folder).unwrap();
    assert_eq!(world.save().failed.len(), 1);
    assert!(world.is_unsaved());
    let copy = folder.join(work);
    assert!(copy.join("Work.json").is_file());
    assert!(copy.join("a000_003001.base.bin").is_file());
    assert!(copy.join("a000_003001.keys.json").is_file());
    assert!(!old.join("a000_003001.base.bin").exists());
}

#[test]
fn work_that_cant_be_read_is_kept() {
    let world = world();
    add_keys(&world, "a000_003000");
    add_keys(&world, "a000_003001");
    assert!(world.save().failed.is_empty());
    let keys = "project/.smithbox/Animations/c2050/a000_003000.keys.json";
    world.put(keys, b"{ broken");
    world.reload();
    world.open("c2050");
    assert_eq!(entry(&world, "a000_003000")["edited"], false);
    assert_eq!(entry(&world, "a000_003001")["edited"], true);

    // What is saved now still has it
    let clip = world.clip("a000_003001");
    world.get("animation/clip/revert", json!({ "clip": clip }));
    assert!(world.save().failed.is_empty());
    let manifest: Json = serde_json::from_slice(&world.disk(MANIFEST)).unwrap();
    assert_eq!(manifest["Clips"].as_array().unwrap().len(), 1);
    assert_eq!(manifest["Clips"][0]["Name"], "a000_003000");
    assert_eq!(world.disk(keys), b"{ broken");

    // A damaged list of all work would be written over, so the character isn't opened
    world.put(MANIFEST, b"{ broken");
    world.reload();
    let open = json!({ "name": "c2050", "kind": null, "discard": false, "clip": null });
    assert!(world.call("animation/open", open).is_err());
    assert_eq!(world.disk(MANIFEST), b"{ broken");
}

#[test]
fn keys_of_the_first_version_are_read() {
    let world = world();
    add_keys(&world, "a000_003001");
    assert!(world.save().failed.is_empty());
    let skeleton = world.read(|_, open| open.character.skeleton().clone());
    let bone = world.content(world.clip("a000_003001")).unwrap().bone_of(0).unwrap();
    let old = json!({
        "Version": 1, "Clip": "a000_003001", "FrameCount": 4,
        "Tracks": [{ "Bone": skeleton.bones[bone].name, "Keys": [{ "Frame": 2, "Rotation": [0, 0, 0, 1], "Translation": [1, 2, 3] }] }],
    });
    world.put("project/.smithbox/Animations/c2050/a000_003001.keys.json", old.to_string().as_bytes());
    world.reload();
    world.open("c2050");
    let clip = world.content(world.clip("a000_003001")).unwrap();
    assert_eq!((clip.layers.len(), clip.key_count()), (1, 1));
    let offset = clip.offset_at(KeyTrack::Bone(0), 2.0);
    assert_eq!((offset.translation.x, offset.translation.y, offset.translation.z), (1.0, 2.0, 3.0));
}

#[test]
fn a_held_animation_export_keeps_undo_until_the_complete_export_is_retried() {
    use sb_contract::AppError;
    use sb_project::vfs::WriteCheck;

    let world = world();
    let path = "project/chr/c2050.anibnd.dcx";
    let before = world.disk(path);
    let clip = world.clip("a000_003001");
    world.get("animation/clip/rename", json!({ "clip": clip, "name": "a000_004001" }));
    let files = world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.clone());
    files.before_checked_write(|_, check| {
        assert!(matches!(check, WriteCheck::Edit));
        Err(AppError::new(ErrorCode::Held, "Review this animation export"))
    });
    let held = world.get("animation/export", Json::Null);
    assert_eq!(held["failures"], json!(["Review this animation export"]));
    assert_eq!(held["binders"], json!([]));
    assert_eq!(world.disk(path), before);
    assert_eq!(state(&world)["deleted"], json!(["a000_003001"]));
    assert_eq!(entry(&world, "a000_004001")["unexported"], true);
    undo(&world);
    assert_eq!(world.clip("a000_003001"), clip);
    assert_eq!(entry(&world, "a000_004001"), Json::Null);
    redo(&world);

    files.before_write(|_| Ok(()));
    let exported = world.get("animation/export", Json::Null);
    assert_eq!(exported["failures"], json!([]));
    assert_eq!(exported["binders"], json!(["/chr/c2050.anibnd.dcx"]));
    assert_ne!(world.disk(path), before);
    assert!(world.read(|project, _| project.steps(HISTORY).undo.is_empty()));
    assert!(!world.is_unsaved());
    world.reload();
    world.open("c2050");
    assert_eq!(state(&world)["deleted"], json!([]));
    assert_eq!(entry(&world, "a000_003001"), Json::Null);
    assert_eq!(entry(&world, "a000_004001")["unexported"], false);
}

#[test]
fn an_export_keeps_the_work_of_a_file_that_fails() {
    let world = world();
    add_keys(&world, "a000_003001");
    // The anibnd is gone when it is to be written
    let path = "project/chr/c2050.anibnd.dcx";
    world.put(path, b"nothing");
    let done = world.get("animation/export", Json::Null);
    assert_eq!(done["binders"], json!([]));
    assert_eq!(done["failures"].as_array().unwrap().len(), 1);
    assert_eq!(entry(&world, "a000_003001")["unexported"], true);
    assert_eq!(world.disk(path), b"nothing");
}

#[test]
fn clips_of_another_character() {
    let world = world();
    let sources = world.get("animation/retarget/sources", Json::Null);
    assert_eq!(sources["projects"], json!([]));
    assert!(world.call("animation/retarget/character", json!({ "name": "c5000" })).is_err());
    let list = world.get("animation/retarget/open", json!({ "kind": "Current" }));
    let ids: Vec<_> = list["characters"].as_array().unwrap().iter().map(|character| character["id"].clone()).collect();
    assert_eq!(ids, ["c2050", "c5000"]);
    let character = world.get("animation/retarget/character", json!({ "name": "c5000" }));
    assert_eq!(character["set"], "c5000");
    assert_eq!(character["clips"][0]["name"], "a000_000000");
    assert_eq!(character["clips"][0]["target"], "a000_000000");
    assert_eq!(state(&world)["name"], "c2050");
    let missing = json!({ "kind": "Project", "guid": "nothing" });
    assert!(world.call("animation/retarget/open", missing).is_err());
}

#[test]
fn clips_of_other_projects_and_games() {
    let world = world();
    let other = World::of(&session("ds1r"));
    let descriptor = Descriptor {
        project_guid: "other".to_owned(),
        project_name: "Another project".to_owned(),
        project_type: ProjectType::DS1R,
        project_path: other.folder.join("project").display().to_string(),
        data_path: other.folder.join("game").display().to_string(),
        ..Descriptor::default()
    };
    let unsupported =
        Descriptor { project_guid: "unsupported".to_owned(), project_type: ProjectType::DS2S, ..descriptor.clone() };
    world.host.shared.update(|projects: &mut Projects| projects.list = [descriptor, unsupported].map(Arc::new).into());
    let sources = world.get("animation/retarget/sources", Json::Null);
    assert_eq!(sources["projects"], json!([{ "guid": "other", "name": "Another project", "game": "DS1R" }]));
    assert_eq!(
        (sources["games"][0]["game"].clone(), sources["games"].as_array().unwrap().len()),
        (json!(ProjectType::DS1R), 1)
    );
    assert!(world.call("animation/retarget/open", json!({ "kind": "Project", "guid": "unsupported" })).is_err());

    // What the project alone has
    let added = other.disk("project/chr/c3300.anibnd.dcx");
    other.put("project/chr/c3400.anibnd.dcx", &added);
    for (source, characters) in [
        (json!({ "kind": "Project", "guid": "other" }), vec!["c3290", "c3300", "c3301", "c3400"]),
        (json!({ "kind": "Game", "game": ProjectType::DS1R }), vec!["c3290", "c3300", "c3301"]),
    ] {
        let list = world.get("animation/retarget/open", source);
        let ids: Vec<_> =
            list["characters"].as_array().unwrap().iter().map(|character| character["id"].clone()).collect();
        assert_eq!(ids, characters);
        let character = world.get("animation/retarget/character", json!({ "name": "c3300" }));
        let clips: Vec<_> = character["clips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|clip| (clip["name"].clone(), clip["target"].clone()))
            .collect();
        assert_eq!(
            clips,
            [("a00_3000", "a000_003000"), ("a00_3007", "a000_003007")].map(|(a, b)| (json!(a), json!(b)))
        );
    }
}

#[test]
fn a_game_that_isnt_supported() {
    let world = World::new(ProjectType::DS2S);
    world.reload();
    assert_eq!(world.get("animation/state", Json::Null)["supported"], false);
    let is_empty = world.edit(|project| {
        project.parts.get::<AnimationBank>()?;
        project.parts.get::<ProjectModel>()?;
        Ok(opened(project).is_err() && AnimationEditor.unsaved(project).is_empty())
    });
    assert!(is_empty);
    let _: Arc<sb_contract::Host> = world.host.clone();
}
