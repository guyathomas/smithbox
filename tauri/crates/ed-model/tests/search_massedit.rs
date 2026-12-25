//! The search and Mass Edit as the page uses them, in the shown model and in others. What they find and plan is compared with
//! the C# in `search_massedit_parity.rs`.

mod world;

use ed_model::model_core::*;
use sb_contract::SaveScope;
use sb_contract::{assert_bindings, DocId, ErrorCode, ProjectType, Result};
use sb_io::SoulsFile;
use serde_json::{json, Value as Json};
use world::*;

#[test]
fn bindings() {
    assert_bindings("ed-model/search_massedit", ed_model::search_massedit::register);
}

/// c1000 is shown. Its file has another model, c1000_1.
fn two_in_a_file() -> (World, DocId) {
    let world = World::of(
        ProjectType::SDT,
        &[
            ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model()), ("c1000_1", model())])),
            ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
        ],
        &[],
    );
    let model = world.show(0, "c1000").unwrap().unwrap();
    (world, model)
}

fn query(model: &str, object: &str, field: &str, value: &str) -> Json {
    let field = json!({ "field": field, "comparison": "Contains", "value": value, "value2": "" });
    json!({ "model": model, "object": object, "field": field, "exact": false })
}

fn search(world: &World, mode: &str, scope: &str, list: Json, query: &Json) -> Json {
    let run = json!({ "view": 0, "mode": mode, "scope": scope, "list": list, "query": query });
    world.task("model/search/run", run).unwrap()
}

fn results(world: &World, mode: &str, state: &Json) -> Vec<Row> {
    world.rows("model/search", json!({ "view": 0, "mode": mode, "run": state["run"] }))
}

fn labels(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| &*row.cells[0]).collect()
}

fn click_result(world: &World, mode: &str, state: &Json, row: u32) -> Result<()> {
    let args = json!({ "view": 0, "mode": mode, "run": state["run"] });
    world.click("model/search", args, json!({ "kind": "One", "id": row }), "Replace")
}

/// What the page is asked to load.
fn asked(world: &World) -> Json {
    world.call::<Json>("model/view/file", json!({ "view": 0 })).unwrap()["asked"].clone()
}

fn load_asked(world: &World) {
    world.task::<Json>("model/view/choose", asked(world)).unwrap();
}

#[test]
fn a_result_is_selected_by_a_click() {
    let (world, model) = two_in_a_file();
    let state = search(&world, "Local", "CurrentModel", Json::Null, &query("", "node", "", "Hand"));
    let rows = results(&world, "Local", &state);
    assert_eq!(labels(&rows), ["Node Hand  Name = Hand"]);
    assert!(!rows[0].selected);
    click_result(&world, "Local", &state, 0).unwrap();
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [world.objects(model, ObjectKind::Node)[3]]);
    assert!(results(&world, "Local", &state)[0].selected);

    // The header is what the root stands for
    let state = search(&world, "Local", "CurrentModel", Json::Null, &query("", "header", "", ""));
    assert!(!results(&world, "Local", &state)[0].selected);
    click_result(&world, "Local", &state, 0).unwrap();
    assert!(world.view(0, |view| view.selection().is_empty()));
    assert!(results(&world, "Local", &state)[0].selected);
}

#[test]
fn a_search_of_the_file_goes_on_in_another_model() {
    let (world, _) = two_in_a_file();
    let state = search(&world, "Local", "CurrentFile", Json::Null, &query("", "material", "Name", "skin"));
    let rows = results(&world, "Local", &state);
    assert_eq!(labels(&rows), ["c1000  Material Skin  Name = Skin", "c1000_1  Material Skin  Name = Skin"]);
    click_result(&world, "Local", &state, 1).unwrap();
    assert_eq!(asked(&world)["load"]["name"], "c1000_1");
    load_asked(&world);
    let other = world.view(0, |view| view.model().unwrap());
    assert_eq!(world.doc(other, |doc| doc.name.clone()), "c1000_1");
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [world.objects(other, ObjectKind::Material)[1]]);
    // The results are for the file, and those for one model go with it
    let rows = results(&world, "Local", &state);
    assert_eq!(rows.iter().map(|row| row.selected).collect::<Vec<_>>(), [false, true]);
    let state = search(&world, "Local", "CurrentModel", Json::Null, &query("", "header", "", ""));
    assert_eq!(state["listed"], 1);
    world.show(0, "c1010").unwrap().unwrap();
    assert!(world.call::<Json>("model/search/state", json!({ "view": 0, "mode": "Local" })).unwrap().is_null());
}

#[test]
fn a_search_of_all_models_sees_what_is_unsaved() {
    let (world, model) = two_in_a_file();
    let cloth = world.objects(model, ObjectKind::Material)[0];
    let set = json!({
        "target": { "source": "model/objects", "objects": [cloth], "view": 0 },
        "history": { "editor": "model", "view": 0 },
        "edit": { "kind": "Set", "path": "Name", "text": ["Velvet"] },
    });
    world.call::<Json>("props/edit", set).unwrap();
    let state = search(&world, "Global", "AllModels", Json::Null, &query("", "material", "Name", "l"));
    let rows = results(&world, "Global", &state);
    assert_eq!(
        labels(&rows),
        [
            "c1000  Material Velvet  Name = Velvet",
            "c1000  c1000_1  Material Cloth  Name = Cloth",
            "c1010  Material Cloth  Name = Cloth",
        ]
    );
    // Not open, so that it is found by its place
    click_result(&world, "Global", &state, 2).unwrap();
    load_asked(&world);
    let other = world.view(0, |view| view.model().unwrap());
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [world.objects(other, ObjectKind::Material)[0]]);

    // Only the name of a model finds models
    let state = search(&world, "Global", "AllModels", Json::Null, &query("c1000", "", "", ""));
    assert_eq!(labels(&results(&world, "Global", &state)), ["c1000", "c1000  c1000_1"]);
    let state = search(&world, "Global", "AllModels", json!("parts"), &query("c1000", "", "", ""));
    assert_eq!(state["listed"], 0);
    let nothing = search(&world, "Global", "AllModels", Json::Null, &query("", "", "", ""));
    assert!(nothing.is_null());
}

fn find(world: &World, scope: &str, kind: Json, object: &str) -> Result<Json> {
    let query = json!({
        "scope": scope, "list": null, "model": "", "kind": kind, "object": object, "conditions": [], "exact": false,
    });
    world.task("model/mass-edit/find", json!({ "view": 0, "query": query }))
}

fn step(field: &str, operator: &str, value: &str) -> Json {
    json!({ "field": field, "operator": operator, "value": value, "value2": "" })
}

fn plan(world: &World, steps: &[Json]) -> Json {
    world.call("model/mass-edit/plan", json!({ "view": 0, "steps": steps })).unwrap()
}

fn apply(world: &World, state: &Json) -> Result<Json> {
    world.task("model/mass-edit/apply", json!({ "view": 0, "plan": state["plan"]["id"] }))
}

fn delete(world: &World, state: &Json) -> Result<Json> {
    world.call("model/mass-edit/delete", json!({ "view": 0, "found": state["found"]["id"] }))
}

fn undo(world: &World) {
    world.call::<Json>("edit/undo", json!({ "editor": "model", "view": 0 })).unwrap();
}

fn heights(world: &World, model: DocId) -> Vec<f32> {
    world.doc(model, |doc| doc.flver().dummies.iter().map(|dummy| dummy.position.y).collect())
}

#[test]
fn an_edit_is_one_step_in_the_shown_model_and_stays_in_the_others() {
    let (world, model) = two_in_a_file();
    let state = find(&world, "AllModels", json!("Dummy"), "100").unwrap();
    assert_eq!((&state["found"]["matches"], &state["found"]["models"]), (&json!(6), &json!(3)));
    assert_eq!(state["found"]["unloaded"], true);
    let state = plan(&world, &[step("Position", "Add", "0, 1, 0"), step("ReferenceID", "Set", "200")]);
    assert_eq!((&state["plan"]["changes"], &state["plan"]["objects"]), (&json!(12), &json!(6)));
    let done = apply(&world, &state).unwrap();
    let applied = &done["applied"];
    assert_eq!((&applied["count"], &applied["stale"], &applied["unloaded"]), (&json!(6), &json!(0), &json!(2)));
    assert_eq!(heights(&world, model), [3.0, 0.5, 1.0]);
    assert_eq!(world.last_step(0), world.text("MODEL_History_Mass_Edit", &[&4]));
    let open = |name: &str| world.read(|project| bank(project).docs().find(|doc| doc.name == name).map(|doc| doc.id));
    let (second, third) = (open("c1000_1").unwrap(), open("c1010").unwrap());
    for doc in [model, second, third] {
        assert!(world.is_unsaved(doc));
    }
    undo(&world);
    assert_eq!(heights(&world, model), [2.0, 0.5, 0.0]);
    assert_eq!(heights(&world, second), [3.0, 0.5, 1.0]);

    // They are written with the rest, and closed then
    world.save(SaveScope::All);
    let saved = Bnd4Models::read(&world.saved("chr/c1010.chrbnd.dcx"));
    assert_eq!(saved.0[0].dummies[0].reference_id, 200);
    assert_eq!(open("c1010"), None);
    // Once is enough
    assert_eq!(apply(&world, &state).unwrap_err().code, ErrorCode::Refused);
}

struct Bnd4Models(Vec<sb_assets::flver::flver2::Flver2>);

impl Bnd4Models {
    fn read(data: &[u8]) -> Self {
        let binder = sb_containers::Bnd4::from_bytes(data).unwrap();
        let models = binder.files.iter().map(|file| sb_assets::flver::flver2::Flver2::from_bytes(&file.bytes).unwrap());
        Self(models.collect())
    }
}

#[test]
fn nothing_is_changed_that_isnt_as_it_was_found() {
    let (world, model) = two_in_a_file();
    find(&world, "CurrentModel", json!("Dummy"), "").unwrap();
    let state = plan(&world, &[step("Position", "Set", "9, 9, 9")]);
    let dummies = world.objects(model, ObjectKind::Dummy);
    world.call::<()>("model/view/select", json!({ "view": 0, "objects": [dummies[1]], "mode": "Replace" })).unwrap();
    let set = json!({
        "target": { "source": "model/objects", "objects": [dummies[1]], "view": 0 },
        "history": { "editor": "model", "view": 0 },
        "edit": { "kind": "Set", "path": "Position", "text": ["1", "1", "1"] },
    });
    world.call::<Json>("props/edit", set).unwrap();
    let state = apply(&world, &state).unwrap();
    assert_eq!((&state["applied"]["count"], &state["applied"]["stale"]), (&json!(2), &json!(1)));
    assert_eq!(heights(&world, model), [9.0, 1.0, 9.0]);
}

#[test]
fn a_model_that_is_kept_is_left_alone() {
    let (world, model) = two_in_a_file();
    find(&world, "CurrentModel", json!("Dummy"), "").unwrap();
    let state = plan(&world, &[step("ReferenceID", "Add", "1")]);
    apply(&world, &state).unwrap();
    // With a step in its history
    world.show(0, "c1010").unwrap().unwrap();
    assert!(world.view(0, |view| view.parked().iter().any(|parked| parked.model == model)));
    find(&world, "AllModels", json!("Dummy"), "10").unwrap();
    let state = plan(&world, &[step("ReferenceID", "Add", "1")]);
    let state = apply(&world, &state).unwrap();
    let applied = &state["applied"];
    assert_eq!((&applied["count"], &applied["skipped"], &applied["unloaded"]), (&json!(6), &json!(3), &json!(1)));
    assert_eq!(applied["reasons"], json!([world.text("MODEL_MassEditTool_Skip_Parked", &[&"c1000"])]));
}

#[test]
fn the_selection_is_a_scope() {
    let (world, model) = two_in_a_file();
    let none = find(&world, "SelectedObjects", Json::Null, "").unwrap_err();
    assert_eq!(none.message, world.text("MODEL_MassEditTool_Scope_No_Selection", &[]));
    let (nodes, meshes) = (world.objects(model, ObjectKind::Node), world.objects(model, ObjectKind::Mesh));
    let select = |objects: &[u32]| {
        world.call::<()>("model/view/select", json!({ "view": 0, "objects": objects, "mode": "Replace" })).unwrap();
    };
    select(&[meshes[1], nodes[2]]);
    let state = find(&world, "SelectedObjects", Json::Null, "").unwrap();
    let args = json!({ "view": 0, "id": state["found"]["id"] });
    assert_eq!(labels(&world.rows("model/mass-edit/matches", args)), ["Node Spine", "Mesh 1"]);
    let planned = plan(&world, &[step("NodeIndex", "Set", "2")]);
    assert_eq!(planned["plan"]["skips"][0]["count"], 1);
    select(&[nodes[2]]);
    let state: Json = world.call("model/mass-edit/state", json!({ "view": 0 })).unwrap();
    assert_eq!(state["found"]["stale"], true);
    assert_eq!(apply(&world, &planned).unwrap_err().code, ErrorCode::Refused);

    // The root is the header
    world.click("model/contents", json!({ "view": 0 }), json!({ "kind": "One", "id": model.0 }), "Replace").unwrap();
    let state = find(&world, "SelectedObjects", Json::Null, "").unwrap();
    let args = json!({ "view": 0, "id": state["found"]["id"] });
    assert_eq!(labels(&world.rows("model/mass-edit/matches", args)), ["Header"]);
    let state = plan(&world, &[step("Unk68", "Set", "4")]);
    apply(&world, &state).unwrap();
    assert_eq!(world.doc(model, |doc| doc.flver().header.unk68), 4);
    undo(&world);
    assert_eq!(world.doc(model, |doc| doc.flver().header.unk68), 0);
}

#[test]
fn objects_are_deleted_in_the_shown_model_only() {
    let (world, model) = two_in_a_file();
    let state = find(&world, "CurrentFile", Json::Null, "100").unwrap();
    assert_eq!(state["found"]["matches"], 4);
    let state = delete(&world, &state).unwrap();
    let applied = &state["applied"];
    assert_eq!((&applied["count"], &applied["skipped"]), (&json!(2), &json!(2)));
    assert_eq!(applied["reasons"], json!([world.text("MODEL_MassEditTool_Skip_Delete_Not_Loaded", &[])]));
    assert_eq!(world.objects(model, ObjectKind::Dummy).len(), 1);
    undo(&world);
    assert_eq!(world.objects(model, ObjectKind::Dummy).len(), 3);

    // The meshes need them
    let state = find(&world, "CurrentModel", json!("Material"), "").unwrap();
    assert_eq!(delete(&world, &state).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(world.objects(model, ObjectKind::Material).len(), 2);
    let state = find(&world, "CurrentModel", json!("Header"), "").unwrap();
    let state = delete(&world, &state).unwrap();
    assert_eq!((&state["applied"]["count"], &state["applied"]["skipped"]), (&json!(0), &json!(1)));
}

#[test]
fn a_file_that_cant_be_read_is_left_out() {
    let world = World::new(&[
        ("chr/c1000.chrbnd.dcx", b"nothing".to_vec()),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
    ]);
    let state = search(&world, "Global", "AllModels", Json::Null, &query("", "Body", "", ""));
    assert_eq!(labels(&results(&world, "Global", &state)), ["c1010  Node Body"]);
    let error = find(&world, "CurrentModel", Json::Null, "").unwrap_err();
    assert_eq!(error.message, world.text("MODEL_MassEditTool_No_Model", &[]));
}
