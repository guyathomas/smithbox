//! A measurement: `cargo test --release -p ed-material --test speed -- --ignored --nocapture`.

mod common;

use std::collections::BTreeMap;
use std::time::Instant;

use common::{matbin_param, World};
use ed_material::material::key_of;
use sb_assets::matbin::{ParamValue, Sampler};
use sb_assets::Matbin;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::ProjectType;
use sb_io::{SoulsFile, Vector2};
use serde_json::json;

/// As many as Elden Ring has, of 400 shaders and with a few thousand different paths.
const COUNT: usize = 10_000;

fn material(index: usize) -> BinderFile {
    let shader = index * 7919 % 400;
    let float = |at: usize| ((index * 31 + at * 17) % 100) as f32 / 10.0;
    let param = |at: usize| {
        let name = format!("C_{shader:03}__Block{}_Parameter_{at}", at % 4);
        let value = match at % 5 {
            0 => ParamValue::Float(float(at)),
            1 => ParamValue::Float3([float(at), 1.0, 0.5]),
            2 => ParamValue::Bool(index.is_multiple_of(3)),
            3 => ParamValue::Int((index % 7) as i32),
            _ => ParamValue::Float5([float(at), 1.0, 0.5, 1.0, 2.0]),
        };
        matbin_param(&name, value)
    };
    let sampler = |at: usize| {
        let name = format!("C_{shader:03}__snp_Texture2D_{at}_AlbedoMap_{at}");
        let path = format!(r"N:\GR\data\Model\asset\AEG{:03}\tex\AEG{:03}_{at}_a.tif", index % 300, index % 1500);
        Sampler { key: key_of(&name), r#type: name, path, unk14: Vector2::default() }
    };
    let source_path = format!(r"N:\GR\data\INTERROOT_win64\material\matxml\AEG{index:05}_Body.matxml");
    let material = Matbin {
        shader_path: format!(r"N:\GR\data\INTERROOT_win64\shader\C_{shader:03}.spx"),
        key: key_of(&source_path),
        source_path,
        params: (0..20 + index % 20).map(param).collect(),
        samplers: (0..6 + index % 10).map(sampler).collect(),
    };
    let name = format!(r"N:\GR\data\INTERROOT_win64\material\matbin\AEG{index:05}_Body.matbin");
    BinderFile::new(FileFlags::FLAG1, index as i32, Some(name), material.to_bytes().unwrap())
}

/// The memory of the program, where the system tells it.
fn megabytes(what: &str) -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|line| line.starts_with(what)).unwrap_or_default();
    line.split_whitespace().nth(1).map_or(0, |size| size.parse::<usize>().unwrap() / 1024)
}

fn timed<R>(what: &str, run: impl FnOnce() -> R) -> R {
    let start = Instant::now();
    let result = run();
    println!("{what}: {:?}, {} MB in use, {} MB at most", start.elapsed(), megabytes("VmRSS"), megabytes("VmHWM"));
    result
}

#[test]
#[ignore = "a measurement"]
fn speed_with_as_many_materials_as_elden_ring_has() {
    let mut binder = Bnd4 { files: (0..COUNT).map(material).collect(), ..Bnd4::default() };
    let packed = |binder: &Bnd4| {
        let data = binder.to_bytes().unwrap();
        let packed = sb_containers::compress(&data, DcxType::DcxDflt11000_44_9).unwrap();
        println!("{} files, {} MB, {} MB packed", binder.files.len(), data.len() >> 20, packed.len() >> 20);
        packed
    };
    let game = packed(&binder);
    // The project changed a few
    for index in (0..COUNT).step_by(100) {
        let mut changed = Matbin::from_bytes(&binder.files[index].bytes).unwrap();
        changed.shader_path.push('2');
        binder.files[index].bytes = changed.to_bytes().unwrap();
    }
    let name = "material/allmaterial.matbinbnd.dcx";
    let files = [(format!("game/{name}"), game), (format!("project/{name}"), packed(&binder))];
    drop(binder);
    let world = World::unloaded(ProjectType::ER, &files.into_iter().collect::<BTreeMap<_, _>>());
    println!("before: {} MB", megabytes("VmRSS"));
    timed("load", || world.load().unwrap());
    timed("load again", || world.load().unwrap());

    let file = world.file("AEG00100_Body");
    timed("first edit", || {
        world.set(file, json!({ "kind": "Set", "path": "Params[0].Value", "text": ["3"] })).unwrap();
    });
    timed("second edit", || {
        world.set(file, json!({ "kind": "Set", "path": "Params[0].Value", "text": ["4"] })).unwrap();
    });
    timed("summary of one, with the templates", || world.get("material/file", json!({ "file": file })));
    timed("summary of one", || world.get("material/file", json!({ "file": file })));
    let copy = json!({ "view": 0, "file": file, "name": "copy" });
    timed("duplicate", || world.run("material/file/duplicate", copy));
    timed("unsaved", || world.unsaved());
    let search = |query| world.get("material/search", json!({ "view": 0, "binder": null, "query": query }));
    let found = timed("search", || search(json!({ "entry": "Parameter_10", "value": "5" })));
    println!("  {} found", found["total"]);
    let found = timed("search for everything", || search(json!({ "entry": "C_" })));
    println!("  {} found", found["total"]);
    let edit = json!({ "view": 0, "operation": "multiply", "input": "2" });
    let result = timed("edit of all of those", || world.get("material/search/edit-values", edit));
    println!("  {result}");
    timed("undo", || world.undo());
    timed("redo", || world.redo());
    timed("check of all", || world.get("material/check", json!({ "scope": { "kind": "all" } })));
    let report = timed("save of all", || world.save());
    assert!(report.failed.is_empty() && report.saved.len() == 1, "{report:?}");
    world.undo();
    world.undo();
    world.set(file, json!({ "kind": "Set", "path": "Params[0].Value", "text": ["7"] })).unwrap();
    timed("save", || world.save());
    world.set(file, json!({ "kind": "Set", "path": "Params[0].Value", "text": ["8"] })).unwrap();
    timed("save with one change", || world.save());
}
