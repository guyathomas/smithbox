use super::*;
use sb_assets::flver::{
    flver2::{Flver2, Material, Texture},
    Dummy, Node,
};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4};
use sb_io::SoulsFile;

fn world() -> World {
    world_for(false)
}
fn world_for(picture: bool) -> World {
    world_with_files(picture, &["chr/c1000.chrbnd.dcx"])
}
fn world_with_files(picture: bool, paths: &[&str]) -> World {
    let w = World::game(ProjectType::ER, |r| {
        if picture {
            sb_render::register(r);
            ed_preview::register(r);
        }
        ed_model::register(r);
        scene::register(r);
    });
    let texture = Texture { param_name: "g_Diffuse".into(), path: "cloth.tif".into(), ..Default::default() };
    let material =
        Material { name: "Cloth".into(), mtd: "Cloth.matxml".into(), textures: vec![texture], ..Default::default() };
    let mut model = Flver2 {
        dummies: vec![Dummy { reference_id: 77, ..Default::default() }],
        materials: vec![material],
        nodes: vec![Node { name: "Root".into(), ..Default::default() }],
        ..Default::default()
    };
    if picture {
        triangle(&mut model);
    }
    let name = r"N:\GR\data\INTERROOT_win64\chr\c1000\c1000.flver";
    let file = BinderFile::new(FileFlags::FLAG1, 200, Some(name.to_owned()), model.to_bytes().unwrap());
    let binder = Bnd4 { files: vec![file], version: "07D7R6".to_owned(), ..Default::default() };
    let bytes = binder.to_bytes().unwrap();
    for path in paths {
        // The game dictionary knows c1000. Custom map pieces are discovered
        // by the project scan, which only walks the mod directory.
        let root = if path.starts_with("map/") { "project" } else { "game" };
        let file = w.folder.0.join(root).join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, &bytes).unwrap();
    }
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    w
}

#[test]
fn model_reads_do_not_load_and_an_edit_uses_one_history_step() {
    let w = world();
    let s = w.session();
    let files = s.value("list_models", json!({"filter":"1000","kind":"chr"}));
    assert_eq!(files["files"][0]["file"], "c1000");
    let file = json!({"file":"C1000"});
    let models = s.value("list_models", file.clone());
    assert_eq!(models["models"][0]["model"], "c1000");
    let model = || s.value("get_model", file.clone());
    assert_eq!(model()["counts"]["nodes"], 1);
    assert_eq!(model()["materials"][0]["textures"][0], "g_Diffuse: cloth.tif");
    assert_eq!(model()["loaded"], Value::Null);
    assert!(s.value("check_model", file.clone())["issues"].is_array());
    let part = json!({"file":"c1000","part":"material","index":0});
    let props = || s.value("get_model", part.clone())["properties"].clone();
    let original = props();
    assert_eq!(original["Name"], "Cloth");
    assert_eq!(original["Textures"][0]["Path"], "cloth.tif");
    let mut request = part.clone();
    // The write tool requires the model argument. An empty name selects the first model.
    request["model"] = json!("");
    request["values"] = json!({"Name":"Cape","Textures[0].Path":"cape.tif"});
    let (message, denied) = s.tool("set_model_properties", request.clone());
    assert!(denied && message.contains("Edits are turned off in Smithbox"), "{message}");
    assert_eq!(s.value("select_model", file.clone())["selected"], "c1000 / c1000");
    w.set(json!({"Mcp_Allow_Edits":true}));
    let (message, failed) = s.tool(
        "set_model_properties",
        json!({"file":"c1000","model":"","part":"node","index":0,"values":{"Name":"Renamed","ParentIndex":"0"}}),
    );
    assert!(failed && message.contains("cannot have parent"), "{message}");
    let node = s.value("get_model", json!({"file":"c1000","part":"node","index":0}));
    assert_eq!(node["properties"]["Name"], "Root");
    assert_eq!(model()["modified"], Value::Null);
    let mut bad = request.clone();
    bad["values"]["Textures[1].Path"] = "missing".into();
    assert!(s.tool("set_model_properties", bad).1);
    assert_eq!(props(), original);
    let reply = s.value("set_model_properties", request.clone());
    assert_eq!(reply["changed"], 2);
    assert!(reply["changes"][0]["property"].is_string());
    assert_eq!(s.value("set_model_properties", request)["changed"], 0);
    assert_eq!(model()["modified"], true);
    assert_eq!(props()["Textures"][0]["Path"], "cape.tif");
    s.value("undo", json!({"editor":"models"}));
    assert_eq!(props(), original);
    // Model documents follow the editor’s AnyEdit rule even after undo.
    assert_eq!(model()["modified"], true);
}

#[test]
fn same_named_map_pieces_must_be_selected_and_edited_by_path() {
    let first = "map/m10/m10_00_00_00/m0001_0000.mapbnd.dcx";
    let second = "map/m11/m11_00_00_00/m0001_0000.mapbnd.dcx";
    let w = world_with_files(false, &[first, second]);
    let s = w.session();
    w.set(json!({"Mcp_Allow_Edits":true}));
    let files = || s.value("list_models", json!({"kind":"map","filter":"m0001_0000"}));
    let listed = files();
    let entries = listed["files"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    let path = |map: &str| {
        let entry = entries.iter().find(|e| e["map"] == map).unwrap();
        assert_eq!(entry["file"], "m0001_0000");
        entry["path"].as_str().unwrap()
    };
    let a = path("m10_00_00_00");
    let b = path("m11_00_00_00");
    assert_eq!((a, b), (first, second));

    let edit = |file: &str| json!({"file":file,"model":"","part":"material","index":0,"values":{"Name":"Cape"}});
    for (tool, args) in [("select_model", json!({"file":"M0001_0000"})), ("set_model_properties", edit("m0001_0000"))] {
        let (message, failed) = s.tool(tool, args);
        assert!(failed && message.to_lowercase().contains("ambiguous"), "{tool}: {message}");
    }
    assert_eq!(files(), listed);
    let model = |file: &str| s.value("get_model", json!({"file":file}));
    let material = |file: &str| s.value("get_model", json!({"file":file,"part":"material","index":0}));
    assert_eq!(model(a)["loaded"], Value::Null);
    assert_eq!(model(b)["loaded"], Value::Null);
    s.value("select_model", json!({"file":b}));
    assert_eq!(model(a)["loaded"], Value::Null);
    assert_eq!(model(b)["loaded"], true);
    assert_eq!(s.value("set_model_properties", edit(b))["changed"], 1);
    assert_eq!(material(a)["properties"]["Name"], "Cloth");
    assert_eq!(material(b)["properties"]["Name"], "Cape");
    s.value("undo", json!({"editor":"models"}));
    assert_eq!(material(b)["properties"]["Name"], "Cloth");
}

#[test]
fn a_cancelled_load_never_publishes_a_new_selection() {
    use ed_model::model_core::{show_model_while, ModelBank, ModelViews};
    use sb_contract::{AppError, TaskContext};
    let w = world();
    let cx = TaskContext::detached(&w.host, Some(w.project()));
    let (view, file) = cx
        .read(|p| {
            let container = p.parts.get::<ModelBank>()?.containers().find(|m| m.name == "c1000").unwrap().id;
            Ok((p.parts.get::<ModelViews>()?.active(), container))
        })
        .unwrap();
    let before_read = std::cell::Cell::new(true);
    let cancelled = show_model_while(&cx, view, file, "c1000", |_| {
        if before_read.replace(false) {
            Ok(())
        } else {
            Err(AppError::cancelled())
        }
    });
    assert!(cancelled.is_err());
    assert!(!before_read.get());
    cx.read(|p| {
        let slot = p.parts.get::<ModelViews>()?.get(view)?;
        assert!(slot.loading().is_none() && slot.model().is_none());
        Ok(())
    })
    .unwrap();
}

fn triangle(model: &mut Flver2) {
    use sb_assets::flver::{
        flver2::{FaceSet, Mesh, VertexBuffer},
        BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Vertex,
    };
    use sb_io::Vector3;
    model.buffer_layouts.push(BufferLayout(vec![
        LayoutMember { r#type: LayoutType::Float3, semantic: LayoutSemantic::Position, ..Default::default() },
        LayoutMember { r#type: LayoutType::UByte4, semantic: LayoutSemantic::Normal, ..Default::default() },
    ]));
    let make =
        |x, y| Vertex { position: Vector3::new(x, y, 0.), normal: Vector3::UNIT_Z, normal_w: 0, ..Default::default() };
    model.meshes.push(Mesh {
        node_index: 0,
        bone_indices: vec![0],
        face_sets: vec![FaceSet { indices: vec![0, 1, 2, 2, 1, 0], ..Default::default() }],
        vertex_buffers: vec![VertexBuffer { layout_index: 0, ..Default::default() }],
        vertices: vec![make(-1., -1.), make(1., -1.), make(0., 1.)],
        ..Default::default()
    });
}

#[test]
fn disconnected_model_capture_returns_a_png_and_always_releases_its_lease() {
    let w = world_for(true);
    if !editor::with_card(&w.host) {
        return;
    }
    let s = w.session();
    let clean = || {
        w.host
            .read_project(w.project(), |p| {
                assert!(sb_render::editor::lookup(p, "model", 0).is_err());
                Ok(())
            })
            .unwrap();
    };
    clean();
    let reply=s.request("tools/call",json!({"name":"render_model","arguments":{"file":"c1000","width":160,"height":96,"maxSide":80,"yaw":45,"pitch":0}}));
    let content = &reply["result"]["content"];
    assert_eq!(content[0]["mimeType"], "image/png", "{}", content[0]["text"]);
    let bytes = super::super::support::from_base64(content[0]["data"].as_str().unwrap());
    assert!(bytes.starts_with(b"\x89PNG"));
    let info: Value = serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(info["info"]["target"]["model"], "c1000");
    assert_eq!(info["width"], 80);
    assert_eq!(info["height"], 48);
    assert_eq!(info["sourceWidth"], 160);
    assert_eq!(info["sourceHeight"], 96);
    clean();
}
