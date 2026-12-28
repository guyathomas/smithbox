//! The tools that work on more than the selected entries.

mod world;

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sb_contract::services::platform::{MessageOptions, PickOptions, Platform};
use sb_contract::*;
use sb_settings::{ExportModifier, ExportType, FmgImportType, ImportBehavior, TextContainerCategory};
use serde_json::{json, Value as Json};
use world::World;

/// Only its clipboard is asked for.
#[derive(Default)]
struct Desk(Mutex<String>);

impl Platform for Desk {
    fn pick_file(&self, _: &PickOptions) -> Result<Option<String>> {
        unreachable!()
    }
    fn pick_files(&self, _: &PickOptions) -> Result<Option<Vec<String>>> {
        unreachable!()
    }
    fn pick_folder(&self, _: &PickOptions) -> Result<Option<String>> {
        unreachable!()
    }
    fn pick_save_path(&self, _: &PickOptions) -> Result<Option<String>> {
        unreachable!()
    }
    fn open_folder(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn reveal_file(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn open_link(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn message(&self, _: &MessageOptions) -> Result<()> {
        unreachable!()
    }
    fn confirm(&self, _: &MessageOptions) -> Result<bool> {
        unreachable!()
    }
    fn read_clipboard(&self) -> Result<String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn write_clipboard(&self, text: &str) -> Result<()> {
        text.clone_into(&mut self.0.lock().unwrap());
        Ok(())
    }
}

fn with_clipboard(world: &World) -> Arc<Desk> {
    let desk = Arc::new(Desk::default());
    world.host.shared.provide::<dyn Platform>(desk.clone());
    desk
}

/// The cells of all rows of a list.
fn cells(world: &World, source: &str, run: &Json) -> Vec<Vec<String>> {
    rows(world, source, run).iter().map(|row| serde_json::from_value(row["cells"].clone()).unwrap()).collect()
}

fn rows(world: &World, source: &str, run: &Json) -> Vec<Json> {
    let list = world.call("list/open", json!({ "source": source, "args": { "view": 0, "run": run } }))["list"].clone();
    world.call("list/window", json!({ "list": list, "first": 0, "count": 10_000 }))["rows"].as_array().unwrap().clone()
}

fn query(term: &str) -> Json {
    json!({ "term": term, "within": "PrimaryLanguage", "by": "All", "ignoreCase": true })
}

fn search(world: &World, query: Json) -> Json {
    world.run("text/search/run", json!({ "view": 0, "query": query })).unwrap()
}

#[test]
fn bindings() {
    assert_bindings("ed-text/tools", ed_text::tools::register);
}

#[test]
fn reload_checks_serialize_a_snapshot_of_the_selected_texts() {
    let world = World::weapons();
    let check = |source: &str| world.run("text/reload/check", json!({ "view": 0, "source": source })).unwrap();
    let before = check("Selected");
    assert_eq!(before["game"], "DS3");
    assert_eq!(before["supported"], true);
    let first = &before["files"][0];
    assert_eq!(first["name"], "item_dlc2 / 武器名.fmg [11]");
    assert_eq!(first["path"], format!("/{}", world::NEWEST));
    assert_eq!(first["range"], json!([1, 1000]));
    assert!(first["bytes"].as_u64().unwrap() > 0);
    assert_eq!(first["modified"], false);
    assert_eq!(check("Container")["files"].as_array().unwrap().len(), 4);
    assert_eq!(check("Modified")["files"], json!([]));
    let vanilla = check("Vanilla");
    world.select(7, "Replace");
    world.call("text/selection/edit", json!({ "view": 0, "with": { "kind": "Set", "text": "x" } }));
    let edited = check("Modified");
    assert_eq!(edited["files"].as_array().unwrap().len(), 1);
    assert_eq!(edited["files"][0]["modified"], true);
    assert_ne!(edited["files"][0]["bytes"], first["bytes"]);
    assert_eq!(check("Selected"), edited);
    assert_eq!(check("Vanilla"), vanilla);
    world.undo();
    // Text uses AnyEdit. Undo restores the payload but leaves it dirty until save.
    let restored = check("Modified");
    assert_eq!(restored["files"][0]["bytes"], first["bytes"]);
    assert_eq!(restored["files"][0]["modified"], true);
    let cx = TaskContext::detached(&world.host, Some(world.id));
    ed_text::text_core::TextEditor.save(&cx, SaveScope::Current { view: 0 }).unwrap();
    assert_eq!(check("Modified")["files"], json!([]));
    assert_eq!(check("Selected"), before);
    assert!(world.run("text/reload/check", json!({ "view": 300, "source": "Selected" })).is_err());
}

#[test]
fn searching() {
    let world = World::new();
    let desk = with_clipboard(&world);
    // Nothing has to be open. The older container isn't used by the game, and the list hides it
    let state = search(&world, query("blade"));
    assert_eq!(state["found"], 4);
    let places: Vec<_> =
        cells(&world, "text/search", &state["run"]).into_iter().map(|cells| cells.join(": ")).collect();
    assert_eq!(places.len(), 4);
    assert!(places[0].ends_with(" - 2: Blade") && places[1].ends_with(" - 7: New Blade"), "{places:?}");
    assert!(places[2].ends_with(" - 1: A small blade"), "{places:?}");
    assert_eq!(world.of_view("text/search/state"), state);

    let mut wide = query("d");
    wide["within"] = json!("AllLanguages");
    wide["by"] = json!("Text");
    wide["ignoreCase"] = json!(false);
    let state = search(&world, wide);
    let found = cells(&world, "text/search", &state["run"]);
    assert!(found.iter().all(|cells| cells[0].starts_with("English: ") && cells[1].contains('d')), "{found:?}");

    // An ID is the whole one, and many lines are one in a row
    let state = search(&world, query("1000"));
    assert_eq!(cells(&world, "text/search", &state["run"])[0][1], "Up <...>");
    assert_eq!(world.run("text/search/copy", json!({ "view": 0 })).unwrap(), 1);
    let copied: Json = serde_json::from_str(&desk.read_clipboard().unwrap()).unwrap();
    assert!(copied.to_string().contains("Up\\nDown"), "{copied}");

    assert_eq!(search(&world, query("")), Json::Null);
    world.of_view("text/search/clear");
    assert!(world.of_view("text/search/state").is_null());
    assert!(cells(&world, "text/search", &state["run"]).is_empty());
}

#[test]
fn a_result_is_shown_and_can_be_gone() {
    let world = World::weapons();
    let state = search(&world, query("small blade"));
    let run = &state["run"];
    let row = rows(&world, "text/search", run)[0].clone();
    assert_eq!(row["selected"], false);
    let args = json!({ "source": "text/search", "args": { "view": 0, "run": run } });
    let list = world.call("list/open", args)["list"].clone();
    let select = || {
        let rows = json!({ "kind": "One", "id": row["id"] });
        world.try_call("list/select", json!({ "list": list, "rows": rows, "mode": "Replace" }))
    };
    select().unwrap();
    assert_eq!(world.selected(), (vec!["1".to_owned()], Some("1".to_owned())));
    assert_eq!(world.entries(), ["1 A small blade", "2 A long blade"]);
    assert_eq!(rows(&world, "text/search", run)[0]["selected"], true);
    world.settings(|all| all.TextEditor_Text_Entry_Enable_Grouped_Entries = false);
    world.of_view("text/selection/delete");
    assert!(select().is_err());
}

fn replacement(pattern: &str, with: &str) -> Json {
    json!({
        "pattern": pattern, "with": with, "within": "PrimaryLanguage", "by": "All",
        "ignoreCase": false, "multiLine": false, "singleLine": false, "ignoreSpace": false,
    })
}

fn preview(world: &World, replacement: Json) -> std::result::Result<Json, String> {
    world.run("text/replace/preview", json!({ "view": 0, "replacement": replacement }))
}

#[test]
fn replacing() {
    let world = World::weapons();
    world.settings(|all| all.TextEditor_Text_File_List_Grouped_Display = false);
    let state = preview(&world, replacement(r"(\w+) blade", "$1 sword")).unwrap();
    assert_eq!((&state["found"], &state["included"]), (&json!(2), &json!(2)));
    let run = &state["run"];
    let found = rows(&world, "text/replace", run);
    assert_eq!(found[0]["cells"][2], "A small blade");
    assert_eq!(found[0]["cells"][3], "A small sword");
    assert_eq!(found[0]["cells"][4], "1");

    let include = |entries: Json, included: bool| {
        let args = json!({ "view": 0, "run": run, "entries": entries, "included": included });
        world.call("text/replace/include", args)["included"].clone()
    };
    assert_eq!(include(json!(null), false), 0);
    assert_eq!(include(json!([found[1]["id"], 999_999]), true), 1);
    let of_run = json!({ "view": 0, "run": run });
    assert_eq!(world.call("text/replace/apply", of_run.clone()), 1);
    // It is applied once
    assert!(world.try_call("text/replace/apply", of_run).is_err());
    world.show_file(21);
    assert_eq!(world.entries(), ["1 A small blade", "2 A long sword"]);
    world.undo();
    assert_eq!(world.entries(), ["1 A small blade", "2 A long blade"]);

    let mut options = replacement("^ BLADE $", "x");
    options["ignoreCase"] = json!(true);
    options["ignoreSpace"] = json!(true);
    assert_eq!(preview(&world, options).unwrap()["found"], 1);
    let mut of_id = replacement("1000", "x");
    of_id["by"] = json!("Id");
    // The texts don't have the number
    assert_eq!(preview(&world, of_id).unwrap()["found"], 0);
    assert!(preview(&world, replacement("", "x")).unwrap().is_null());
    assert!(preview(&world, replacement("(", "x")).unwrap_err().len() > 5);
}

fn exported(scope: ExportType, filter: ExportModifier) -> Json {
    json!({ "view": 0, "scope": scope, "filter": filter })
}

fn export(world: &World, scope: ExportType, filter: ExportModifier) -> Json {
    let mut args = exported(scope, filter);
    args["quick"] = json!(false);
    args["overwrite"] = json!(false);
    args["name"] = Json::Null;
    world.run("text/export/run", args).unwrap()
}

/// The files and IDs of an export.
fn ids(text: &Json) -> Vec<(i64, Vec<i64>)> {
    let text: Json = serde_json::from_str(text.as_str().unwrap()).unwrap();
    let files = text["FmgWrappers"].as_array().unwrap().iter();
    let ids = |file: &Json| {
        let entries = file["Fmg"]["Entries"].as_array().unwrap().iter();
        (file["ID"].as_i64().unwrap(), entries.map(|entry| entry["ID"].as_i64().unwrap()).collect())
    };
    files.map(ids).collect()
}

#[test]
fn exporting() {
    let world = World::new();
    let name = |scope, filter| world.call("text/export/name", exported(scope, filter));
    assert!(name(ExportType::Container, ExportModifier::None)["problem"].is_string());
    world.open("item_dlc2", "English");
    world.show_file(11);
    world.select(2, "Replace");
    assert_eq!(name(ExportType::FMG_Entries, ExportModifier::UniqueOnly)["name"], "item_dlc2-english-11-2-unique");

    let all = export(&world, ExportType::Container, ExportModifier::None);
    let path = PathBuf::from(all["path"].as_str().unwrap());
    assert!(path.ends_with("project/.smithbox/Workflow/Exported Text/item_dlc2-english.json"), "{all}");
    assert_eq!(fs::read_to_string(path).unwrap(), all["text"].as_str().unwrap());
    assert_eq!(ids(&all["text"]), [(10, vec![5]), (11, vec![1, 2, 3, 7, 1000]), (21, vec![1, 2]), (25, vec![1])]);
    let again = export(&world, ExportType::Container, ExportModifier::None);
    assert_eq!((&again["exists"], &again["text"]), (&json!(true), &json!("")));

    let of = |scope, filter| ids(&export(&world, scope, filter)["text"]);
    assert_eq!(of(ExportType::Container, ExportModifier::ModifiedOnly), [(11, vec![2, 7])]);
    assert_eq!(of(ExportType::FMG, ExportModifier::UniqueOnly), [(11, vec![7])]);
    assert_eq!(of(ExportType::FMG_Entries, ExportModifier::None), [(11, vec![2]), (21, vec![2])]);
    world.settings(|all| all.TextEditor_Text_Export_Include_Grouped_Entries = false);
    world.select(1, "Toggle");
    assert_eq!(of(ExportType::FMG_Entries, ExportModifier::None), [(11, vec![1, 2])]);

    let mut quick = exported(ExportType::FMG, ExportModifier::None);
    quick["quick"] = json!(true);
    quick["overwrite"] = json!(false);
    quick["name"] = json!("a/b");
    let quick = world.run("text/export/run", quick).unwrap();
    assert!(quick["path"].as_str().unwrap().contains("quick_export-"), "{quick}");
}

#[test]
fn the_list_of_exports() {
    let world = World::weapons();
    let list = || world.run("text/exports", json!(null)).unwrap().as_array().unwrap().clone();
    assert!(list().is_empty());
    let path = export(&world, ExportType::FMG, ExportModifier::None)["path"].clone();
    let folder = PathBuf::from(path.as_str().unwrap()).parent().unwrap().to_owned();
    fs::write(folder.join("broken.json"), "{").unwrap();
    fs::write(folder.join("other.json"), "{}").unwrap();
    let found = list();
    assert_eq!(found.len(), 1);
    let about = ["name", "container", "language", "files", "entries", "inProject"].map(|key| found[0][key].clone());
    assert_eq!(json!(about), json!(["item_dlc2-english-11", "item_dlc2", "English", 1, 5, true]));

    let rename = |path: &Json, name: &str| world.run("text/exports/rename", json!({ "path": path, "name": name }));
    assert!(rename(&path, " ").is_err());
    assert!(rename(&path, "a/b").is_err());
    assert!(rename(&path, "other").is_err());
    let new = rename(&path, "mine").unwrap();
    assert_eq!((list()[0]["name"].as_str(), &list()[0]["path"]), (Some("mine"), &new));

    // Only what is in the list
    let outside = world.folder.join("outside.json");
    fs::copy(new.as_str().unwrap(), &outside).unwrap();
    assert!(world.run("text/exports/archive", json!({ "path": outside })).is_err());
    world.run("text/exports/archive", json!({ "path": new })).unwrap();
    assert!(list().is_empty() && folder.join("Archive/mine.json").exists());
    let path = export(&world, ExportType::FMG, ExportModifier::None)["path"].clone();
    let new = rename(&path, "mine").unwrap();
    world.run("text/exports/archive", json!({ "path": new })).unwrap();
    assert_eq!(fs::read_dir(folder.join("Archive")).unwrap().count(), 2);

    // The folder that the user chose is there too
    let chosen = world.folder.join("chosen");
    world.settings(|all| all.TextEditor_DataTransfer_Export_Directory = chosen.display().to_string());
    export(&world, ExportType::FMG, ExportModifier::None);
    assert_eq!(list().iter().map(|one| one["inProject"].clone()).collect::<Vec<_>>(), [false]);
}

fn load(world: &World, from: Json, scope: FmgImportType, mode: ImportBehavior) -> std::result::Result<Json, String> {
    world.run("text/import/load", json!({ "view": 0, "from": from, "scope": scope, "mode": mode }))
}

fn counts(plan: &Json) -> [i64; 4] {
    ["added", "changed", "kept", "identical"].map(|key| plan[key].as_i64().unwrap())
}

#[test]
fn importing() {
    let world = World::weapons();
    let desk = with_clipboard(&world);
    let clipboard = json!({ "kind": "Clipboard" });
    let container = FmgImportType::Container;
    assert!(load(&world, clipboard.clone(), container, ImportBehavior::Append).is_err());
    desk.write_clipboard("no export").unwrap();
    assert!(load(&world, clipboard.clone(), container, ImportBehavior::Append).is_err());

    let all = export(&world, ExportType::Container, ExportModifier::None);
    desk.write_clipboard(all["text"].as_str().unwrap()).unwrap();
    let file = json!({ "kind": "File", "path": all["path"] });
    let plan = load(&world, file.clone(), container, ImportBehavior::Append).unwrap();
    assert_eq!(counts(&plan), [0, 0, 0, 9]);
    assert!(plan["otherSource"].is_null());

    world.settings(|all| all.TextEditor_Text_Entry_Enable_Grouped_Entries = false);
    world.select(1, "Replace");
    world.of_view("text/selection/delete");
    let state = preview(&world, replacement("^Blade", "Knife")).unwrap();
    world.call("text/replace/apply", json!({ "view": 0, "run": state["run"] }));
    let before = world.entries();
    // The plan follows the texts
    assert_eq!(counts(&world.of_view("text/import/plan")), [1, 0, 1, 7]);
    let plan = load(&world, clipboard, FmgImportType::FMG, ImportBehavior::Replace).unwrap();
    assert_eq!((counts(&plan), plan["unmatched"].as_array().unwrap().len()), ([1, 1, 0, 3], 3));
    let changed = json!({ "kind": "Changed", "id": 2, "old": "Knife", "new": "Blade" });
    assert_eq!(plan["files"][0]["rows"][1], changed);

    assert!(world.try_call("text/import/apply", json!({ "view": 0, "id": 0 })).is_err());
    let apply = json!({ "view": 0, "id": plan["id"] });
    let message = world.call("text/import/apply", apply.clone());
    assert!(message.as_str().unwrap().contains("item_dlc2-english"), "{message}");
    assert_eq!(world.entries()[..2], ["1 Dagger", "2 Blade"]);
    assert!(world.of_view("text/import/plan").is_null());
    assert!(world.try_call("text/import/apply", apply).is_err());
    world.undo();
    assert_eq!(world.entries(), before);

    // Into another language, where one of the files is
    world.open("item_dlc2", "French");
    let plan = load(&world, file, container, ImportBehavior::Append).unwrap();
    assert_eq!((counts(&plan), plan["unmatched"].as_array().unwrap().len()), ([4, 0, 1, 0], 3));
    world.of_view("text/import/clear");
    assert!(world.of_view("text/import/plan").is_null());
}

#[test]
fn syncing_languages() {
    let world = World::weapons();
    assert_eq!(world.call("text/primary-language", json!(null)), json!(TextContainerCategory::English));
    let sync = |source: TextContainerCategory| {
        world.run("text/sync/run", json!({ "view": 0, "source": source, "targets": [TextContainerCategory::French] }))
    };
    assert!(sync(TextContainerCategory::None).is_err());
    let done = sync(TextContainerCategory::English).unwrap();
    // The changed one isn't there in French, so only the new one goes over
    assert_eq!((&done["added"], &done["changed"]), (&json!(1), &json!(0)));
    world.open("item_dlc2", "French");
    world.show_file(11);
    assert_eq!(world.entries(), ["1 Dague", "7 New Blade"]);
    world.undo();
    assert_eq!(world.entries(), ["1 Dague"]);

    world.settings(|all| {
        all.TextEditor_LanguageSync_IncludeDefaultEntries = true;
        all.TextEditor_LanguageSync_IncludeUniqueEntries = false;
    });
    let target = world.of_view("text/view")["container"]["container"].clone();
    let sources = world.call("text/sync/sources", json!(null));
    let of = |container: &Json| {
        sources.as_array().unwrap().iter().find(|one| one["container"] == *container).unwrap().clone()
    };
    let own = of(&target)["sources"].clone();
    assert_eq!((own.as_array().unwrap().len(), &own[0]["language"]), (1, &json!("English")));
    let from = json!({ "view": 0, "target": target, "source": own[0]["container"], "fmg": null });
    let done = world.run("text/sync/from", from.clone()).unwrap();
    assert_eq!((&done["added"], &done["changed"]), (&json!(0), &json!(1)));
    assert_eq!(world.entries(), ["1 TRANSLATE: Dagger"]);
    // It is that already
    assert_eq!(world.run("text/sync/from", from).unwrap()["changed"], 0);
}

#[test]
fn translation_coverage() {
    let world = World::new();
    let coverage = |source: TextContainerCategory| world.run("text/coverage", json!({ "source": source })).unwrap();
    let found = coverage(TextContainerCategory::English);
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!((&found[0]["language"], &found[0]["identical"]), (&json!("French"), &json!(0)));
    let missing: Vec<_> = found[0]["files"].as_array().unwrap().iter().map(|file| file["missing"].clone()).collect();
    // Entries without a text need no translation
    assert_eq!(json!(missing), json!([[5], [2, 7, 1000], [1, 2], [1]]));
    let link = json!([found[0]["files"][1]["container"], found[0]["files"][1]["name"]]);
    assert_eq!(link, json!(["item_dlc2", "武器名.fmg"]));
}

#[test]
fn dumping() {
    let world = World::new();
    let folder = world.folder.join("dump");
    assert!(world.run("text/dump", json!({ "folder": "dump" })).is_err());
    assert_eq!(world.run("text/dump", json!({ "folder": folder })).unwrap(), 6);
    let text = fs::read_to_string(folder.join("msg/engus/item_dlc2/11 - 武器名.fmg.txt")).unwrap();
    assert_eq!(text.lines().next(), Some("1;Dagger"));
    assert!(folder.join("msg/frafr/item_dlc2").is_dir());
}
