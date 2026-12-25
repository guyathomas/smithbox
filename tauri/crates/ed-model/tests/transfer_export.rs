//! Data Transfer, the export to OBJ, Used By and the tool for dummies as the page uses them. What a copy does to a model and what an
//! OBJ file has in it is compared with the C# in `transfer_export_parity.rs`.

mod world;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ed_model::model_core::*;
use ed_model::transfer_export::msb_name;
use sb_contract::services::Platform;
use sb_contract::{assert_bindings, DocId, ErrorCode, ProjectType};
use sb_core::app_host::testing::ScriptedPlatform;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_msb::sdt::models::Model;
use sb_msb::sdt::parts::{Part, PartData};
use sb_msb::sdt::MapFile;
use sb_msb::Entry;
use sb_settings::ModelExportAxis;
use serde_json::{json, Value as Json};
use world::*;

const VIEW: u32 = 0;

#[test]
fn bindings() {
    assert_bindings("ed-model/transfer_export", ed_model::transfer_export::register);
}

/// c1000 is shown, and c1010 is picked, whose dummies are 100, 7 and 200. The second one hangs on a bone that c1000 doesn't have.
fn picked() -> (World, DocId, Json) {
    let mut other = model();
    other.nodes[5].name = "Wing".to_owned();
    other.dummies[1].reference_id = 7;
    other.dummies[1].parent_bone_index = 5;
    other.dummies[2].reference_id = 200;
    other.materials[0].name = "Metal".to_owned();
    other.materials[1].mtd = "N:/other/Skin2.mtd".to_owned();
    let files = [
        ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model())])),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010_1", model()), ("c1010", other)])),
    ];
    let world = World::of(ProjectType::SDT, &files, &[]);
    let doc = world.show(VIEW, "c1000").unwrap().unwrap();
    let pick = json!({ "view": VIEW, "file": world.file("c1010"), "name": null });
    world.task::<Json>("model/transfer/pick", pick).unwrap();
    let source = world.call("model/transfer/source", of_view()).unwrap();
    (world, doc, source)
}

fn of_view() -> Json {
    json!({ "view": VIEW })
}

fn copy_args(from: Json, missing_bone: &str, materials: &str) -> Json {
    let options = json!({ "missingBone": missing_bone, "idOffset": 1000, "materials": materials, "copyGx": true });
    json!({ "view": VIEW, "from": from, "options": options })
}

fn ids(world: &World, doc: DocId) -> Vec<i16> {
    world.doc(doc, |doc| doc.flver().dummies.iter().map(|dummy| dummy.reference_id).collect())
}

fn materials(world: &World, doc: DocId) -> Vec<String> {
    world.doc(doc, |doc| doc.flver().materials.iter().map(|material| material.name.clone()).collect())
}

fn bytes(world: &World, doc: DocId) -> Vec<u8> {
    world.doc(doc, |doc| doc.flver().to_bytes().unwrap())
}

#[test]
fn files_are_found_by_a_part_of_their_name() {
    let world = World::characters();
    let names = |text: &str| -> Vec<_> {
        let rows = world.rows("model/pick-file", json!({ "text": text }));
        rows.into_iter().map(|row| row.cells[0].clone()).collect()
    };
    // The game has more of them than are there
    assert_eq!(names("C100"), ["c1000", "c1001"]);
    assert_eq!(names(" C1010 "), ["c1010"]);
    assert_eq!(names(" "), [""; 0]);
}

#[test]
fn a_model_is_picked_and_copied_from() {
    let (world, doc, source) = picked();
    // The one that is named like the file, not the first
    assert_eq!(source["name"], "c1010");
    assert_eq!(source["models"], json!(["c1010_1", "c1010"]));
    assert_eq!(source["dummies"][1], json!({ "id": 7, "text": "[7] Wing / -" }));
    assert_eq!(source["materials"], json!(["Metal (Cloth.mtd, 1 textures)", "Skin (Skin2.mtd, 1 textures)"]));
    let find =
        |ids: &str| world.call::<Json>("model/transfer/find-dummies", json!({ "view": VIEW, "ids": ids })).unwrap();
    assert_eq!(find("100-200"), json!([0, 2]));
    assert_eq!(find("hand"), Json::Null);
    let target: Json = world.call("model/transfer/target", of_view()).unwrap();
    assert_eq!(
        target,
        json!({ "name": "c1000", "dummies": 3, "materials": 2, "selectedDummies": 0, "selectedMaterials": 0 })
    );

    let before = bytes(&world, doc);
    let from = json!({ "kind": "Model", "id": source["id"], "dummies": [0, 1], "materials": [0, 1] });
    let args = copy_args(from.clone(), "Skip", "ReplaceSameName");
    let plan: Json = world.call("model/transfer/plan", args.clone()).unwrap();
    assert_eq!(bytes(&world, doc), before);
    let report: Json = world.call("model/transfer/copy", args).unwrap();
    assert_eq!(plan, report);
    assert_eq!(report["skipped"], json!(["[7] needs bone Wing"]));
    assert_eq!(report["missingBones"], json!(["Wing"]));
    assert_eq!(ids(&world, doc), [100, 101, 100, 1100]);
    assert_eq!(materials(&world, doc), ["Cloth", "Skin", "Metal"]);
    assert_eq!(world.doc(doc, |doc| doc.flver().materials[1].mtd.clone()), "N:/other/Skin2.mtd");
    // Bones are found by name
    let dummy = world.doc(doc, |doc| doc.flver().dummies[3].clone());
    assert_eq!((dummy.parent_bone_index, dummy.attach_bone_index), (0, 3));
    assert!(world.is_unsaved(doc));
    assert_eq!(world.last_step(VIEW), "Copy 1 dummies and 2 materials from c1010");

    world.edit(|project| project.undo(history(VIEW)));
    assert_eq!(bytes(&world, doc), before);

    let args = copy_args(from, "TopLevel", "AddRenamed");
    world.call::<Json>("model/transfer/copy", args).unwrap();
    assert_eq!(ids(&world, doc), [100, 101, 100, 1100, 1007]);
    assert_eq!(materials(&world, doc), ["Cloth", "Skin", "Metal", "Skin_1"]);
    assert_eq!(world.doc(doc, |doc| doc.flver().dummies[4].parent_bone_index), -1);
}

/// Places in a model that isn't the picked one anymore would be those of other objects.
#[test]
fn nothing_is_copied_from_a_model_that_was_picked_before() {
    let (world, doc, source) = picked();
    let pick = json!({ "view": VIEW, "file": source["file"], "name": "c1010_1" });
    world.task::<Json>("model/transfer/pick", pick).unwrap();
    let from = json!({ "kind": "Model", "id": source["id"], "dummies": [0], "materials": [] });
    let args = copy_args(from, "Skip", "AddRenamed");
    assert_eq!(world.call::<Json>("model/transfer/plan", args.clone()).unwrap(), Json::Null);
    assert_eq!(world.call::<Json>("model/transfer/copy", args).unwrap(), Json::Null);
    assert_eq!(ids(&world, doc).len(), 3);
    let again: Json = world.call("model/transfer/source", of_view()).unwrap();
    assert_eq!(again["name"], "c1010_1");

    let pick = json!({ "view": VIEW, "file": source["file"], "name": "c9999" });
    let error = world.task::<Json>("model/transfer/pick", pick).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(error.message.contains("c9999"), "{error}");
}

#[test]
fn data_goes_through_a_file_and_the_clipboard() {
    let (world, doc) = World::with_model();
    let desk = Arc::new(ScriptedPlatform::default());
    world.host.shared.provide::<dyn Platform>(desk.clone());
    let select = json!({ "view": VIEW, "objects": world.objects(doc, ObjectKind::Dummy)[1..], "mode": "Replace" });
    world.call::<Json>("model/view/select", select).unwrap();

    let path = world.folder.join("two dummies");
    let export = |selected: bool, path: Json| {
        let args = json!({ "view": VIEW, "selectedOnly": selected, "dummies": true, "materials": true, "path": path });
        world.task::<String>("model/transfer/export", args)
    };
    let message = export(true, json!(path)).unwrap();
    let path = path.with_extension("json");
    assert_eq!(message, format!("Exported 2 dummies and 0 materials to {}.", path.display()));
    assert_eq!(export(false, Json::Null).unwrap(), "Copied 3 dummies and 2 materials to the clipboard.");
    assert_eq!(export(false, json!("relative.json")).unwrap_err().code, ErrorCode::Invalid);

    let load = |path: Json| world.task::<Json>("model/transfer/load", json!({ "view": VIEW, "path": path }));
    let loaded = || world.call::<Json>("model/transfer/loaded", of_view()).unwrap();
    assert_eq!(loaded(), Json::Null);
    load(json!(path)).unwrap();
    let file = loaded();
    let expected = json!({
        "id": file["id"], "name": "two dummies.json", "sourceModel": "c1000", "game": "SDT", "otherGame": null,
        "dummies": 2, "materials": 0,
    });
    assert_eq!(file, expected);
    load(Json::Null).unwrap();
    let clipboard = loaded();
    assert_eq!([&clipboard["name"], &clipboard["dummies"]], [&json!("the clipboard"), &json!(3)]);
    // The one before isn't there anymore
    let copy = |id: &Json| {
        let args = copy_args(json!({ "kind": "File", "id": id }), "Skip", "AddRenamed");
        world.call::<Json>("model/transfer/copy", args).unwrap()
    };
    assert_eq!(copy(&file["id"]), Json::Null);
    assert_eq!(copy(&clipboard["id"])["dummies"], 3);
    assert_eq!(ids(&world, doc), [100, 101, 100, 1100, 1101, 1100]);

    desk.write_clipboard("{ \"Format\": \"Other\" }").unwrap();
    let error = load(Json::Null).unwrap_err();
    assert_eq!(error.message, "Couldn't read the clipboard: it isn't a Data Transfer file");
    // What was loaded stays
    assert_eq!(loaded(), clipboard);
}

#[test]
fn numbers_that_no_model_can_have_are_refused() {
    let (world, _) = World::with_model();
    let path = world.folder.join("wrong.json");
    for (data, words) in [
        (json!({ "Dummies": [{ "ReferenceID": 5, "Color": [255, 256, 0, 0] }] }), ["5", "256"]),
        (json!({ "Materials": [{ "Name": "Cloth", "Textures": [{ "TilingTypeV": 9 }] }] }), ["Cloth", "9"]),
    ] {
        let mut data = data;
        data["Format"] = json!("SmithboxModelData");
        data["Version"] = json!(1);
        fs::write(&path, data.to_string()).unwrap();
        let error = world.task::<Json>("model/transfer/load", json!({ "view": VIEW, "path": path })).unwrap_err();
        assert!(words.iter().all(|word| error.message.contains(word)), "{error}");
    }
}

#[test]
fn a_view_that_is_closed_leaves_nothing_behind() {
    let world = World::characters();
    let open = || world.call::<u32>("model/view/open", json!(null)).unwrap();
    let view = open();
    let file = world.file("c1010");
    world.task::<Json>("model/transfer/pick", json!({ "view": view, "file": file, "name": null })).unwrap();
    world.task::<Json>("model/obj/pick", json!({ "view": view, "file": file })).unwrap();
    let sources = |view: u32| {
        ["model/transfer/source", "model/obj/source"]
            .map(|name| world.call::<Json>(name, json!({ "view": view })).map(|source| source.is_null()))
    };
    assert!(sources(view).iter().all(|is_none| matches!(is_none, Ok(false))));
    world.call::<Json>("model/view/close", json!({ "view": view })).unwrap();
    assert!(sources(view).iter().all(|is_none| is_none.is_err()));
    // The next one gets its number
    assert_eq!(open(), view);
    assert!(sources(view).iter().all(|is_none| matches!(is_none, Ok(true))));
}

#[test]
fn a_model_becomes_an_obj_file() {
    let (world, doc) = World::with_model();
    let source = || world.call::<Json>("model/obj/source", of_view()).unwrap();
    let export = |id: &Json, without: Json| {
        world.task::<String>("model/obj/export", json!({ "view": VIEW, "id": id, "without": without }))
    };
    assert_eq!(source(), Json::Null);
    world.call::<Json>("model/obj/use-shown", of_view()).unwrap();
    let shown = source();
    let meshes = json!([{ "material": "Skin", "vertices": 3 }, { "material": "Cloth", "vertices": 3 }]);
    assert_eq!((&shown["name"], &shown["meshes"]), (&json!("c1000"), &meshes));

    let refused = |words: &str| {
        let error = export(&shown["id"], json!([])).unwrap_err();
        assert_eq!(error.code, ErrorCode::Refused);
        assert!(error.message.contains(words), "{error}");
    };
    refused("isn't set");
    world.set(|settings| settings.ModelExport_Output_Directory = "models".to_owned());
    refused("isn't valid");
    let folder = world.folder.join("models");
    world.set(|settings| settings.ModelExport_Output_Directory = folder.display().to_string());
    refused("doesn't exist");
    fs::create_dir(&folder).unwrap();
    world.set(|settings| settings.ModelExport_UpAxis = ModelExportAxis::NegZ);
    refused("can't be the same axis");
    world.set(|settings| settings.ModelExport_UpAxis = ModelExportAxis::PosY);

    // Edits that came later are in it
    world.edit(|project| {
        let bank = project.parts.get_mut::<ModelBank>()?;
        bank.open_mut(doc)?.flver_mut().materials[0].name = "Red cloth".to_owned();
        Ok(())
    });
    let message = export(&shown["id"], json!([0])).unwrap();
    assert_eq!(message, format!("Exported OBJ file: {}", folder.join("c1000.obj").display()));
    let obj = fs::read_to_string(folder.join("c1000.obj")).unwrap();
    assert!(obj.contains("mtllib c1000.mtl\n") && obj.contains("g mesh_1\nusemtl Red_cloth\n"), "{obj}");
    assert!(!obj.contains("mesh_0"), "{obj}");
    let mtl = fs::read_to_string(folder.join("c1000.mtl")).unwrap();
    assert!(mtl.contains("newmtl Red_cloth\nKd 0.8 0.8 0.8\nmap_Kd Cloth_a.png\n"), "{mtl}");

    let pick = json!({ "view": VIEW, "file": world.file("c1010") });
    world.task::<Json>("model/obj/pick", pick).unwrap();
    assert_eq!(source()["name"], "c1010");
    refused("isn't set");
}

fn dummy_state(world: &World, ids: &str) -> Json {
    world.call("model/dummies/state", json!({ "view": VIEW, "ids": ids })).unwrap()
}

#[test]
fn dummies_are_selected_and_changed_by_their_ids() {
    let (world, doc) = World::with_model();
    let expected = json!({ "count": 3, "matching": 2, "selected": 0, "selectedIds": [] });
    assert_eq!(dummy_state(&world, "100"), expected);
    world.call::<Json>("model/dummies/select", json!({ "view": VIEW, "ids": "100" })).unwrap();
    let expected = json!({ "count": 3, "matching": 0, "selected": 2, "selectedIds": [100] });
    assert_eq!(dummy_state(&world, "5"), expected);
    // Without a match the selection stays
    world.call::<Json>("model/dummies/select", json!({ "view": VIEW, "ids": "5" })).unwrap();
    assert_eq!(dummy_state(&world, "")["selected"], 2);

    let change = |targets: Json, operation: &str, value: i32| json!({ "view": VIEW, "targets": targets, "operation": operation, "value": value });
    let plan = |args: &Json| world.call::<Json>("model/dummies/plan", args.clone()).unwrap();
    let selected = change(json!({ "kind": "Selected" }), "Offset", 1);
    let expected = json!({ "targets": 2, "changes": 2, "examples": [[100, 101]], "outOfRange": 0, "shared": 1 });
    assert_eq!(plan(&selected), expected);
    let all = change(json!({ "kind": "WithIds", "ids": "100-101" }), "Set", 101);
    assert_eq!((&plan(&all)["targets"], &plan(&all)["changes"]), (&json!(3), &json!(2)));
    let too_far = change(json!({ "kind": "WithIds", "ids": "100-101" }), "Offset", 32700);
    assert_eq!(plan(&too_far)["outOfRange"], 3);
    assert!(world.call::<Json>("model/dummies/change", too_far).is_err());
    assert_eq!(ids(&world, doc), [100, 101, 100]);

    world.call::<Json>("model/dummies/change", selected).unwrap();
    assert_eq!(ids(&world, doc), [101, 101, 101]);
    world.edit(|project| project.undo(history(VIEW)));
    assert_eq!(ids(&world, doc), [100, 101, 100]);
}

fn map(parts: &[(&str, &str, PartData)]) -> Vec<u8> {
    let mut map = MapFile::default();
    let part = |(name, model, data): &(&str, &str, PartData)| Part {
        name: (*name).to_owned(),
        model_name: Some((*model).to_owned()),
        data: data.clone(),
        ..Part::new_of(0)
    };
    map.parts.entries = parts.iter().map(part).collect();
    // Each part has its model in the file
    let names: std::collections::BTreeSet<_> = parts.iter().map(|(_, model, _)| *model).collect();
    map.models.entries = names
        .into_iter()
        // Any kind will do
        .map(|name| Model { name: name.to_owned(), ..Model::new_of(0) })
        .collect();
    map.to_bytes().unwrap()
}

#[test]
fn the_maps_say_where_a_model_is() {
    let enemy = || PartData::Enemy(Default::default());
    let dummy = || PartData::DummyEnemy(Default::default());
    let first =
        map(&[("c1000_0001", "c1000", enemy()), ("c1000_0000", "C1000", dummy()), ("c1010_0000", "c1010", enemy())]);
    let second = map(&[("c1000_0000", "c1000", enemy())]);
    let edited = map(&[("c1010_0000", "c1010", enemy())]);
    let world = World::of(
        ProjectType::SDT,
        &[
            ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model())])),
            ("map/mapstudio/m10_00_00_00.msb.dcx", first),
            ("map/mapstudio/m11_00_00_00.msb.dcx", second),
        ],
        &[("map/mapstudio/m11_00_00_00.msb.dcx", edited)],
    );
    world.show(VIEW, "c1000").unwrap();
    assert_eq!(world.call::<Json>("model/used-by/name", of_view()).unwrap(), "c1000");
    let index = |vanilla: bool| world.call::<Json>("model/used-by/index", json!({ "vanilla": vanilla })).unwrap();
    assert_eq!(index(false), Json::Null);
    let counts: Json = world.task("model/used-by/read", json!({ "vanilla": false })).unwrap();
    assert_eq!(counts, json!({ "id": counts["id"], "parts": 4, "maps": 2, "models": 2 }));
    assert_eq!((index(false), index(true)), (counts.clone(), Json::Null));

    let found = |vanilla: bool, model: &str, loose: bool| {
        world
            .call::<Json>("model/used-by/found", json!({ "vanilla": vanilla, "model": model, "loose": loose }))
            .unwrap()
    };
    assert_eq!(found(false, " C1000 ", false), json!({ "id": counts["id"], "parts": 2, "maps": 1, "models": 1 }));
    assert_eq!(found(false, "c10", false)["parts"], 0);
    assert_eq!(found(false, "c10", true)["parts"], 4);

    let rows = |open: Json| {
        let args = json!({ "id": counts["id"], "vanilla": false, "model": "c1000", "loose": false, "open": open });
        world.rows("model/used-by", args)
    };
    let closed = rows(json!([]));
    assert_eq!(closed.len(), 1);
    assert_eq!([&closed[0].cells[0], &closed[0].cells[2]], ["m10_00_00_00", "2"]);
    assert_eq!((closed[0].open, &closed[0].cells[3][..]), (Some(false), "map/load/m10_00_00_00"));
    let open = rows(json!([closed[0].id]));
    let parts: Vec<_> = open[1..].iter().map(|row| (row.depth, row.cells.join(" "))).collect();
    let expected = [
        "c1000_0000 DummyEnemy map/select/m10_00_00_00/c1000_0000/Part",
        "c1000_0001 Enemy map/select/m10_00_00_00/c1000_0001/Part",
    ];
    assert_eq!(parts, expected.map(|part| (1, part.to_owned())));

    // The maps of the game, without the changes of the project
    world.task::<Json>("model/used-by/read", json!({ "vanilla": true })).unwrap();
    assert_eq!(found(true, "c1000", false)["parts"], 3);
}

#[test]
fn map_pieces_have_another_name_in_a_map() {
    let of = |game, name: &str| msb_name(game, name, Some("m10_00_00_00"));
    assert_eq!(of(ProjectType::ER, "m10_00_00_00_001000"), "m001000");
    // From the folder of another map
    assert_eq!(of(ProjectType::ER, "m11_00_00_00_001000"), "m001000");
    assert_eq!(of(ProjectType::ER, "m11_00_00_00_1000"), "m11_00_00_00_1000");
    assert_eq!(of(ProjectType::DS1R, "m1000B0A10"), "m1000B0");
    assert_eq!(of(ProjectType::DS1, "m1000B0"), "m1000B0");
    assert_eq!(of(ProjectType::DS2S, "m10_00_00_00_001000"), "m10_00_00_00_001000");
    assert_eq!(msb_name(ProjectType::ER, "c1000", None), "c1000");
}

/// A map for the browser test, beside the models that `ui_lists.rs` makes: `UPDATE_FIXTURES=1`.
#[test]
fn the_map_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project/game/map/mapstudio");
    let enemy = || PartData::Enemy(Default::default());
    let data =
        map(&[("c1000_0000", "c1000", enemy()), ("c1000_0001", "c1000", enemy()), ("c1010_0000", "c1010", enemy())]);
    let path = folder.join("m10_00_00_00.msb.dcx");
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        fs::create_dir_all(&folder).unwrap();
        fs::write(&path, &data).unwrap();
    }
    assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
}
