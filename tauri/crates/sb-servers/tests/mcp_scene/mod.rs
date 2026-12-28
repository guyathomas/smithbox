#[allow(dead_code)]
#[path = "../../../sb-render/tests/common/editor.rs"]
mod editor;

mod live;
mod maps;
mod models;

use super::support::World;
use sb_contract::ProjectType;
use sb_servers::mcp_host::scene;
use serde_json::{json, Value};
use std::fs;

#[test]
fn scene_tools_match_the_linked_editor_catalogue() {
    let world = World::with(scene::register);
    let actual = world.session().request("tools/list", Value::Null);
    let expected: Value = super::support::fixture("tools");
    let ours = actual["result"]["tools"].as_array().unwrap();
    let theirs = expected["tools"].as_array().unwrap();
    let groups: Vec<Value> = super::support::fixture("groups");
    for group in groups {
        for name in group["Tools"].as_array().unwrap() {
            let key = name.as_str().unwrap();
            let capture = matches!(
                key,
                "render_map"
                    | "render_model"
                    | "render_fx"
                    | "render_facegen"
                    | "render_projectile"
                    | "render_time_act"
                    | "render_lua"
                    | "render_animation"
                    | "render_cutscene"
                    | "render_behavior"
                    | "render_gparam"
            );
            let geometry = matches!(group["Key"].as_str(), Some("maps" | "models")) && !key.starts_with("render_");
            if !geometry && !capture {
                continue;
            }
            let actual = ours.iter().find(|tool| tool["name"] == *name).unwrap_or_else(|| panic!("missing {name}"));
            let expected = theirs.iter().find(|tool| tool["name"] == *name).unwrap();
            assert_eq!(actual, expected, "{name}");
            let keys = |tool: &Value| {
                tool["inputSchema"]["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>()
            };
            assert_eq!(keys(actual), keys(expected), "{name}");
        }
    }
}

#[test]
fn animation_capture_preserves_unsaved_work_and_refuses_unknown_clips() {
    use ed_animation::bank;
    use sb_contract::TaskContext;
    use sb_edit::Edit;
    let w = World::with(|r| {
        ed_animation::register(r);
        scene::register(r);
    });
    let files = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-resources/tests/fixtures/animation_data");
    fs::copy(files.join("anibnds/sdt/chr/c0000.anibnd.dcx"), w.folder.0.join("game/chr/c0000.anibnd.dcx")).unwrap();
    w.open();
    let client = w.session();
    let refused = |args| {
        let (message, failed) = client.tool("render_animation", args);
        assert!(failed, "{message}");
        message
    };
    assert!(refused(json!({})).contains("No character"));
    assert!(refused(json!({"character":"../missing"})).contains("No animated character"));
    let missing = refused(json!({"character":" C0000 ","animation":-20}));
    assert!(missing.contains("no animation -20"), "{missing}");
    let cx = TaskContext::detached(&w.host, Some(w.project()));
    let doc = cx
        .edit(|p| {
            let open = bank::opened(p)?;
            let doc = open.doc;
            let clip = open.clips()[0].id;
            bank::delete_clip(p, clip)?;
            Ok(doc)
        })
        .unwrap();
    let busy = refused(json!({"character":"c1100"}));
    assert!(busy.contains("unsaved changes to c0000"), "{busy}");
    cx.read(|p| {
        assert_eq!(bank::opened(p)?.doc, doc);
        assert!(p.documents().is_unsaved(doc));
        Ok(())
    })
    .unwrap();
}
