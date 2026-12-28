//! The lists of the page and what is chosen in them.

mod world;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ed_model::model_core::*;
use sb_contract::*;
use serde_json::{json, Value as Json};
use world::*;

#[test]
fn bindings_are_current() {
    assert_bindings("ed-model/ui_lists", ed_model::ui_lists::register);
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project/game/chr");
    // Without it Sekiro refuses the model, and the Game File Check holds the save
    let model = || {
        let mut model = model();
        model.header.unk68 = 4;
        model
    };
    let files = [
        ("c1000.chrbnd.dcx", binder(&[("c1000", model()), ("c1000_1", model())])),
        ("c1010.chrbnd.dcx", binder(&[("c1010", model())])),
    ];
    for (name, data) in files {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

fn labels(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.cells[0].as_str()).collect()
}

/// `  Master` for a row at depth 2 that has no arrow, `+` for a closed one and `-` for an open one.
fn drawn(rows: &[Row]) -> Vec<String> {
    let arrow = |row: &Row| match row.open {
        Some(true) => "-",
        Some(false) => "+",
        None => "",
    };
    rows.iter().map(|row| format!("{}{}{}", " ".repeat(row.depth.into()), arrow(row), row.cells[0])).collect()
}

fn files(world: &World, text: &str) -> Vec<Row> {
    world.rows("model/files", json!({ "view": 0, "list": "characters", "text": text, "exact": false }))
}

fn contents(world: &World, text: &str) -> Vec<Row> {
    world.rows("model/contents", json!({ "view": 0, "text": text, "exact": false }))
}

fn choose(world: &World, file: &str, load: &Json) -> Result<Option<DocId>> {
    world.task("model/view/choose", json!({ "view": 0, "file": world.file(file), "load": load }))
}

fn viewed(world: &World) -> Json {
    world.call("model/view/file", json!({ "view": 0 })).unwrap()
}

fn request(asked: &Json) -> u64 {
    asked["request"].as_u64().expect("the UI echoes the request number when starting the task")
}

/// Two models in one file, and one in the other.
fn two_files() -> World {
    World::new(&[
        ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model()), ("c1000_1", model())])),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
    ])
}

#[test]
fn files_are_found_by_name_and_alias() {
    let world = World::characters();
    // With those that only the game has
    assert!(files(&world, "").len() > 100);
    assert_eq!(labels(&files(&world, "c101")), ["c1010", "c1011", "c1012", "c1013"]);
    let file = world.file("c1010");
    let set = json!({ "list": "characters", "file": file, "name": "Headless Ape" });
    world.task::<Json>("model/files/set-alias", set).unwrap();
    world.set(|settings| {
        settings.ModelEditor_Containers_IncludeAliasInSearch = true;
        settings.ModelEditor_Source_List_Display_Aliases = true;
    });
    let found = files(&world, "headless");
    assert_eq!(found[0].cells[..2], ["c1010", "Headless Ape"]);
    world.set(|settings| {
        settings.ModelEditor_Containers_IncludeAliasInSearch = false;
        settings.ModelEditor_Source_List_Display_Aliases = false;
    });
    assert_eq!(files(&world, "headless"), []);
    let row = files(&world, "c1010").remove(0);
    assert_eq!((row.cells[1].as_str(), row.cells[4].as_str()), ("", "Headless Ape"));
}

#[test]
fn the_asset_browser_matches_literal_file_names_without_filter_operators() {
    let world = World::of(
        ProjectType::ER,
        &[("asset/aeg/aeg001/aeg001_003.geombnd.dcx", Vec::new())],
        &[("asset/aeg/aeg001/aeg001_003+alt.geombnd.dcx", Vec::new())],
    );
    let named = |name: &str| world.rows("model/files", json!({ "view": 0, "list": "assets", "name": name }));
    let found = named("AEG001_003+ALT");
    assert_eq!(labels(&found), ["aeg001_003+alt"]);
    assert!(named("!aeg001_003").is_empty());
}

#[test]
fn a_file_with_unsaved_models_has_a_mark() {
    let (world, _) = World::with_model();
    let bones = json!({ "view": 0 });
    world.call::<Json>("model/object/add-bone", bones).unwrap();
    let marks: Vec<_> = files(&world, "c100").iter().map(|row| row.cells[2].clone()).collect();
    assert_eq!(marks, ["1", ""]);
    assert_eq!(contents(&world, "")[0].cells[3], "1");
}

#[test]
fn files_are_found_by_what_is_beside_their_models() {
    let world = World::characters();
    let index = || world.call::<Json>("model/files/index", json!({ "list": "characters" })).unwrap();
    assert_eq!(index(), Json::Null);
    world.task::<()>("model/index-sidecars", json!({ "list": "characters" })).unwrap();
    let now = index();
    assert_eq!((&now["done"], &now["finished"], &now["version"]), (&now["total"], &json!(true), &json!(1)));
    assert_eq!(files(&world, "edge:"), []);
    assert_eq!(files(&world, "Grass: c10"), []);
}

#[test]
fn choosing_a_file_lists_its_models() {
    let world = two_files();
    world.set(|settings| settings.ModelEditor_Files_AutoLoadFirstEntry = false);
    let nothing = json!({ "file": null, "models": null, "error": null, "asked": null, "hasAssets": false });
    assert_eq!(viewed(&world), nothing);

    // It has two, so the user picks one
    assert_eq!(choose(&world, "c1000", &json!({ "kind": "first" })).unwrap(), None);
    let now = viewed(&world);
    assert_eq!((&now["file"]["name"], &now["file"]["list"]), (&json!("c1000"), &json!("characters")));
    assert_eq!(now["models"], json!(["c1000", "c1000_1"]));
    let models = || world.rows("model/file-models", json!({ "view": 0, "text": "", "exact": false }));
    assert_eq!(labels(&models()), ["c1000", "c1000_1"]);

    let named = json!({ "kind": "named", "name": "C1000_1", "orFirst": false });
    let model = choose(&world, "c1000", &named).unwrap();
    assert_eq!(world.view(0, ModelView::model), model);
    assert_eq!(models().iter().map(|row| row.selected).collect::<Vec<_>>(), [false, true]);

    // The one that is shown stays, although it isn't the first
    world.set(|settings| settings.ModelEditor_Files_AutoLoadFirstEntry = true);
    assert_eq!(choose(&world, "c1000", &json!({ "kind": "first" })).unwrap(), None);
    assert_eq!(world.view(0, ModelView::model), model);

    // Only listed: the model stays, too
    assert_eq!(choose(&world, "c1010", &json!({ "kind": "none" })).unwrap(), None);
    assert_eq!((labels(&models()), models()[0].selected), (vec!["c1010"], false));
    assert_eq!(world.view(0, ModelView::model), model);

    // The only one is loaded in any case
    world.set(|settings| settings.ModelEditor_Files_AutoLoadFirstEntry = false);
    assert!(choose(&world, "c1010", &json!({ "kind": "first" })).unwrap().is_some());

    let missing = json!({ "kind": "named", "name": "c9999", "orFirst": false });
    assert_eq!(choose(&world, "c1000", &missing).unwrap_err().message, world.text("MODEL_Link_No_Model", &[&"c9999"]));
}

#[test]
fn clicks_ask_for_a_file_and_a_model() {
    let world = two_files();
    let asked = || viewed(&world)["asked"].clone();
    let file = world.file("c1000");
    let files = || json!({ "view": 0, "list": "characters", "text": "", "exact": false });
    let click_file = || world.click("model/files", files(), json!({ "kind": "One", "id": file }), "Replace").unwrap();
    let click_model = |index: u32| {
        let args = json!({ "view": 0, "text": "", "exact": false });
        world.click("model/file-models", args, json!({ "kind": "One", "id": index }), "Replace").unwrap();
    };
    world.set(|settings| settings.ModelEditor_ModelSourceList_RequireDoubleClick = true);
    click_file();
    assert_eq!(asked(), json!({ "view": 0, "file": file, "load": { "kind": "none" }, "request": request(&asked()) }));
    world.task::<Json>("model/view/choose", asked()).unwrap();
    click_model(1);
    assert_eq!(asked(), Json::Null);

    world.set(|settings| settings.ModelEditor_ModelSourceList_RequireDoubleClick = false);
    click_file();
    assert_eq!(asked()["load"], json!({ "kind": "first" }));
    world.task::<Json>("model/view/choose", asked()).unwrap();
    click_model(1);
    assert_eq!(asked()["load"], json!({ "kind": "named", "name": "c1000_1", "orFirst": false }));
    world.task::<Json>("model/view/choose", asked()).unwrap();
    click_model(1);
    assert_eq!(asked(), Json::Null);
}

#[test]
fn a_file_that_cant_be_read_says_why() {
    let world = World::new(&[("chr/c1000.chrbnd.dcx", b"BND4 and no more".to_vec())]);
    let error = choose(&world, "c1000", &json!({ "kind": "first" })).unwrap_err();
    let now = viewed(&world);
    assert_eq!((&now["models"], &now["error"]), (&Json::Null, &json!(error.message)));
}

#[test]
fn models_say_where_they_are_open() {
    let world = two_files();
    let named = |name: &str| json!({ "kind": "named", "name": name, "orFirst": false });
    choose(&world, "c1000", &named("c1000")).unwrap();
    world.call::<Json>("model/object/add-bone", json!({ "view": 0 })).unwrap();
    choose(&world, "c1000", &named("c1000_1")).unwrap();
    let rows = |view: u32| world.rows("model/file-models", json!({ "view": view, "text": "", "exact": false }));
    assert_eq!(rows(0)[0].cells, ["c1000", "1", "", &world.text("MODEL_FileList_History_Kept", &[&1])]);

    let view: u32 = world.call("model/view/open", Json::Null).unwrap();
    let args = json!({ "view": view, "file": world.file("c1000"), "load": { "kind": "none" } });
    world.task::<Json>("model/view/choose", args).unwrap();
    assert_eq!(rows(view)[1].cells, ["c1000_1", "", &world.text("MODEL_FileList_Open_In_View", &[&0]), ""]);
}

#[test]
fn links_name_a_file_and_a_model() {
    let world = two_files();
    let follow = |link: &[&str]| world.try_edit(|project| ModelEditor.navigate(project, link));
    let jump = || world.call::<Json>("model/contents/info", json!({ "view": 0 })).unwrap()["jump"].clone();
    let asked = || viewed(&world)["asked"].clone();
    let ask = |file: &str, name: &str, or_first: bool| {
        let load = json!({ "kind": "named", "name": name, "orFirst": or_first });
        json!({ "view": 0, "file": world.file(file), "load": load, "request": request(&asked()) })
    };
    follow(&["load", "C1000"]).unwrap();
    assert_eq!(asked(), ask("c1000", "C1000", true));
    follow(&["load", "c1010", "Character", "", "c1010"]).unwrap();
    assert_eq!(asked(), ask("c1010", "c1010", false));
    // It waits for the model
    follow(&["select", "mesh", "1"]).unwrap();
    // Recreating the rest of a saved layout leaves the linked model as the active view.
    assert_eq!(world.call::<u32>("model/view/restore", Json::Null).unwrap(), 1);
    assert_eq!(world.call::<Json>("model/views", Json::Null).unwrap()[0]["active"], true);
    let model = world.task::<Option<DocId>>("model/view/choose", asked()).unwrap().unwrap();
    assert_eq!(asked(), Json::Null);
    let meshes = world.objects(model, ObjectKind::Mesh);
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [meshes[1]]);
    assert_eq!(jump()["object"], meshes[1], "a deferred link reveals its object after the model loads");

    follow(&["select", "node", "3"]).unwrap();
    let nodes = world.objects(model, ObjectKind::Node);
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [nodes[3]]);
    assert_eq!(jump()["object"], nodes[3]);
    let request = jump()["request"].as_u64().unwrap();
    follow(&["select", "node", "3"]).unwrap();
    assert_ne!(jump()["request"].as_u64().unwrap(), request);
    let select = json!({ "view": 0, "objects": [nodes[3]], "mode": "Replace" });
    world.call::<()>("model/view/select", select).unwrap();
    assert_eq!(jump(), Json::Null, "a normal click on even the same object cancels a pending scroll");

    let message = |link: &[&str]| follow(link).unwrap_err().message;
    assert_eq!(message(&["select", "mesh", "2"]), world.text("MODEL_Link_No_Object", &[&2]));
    assert_eq!(message(&["select", "mesh", "x"]), world.text("MODEL_Command_Invalid_Select_Index", &[&"x"]));
    assert_eq!(message(&["load", "c1010", "Part"]), world.text("MODEL_Link_No_File", &[&"c1010"]));
    assert!(follow(&["open"]).is_err());
}

/// The caller holds c1000's binder. Its names are still being read, before the FLVER load even starts.
fn wait_for_binder(world: &World) -> TaskId {
    world.edit(|project| ModelEditor.navigate(project, &["load", "c1000"]));
    let task = world.call("model/view/choose", viewed(world)["asked"].clone()).unwrap();
    let start = Instant::now();
    while !viewed(world)["asked"].is_null() {
        assert!(start.elapsed() < Duration::from_secs(60), "The choice wasn't taken");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(world.view(0, |view| view.loading().is_none()));
    task
}

#[test]
fn a_select_during_the_binder_read_waits_for_its_model() {
    let world = two_files();
    let old = world.show(0, "c1010").unwrap().unwrap();
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let task = wait_for_binder(&world);
    world.edit(|project| ModelEditor.navigate(project, &["select", "node", "3"]));
    assert_eq!(world.view(0, ModelView::model), Some(old));
    assert!(world.view(0, |view| view.selection().is_empty()));
    drop(held);
    world.host.shared.tasks().wait(task).unwrap();
    let new = world.view(0, ModelView::model).unwrap();
    assert_ne!(new, old);
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [world.objects(new, ObjectKind::Node)[3]]);
}

#[test]
fn a_later_manual_selection_cancels_a_waiting_object_jump() {
    let world = two_files();
    let old = world.show(0, "c1010").unwrap().unwrap();
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let task = wait_for_binder(&world);
    world.edit(|project| ModelEditor.navigate(project, &["select", "node", "3"]));
    let selected = world.objects(old, ObjectKind::Mesh)[0];
    let click = json!({ "view": 0, "objects": [selected], "mode": "Replace" });
    world.call::<()>("model/view/select", click).unwrap();
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [selected]);
    drop(held);
    world.host.shared.tasks().wait(task).unwrap();
    assert_ne!(world.view(0, ModelView::model).unwrap(), old);
    assert!(world.view(0, |view| view.selection().is_empty()));
    assert!(world.call::<Json>("model/contents/info", json!({ "view": 0 })).unwrap()["jump"].is_null());
}

#[test]
fn late_tasks_for_the_same_file_never_take_a_newer_link() {
    let world = two_files();
    let follow = |link: &[&str]| world.edit(|project| ModelEditor.navigate(project, link));
    let ask = || {
        follow(&["load", "c1000"]);
        viewed(&world)["asked"].clone()
    };
    let late = ask();
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let reading = wait_for_binder(&world);
    let newest = ask();
    assert_ne!(request(&late), request(&newest));
    follow(&["select", "mesh", "1"]);
    drop(held);
    world.host.shared.tasks().wait(reading).unwrap();
    let choose = |args| world.task::<Option<DocId>>("model/view/choose", args).unwrap();
    assert_eq!(choose(late), None);
    assert_eq!(viewed(&world)["asked"], newest);
    assert_eq!(world.view(0, ModelView::model), None);
    let model = choose(newest.clone()).unwrap();
    assert_eq!(choose(newest), None, "a duplicated callback must not reload the model");
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [world.objects(model, ObjectKind::Mesh)[1]]);
}

#[test]
fn cancelled_and_failed_binder_reads_release_their_selection() {
    let world = World::new(&[
        ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model())])),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
        ("chr/c1020.chrbnd.dcx", b"BND4 and no more".to_vec()),
    ]);
    let old = world.show(0, "c1010").unwrap().unwrap();
    let nodes = world.objects(old, ObjectKind::Node);
    let follow = |link: &[&str]| world.edit(|project| ModelEditor.navigate(project, link));
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let task = wait_for_binder(&world);
    follow(&["select", "mesh", "1"]);
    world.host.shared.tasks().cancel(task).unwrap();
    drop(held);
    assert_eq!(world.host.shared.tasks().wait(task).unwrap_err().code, ErrorCode::Cancelled);
    follow(&["select", "node", "3"]);
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [nodes[3]]);
    follow(&["load", "c1020"]);
    follow(&["select", "mesh", "0"]);
    let choose = || world.task::<Option<DocId>>("model/view/choose", viewed(&world)["asked"].clone());
    assert!(choose().is_err());
    follow(&["select", "node", "2"]);
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [nodes[2]]);
    follow(&["load", "c1000"]);
    assert_ne!(choose().unwrap().unwrap(), old);
    assert!(world.view(0, |view| view.selection().is_empty()));
}

#[test]
fn contents_are_a_tree() {
    let (world, model) = World::with_model();
    let closed = drawn(&contents(&world, ""));
    assert_eq!((closed.len(), closed[2].as_str()), (11, " +Dummy (3)"));
    world.set(|settings| {
        settings.ModelEditor_Contents_Auto_Open_Tree = true;
        settings.ModelEditor_Contents_Node_Hierarchy = true;
        settings.ModelEditor_Contents_NodeNameInMeshEntry = true;
    });
    let rows = contents(&world, "");
    let expected = [
        "-c1000",
        " CLM2",
        " -Dummy (3)",
        "  Master [100]",
        "  Master [101]",
        "  Spine [100]",
        " EDGE",
        " GRASS",
        " HKX",
        " HKXPWV",
        " -Material (2)",
        "  Cloth",
        "  Skin",
        " -Mesh (2)",
        "  Skin [Body]",
        "  Cloth [Body]",
        " -Node (7)",
        "  -Master",
        "   -Pelvis",
        "    -Spine",
        "     Hand",
        "     Spine [100]",
        "    Tail",
        "   Body",
        "   Master [100]",
        "   Master [101]",
        "  Unused",
        " -Skeleton (1)",
        "  Entry 0",
    ];
    assert_eq!(drawn(&rows), expected);
    let mut ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), rows.len(), "every row has an id of its own");

    let fold = |row: u32, open: bool| {
        world.call::<()>("model/contents/fold", json!({ "view": 0, "row": row, "open": open })).unwrap();
    };
    let row = |label: &str| rows.iter().find(|row| row.cells[0] == label).unwrap().id;
    fold(row("Pelvis"), false);
    fold(row("Dummy (3)"), false);
    fold(row("Material (2)"), false);
    fold(row("Mesh (2)"), false);
    fold(row("Skeleton (1)"), false);
    let left = drawn(&contents(&world, ""));
    assert_eq!(left[1..3], [" CLM2", " +Dummy (3)"]);
    assert_eq!(
        left[10..],
        ["  -Master", "   +Pelvis", "   Body", "   Master [100]", "   Master [101]", "  Unused", " +Skeleton (1)"]
            .map(str::to_owned)
    );

    // What is selected elsewhere is opened
    let hand = world.objects(model, ObjectKind::Node)[3];
    let select = json!({ "view": 0, "objects": [hand], "mode": "Replace" });
    world.call::<()>("model/view/select", select).unwrap();
    assert_eq!(world.call::<Json>("model/contents/reveal", json!({ "view": 0 })).unwrap(), json!(hand));
    let shown = contents(&world, "");
    let found = shown.iter().find(|row| row.id == hand).unwrap();
    assert!(found.selected && found.active);

    world.set(|settings| {
        settings.ModelEditor_Contents_Node_Hierarchy = false;
        settings.ModelEditor_Contents_NodeNameInMeshEntry = false;
    });
    let flat = drawn(&contents(&world, "tail"));
    assert_eq!(flat, ["c1000", " Node (1/7)", "  Tail"]);
    assert_eq!(drawn(&contents(&world, "skin")), ["c1000", " Material (1/2)", "  Skin", " Mesh (1/2)", "  Skin"]);
    assert_eq!(contents(&world, "").len(), 1 + 10 + 7);
}

#[test]
fn dummies_are_found_by_reference_id() {
    let (world, _) = World::with_model();
    let found =
        |text: &str| labels(&contents(&world, text)).iter().map(|label| (*label).to_owned()).collect::<Vec<_>>();
    assert_eq!(found("ref:100"), ["c1000", "Dummy (2/3)", "Master [100]", "Spine [100]"]);
    assert_eq!(found("REF: 101-200, 7"), ["c1000", "Dummy (1/3)", "Master [101]"]);
    assert_eq!(found("ref:").len(), 5);
    assert_eq!(found("ref:5"), ["c1000"]);
}

#[test]
fn rows_select_the_objects() {
    let (world, model) = World::with_model();
    world.set(|settings| {
        settings.ModelEditor_Contents_Auto_Open_Tree = true;
        settings.ModelEditor_Contents_Node_Hierarchy = true;
    });
    let args = || json!({ "view": 0, "text": "", "exact": false });
    let selection = || world.view(0, |view| view.selection().to_vec());
    let dummies = world.objects(model, ObjectKind::Dummy);
    // The dummy under its bone is the same dummy
    let nested = dummies[2] | 1 << 31;
    world.click("model/contents", args(), json!({ "kind": "One", "id": nested }), "Replace").unwrap();
    assert_eq!(selection(), [dummies[2]]);
    let rows = contents(&world, "");
    let state = |id: u32| rows.iter().find(|row| row.id == id).map(|row| (row.selected, row.active)).unwrap();
    assert_eq!((state(nested), state(dummies[2])), ((true, true), (true, false)));

    world.click("model/contents", args(), json!({ "kind": "One", "id": dummies[0] }), "Toggle").unwrap();
    assert_eq!(selection(), [dummies[2], dummies[0]]);
    // The row of the model is no object
    world.click("model/contents", args(), json!({ "kind": "One", "id": model.0 }), "Replace").unwrap();
    assert!(selection().is_empty());
}

#[test]
fn objects_can_be_hidden() {
    let (world, model) = World::with_model();
    let set = |object: Option<u32>, same_kind: bool, visible: bool| {
        let args = json!({ "view": 0, "object": object, "sameKind": same_kind, "visible": visible });
        world.call::<()>("model/contents/set-visible", args).unwrap();
    };
    let hidden = |kind: ObjectKind| {
        let objects = world.objects(model, kind);
        world.view(0, |view| objects.iter().filter(|object| view.is_hidden(**object)).count())
    };
    let meshes = world.objects(model, ObjectKind::Mesh);
    set(Some(meshes[0]), false, false);
    assert_eq!(hidden(ObjectKind::Mesh), 1);
    set(Some(meshes[1]), true, false);
    assert_eq!((hidden(ObjectKind::Mesh), hidden(ObjectKind::Node)), (2, 0));
    set(None, false, false);
    assert_eq!((hidden(ObjectKind::Mesh), hidden(ObjectKind::Node)), (2, 7));
    set(None, false, true);
    assert_eq!((hidden(ObjectKind::Mesh), hidden(ObjectKind::Node)), (0, 0));
}

#[test]
fn the_menu_of_the_model_knows_what_would_be_lost() {
    let world = World::characters();
    let info = || world.call::<Json>("model/contents/info", json!({ "view": 0 })).unwrap();
    assert_eq!(info(), Json::Null);
    world.show(0, "c1000").unwrap();
    let path = "/chr/c1000.chrbnd.dcx";
    let mut expected = json!({ "name": "c1000", "path": path, "hasCollision": false, "hasChanges": false });
    expected["needsVanilla"] = json!(true);
    assert_eq!(info(), expected);
    world.call::<Json>("model/object/add-bone", json!({ "view": 0 })).unwrap();
    assert_eq!(info()["hasChanges"], json!(true));
}
