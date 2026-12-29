#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/obj", ed_maptools::extraction::register);
}

#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;
mod support;
use sb_contract::ProjectType;
use sb_settings::Settings;
use serde_json::json;
use std::fs;
use support::{World, MAP};

#[test]
fn extracting_the_loaded_selection_reopens_the_source_and_publishes_obj_and_mtl() {
    let world = World::with_project(ProjectType::ER, |folder| {
        let path = folder.parent().unwrap().join("game/chr");
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("c1000.chrbnd.dcx"),
            include_bytes!("../../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx"),
        )
        .unwrap();
    });
    if !editor::with_card(&world.host) {
        return;
    }
    let dir = world.folder.join("export");
    world.host.shared.update::<Settings, _>(|s| {
        s.map_editor.MapEditor_MapExtraction_OutputDirectory = dir.display().to_string();
        s.map_editor.MapEditor_MapExtraction_FileName = "new #area.obj".into();
    });
    world.open(&[MAP]);
    let id = serde_json::from_value(world.call("map/viewport/open", json!({"view":0}))).unwrap();
    world.call("map/viewport/sync", json!({"viewport":id,"reload":false}));
    let _ = editor::draw(&world.host, id);
    let map = world.call("map/selection/groups", json!({"view":0}))["map"].clone();
    world.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":["name:c1000_9000"]}));
    let selection = world.call("map/extract/selection", json!({"view":0}));
    assert_eq!(selection["objects"].as_array().unwrap().len(), 1);
    let args = json!({"view":0,"objects":selection["objects"],"path":selection["path"],"replace":false});
    let report = world.call("map/extract/export", args.clone());
    assert_eq!(report["parts"], 1);
    let file = dir.join("new__area.obj");
    let contents = fs::read_to_string(&file).unwrap();
    assert!(contents.contains("mtllib new__area.mtl\n"));
    assert!(contents.contains("o c1000_9000\n"));
    assert!(contents.contains("\nf "));
    let mtl = fs::read_to_string(dir.join("new__area.mtl")).unwrap();
    assert!(mtl.contains("newmtl c1000_"));
    assert!(world.try_call("map/extract/export", args).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), contents);
    editor::release(&world.host, id, || world.host.edit_project(world.id, |p| sb_render::editor::release(p, id)))
        .unwrap();
}
