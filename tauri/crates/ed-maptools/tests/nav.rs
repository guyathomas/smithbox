//! Full command sequence, using the same multi-model fixtures as the navigation engine oracles.
#[path = "nav/legacy.rs"]
mod legacy;
mod support;
use ed_map::session::{unload_maps, UnsavedAnswer};
use ed_maptools::{capture, nav};
use sb_contract::{ProjectType, TaskContext};
use serde_json::{json, Value};
use std::{fs, path::Path};
use support::World;

const MAP: &str = "m10_01_00_00";

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/nav", nav::register);
}

fn files(root: &Path) {
    fs::write(root.join(format!("map/mapstudio/{MAP}.msb.dcx")), support::MSB).unwrap();
    let dir = root.join(format!("map/m10/{MAP}"));
    fs::create_dir_all(&dir).unwrap();
    for suffix in ["nva", "nvmhktbnd"] {
        let file = format!("{MAP}.{suffix}.dcx");
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-navmesh/tests/fixtures/maps/er/map/m10").join(MAP);
        fs::copy(fixture.join(&file), dir.join(file)).unwrap();
    }
}

fn world() -> World {
    let w = World::with_project(ProjectType::ER, |root| {
        files(root);
        let game = root.parent().unwrap().join("game");
        fs::create_dir_all(game.join("map/mapstudio")).unwrap();
        files(&game);
    });
    w.open(&[MAP]);
    let loaded = maps(&w);
    assert_eq!(loaded["game"], "Havok");
    assert!(loaded["selected"].is_null());
    assert_eq!(loaded["maps"][0]["available"], true);
    w.call("map/navigation/load", json!({"view":0,"map":loaded["maps"][0]["id"]}));
    w
}

fn page(w: &World) -> Value {
    w.call("map/navigation/page", json!({"view":0}))
}
fn maps(w: &World) -> Value {
    w.call("map/navigation/maps", json!({"view":0}))
}
fn act(w: &World, action: Value) -> Value {
    w.call("map/navigation/action", json!({"view":0,"version":maps(w)["version"],"action":action}));
    page(w)
}
fn refuses(w: &World, action: Value) {
    let before = maps(w);
    w.try_call("map/navigation/action", json!({"view":0,"version":before["version"],"action":action})).unwrap_err();
    assert_eq!(maps(w)["version"], before["version"]);
}
fn inspect(w: &World) -> Value {
    let before = page(w);
    let item = before["items"].as_array().unwrap().iter().find(|item| item["faces"].as_u64().unwrap() > 0).unwrap();
    act(w, json!({"kind":"Inspect","face":{"entry":item["entry"],"face":0},"frame":false}))
}

#[test]
fn page_display_selection_capture_and_release() {
    let w = world();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let first = page(&w);
    assert_eq!(first["name"], MAP);
    assert_eq!(first["display"]["shown"], false);
    assert_eq!(first["hasOSet"], true);
    assert!(first["summary"]["nFaces"].as_u64().unwrap() > 0);
    assert_eq!(first["items"].as_array().unwrap().len() as u64, first["summary"]["entries"]);
    let checked = inspect(&w);
    assert!(checked["inspector"]["corners"].as_array().unwrap().len() >= 3);
    assert!(checked["inspector"]["edges"].as_array().unwrap().len() >= 3);
    let mut display = checked["display"].clone();
    display["mode"] = "Paint".into();
    display["opacity"] = 90.into();
    let shown = act(&w, json!({"kind":"Display","display":display}));
    assert_eq!(shown["display"], display);
    assert_eq!(maps(&w)["overlay"], true);
    assert_eq!(cx.read(|p| Ok(capture::current(p, 0))).unwrap(), Some("navigation"));
    display["opacity"] = 101.into();
    refuses(&w, json!({"kind":"Display","display":display}));
    cx.edit(|p| {
        capture::take(p, 0, "another", |_, _| {});
        Ok(())
    })
    .unwrap();
    assert_eq!(page(&w)["display"]["mode"], "Off");
    w.call("map/navigation/hide", json!({"view":0}));
    assert_eq!(cx.read(|p| Ok(capture::current(p, 0))).unwrap(), Some("another"));
    assert!(page(&w).is_null());
    w.call("map/navigation/show", json!({"view":0,"shown":true}));
    assert_eq!(maps(&w)["overlay"], true);
    unload_maps(&cx, &[MAP.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
    assert!(page(&w).is_null());
    assert_eq!(maps(&w)["overlay"], false);
}

#[test]
fn the_viewport_retains_the_overlay_but_the_hidden_panel_cannot_capture_clicks() {
    let w = world();
    let selected = inspect(&w);
    let mut display = selected["display"].clone();
    display["only"] = selected["selected"].clone();
    display["mode"] = "Pick".into();
    display["opacity"] = 73.into();
    let active = act(&w, json!({"kind":"Display","display":display}));
    assert!(active["inspector"].is_object() && active["display"]["only"].is_number());
    let no_model = act(&w, json!({"kind":"ClearModel"}));
    assert!(no_model["selected"].is_null() && no_model["display"]["only"].is_null());
    assert_eq!(no_model["inspector"], active["inspector"]);
    let no_face = act(&w, json!({"kind":"ClearFace"}));
    assert!(no_face["inspector"].is_null());
    let cx = TaskContext::detached(&w.host, Some(w.id));
    assert_eq!(cx.read(|p| Ok(capture::current(p, 0))).unwrap(), Some("navigation"));
    w.call("map/navigation/leave", json!({"view":0}));
    assert_eq!(maps(&w)["overlay"], true);
    assert_eq!(page(&w)["display"]["mode"], "Off");
    assert_eq!(cx.read(|p| Ok(capture::current(p, 0))).unwrap(), None);
    w.try_call("map/navigation/action", json!({"view":0, "version":no_face["version"], "action":{"kind":"ClearFace"}}))
        .unwrap_err();
    w.call("map/navigation/show", json!({"view":0,"shown":false}));
    assert_eq!(maps(&w)["overlay"], false);
    w.call("map/navigation/leave", json!({"view":0}));
    assert_eq!(maps(&w)["selected"], selected["map"]);
    w.call("map/navigation/show", json!({"view":0,"shown":true}));
    assert_eq!(maps(&w)["overlay"], true);
    assert_eq!(page(&w)["display"]["opacity"], 73);
    assert_eq!(cx.read(|p| Ok(capture::current(p, 0))).unwrap(), None);
}

#[test]
fn painting_is_one_undo_step_and_rejects_invalid_or_stale_indices() {
    let w = world();
    let checked = act(&w, json!({"kind":"Check"}));
    assert_eq!(checked["report"]["stale"], false);
    assert!(checked["report"]["baselineError"].is_null());
    assert_eq!(checked["report"]["errors"], 0);
    let picked = inspect(&w);
    let original = picked["inspector"]["data"].as_u64().unwrap();
    let face = &picked["inspector"]["pick"]["face"];
    let edited = original ^ 0x80000000;
    let action = json!({"kind":"Paint","faces":[face,face],"op":"Set","value":edited});
    let result = act(&w, action.clone());
    assert_eq!(result["inspector"]["data"], edited);
    assert_eq!(result["report"]["stale"], true);
    let stale = json!({"view":0,"version":picked["version"],"action":action});
    w.try_call("map/navigation/action", stale).unwrap_err();
    refuses(&w, json!({"kind":"Paint","faces":[face,{"entry":0,"face":10000000}],"op":"Set","value":5}));
    refuses(&w, json!({"kind":"Inspect","face":{"entry":10000000,"face":0},"frame":false}));
    refuses(&w, json!({"kind":"Edge","index":10000000,"blocked":true,"value":null}));
    assert_eq!(page(&w)["inspector"]["data"], edited);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(maps(&w)["stale"], true);
    refuses(&w, action);
    w.call("map/navigation/load", json!({"view":0,"map":picked["map"]}));
    assert_eq!(maps(&w)["stale"], false);
    assert_eq!(page(&w)["inspector"]["data"], original);
    w.call("edit/redo", json!({"editor":"map","view":0}));
    w.call("map/navigation/load", json!({"view":0,"map":picked["map"]}));
    assert_eq!(page(&w)["inspector"]["data"], edited);
}

#[test]
fn gate_pairs_costs_and_stitch_previews_guard_their_exact_selection() {
    let w = world();
    let checked = act(&w, json!({"kind":"Check"}));
    let issue = checked["report"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .position(|i| i["entry"] == 15 && i["gate"] == 0)
        .expect("fixture's broken gate");
    let shown = act(&w, json!({"kind":"GoTo","issue":issue}));
    assert_eq!(shown["gates"]["selection"], json!({"entry":15,"gate":0}));
    assert!(shown["message"].as_str().unwrap().contains("gate 0"));
    let first = act(&w, json!({"kind":"Inspect","face":{"entry":15,"face":0},"frame":false}));
    assert_eq!(first["display"]["oSet"], true);
    let gate = |edit| json!({"kind":"Gate","edit":edit});
    let choose = |entry, index| gate(json!({"kind":"Choose","selection":{"entry":entry,"gate":index}}));
    let selected = act(&w, choose(15, 0));
    // This fixture's original gate has no reciprocal partner. A newly added pair must have one.
    assert_eq!(selected["gates"]["rows"][0]["status"], "Broken");
    assert_eq!(selected["gates"]["neighbours"], json!([14]));
    let old = selected["gates"]["rows"].as_array().unwrap().len();
    refuses(&w, choose(15, 9999));
    refuses(&w, choose(0, 0));
    refuses(&w, gate(json!({"kind":"Add","target":15})));
    let added = act(&w, gate(json!({"kind":"Add","target":14})));
    assert_eq!(added["gates"]["rows"].as_array().unwrap().len(), old + 1);
    assert_eq!(added["gates"]["rows"][old]["status"], "Paired");
    assert_eq!(added["gates"]["rows"][old]["target"], 14);
    let cost = |n: Value| gate(json!({"kind":"Cost","a":0,"b":old,"metres":n}));
    refuses(&w, cost(json!(-1)));
    let distance = act(&w, cost(json!(7.83)));
    let rows = &distance["gates"]["rows"];
    assert_eq!(rows[0]["costs"][old], rows[old]["costs"][0]);
    assert!((rows[0]["costs"][old].as_f64().unwrap() - 7.83).abs() < 0.00001);
    let unreachable = act(&w, cost(Value::Null));
    assert!(unreachable["gates"]["rows"][0]["costs"][old].is_null());
    act(&w, choose(15, old as u64));
    let moved = act(&w, gate(json!({"kind":"Move","position":[17.428,2.665,7.267]})));
    let paired = &moved["gates"]["rows"][old];
    let other = act(&w, choose(14, paired["partner"].as_u64().unwrap()));
    let partner = &other["gates"]["rows"][paired["partner"].as_u64().unwrap() as usize];
    assert_eq!(paired["position"], partner["position"]);
    assert_eq!(partner["partner"], old);
    act(&w, choose(15, 0));
    let removed = act(&w, gate(json!({"kind":"Remove","gate":old})));
    assert_eq!(removed["gates"]["rows"].as_array().unwrap().len(), old);
    refuses(&w, gate(json!({"kind":"Remove","gate":old})));
    act(&w, gate(json!({"kind":"Recompute"})));
    act(&w, gate(json!({"kind":"Rebuild","all":false,"join":5})));
    let search = json!({"scope":"All","neighbours":false,"createNvcs":false,"openOnly":true,"separation":0.2,"step":0.8,"overlap":0.05});
    let found = act(&w, json!({"kind":"FindStitch","search":search}));
    assert!(found["stitch"]["checked"].as_u64().unwrap() > 0);
    let apply = |search: Value| json!({"kind":"ApplyStitch","apply":{"search":search,"removeBroken":true,"addNew":true,"updateGates":true,"join":5}});
    let mut altered = search.clone();
    altered["step"] = json!(0.3);
    refuses(&w, apply(altered));
    let mut display = found["display"].clone();
    display["oSet"] = false.into();
    act(&w, json!({"kind":"Display","display":display}));
    refuses(&w, apply(search));
}

#[test]
fn links_and_model_slots_keep_the_two_havok_sets_together() {
    let w = world();
    let source = inspect(&w);
    let mut display = source["display"].clone();
    display["mode"] = "Links".into();
    display["link"]["both"] = true.into();
    act(&w, json!({"kind":"Display","display":display}));
    let first = source["inspector"]["pick"].clone();
    let second = act(&w, json!({"kind":"Inspect","face":{"entry":0,"face":1},"frame":false}));
    let second = &second["inspector"]["pick"];
    let users = |p: &Value| {
        p["inspector"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["user"] == true)
            .map(|e| e["index"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    let old = users(&source);
    let pending = act(&w, json!({"kind":"Pick","hit":first}));
    assert_eq!(pending["linkStart"], first);
    let added = act(&w, json!({"kind":"Pick","hit":second}));
    let now = users(&added);
    assert_eq!(now.len(), old.len() + 1);
    assert!(added["linkStart"].is_null());
    let removed = act(&w, json!({"kind":"RemoveLink","index":now.last()}));
    assert_eq!(users(&removed).len(), old.len());
    let duplicate = |slot: usize| json!({"kind":"Model","edit":{"kind":"Duplicate","n":3,"target":{"kind":"Slot","n":slot},"offset":[-1,1,2]}});
    refuses(&w, duplicate(3));
    let copied = act(&w, duplicate(6));
    for i in [0usize, 10] {
        assert_eq!(copied["items"][i + 6]["faces"], copied["items"][i + 3]["faces"]);
        assert_eq!(copied["items"][i + 6]["nameId"], source["items"][i + 6]["nameId"]);
        assert_eq!(copied["items"][i + 6]["binderId"], source["items"][i + 6]["binderId"]);
    }
    let empty = act(&w, json!({"kind":"Model","edit":{"kind":"Remove","n":6}}));
    assert_eq!(empty["items"][6]["faces"], 0);
    assert_eq!(empty["items"][16]["faces"], 0);
}

fn editing(w: &World, mode: &str) -> Value {
    let mut display = page(w)["display"].clone();
    display["mode"] = mode.into();
    display["shown"] = true.into();
    act(w, json!({"kind":"Display","display":display}))
}

#[test]
fn brush_previews_survive_switching_tools_and_commit_or_discard_as_a_unit() {
    let w = world();
    let selected = inspect(&w);
    let old = &selected["inspector"];
    let hit = &old["pick"];
    let stroke = json!({"kind":"Brush","stroke":{"samples":[hit,hit],"offsets":[]}});
    refuses(&w, stroke.clone());
    let active = editing(&w, "Brush");
    let mut display = active["display"].clone();
    display["brush"]["radius"] = (-1).into();
    refuses(&w, json!({"kind":"Display","display":display}));
    let staged = act(&w, stroke.clone());
    assert!(!staged["pending"].as_array().unwrap().is_empty());
    assert!(!maps(&w)["stale"].as_bool().unwrap());
    let faces = editing(&w, "FaceRemove");
    let delete = json!({"kind":"Topology","edit":{"kind":"Remove","face":hit["face"]}});
    refuses(&w, delete);
    assert_eq!(faces["pending"], staged["pending"]);
    w.call("map/navigation/hide", json!({"view":0}));
    let pending = || {
        let list = maps(&w);
        list["maps"].as_array().unwrap().iter().find(|m| m["id"] == selected["map"]).unwrap()["pending"].clone()
    };
    assert_eq!(pending(), true);
    w.call("map/navigation/load", json!({"view":0,"map":selected["map"]}));
    assert_eq!(page(&w)["pending"], staged["pending"]);
    act(&w, json!({"kind":"DiscardBrush"}));
    assert_eq!(pending(), false);
    assert_eq!(inspect(&w)["inspector"]["corners"], old["corners"]);
    editing(&w, "Brush");
    act(&w, stroke);
    let committed = act(&w, json!({"kind":"CommitBrush"}));
    assert_eq!(committed["pending"], json!([]));
    assert_eq!(pending(), false);
    let corners = inspect(&w)["inspector"]["corners"].clone();
    assert_ne!(corners, old["corners"]);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    w.call("map/navigation/load", json!({"view":0,"map":selected["map"]}));
    assert_eq!(inspect(&w)["inspector"]["corners"], old["corners"]);
    let mut display = editing(&w, "Brush")["display"].clone();
    display["brush"]["mode"] = "Drag".into();
    act(&w, json!({"kind":"Display","display":display}));
    let drag = |y: i32| json!({"kind":"Brush","stroke":{"samples":[hit],"offsets":[[0.01,y,-0.01]]}});
    refuses(&w, drag(1));
    assert_eq!(page(&w)["pending"], json!([]));
    assert_ne!(act(&w, drag(0))["pending"], json!([]));
    act(&w, json!({"kind":"DiscardBrush"}));
}

#[test]
fn face_corners_are_staged_until_a_valid_third_pick_and_removal_is_undoable() {
    let w = world();
    let source = editing(&w, "FaceAdd");
    let count = source["items"][0]["faces"].as_u64().unwrap();
    let place = |x: i32, z: i32| {
        json!({"kind":"Topology","edit":{"kind":"Place","entry":0,
        "corner":{"vertex":null,"position":[x,0,z]}}})
    };
    let first = act(&w, place(100, 100));
    assert_eq!(first["triangle"]["corners"].as_array().unwrap().len(), 1);
    act(&w, place(100, 101));
    refuses(&w, place(100, 102));
    assert_eq!(page(&w)["triangle"]["corners"].as_array().unwrap().len(), 2);
    act(&w, json!({"kind":"Topology","edit":{"kind":"Back"}}));
    act(&w, place(100, 101));
    let added = act(&w, place(101, 100));
    assert!(added["triangle"].is_null());
    assert_eq!(added["items"][0]["faces"], count + 1);
    editing(&w, "FaceRemove");
    let remove = |face: u64| json!({"kind":"Topology","edit":{"kind":"Remove","face":{"entry":0,"face":face}}});
    refuses(&w, remove(count + 1));
    let removed = act(&w, remove(count));
    assert_eq!(removed["items"][0]["faces"], count);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    w.call("map/navigation/load", json!({"view":0,"map":source["map"]}));
    assert_eq!(page(&w)["items"][0]["faces"], count + 1);
}
