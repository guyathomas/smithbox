//! Clips of an open character to files and back, by the commands of the page.

mod common;

use common::*;
use ed_animation::bank::HISTORY;
use sb_containers::{BinderFile, Bnd4};
use sb_io::SoulsFile;
use serde_json::{json, Value as Json};

struct Files {
    world: World,
    clip: u32,
}

impl Files {
    /// A character with three clips. The selected one has root motion.
    fn new() -> Self {
        let world = World::of(&session("ds3"));
        world.open("c2050");
        let clip = world.clip("a000_003001");
        world.get("animation/clip/select", json!({ "clip": clip }));
        std::fs::create_dir(world.folder.join("fbx")).unwrap();
        Self { world, clip }
    }

    fn path(&self, name: &str) -> String {
        self.world.folder.join("fbx").join(name).to_str().unwrap().to_owned()
    }

    fn export(&self, clips: &[u32], to: Json) -> Json {
        let args = json!({ "clips": clips, "to": to, "handedness": "FlipZ", "rootMotion": true, "mesh": false });
        self.world.get("animation/fbx/export", args)
    }

    fn open(&self, name: &str) -> Json {
        let args = json!({ "path": self.path(name), "clip": self.clip, "handedness": "FlipZ" });
        self.world.get("animation/fbx/open", args)
    }

    fn undo(&self) {
        self.world.get("edit/undo", serde_json::to_value(HISTORY).unwrap());
    }

    fn steps(&self) -> Vec<Json> {
        let steps = self.world.get("edit/steps", serde_json::to_value(HISTORY).unwrap());
        steps["undo"].as_array().unwrap().clone()
    }
}

/// As the page has it after a file was opened.
fn how(file: &Json) -> Json {
    json!({
        "take": file["take"],
        "handedness": "FlipZ",
        "rootMotion": file["rootMotion"],
        "rootNode": file["rootNodes"][0],
        "rootBone": null,
        "missingBones": "KeepClip",
        "retarget": file["retarget"],
    })
}

#[test]
fn a_clip_comes_back_from_its_file() {
    let files = Files::new();
    let (world, clip) = (&files.world, files.clip);
    let of_clip = || world.get("animation/fbx/clip", json!({ "clip": clip }));
    assert_eq!((of_clip()["rootMotion"].clone(), of_clip()["importedFrom"].clone()), (json!(true), Json::Null));

    let report = files.export(&[clip], json!({ "kind": "File", "path": files.path("walk") }));
    assert_eq!(report["warns"], false);
    assert!(report["text"].as_str().unwrap().contains("walk.fbx"), "{report}");
    let file = files.open("walk.fbx");
    assert_eq!(file["takes"], json!(["a000_003001"]));
    assert_eq!((file["rootMotion"].clone(), file["retarget"].clone()), (json!("FromNode"), json!(false)));
    let take = world.get("animation/fbx/take", json!({ "clip": clip, "how": how(&file) }));
    assert_eq!((take["matched"].clone(), take["tracks"].clone()), (json!(2), json!(2)));

    let before = world.content(clip).unwrap();
    let import = |how: &Json| {
        let args = json!({ "clip": clip, "how": how, "preset": null, "into": { "kind": "Clip" } });
        world.call("animation/fbx/import", args)
    };
    let report = import(&how(&file)).unwrap();
    assert!(report["text"].as_str().unwrap().contains("2 of 2 tracks"), "{report}");
    let after = world.content(clip).unwrap();
    assert_eq!(after.frame_count(), before.frame_count());
    for frame in 0..after.frame_count() {
        for (now, then) in after.frames.pose(frame).iter().zip(before.frames.pose(frame)) {
            assert!((now.translation - then.translation).length() < 1e-3, "{frame}: {now:?} {then:?}");
            assert!((now.scale - then.scale).length() < 1e-3, "{frame}: {now:?} {then:?}");
        }
    }
    let from = of_clip()["importedFrom"].clone();
    assert_eq!((from["file"].clone(), from["take"].clone()), (json!("walk.fbx"), json!("a000_003001")));

    // Again, from what is in the file now
    let other = world.clip("a000_003000");
    files.export(&[other], json!({ "kind": "File", "path": files.path("walk.fbx") }));
    world.get("animation/fbx/reimport", json!({ "clip": clip }));
    // The clip keeps its frame rate
    let length = |clip: u32| {
        let clip = world.content(clip).unwrap();
        (clip.frame_count() - 1) as f32 * clip.frame_duration
    };
    assert!((length(clip) - length(other)).abs() < 0.04, "{} {}", length(clip), length(other));
    assert_eq!(files.steps().len(), 2);
    std::fs::remove_file(files.path("walk.fbx")).unwrap();
    let error = world.call("animation/fbx/reimport", json!({ "clip": clip })).unwrap_err();
    assert!(error.message.contains("walk.fbx"), "{}", error.message);
    files.undo();
    files.undo();
    assert_eq!(of_clip()["importedFrom"], Json::Null);
    let error = world.call("animation/fbx/reimport", json!({ "clip": clip })).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::NotFound);
}

#[test]
fn several_clips_are_takes_of_one_file_or_files_of_their_own() {
    let files = Files::new();
    let (world, clip) = (&files.world, files.clip);
    let clips = [world.clip("a000_000000"), world.clip("a000_003000"), clip];
    let folder = files.path("");
    let report = files.export(&clips, json!({ "kind": "Folder", "path": folder }));
    assert_eq!(report["warns"], false, "{report}");
    assert!(["a000_000000", "a000_003000", "a000_003001"].iter().all(|name| {
        let data = std::fs::read(files.path(&format!("{name}.fbx"))).unwrap();
        data.starts_with(b"Kaydara FBX Binary")
    }));

    files.export(&clips, json!({ "kind": "File", "path": files.path("all.FBX") }));
    let file = files.open("all.FBX");
    assert_eq!(file["takes"].as_array().unwrap().len(), 3);
    assert_eq!(file["take"], "a000_003001", "the one with the name of the clip");
    let import = |into: Json| {
        let args = json!({ "clip": clip, "how": how(&file), "preset": null, "into": into });
        world.call("animation/fbx/import", args)
    };
    let names = world.names();
    let report = import(json!({ "kind": "AllTakes" })).unwrap();
    assert_eq!(report["warns"], true, "all names are taken: {report}");
    assert_eq!((world.names(), files.steps().len()), (names.clone(), 0));
    assert!(import(json!({ "kind": "New", "name": "a000_003000" })).is_err());
    assert!(import(json!({ "kind": "New", "name": "x" })).is_err());
    import(json!({ "kind": "New", "name": "a000_003009" })).unwrap();
    assert_eq!(world.names().len(), names.len() + 1);
    files.undo();
    assert_eq!(world.names(), names);
}

#[test]
fn a_file_of_another_skeleton_is_retargeted_with_its_preset() {
    let files = Files::new();
    let world = &files.world;
    files.export(&[files.clip], json!({ "kind": "File", "path": files.path("other.fbx") }));
    world.open("c5000");
    let clip = world.read(|_, open| open.clips().first().unwrap().id);
    let args = json!({ "path": files.path("other.fbx"), "clip": clip, "handedness": "FlipZ" });
    let file = world.get("animation/fbx/open", args);
    let mut how = how(&file);
    how["retarget"] = json!(true);
    let take = world.get("animation/fbx/take", json!({ "clip": clip, "how": how }));
    assert_eq!(take["joints"].as_array().unwrap().len(), 3);
    let of = json!({ "kind": "File", "joints": take["joints"] });
    let mut preset = world.get("animation/retarget/preset", of.clone());
    let map = |preset: &Json| {
        world.get("animation/fbx/map", json!({ "clip": clip, "how": how, "preset": preset }))["bones"].clone()
    };
    let bones = map(&preset);
    assert_eq!(bones.as_array().unwrap().len(), 2);
    for bone in bones.as_array().unwrap() {
        preset["bones"][bone["name"].as_str().unwrap()] = json!("");
    }
    assert!(map(&preset).as_array().unwrap().iter().all(|bone| bone["source"].is_null()));
    let import = |preset: Json| {
        let args = json!({ "clip": clip, "how": how, "preset": preset, "into": { "kind": "Clip" } });
        world.call("animation/fbx/import", args)
    };
    assert!(import(preset.clone()).is_err(), "nothing is mapped");

    preset["bones"] = json!({ bones[0]["name"].as_str().unwrap(): take["joints"][0] });
    world.get("animation/retarget/preset/save", json!({ "of": of, "preset": preset }));
    import(preset).unwrap();
    // This reads the preset from its file
    let first = world.content(clip).unwrap();
    world.get("animation/fbx/reimport", json!({ "clip": clip }));
    let second = world.content(clip).unwrap();
    assert_eq!(first.frames.pose(0), second.frames.pose(0));
}

#[test]
fn what_cannot_be_read_is_an_error() {
    let files = Files::new();
    let world = &files.world;
    std::fs::write(files.path("bad.fbx"), b"nothing").unwrap();
    for name in ["bad.fbx", "gone.fbx"] {
        let args = json!({ "path": files.path(name), "clip": files.clip, "handedness": "FlipZ" });
        let error = world.call("animation/fbx/open", args).unwrap_err();
        assert!(error.message.contains(name), "{}", error.message);
    }
    let how = json!({
        "take": "", "handedness": "FlipX", "rootMotion": "None", "rootNode": null, "rootBone": null,
        "missingBones": "RestPose", "retarget": false,
    });
    assert!(world.call("animation/fbx/take", json!({ "clip": files.clip, "how": how })).is_err(), "no file is open");
}

#[test]
fn the_model_goes_into_the_file() {
    let files = Files::new();
    let world = &files.world;
    let export = |name: &str| {
        let to = json!({ "kind": "File", "path": files.path(name) });
        let args = json!({ "clips": [world.clip("a000_003001")], "to": to, "handedness": "FlipZ", "rootMotion": false, "mesh": true });
        world.get("animation/fbx/export", args)["text"].as_str().unwrap().to_owned()
    };
    let without = export("without.fbx");
    assert!(without.contains("No mesh") && without.ends_with("c2050: no model file"), "{without}");

    let model = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fbx/model_20014.flver");
    let name = Some(r"N:\FDP\data\INTERROOT_win64\chr\c2050\c2050.flver".to_owned());
    let model = BinderFile { id: 200, name, bytes: std::fs::read(model).unwrap(), ..BinderFile::default() };
    let binder = Bnd4 { version: "17B12F43".into(), files: vec![model], ..Bnd4::default() };
    world.put("project/chr/c2050.chrbnd.dcx", &binder.to_bytes().unwrap());
    world.reload();
    world.open("c2050");
    let with = export("with.fbx");
    assert!(with.contains("Mesh: 5 meshes, 30 vertices"), "{with}");
    let size = |name: &str| std::fs::metadata(files.path(name)).unwrap().len();
    assert!(size("with.fbx") > size("without.fbx"));
}
