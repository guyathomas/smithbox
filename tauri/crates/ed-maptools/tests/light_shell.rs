//! Exercise the editor bank, map history and the renderer-facing files.
mod support;
#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/light-shell", ed_maptools::light_shell::register);
}

use ed_map::session::MapSession;
use sb_assets::{Flver2, Tpf};
use sb_containers::{binder::FileFlags, read_file, BinderFile, Bnd4, Bxf4};
use sb_contract::{DocId, ProjectType, TaskContext};
use sb_io::{SoulsFile, Vector3};
use sb_msb::{
    ds3::{models::Model, parts::Part, MapFile},
    Entry,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
use support::{World, MAP};

const SHELL: &[u8] = include_bytes!("fixtures/light-shell/bnd4.before");
const VANILLA: &str = "m30_00_00_00_999992";
fn write(project: &Path, name: &str, data: &[u8]) {
    let path = project.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}
fn setup(project: &Path, vanilla: bool) {
    let mut file = MapFile::default();
    let mut part = Part::new_of(0);
    part.name = "m000007_0000".into();
    part.model_name = Some("m000007".into());
    part.position = Vector3::ONE;
    part.entity_id = 434;
    file.parts.entries.push(part);
    let mut model = Model::new_of(0);
    model.name = "m000007".into();
    file.models.entries.push(model);
    write(project, &format!("map/mapstudio/{MAP}.msb.dcx"), &file.to_bytes().unwrap());
    write(project, &format!("map/{MAP}/{MAP}_000007.mapbnd.dcx"), b"bad template");
    if vanilla {
        write(project, &format!("map/m30_00_00_00/{VANILLA}.mapbnd.dcx"), SHELL);
    }
    write(project, &format!("map/{MAP}/{MAP}_900000.mapbnd.dcx"), SHELL);
    let mut binder = Bxf4::read(
        include_bytes!("fixtures/transfer/map/m10/m10_0000.tpfbhd"),
        include_bytes!("fixtures/transfer/map/m10/m10_0000.tpfbdt"),
    )
    .unwrap();
    binder.files[0].bytes = include_bytes!("fixtures/light-shell/bc1.before").to_vec();
    let (header, body) = binder.write().unwrap();
    write(project, "map/m10/m10_0000.tpfbhd", &header);
    write(project, "map/m10/m10_0000.tpfbdt", &body);
}

fn action(w: &World, action: Value) -> Value {
    let target = json!({"view":0,"owner":"LightShell"});
    let state = w.call("map/point-shape/page", target.clone());
    let version = state["version"].as_u64().unwrap_or(0);
    w.call("map/point-shape/action", json!({"target":target,"version":version,"action":action}))
}
fn world(vanilla: bool) -> (World, DocId, Value) {
    let w = World::with_project(ProjectType::DS3, |project| setup(project, vanilla));
    let cx = TaskContext::detached(&w.host, Some(w.id));
    ed_texture::bank::load(&cx).unwrap();
    w.open(&[MAP]);
    let map = w
        .host
        .read_project(w.id, |p| Ok(p.parts.get::<MapSession>()?.maps().iter().find(|m| m.name() == MAP).unwrap().id()))
        .unwrap();
    let target = json!({"view":0,"map":map,"number":null});
    let options = w.call("map/light-shell/options", target);
    assert_eq!(options["number"], "900001", "{options}");
    assert_eq!(options["template"]["vanilla"], vanilla, "{options}");
    let mut page = action(
        &w,
        json!({"kind":"Show","options":{"mode":"Plane","up":false,"height":3.,"closed":false,"flip":false,"pointSize":0.2,"preview":true,"gizmo":true,"spacing":2.}}),
    );
    assert_eq!(page["points"], json!([]));
    for point in [[4, 1, -2], [6, 1, -2], [6, 1, 2], [4, 1, 2]] {
        let selected = action(&w, json!({"kind":"Add"}));
        page = action(&w, json!({"kind":"Move","index":selected["selected"],"point":point}));
    }
    let args = json!({"target":{"view":0,"map":map,"number":options["number"]},"stem":options["stem"],"version":page["version"]});
    (w, map, args)
}
fn pair(w: &World) -> (Vec<u8>, Vec<u8>) {
    let read = |ext: &str| fs::read(w.folder.join(format!("project/map/m10/m10_0000.{ext}"))).unwrap();
    (read("tpfbhd"), read("tpfbdt"))
}
fn replace_pair(w: &World, bytes: &(Vec<u8>, Vec<u8>)) {
    let project = w.folder.join("project");
    write(&project, "map/m10/m10_0000.tpfbhd", &bytes.0);
    write(&project, "map/m10/m10_0000.tpfbdt", &bytes.1);
}
fn saved(w: &World) -> Bxf4 {
    let (header, data) = pair(w);
    Bxf4::read(&header, &data).unwrap()
}
fn assert_template(w: &World, result: &Value) {
    assert_eq!(result["texture"]["NotSaved"]["path"], "/map/m10/m10_0000.tpfbhd", "{result}");
    let path = w.folder.join("project").join(result["path"].as_str().unwrap().trim_start_matches('/'));
    let binder = read_file::<Bnd4>(&fs::read(path).unwrap()).unwrap().0;
    let model = read_file::<Flver2>(&binder.files[0].bytes).unwrap().0;
    assert!(!model.materials[0].textures[0].path.contains("lightshell_black"));
}

#[test]
fn writes_a_black_texture_once_and_a_shadow_part_that_undo_keeps_on_disk() {
    let (w, map, args) = world(true);
    let result = w.call("map/light-shell/create", args.clone());
    let made = json!({"view":0,"map":map,"model":result["model"],"object":result["object"]});
    let page = || w.call("map/light-shell/page", json!({"view":0,"created":made}));
    let current = page();
    assert_eq!(current["active"]["id"], json!(map));
    assert_eq!(current["loaded"], json!([MAP]));
    assert!(current["active"]["part"].is_string(), "{current}");
    w.call("map/light-shell/select", made.clone());
    assert_eq!(w.call("map/selection", json!({"view":0}))["objects"], json!([result["object"]]));
    assert_eq!(result["template"]["stem"], VANILLA);
    assert_eq!(result["triangles"], 12);
    assert_eq!(result["texture"]["Added"]["name"], "m10_lightshell_black_a", "{result}");
    let path = w.folder.join("project").join(result["path"].as_str().unwrap().trim_start_matches('/'));
    let bytes = fs::read(&path).unwrap();
    let model = read_file::<Bnd4>(&bytes).unwrap().0;
    assert_eq!(model.files.len(), 1);
    assert!(model.files[0].name.as_deref().unwrap().ends_with("m10_00_00_00_900001.flver"));
    let flver = read_file::<Flver2>(&model.files[0].bytes).unwrap().0;
    assert_eq!(flver.meshes[0].vertices.len(), 36);
    assert_eq!(flver.header.bounding_box_min, Vector3::ZERO);
    assert_eq!(flver.header.bounding_box_max, Vector3::new(2., 3., 4.));
    assert!(flver.materials[0].textures[0].path.contains("m10_lightshell_black_a"));
    let object = result["object"].as_u64().unwrap() as u32;
    w.host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.map(map)?;
            assert_eq!(map.value(object, "IsShadowOnly")?, sb_fields::Value::Bool(true));
            assert_eq!(map.value(object, "Position")?, sb_fields::Value::Vector3(Vector3::new(4., 1., -2.)));
            assert_eq!(map.value(object, "ModelName")?, sb_fields::Value::String("m900001".into()));
            Ok(())
        })
        .unwrap();
    let binder = saved(&w);
    assert_eq!(binder.files.len(), 2);
    assert_eq!(binder.files[1].id, 13);
    let tpf = read_file::<Tpf>(&binder.files[1].bytes).unwrap().0;
    assert_eq!(tpf.textures[0].name, "m10_lightshell_black_a");
    assert!(w.try_call("map/light-shell/create", args.clone()).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert!(page()["active"]["part"].is_null());
    assert!(w.try_call("map/light-shell/select", made).is_err());
    w.host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.map(map)?;
            assert!(map.entity(object).is_err());
            Ok(())
        })
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
    let mut next = args;
    next["target"]["number"] = json!("900002");
    next["stem"] = json!("m10_00_00_00_900002");
    let result = w.call("map/light-shell/create", next);
    assert_eq!(result["texture"]["Existing"], "m10_lightshell_black_a");
    assert_eq!(saved(&w).files.len(), 2);
}

#[test]
fn cached_black_texture_is_not_reused_after_an_external_pair_replacement() {
    for keep_member in [false, true] {
        let (w, _, mut args) = world(true);
        let original = pair(&w);
        let first = w.call("map/light-shell/create", args.clone());
        assert_eq!(first["texture"]["Added"]["name"], "m10_lightshell_black_a");
        w.call("edit/undo", json!({"editor":"map","view":0}));
        let outside = if keep_member {
            let mut binder = saved(&w);
            binder.files[1].bytes = binder.files[0].bytes.clone();
            binder.write().unwrap()
        } else {
            original
        };
        replace_pair(&w, &outside);
        args["target"]["number"] = json!("900002");
        args["stem"] = json!("m10_00_00_00_900002");
        assert_template(&w, &w.call("map/light-shell/create", args));
        assert_eq!(pair(&w), outside);
    }
}

#[test]
fn matching_member_name_requires_a_readable_tpf_containing_the_named_texture() {
    for bytes in [Vec::new(), include_bytes!("fixtures/light-shell/bc1.before").to_vec()] {
        let (w, _, args) = world(true);
        let mut binder = saved(&w);
        binder.files.push(BinderFile::new(FileFlags::FLAG1, 13, Some("m10_lightshell_black_a.tpf".into()), bytes));
        let before = binder.write().unwrap();
        replace_pair(&w, &before);
        assert_template(&w, &w.call("map/light-shell/create", args));
        assert_eq!(pair(&w), before);
    }
}

#[test]
fn a_same_stem_text_file_is_neither_an_albedo_nor_a_naming_template() {
    let (w, _, args) = world(true);
    let mut binder = saved(&w);
    let notes = BinderFile::new(FileFlags::FLAG1, 1, Some("m10_lightshell_black_a.txt".into()), b"notes".to_vec());
    binder.files.insert(0, notes);
    replace_pair(&w, &binder.write().unwrap());
    let result = w.call("map/light-shell/create", args);
    assert_eq!(result["texture"]["Added"]["name"], "m10_lightshell_black_a", "{result}");
    let binder = saved(&w);
    assert_eq!(binder.files.len(), 3);
    assert_eq!(binder.files[0].bytes, b"notes");
    assert_eq!(binder.files[2].name.as_deref(), Some(r"N:\map\m10\m10_lightshell_black_a.tpf"));
    let tpf = read_file::<Tpf>(&binder.files[2].bytes).unwrap().0;
    assert_eq!(tpf.textures[0].name, "m10_lightshell_black_a");
}

#[test]
fn invalid_and_stale_requests_never_publish_and_unreadable_templates_are_skipped() {
    let (w, _, mut args) = world(false);
    let mut invalid = args.clone();
    invalid["target"]["number"] = json!("9000０1");
    assert!(w.try_call("map/light-shell/create", invalid).is_err());
    let page = action(&w, json!({"kind":"Move","index":0,"point":[3,1,-2]}));
    assert!(w.try_call("map/light-shell/create", args.clone()).is_err());
    assert_eq!(saved(&w).files.len(), 1);
    let path = w.folder.join(format!("project/map/{MAP}/{MAP}_900001.mapbnd.dcx"));
    assert!(!path.exists());
    args["version"] = page["version"].clone();
    let made = w.call("map/light-shell/create", args);
    assert_eq!(made["template"]["stem"], "m10_00_00_00_900000");
    assert_eq!(made["template"]["vanilla"], false);
    assert!(path.exists());
}

#[test]
fn a_dirty_texture_binder_is_never_saved_by_the_shell() {
    use ed_texture::bank::{self, TextureBank};
    use ed_texture::edit::{self, EditTextures, TextureChange, TextureViews};
    use sb_edit::Edit;
    use sb_project::vfs::VfsPath;
    let (w, _, args) = world(true);
    assert_eq!(w.call("map/light-shell/supported", json!(null)), true);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let path = VfsPath::new("/map/m10/m10_0000.tpfbhd").unwrap();
    let doc = bank::open(&cx, &path).unwrap();
    let data = w.folder.join("project/map/m10/m10_0000.tpfbdt");
    let before = fs::read(&data).unwrap();
    cx.edit(|p| {
        let id = p.parts.get::<TextureBank>()?.container(doc)?.files()[0].id;
        let view = p.parts.get::<TextureViews>()?.active();
        let action = EditTextures::new(view, "Rename", vec![TextureChange::RenameTpf(id, "editing.tpf".into())]);
        p.execute(edit::history(view), Box::new(action))?;
        Ok(())
    })
    .unwrap();
    let result = w.call("map/light-shell/create", args);
    assert_eq!(result["texture"]["NotSaved"]["path"], path.as_str());
    assert_eq!(fs::read(data).unwrap(), before);
    assert!(cx.read(|p| Ok(p.documents().is_unsaved(doc))).unwrap());
    assert_template(&w, &result);
}
