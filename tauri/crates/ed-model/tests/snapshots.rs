//! End-to-end compatibility with the comparison runner's files. A synthetic
//! FLVER supplies known UV coverage, no installed game is needed.
#[allow(dead_code)]
#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;
mod world;

use std::fs;
use std::path::Path;

use ed_model::snapshots::{capture_set, SnapshotPlan};
use sb_assets::flver::{LayoutMember, LayoutSemantic, LayoutType};
use sb_contract::{assert_bindings, ProjectType};
use sb_io::Vector3;
use sb_settings::Settings;
use serde_json::{json, Value};
use world::{binder, model, World};

#[test]
fn snapshots_bindings() {
    assert_bindings("ed-model/snapshots", ed_model::snapshots::register);
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn snapshots_tool_is_gated_and_uses_the_current_project_game() {
    let world = World::characters();
    assert!(world.call::<Value>("model/snapshots/plan", json!(null)).is_err());
    world.host.shared.update::<Settings, _>(|s| s.developer.Developer_Enable_Tools = true);
    let page = world.call::<Value>("model/snapshots/plan", json!(null)).unwrap();
    assert_eq!(page["game"], "SDT");
    assert_eq!(page["size"], json!([768, 768]));
    assert_eq!(page["entries"][0]["output"], "c5080.png");
    let path = world.folder.join("set.json");
    for set in [
        json!({"Game":"ER","Models":[{"Container":"c0000"}]}),
        json!({"Models":[{"Container":"a"},{"Container":"A"}]}),
        json!({"Models":[{"Container":"a"}],"Height":u32::MAX}),
    ] {
        fs::write(&path, set.to_string()).unwrap();
        assert!(SnapshotPlan::read(ProjectType::SDT, &path, false).is_err());
    }
    fs::write(&path, json!({"Entries":[{"Container":"a","Material":".."}]}).to_string()).unwrap();
    assert!(SnapshotPlan::read(ProjectType::SDT, &path, true).is_err());
}

fn png(path: &Path, w: u32, h: u32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes[..8], *b"\x89PNG\r\n\x1a\n");
    assert_eq!(bytes[16..20], w.to_be_bytes());
    assert_eq!(bytes[20..24], h.to_be_bytes());
}

#[test]
fn snapshots_and_uv_space_oracle_write_complete_runs_without_changing_the_view() {
    let mut mesh = model();
    // Show the skin triangle from either side of the snapshot camera.
    mesh.meshes[0].face_sets[0].cull_backfaces = false;
    mesh.buffer_layouts[1].0.push(LayoutMember {
        // The packed SDT layout stores one UV unit as 2048. Float2 members
        // represent raw units, so a 0..1 Float2 triangle would be subpixel.
        r#type: LayoutType::Short2,
        semantic: LayoutSemantic::UV,
        ..Default::default()
    });
    let uv = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
    for (vertex, uv) in mesh.meshes[1].vertices.iter_mut().zip(uv) {
        vertex.uvs.push(uv);
    }
    let world = World::new(&[("chr/c1000.chrbnd.dcx", binder(&[("c1000", mesh)]))]);
    if !editor::with_card(&world.host) {
        return;
    }
    let model = world.show(0, "c1000").unwrap().unwrap();
    let settings = world.host.shared.get::<Settings>();
    let path = world.folder.join("set.json");
    let root = world.folder.join("captures");
    let current = root.join("SDT/Current");
    let previous = root.join("SDT/Previous");
    for (dir, data) in [(&previous, "first"), (&current, "last")] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("example"), data).unwrap();
    }
    let plan = json!({"Game":"SDT","Width":64,"Height":48,"Pitch":18,"Time":1.5,
        "Models":[{"Container":"absent"},{"Container":"c1000","Model":"C1000","Yaw":20}]});
    fs::write(&path, plan.to_string()).unwrap();
    let report = capture_set(&world.cx(), &path, &root, false).unwrap();
    assert_eq!(report.results[0].outcome, "container not found");
    assert_eq!(report.results[1].outcome, "ok");
    assert!(!report.results[1].dirty);
    assert_eq!(fs::read_to_string(previous.join("example")).unwrap(), "last");
    let archive = fs::read_dir(root.join(".archive/SDT")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read_to_string(archive.join("example")).unwrap(), "first");
    let manifest = read(&current.join("manifest.json"));
    assert_eq!(manifest["Complete"], true);
    assert_eq!(manifest["Time"], 1.5);
    assert_eq!(manifest["Results"][1]["Image"], "c1000.png");
    assert_eq!(manifest["Settings"]["RenderMode"], "Game");
    png(&current.join("c1000.png"), 64, 48);

    let shaded = fs::read(current.join("c1000.png")).unwrap();
    world.host.shared.update::<Settings, _>(|s| {
        s.viewport.Viewport_Wireframe_Enable = true;
        s.viewport.Viewport_Wireframe_Only = true;
        s.viewport.Viewport_Wireframe_Line_Opacity = 1.;
        s.viewport.Viewport_Wireframe_Line_Color = sb_settings::Vector3::new(1., 0., 0.);
    });
    let report = capture_set(&world.cx(), &path, &root, false).unwrap();
    assert_eq!(report.results[1].outcome, "ok");
    let wireframe = fs::read(current.join("c1000.png")).unwrap();
    assert!(wireframe != shaded, "Wireframe snapshots must not fall back to the shaded mesh.");

    // The material oracle must still cover the interior of the UV triangle.
    let plan = json!({"Size":32,"Entries":[{"Container":"c1000","Material":"cloth"}]});
    fs::write(&path, plan.to_string()).unwrap();
    let report = capture_set(&world.cx(), &path, &root, true).unwrap();
    assert_eq!(report.results[0].outcome, "ok");
    let capture = root.join("SDT/smithbox/cloth");
    let manifest = read(&capture.join("smithbox.json"));
    assert_eq!(manifest["Meshes"], json!([1]));
    for name in ["color", "surface", "indirect", "glow"] {
        let data = fs::read(capture.join(format!("{name}.f32"))).unwrap();
        assert_eq!(data.len(), 32 * 32 * 16);
        if name == "indirect" {
            let coverage = |u: usize, v: usize| {
                let offset = (v * 32 + u) * 16;
                f32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
            };
            assert_eq!(coverage(3, 3), 1.);
            assert_eq!(coverage(28, 28), 0.);
        }
    }
    for name in ["albedo", "metallic", "normal", "gloss", "emissive", "coverage"] {
        png(&capture.join(format!("{name}.png")), 32, 32);
    }
    assert_eq!(world.host.shared.get::<Settings>().viewport.Viewport_Camera_FOV, settings.viewport.Viewport_Camera_FOV);
    assert!(world.host.shared.get::<Settings>().viewport.Viewport_Wireframe_Enable);
    assert!(!world.is_unsaved(model));
}
