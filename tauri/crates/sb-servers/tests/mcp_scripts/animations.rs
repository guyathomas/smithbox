use super::*;
use std::fs;

#[test]
fn inspect_file_tracks_and_unanimated_reference_pose_leaves_open_editor_unchanged() {
    let w = World::with(|r| {
        ed_animation::register(r);
        scripts::register(r)
    });
    // The C# animation_data fixture has three bones, the first two tracked.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-resources/tests/fixtures/animation_data");
    fs::copy(root.join("anibnds/sdt/chr/c0000.anibnd.dcx"), w.folder.0.join("game/chr/c0000.anibnd.dcx")).unwrap();
    w.open();
    let s = w.session();
    let characters = || s.value("list_animation_characters", json!({"filter":" C0000 "}));
    assert_eq!(characters(), json!({"total":1,"characters":["c0000"]}));
    let list = s.value("list_animations", json!({"character":" C0000 ","offset":-2,"limit":0}));
    assert_eq!(list["total"], 1);
    assert_eq!(list["animations"][0]["name"], "a000_003000");
    let bones = s.value("get_animation_skeleton", json!({"character":"c0000","filter":"SPINE"}));
    assert_eq!(bones["skeleton"], "c1000");
    assert_eq!(
        bones["bones"][0],
        json!({"name":"Spine","index":2,"parent":"Pelvis","translation":"-0.478, -0.3886, -0.5007"})
    );
    let mut detail = json!({"character":"c0000","animation":"3000","bones":["pelvis"," SPINE "]});
    let result = s.value("get_animation", detail.clone());
    assert_eq!(result["animation"], "a000_003000");
    assert_eq!(result["duration"], 0.1);
    assert_eq!(result["frameRate"], 30);
    assert_eq!(result["frames"], 4);
    assert_eq!(result["compression"], "spline");
    assert_eq!(result["animatedBones"], 2);
    assert_eq!(result["skeletonBones"], 3);
    assert_eq!(result["samples"][0]["animated"], true);
    assert_eq!(result["samples"][1]["animated"], false);
    assert_eq!(result["samples"][1]["at"][1]["translation"], bones["bones"][0]["translation"]);
    detail["times"] = json!([-1., 0., 0.05, 0.1, 2.]);
    detail["animation"] = "A000_003000".into();
    let at = s.value("get_animation", detail.clone())["samples"][0]["at"].clone();
    assert_eq!(at[0]["translation"], at[1]["translation"]);
    assert_eq!(at[2], result["samples"][0]["at"][1]);
    assert_eq!(at[3]["translation"], at[4]["translation"]);
    detail["bones"] = json!(["missing"]);
    assert!(s.tool("get_animation", detail).1);
    assert_eq!(characters(), json!({"total":1,"characters":["c0000"]}));
}
