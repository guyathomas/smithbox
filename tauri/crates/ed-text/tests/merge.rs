//! The text merge: with a mod folder, an export and another project.

mod world;

use std::fs;

use sb_contract::*;
use sb_core::app_host::Projects;
use sb_settings::TextContainerCategory;
use serde_json::{json, Value as Json};
use world::{of_mod, World, FRENCH, NEWEST};

const ENGLISH: TextContainerCategory = TextContainerCategory::English;

fn folder(world: &World) -> Json {
    let folder = world.folder.join("mod/msg/engus");
    // One further in is as good as the root
    json!({ "kind": "Folder", "path": folder })
}

fn analyse(world: &World, from: &Json, languages: &[TextContainerCategory], conflicts: &str) -> Json {
    let args = json!({ "view": 0, "from": from, "languages": languages, "conflicts": conflicts });
    world.run("text/merge/analyse", args).unwrap();
    world.of_view("text/merge/state")
}

fn rows(world: &World, state: &Json, filter: &str) -> Vec<Json> {
    let args = json!({ "view": 0, "run": state["run"], "group": state["groups"][0]["id"], "filter": filter });
    let list = world.call("list/open", json!({ "source": "text/merge", "args": args }))["list"].clone();
    let window = world.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
    window["rows"].as_array().unwrap().clone()
}

fn cells(rows: &[Json]) -> Vec<String> {
    let row = |row: &Json| {
        let cells = row["cells"].as_array().unwrap();
        cells.iter().take(4).map(|cell| cell.as_str().unwrap()).collect::<Vec<_>>().join(" ")
    };
    rows.iter().map(row).collect()
}

fn choose(world: &World, state: &Json, items: Json, choice: &str) -> Result<Json> {
    world.try_call("text/merge/choose", json!({ "view": 0, "run": state["run"], "items": items, "choice": choice }))
}

fn apply(world: &World, state: &Json) -> Result<Json> {
    world.try_call("text/merge/apply", json!({ "view": 0, "run": state["run"] }))
}

fn undo(world: &World) {
    world.call("edit/undo", json!({ "editor": "text", "view": 0 }));
}

#[test]
fn a_mod_folder_is_merged_in_one_step() {
    let world = World::weapons();
    let before = world.entries();
    let state = analyse(&world, &folder(&world), &[ENGLISH], "AskEach");
    let group = &state["groups"][0];
    assert_eq!(state["groups"].as_array().unwrap().len(), 1);
    let counts = json!({ "added": 1, "changed": 1, "conflicts": 1, "unresolved": 1, "removed": 1 });
    assert_eq!(group["counts"], counts);
    assert!(group["label"].as_str().unwrap().starts_with("English - "), "{group}");
    // An FMG that the project doesn't have
    let notice = state["notices"][0]["details"].as_str().unwrap();
    assert!(notice.contains("New.fmg (99)"), "{notice}");

    let all = rows(&world, &state, "All");
    let expected = [
        "Changed Theirs 1 Knife",
        "Conflict Unresolved 2 Claymore",
        "Added Theirs 8 Bow",
        "Removed Mine 1000 Up <...>",
    ];
    assert_eq!(cells(&all), expected);
    let texts: Vec<_> = all[1]["cells"].as_array().unwrap()[4..].to_vec();
    assert_eq!(texts, ["Sword", "Blade", "Claymore"]);
    assert_eq!(cells(&rows(&world, &state, "Unresolved")), ["Conflict Unresolved 2 Claymore"]);
    assert_eq!(cells(&rows(&world, &state, "Removed")), ["Removed Mine 1000 Up <...>"]);

    // Nothing happens while a conflict is open
    assert_eq!(apply(&world, &state).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(world.entries(), before);
    choose(&world, &state, Json::Null, "Theirs").unwrap();
    // Only a conflict can be open
    assert!(choose(&world, &state, json!([all[0]["id"]]), "Unresolved").is_err());
    let merged = apply(&world, &state).unwrap();
    assert_eq!(merged["added"], 1);
    assert_eq!(world.entries(), ["1 Knife", "2 Claymore", "3 <null>", "7 New Blade", "8 Bow", "1000 Up <...>"]);
    assert_eq!(world.of_view("text/merge/state"), Json::Null);
    assert!(apply(&world, &state).is_err());
    undo(&world);
    assert_eq!(world.entries(), before);
}

#[test]
fn choices_say_what_is_taken() {
    let world = World::weapons();
    let from = folder(&world);
    let state = analyse(&world, &from, &[ENGLISH], "KeepMine");
    assert_eq!(state["unresolved"], 0);
    let all = rows(&world, &state, "All");
    choose(&world, &state, json!([all[0]["id"], all[2]["id"]]), "Mine").unwrap();
    choose(&world, &state, json!([all[3]["id"]]), "Theirs").unwrap();
    apply(&world, &state).unwrap();
    assert_eq!(world.entries(), ["1 Dagger", "2 Blade", "3 <null>", "7 New Blade"]);
    undo(&world);

    // An open conflict in a file that is left out doesn't matter, and nothing of the file is taken
    let state = analyse(&world, &from, &[ENGLISH], "AskEach");
    let include = json!({ "view": 0, "run": state["run"], "group": state["groups"][0]["id"], "included": false });
    world.call("text/merge/include", include);
    let before = world.entries();
    assert_eq!(apply(&world, &state).unwrap()["added"], 0);
    assert_eq!(world.entries(), before);
}

/// What was edited after the analysis stays as the user made it.
#[test]
fn later_edits_are_kept() {
    let world = World::weapons();
    let state = analyse(&world, &folder(&world), &[ENGLISH], "TakeTheirs");
    let entry = world.rows()[0]["id"].clone();
    world.call("text/entry/set-text", json!({ "view": 0, "changes": [{ "entry": entry, "text": "Mine now" }] }));
    let merged = apply(&world, &state).unwrap();
    assert_eq!(merged["messages"].as_array().unwrap().len(), 3, "{merged}");
    assert_eq!(world.entries()[..2], ["1 Mine now", "2 Claymore"]);
}

fn renumber(world: &World, entry: &Json, id: i32) {
    world.call("text/entry/set-id", json!({ "view": 0, "entry": entry, "id": id, "grouped": false }));
}

#[test]
fn renumbering_protects_a_reviewed_edit() {
    let world = World::weapons();
    let state = analyse(&world, &folder(&world), &[ENGLISH], "TakeTheirs");
    renumber(&world, &world.rows()[0]["id"], 110);
    let before = world.entries();
    let merged = apply(&world, &state).unwrap();
    assert_eq!(merged["messages"].as_array().unwrap().len(), 3, "{merged}");
    assert_eq!(world.entries(), ["2 Claymore", "3 <null>", "7 New Blade", "8 Bow", "110 Dagger", "1000 Up <...>"]);
    undo(&world);
    assert_eq!(world.entries(), before);
}

#[test]
fn renumbering_protects_a_reviewed_removal() {
    let world = World::weapons();
    let state = analyse(&world, &folder(&world), &[ENGLISH], "KeepMine");
    let removed = rows(&world, &state, "Removed");
    choose(&world, &state, json!([removed[0]["id"]]), "Theirs").unwrap();
    renumber(&world, &world.rows()[4]["id"], 110);
    let before = world.entries();
    let merged = apply(&world, &state).unwrap();
    assert_eq!(merged["messages"].as_array().unwrap().len(), 3, "{merged}");
    assert_eq!(world.entries(), ["1 Knife", "2 Blade", "3 <null>", "7 New Blade", "8 Bow", "110 Up <...>"]);
    undo(&world);
    assert_eq!(world.entries(), before);
}

#[test]
fn a_reviewed_edit_requires_the_same_first_duplicate() {
    let world = World::weapons();
    world.settings(|settings| settings.TextEditor_Text_Entry_Allow_Duplicate_ID = true);
    let entry = world.rows()[0]["id"].clone();
    let copy = json!({ "view": 0, "entries": [{ "entry": entry, "id": 1 }], "grouped": false });
    world.call("text/entry/duplicate", copy);
    let state = analyse(&world, &folder(&world), &[ENGLISH], "KeepMine");
    // Moving the original away and back puts it after the duplicate, with unchanged ID, UID and text.
    renumber(&world, &entry, 110);
    renumber(&world, &entry, 1);
    assert_eq!(world.rows()[1]["id"], entry);
    let merged = apply(&world, &state).unwrap();
    assert_eq!(merged["messages"].as_array().unwrap().len(), 3, "{merged}");
    assert_eq!(world.entries()[..2], ["1 Dagger", "1 Dagger"]);
    // A fresh review can still update the first entry alone.
    let state = analyse(&world, &folder(&world), &[ENGLISH], "KeepMine");
    apply(&world, &state).unwrap();
    assert_eq!(world.entries()[..2], ["1 Knife", "1 Dagger"]);
}

#[test]
fn a_row_shows_its_entry() {
    let world = World::new();
    let state = analyse(&world, &folder(&world), &[ENGLISH], "AskEach");
    let click = |at: usize| {
        let args = json!({ "view": 0, "run": state["run"], "group": state["groups"][0]["id"], "filter": "All" });
        let list = world.call("list/open", json!({ "source": "text/merge", "args": args }))["list"].clone();
        let row = rows(&world, &state, "All")[at]["id"].clone();
        world.call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": row }, "mode": "Replace" }));
    };
    // It isn't in the project: its file is shown
    click(2);
    assert_eq!(world.ids(), [1, 2, 3, 7, 1000]);
    click(1);
    assert_eq!(world.selected().1.as_deref(), Some("2"));
    assert_eq!(rows(&world, &state, "All")[1]["active"], true);
}

#[test]
fn an_export_is_merged_where_it_is_from() {
    let world = World::weapons();
    let entries = json!([{ "ID": 2, "Text": "Claymore" }, { "ID": 9, "Text": "Whip" }]);
    let fmg = |id: i32, name: &str| json!({ "ID": id, "Name": name, "Fmg": { "Entries": entries } });
    let write = |name: &str, source: Json, language: Json| {
        let file = json!({
            "Name": name, "SourceContainer": source, "SourceCategory": language,
            "FmgWrappers": [fmg(11, "武器名.fmg"), fmg(12, "Other.fmg")],
        });
        let path = world.folder.join(format!("{name}.json"));
        fs::write(&path, file.to_string()).unwrap();
        json!({ "kind": "File", "path": path })
    };
    let from = write("own", json!("item_dlc2"), json!("English"));
    let state = analyse(&world, &from, &[], "AskEach");
    // What an export doesn't have isn't deleted
    assert_eq!(cells(&rows(&world, &state, "All")), ["Conflict Unresolved 2 Claymore", "Added Theirs 9 Whip"]);
    assert!(state["notices"][0]["details"].as_str().unwrap().contains("Other.fmg (12)"), "{state}");

    // An old one goes into the selected container
    let from = write("old", Json::Null, Json::Null);
    assert_eq!(analyse(&world, &from, &[], "AskEach")["groups"].as_array().unwrap().len(), 1);
    let from = write("french", json!("item_dlc2"), json!("French"));
    let state = analyse(&world, &from, &[], "AskEach");
    assert!(state["groups"][0]["label"].as_str().unwrap().starts_with("French"), "{state}");
}

#[test]
fn another_project_is_merged() {
    let world = World::weapons();
    fs::create_dir_all(world.folder.join("other").join("msg/engus")).unwrap();
    fs::write(world.folder.join("other").join(NEWEST), of_mod()).unwrap();
    let descriptor = |guid: &str, game: ProjectType| Descriptor {
        project_guid: guid.to_owned(),
        project_name: format!("Project {guid}"),
        project_type: game,
        project_path: world.folder.join("other").display().to_string(),
        data_path: world.folder.join("game").display().to_string(),
        ..Descriptor::default()
    };
    world.host.shared.update(|projects: &mut Projects| {
        projects.list.push(descriptor("a", ProjectType::DS3).into());
        projects.list.push(descriptor("b", ProjectType::ER).into());
    });
    let from = |guid: &str| json!({ "kind": "Project", "guid": guid });
    let state = analyse(&world, &from("a"), &[ENGLISH], "TakeTheirs");
    assert!(state["summary"].as_str().unwrap().contains("Project a"), "{state}");
    assert_eq!(rows(&world, &state, "All").len(), 4);
    apply(&world, &state).unwrap();
    assert_eq!(world.entries()[..2], ["1 Knife", "2 Claymore"]);
    // Of another game
    let args = json!({ "view": 0, "from": from("b"), "languages": [ENGLISH], "conflicts": "KeepMine" });
    assert!(world.run("text/merge/analyse", args).is_err());
}

#[test]
fn new_entries_go_to_the_other_languages() {
    let world = World::weapons();
    let from = folder(&world);
    let french = world.folder.join("project").join(FRENCH);
    assert!(!french.exists());
    let state = analyse(&world, &from, &[ENGLISH], "KeepMine");
    apply(&world, &state).unwrap();
    assert_eq!(world.run("text/merge/gaps", json!({ "view": 0 })).unwrap(), json!({ "entries": 1, "gaps": 1 }));
    world.run("text/merge/fill", json!({ "view": 0 })).unwrap();
    assert_eq!(world.run("text/merge/gaps", json!({ "view": 0 })).unwrap(), Json::Null);
    world.open("item_dlc2", "French");
    world.show_file(11);
    assert_eq!(world.entries(), ["1 Dague", "8 TRANSLATE: Bow"]);
    undo(&world);
    // The entry that was merged is gone, so nothing is missing
    let state = analyse(&world, &from, &[ENGLISH], "KeepMine");
    assert!(state["groups"].as_array().unwrap().iter().all(|group| group["counts"]["added"] == 0));
}

#[test]
fn languages_follow_the_setting() {
    let world = World::new();
    let chosen = || {
        let all = world.call("text/merge/languages", Json::Null).as_array().unwrap().clone();
        all.iter().map(|one| (one["key"].as_str().unwrap().to_owned(), one["chosen"] == true)).collect::<Vec<_>>()
    };
    let of = |english, french| vec![("English".to_owned(), english), ("French".to_owned(), french)];
    assert_eq!(chosen(), of(true, false));
    world.settings(|settings| settings.TextEditor_Merge_Languages = "French, Nonsense".to_owned());
    assert_eq!(chosen(), of(false, true));
}

#[test]
fn a_folder_without_texts_is_refused() {
    let world = World::new();
    let empty = world.folder.join("a/b/c/d");
    fs::create_dir_all(&empty).unwrap();
    let args = json!({
        "view": 0, "from": { "kind": "Folder", "path": empty }, "languages": [ENGLISH], "conflicts": "KeepMine",
    });
    let error = world.run("text/merge/analyse", args).unwrap_err();
    assert!(error.contains("no text files"), "{error}");
}
