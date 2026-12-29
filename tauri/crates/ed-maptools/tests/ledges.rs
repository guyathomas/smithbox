//! Editing a new EDGE companion on a synthetic Sekiro collision.
mod support;
use sb_contract::ProjectType;
use sb_fields::ObjectValue;
use sb_io::Vector3;
use sb_maps::read::MapFile;
use sb_settings::{ParamSaveCompressionType, Settings};
use serde_json::{json, Value};
use std::fs;
use support::{World, MAP};

fn world() -> World {
    let w = World::with_project(ProjectType::SDT, |root| {
        let mut msb = MapFile::new(ProjectType::SDT).unwrap();
        let parts = msb.parts_mut();
        let i = parts.kinds().iter().position(|k| k.name == "Collision").unwrap();
        let mut item = ObjectValue::new(parts.describe_kind(i).unwrap());
        sb_fields::set(&mut item, "Name", "h000123_0000".into()).unwrap();
        sb_fields::set(&mut item, "ModelName", "h000123".into()).unwrap();
        sb_fields::set(&mut item, "Position", Vector3::new(10., 1., -4.).into()).unwrap();
        parts.insert(0, &item).unwrap();
        msb.rebuild_models(MAP);
        let bytes = msb.to_bytes().unwrap();
        let path = root.join(format!("map/mapstudio/{MAP}.msb.dcx"));
        fs::write(path, &bytes).unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ledges");
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(&fixture).unwrap();
            fs::write(fixture.join("collision.msb.dcx"), &bytes).unwrap();
        }
        assert!(fs::read(fixture.join("collision.msb.dcx")).unwrap() == bytes);
    });
    w.host.shared.update::<Settings, _>(|s| {
        s.param_editor.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_DFLT_11000_44_9
    });
    w.open(&[MAP]);
    let map = w.call("map/selection/groups", json!({"view":0}))["map"].clone();
    w.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":["name:h000123"]}));
    w
}

fn page(w: &World) -> Value {
    w.call("map/ledges/page", json!(0))
}
fn send(w: &World, action: Value) -> Value {
    w.call("map/ledges/action", json!({"stamp":page(w)["stamp"],"action":action}))
}

#[test]
fn draw_and_split_in_local_space_then_undo_move_and_save_a_paired_binder() {
    let w = world();
    assert!(page(&w)["file"]["entries"].is_null());
    send(&w, json!({"kind":"Mode","mode":"DrawHang"}));
    let place = |x: i32| send(&w, json!({"kind":"Place","position":[x,1,0]}));
    assert_eq!(place(1)["drawing"], true);
    place(2);
    let chain = place(4);
    assert_eq!(chain["file"]["entries"][0]["a"], json!([1.0, 1.0, 0.0]));
    assert_eq!(chain["file"]["entries"][1]["group"], 1);
    send(&w, json!({"kind":"Finish"}));
    let split = send(&w, json!({"kind":"Split","at":0.5}));
    assert_eq!(split["file"]["entries"][2]["a"], json!([3.0, 1.0, 0.0]));
    let picked = send(&w, json!({"kind":"Select","index":1,"point":2}));
    assert_eq!(picked["file"]["picked"][2], 2);
    let moved = send(&w, json!({"kind":"Move","position":[3,2,0]}));
    assert_eq!(moved["file"]["entries"][1]["b"], json!([3.0, 2.0, 0.0]));
    assert_eq!(moved["file"]["entries"][2]["a"], moved["file"]["entries"][1]["b"]);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(page(&w)["file"]["entries"], split["file"]["entries"]);
    assert!(w.try_call("map/ledges/action", json!({"stamp":moved["stamp"],"action":{"kind":"Delete"}})).is_err());
    let report = w.call("map/save", json!({"maps":[MAP]}));
    for ext in ["edgebhd", "edgebdt"] {
        assert!(w.folder.join(format!("project/map/{MAP}/{MAP}.{ext}")).exists(), "{report}");
    }
}

#[test]
fn author_and_repair_duplicate_grapples_without_affecting_the_original() {
    let w = world();
    let fresh = send(&w, json!({"kind":"Create"}));
    assert_eq!(fresh["file"]["entries"], json!([]));
    send(&w, json!({"kind":"Mode","mode":"AddGrapple"}));
    send(&w, json!({"kind":"Place","position":[0,0,1]}));
    let before = send(&w, json!({"kind":"Pull","enabled":true}));
    assert_eq!(before["file"]["entries"][0]["pull"], json!([0.0, 0.5, 1.0]));
    let two = send(&w, json!({"kind":"Duplicate"}));
    assert_eq!(two["file"]["issues"][0]["kind"], "Duplicate");
    let one = send(&w, json!({"kind":"FixAll"}));
    assert_eq!(one["file"]["entries"], before["file"]["entries"]);
    w.call("map/ledges/hide", json!(0));
    assert!(w.try_call("map/ledges/action", json!({"stamp":one["stamp"],"action":{"kind":"Delete"}})).is_err());
    assert_eq!(page(&w)["mode"], "Off");
}
