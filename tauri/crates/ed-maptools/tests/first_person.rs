//! A walkable collision for the synthetic map also opened by the browser.
mod support;

use sb_collision::fall_shapes::{make_bodies, system, NO_MOTION_PROPERTIES};
use sb_collision::fall_walls::WallBody;
use sb_containers::{binder::FileFlags, BinderFile, Bxf4};
use sb_contract::ProjectType;
use sb_havok::{profile, HavokDocument};
use sb_io::Vector3;
use serde_json::json;
use std::{fs, path::Path};
use support::{World, MAP};

fn floor() -> [(String, Vec<u8>); 2] {
    let template = include_bytes!("../../sb-collision/tests/fixtures/fall_walls/er.hkx");
    let mut document = HavokDocument::read(template, &profile::ER, None).unwrap();
    let system = system(&document).unwrap().unwrap();
    let ground = WallBody {
        vertices: [(-8., -8.), (-8., 8.), (8., 8.), (8., -8.)].map(|(x, z)| Vector3::new(x, 0., z)).to_vec(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    };
    let bodies = make_bodies(&mut document.objects, &[ground], 0, NO_MOTION_PROPERTIES).unwrap();
    document.objects[system].set("bodyCinfos", bodies).unwrap();
    // The committed BHD and BDT share this version. The default varies with local time.
    let mut binder = Bxf4 { version: "26M27D34".into(), ..Default::default() };
    let stem = "h10_00_00_00";
    binder.files.push(BinderFile::new(
        FileFlags::FLAG1,
        101,
        Some(format!("data\\{stem}_000100.hkx.dcx")),
        document.write().unwrap(),
    ));
    let (header, data) = binder.write().unwrap();
    [(format!("{stem}.hkxbhd"), header), (format!("{stem}.hkxbdt"), data)]
}

#[test]
fn walk_project_has_ground_at_selection_and_invalidates_floating_spawns() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/walk");
    let files = floor();
    for (filename, bytes) in &files {
        let path = folder.join(filename);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&path, bytes).unwrap();
        }
        assert!(fs::read(path).unwrap() == *bytes, "{filename} is stale: UPDATE_FIXTURES=1");
    }
    let w = World::with_project(ProjectType::ER, |root| {
        let folder = root.join(format!("map/m10/{MAP}"));
        fs::create_dir_all(&folder).unwrap();
        for (filename, bytes) in files {
            fs::write(folder.join(filename), bytes).unwrap();
        }
    });
    w.open(&[MAP]);
    let map = w.call("map/selection/groups", json!({"view":0}))["map"].clone();
    w.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":["name:h000100"]}));
    let action = |kind: &str| w.call("map/first-person/action", json!({"view":0,"action":{"kind":kind}}));
    assert_eq!(action("Show")["selection"], true);
    let report = w.call("map/collision-world/build", json!({"view":0,"force":false}));
    assert_eq!(report["map_parts"], 1, "{report}");
    let drop = action("FromSelection");
    assert_eq!(drop["validity"], "Ready", "{drop}");
    assert!(drop["point"][1].as_f64().unwrap().abs() < 0.05);
    let place =
        |y: f32| w.call("map/first-person/action", json!({"view":0,"action":{"kind":"Place","point":[0.,y,0.]}}));
    assert_eq!(place(8.)["validity"], "NoGround");
    assert!(w.try_call("map/first-person/action", json!({"view":0,"action":{"kind":"Enter"}})).is_err());
    assert!(action("Clear")["point"].is_null());
    action("Hide");
    assert!(w.try_call("map/first-person/action", json!({"view":0,"action":{"kind":"FromSelection"}})).is_err());
}
