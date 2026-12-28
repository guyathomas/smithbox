//! Project categories from the tool through to the rendered list and the next load.
use super::*;
use sb_project::vfs::ProjectFiles;

const ASSETS: &str = "project/.smithbox/Assets/PARAM/SDT";
const FOLDER: &str = "project/.smithbox/Assets/PARAM/SDT/Param Categories";

#[test]
fn category_bindings() {
    assert_bindings("ed-param/categories", ed_param::categories::register);
}

impl World {
    fn category_task(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let task = self.call(&format!("param/categories/{name}"), args).unwrap();
        let start = Instant::now();
        loop {
            let mut answer = self.call("task/result", json!({ "task": task })).unwrap();
            match answer["kind"].as_str().unwrap() {
                "Pending" => {
                    assert!(start.elapsed() < Duration::from_secs(90));
                    std::thread::yield_now();
                }
                "Done" => return Ok(answer["result"].take()),
                _ => return Err(answer.to_string()),
            }
        }
    }

    fn categories(&self) -> Json {
        self.category_task("load", Json::Null).unwrap()
    }

    fn change_category(&self, panel: &Json, action: Json) -> std::result::Result<Json, String> {
        self.category_task("change", json!({ "revision": panel["revision"], "action": action }))
    }
}

fn entry<'a>(panel: &'a Json, key: &str) -> Option<&'a Json> {
    panel["items"].as_array().unwrap().iter().find(|item| item["key"] == key)
}

fn add(name: &str) -> Json {
    json!({ "kind": "Save", "key": null, "name": name, "params": [" NpcParam ", "NpcParam", ""], "position": "Top" })
}

#[test]
fn category_saves_update_the_lists_and_the_same_categories_load_after_reopening() {
    let world = World::new();
    let initial = world.categories();
    assert_eq!(initial["language"], "English");
    let revision = world.panel("params")["categoryRevision"].clone();
    assert_eq!(initial["projectFiles"], 0);
    let name = "../Actors:敵";
    let added = world.change_category(&initial, add(name)).unwrap();
    assert_ne!(world.panel("params")["categoryRevision"], revision);
    assert_eq!(entry(&added, name).unwrap()["params"], json!(["NpcParam"]));
    assert_eq!(world.params(json!({ "view": 0 }))[..2], [format!("#{name}"), "NpcParam".to_owned()]);
    assert!(world.change_category(&added, add(name)).is_err());
    let edit =
        json!({ "kind": "Save", "key": name, "name": "Characters", "params": ["NpcParam"], "position": "Bottom" });
    let saved = world.change_category(&added, edit).unwrap();
    assert_eq!(entry(&saved, name).unwrap()["position"], "Bottom");
    let (list, rows) = world.open("param/params", json!({ "view": 0 }));
    let occurrences: Vec<_> = rows.iter().filter(|row| row["cells"][1] == "NpcParam").collect();
    assert_eq!(occurrences.len(), 2);
    let first = &occurrences[0]["id"];
    let copy = &occurrences[1]["id"];
    assert_ne!(first, copy);
    assert_eq!(occurrences[1]["cells"][4], first.to_string());
    let heading = rows.iter().position(|row| row["cells"][0] == "Characters").unwrap();
    assert_eq!(&rows[heading + 1]["id"], copy);
    world
        .call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": copy }, "mode": "Replace" }))
        .unwrap();
    assert_eq!(&world.panel("params")["active"], first);
    assert_eq!(&world.panel("params")["activeCopy"], copy);
    assert_eq!(world.panel("rows")["paramName"], "NpcParam");
    let (_, reopened) = world.open("param/params", json!({ "view": 0 }));
    for id in [first, copy] {
        let row = reopened.iter().find(|row| &row["id"] == id).unwrap();
        assert_eq!(row["selected"], true);
        assert_eq!(row["active"], id == copy);
    }
    let (_, collapsed) = world.open("param/params", json!({ "view": 0, "closed": [rows[heading]["id"]] }));
    assert_eq!(collapsed.iter().find(|row| &row["id"] == first).unwrap()["active"], true);
    assert_eq!(world.panel("params")["activeCopy"], Json::Null);
    let mut files = files();
    for file in fs::read_dir(world.folder.join(FOLDER)).unwrap() {
        let file = file.unwrap();
        assert!(file.file_type().unwrap().is_file());
        files.insert(format!("{FOLDER}/{}", file.file_name().to_str().unwrap()), fs::read(file.path()).unwrap());
    }
    let next = World::of(&files);
    assert_eq!(next.categories()["items"], saved["items"]);
    let deleted = next.change_category(&saved, json!({ "kind": "Delete", "key": name })).unwrap();
    assert_eq!(deleted["items"], initial["items"]);
    assert_eq!(deleted["projectFiles"], 0);
}

#[test]
fn category_import_preserves_translations_and_restore_moves_project_files_aside() {
    let mut files = files();
    let legacy = json!({"Categories": [
        {"Key":"Weapons","Params":["EquipParamWeapon"], "ForceTop":true,
        "DisplayNames":[{"Language":"Japanese","Name":"武器"},{"Language":"English","Name":"Weapons"}]},
        {"Key":"Enemies","Params":["NpcParam"], "DisplayNames":[{"Language":"English","Name":"Enemies"}]}
    ]})
    .to_string();
    files.insert(format!("{ASSETS}/Param Categories.json"), legacy.as_bytes().to_vec());
    files.insert(format!("{FOLDER}/notes.txt"), b"notes".to_vec());
    let world = World::of(&files);
    let initial = world.categories();
    assert_eq!(initial["legacy"].as_array().unwrap().len(), 2);
    assert!(entry(&initial, "Weapons").is_none());
    let imported = world.change_category(&initial, json!({"kind":"Import"})).unwrap();
    assert_eq!(imported["projectFiles"], 2);
    let edit = json!({ "kind": "Save", "key": "Weapons", "name": "Arms", "params": ["EquipParamWeapon"], "position": "Normal" });
    let edited = world.change_category(&imported, edit).unwrap();
    assert_eq!(entry(&edited, "Weapons").unwrap()["name"], "Arms");
    world.settings(|settings| settings.ParamEditor_Annotation_Language = "Japanese".to_owned());
    let translated = world.categories();
    assert_eq!(entry(&translated, "Weapons").unwrap()["name"], "武器");
    assert!(world.change_category(&edited, json!({"kind":"Restore"})).is_err());
    let restored = world.change_category(&translated, json!({"kind":"Restore"})).unwrap();
    assert_eq!(restored["projectFiles"], 0);
    assert_eq!(fs::read_to_string(world.folder.join(ASSETS).join("Param Categories.json")).unwrap(), legacy);
    assert_eq!(fs::read(world.folder.join(FOLDER).join("notes.txt")).unwrap(), b"notes");
    assert!(world.folder.join("project/.backup").is_dir());
}

#[test]
fn category_deletion_masks_the_bundled_entry_and_restore_brings_it_back() {
    let world = World::new();
    let initial = world.categories();
    assert!(entry(&initial, "Common").is_some());
    let deleted = world.change_category(&initial, json!({"kind":"Delete", "key":"Common"})).unwrap();
    assert!(entry(&deleted, "Common").is_none());
    ParamEditor.load(&TaskContext::detached(&world.host, Some(world.id))).unwrap();
    world
        .host
        .read_project(world.id, |project| {
            let assets = project.parts.get::<ed_param::assets::ParamAssets>()?;
            assert!(!assets.categories.contains_key("Common"));
            Ok(())
        })
        .unwrap();
    let restored = world.change_category(&deleted, json!({"kind":"Restore"})).unwrap();
    assert_eq!(restored["items"], initial["items"]);
}

#[test]
fn category_edits_reject_changed_files_races_and_disabled_additions() {
    let mut data = files();
    let path = format!("{FOLDER}/mine.json");
    let original = r#"{"Key":"Mine","Params":["NpcParam"],"Extra":123,"DisplayNames":[
        {"Language":"Japanese","Name":"武器","Note":{"keep":[1,null]}},
        {"Language":"English","Name":"Weapons","Source":"project"},
        {"Language":"Japanese","Name":"別名","Note":"duplicate"}
    ]}"#
    .as_bytes();
    data.insert(path.clone(), original.to_vec());
    let world = World::of(&data);
    let initial = world.categories();
    let live = world.folder.join(path);
    let replacement = br#"{"Key":"Mine","Params":[]}"#;
    let edit = json!({"kind":"Save", "key":"Mine", "name":"Mine", "params":["ItemLotParam"], "position":"Top"});
    fs::write(&live, replacement).unwrap();
    assert!(world.change_category(&initial, edit.clone()).is_err());
    assert_eq!(fs::read(&live).unwrap(), replacement);
    let files = world.host.read_project(world.id, |p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let target = live.clone();
    fs::write(&live, original).unwrap();
    files.before_write(move |_| {
        fs::write(&target, replacement).unwrap();
        Ok(())
    });
    assert!(world.change_category(&initial, edit.clone()).is_err());
    assert_eq!(fs::read(&live).unwrap(), replacement);
    files.before_write(|_| Ok(()));
    fs::write(&live, original).unwrap();
    world.change_category(&initial, edit).unwrap();
    let current: Json = serde_json::from_slice(&fs::read(&live).unwrap()).unwrap();
    assert_eq!(current["Extra"], 123);
    let mut expected: Json = serde_json::from_slice(original).unwrap();
    expected["DisplayNames"][1]["Name"] = json!("Mine");
    assert_eq!(current["DisplayNames"], expected["DisplayNames"]);
    world.settings(|settings| settings.Param_Editor_Enable_Param_Category_Addition = false);
    let disabled = world.categories();
    assert!(entry(&disabled, "Mine").is_none());
    assert!(world.change_category(&disabled, add("Other")).is_err());
}
