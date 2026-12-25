//! The changes against the game's model and the check before a save, as the page asks for them.

mod world;

use ed_model::model_core::*;
use sb_contract::{assert_bindings, DocId, ErrorCode, ProjectType, Result};
use serde_json::{json, Value as Json};
use world::*;

#[test]
fn bindings() {
    assert_bindings("ed-model/check_diff", ed_model::check_diff::register);
}

/// A project whose c1000 differs from the game's: "Cloth" is called otherwise, "Unused" isn't there, a bone and a dummy have
/// other values, and a vertex moved.
fn changed() -> (World, DocId) {
    let mut own = model();
    own.materials[0].name = "Silk".to_owned();
    own.nodes.pop();
    own.nodes[0].next_sibling_index = -1;
    own.nodes[3].translation.x = 4.0;
    own.dummies[1].parent_bone_index = 2;
    own.dummies[1].unk34 = 8;
    own.meshes[0].vertices[1].position.y = 9.0;
    let game = binder(&[("c1000", model())]);
    let world = World::of(
        ProjectType::SDT,
        &[("chr/c1000.chrbnd.dcx", game)],
        &[("chr/c1000.chrbnd.dcx", binder(&[("c1000", own)]))],
    );
    let model = world.show(0, "c1000").unwrap().unwrap();
    (world, model)
}

fn compare(world: &World) -> Json {
    world.call("model/vanilla/compare", json!({ "view": 0 })).unwrap()
}

fn read(world: &World) -> bool {
    world.task("model/vanilla/read", json!({ "view": 0 })).unwrap()
}

fn select(world: &World, object: u32) {
    let select = json!({ "view": 0, "objects": [object], "mode": "Replace" });
    world.call::<()>("model/view/select", select).unwrap();
}

fn revert(world: &World, object: u32, path: Option<&str>) -> Result<Json> {
    world.call("model/vanilla/revert", json!({ "view": 0, "object": object, "path": path }))
}

fn restore(world: &World, kind: &str, index: usize) -> Result<Json> {
    world.call("model/vanilla/restore", json!({ "view": 0, "kind": kind, "index": index }))
}

fn undo(world: &World) {
    world.call::<Json>("edit/undo", json!({ "editor": "model", "view": 0 })).unwrap();
}

fn names(list: &Json) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|object| object["name"].as_str().unwrap()).collect()
}

/// `path: current -> vanilla` of the selected object.
fn fields(compared: &Json) -> Vec<String> {
    let text = |field: &Json, name: &str| field[name].as_str().unwrap().to_owned();
    let fields = compared["selected"]["fields"].as_array().unwrap().iter();
    fields
        .map(|field| format!("{}: {} -> {}", text(field, "path"), text(field, "current"), text(field, "vanilla")))
        .collect()
}

/// How the contents show the objects that aren't as in the game.
fn marked(world: &World, text: &str) -> Vec<String> {
    let args = json!({ "view": 0, "text": text, "exact": false });
    let opened: Json = world.call("list/open", json!({ "source": "model/contents", "args": args })).unwrap();
    let window = json!({ "list": opened["list"], "first": 0, "count": 1000 });
    let window: Json = world.call("list/window", window).unwrap();
    let rows = window["rows"].as_array().unwrap().iter();
    let rows = rows.map(|row| (row["cells"][0].as_str().unwrap(), row["vanilla"].as_str().unwrap_or("None")));
    rows.filter(|(_, status)| !["None", "Unchanged"].contains(status))
        .map(|(name, status)| format!("{name}: {status}"))
        .collect()
}

#[test]
fn a_model_is_compared_once_it_was_read() {
    let (world, model) = changed();
    let before = compare(&world);
    assert_eq!(before["name"], "c1000");
    assert_eq!(before["hasVanilla"], Json::Null);
    assert_eq!(before["selected"], Json::Null);

    assert!(read(&world));
    // It isn't read again
    std::fs::remove_file(world.folder.join("game/chr/c1000.chrbnd.dcx")).unwrap();
    assert!(read(&world));

    let compared = compare(&world);
    assert_eq!(compared["hasVanilla"], true);
    assert_eq!(compared["docs"], json!([model]));
    assert_eq!(names(&compared["modified"]), ["Hand", "Dummy 101", "Mesh 0", "Mesh 1"]);
    assert_eq!(names(&compared["added"]), ["Silk"]);
    assert_eq!(names(&compared["removed"]), ["Cloth", "Unused"]);
    let counts = |kind, current, vanilla, modified, added, removed| json!({ "kind": kind, "current": current, "vanilla": vanilla, "modified": modified, "added": added, "removed": removed });
    let expected = json!([
        counts("material", 2, 2, 0, 1, 1),
        counts("node", 6, 7, 1, 0, 1),
        counts("dummy", 3, 3, 1, 0, 0),
        counts("mesh", 2, 2, 2, 0, 0),
    ]);
    assert_eq!(compared["counts"], expected);
    // Nothing is selected: the model
    assert_eq!(compared["selected"]["name"], "Model");
    assert_eq!(compared["selected"]["object"], json!(model));
    assert!(fields(&compared).is_empty());

    let dummy = world.objects(model, ObjectKind::Dummy)[1];
    select(&world, dummy);
    let compared = compare(&world);
    assert_eq!(compared["selected"]["kind"], "dummy");
    assert_eq!(compared["modified"][1]["selected"], true);
    assert_eq!(fields(&compared), ["Unk34: 8 -> 7", "ParentBoneIndex: \"Spine\" -> \"Master\""]);

    select(&world, world.objects(model, ObjectKind::Mesh)[0]);
    let compared = compare(&world);
    assert_eq!(fields(&compared), ["Geometry: 3 vertices, 1 faces (1 vertices differ) -> 3 vertices, 1 faces"]);
    assert_eq!(compared["selected"]["fields"][0]["isGeometry"], true);

    select(&world, world.objects(model, ObjectKind::Material)[0]);
    let compared = compare(&world);
    assert_eq!(compared["selected"]["added"], true);
    assert!(fields(&compared).is_empty());
}

#[test]
fn a_model_the_game_lacks_has_nothing_to_compare() {
    let own = binder(&[("c1000", model())]);
    let world = World::of(ProjectType::SDT, &[("chr/c1010.chrbnd.dcx", own.clone())], &[("chr/c1000.chrbnd.dcx", own)]);
    world.show(0, "c1000").unwrap();
    assert!(!read(&world));
    let compared = compare(&world);
    assert_eq!(compared["hasVanilla"], false);
    assert_eq!(compared["counts"], json!([]));
    world.set(|settings| settings.ModelEditor_Vanilla_Highlight = true);
    assert_eq!(marked(&world, "Hand"), ["Hand: NoVanilla"]);
    let error =
        revert(&world, world.objects(DocId(compared["docs"][0].as_u64().unwrap() as u32), ObjectKind::Node)[0], None);
    assert_eq!(error.unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn the_contents_are_marked() {
    let (world, _) = changed();
    let needs = || world.call::<Json>("model/contents/info", json!({ "view": 0 })).unwrap()["needsVanilla"].clone();
    world.set(|settings| settings.ModelEditor_Vanilla_Highlight = false);
    assert_eq!(needs(), false);
    world.set(|settings| settings.ModelEditor_Vanilla_Highlight = true);
    assert_eq!(needs(), true);
    assert!(marked(&world, "Hand").is_empty());
    read(&world);
    assert_eq!(needs(), false);
    assert_eq!(marked(&world, "Hand"), ["Hand: Modified"]);
    assert_eq!(marked(&world, "Silk"), ["Silk: Added", "Silk [Body]: Modified"]);
    assert!(marked(&world, "Pelvis").is_empty());
    world.set(|settings| settings.ModelEditor_Vanilla_Highlight = false);
    assert!(marked(&world, "Hand").is_empty());
}

#[test]
fn fields_and_objects_are_set_back() {
    let (world, model) = changed();
    read(&world);
    let dummy = world.objects(model, ObjectKind::Dummy)[1];
    select(&world, dummy);

    revert(&world, dummy, Some("ParentBoneIndex")).unwrap();
    assert_eq!(fields(&compare(&world)), ["Unk34: 8 -> 7"]);
    undo(&world);
    assert_eq!(fields(&compare(&world)).len(), 2);

    // All of it is one step
    revert(&world, dummy, None).unwrap();
    assert!(fields(&compare(&world)).is_empty());
    assert_eq!(world.last_step(0), "Revert Dummy 101 to vanilla");
    // Nothing is left to do
    assert_eq!(revert(&world, dummy, None).unwrap(), Json::Null);
    undo(&world);
    assert_eq!(fields(&compare(&world)).len(), 2);

    let mesh = world.objects(model, ObjectKind::Mesh)[0];
    select(&world, mesh);
    revert(&world, mesh, Some("Geometry")).unwrap();
    assert!(fields(&compare(&world)).is_empty());
    assert_eq!(world.doc(model, |doc| doc.flver().meshes[0].vertices[1].position.y), 1.0);

    // Its material isn't there under this name
    let mesh = world.objects(model, ObjectKind::Mesh)[1];
    let error = revert(&world, mesh, Some("MaterialIndex")).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    assert_eq!(error.message, "Can't revert MaterialIndex: the model has no material named Cloth");
    restore(&world, "material", 0).unwrap();
    revert(&world, mesh, Some("MaterialIndex")).unwrap();
    assert_eq!(world.doc(model, |doc| doc.flver().meshes[1].material_index), 2);
}

#[test]
fn removed_objects_come_back() {
    let (world, model) = changed();
    read(&world);
    restore(&world, "node", 6).unwrap();
    assert_eq!(world.last_step(0), "Restore Unused from vanilla");
    let compared = compare(&world);
    assert_eq!(names(&compared["removed"]), ["Cloth"]);
    assert_eq!(world.doc(model, |doc| doc.flver().nodes[6].name.clone()), "Unused");
    // Twice is once too many
    assert_eq!(restore(&world, "node", 6).unwrap_err().code, ErrorCode::NotFound);
    undo(&world);
    assert_eq!(names(&compare(&world)["removed"]), ["Cloth", "Unused"]);

    let meshes = world.objects(model, ObjectKind::Mesh);
    world.call::<Json>("model/object/delete", json!({ "view": 0, "objects": [meshes[1]] })).unwrap();
    assert_eq!(names(&compare(&world)["removed"]), ["Cloth", "Unused", "Mesh 1"]);
    assert_eq!(restore(&world, "mesh", 1).unwrap_err().code, ErrorCode::Refused);
}

fn check(world: &World, args: Json) -> Json {
    world.call("model/check", args).unwrap()
}

fn texts(checked: &Json) -> Vec<String> {
    let line = |problem: &Json| {
        let text = |name: &str| problem[name].as_str().unwrap().to_owned();
        format!("{} {} {}: {}", text("severity"), text("modelName"), text("objectName"), text("text"))
    };
    checked["problems"].as_array().unwrap().iter().map(line).collect()
}

#[test]
fn models_are_checked_before_they_are_saved() {
    let (world, model) = World::with_model();
    // Nothing would be written
    let nothing = json!({ "models": [], "problems": [], "stopsSave": false });
    assert_eq!(check(&world, json!({ "view": 0, "models": null })), nothing);

    let notes = check(&world, json!({ "view": null, "models": [model] }));
    assert_eq!(notes["stopsSave"], false);
    assert_eq!(texts(&notes), ["Info c1000 Dummy 2 [100]: Reference ID 100 is also used by dummy 0"]);
    let dummies = world.objects(model, ObjectKind::Dummy);
    assert_eq!(notes["problems"][0]["object"], dummies[2]);
    let place = |object: Option<u32>| json!({ "model": model, "object": object });
    let places = json!([place(Some(dummies[2])), place(None), place(Some(9999)), { "model": 9999, "object": 1 }]);
    let found: Json = world.call("model/check/places", places).unwrap();
    assert_eq!(found["views"], json!([0, null, null, null]));

    let set = |object: u32, path: &str, value: &str| {
        let target = json!({ "source": "model/objects", "objects": [object], "view": 0 });
        let edit = json!({ "kind": "Set", "path": path, "text": [value] });
        let history = json!({ "editor": "model", "view": 0 });
        world.call::<Json>("props/edit", json!({ "target": target, "history": history, "edit": edit })).unwrap();
    };
    set(world.objects(model, ObjectKind::Mesh)[1], "MaterialIndex", "7");
    let checked = check(&world, json!({ "view": 0, "models": null }));
    assert_eq!(checked["models"], json!([model]));
    assert_eq!(checked["stopsSave"], true);
    assert_eq!(texts(&checked)[0], "Error c1000 Mesh 1: MaterialIndex is 7, but the model has 2 materials");
    assert_eq!(check(&world, json!({ "view": null, "models": null })), checked);
    undo(&world);

    // Only a warning
    set(world.objects(model, ObjectKind::Node)[1], "FirstChildIndex", "4");
    let stops = || {
        let checked = check(&world, json!({ "view": 0, "models": null }));
        assert_eq!(checked["problems"][0]["severity"], "Warning");
        checked["stopsSave"].clone()
    };
    world.set(|settings| settings.ModelEditor_SaveCheck_Stop_On_Warnings = false);
    assert_eq!(stops(), false);
    world.set(|settings| settings.ModelEditor_SaveCheck_Stop_On_Warnings = true);
    assert_eq!(stops(), true);

    // The model is written also when the view shows another one
    world.show(0, "c1010").unwrap();
    assert!(world.is_unsaved(model));
    let saved: Json = world.task("model/save", json!({ "model": model })).unwrap();
    assert_eq!(saved["failed"], json!([]));
    assert!(!world.is_unsaved(model));
    assert!(!world.saved("chr/c1000.chrbnd.dcx").is_empty());
    // One without edits is only written, and checked, when the settings say so
    world.show(0, "c1000").unwrap();
    assert_eq!(check(&world, json!({ "view": 0, "models": null })), nothing);
    world.set(|settings| settings.ModelEditor_Allow_Unmodified_Save = true);
    assert_eq!(check(&world, json!({ "view": 0, "models": null }))["models"].as_array().unwrap().len(), 1);
    // Closed ones are left out
    assert_eq!(check(&world, json!({ "view": null, "models": [9999] })), nothing);
}
