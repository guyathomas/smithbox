use super::*;
use sb_fields::{ObjectValue, Value as Plain};
use sb_maps::read::MapFile;
use sb_msb::MsbParam;

const MAP: &str = "m10_00_00_00";
const ASSET: &str = "AEG099_610_9000";

fn add(list: &mut dyn MsbParam, kind: &str, name: &str, fields: Vec<(&str, Plain)>) {
    let i = list.kinds().iter().position(|k| k.name == kind).unwrap();
    let mut data = ObjectValue::new(list.describe_kind(i).unwrap());
    sb_fields::set(&mut data, "Name", Plain::String(name.into())).unwrap();
    for (field, value) in fields {
        sb_fields::set(&mut data, field, value).unwrap();
    }
    list.insert(list.len(), &data).unwrap();
}

fn world() -> World {
    world_for(false)
}
fn world_for(picture: bool) -> World {
    world_with_treasure(picture, "treasure")
}
fn world_with_treasure(picture: bool, treasure: &str) -> World {
    let world = World::game(ProjectType::ER, |r| {
        if picture {
            sb_render::register(r);
        }
        ed_map::register(r);
        scene::register(r);
    });
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    add(
        map.events_mut(),
        "Treasure",
        treasure,
        vec![("ItemLotID", Plain::I32(10_000_010)), ("TreasurePartName", Plain::String(ASSET.into()))],
    );
    add(map.parts_mut(), "Asset", ASSET, vec![("ModelName", Plain::String("AEG099_610".into()))]);
    map.rebuild_models(MAP);
    let folder = world.folder.0.join("game/map/mapstudio");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{MAP}.msb.dcx")), map.to_bytes().unwrap()).unwrap();
    world.set(json!({"Mcp_Allow_Edits":false}));
    world.open();
    world
}

#[test]
fn loading_fields_checks_query_history_and_vanilla_all_see_the_same_msb() {
    let w = world();
    let s = w.session();
    let target = json!({"map":MAP,"name":ASSET});
    assert!(s.tool("get_map_entity", target.clone()).1);
    assert_eq!(s.value("list_maps", json!({"filter":"M10_00"}))["maps"][0]["loaded"], false);
    assert_eq!(s.value("load_map", json!({"map":MAP.to_uppercase()}))["map"], MAP);
    assert_eq!(s.value("load_map", json!({"map":MAP}))["loaded"], true);
    let entities = s.value("list_map_entities", json!({"map":MAP,"kind":"parts","type":"asset","nameFilter":"aeg"}));
    assert_eq!(entities["entities"][0]["name"], ASSET);
    assert_eq!(entities["entities"][0]["model"], "AEG099_610");
    assert_eq!(s.value("select_map_entity", target.clone())["selected"], ASSET);
    let read = || s.value("get_map_entity", target.clone());
    let original = read();
    let edit =
        json!({"map":MAP,"name":ASSET,"values":{"position":"10, 1, 0","EntityID":"10001234","entitygroupids[2]":"56"}});
    assert!(s.tool("set_map_entity_fields", edit.clone()).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    for bad in [
        json!({"Position":"0,1,NaN"}),
        json!({"Position":"0,1,2","EntityGroupIDs[2000]":"3"}),
        json!({"EntityID":"4","entityid":"5"}),
    ] {
        assert!(s.tool("set_map_entity_fields", json!({"map":MAP,"name":ASSET,"values":bad})).1);
    }
    assert_eq!(read(), original);
    assert_eq!(s.value("set_map_entity_fields", edit.clone())["changed"], 3);
    assert_eq!(s.value("set_map_entity_fields", edit)["changed"], 0);
    let after = read();
    assert_eq!(after["fields"]["Position"], "10, 1, 0");
    assert_eq!(after["fields"]["EntityGroupIDs"][2], "56");
    let query = s.value(
        "query_maps",
        json!({"map":MAP,"category":"parts","field":"EntityID","comparison":"equals","value":"10001234","exact":true}),
    );
    assert_eq!(query["results"][0]["name"], ASSET);
    assert!(s.tool("query_maps", json!({"category":"unknown"})).1);
    assert!(s.value("run_checks", json!({"editor":"maps","file":MAP}))["issues"].is_array());
    let diff = json!({"editor":"maps","file":MAP,"item":ASSET});
    assert_eq!(s.value("compare_vanilla", diff.clone())["status"], "modified");
    assert_eq!(s.value("revert_to_vanilla", diff)["reverted"], true);
    assert_eq!(read(), original);
    s.value("undo", json!({"editor":"maps"}));
    assert_eq!(read(), after);
    s.value("undo", json!({"editor":"maps"}));
    assert_eq!(read(), original);
}

#[test]
fn vanilla_item_must_identify_one_live_or_removed_object_across_kinds() {
    let w = world_with_treasure(false, ASSET);
    let s = w.session();
    w.set(json!({"Mcp_Allow_Edits":true}));
    s.value("load_map", json!({"map":MAP}));
    let read = |kind: &str| s.value("get_map_entity", json!({"map":MAP,"kind":kind,"name":ASSET}));
    let part = read("parts");
    let event = read("events");
    s.value("set_map_entity_fields", json!({"map":MAP,"kind":"parts","name":ASSET,"values":{"Position":"1, 2, 3"}}));
    let moved = read("parts");
    assert_eq!(moved["fields"]["Position"], "1, 2, 3");
    let ambiguous = || {
        let args = json!({"editor":"maps","file":MAP,"item":ASSET.to_lowercase()});
        for tool in ["compare_vanilla", "revert_to_vanilla"] {
            let (message, failed) = s.tool(tool, args.clone());
            assert!(failed && message.to_lowercase().contains("ambiguous"), "{tool}: {message}");
        }
        assert_eq!(read("parts"), moved);
    };
    ambiguous();
    assert_eq!(read("events"), event);
    // A deleted event still competes with the live part for a restore by name.
    s.value("delete_map_entities", json!({"map":MAP,"kind":"events","names":[ASSET]}));
    ambiguous();
    assert!(s.tool("get_map_entity", json!({"map":MAP,"kind":"events","name":ASSET})).1);
    s.value("undo", json!({"editor":"maps"}));
    assert_eq!(read("events"), event);
    assert_eq!(read("parts"), moved);
    s.value("undo", json!({"editor":"maps"}));
    assert_eq!(read("parts"), part);
}

#[test]
fn revert_cannot_overwrite_an_edit_made_during_the_first_vanilla_read() {
    use ed_map::{
        actions, check_search,
        session::{EntityKind, MapSession, NewValue},
    };
    use sb_contract::{event::ViewChange, Event};
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    let w = world();
    let s = w.session();
    w.set(json!({"Mcp_Allow_Edits":true}));
    s.value("load_map", json!({"map":MAP}));
    s.value("set_map_entity_fields", json!({"map":MAP,"name":ASSET,"values":{"Position":"1, 2, 3"}}));

    // The first vanilla read publishes the refreshed lists after releasing
    // the project lock. Apply one editor action there, before MCP can revert.
    let host = Arc::downgrade(&w.host);
    let edited = AtomicBool::new(false);
    w.host.subscribe(Arc::new(move |event: &Event| {
        let Event::ViewChanged(view) = event else { return };
        if view.editor != "map" || view.change != ViewChange::Filter || edited.load(Ordering::Relaxed) {
            return;
        }
        let Some(host) = host.upgrade() else { return };
        host.edit_project(view.project, |p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            if !check_search::is_compared(p, map) {
                return Ok(());
            }
            let (object, _) = map.of_kind(EntityKind::Part).next().unwrap();
            let value =
                NewValue { object, path: "Position".parse()?, value: Plain::Vector3(sb_io::Vector3::new(4., 5., 6.)) };
            actions::set_fields(p, vec![value])?.unwrap().run(p)?;
            edited.store(true, Ordering::Relaxed);
            Ok(())
        })
        .unwrap();
    }));

    let args = json!({"editor":"maps","file":MAP,"item":ASSET});
    let (message, failed) = s.tool("revert_to_vanilla", args.clone());
    assert!(failed && message.to_lowercase().contains("changed"), "{message}");
    let position = || s.value("get_map_entity", json!({"map":MAP,"name":ASSET}))["fields"]["Position"].clone();
    assert_eq!(position(), "4, 5, 6");
    s.value("undo", json!({"editor":"maps"}));
    assert_eq!(position(), "1, 2, 3");
    assert_eq!(s.value("revert_to_vanilla", args)["reverted"], true);
}

#[test]
fn create_convert_copy_and_restore_keep_references_consistent() {
    let w = world();
    let s = w.session();
    let allowed = s.value("list_map_entity_types", json!({}));
    assert!(allowed["parts"].as_array().unwrap().contains(&json!("Enemy")));
    s.value("load_map", json!({"map":MAP}));
    w.set(json!({"Mcp_Allow_Edits":true}));
    let created = s
        .value("create_map_entity", json!({"map":MAP,"type":"enemy","kind":"part","model":"c2010","position":"2 3 4"}));
    assert_eq!(created["model"], "c2010");
    assert_eq!(created["kind"], "parts");
    let mut args = json!({"map":MAP,"name":created["name"]});
    let new = s.value("get_map_entity", args.clone());
    assert_eq!(new["fields"]["Position"], "2, 3, 4");
    let copy = s.value("duplicate_map_entity", args.clone());
    assert_ne!(copy["copies"][0], created["name"]);
    assert!(copy["copies"][0].is_string());
    args["type"] = "DummyEnemy".into();
    assert_eq!(s.value("change_map_entity_type", args)["from"], "Enemy");
    let mut remove = json!({"map":MAP,"names":[ASSET,ASSET]});
    assert!(s.tool("delete_map_entities", remove.clone()).1);
    remove["clearReferences"] = true.into();
    let deleted = s.value("delete_map_entities", remove);
    assert_eq!(deleted["deleted"], json!([ASSET]));
    assert_eq!(deleted["clearedReferences"], json!(["treasure.TreasurePartName"]));
    let which = json!({"editor":"maps","file":MAP,"item":ASSET});
    assert_eq!(s.value("compare_vanilla", which.clone())["status"], "removed");
    assert_eq!(s.value("revert_to_vanilla", which)["restored"], true);
    for _ in 0..2 {
        s.value("undo", json!({"editor":"maps"}));
    }
    let treasure = s.value("get_map_entity", json!({"map":MAP,"name":"treasure"}));
    assert_eq!(treasure["fields"]["TreasurePartName"], ASSET);
}

#[test]
fn capture_keeps_the_existing_map_camera_and_lease() {
    use sb_contract::TaskContext;
    use sb_io::Vector3;
    use sb_render::viewport_host::ViewportHandles;
    let w = world_for(true);
    if !editor::with_card(&w.host) {
        return;
    }
    let s = w.session();
    s.value("load_map", json!({"map":MAP}));
    let cx = TaskContext::detached(&w.host, Some(w.project()));
    let id = ed_map::scene::open_capture(&cx, 0).unwrap();
    ed_map::scene::synchronize(&cx, 0).unwrap();
    let handle = w.host.shared.get::<ViewportHandles>().get(id).unwrap();
    let user = handle.camera();
    let args = json!({"map":MAP,"width":160,"height":96,"position":"10, 20, 30","target":"0, 1, 0"});
    let reply = s.request("tools/call", json!({"name":"render_map","arguments":args}));
    let content = &reply["result"]["content"];
    assert_eq!(content[0]["mimeType"], "image/png", "{}", content[0]["text"]);
    let meta: Value = serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(meta["info"]["target"]["map"], MAP);
    assert_eq!(handle.camera(), user);

    // No connected canvas can publish a new frame here. The queued move
    // still applies before capture. Use the grid so no game asset is needed.
    w.host.shared.update::<sb_settings::Settings, _>(|s| s.map_editor.MapEditor_Grids.Primary.Display = true);
    let point = |pitch, orbit| {
        handle.move_camera(move |order| {
            order.camera.transform.position = Vector3::new(0., 12., 0.);
            order.camera.transform.set_euler(Vector3::new(pitch, 0., 0.));
        });
        let mut args = json!({"map":MAP,"width":160,"height":96,"hideHelpers":false});
        if orbit {
            args["yaw"] = 90.into();
        }
        let reply = s.request("tools/call", json!({"name":"render_map","arguments":args}));
        let image = &reply["result"]["content"][0];
        assert_eq!(image["mimeType"], "image/png", "{}", image["text"]);
        image["data"].as_str().unwrap().to_owned()
    };
    for orbit in [false, true] {
        let grid = point(1.1, orbit);
        let sky = point(-1.1, orbit);
        assert!(grid != sky, "render_map must use the queued camera even without a live frame (orbit={orbit})");
    }
    assert_eq!(handle.camera(), user);
    cx.edit(|p| {
        assert_eq!(sb_render::editor::lookup(p, "map", 0)?, id);
        sb_render::editor::release(p, id)
    })
    .unwrap();
}
