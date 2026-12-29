#[allow(dead_code)] // This test needs the camera, without drawing a frame.
#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;
mod support;

use ed_map::session::MapSession;
use ed_model::model_core::{self, ModelBank, ModelList};
use sb_containers::{binder::FileFlags, read_file, BinderFile, Bnd4, Bxf4};
use sb_contract::{ProjectType, TaskContext};
use sb_io::{SoulsFile, Vector3};
use sb_msb::ds3::{models::Model, parts::Part, MapFile};
use sb_msb::Entry;
use sb_settings::Settings;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use support::{World, MAP};

const TARGET: &str = "m11_00_00_00";

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/transfer", ed_maptools::transfer::register);
}

fn write(folder: &Path, path: &str, data: &[u8]) {
    let file = folder.join(path.trim_start_matches('/'));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, data).unwrap();
}

fn make_map(mixed_case: bool) -> Vec<u8> {
    let mut map = MapFile::default();
    let mut model = Model::new_of(0);
    model.name = "m000007".into();
    for i in [0, 1] {
        let mut part = Part::new_of(0);
        part.name = format!("m000007_{i:04}");
        part.model_name = Some(if mixed_case && i == 1 { "M000007".into() } else { model.name.clone() });
        part.position.x = i as f32;
        map.parts.entries.push(part);
    }
    map.models.entries.push(model);
    if mixed_case {
        let mut alternate = Model::new_of(0);
        alternate.name = "M000007".into();
        map.models.entries.push(alternate);
    }
    map.to_bytes().unwrap()
}

fn world() -> World {
    with_source_case(false)
}

fn with_source_case(mixed_case: bool) -> World {
    World::with_project(ProjectType::DS3, |project| {
        for map in [MAP, TARGET] {
            write(project, &format!("/map/mapstudio/{map}.msb.dcx"), &make_map(mixed_case && map == MAP));
            let mut model = Bnd4 { version: "07D7R6".into(), ..Bnd4::default() };
            model.files.push(BinderFile::new(
                FileFlags::FLAG1,
                0,
                Some(format!(r"N:\map\{map}\{map}_000007.flver")),
                include_bytes!("fixtures/transfer/model.flver").to_vec(),
            ));
            write(project, &format!("map/{map}/{map}_000007.mapbnd.dcx"), &model.to_bytes().unwrap());
        }
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transfer");
        for stem in ["m10/m10_0000", "m11/m11_0000", "m12/m12_0001"] {
            for ext in ["tpfbhd", "tpfbdt"] {
                let path = format!("map/{stem}.{ext}");
                write(project, &path, &fs::read(fixture.join(&path)).unwrap());
            }
        }
    })
}

fn page(world: &World, source: Value) -> Value {
    world.call("map/transfer/parts", json!({"source":source,"view":0,"filter":"","start":0,"count":20}))
}

#[test]
fn duplicate_to_another_map_ports_a_shared_model_once_and_undo_keeps_the_file() {
    let w = with_source_case(true);
    w.open(&[MAP, TARGET]);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    model_core::load(&cx).unwrap();
    // With no mounted viewport, the same preference leaves the copies in place.
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_PartTransfer_Move_To_Orb = true);
    let in_model_editor = |name: &str| {
        cx.read(|project| {
            let bank = project.parts.get::<ModelBank>()?;
            Ok(bank.list(ModelList::MapPieces).filter(|entry| entry.name == name).count())
        })
        .unwrap()
    };
    let maps = page(&w, Value::Null);
    let find = |name: &str| maps["maps"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap().clone();
    let source = find(MAP);
    let target = find(TARGET);
    let parts = page(&w, source["id"].clone());
    assert_eq!(parts["rows"].as_array().unwrap().len(), 2);
    assert_eq!(parts["rows"][1]["model"], "M000007");
    let plan = w.call(
        "map/transfer/preview",
        json!({
            "view":0,"source":source["id"],"source_version":source["version"],
            "target":target["id"],"target_version":target["version"],"objects":parts["matching"]
        }),
    );
    assert_eq!(plan["models"].as_array().unwrap().len(), 1);
    assert_eq!(plan["transferable"], 2);
    assert_eq!(plan["models"][0][1]["target_stem"], "m11_00_00_00_000008");
    let mut forged = plan["models"][0][1].clone();
    forged["target_path"] = json!("/map/elsewhere.mapbnd.dcx");
    assert!(w.try_call("map/transfer/piece", json!({"plan":forged,"assign":null})).is_err());
    assert_eq!(in_model_editor("m11_00_00_00_000008"), 0);
    let report = w.call("map/transfer/duplicate", plan.clone());
    assert_eq!(report["failed"], json!({}));
    assert_eq!(report["parts"].as_array().unwrap().len(), 2);
    assert_eq!(report["files"].as_array().unwrap().len(), 1);
    assert_eq!(in_model_editor("m11_00_00_00_000008"), 1);
    let path = w.folder.join("project").join(report["files"][0].as_str().unwrap().trim_start_matches('/'));
    let copy = read_file::<Bnd4>(&fs::read(&path).unwrap()).unwrap().0;
    assert_eq!(copy.files[0].name.as_deref(), Some(r"N:\map\m11_00_00_00\m11_00_00_00_000008.flver"));
    let rows = || page(&w, target["id"].clone())["rows"].as_array().unwrap().clone();
    assert_eq!(rows().iter().filter(|r| r["model"] == "m000008").count(), 2);
    assert!(w.try_call("map/transfer/duplicate", plan).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(rows().len(), 2);
    assert!(path.is_file());
    w.call("edit/redo", json!({"editor":"map","view":0}));
    assert_eq!(rows().len(), 4);
    let next = w.call(
        "map/transfer/plan",
        json!({"source_map":MAP,"stem":"m10_00_00_00_000007","target":TARGET,"number":null}),
    );
    assert_eq!(next["target_stem"], "m11_00_00_00_000009");
    w.call("map/transfer/piece", json!({"plan":next,"assign":null}));
    assert_eq!(in_model_editor("m11_00_00_00_000009"), 1);
    assert_eq!(in_model_editor("m11_00_00_00_000008"), 1);
}

#[test]
fn a_changed_selection_or_an_external_model_cannot_publish_a_piece_or_edit_the_map() {
    let w = world();
    w.open(&[MAP, TARGET]);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    model_core::load(&cx).unwrap();
    let maps = page(&w, Value::Null);
    let target = maps["maps"].as_array().unwrap().iter().find(|m| m["name"] == TARGET).unwrap();
    let id = &target["id"];
    let before = page(&w, id.clone());
    let objects = &before["matching"];
    assert_eq!(objects.as_array().unwrap().len(), 2);
    let select = |ids: &Value| {
        w.call("map/select", json!({"view":0,"objects":ids,"mode":"Replace"}));
    };
    select(objects);
    let plan = w.call(
        "map/transfer/plan",
        json!({"source_map":MAP,"stem":"m10_00_00_00_000007","target":TARGET,"number":null}),
    );
    let run = || {
        w.try_call(
            "map/transfer/piece",
            json!({
                "plan":plan,"assign":{"view":0,"doc":id,"version":target["version"],"objects":objects}
            }),
        )
    };
    let path = w.folder.join("project").join(plan["target_path"].as_str().unwrap().trim_start_matches('/'));
    let unchanged = || {
        assert!(!path.exists());
        let current = page(&w, id.clone());
        assert_eq!(
            current["maps"].as_array().unwrap().iter().find(|m| &m["id"] == id).unwrap()["version"],
            target["version"]
        );
        for row in current["rows"].as_array().unwrap() {
            assert_eq!(row["model"], "m000007");
        }
        cx.read(|project| {
            let model = project.parts.get::<sb_project::project_model::ProjectModel>()?;
            let file = sb_project::vfs::VfsPath::new(plan["target_path"].as_str().unwrap())?;
            assert!(model.locator.find(&file).is_none());
            let bank = project.parts.get::<ModelBank>()?;
            assert!(!bank.list(ModelList::MapPieces).any(|entry| entry.path == file));
            Ok(())
        })
        .unwrap();
    };
    select(&json!([objects[0]]));
    assert!(run().is_err());
    unchanged();
    select(objects);
    assert_eq!(page(&w, id.clone())["selected_pieces"], *objects);
    let plain = path.with_extension("");
    fs::write(&plain, b"belongs to another save").unwrap();
    assert!(run().is_err());
    assert_eq!(fs::read(&plain).unwrap(), b"belongs to another save");
    unchanged();
    fs::rename(&plain, plain.with_extension("old")).unwrap();
    run().unwrap();
    assert!(path.is_file());
    assert!(page(&w, id.clone())["rows"].as_array().unwrap().iter().all(|row| row["model"] == plan["model"]));
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert!(path.is_file());
    assert!(page(&w, id.clone())["rows"].as_array().unwrap().iter().all(|row| row["model"] == "m000007"));
}

#[test]
fn the_model_browser_ports_only_to_the_selected_pieces_of_one_unchanged_map() {
    let w = world();
    w.open(&[MAP, TARGET]);
    let maps = page(&w, Value::Null);
    let map = |name: &str| maps["maps"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap()["id"].clone();
    let first = page(&w, map(MAP))["matching"][0].clone();
    let target = map(TARGET);
    let pieces = page(&w, target.clone())["matching"].clone();
    let select = |objects: &Value| {
        w.call("map/select", json!({"view":0,"objects":objects,"mode":"Replace"}));
        w.call("map/browser/models", json!(0))["stamp"].clone()
    };
    let args = |selection: Value| {
        json!({
            "folder":MAP,"piece":"m10_00_00_00_000007","map":TARGET,"number":"000091",
            "textures":{"kind":"None"},"selection":selection
        })
    };
    let mixed = select(&json!([pieces[0], first]));
    assert!(w.try_call("map/piece-port/plan", args(mixed)).is_err());
    let original = select(&pieces);
    assert_eq!(w.call("map/piece-port/plan", args(original.clone()))["modelName"], "m000091");
    let current = select(&json!([pieces[1]]));
    assert!(w.try_call("map/piece-port/run", args(original)).is_err());
    let file = w.folder.join("project/map/m11_00_00_00/m11_00_00_00_000091.mapbnd.dcx");
    assert!(!file.exists());
    let report = w.call("map/piece-port/run", args(current));
    assert_eq!(report["modelName"], "m000091");
    assert!(file.is_file());
    let models = || {
        let rows = page(&w, target.clone());
        rows["rows"].as_array().unwrap().iter().map(|row| row["model"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(models(), [json!("m000007"), json!("m000091")]);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(models(), [json!("m000007"), json!("m000007")]);
    assert!(file.is_file());
}

#[test]
fn the_parts_tab_moves_the_copies_as_a_group_to_the_placement_orb() {
    let w = world();
    if !editor::with_card(&w.host) {
        return;
    }
    w.open(&[MAP, TARGET]);
    let id = serde_json::from_value(w.call("map/viewport/open", json!({"view":0}))).unwrap();
    w.host.shared.update::<Settings, _>(|s| {
        s.map_editor.MapEditor_PartTransfer_Move_To_Orb = true;
        s.map_editor.PlacementOrb_Distance = 17.0;
        s.map_editor.Toolbar_Duplicate_Randomise_Rotation = true;
    });
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let (source, root, orb) = cx
        .read(|p| {
            let maps = p.parts.get::<MapSession>()?;
            Ok((maps.find(MAP).unwrap().id(), maps.find(TARGET).unwrap().root(), ed_map::scene::placement(p, 0)?))
        })
        .unwrap();
    w.call("map/select", json!({"view":0, "objects":[root], "mode":"Replace"}));
    let parts = page(&w, json!(source))["matching"].clone();
    let mut args = json!({"view":0,"source":source,"parts":parts,"textures":{"kind":"None"}});
    args["plan"] = w.call("map/part-transfer/plan", args.clone());
    w.call("map/part-transfer/run", args);
    let copies = || {
        cx.read(|p| {
            let map = p.parts.get::<MapSession>()?.find(TARGET).unwrap();
            let places = ed_map::entities::Places::of(p, map);
            let mut points = Vec::new();
            for &id in map.objects() {
                if matches!(map.value(id, "ModelName"), Ok(sb_fields::Value::String(name)) if name == "m000008") {
                    assert_eq!(map.value(id, "Rotation")?, sb_fields::Value::Vector3(Vector3::ZERO));
                    points.push(places.world_matrix(id)?.translation());
                }
            }
            Ok(points)
        })
        .unwrap()
    };
    let points = copies();
    assert_eq!(points.len(), 2);
    assert!(((points[0] + points[1]) * 0.5 - orb).length() < 0.001);
    assert!(((points[1] - points[0]).length() - 1.).abs() < 0.001);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert!(copies().is_empty());
    w.call("edit/redo", json!({"editor":"map","view":0}));
    assert_eq!(copies(), points);
    editor::release(&w.host, id, || cx.edit(|p| sb_render::editor::release(p, id))).unwrap();
}

#[test]
fn copy_rechecks_choices_and_publishes_both_halves_with_the_low_detail_texture() {
    let w = world();
    // Metadata with the texture's stem is neither a texture nor a naming
    // template, even when it appears first in the target binder.
    let path = |ext: &str| w.folder.join(format!("project/map/m10/m10_0000.{ext}"));
    let read = |ext: &str| fs::read(path(ext)).unwrap();
    let mut original = Bxf4::read(&read("tpfbhd"), &read("tpfbdt")).unwrap();
    original.files.insert(0, BinderFile::new(FileFlags::FLAG1, 1, Some("brick.txt".into()), b"notes".to_vec()));
    let (header, data) = original.write().unwrap();
    fs::write(path("tpfbhd"), header).unwrap();
    fs::write(path("tpfbdt"), data).unwrap();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    ed_texture::bank::load(&cx).unwrap();
    let args = json!({"view":0,"target":MAP,"origin":{"Piece":{"asset_map":MAP,"stem":"m10_00_00_00_000007"}}});
    let scan = w.call("map/transfer/scan", args.clone());
    assert_eq!(scan["missing"].as_array().unwrap().len(), 2, "{scan}");
    let choice = json!({"name":"brick","source":"/map/m11/m11_0000.tpfbhd"});
    let request = json!({"view":0,"id":scan["id"],"targets":scan["target_binders"],"requests":[choice],"confirmed":[]});
    assert_eq!(w.call("map/transfer/dirty", request.clone()), json!([]));
    let mut invalid = request.clone();
    invalid["requests"][0]["source"] = json!("/map/m12/m12_0001.tpfbhd");
    assert!(w.try_call("map/transfer/copy", invalid).is_err());
    let report = w.call("map/transfer/copy", request.clone());
    assert_eq!(report["errors"], json!([]));
    assert_eq!(report["report"]["failed"], json!([]));
    assert_eq!(report["added"], 1);
    assert_eq!(report["low_detail"], 1);
    assert!(w.try_call("map/transfer/copy", request).is_err());
    let binder = Bxf4::read(&read("tpfbhd"), &read("tpfbdt")).unwrap();
    assert_eq!(binder.files.len(), 4);
    assert_eq!(binder.files[0].bytes, b"notes");
    assert_eq!(binder.files[2].name.as_deref(), Some(r"N:\map\m10\brick.tpf"));
    assert_eq!(binder.files[3].name.as_deref(), Some(r"N:\map\m10\brick_l.tpf"));
    assert_eq!(binder.files[3].id, 14);
    let after = w.call("map/transfer/scan", args);
    assert_eq!(after["present_count"], 2);
    assert_eq!(after["missing"].as_array().unwrap().len(), 1);
}

#[test]
fn confirmation_is_for_one_revision_and_a_held_primary_gets_no_unrequested_companion() {
    use ed_texture::bank::{self, TextureBank};
    use ed_texture::edit::{self, EditTextures, TextureChange, TextureViews};
    use sb_edit::Edit;
    use sb_project::vfs::VfsPath;
    let w = world();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    bank::load(&cx).unwrap();
    let args = json!({"view":0,"target":MAP,"origin":{"Piece":{"asset_map":MAP,"stem":"m10_00_00_00_000007"}}});
    let scan = w.call("map/transfer/scan", args);
    let path = VfsPath::new("/map/m10/m10_0000.tpfbhd").unwrap();
    let doc = bank::open(&cx, &path).unwrap();
    let rename = |name: &str| {
        cx.edit(|project| {
            let id = project.parts.get::<TextureBank>()?.container(doc)?.files()[0].id;
            let view = project.parts.get::<TextureViews>()?.active();
            project.execute(
                edit::history(view),
                Box::new(EditTextures::new(
                    view,
                    "Rename",
                    vec![TextureChange::RenameTpf(id, format!(r"N:\map\m10\{name}.tpf").into())],
                )),
            )?;
            Ok(())
        })
        .unwrap()
    };
    let mut request = json!({"view":0,"id":scan["id"],"targets":scan["target_binders"],
        "requests":[{"name":"brick","source":"/map/m11/m11_0000.tpfbhd"}],"confirmed":[]});
    rename("earlier");
    assert!(w.try_call("map/transfer/copy", request.clone()).is_err());
    let dirty = || w.call("map/transfer/dirty", json!({"view":0,"id":scan["id"],"targets":scan["target_binders"]}));
    request["confirmed"] = dirty();
    assert_eq!(request["confirmed"][0]["doc"], json!(doc));
    rename("brick");
    assert!(w.try_call("map/transfer/copy", request.clone()).is_err());
    request["confirmed"] = dirty();
    let report = w.call("map/transfer/copy", request);
    assert_eq!(report["added"], 0);
    assert_eq!(report["skipped"], json!(["brick"]));
    assert_eq!(report["low_detail"], 0);
    assert_eq!(report["report"]["saved"], json!([]));
    assert!(cx.read(|p| Ok(p.documents().is_unsaved(doc))).unwrap());
}
