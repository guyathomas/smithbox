use super::*;
use sb_containers::{write_file, BinderFile, Bnd3, DcxType};
use sb_fields::{ObjectValue, Value as Field};
use sb_io::{SoulsFile, Vector3};
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_nav::{mcp::Room, Mcg, Mcp, Ngp};
use sb_navmesh::{nav_model::packed_map_id, nav_ngp as ngp, nav_nvm as nvm};

fn insert(list: &mut dyn MsbParam, kind: &str, fields: &[(&str, Field)]) {
    let index = list.kinds().iter().position(|k| k.name == kind).unwrap();
    let mut item = ObjectValue::new(list.describe_kind(index).unwrap());
    for (field, value) in fields {
        sb_fields::set(&mut item, field, value.clone()).unwrap();
    }
    list.insert(list.len(), &item).unwrap();
}
fn write(root: &Path, path: &str, bytes: Vec<u8>) {
    let path = root.join(path.trim_start_matches('/'));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
fn polygons() -> Vec<Vec<Vector3>> {
    vec![vec![Vector3::ZERO, Vector3::UNIT_Z * 10., Vector3::new(10., 0., 10.), Vector3::UNIT_X * 10.]]
}
fn files(root: &Path, game: ProjectType) {
    let mut msb = MapFile::new(game).unwrap();
    let mut part = vec![
        ("Name", "room".into()),
        ("ModelName", if game == ProjectType::DS2S { "n10_0000" } else { "n0000B1" }.into()),
    ];
    if game == ProjectType::DS2S {
        part.push(("NavmeshGroup0", 32i32.into()));
        insert(
            msb.events_mut(),
            "MapOffset",
            &[("Name", "offset".into()), ("Translation", Vector3::new(5., 0., -30.).into())],
        );
    }
    insert(msb.parts_mut(), "Navmesh", &part);
    msb.rebuild_models(MAP);
    let uid = packed_map_id(MAP).unwrap();
    if game == ProjectType::DS2S {
        write(root, &format!("map/{MAP}/{MAP}.msb"), msb.to_bytes().unwrap());
        let mesh = ngp::from_polygons(&polygons(), 0).unwrap();
        let file = ngp::with_mesh_added(&Ngp { map_id: uid, ..Default::default() }, mesh).unwrap();
        write(root, &format!("map/{MAP}/{MAP}.ngp"), file.to_bytes().unwrap());
    } else {
        let profile = nvm::Profile::Ds1r;
        write(root, &format!("map/mapstudio/{MAP}.msb"), msb.to_bytes().unwrap());
        let file = nvm::from_polygons(&polygons(), false, 0.5).unwrap();
        let mut b = Bnd3::default();
        b.files.push(BinderFile::new(Default::default(), 0, Some("n0000B1A10.nvm".into()), file.to_bytes().unwrap()));
        write(root, &profile.binder_path(MAP), write_file(&b, DcxType::DcxDflt10000_24_9).unwrap());
        let mcp = Mcp {
            rooms: vec![Room {
                map_id: uid,
                bounding_box_min: Vector3::new(-1., -1., -1.),
                bounding_box_max: Vector3::new(11., 1., 11.),
                ..Default::default()
            }],
            ..Default::default()
        };
        write(root, &profile.mcp_path(MAP), mcp.to_bytes().unwrap());
        write(root, &profile.mcg_path(MAP), Mcg::default().to_bytes().unwrap());
    }
}
fn world(game: ProjectType) -> World {
    let w = World::with_project(game, |root| {
        fs::remove_dir_all(root.join("map/mapstudio")).unwrap();
        files(root, game);
        files(&root.parent().unwrap().join("game"), game);
    });
    TaskContext::detached(&w.host, Some(w.id))
        .edit(|p| {
            p.parts.insert(ed_param::bank::ParamBanks::default());
            Ok(())
        })
        .unwrap();
    w.open(&[MAP]);
    let loaded = maps(&w);
    assert_eq!(loaded["maps"][0]["available"], true, "{loaded}");
    w.call("map/navigation/load", json!({"view":0,"map":loaded["maps"][0]["id"]}));
    w
}
fn edit(w: &World, action: Value) -> Value {
    act(w, json!({"kind":"Nvm","edit":action}))
}
fn undo(w: &World, redo: bool) -> Value {
    let map = maps(w)["selected"].clone();
    w.call(if redo { "edit/redo" } else { "edit/undo" }, json!({"editor":"map","view":0}));
    w.call("map/navigation/load", json!({"view":0,"map":map}));
    page(w)
}
#[test]
fn entities_gates_room_and_route_graph_change_together() {
    let w = world(ProjectType::DS1R);
    let before = inspect(&w);
    assert_eq!(before["game"], "Nvm");
    assert_eq!(before["nvm"]["room"]["index"], 0);
    let added = edit(&w, json!({"kind":"AddEntity","id":1060001}));
    assert_eq!(added["nvm"]["entities"], json!([[1060001, 1]]));
    let mut display = added["display"].clone();
    display["shown"] = true.into();
    display["mode"] = "Entity".into();
    act(&w, json!({"kind":"Display","display":display}));
    let other = json!({"face":{"entry":0,"face":1},"point":[6.,0.,4.]});
    let result = act(&w, json!({"kind":"Pick","hit":other}));
    assert_eq!(result["nvm"]["entities"], json!([[1060001, 2]]));
    edit(&w, json!({"kind":"Membership","remove":true}));
    let result = act(&w, json!({"kind":"Pick","hit":other}));
    assert_eq!(result["nvm"]["entities"], json!([[1060001, 1]]));
    edit(&w, json!({"kind":"SetEntity","id":2}));
    let result = edit(&w, json!({"kind":"DeleteEntity"}));
    assert_eq!(result["nvm"]["entities"], json!([]));
    assert_eq!(result["display"]["mode"], "Off");
    assert_eq!(edit(&w, json!({"kind":"AddNode"}))["nvm"]["node"]["index"], 0);
    act(&w, json!({"kind":"Pick","hit":other}));
    edit(&w, json!({"kind":"AddNode"}));
    let edge = edit(&w, json!({"kind":"Connect","node":0}));
    assert_eq!(edge["nvm"]["node"]["edges"][0]["other"], 0);
    let edge = edit(&w, json!({"kind":"Cost","edge":0,"cost":32.5}));
    assert_eq!(edge["nvm"]["node"]["edges"][0]["cost"], 32.5);
    refuses(&w, json!({"kind":"Nvm","edit":{"kind":"Cost","edge":500,"cost":1.}}));
    edit(&w, json!({"kind":"MoveNode","position":[1.,2.,3.]}));
    assert_eq!(edit(&w, json!({"kind":"DeleteNode"}))["summary"]["edges"], 0);
    assert_eq!(undo(&w, false)["summary"]["edges"], 1);
    edit(&w, json!({"kind":"Node","node":0,"frame":false}));
    edit(&w, json!({"kind":"Highlight","edge":0}));
    let cleared = act(&w, json!({"kind":"ClearNode"}));
    assert!(cleared["nvm"]["node"].is_null() && cleared["nvm"]["edge"].is_null());
    assert_eq!(cleared["summary"]["edges"], 1);
}
#[test]
fn legacy_model_and_part_undo_and_redo_as_a_single_action() {
    for game in [ProjectType::DS1R, ProjectType::DS2S] {
        let w = world(game);
        let before = page(&w);
        assert_eq!(before["items"].as_array().unwrap().len(), 1);
        let command =
            json!({"kind":"LegacyModel","edit":{"kind":"Duplicate","entry":0,"offset":[10.,0.,0.],"tolerance":0.05}});
        let after = act(&w, command);
        assert_eq!(after["items"].as_array().unwrap().len(), 2);
        assert_eq!(after["selected"], 1);
        assert_eq!(after["summary"]["models"], 2);
        assert_ne!(after["items"][0]["object"], after["items"][1]["object"]);
        if game == ProjectType::DS1R {
            assert_eq!(after["summary"]["mcpRooms"], 2);
            assert_eq!(after["summary"]["files"], 2);
        } else {
            assert_eq!(after["summary"]["gates"], 1);
            let selected = act(&w, json!({"kind":"Ngp","edit":{"kind":"Gate","gate":0,"frame":false}}));
            assert_eq!(selected["ngp"]["selected"], 0);
            assert_eq!(selected["ngp"]["gates"][0]["a"], 0);
            assert_eq!(selected["ngp"]["gates"][0]["b"], 1);
            refuses(&w, json!({"kind":"Ngp","edit":{"kind":"Gate","gate":100,"frame":true}}));
        }
        let old = undo(&w, false);
        assert_eq!(old["summary"], before["summary"]);
        let new = undo(&w, true);
        assert_eq!(new["summary"], after["summary"]);
        refuses(&w, json!({"kind":"LegacyModel","edit":{"kind":"Remove","entry":400}}));
        let removed = act(&w, json!({"kind":"LegacyModel","edit":{"kind":"Remove","entry":0}}));
        assert_eq!(removed["summary"]["models"], 1);
        assert_eq!(removed["items"][0]["label"], after["items"][1]["label"]);
        assert_eq!(undo(&w, false)["summary"], new["summary"]);
    }
}

#[test]
fn ngp_facing_flags_rebuild_filters_and_stale_strip_sources() {
    let w = world(ProjectType::DS2S);
    let before = inspect(&w);
    let face = &before["inspector"]["pick"]["face"];
    let painted = act(&w, json!({"kind":"Paint","op":"Type","value":64,"faces":[face]}));
    assert_eq!(painted["inspector"]["data"].as_u64().unwrap() & 0x78, 64);
    let reset = undo(&w, false);
    assert_eq!(reset["summary"], before["summary"]);
    inspect(&w);
    let rebuilt = act(&w, json!({"kind":"Ngp","edit":{"kind":"Rebuild","picked":true}}));
    assert_eq!(rebuilt["summary"]["models"], 1);
    let steep = act(&w, json!({"kind":"Ngp","edit":{"kind":"Steep","picked":false,"slope":50.}}));
    assert_eq!(steep["summary"], rebuilt["summary"]);
    refuses(&w, json!({"kind":"Ngp","edit":{"kind":"Ladders","selection":[u32::MAX]}}));
    refuses(&w, json!({"kind":"Ngp","edit":{"kind":"Under","margin":0.1,"selection":[u32::MAX]}}));
    refuses(&w, json!({"kind":"Ngp","edit":{"kind":"Drop","run":2.5,"highest":100.}}));
}
