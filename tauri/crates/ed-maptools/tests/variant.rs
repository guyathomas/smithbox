mod support;

use ed_material::{
    bank::{MaterialBank, MaterialEditor},
    material::{key_of, MaterialSource},
};
use sb_assets::{
    matbin::{Param, ParamValue, Sampler},
    Matbin,
};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4};
use sb_contract::{Editor, ProjectType, TaskContext};
use sb_io::SoulsFile;
use serde_json::{json, Value};
use std::{fs, path::Path};
use support::World;

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/variant", ed_maptools::variant::register);
}

const MODEL: &str = "asset/aeg/aeg001/aeg001_379.geombnd.dcx";
const TARGET: &str = "asset/aeg/aeg999/aeg999_045.geombnd.dcx";
const TPF: &str = "asset/aet/aet012/aet012_343.tpf.dcx";
const FILE: &str = ".smithbox/Project/Asset Variants.json";
const AEG: &[u8] = include_bytes!("fixtures/variant/aeg.before");
const BEFORE: &[u8] = include_bytes!("fixtures/variant/tpf.before");

fn put(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
fn plan(w: &World) -> Value {
    w.call("map/variant/plan", json!({"source":"AEG001_379","target":"AEG999_045","group":999,"view":0}))
}
fn request(plan: &Value) -> Value {
    json!({"plan":plan,"materials":[],"textures":[],"swap_parts":false,"copy_rows":true})
}
fn family(w: &World) -> Value {
    w.call("map/variant/family", json!("AEG999_045"))
}

#[test]
fn fork_checks_paths_and_late_collisions_and_keeps_unrelated_lineage() {
    let w = World::with_project(ProjectType::ER, |root| {
        put(root, MODEL, AEG);
        put(root,FILE,br#"{"Extra":12,"Variants":[{"Variant":"aeg001_777","Source":"aeg001_379","Created":"2026-12-26T00:00:00Z","Other":true}]}"#);
    });
    let root = w.folder.join("project");
    let plan = plan(&w);
    assert_eq!(plan["materials"][0]["name"], "AEG001_379_Ice");
    assert!(plan["materials"][0]["target"].is_null());
    let mut fake = plan.clone();
    fake["files"][0][1] = json!("/map/other.bnd");
    assert!(w.try_call("map/variant/create", request(&fake)).is_err());
    let mut wrong = request(&plan);
    wrong["materials"] = json!(["AEG001_379_Ice"]);
    assert!(w.try_call("map/variant/create", wrong).is_err());
    assert!(!root.join(TARGET).exists());
    let result = w.call("map/variant/create", request(&plan));
    assert_eq!(result["variant"], "AEG999_045");
    assert!(fs::read(root.join(TARGET)).unwrap() == include_bytes!("fixtures/variant/aeg.renamed"));
    assert_eq!(family(&w)["record"]["Source"], "aeg001_379");
    assert_eq!(w.call("map/variant/family", json!("aeg001_379"))["children"], json!(["aeg001_777", "aeg999_045"]));
    let lineage: Value = serde_json::from_slice(&fs::read(root.join(FILE)).unwrap()).unwrap();
    assert_eq!(lineage["Extra"], 12);
    assert_eq!(lineage["Variants"][0]["Other"], true);
    assert!(w.try_call("map/variant/create", request(&plan)).is_err());
    assert_eq!(fs::read(root.join(MODEL)).unwrap(), AEG);
    assert!(!root.join("map/other.bnd").exists());
}

#[test]
fn malformed_lineage_or_collision_created_during_prompt_prevents_any_write() {
    let w = World::with_project(ProjectType::ER, |root| {
        put(root, MODEL, AEG);
        put(root, FILE, b"{")
    });
    let root = w.folder.join("project");
    let input = request(&plan(&w));
    assert!(w.try_call("map/variant/create", input.clone()).is_err());
    assert!(!root.join(TARGET).exists());
    assert_eq!(fs::read(root.join(FILE)).unwrap(), b"{");
    put(&root, FILE, br#"{"Variants":[]}"#);
    put(&root, "asset/aeg/aeg999/aeg999_045_h.geomhkxbnd.dcx", b"somebody else's geometry");
    assert!(w.try_call("map/variant/create", input).is_err());
    assert!(!root.join(TARGET).exists());
    assert_eq!(fs::read(root.join(FILE)).unwrap(), br#"{"Variants":[]}"#);
}

fn with_material() -> World {
    let w = World::with_project(ProjectType::ER, |root| {
        put(root, MODEL, AEG);
        put(root, TPF, BEFORE);
        put(root, "asset/aet/aet012/aet012_343_l.tpf.dcx", BEFORE);
        let source_path = r"N:\materials\AEG001_379_Ice.matxml";
        let mat = Matbin {
            source_path: source_path.into(),
            shader_path: "ice.spx".into(),
            key: key_of(source_path),
            params: vec![Param {
                name: "g_DiffuseMapColor".into(),
                key: key_of("g_DiffuseMapColor"),
                value: ParamValue::Float5([1., 0., 0., 1., 3.]),
            }],
            samplers: vec![Sampler {
                r#type: "g_DiffuseMap".into(),
                path: r"N:\asset\AET012\AET012_343\AET012_343_a.tga".into(),
                ..Default::default()
            }],
        };
        let file = BinderFile::new(
            FileFlags::FLAG1,
            1,
            Some(r"N:\game\AEG001_379_Ice.matbin".into()),
            mat.to_bytes().unwrap(),
        );
        let binder = Bnd4 { files: vec![file], ..Default::default() };
        put(root, "material/allmaterial.matbinbnd.dcx", &binder.to_bytes().unwrap());
    });
    MaterialEditor.load(&TaskContext::detached(&w.host, Some(w.id))).unwrap();
    w
}
fn create(w: &World) -> Value {
    let plan = plan(w);
    assert_eq!(plan["materials"][0]["target"], "AEG999_045_Ice");
    assert_eq!(plan["textures"][0]["target"], "aet999_000");
    let mut input = request(&plan);
    input["materials"] = json!(["AEG001_379_Ice"]);
    input["textures"] = json!(["aet012_343"]);
    w.call("map/variant/create", input)
}
fn host() -> Value {
    json!({"editor":"map","view":0})
}
fn shift_args(w: &World, hue: i32) -> Value {
    let set = w.call("map/variant/sets", json!("aeg999_045"))[0].clone();
    json!({"variant":"aeg999_045","host":host(),"set":set,"shift":{"Hue":hue,"Saturation":1.0,"Value":1.0,"Suffixes":["_a"]}})
}
fn shift(w: &World, hue: i32) -> Value {
    w.call("map/variant/shift", shift_args(w, hue))
}

#[test]
fn material_copy_is_dirty_redirected_and_tint_uses_the_host_history() {
    let w = with_material();
    let result = create(&w);
    assert_eq!(result["written"].as_array().unwrap().len(), 3);
    TaskContext::detached(&w.host, Some(w.id))
        .read(|p| {
            let bank = p.parts.get::<MaterialBank>()?;
            for (mat, name) in [("AEG001_379_Ice", "AET012_343"), ("AEG999_045_Ice", "AET999_000")] {
                let file = bank.file_named(MaterialSource::Matbin, mat).unwrap();
                let (_, _, m) = bank.material(file)?;
                assert!(m.list(m.texture_list()).next().unwrap().path().unwrap().contains(name));
            }
            Ok(())
        })
        .unwrap();
    let tints = || w.call("map/variant/tints", json!("AEG999_045"));
    let tint = tints()[0].clone();
    let input = json!({"variant":"AEG999_045","host":host(),"tint":tint,"values":[0.,1.,0.,0.5]});
    w.call("map/variant/tint", input.clone());
    assert_eq!(tints()[0]["values"], json!([0., 1., 0., 0.5, 3.]));
    assert!(w.try_call("map/variant/tint", input).is_err());
    w.call("edit/undo", host());
    assert_eq!(tints()[0]["values"], tint["values"]);
    w.call("edit/undo", json!({"editor":"material","view":0}));
    assert_eq!(tints(), json!([]));
}

#[test]
fn colour_shift_rebuilds_twins_from_the_source_and_refuses_stale_undo() {
    let w = with_material();
    create(&w);
    let root = w.folder.join("project");
    let file = root.join("asset/aet/aet999/aet999_000.tpf.dcx");
    let low = root.join("asset/aet/aet999/aet999_000_l.tpf.dcx");
    let read = || fs::read(&file).unwrap();
    let original = read();
    shift(&w, 60);
    let shifted = read();
    assert_ne!(shifted, original);
    assert_eq!(fs::read(&low).unwrap(), shifted);
    assert_eq!(family(&w)["record"]["Shifts"]["aet999_000"]["Hue"], 60.);
    shift(&w, 60);
    assert_eq!(read(), shifted);
    shift(&w, 0);
    assert_eq!(read(), original);
    assert_eq!(family(&w)["record"]["Shifts"], json!({}));
    w.call("edit/undo", host());
    assert_eq!(read(), shifted);
    w.call("edit/redo", host());
    assert_eq!(read(), original);
    fs::write(&low, b"outside save").unwrap();
    assert!(w.try_call("edit/undo", host()).is_err());
    assert_eq!(read(), original);
    assert_eq!(fs::read(&low).unwrap(), b"outside save");
    assert_eq!(fs::read(root.join(TPF)).unwrap(), BEFORE);
}

#[test]
fn colour_shift_reserves_the_list_and_both_textures_and_preserves_an_outside_save() {
    use sb_project::vfs::{ProjectFiles, VfsPath};

    let w = with_material();
    create(&w);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let files = cx.read(|p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let root = w.folder.join("project");
    let list = VfsPath::new(FILE).unwrap();
    let high = root.join("asset/aet/aet999/aet999_000.tpf.dcx");
    let low = root.join("asset/aet/aet999/aet999_000_l.tpf.dcx");
    let textures = || [fs::read(&high).unwrap(), fs::read(&low).unwrap()];
    let before = textures();
    let mixed = root.join(".smithbox/Project/Asset Variants.JSON");
    fs::rename(root.join(FILE), &mixed).unwrap();
    let mut external: Value = serde_json::from_slice(&fs::read(&mixed).unwrap()).unwrap();
    external["Other"] = json!("a different writer");
    let bytes = serde_json::to_vec(&external).unwrap();
    let target = mixed.clone();
    let checking = files.clone();
    files.before_write(move |written| {
        assert_eq!(written.len(), 3);
        assert!(written.iter().any(|(path, _)| path.as_str() == format!("/{FILE}")));
        for &(path, _) in written {
            assert!(checking.try_reserve(std::slice::from_ref(path)).is_none());
        }
        fs::write(&target, &bytes)?;
        Ok(())
    });
    assert!(w.try_call("map/variant/shift", shift_args(&w, 60)).is_err());
    files.before_write(|_| Ok(()));
    assert_eq!(textures(), before);
    let records = || serde_json::from_slice::<Value>(&fs::read(&mixed).unwrap()).unwrap();
    assert_eq!(records(), external);

    shift(&w, 60);
    let shifted = textures();
    assert_ne!(shifted, before);
    assert_eq!(records()["Other"], external["Other"]);
    let held = files.try_reserve(&[list]).unwrap();
    assert!(w.try_call("edit/undo", host()).is_err());
    assert_eq!(textures(), shifted);
    assert_eq!(records()["Variants"][0]["Shifts"]["aet999_000"]["Hue"], 60.);
    drop(held);
    w.call("edit/undo", host());
    assert_eq!(textures(), before);
    assert_eq!(records(), external);
}

#[test]
fn own_object_texture_follows_the_model_without_material_editor() {
    let w = World::with_project(ProjectType::DS3, |root| {
        put(root, "obj/o120045.objbnd.dcx", include_bytes!("fixtures/variant/object.before"))
    });
    let plan = w.call("map/variant/plan", json!({"source":"o120045","target":"o990009","group":null,"view":null}));
    assert_eq!(plan["textures"][0]["own"], true);
    assert_eq!(plan["textures"][0]["in_model"], true);
    w.call("map/variant/create", request(&plan));
    let family = w.call("map/variant/family", json!("o990009"));
    assert_eq!(family["record"]["TextureSources"]["o990009_a"], "/obj/o120045.objbnd.dcx");
    let set = w.call("map/variant/sets", json!("o990009"));
    assert_eq!(set[0]["suffixes"], json!(["_a"]));
    let path = w.folder.join("project/obj/o990009.objbnd.dcx");
    let before = fs::read(&path).unwrap();
    w.call(
        "map/variant/shift",
        json!({"variant":"o990009","host":host(),"set":set[0],"shift":{"Hue":90.0,"Suffixes":["_a"]}}),
    );
    assert_ne!(fs::read(&path).unwrap(), before);
    w.call("edit/undo", host());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn switch_only_the_selected_parts_and_reject_a_changed_selection() {
    let w = World::with_project(ProjectType::ER, |root| {
        put(root, "asset/aeg/aeg001/aeg001_001.geombnd.dcx", AEG);
    });
    w.open(&[support::MAP]);
    let map = w.call("map/selection/groups", json!({"view":0}))["map"].clone();
    let select = |name: &str| {
        w.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":[format!("name:{name}")]}))
    };
    let selected = || w.call("map/variant/selected", json!(0));
    assert_eq!(select("AEG001_001_9000"), 1);
    let plan = w.call("map/variant/plan", json!({"source":"AEG001_001","target":"AEG999_045","view":0}));
    let mut input = request(&plan);
    input["swap_parts"] = json!(true);
    assert_eq!(select("AEG001_001_9001"), 1);
    assert!(w.try_call("map/variant/create", input.clone()).is_err());
    assert!(!w.folder.join("project").join(TARGET).exists());
    assert_eq!(select("AEG001_001_9000"), 1);
    w.call("map/variant/create", input);
    assert_eq!(selected()["model"], "AEG999_045");
    assert_eq!(selected()["choices"], json!(["AEG001_001"]));
    w.call("map/variant/switch", json!({"selected":selected(),"model":"AEG001_001"}));
    assert_eq!(selected()["model"], "AEG001_001");
    w.call("edit/undo", host());
    assert_eq!(selected()["model"], "AEG999_045");
    assert_eq!(select("AEG001_001_9001"), 1);
    assert_eq!(selected()["model"], "AEG001_001");
}
