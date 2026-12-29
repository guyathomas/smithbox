//! The real ER face params and control table plus a small generated head.
//! No other editor should see the vertex writes to this model.
#[path = "../../../sb-render/tests/common/editor.rs"]
mod gpu;

use std::{fs, path::Path};

use sb_assets::flver::{
    flver2::{FaceSet, Material, Mesh, VertexBuffer},
    BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex,
};
use sb_assets::Flver2;
use sb_containers::{binder::FileFlags, BinderFile, Bnd4};
use sb_facegen::{egm::Mode, f2tr::Entry, Egm, F2tr};
use sb_io::{SoulsFile, Vector3};
use sb_render::presenter::ViewportId;
use sb_settings::Settings;
use serde_json::{json, Value};

use super::editor::World;

fn head() -> Vec<u8> {
    let vertices = [(-0.11, 1.48), (0.11, 1.48), (0., 1.68)]
        .into_iter()
        .map(|(x, y)| Vertex { position: Vector3::new(x, y, 0.), normal: -Vector3::UNIT_Z, ..Default::default() })
        .collect();
    let head = Flver2 {
        nodes: vec![Node { name: "Master".into(), scale: Vector3::splat(1.), ..Default::default() }],
        materials: vec![Material { name: "Face".into(), mtd: "Face.mtd".into(), ..Default::default() }],
        meshes: vec![Mesh {
            node_index: 0,
            vertices,
            face_sets: vec![FaceSet { indices: vec![0, 1, 2], cull_backfaces: false, ..Default::default() }],
            vertex_buffers: vec![VertexBuffer { layout_index: 0, ..Default::default() }],
            ..Default::default()
        }],
        buffer_layouts: vec![BufferLayout(vec![
            LayoutMember { r#type: LayoutType::Float3, semantic: LayoutSemantic::Position, ..Default::default() },
            LayoutMember { r#type: LayoutType::UByte4, semantic: LayoutSemantic::Normal, ..Default::default() },
        ])],
        ..Default::default()
    };
    let modes = (0..50)
        .map(|i| Mode { scale: if i % 2 == 0 { 0.003 } else { -0.003 }, deltas: vec![0, 0, 0, 0, 0, 0, 1, 0, 0] })
        .collect();
    let egm = Egm { vertex_count: 3, symmetric_modes: modes, ..Default::default() };
    let link = F2tr {
        entries: vec![Entry { name: "face.tri".into(), indices: vec![0, 1, 2], ..Default::default() }],
        ..Default::default()
    };
    let file = |id, suffix: &str, bytes| {
        BinderFile::new(FileFlags::FLAG1, id, Some(format!(r"N:\GR\parts\fg_a_0120\fg_a_0120.{suffix}")), bytes)
    };
    let files = vec![
        file(200, "flver", head.to_bytes().unwrap()),
        file(201, "egm", egm.to_bytes().unwrap()),
        file(202, "flver2tri", link.to_bytes().unwrap()),
    ];
    let bnd = Bnd4 { files, version: "07D7R6".into(), ..Default::default() };
    bnd.to_bytes().unwrap()
}

const HEAD: &str = "parts/fg_a_0120.partsbnd.dcx";

fn write_head(game: &Path) {
    fs::create_dir_all(game.join("parts")).unwrap();
    fs::write(game.join(HEAD), head()).unwrap();
}

#[test]
fn the_head_for_the_pages() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project/game");
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        write_head(&game);
    }
    assert!(fs::read(game.join(HEAD)).unwrap() == head(), "run with UPDATE_FIXTURES=1");
}

#[test]
fn a_face_can_be_shaped_framed_and_released() {
    let w = World::with_files(write_head);
    if !gpu::with_card(&w.host) {
        return;
    }
    let id: ViewportId = serde_json::from_value(w.task("facegen/viewport/open", Value::Null).unwrap()).unwrap();
    let sync = || w.task("facegen/viewport/sync", json!({"viewport":id,"reload":false})).unwrap();
    let control = |action| w.call("facegen/viewport/control", json!({"viewport":id,"action":action}));
    assert!(sync()["selected"].is_null());
    let row = w.row("FaceParam", 0);
    w.call("facegen/select", json!({"row":row})).unwrap();
    let picture = sync();
    assert_eq!(picture["selected"], row);
    assert_eq!(picture["loaded"], 1, "{picture}");
    assert_eq!(picture["morphs"], 1, "{picture}");
    assert!(picture["parts"].as_array().unwrap().iter().any(|part| part["name"] == "fg_a_0120"));
    gpu::draw(&w.host, id);
    w.host.shared.update::<Settings, _>(|s| {
        s.face_gen_editor.FaceGenEditor_Apply_Shape = false;
        s.face_gen_editor.FaceGenEditor_Body = 2;
    });
    assert_eq!(sync()["female"], true);
    control(json!({"kind":"FrameFace"})).unwrap();
    gpu::draw(&w.host, id);
    assert!(control(json!({"kind":"Speed","speed":1.})).is_err());
    assert_eq!(control(json!({"kind":"Speed","speed":75.})).unwrap()["speed"], 75.);
    assert_eq!(control(json!({"kind":"Spin","playing":true})).unwrap()["playing"], true);
    assert!(w
        .call(
            "facegen/viewport/dress",
            json!({"row":i32::MAX,"individual":false,"female":false,"parts":[null,null,null,null,null,null]})
        )
        .is_err());
    w.call("facegen/select", json!({"row":null})).unwrap();
    assert_eq!(sync()["loaded"], 0);
    gpu::release(&w.host, id, || w.host.edit_project(w.id, |p| sb_render::editor::release(p, id)).unwrap());
    assert!(w.call("facegen/viewport/camera", json!(id)).is_err());
}
