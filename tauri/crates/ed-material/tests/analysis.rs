//! The search through all materials with its edits, the checks, what is told of one material, and files with several.

mod common;

use std::collections::BTreeMap;
use std::fs;

use common::{matbin_param, World};
use ed_material::edit::{history, EditMaterials};
use ed_material::material::{key_of, Change, Entry, EntryField, EntryList, Field, FieldValue, Material, Value};
use sb_assets::matbin::{ParamValue, Sampler};
use sb_assets::{mtd, Matbin, Mtd};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_edit::Edit;
use sb_io::{SoulsFile, Vector2};
use serde_json::{json, Value as Json};

const FOLDER: &str = r"N:\GR\data\INTERROOT_win64\material\matbin\";

fn matbin(name: &str, shader: &str, params: &[(&str, ParamValue)], samplers: &[(&str, &str)]) -> (String, Vec<u8>) {
    let sampler = |(name, path): &(&str, &str)| Sampler {
        r#type: (*name).to_owned(),
        path: (*path).to_owned(),
        key: key_of(name),
        unk14: Vector2::default(),
    };
    let source_path = format!(r"N:\GR\data\mtd\{name}.matxml");
    let material = Matbin {
        shader_path: format!(r"N:\GR\shader\{shader}.spx"),
        key: key_of(&source_path),
        source_path,
        params: params.iter().map(|(name, value)| matbin_param(name, value.clone())).collect(),
        samplers: samplers.iter().map(sampler).collect(),
    };
    (format!("{FOLDER}{name}.matbin"), material.to_bytes().unwrap())
}

fn binder(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Vec<u8> {
    let file = |(id, (name, bytes))| BinderFile::new(FileFlags::FLAG1, id, Some(name), bytes);
    Bnd4 { files: (0..).zip(files).map(file).collect(), ..Bnd4::default() }.to_bytes().unwrap()
}

/// Two binders with MATBINs, the second only in the project, and one with an MTD.
fn world() -> World {
    use ParamValue::*;
    let skin = |emissive, color| {
        let params = [("g_Emissive", Float(emissive)), ("g_Color", Float3(color)), ("g_Mode", Int(2))];
        matbin("Skin", "C_Skin", &params, &[("Albedo", r"N:\tex\skin_a.tif"), ("Normal", r"N:\tex\skin_n.tif")])
    };
    let rock = || matbin("Rock", "M_Rock", &[("g_Emissive", Float(0.5)), ("g_Snow", Bool(true))], &[("Albedo", "")]);
    let old = |name: &str| matbin(name, "M_Rock", &[("g_Emissive", Float(9.0))], &[("Albedo", "")]);
    let mtd = Mtd {
        shader_path: String::new(),
        params: vec![mtd::Param { name: "g_Emissive".to_owned(), value: mtd::ParamValue::Float(1.0) }],
        ..Mtd::default()
    };
    let files = [
        ("game/material/allmaterial.matbinbnd.dcx", binder([skin(1.0, [1.0; 3]), rock(), old("Gone")])),
        ("project/material/allmaterial.matbinbnd.dcx", binder([skin(1.5, [1.0, 0.25, 0.0]), rock()])),
        ("project/material/allmaterial_dlc01.matbinbnd.dcx", binder([old("Extra"), old("rock")])),
        ("project/mtd/allmaterialbnd.mtdbnd.dcx", binder([(r"N:\mtd\Old.mtd".to_owned(), mtd.to_bytes().unwrap())])),
    ];
    World::new(
        ProjectType::ER,
        &files.into_iter().map(|(path, data)| (path.to_owned(), data)).collect::<BTreeMap<_, _>>(),
    )
}

fn doc(world: &World, name: &str) -> Json {
    let binders = world.get("material/binders", json!(null));
    binders.as_array().unwrap().iter().find(|binder| binder["name"] == name).unwrap()["doc"].clone()
}

fn search(world: &World, query: Json) -> Json {
    world.get("material/search", json!({ "view": 0, "binder": null, "query": query }))
}

fn labels(found: &Json) -> Vec<&str> {
    found["hits"].as_array().unwrap().iter().map(|hit| hit["label"].as_str().unwrap()).collect()
}

#[test]
fn a_search_goes_through_the_binders_of_a_tab() {
    let world = world();
    world.get("material/view/select-source", json!({ "view": 0, "source": "MATBIN" }));
    let found = search(&world, json!({ "entry": "EMISSIVE" }));
    let expected =
        ["Extra · g_Emissive = 9", "rock · g_Emissive = 9", "Skin · g_Emissive = 1.5", "Rock · g_Emissive = 0.5"];
    assert_eq!(labels(&found), expected);
    assert_eq!((&found["total"], &found["materials"]), (&json!(4), &json!(4)));
    assert_eq!((&found["params"], &found["paths"]), (&json!(4), &json!(0)));
    let skin = world.file("Skin");
    assert_eq!(found["hits"][2], json!({ "file": skin, "entry": "g_Emissive", "label": expected[2] }));

    let greater = json!({ "value": "1", "comparison": "greaterThan" });
    assert_eq!(search(&world, greater)["total"], 4);
    let of_shader = search(&world, json!({ "shader": "skin", "path": "_N.TIF" }));
    assert_eq!(labels(&of_shader), [r"Skin · Normal = N:\tex\skin_n.tif"]);
    assert_eq!((&of_shader["params"], &of_shader["paths"]), (&json!(0), &json!(1)));
    let materials = search(&world, json!({ "material": "rock" }));
    assert_eq!((labels(&materials), &materials["hits"][0]["entry"]), (vec!["rock", "Rock"], &Json::Null));

    let dlc = json!({ "view": 0, "binder": doc(&world, "allmaterial_dlc01"), "query": { "entry": "Emissive" } });
    assert_eq!(world.get("material/search", dlc)["total"], 2);
    world.get("material/view/select-source", json!({ "view": 0, "source": "MTD" }));
    assert_eq!(labels(&search(&world, json!({ "entry": "Emissive" }))), ["Old · g_Emissive = 1"]);

    let refused = world.call("material/search", json!({ "view": 0, "binder": null, "query": { "material": " " } }));
    assert_eq!(refused.unwrap_err().code, ErrorCode::Invalid);
    let gone = world.call("material/search", json!({ "view": 0, "binder": 999, "query": { "entry": "a" } }));
    assert_eq!(gone.unwrap_err().code, ErrorCode::NotFound);
}

fn values(world: &World, name: &str) -> Vec<Option<Value>> {
    ["Skin", "Rock", "Extra"]
        .map(|file| {
            let material = world.material(world.file(file));
            let mut params = material.list(EntryList::Params).filter(|param| param.name() == name);
            params.next().and_then(|param| param.value())
        })
        .into()
}

#[test]
fn the_values_that_were_found_are_edited_in_one_step() {
    let world = world();
    world.get("material/view/select-source", json!({ "view": 0, "source": "MATBIN" }));
    search(&world, json!({ "entry": "g_", "material": "k" }));
    let before = values(&world, "g_Emissive");
    let edit = |operation: &str, input: &str| {
        world.call("material/search/edit-values", json!({ "view": 0, "operation": operation, "input": input }))
    };
    let float = |value: f32| Some(Value::Floats(vec![value]));
    // The flag can't be multiplied
    assert_eq!(edit("multiply", "2").unwrap(), json!({ "changed": 5, "skipped": 1 }));
    assert_eq!(values(&world, "g_Emissive"), [float(3.0), float(1.0), float(9.0)]);
    assert_eq!(values(&world, "g_Color")[0], Some(Value::Floats(vec![2.0, 0.5, 0.0])));
    assert_eq!(values(&world, "g_Mode")[0], Some(Value::Ints(vec![4])));
    let steps = world.edit(|project| Ok(project.steps(history(0)).undo[0].name.clone())).unwrap();
    assert_eq!(steps, "Edit the values found in 3 materials");
    world.undo();
    assert_eq!(values(&world, "g_Emissive"), before);
    assert!(world.unsaved().is_empty());
    world.redo();
    assert_eq!(values(&world, "g_Emissive")[0], float(3.0));

    // One component for each fits only the colour, and what fits nothing is no step
    assert_eq!(edit("set", "1, 2, 3").unwrap(), json!({ "changed": 1, "skipped": 5 }));
    assert_eq!(edit("add", "1, 2").unwrap(), json!({ "changed": 0, "skipped": 6 }));
    assert_eq!(world.edit(|project| Ok(project.steps(history(0)).undo.len())).unwrap(), 2);
    assert_eq!(edit("set", " ").unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn entries_are_found_again_after_they_moved() {
    let world = world();
    let skin = world.file("Skin");
    world.get("material/view/select-source", json!({ "view": 0, "source": "MATBIN" }));
    search(&world, json!({ "entry": "g_" }));
    let change = |file: u32, changes: Vec<Change>| {
        let action = EditMaterials::of("Edit", file, changes).unwrap();
        world.edit(|project| project.execute(history(0), Box::new(action)).map(drop)).unwrap();
    };
    // One goes from before the others, one gets another name, and one of the files goes
    let name = Field::Entry(EntryList::Params, 0, EntryField::Name);
    let renamed = Change::Set(name, FieldValue::Text("renamed".to_owned()));
    change(skin, vec![Change::Remove(EntryList::Params, 0), renamed]);
    world.run("material/file/delete", json!({ "view": 0, "file": world.file("Extra") }));
    let edit = json!({ "view": 0, "operation": "add", "input": "1" });
    assert_eq!(world.get("material/search/edit-values", edit.clone()), json!({ "changed": 3, "skipped": 4 }));
    let Material::Matbin(matbin) = world.material(skin) else { panic!() };
    assert_eq!(matbin.params[0].value, ParamValue::Float3([1.0, 0.25, 0.0]), "it has another name now");
    assert_eq!(matbin.params[1].value, ParamValue::Int(3));

    // Each view has its own results, and they don't outlive the materials
    let other = world.get("material/view/open", json!(null));
    let in_other = json!({ "view": other, "operation": "add", "input": "1" });
    assert_eq!(world.get("material/search/edit-values", in_other), json!({ "changed": 0, "skipped": 0 }));
    world.load().unwrap();
    assert_eq!(world.get("material/search/edit-values", edit), json!({ "changed": 0, "skipped": 0 }));
}

/// Each is edited once, also when they are found again by their name.
#[test]
fn entries_with_the_same_name_are_all_edited() {
    let world = world();
    let skin = world.file("Skin");
    let param = |name: &str, value: i32| Entry::MatbinParam(matbin_param(name, ParamValue::Int(value)));
    let change = |changes: Vec<Change>| {
        let action = EditMaterials::of("Edit", skin, changes).unwrap();
        world.edit(|project| project.execute(history(0), Box::new(action)).map(drop)).unwrap();
    };
    let insert = |name: &str, value: i32| Change::Insert(EntryList::Params, 0, param(name, value));
    change(vec![insert("twin", 30), insert("twin", 20), insert("twin", 10)]);
    world.get("material/view/select-source", json!({ "view": 0, "source": "MATBIN" }));
    search(&world, json!({ "entry": "twin" }));
    let edit = || world.get("material/search/edit-values", json!({ "view": 0, "operation": "add", "input": "1" }));
    let twins = || {
        let material = world.material(skin);
        let twins = material.list(EntryList::Params).filter(|entry| entry.name() == "twin");
        twins.map(|entry| entry.value().unwrap().text()).collect::<Vec<_>>()
    };
    change(vec![insert("other", 0)]);
    assert_eq!(edit(), json!({ "changed": 3, "skipped": 0 }));
    assert_eq!(twins(), ["11", "21", "31"]);
    change(vec![Change::Remove(EntryList::Params, 1)]);
    assert_eq!(edit(), json!({ "changed": 2, "skipped": 1 }));
    assert_eq!(twins(), ["22", "32"]);
}

#[test]
fn a_new_view_has_no_results_of_a_closed_one() {
    let world = world();
    assert_eq!(world.get("material/view/open", json!(null)), json!(1));
    world.get("material/view/select-source", json!({ "view": 1, "source": "MATBIN" }));
    world.get("material/search", json!({ "view": 1, "binder": null, "query": { "entry": "g_" } }));
    world.get("material/view/close", json!({ "view": 1 }));
    assert_eq!(world.get("material/view/open", json!(null)), json!(1));
    let edit = json!({ "view": 1, "operation": "add", "input": "1" });
    assert_eq!(world.get("material/search/edit-values", edit), json!({ "changed": 0, "skipped": 0 }));
    assert!(world.unsaved().is_empty());
}

#[test]
fn the_paths_that_were_found_are_edited_in_one_step() {
    let world = world();
    world.get("material/view/select-source", json!({ "view": 0, "source": "MATBIN" }));
    search(&world, json!({ "path": "tex", "entry": "a" }));
    let edit = |find: &str, replace: &str| {
        world.call("material/search/edit-paths", json!({ "view": 0, "find": find, "replace": replace }))
    };
    let paths = || {
        let Material::Matbin(matbin) = world.material(world.file("Skin")) else { panic!() };
        matbin.samplers.into_iter().map(|sampler| sampler.path).collect::<Vec<_>>()
    };
    let before = paths();
    assert_eq!(edit("SKIN", "body").unwrap(), json!({ "changed": 2, "skipped": 0 }));
    assert_eq!(paths(), [r"N:\tex\body_a.tif", r"N:\tex\body_n.tif"]);
    assert_eq!(edit("_n", "_m").unwrap(), json!({ "changed": 1, "skipped": 1 }));
    assert_eq!(edit("nowhere", "").unwrap(), json!({ "changed": 0, "skipped": 2 }));
    assert_eq!(edit("", "x").unwrap_err().code, ErrorCode::Invalid);
    // It has no params to edit
    let values = json!({ "view": 0, "operation": "add", "input": "1" });
    assert_eq!(world.get("material/search/edit-values", values), json!({ "changed": 0, "skipped": 0 }));
    world.undo();
    world.undo();
    assert_eq!(paths(), before);
}

fn check(world: &World, scope: Json) -> (u64, u64, Vec<(String, String, String)>) {
    let found = world.get("material/check", json!({ "scope": scope }));
    let text = |problem: &Json, name: &str| problem[name].as_str().unwrap().to_owned();
    let problems = found["problems"].as_array().unwrap().iter();
    let problems = problems.map(|of| (text(of, "severity"), text(of, "shortName"), text(of, "text")));
    (found["checked"].as_u64().unwrap(), found["errors"].as_u64().unwrap(), problems.collect())
}

fn problem(severity: &str, name: &str, text: &str) -> (String, String, String) {
    (severity.to_owned(), name.to_owned(), text.to_owned())
}

#[test]
fn reload_checks_follow_matbin_selection_and_modifications() {
    let world = world();
    let check = |source: &str| world.call("material/reload/check", json!({ "view": 0, "source": source }));
    let select = |file| world.get("material/view/select-file", json!({ "view": 0, "file": file }));
    let skin = world.file("Skin");
    select(skin);
    let before = check("Selected").unwrap();
    let one = &before["files"][0];
    assert_eq!(one["name"], "Skin");
    assert_eq!(one["path"], "/material/allmaterial.matbinbnd.dcx");
    assert_eq!(one["modified"], false);
    assert!(one["bytes"].as_u64().unwrap() > 0);
    let original = check("Vanilla").unwrap();
    assert!(original["files"][0]["bytes"].as_u64().unwrap() > 0);
    assert_eq!(check("Modified").unwrap()["files"], json!([]));
    world.set(skin, json!({ "kind": "Set", "path": "Samplers[0].Path", "text": ["diffuse.tif"] })).unwrap();
    let edited = check("Modified").unwrap();
    assert_eq!(edited["files"].as_array().unwrap().len(), 1);
    assert_eq!(edited["files"][0]["modified"], true);
    assert_eq!(check("Selected").unwrap(), edited);
    assert_eq!(check("Vanilla").unwrap(), original);
    world.undo();
    assert_eq!(check("Selected").unwrap(), before);
    select(world.file("Extra"));
    assert!(check("Vanilla").unwrap()["files"][0]["error"].is_string());
    select(world.file("Old"));
    assert!(check("Selected").is_err());
}

#[test]
fn checks_are_for_what_changed_or_a_binder_or_all() {
    let world = world();
    let shared = |name| {
        let text = "Another binder has a material with this name, and the editor uses allmaterial_dlc01. \
                    Models find materials by name, so only one is used.";
        problem("warning", name, text)
    };
    let shader = |name| problem("warning", name, "Shader Path is empty.");
    assert_eq!(check(&world, json!({ "kind": "unsaved" })), (0, 0, vec![]));
    let all = check(&world, json!({ "kind": "all" }));
    assert_eq!(all, (5, 0, vec![shared("Rock"), shader("Old"), shared("rock")]));
    let binder = json!({ "kind": "binder", "binder": doc(&world, "allmaterial") });
    assert_eq!(check(&world, binder), (2, 0, vec![shared("Rock")]));
    assert!(world.call("material/check", json!({ "scope": { "kind": "binder", "binder": 999 } })).is_err());

    // The errors come first
    let old = world.file("Old");
    let none = Change::Set(Field::Entry(EntryList::Params, 0, EntryField::Value), FieldValue::Value(Value::None));
    let action = EditMaterials::of("Edit", old, vec![none]).unwrap();
    world.edit(|project| project.execute(history(0), Box::new(action)).map(drop)).unwrap();
    let error = problem("error", "Old", "Param g_Emissive has type None, which can't be saved.");
    assert_eq!(check(&world, json!({ "kind": "unsaved" })), (1, 1, vec![error.clone(), shader("Old")]));
    let all = check(&world, json!({ "kind": "all" }));
    assert_eq!(all, (5, 1, vec![error, shared("Rock"), shader("Old"), shared("rock")]));
}

#[test]
fn a_texture_that_is_nowhere_is_a_warning_when_it_is_not_from_the_game() {
    let world = world();
    let skin = world.file("Skin");
    let set = |index: usize, path: &str| {
        let edit = json!({ "kind": "Set", "path": format!("Samplers[{index}].Path"), "text": [path] });
        world.set(skin, edit).unwrap()
    };
    set(0, r"N:\tex\new_a.tif");
    let texts = || {
        let info = world.get("material/file", json!({ "file": skin }));
        let problems = info["problems"].as_array().unwrap().iter();
        problems.map(|of| (of["target"].as_str().unwrap().to_owned(), of["text"].clone())).collect::<Vec<_>>()
    };
    assert_eq!(texts(), [], "not known before a scan");
    world.get("material/textures/scan", json!(null));
    // The game's own path in the other sampler is no problem, though the game has no such texture here
    let [(target, text)] = &texts()[..] else { panic!("{:?}", texts()) };
    assert_eq!(target, "Albedo");
    assert!(text.as_str().unwrap().contains("new_a"), "{text}");
    set(0, " ");
    assert_eq!(texts(), []);
}

#[test]
fn a_material_has_a_summary() {
    let world = world();
    let info = |name: &str| world.get("material/file", json!({ "file": world.file(name) }));
    let skin = info("Skin");
    let expected = [
        ("key", json!(format!("{FOLDER}Skin.matbin"))),
        ("shortName", json!("Skin")),
        ("source", json!("MATBIN")),
        ("isUnsaved", json!(false)),
        ("vanilla", json!("Modified")),
        ("shader", json!("C_Skin")),
        ("usedBy", json!(null)),
        ("removed", json!([])),
        ("missingParams", json!([])),
        ("missingTextures", json!([])),
        ("problems", json!([])),
        ("docs", json!([doc(&world, "allmaterial")])),
    ];
    for (name, value) in expected {
        assert_eq!(skin[name], value, "{name}");
    }
    assert_eq!(info("Rock")["vanilla"], "Unchanged");
    assert_eq!(info("Extra")["vanilla"], "Added");
    assert_eq!(info("Extra")["missingParams"], json!([]), "not all others of the shader have the other param");

    let skin = world.file("Skin");
    let removed = vec![Change::Remove(EntryList::Samplers, 1), Change::Remove(EntryList::Params, 1)];
    let action = EditMaterials::of("Edit", skin, removed).unwrap();
    world.edit(|project| project.execute(history(0), Box::new(action)).map(drop)).unwrap();
    let skin = info("Skin");
    assert_eq!((&skin["removed"], &skin["isUnsaved"]), (&json!(["g_Color", "Normal"]), &json!(true)));
    world.get("material/usage/scan", json!(null));
    assert_eq!(info("Skin")["usedBy"], 0);
}

#[test]
fn everything_that_is_not_the_games_is_exported_together() {
    let world = world();
    let count = |binder: Json| world.get("material/modified-count", json!({ "binder": binder }));
    assert_eq!(count(json!(null)), 4, "Skin, both of the expansion, and the MTD");
    assert_eq!(count(doc(&world, "allmaterial")), 1);
    let path = world.folder.join("set");
    let export = |binder: Json| {
        world.call("material/export-modified", json!({ "binder": binder, "path": path.to_str().unwrap() }))
    };
    let exported = export(json!(null)).unwrap();
    let written = format!("{}.json", path.to_str().unwrap());
    assert_eq!(exported, json!({ "path": written, "materials": 4 }));
    let set: Json = serde_json::from_slice(&fs::read(&written).unwrap()).unwrap();
    let entries: Vec<_> = set["Materials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["Binder"].as_str().unwrap(), entry["Material"]["Name"].as_str().unwrap()))
        .collect();
    let expected = [
        ("/mtd/allmaterialbnd.mtdbnd.dcx", "Old"),
        ("/material/allmaterial.matbinbnd.dcx", "Skin"),
        ("/material/allmaterial_dlc01.matbinbnd.dcx", "Extra"),
        ("/material/allmaterial_dlc01.matbinbnd.dcx", "rock"),
    ];
    assert_eq!(entries, expected);
    assert_eq!(set["Materials"][1]["Key"], format!("{FOLDER}Skin.matbin"));

    // The changes back to the game's
    world.run("material/file/revert", json!({ "view": 0, "file": world.file("Skin") }));
    let refused = export(doc(&world, "allmaterial")).unwrap_err();
    assert_eq!(
        (refused.code, &*refused.message),
        (ErrorCode::Refused, "No material differs from the game's: nothing to export.")
    );
    // JSON has no such number
    let extra = world.file("Extra");
    world.set(extra, json!({ "kind": "Set", "path": "Params[0].Value", "text": ["Infinity"] })).unwrap();
    assert_eq!(export(json!(null)).unwrap_err().code, ErrorCode::Unsupported);
    assert_eq!(world.call("material/file/json", json!({ "file": extra })).unwrap_err().code, ErrorCode::Unsupported);
}

#[test]
fn binders_are_listed_in_the_order_of_their_names() {
    let world = world();
    let list = || {
        let binders = world.get("material/binders", json!(null));
        let text = |binder: &Json| (binder["name"].clone(), binder["files"].clone(), binder["isUnsaved"].clone());
        binders.as_array().unwrap().iter().map(text).collect::<Vec<_>>()
    };
    let expected = |unsaved: bool| {
        [
            ("allmaterialbnd", 1, false),
            ("allmaterial", 2 - usize::from(unsaved), unsaved),
            ("allmaterial_dlc01", 2, false),
        ]
        .map(|(name, files, unsaved)| (json!(name), json!(files), json!(unsaved)))
    };
    assert_eq!(list(), expected(false));
    world.run("material/file/delete", json!({ "view": 0, "file": world.file("Skin") }));
    assert_eq!(list(), expected(true));
    let unsaved = world.unsaved();
    assert!(unsaved.len() == 1 && !unsaved[0].contains("Skin"), "{unsaved:?}");
}

#[test]
fn another_editor_shows_a_material_by_its_path() {
    let world = world();
    let preview = |path: &str| world.get("material/preview", json!({ "path": path }));
    let skin = &preview(r"N:\other\folder\SKIN.mtd")["material"];
    assert_eq!((&skin["name"], &skin["source"]), (&json!("Skin.matbin"), &json!("MATBIN")));
    assert_eq!(
        (&skin["shader"], &skin["note"]),
        (&json!(r"N:\GR\shader\C_Skin.spx"), &json!(r"N:\GR\data\mtd\Skin.matxml"))
    );
    assert_eq!(skin["textures"], json!([["Albedo", r"N:\tex\skin_a.tif"], ["Normal", r"N:\tex\skin_n.tif"]]));
    assert_eq!(skin["params"][2], json!(["g_Mode", "2"]));
    assert_eq!(skin["params"][1][1].as_str().unwrap().split(',').count(), 3);
    // It says when to ask again also for one that isn't there
    let none = preview("nothing.mtd");
    assert_eq!((&none["material"], none["docs"].as_array().unwrap().is_empty()), (&Json::Null, false));
    assert_eq!(preview("")["material"], Json::Null);
}
