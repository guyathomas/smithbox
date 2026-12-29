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
fn variant_queries_can_overlap_but_still_refuse_a_pending_save() {
    use sb_project::vfs::{ProjectFiles, VfsPath};
    use std::{sync::Barrier, thread};

    let w = World::with_project(ProjectType::ER, |root| {
        let list = br#"{"Variants":[
            {"Variant":"aeg999_045","Source":"aeg001_379","Created":"2026-12-26T00:00:00Z"}
        ]}"#;
        put(root, FILE, list);
    });
    let start = Barrier::new(4);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                start.wait();
                for _ in 0..16 {
                    assert_eq!(family(&w)["record"]["Source"], "aeg001_379");
                }
            });
        }
    });

    let cx = TaskContext::detached(&w.host, Some(w.id));
    let files = cx.read(|p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let held = files.try_reserve(&[VfsPath::new(FILE).unwrap()]).unwrap();
    let error = w.try_call("map/variant/family", json!("AEG999_045")).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::Conflict);
    drop(held);
    assert_eq!(family(&w)["record"]["Source"], "aeg001_379");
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

mod object_shifts {
    use super::*;
    use ed_texture::bank::{self, TextureBank};
    use sb_assets::Tpf;
    use sb_containers::{read_file, write_file, DcxType};
    use sb_edit::Edit;
    use sb_project::vfs::VfsPath;

    const OBJECT: &str = "obj/o990009.objbnd.dcx";
    const SOURCE: &str = "/obj/o120045.objbnd.dcx";

    fn original() -> Bnd4 {
        read_file::<Bnd4>(include_bytes!("fixtures/variant/object.after")).unwrap().0
    }

    fn package(binder: &Bnd4) -> Tpf {
        read_file::<Tpf>(&binder.files[1].bytes).unwrap().0
    }

    fn add_package(binder: &mut Bnd4, tpf: Tpf) {
        binder.files.push(BinderFile::new(
            FileFlags::FLAG1,
            301,
            Some("extra.TPF.dcx".into()),
            write_file(&tpf, DcxType::DcxZstd).unwrap(),
        ));
    }

    fn world(target: &Bnd4) -> World {
        World::with_project(ProjectType::DS3, |root| {
            put(root, "obj/o120045.objbnd.dcx", include_bytes!("fixtures/variant/object.before"));
            put(root, OBJECT, &target.to_bytes().unwrap());
            let lineage = json!({"Variants":[{
                "Variant":"o990009", "Source":"o120045", "Created":"2026-12-26T00:00:00Z",
                "Textures":{"o120045_a":"o990009_a","o120045_s":"o990009_s"},
                "TextureSources":{"o990009_a":SOURCE,"o990009_s":SOURCE}
            }]});
            put(root, FILE, &serde_json::to_vec(&lineage).unwrap());
        })
    }

    fn input(w: &World) -> Value {
        let set = &w.call("map/variant/sets", json!("o990009"))[0];
        assert_eq!(set["suffixes"], json!(["_a", "_s"]));
        json!({"variant":"o990009","host":host(),"set":set,"shift":{"Hue":90.0,"Suffixes":["_a"]}})
    }

    fn open(w: &World) {
        let cx = TaskContext::detached(&w.host, Some(w.id));
        bank::load(&cx).unwrap();
        bank::open(&cx, &VfsPath::new(&format!("/{OBJECT}")).unwrap()).unwrap();
    }

    fn refuses(w: &World) {
        let root = w.folder.join("project");
        let before = [OBJECT, FILE].map(|path| fs::read(root.join(path)).unwrap());
        assert!(w.try_call("map/variant/shift", input(w)).is_err());
        assert_eq!([OBJECT, FILE].map(|path| fs::read(root.join(path)).unwrap()), before);
    }

    #[test]
    fn duplicate_cannot_mask_a_missing_texture_in_the_same_set() {
        let mut binder = original();
        let mut tpf = package(&binder);
        tpf.textures.iter_mut().find(|t| t.name == "o990009_s").unwrap().name = "O990009_A".into();
        binder.files[1].bytes = tpf.to_bytes().unwrap();
        refuses(&world(&binder));
    }

    #[test]
    fn checks_later_packages_for_duplicates_and_read_errors_before_writing() {
        let mut binder = original();
        let mut tpf = package(&binder);
        tpf.textures.retain(|t| t.name == "o990009_a");
        add_package(&mut binder, tpf);
        refuses(&world(&binder));
        binder.files.last_mut().unwrap().bytes = b"unreadable TPF".to_vec();
        refuses(&world(&binder));
    }

    #[test]
    fn a_stale_open_container_cannot_redirect_the_saved_texture_update() {
        let mut binder = original();
        let mut tpf = package(&binder);
        tpf.textures.swap(0, 1);
        binder.files[1].bytes = tpf.to_bytes().unwrap();
        let w = world(&binder);
        open(&w);
        put(&w.folder.join("project"), OBJECT, &original().to_bytes().unwrap());
        refuses(&w);
    }

    #[test]
    fn a_target_moved_between_same_name_and_same_id_packages_needs_a_reload() {
        let mut binder = original();
        let mut unrelated = binder.files[1].clone();
        let mut tpf = package(&binder);
        tpf.textures.retain(|t| t.name == "o120045_s");
        unrelated.bytes = tpf.to_bytes().unwrap();
        binder.files.insert(2, unrelated);
        let w = world(&binder);
        open(&w);
        binder.files.swap(1, 2);
        put(&w.folder.join("project"), OBJECT, &binder.to_bytes().unwrap());
        refuses(&w);
        // The duplicate member identities themselves are valid once the
        // open editor and the file agree on which one owns the textures.
        open(&w);
        w.call("map/variant/shift", input(&w));
        let saved = fs::read(w.folder.join("project").join(OBJECT)).unwrap();
        let saved = read_file::<Bnd4>(&saved).unwrap().0;
        assert_eq!(saved.files[1].bytes, binder.files[1].bytes);
        assert_ne!(saved.files[2].bytes, binder.files[2].bytes);
    }

    #[test]
    fn opening_after_a_shift_uses_the_serialized_mip_count_for_undo_and_redo() {
        let w = world(&original());
        let root = w.folder.join("project");
        let mut source = read_file::<Bnd4>(include_bytes!("fixtures/variant/object.before")).unwrap().0;
        let mut tpf = package(&source);
        tpf.textures[0].mipmaps = 0;
        source.files[1].bytes = tpf.to_bytes().unwrap();
        assert_eq!(package(&source).textures[0].mipmaps, 0);
        put(&root, "obj/o120045.objbnd.dcx", &source.to_bytes().unwrap());

        let disk = || fs::read(root.join(OBJECT)).unwrap();
        let before = disk();
        w.call("map/variant/shift", input(&w));
        let after = disk();
        let mipmaps = package(&read_file::<Bnd4>(&after).unwrap().0).textures[0].mipmaps;
        assert_ne!(mipmaps, 0);
        open(&w);
        w.call("edit/undo", host());
        assert_eq!(disk(), before);
        w.call("edit/redo", host());
        assert_eq!(disk(), after);
        TaskContext::detached(&w.host, Some(w.id))
            .read(|p| {
                let container = &p.parts.get::<TextureBank>()?.containers()[0];
                assert_eq!(container.files()[1].tpf().unwrap().tpf.textures[0].mipmaps, mipmaps);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn split_set_preserves_other_occurrences_and_refreshes_only_the_targets_on_shift_undo_and_redo() {
        let mut binder = original();
        let mut first = package(&binder);
        let mut shifted = first.textures.remove(0);
        assert_eq!(shifted.name, "o990009_a");
        shifted.name = "O990009_A".into();
        let mut unrelated = first.textures[0].clone();
        *std::sync::Arc::make_mut(&mut unrelated.bytes).last_mut().unwrap() ^= 1;
        let other_pixels = unrelated.bytes.clone();
        let old_pixels = shifted.bytes.clone();
        let extra = Tpf { textures: vec![shifted, unrelated], ..Tpf::default() };
        binder.files[1].bytes = first.to_bytes().unwrap();
        add_package(&mut binder, extra);
        let w = world(&binder);
        open(&w);
        let path = w.folder.join("project").join(OBJECT);
        let disk = || fs::read(&path).unwrap();
        let check = || {
            let now = read_file::<Bnd4>(&disk()).unwrap().0;
            let (last, mode) = read_file::<Tpf>(&now.files.last().unwrap().bytes).unwrap();
            assert_eq!(mode, DcxType::DcxZstd);
            assert_eq!(last.textures[0].name, "O990009_A");
            assert_eq!(last.textures[1].bytes, other_pixels);
            assert_eq!(package(&now).textures[0].bytes, first.textures[0].bytes);
            let packages = [package(&now), last];
            TaskContext::detached(&w.host, Some(w.id))
                .read(|p| {
                    let container = &p.parts.get::<TextureBank>()?.containers()[0];
                    assert!(!p.documents().is_unsaved(container.doc));
                    assert_eq!(container.tpfs().count(), packages.len());
                    let mut ids = Vec::new();
                    for ((file, cached), actual) in container.tpfs().zip(packages) {
                        assert!(!file.is_modified());
                        assert_eq!(cached.textures().len(), actual.textures.len());
                        for ((id, texture), value) in cached.textures().zip(actual.textures) {
                            assert_eq!(texture.name, value.name);
                            assert_eq!(texture.bytes, value.bytes);
                            ids.push((file.id, id));
                        }
                    }
                    Ok(ids)
                })
                .unwrap()
        };
        let before = disk();
        let ids = check();
        w.call("map/variant/shift", input(&w));
        let after = disk();
        assert_ne!(before, after);
        let saved = read_file::<Bnd4>(&after).unwrap().0;
        let changed = read_file::<Tpf>(&saved.files.last().unwrap().bytes).unwrap().0;
        assert_ne!(changed.textures[0].bytes, old_pixels);
        assert_eq!(check(), ids);
        w.call("edit/undo", host());
        assert_eq!(before, disk());
        assert_eq!(check(), ids);
        w.call("edit/redo", host());
        assert_eq!(after, disk());
        assert_eq!(check(), ids);
    }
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
