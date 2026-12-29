//! The layers, constraints, root motion, several clips at once, poses, transitions, and retargeting.

mod common;

use std::sync::Arc;

use common::*;
use ed_animation::bank::{edit_clip, HISTORY};
use ed_animation::keying::ROOT;
use ed_animation::tools::compose;
use sb_clip::editable::{ClipFrames, KeyTrack};
use serde_json::{json, Value as Json};

/// The clip has two tracks, for the first two of the three bones, and root motion.
fn world(frames: usize) -> (World, u32) {
    let world = World::of(&session("ds3"));
    world.open("c2050");
    let clip = world.clip("a000_003001");
    let retime = json!({ "kind": "Retime", "frames": frames });
    world.get("animation/clip/operate", json!({ "clip": clip, "operation": retime }));
    world.get("animation/clip/select", json!({ "clip": clip }));
    (world, clip)
}

fn select(world: &World, bone: i32, add: bool) {
    world.get("animation/bones/select", json!({ "bone": bone, "add": add }));
}

fn set_key(world: &World, clip: u32, frame: i32, turn: [f32; 3]) {
    let edit = json!({ "kind": "Set", "frame": frame, "turn": turn, "move": [0.0, 0.0, 0.0] });
    world.get("animation/keys/edit", json!({ "clip": clip, "edit": edit }));
}

/// The names of the steps that were made.
fn steps(world: &World) -> String {
    world.get("edit/steps", serde_json::to_value(HISTORY).unwrap())["undo"].to_string()
}

fn without_root(world: &World, clip: u32) {
    let now = world.content(clip).unwrap();
    let frames = &now.frames;
    let poses = (0..frames.count()).flat_map(|frame| frames.pose(frame).to_vec()).collect();
    let floats = (0..frames.count()).flat_map(|frame| frames.floats(frame).to_vec()).collect();
    let tracks = [frames.track_count(), frames.float_track_count()];
    let still = now.with_frames(ClipFrames::new(frames.count(), tracks, poses, floats, None).unwrap());
    world.edit(|project| edit_clip(project, clip, still, "Without"));
}

fn undo(world: &World) {
    world.get("edit/undo", serde_json::to_value(HISTORY).unwrap());
}

fn near(value: &Json, expected: f64) -> bool {
    (value.as_f64().unwrap() - expected).abs() < 0.01
}

#[test]
fn layers_are_added_ordered_and_named() {
    let (world, clip) = world(11);
    let edit = |edit: Json| world.get("animation/layers/edit", json!({ "clip": clip, "edit": edit }));
    let layers = || world.get("animation/layers", json!({ "clip": clip }));
    let names = || {
        let layers = layers();
        let names: Vec<_> = layers["layers"].as_array().unwrap().iter().map(|layer| layer["name"].clone()).collect();
        (names, layers["active"].as_u64().unwrap())
    };
    let first = names().0[0].as_str().unwrap().to_owned();

    edit(json!({ "kind": "Add" }));
    edit(json!({ "kind": "Rename", "layer": 1, "name": "  Arms " }));
    edit(json!({ "kind": "Duplicate", "layer": 1 }));
    assert_eq!(names(), (vec![json!(first), json!("Arms"), json!("Arms 2")], 2));
    edit(json!({ "kind": "Move", "layer": 2, "to": 0 }));
    assert_eq!(names(), (vec![json!("Arms 2"), json!(first), json!("Arms")], 0));
    // The same name and place are no step
    let before = steps(&world);
    edit(json!({ "kind": "Rename", "layer": 0, "name": "Arms 2" }));
    edit(json!({ "kind": "Move", "layer": 0, "to": 0 }));
    edit(json!({ "kind": "Activate", "layer": 0 }));
    assert_eq!(steps(&world), before);
    edit(json!({ "kind": "Activate", "layer": 1 }));
    edit(json!({ "kind": "Remove", "layer": 0 }));
    assert_eq!(names(), (vec![json!(first), json!("Arms")], 0));
    undo(&world);
    assert_eq!(names().0.len(), 3);
    assert!(world
        .call("animation/layers/edit", json!({ "clip": clip, "edit": { "kind": "Remove", "layer": 7 } }))
        .is_err());
}

#[test]
fn a_layer_is_weighted_while_it_is_dragged_and_only_the_end_is_a_step() {
    let (world, clip) = world(11);
    let weight = |weight: f32| json!({ "clip": clip, "edit": { "kind": "Weight", "layer": 0, "weight": weight } });
    let now = || world.get("animation/layers", json!({ "clip": clip }))["layers"][0].clone();
    let before = steps(&world);
    world.get("animation/layers/live", weight(0.2));
    world.get("animation/layers/live", weight(0.4));
    assert!(near(&now()["weight"], 0.4));
    assert_eq!(steps(&world), before);
    world.get("animation/layers/edit", weight(0.5));
    assert!(near(&now()["weight"], 0.5));
    assert!(steps(&world).contains("0.50"));
    undo(&world);
    assert!(near(&now()["weight"], 1.0));

    let edit = |edit: Json| world.get("animation/layers/edit", json!({ "clip": clip, "edit": edit }));
    edit(json!({ "kind": "Add" }));
    edit(json!({ "kind": "Solo", "layer": 1, "on": true }));
    assert_eq!(now()["used"], false);
    edit(json!({ "kind": "Solo", "layer": 1, "on": false }));
    assert_eq!(now()["used"], true);
    edit(json!({ "kind": "Mute", "layer": 0, "on": true }));
    assert_eq!(now()["used"], false);
}

#[test]
fn a_mask_is_made_of_the_selected_bones_or_a_set() {
    let (world, clip) = world(11);
    let mask = |change: Json| {
        let edit = json!({ "kind": "Mask", "layer": 0, "change": change });
        world.call("animation/layers/edit", json!({ "clip": clip, "edit": edit }))
    };
    let now = || world.get("animation/layers", json!({ "clip": clip }))["layers"][0]["mask"].clone();
    let name = |bone: usize| world.read(|_, open| open.character.skeleton().bones[bone].name.to_string());
    assert!(mask(json!({ "kind": "Set" })).is_err(), "nothing is selected");
    select(&world, 0, false);
    mask(json!({ "kind": "Set" })).unwrap();
    assert_eq!(now(), json!({ "count": 1, "root": false, "names": [name(0)] }));
    select(&world, 1, false);
    mask(json!({ "kind": "Add" })).unwrap();
    mask(json!({ "kind": "Root", "on": true })).unwrap();
    assert_eq!((now()["count"].clone(), now()["root"].clone()), (json!(3), json!(true)));
    mask(json!({ "kind": "Remove" })).unwrap();
    mask(json!({ "kind": "Root", "on": false })).unwrap();
    assert_eq!(now()["names"], json!([name(0)]));
    mask(json!({ "kind": "Clear" })).unwrap();
    assert_eq!(now(), Json::Null);

    select(&world, 1, false);
    world.get("animation/bone-sets/edit", json!({ "kind": "Add", "name": "Mine" }));
    let sets = world.get("animation/layers", json!({ "clip": clip }))["sets"].clone();
    let at = sets.as_array().unwrap().iter().position(|set| set["name"] == "Mine").unwrap();
    assert_eq!(sets[at]["count"], 1);
    mask(json!({ "kind": "FromSet", "set": at })).unwrap();
    assert_eq!(now()["names"], json!([name(1)]));
}

#[test]
fn a_bone_follows_another_one_on_a_layer_of_its_own() {
    let (world, clip) = world(11);
    let state = |bone: Json, offset: [f32; 3]| {
        let target = json!({ "bone": bone, "offset": offset });
        world.get("animation/constraints", json!({ "clip": clip, "frame": 0, "target": target }))
    };
    assert_eq!(state(Json::Null, [0.0; 3]), Json::Null);
    select(&world, 2, false);
    assert_eq!(state(Json::Null, [0.0; 3]), Json::Null, "the clip doesn't move it");
    select(&world, 1, false);
    let now = state(json!(0), [0.0; 3]);
    assert_eq!((now["bone"].clone(), now["frames"].clone()), (json!(1), json!(11)));
    assert_eq!(now["bones"].as_array().unwrap().len(), 3);

    let add = |constraint: Json, last: usize| {
        let args = json!({ "clip": clip, "bone": 1, "first": 2, "last": last, "blend": 1, "constraint": constraint });
        world.call("animation/constraints/add", args)
    };
    let follow = json!({ "kind": "ChildOf", "bone": 0, "reference": 2, "keepRotation": true });
    assert!(add(follow.clone(), 11).is_err());
    assert!(add(json!({ "kind": "ChildOf", "bone": 1, "reference": 2, "keepRotation": true }), 5).is_err());
    add(follow, 5).unwrap();
    let content = world.content(clip).unwrap();
    assert_eq!((content.layers.len(), content.active_layer), (2, 0));
    assert!(content.layers[1].keys.values().next().is_some_and(|keys| keys.len() >= 4));

    let at_nothing = json!({ "kind": "Aim", "target": { "bone": null, "offset": [0.0, 0.0, 0.0] } });
    assert!(add(at_nothing, 5).is_err());
    add(json!({ "kind": "Aim", "target": { "bone": null, "offset": [0.0, 5.0, 3.0] } }), 5).unwrap();
    assert_eq!(world.content(clip).unwrap().layers.len(), 3);
    undo(&world);
    assert_eq!(world.content(clip).unwrap().layers.len(), 2);
}

#[test]
fn root_motion_is_scaled_removed_and_made() {
    let (world, clip) = world(11);
    world.edit(|project| {
        let now = ed_animation::bank::opened(project)?.edited(clip).unwrap().clone();
        edit_clip(project, clip, rising(&now), "Rise")
    });
    let state = || world.get("animation/root-motion", json!({ "clip": clip }));
    let edit = |edit: Json| world.call("animation/root-motion/edit", json!({ "clip": clip, "edit": edit }));
    let before = state()["travel"].clone();
    assert!(near(&before["up"], 1.2) && near(&before["ground"], 200_f64.sqrt()), "{before}");
    assert!(near(&before["turn"], 1.0_f64.to_degrees()));
    assert_eq!((before["rises"].clone(), before["turns"].clone()), (json!(true), json!(true)));

    edit(json!({ "kind": "Scale", "ground": 2.0, "vertical": 0.5, "turn": -1.0 })).unwrap();
    let scaled = state()["travel"].clone();
    assert!(near(&scaled["up"], 0.6) && near(&scaled["turn"], -(1.0_f64.to_degrees())), "{scaled}");
    edit(json!({ "kind": "Flatten" })).unwrap();
    assert_eq!(state()["travel"]["rises"], false);
    edit(json!({ "kind": "RemoveTurn" })).unwrap();
    assert_eq!(state()["travel"]["turns"], false);
    edit(json!({ "kind": "RemoveAll" })).unwrap();
    assert!(near(&state()["travel"]["ground"], 0.0));
    let path =
        json!({ "kind": "Path", "forward": 3.0, "sideways": 0.0, "upward": 1.0, "turn": 90.0, "ease": "Smooth" });
    assert!(edit(path.clone()).is_err(), "it has root motion");

    // One without
    let clip = world.clip("a000_003000");
    without_root(&world, clip);
    let state = || world.get("animation/root-motion", json!({ "clip": clip }));
    let edit = |edit: Json| world.call("animation/root-motion/edit", json!({ "clip": clip, "edit": edit }));
    let now = state();
    assert_eq!(now["travel"], Json::Null);
    let bone = now["sources"][0]["bone"].clone();
    edit(json!({ "kind": "FromBone", "bone": bone, "vertical": true, "turn": true })).unwrap();
    assert!(state()["travel"].is_object());
    undo(&world);
    edit(path).unwrap();
    let made = state()["travel"].clone();
    assert!(near(&made["ground"], 3.0) && near(&made["up"], 1.0) && near(&made["turn"], 90.0), "{made}");

    select(&world, ROOT, false);
    set_key(&world, clip, 3, [0.0, 10.0, 0.0]);
    assert_eq!(state()["keys"], 1);
}

#[test]
fn several_clips_are_changed_in_one_step() {
    let (world, clip) = world(11);
    let other = world.clip("a000_003000");
    assert_eq!(world.get("animation/batch", Json::Null), json!({ "clips": [], "copied": null }));
    assert!(world.call("animation/batch/edit", json!({ "kind": "Speed", "speed": 2.0 })).is_err());

    select(&world, 0, false);
    set_key(&world, clip, 2, [0.0, 30.0, 0.0]);
    world.get("animation/offsets/copy", json!({ "clip": clip, "frame": 2, "pose": false }));
    let list = world.get("list/open", json!({ "source": "animation/clip-list", "args": { "filter": "", "exact": false, "usedOnly": false, "grouped": false } }));
    // Beside the selected one
    let args = json!({ "list": list["list"], "rows": { "kind": "One", "id": other }, "mode": "Toggle" });
    world.get("list/select", args);
    let picked = world.get("animation/batch", Json::Null);
    assert_eq!(picked["clips"], json!(["a000_003000", "a000_003001"]), "{picked}");
    assert_eq!(picked["copied"]["frame"], 2);

    let count = |clip: u32| world.content(clip).unwrap().frame_count();
    let edited = || world.read(|_, open| open.edited(other).is_some());
    world.get("animation/batch/edit", json!({ "kind": "Paste", "frame": 5, "layer": " Pasted " }));
    for id in [clip, other] {
        let content = world.content(id).unwrap();
        assert_eq!((content.layers.len(), content.active_layer, content.layers[1].name.as_str()), (2, 0, "Pasted"));
        let frame = content.layers[1].keys.values().next().unwrap()[0].frame;
        assert_eq!(frame, 5.min(count(id) as i32 - 1));
    }
    world.get("animation/batch/edit", json!({ "kind": "LayerWeight", "layer": "pasted", "weight": 0.25 }));
    assert_eq!(world.content(other).unwrap().layers[1].weight, 0.25);
    undo(&world);
    undo(&world);
    assert!(!edited());

    world.get("animation/batch/edit", json!({ "kind": "Speed", "speed": 2.0 }));
    assert_eq!(count(clip), 6);
    assert!(edited());
    undo(&world);
    assert!(!edited() && count(clip) == 11);

    // Only one of them has root motion
    without_root(&world, other);
    let before = world.content(other).unwrap();
    let motion = json!({ "kind": "RootMotion", "ground": 0.0, "vertical": 0.0, "turn": 0.0 });
    let has = |clip: u32| world.content(clip).unwrap().effective_root_motion().is_some();
    assert!(has(clip) && !has(other));
    world.get("animation/batch/edit", motion);
    assert!(Arc::ptr_eq(&world.content(other).unwrap(), &before));
}

#[test]
fn poses_are_kept_and_put_on_a_clip() {
    let (world, clip) = world(11);
    let edit = |edit: Json| world.call("animation/poses/edit", edit);
    let find = |filter: &str| world.get("animation/poses", json!({ "filter": filter, "exact": false }));
    let name = |bone: usize| world.read(|_, open| open.character.skeleton().bones[bone].name.to_string());
    assert_eq!(find(""), json!({ "count": 0, "poses": [] }));
    let selected = json!({ "kind": "Selected", "clip": clip, "frame": 4 });
    assert!(edit(json!({ "kind": "Save", "name": "A", "what": selected })).is_err(), "nothing is selected");

    select(&world, 0, false);
    set_key(&world, clip, 4, [0.0, 40.0, 0.0]);
    select(&world, 1, true);
    set_key(&world, clip, 4, [0.0, 40.0, 0.0]);
    assert!(edit(json!({ "kind": "Save", "name": "  ", "what": selected })).is_err());
    edit(json!({ "kind": "Save", "name": " Bow ", "what": selected })).unwrap();
    edit(json!({ "kind": "Save", "name": "Keys", "what": { "kind": "Keyed", "clip": clip, "frame": 0 } })).unwrap();
    let bow = find("bow")["poses"][0].clone();
    let expected = json!({
        "pose": 0, "name": "Bow", "from": "a000_003001", "frame": 4, "count": 2, "bones": [name(0), name(1)],
    });
    assert_eq!(bow, expected);
    assert_eq!(find("")["count"], 2);
    let file = String::from_utf8(world.disk("project/.smithbox/Animations/c2050/Poses.json")).unwrap();
    let prefix = "{\n  \"Version\": 1,\n  \"Poses\": [\n    {\n      \"Name\": \"Bow\""
        .replace('\n', sb_settings::json::NEWLINE);
    assert!(file.starts_with(&prefix), "{file}");

    // Half of it on another frame, for one bone
    select(&world, 1, false);
    let apply = json!({ "clip": clip, "pose": 0, "frame": 9, "blend": 0.5, "selected": true });
    world.get("animation/keys/edit", json!({ "clip": clip, "edit": { "kind": "Clear" } }));
    world.get("animation/poses/apply", apply);
    let content = world.content(clip).unwrap();
    let track = |bone: usize| KeyTrack::Bone(content.bone_tracks(3)[bone].unwrap());
    let keys = &content.active().keys[&track(1)];
    assert_eq!(keys.len(), 1);
    assert!((2.0 * keys[0].offset.rotation.w.acos().to_degrees() - 20.0).abs() < 0.01);
    assert_eq!(content.active().keys[&track(0)].len(), 1);

    edit(json!({ "kind": "Copy", "pose": 0 })).unwrap();
    assert_eq!(world.get("animation/batch", Json::Null)["copied"]["count"], 2);
    edit(json!({ "kind": "Save", "name": "Copy", "what": { "kind": "Copied" } })).unwrap();
    edit(json!({ "kind": "Rename", "pose": 2, "name": "Again" })).unwrap();
    edit(json!({ "kind": "Update", "pose": 2, "clip": clip, "frame": 9 })).unwrap();
    let again = find("again")["poses"][0].clone();
    assert_eq!((again["frame"].clone(), again["count"].clone()), (json!(9), json!(1)));
    edit(json!({ "kind": "Delete", "pose": 0 })).unwrap();
    assert_eq!(find("")["poses"][0]["name"], "Keys");
    assert!(edit(json!({ "kind": "Delete", "pose": 2 })).is_err());
}

#[test]
fn a_clip_plays_after_the_end_of_another_one() {
    let (world, clip) = world(11);
    let copy = json!({ "clip": clip, "name": "a000_003005" });
    world.get("animation/clip/duplicate", copy);
    let before = world.clip("a000_003005");
    let transition = |before: u32| {
        world.get("animation/transition", json!({ "clip": clip, "before": before, "frames": 6, "blend": 2 }))
    };
    let answer = transition(before);
    assert_eq!((answer["problem"].clone(), answer["lead"].clone()), (Json::Null, json!(4)));
    assert_eq!(answer["frames"], 15);
    // The end of the clip isn't its start
    assert!(answer["jump"]["turn"].as_f64().unwrap() >= 0.0);

    let (whole, own) = (world.content(clip).unwrap(), world.content(before).unwrap());
    let made = compose(&own, &whole, 6, 2).unwrap();
    assert_eq!((made.lead, made.clip.frame_count()), (4, 15));
    assert_eq!(made.clip.frames.pose(14), whole.frames.pose(10));
    // More than there is
    let made = compose(&own, &whole, 600, 60).unwrap();
    assert_eq!((made.lead, made.clip.frame_count()), (1, 12));
}

#[test]
fn clips_of_another_character_are_retargeted() {
    let (world, clip) = world(11);
    world.get("animation/retarget/open", json!({ "kind": "Current" }));
    let preset = world.get("animation/retarget/preset", json!({ "kind": "Character", "game": 5, "set": "c5000" }));
    let map = |preset: &Json| world.call("animation/retarget/map", json!({ "preset": preset, "template": clip }));
    assert!(map(&preset).is_err(), "no source is open");
    let source = world.get("animation/retarget/character", json!({ "name": "c5000" }));
    let found = map(&preset).unwrap();
    assert_eq!(found["bones"].as_array().unwrap().len(), 3);
    assert_eq!(found["template"]["tracks"], 2);
    let paired = found["bones"].as_array().unwrap().iter().find(|bone| !bone["source"].is_null()).unwrap();
    assert_ne!(paired["kind"], "None");
    let mut without = preset.clone();
    without["bones"] = json!({ paired["name"].as_str().unwrap(): "" });
    let changed = map(&without).unwrap();
    let bone = changed["bones"].as_array().unwrap().iter().find(|bone| bone["name"] == paired["name"]).unwrap();
    assert_eq!((bone["source"].clone(), bone["kind"].clone()), (Json::Null, json!("Manual")));

    let clips: Vec<u32> =
        source["clips"].as_array().unwrap().iter().map(|clip| clip["id"].as_u64().unwrap() as u32).collect();
    let run = |clips: &[u32], into: Json| {
        world.call("animation/retarget/run", json!({ "clips": clips, "preset": preset, "into": into }))
    };
    let names = world.names();
    assert!(run(&[], json!({ "kind": "Clip", "clip": clip })).is_err());
    run(&clips[..1], json!({ "kind": "Clip", "clip": clip })).unwrap();
    assert_eq!(world.names(), names);
    let content = world.content(clip).unwrap();
    assert_eq!(content.track_count(), 2);
    assert_ne!(content.frame_count(), 11);
    undo(&world);

    let own = |existing: &str| json!({ "kind": "SourceId", "template": clip, "existing": existing });
    let before = steps(&world);
    let is_used = names.contains(&source["clips"][0]["name"].as_str().unwrap().to_owned());
    assert!(is_used, "{names:?} {source}");
    run(&clips[..1], own("Skip")).unwrap();
    assert_eq!(steps(&world), before);
    run(&clips[..1], own("NextFree")).unwrap();
    assert_eq!(world.names().len(), names.len() + 1);
    undo(&world);
    assert_eq!(world.names(), names);
    run(&clips[..1], own("Replace")).unwrap();
    assert_eq!(world.names(), names);
}
