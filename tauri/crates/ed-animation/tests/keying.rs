//! The bones and keys that are worked on, the timeline, the curves and the changes of keys.

mod common;

use common::*;
use ed_animation::bank::{edit_clip, HISTORY};
use ed_animation::keying::ROOT;
use sb_clip::editable::KeyTrack;
use serde_json::{json, Value as Json};

const LAST: i32 = 30;

/// A clip of 31 frames, whose tracks move the first two of the three bones.
fn world() -> (World, u32) {
    let world = World::of(&session("ds3"));
    world.open("c2050");
    let clip = world.clip("a000_003001");
    world.get("animation/clip/operate", json!({ "clip": clip, "operation": { "kind": "Retime", "frames": LAST + 1 } }));
    world.get("animation/clip/select", json!({ "clip": clip }));
    (world, clip)
}

fn select(world: &World, bone: i32, add: bool) {
    world.get("animation/bones/select", json!({ "bone": bone, "add": add }));
}

fn edit(world: &World, clip: u32, edit: Json) {
    world.get("animation/keys/edit", json!({ "clip": clip, "edit": edit }));
}

fn set(world: &World, clip: u32, frame: i32, turn: [f32; 3], r#move: [f32; 3]) {
    edit(world, clip, json!({ "kind": "Set", "frame": frame, "turn": turn, "move": r#move }));
}

fn timeline(world: &World, clip: u32) -> Json {
    world.get("animation/timeline", json!({ "clip": clip, "boneRows": true, "events": true }))
}

fn pick(world: &World, clip: u32, pick: Json) {
    world.get("animation/timeline/pick", json!({ "clip": clip, "boneRows": true, "pick": pick }));
}

fn drag(world: &World, clip: u32, drag: Json) {
    edit(world, clip, json!({ "kind": "Drag", "drag": drag }));
}

fn undo(world: &World) {
    world.get("edit/undo", serde_json::to_value(HISTORY).unwrap());
}

/// The steps that were made.
fn steps(world: &World) -> Json {
    world.get("edit/steps", serde_json::to_value(HISTORY).unwrap())
}

fn frames(world: &World, clip: u32, bone: usize) -> Vec<i32> {
    let content = world.content(clip).unwrap();
    let track = content.bone_tracks(3)[bone].unwrap();
    let keys = content.active().keys.get(&KeyTrack::Bone(track));
    keys.map(|keys| keys.iter().map(|key| key.frame).collect()).unwrap_or_default()
}

/// Row, frame and whether it is selected.
fn marks(timeline: &Json) -> Vec<(i64, i64, Json)> {
    let marks = timeline["marks"].as_array().unwrap().iter();
    marks
        .map(|mark| (mark["row"].as_i64().unwrap(), mark["at"].as_f64().unwrap() as i64, mark["selected"].clone()))
        .collect()
}

fn near(a: &Json, b: f64) -> bool {
    (a.as_f64().unwrap() - b).abs() < 0.01
}

#[test]
fn several_bones_are_worked_on_and_the_last_one_is_the_main_one() {
    let (world, _) = world();
    let selected = || world.get("animation/bones/selected", Json::Null);
    assert_eq!(selected(), json!([]));
    select(&world, 0, false);
    select(&world, 1, true);
    select(&world, 2, true);
    assert_eq!(selected(), json!([2, 0, 1]));
    select(&world, 2, true);
    assert_eq!(selected(), json!([1, 0]));
    // The root motion is only by itself
    select(&world, ROOT, true);
    assert_eq!(selected(), json!([ROOT]));
    select(&world, 1, true);
    assert_eq!(selected(), json!([1]));
    select(&world, -1, false);
    assert_eq!(selected(), json!([]));
}

#[test]
fn the_skeleton_is_a_tree_that_can_be_folded_and_searched() {
    let (world, clip) = world();
    let rows = |filter: &str| {
        let list = world
            .get("list/open", json!({ "source": "animation/bone-tree", "args": { "filter": filter, "exact": false } }));
        let window = world.get("list/window", json!({ "list": list["list"], "first": 0, "count": 100 }));
        window["rows"].as_array().unwrap().clone()
    };
    select(&world, 0, false);
    set(&world, clip, 3, [0.0; 3], [1.0, 0.0, 0.0]);
    world.get("animation/bones/hide", json!({ "bone": 1, "below": false, "hidden": true }));

    let all = rows("");
    assert_eq!(all.len(), 4);
    let cells: Vec<_> = all.iter().map(|row| row["cells"].as_array().unwrap()[1..].to_vec()).collect();
    assert_eq!(cells[1], ["1", "", ""], "has keys");
    assert_eq!(cells[2], ["", "", "1"], "is hidden");
    assert_eq!(cells[3], ["", "1", ""], "isn't moved by the clip");
    assert_eq!(all[1]["selected"], true);

    let root = all.iter().find(|row| row["open"] == true).expect("a bone with others under it");
    let bone = root["id"].as_i64().unwrap() - 1;
    world.get("animation/bones/open", json!({ "bone": bone, "open": false }));
    assert!(rows("").len() < 4);
    let name = all[3]["cells"][0].as_str().unwrap();
    assert_eq!(rows(name).last().unwrap()["cells"][0], name);

    world.get("animation/bones/hide", json!({ "bone": null, "below": false, "hidden": true }));
    assert_eq!(world.get("animation/bones/hidden", Json::Null), json!([0, 1, 2]));
    world.get("animation/bones/hide", json!({ "bone": bone, "below": true, "hidden": false }));
    assert!(world.get("animation/bones/hidden", Json::Null).as_array().unwrap().len() < 3);
}

#[test]
fn the_timeline_has_the_keys_of_the_main_bone_of_all_and_of_each() {
    let (world, clip) = world();
    select(&world, 0, false);
    set(&world, clip, 0, [0.0; 3], [1.0, 0.0, 0.0]);
    select(&world, 1, true);
    set(&world, clip, 10, [10.0, 0.0, 0.0], [0.0; 3]);

    let shown = timeline(&world, clip);
    assert_eq!(shown["frames"], LAST + 1);
    assert_eq!(shown["bones"], json!([null, null, 0, 1]));
    assert_eq!(shown["keyFrames"], json!([10]));
    let of_row =
        |row: i64| marks(&shown).into_iter().filter(|mark| mark.0 == row).map(|mark| mark.1).collect::<Vec<_>>();
    assert_eq!([of_row(0), of_row(1), of_row(2), of_row(3)], [vec![10], vec![0, 10], vec![0, 10], vec![10]]);

    // A mark for several keys takes all of them, and one of them alone leaves it half selected
    pick(&world, clip, json!({ "kind": "only", "id": "all/all/10" }));
    assert_eq!(timeline(&world, clip)["selection"]["count"], 2);
    pick(&world, clip, json!({ "kind": "toggle", "id": shown["marks"].as_array().unwrap().last().unwrap()["id"] }));
    let selected = timeline(&world, clip);
    assert_eq!(selected["selection"]["count"], 1);
    assert!(marks(&selected).contains(&(1, 10, json!("some"))));

    // The rows of a box are both in it
    let span = json!({ "start": 0.0, "end": 9.5 });
    pick(&world, clip, json!({ "kind": "box", "rows": [2, 3], "span": span, "add": true }));
    assert_eq!(timeline(&world, clip)["selection"]["count"], 2);
    pick(&world, clip, json!({ "kind": "none" }));
    assert_eq!(timeline(&world, clip)["selection"]["count"], 0);
}

#[test]
fn keys_are_moved_copied_and_scaled_in_the_timeline() {
    let (world, clip) = world();
    select(&world, 0, false);
    for frame in [4, 6, 20] {
        set(&world, clip, frame, [0.0; 3], [frame as f32, 0.0, 0.0]);
    }
    let id = |frame: i32| {
        timeline(&world, clip)["marks"].as_array().unwrap().iter().find(|mark| mark["at"] == f64::from(frame)).unwrap()
            ["id"]
            .clone()
    };
    pick(&world, clip, json!({ "kind": "only", "id": id(4) }));
    pick(&world, clip, json!({ "kind": "add", "id": id(6) }));

    // Not further than to the first frame, and what is there is replaced
    drag(&world, clip, json!({ "kind": "move", "id": id(4), "by": -9.0, "copy": false }));
    assert_eq!(frames(&world, clip, 0), [0, 2, 20]);
    drag(&world, clip, json!({ "kind": "move", "id": id(0), "by": 18.0, "copy": true }));
    assert_eq!(frames(&world, clip, 0), [0, 2, 18, 20]);
    let replaced = world.content(clip).unwrap().offset_at(KeyTrack::Bone(0), 20.0).translation.x;
    assert_eq!(replaced, 6.0);
    // The copies are selected
    drag(&world, clip, json!({ "kind": "scale", "id": id(18), "pivot": 16.0, "factor": 2.0, "copy": false }));
    assert_eq!(frames(&world, clip, 0), [0, 2, 20, 24]);

    // Nothing happens to what isn't selected, or when nothing changes
    let before = steps(&world);
    drag(&world, clip, json!({ "kind": "move", "id": id(0), "by": 3.0, "copy": false }));
    drag(&world, clip, json!({ "kind": "move", "id": id(20), "by": 0.2, "copy": false }));
    assert_eq!((frames(&world, clip, 0), steps(&world)), (vec![0, 2, 20, 24], before));

    let squeeze = json!({ "kind": "scale", "id": id(20), "pivot": 0.0, "factor": 0.0, "copy": false });
    let refused =
        world.call("animation/keys/edit", json!({ "clip": clip, "edit": { "kind": "Drag", "drag": squeeze } }));
    assert!(refused.is_err());

    edit(&world, clip, json!({ "kind": "EaseSelected", "ease": "Hold" }));
    let shown = timeline(&world, clip);
    assert_eq!(shown["selection"]["ease"], json!({ "own": "Hold" }));
    assert!(shown["marks"].as_array().unwrap().iter().any(|mark| mark["shape"] == "square"));
    edit(&world, clip, json!({ "kind": "DeleteSelected" }));
    assert_eq!(frames(&world, clip, 0), [0, 2]);
    undo(&world);
    assert_eq!(frames(&world, clip, 0), [0, 2, 20, 24]);
}

#[test]
fn copied_keys_go_to_the_bones_with_the_same_names_in_another_clip() {
    let (world, clip) = world();
    select(&world, 0, false);
    set(&world, clip, 5, [0.0; 3], [1.0, 2.0, 3.0]);
    set(&world, clip, 6, [0.0; 3], [2.0, 2.0, 3.0]);
    set(&world, clip, 25, [0.0; 3], [3.0, 2.0, 3.0]);
    world.get("animation/timeline/select-all", json!({ "clip": clip }));
    world.get("animation/keys/copy", json!({ "clip": clip }));

    // It has four frames, so the last key is left out
    let other = world.clip("a000_003000");
    world.get("animation/clip/select", json!({ "clip": other }));
    assert_eq!(timeline(&world, other)["canPaste"], true);
    edit(&world, other, json!({ "kind": "Paste", "frame": 1 }));
    assert_eq!(frames(&world, other, 0), [1, 2]);
    assert_eq!(timeline(&world, other)["selection"]["count"], 2);

    world.get("animation/offsets/copy", json!({ "clip": clip, "frame": 5, "pose": false }));
    edit(&world, other, json!({ "kind": "PasteOffsets", "frame": 0 }));
    assert_eq!(frames(&world, other, 0), [0, 1, 2]);
    let state = world.get("animation/bones/keys", json!({ "clip": other }));
    assert_eq!((&state["copied"]["count"], &state["copied"]["frame"]), (&json!(1), &json!(5)));
}

#[test]
fn one_key_is_made_for_all_bones_and_changed_by_itself() {
    let (world, clip) = world();
    select(&world, 1, false);
    select(&world, 0, true);
    set(&world, clip, 0, [0.0, 0.0, 40.0], [0.0, 1.0, 0.0]);
    set(&world, clip, 10, [0.0, 0.0, 80.0], [0.0, 3.0, 0.0]);
    let at = |frame: i32| world.get("animation/bones/at", json!({ "clip": clip, "frame": frame }));
    assert!(near(&at(0)["turn"][2], 40.0) && near(&at(10)["move"][1], 3.0));
    assert_eq!((&at(5)["canTween"], &at(10)["canTween"]), (&json!(true), &json!(false)));

    // Shown while it is dragged, and then one step
    let tween = json!({ "kind": "Tween", "frame": 5, "percent": 25.0 });
    world.get("animation/keys/live", json!({ "clip": clip, "edit": tween }));
    assert!(near(&at(5)["turn"][2], 50.0));
    edit(&world, clip, tween);
    assert!(near(&at(5)["move"][1], 1.5));
    assert_eq!([frames(&world, clip, 0), frames(&world, clip, 1)], [[0, 5, 10], [0, 5, 10]]);
    undo(&world);
    assert_eq!(frames(&world, clip, 1), [0, 10]);

    edit(&world, clip, json!({ "kind": "KeyEase", "frame": 10, "ease": "Hold" }));
    edit(&world, clip, json!({ "kind": "DefaultEase", "ease": "Linear" }));
    let state = world.get("animation/bones/keys", json!({ "clip": clip }));
    assert_eq!(
        (&state["count"], &state["ease"], &state["keys"][1]["ease"]),
        (&json!(2), &json!("Linear"), &json!("Hold"))
    );
    assert!(near(&state["keys"][0]["turn"], 40.0));

    edit(&world, clip, json!({ "kind": "DeleteKey", "frame": 0 }));
    assert_eq!([frames(&world, clip, 0), frames(&world, clip, 1)], [vec![10], vec![0, 10]]);
    edit(&world, clip, json!({ "kind": "Clear" }));
    assert!(!world.content(clip).unwrap().has_offsets());

    // Beyond the clip
    let refused = json!({ "clip": clip, "edit": { "kind": "Zero", "frame": 31 } });
    assert!(world.call("animation/keys/edit", refused).is_err());
    // A bone that the clip doesn't move
    select(&world, 2, false);
    edit(&world, clip, json!({ "kind": "Zero", "frame": 0 }));
    assert!(!world.content(clip).unwrap().has_offsets());
    assert_eq!(world.get("animation/bones/keys", json!({ "clip": clip }))["keys"], Json::Null);
}

#[test]
fn a_curve_goes_through_the_point_that_its_key_is_dragged_to() {
    let (world, clip) = world();
    for (bone, channels) in [(0, vec![0, 1, 2, 3, 5]), (ROOT, vec![1, 3, 4])] {
        select(&world, bone, false);
        set(&world, clip, 10, [0.0, 15.0, 0.0], [0.5, 0.0, 0.0]);
        for offset in [false, true] {
            let curves = || world.get("animation/curves", json!({ "clip": clip, "offset": offset }));
            for channel in &channels {
                let value = curves()["values"][*channel][10].as_f64().unwrap() + 7.5;
                let point =
                    json!({ "kind": "Curve", "frame": 10, "channel": channel, "value": value, "offset": offset });
                world.get("animation/keys/live", json!({ "clip": clip, "edit": point }));
                assert!(
                    near(&curves()["values"][*channel][10], value),
                    "{bone} {channel} {offset}: {}",
                    curves()["values"][*channel][10]
                );
                world.get("live/cancel", serde_json::to_value(HISTORY).unwrap());
                assert!(near(&curves()["values"][*channel][10], value - 7.5));
            }
            assert_eq!(curves()["keys"], json!([{ "frame": 10, "ease": null }]));
        }
    }
    // The root only turns about one axis
    let point = json!({ "kind": "Curve", "frame": 10, "channel": 0, "value": 9.0, "offset": true });
    let before = steps(&world);
    edit(&world, clip, point);
    assert_eq!(steps(&world), before);

    // On a layer that does nothing
    let content = world.content(clip).unwrap();
    world.edit(|project| edit_clip(project, clip, content.with_layer(0, |layer| layer.mute = true), "Mute").map(drop));
    assert_eq!(world.get("animation/curves", json!({ "clip": clip, "offset": true }))["weightless"], true);
}

#[test]
fn sets_of_bones_are_kept_by_their_names() {
    let (world, _) = world();
    let sets = || world.get("animation/bone-sets", Json::Null);
    let change = |edit: Json| world.call("animation/bone-sets/edit", edit);
    assert!(change(json!({ "kind": "Add", "name": "Nothing" })).is_err());
    world.get("animation/bone-sets/edit", json!({ "kind": "Reset" }));
    let suggested = sets().as_array().unwrap().len();
    select(&world, 1, false);
    select(&world, 2, true);
    change(json!({ "kind": "Add", "name": " Mine " })).unwrap();
    assert_eq!((&sets()[suggested]["name"], &sets()[suggested]["bones"]), (&json!("Mine"), &json!([2, 1])));

    select(&world, 0, false);
    world.get("animation/bone-sets/select", json!({ "set": suggested, "add": true }));
    assert_eq!(world.get("animation/bones/selected", Json::Null), json!([2, 0, 1]));
    world.get("animation/bone-sets/select", json!({ "set": suggested, "add": false }));
    assert_eq!(world.get("animation/bones/selected", Json::Null), json!([2, 1]));

    change(json!({ "kind": "Rename", "set": suggested, "name": "Other" })).unwrap();
    let file = String::from_utf8(world.disk("project/.smithbox/Animations/c2050/Selections.json")).unwrap();
    assert!(file.contains("\"Version\": 1") && file.contains("\"Name\": \"Other\""), "{file}");
    change(json!({ "kind": "Remove", "set": suggested })).unwrap();
    assert_eq!(sets().as_array().unwrap().len(), suggested);
    assert!(change(json!({ "kind": "Remove", "set": 99 })).is_err());
}

#[test]
fn the_events_of_the_time_act_are_shown_under_the_keys() {
    let world = World::of(&session("ds3"));
    world.open("c2050");
    let clip = world.clip("a000_000000");
    let shown = timeline(&world, clip);
    let (rows, bars) = (shown["rows"].as_array().unwrap(), shown["bars"].as_array().unwrap());
    let first = shown["bones"].as_array().unwrap().len();
    assert!(!bars.is_empty(), "{shown:#}");
    assert_eq!(bars.len(), shown["barTips"].as_array().unwrap().len());
    assert!(rows[first..].iter().all(|row| row["empty"] == "scrub"));
    assert!(bars.iter().all(|bar| bar["locked"] == true && bar["row"].as_u64().unwrap() as usize >= first));
    let without = world.get("animation/timeline", json!({ "clip": clip, "boneRows": false, "events": false }));
    assert_eq!(without["rows"].as_array().unwrap().len(), 2);
}
