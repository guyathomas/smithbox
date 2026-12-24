//! The views, their lists and what is done with the selected entries, with a made-up project for Dark Souls III.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_text::text_core::TextEditor;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};
use sb_settings::{Settings, TextContainerCategory, TextEditorSettings};
use serde_json::{json, Value as Json};

const NEWEST: &str = "msg/engus/item_dlc2.msgbnd.dcx";
const OLDER: &str = "msg/engus/item_dlc1.msgbnd.dcx";
const FRENCH: &str = "msg/frafr/item_dlc2.msgbnd.dcx";

type Texts<'a> = &'a [(i32, Option<&'a str>)];

fn container(fmgs: &[(i32, &str, Texts)]) -> Vec<u8> {
    let file = |(id, name, texts): &(i32, &str, Texts)| {
        let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
        fmg.entries = texts.iter().map(|(id, text)| Entry { id: *id, text: text.map(str::to_owned) }).collect();
        BinderFile {
            id: *id,
            name: Some(format!(r"N:\FDP\data\INTERROOT_win64\msg\engUS\{name}.fmg")),
            bytes: fmg.to_bytes().unwrap(),
            ..BinderFile::default()
        }
    };
    // The default is the time
    let version = "07D7R6".to_owned();
    Bnd4 { files: fmgs.iter().map(file).collect(), version, ..Bnd4::default() }.to_bytes().unwrap()
}

/// Goods and weapons with what belongs to them. In the project one is changed, one is new and one is deleted.
fn files() -> Vec<(String, Vec<u8>)> {
    let goods: Texts = &[(5, Some("Soul"))];
    let summaries: Texts = &[(1, Some("A small blade")), (2, Some("A long blade"))];
    let descriptions: Texts = &[(1, Some("Found in\nthe <font color=\"#ff0000\">fire</font>."))];
    let game: Texts = &[(1, Some("Dagger")), (2, Some("Sword")), (3, None), (4, Some("Axe")), (1000, Some("Up\nDown"))];
    let own: Texts =
        &[(1, Some("Dagger")), (2, Some("Blade")), (3, None), (7, Some("New Blade")), (1000, Some("Up\nDown"))];
    let of = |weapons| {
        container(&[
            (10, "アイテム名", goods),
            (11, "武器名", weapons),
            (21, "武器うんちく", summaries),
            (25, "武器説明", descriptions),
        ])
    };
    let french = container(&[(11, "武器名", &[(1, Some("Dague"))])]);
    vec![
        (format!("game/{OLDER}"), container(&[(11, "武器名", &[(1, Some("Old")), (77, Some("Only here"))])])),
        (format!("game/{NEWEST}"), of(game)),
        (format!("game/{FRENCH}"), french),
        (format!("project/{NEWEST}"), of(own)),
    ]
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("text-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files() {
            fs::create_dir_all(folder.join(&path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_text::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::DS3,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_text_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        ed_text::text_core::load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    /// The weapons of the newest container.
    fn weapons() -> Self {
        let world = Self::new();
        world.open("item_dlc2", "English");
        world.show_file(11);
        world
    }

    fn settings(&self, change: impl FnOnce(&mut TextEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.text_editor));
    }

    fn try_call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn call(&self, name: &str, args: Json) -> Json {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error:?}"))
    }

    fn of_view(&self, name: &str) -> Json {
        self.call(name, json!({ "view": 0 }))
    }

    /// Runs a task to its end.
    fn run(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let task = self.call(name, args);
        let start = Instant::now();
        loop {
            let result = self.call("task/result", json!({ "task": task }));
            match result["kind"].as_str().unwrap() {
                "Pending" => std::thread::sleep(Duration::from_millis(5)),
                "Done" => return Ok(result["result"].clone()),
                _ => return Err(result["error"]["message"].as_str().unwrap().to_owned()),
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{name} doesn't end");
        }
    }

    fn containers(&self) -> Vec<Json> {
        let languages = self.of_view("text/view/containers")["languages"].as_array().unwrap().clone();
        let folders = languages.iter().flat_map(|language| language["folders"].as_array().unwrap().clone());
        folders.flat_map(|folder| folder["rows"].as_array().unwrap().clone()).collect()
    }

    fn open(&self, name: &str, language: &str) {
        let is_it = |row: &&Json| row["info"]["name"] == name && row["info"]["language"] == language;
        let container = self.containers().iter().find(is_it).unwrap()["info"]["container"].clone();
        self.call("text/view/select-container", json!({ "view": 0, "container": container }));
        self.run("text/view/open-container", json!({ "view": 0 })).unwrap();
    }

    fn sections(&self) -> Vec<(Json, Vec<String>)> {
        let sections = self.of_view("text/view/files")["sections"].as_array().unwrap().clone();
        let labels = |section: &Json| {
            let rows = section["rows"].as_array().unwrap().iter();
            (section["title"].clone(), rows.map(|row| row["label"].as_str().unwrap().to_owned()).collect())
        };
        sections.iter().map(labels).collect()
    }

    fn show_file(&self, id: i32) {
        let sections = self.of_view("text/view/files")["sections"].as_array().unwrap().clone();
        let mut rows = sections.iter().flat_map(|section| section["rows"].as_array().unwrap());
        let fmg = rows.find(|row| row["info"]["id"] == id).unwrap()["info"]["fmg"].clone();
        self.call("text/view/select-file", json!({ "view": 0, "fmg": fmg }));
    }

    fn list(&self) -> Json {
        let args = json!({ "source": "text/view-entries", "args": { "view": 0 } });
        self.call("list/open", args)["list"].clone()
    }

    fn rows(&self) -> Vec<Json> {
        let window = self.call("list/window", json!({ "list": self.list(), "first": 0, "count": 10_000 }));
        window["rows"].as_array().unwrap().clone()
    }

    fn entries(&self) -> Vec<String> {
        let cells = |row: &Json| format!("{} {}", row["cells"][0].as_str().unwrap(), row["cells"][1].as_str().unwrap());
        self.rows().iter().map(cells).collect()
    }

    fn ids(&self) -> Vec<i32> {
        self.rows().iter().map(|row| row["cells"][0].as_str().unwrap().parse().unwrap()).collect()
    }

    /// The selected IDs, the active one last.
    fn selected(&self) -> (Vec<String>, Option<String>) {
        let rows = self.rows();
        let of = |what: &str| {
            let rows = rows.iter().filter(|row| row[what] == true);
            rows.map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        (of("selected"), of("active").pop())
    }

    fn select(&self, id: i32, mode: &str) {
        let id = id.to_string();
        let row = self.rows().iter().find(|row| row["cells"][0].as_str() == Some(&id)).unwrap()["id"].clone();
        let rows = json!({ "kind": "One", "id": row });
        self.call("list/select", json!({ "list": self.list(), "rows": rows, "mode": mode }));
    }

    fn search(&self, list: &str, text: &str) {
        let search = json!({ "text": text, "exact": false });
        self.call("text/view/search", json!({ "view": 0, "list": list, "search": search }));
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "text", "view": 0 }));
    }

    /// The title, summary and description of an ID, and the last text of all.
    fn slots(&self) -> Vec<Json> {
        let entry = self.of_view("text/view")["active"].clone();
        let group = self.call("text/entry", json!({ "entry": entry }))["group"].as_array().unwrap().clone();
        group.iter().map(|slot| slot["entry"]["text"].clone()).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn bindings() {
    assert_bindings("ed-text/ui", ed_text::ui::register);
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (path, data) in files() {
        let path = folder.join(path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

#[test]
fn containers_by_language() {
    let world = World::new();
    let labels = || world.containers().iter().map(|row| row["label"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(labels(), ["Item", "Item"]);
    let list = world.of_view("text/view/containers");
    let languages = list["languages"].as_array().unwrap();
    let primary: Vec<_> = languages.iter().map(|one| (one["language"].clone(), one["isPrimary"].clone())).collect();
    assert!(primary.contains(&(json!("English"), json!(true))) && primary.contains(&(json!("French"), json!(false))));

    world.settings(|all| all.TextEditor_Container_List_Hide_Unused_Containers = false);
    assert_eq!(world.containers().len(), 3);
    let hints: Vec<_> = world.containers().iter().map(|row| row["hint"].is_null()).collect();
    assert_eq!(hints, [false; 3]);
    world.settings(|all| all.TextEditor_Container_List_Display_Community_Names = false);
    world.settings(|all| all.TextEditor_Container_List_Display_Primary_Category_Only = true);
    assert_eq!(labels(), ["item_dlc1", "item_dlc2"]);
    world.search("Containers", "dlc2");
    assert_eq!(labels(), ["item_dlc2"]);
    world.search("Containers", "modified");
    assert_eq!(labels(), ["item_dlc2"]);
}

#[test]
fn files_of_a_container() {
    let world = World::new();
    assert!(world.sections().is_empty() && world.rows().is_empty());
    world.open("item_dlc2", "English");
    // The first file with its first entry
    let panel = world.of_view("text/view");
    assert_eq!((&panel["file"]["id"], &panel["selected"]), (&json!(10), &json!(1)));
    assert_eq!((&panel["isLoose"], &panel["compression"]), (&json!(false), &json!("None")));
    assert_eq!(world.sections(), [(json!("Base"), vec!["Goods".to_owned(), "Weapons".to_owned()])]);
    assert!(world.of_view("text/view/files")["sections"][0]["hint"].is_string());

    world.settings(|all| {
        all.TextEditor_Text_File_List_Grouped_Display = false;
        all.TextEditor_Text_File_List_Display_ID = true;
    });
    let titles: Vec<_> = world.sections().into_iter().map(|(title, _)| title).collect();
    assert_eq!(titles, ["Titles", "Summaries", "Descriptions"]);
    assert_eq!(world.sections()[1].1, ["[21] Weapons"]);
    world.settings(|all| all.TextEditor_Text_File_List_Display_Community_Names = false);
    assert_eq!(world.sections()[1].1, ["[21] 武器うんちく.fmg"]);
    world.search("Files", "modified");
    assert_eq!(world.sections(), [(json!("Titles"), vec!["[11] 武器名.fmg".to_owned()])]);
    // Another container, whose first file is one that the search leaves
    world.search("Files", "11");
    world.open("item_dlc2", "French");
    assert_eq!(world.entries(), ["1 Dague"]);
}

#[test]
fn entries_of_a_file() {
    let world = World::weapons();
    assert_eq!(world.entries(), ["1 Dagger", "2 Blade", "3 <null>", "7 New Blade", "1000 Up <...>"]);
    let states: Vec<_> = world.rows().iter().map(|row| row["vanilla"].clone()).collect();
    assert_eq!(states, ["Unchanged", "Modified", "Unchanged", "Added", "Unchanged"]);
    world.settings(|all| {
        all.TextEditor_Text_Entry_List_Truncate_Name = false;
        all.TextEditor_Text_Entry_List_Display_Null_Text = false;
    });
    assert_eq!(world.entries()[2..], ["3 ", "7 New Blade", "1000 Up ⏎ Down"]);
    world.settings(|all| all.TextEditor_Text_Entry_List_Display_Null_Entries = false);
    assert_eq!(world.ids(), [1, 2, 7, 1000]);

    for (search, ids) in [
        ("blade", &[2, 7][..]),
        ("modified", &[2]),
        ("added", &[7]),
        ("unique", &[7]),
        ("blade+!new", &[2]),
        ("deleted", &[4]),
        ("100", &[1000]),
    ] {
        world.search("Entries", search);
        assert_eq!(world.ids(), ids, "{search}");
    }
}

#[test]
fn selecting_entries() {
    let world = World::weapons();
    let own = |ids: &[i32]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(world.selected(), (own(&[1]), Some("1".to_owned())));
    world.select(7, "Replace");
    world.select(2, "Toggle");
    assert_eq!(world.selected(), (own(&[2, 7]), Some("2".to_owned())));
    world.select(2, "Toggle");
    world.select(7, "Toggle");
    assert_eq!(world.selected(), (own(&[7]), Some("7".to_owned())));

    // What the list doesn't show isn't touched
    world.select(2, "Toggle");
    world.search("Entries", "new");
    assert_eq!(world.of_view("text/view")["selected"], 1);
    world.of_view("text/selection/delete");
    world.search("Entries", "");
    assert_eq!(world.ids(), [1, 2, 3, 1000]);
}

#[test]
fn deleting_and_undoing() {
    let world = World::weapons();
    world.select(1, "Replace");
    world.select(2, "Toggle");
    // Two summaries and a description
    assert_eq!(world.of_view("text/selection/associated"), 3);
    world.of_view("text/selection/delete");
    assert_eq!((world.ids(), world.selected().1), (vec![3, 7, 1000], Some("3".to_owned())));

    // The undo comes back to the file
    world.show_file(10);
    world.undo();
    assert_eq!(world.of_view("text/view")["file"]["id"], 11);
    assert_eq!((world.ids(), world.selected().1), (vec![1, 2, 3, 7, 1000], Some("1".to_owned())));
    assert_eq!(
        world.slots(),
        [json!("Dagger"), json!("A small blade"), json!("Found in\nthe <font color=\"#ff0000\">fire</font>.")]
    );

    // At the end the last one that is left
    world.select(1000, "Replace");
    world.of_view("text/selection/delete");
    assert_eq!(world.selected().1, Some("7".to_owned()));
}

#[test]
fn duplicating() {
    let world = World::weapons();
    world.select(1, "Replace");
    world.select(2, "Toggle");
    world.of_view("text/selection/duplicate");
    assert_eq!(world.ids(), [1, 2, 3, 4, 5, 7, 1000]);
    world.undo();
    let by = |offset: i32, amount: u32, adjusts: bool| {
        let args = json!({ "view": 0, "offset": offset, "amount": amount, "adjusts": adjusts });
        world.call("text/selection/duplicate-by", args)
    };
    world.select(1, "Replace");
    assert_eq!(by(3, 2, true), json!({ "count": 1, "skipped": 1 }));
    assert_eq!(world.ids(), [1, 2, 3, 4, 7, 1000]);
    assert_eq!(by(100, 2, false), json!({ "count": 1, "skipped": 1 }));
    assert_eq!(by(-2, 1, true), json!({ "count": 0, "skipped": 1 }));
    assert_eq!(by(i32::MAX, 1, true), json!({ "count": 0, "skipped": 1 }));
    world.settings(|all| all.TextEditor_Text_Entry_Allow_Duplicate_ID = true);
    assert_eq!(by(1, 2, false), json!({ "count": 2, "skipped": 0 }));
    assert_eq!(world.ids(), [1, 2, 2, 2, 3, 4, 7, 101, 1000]);
    let too_many = json!({ "view": 0, "offset": 1, "amount": 200_000, "adjusts": true });
    assert!(world.try_call("text/selection/duplicate-by", too_many).is_err());
}

#[test]
fn editing_the_selection() {
    let world = World::weapons();
    for id in [2, 3, 7] {
        world.select(id, if id == 2 { "Replace" } else { "Toggle" });
    }
    let edit = |with: Json| world.call("text/selection/edit", json!({ "view": 0, "with": with }));
    let replace = |find: &str, with: &str, ignore_case: bool| {
        edit(json!({ "kind": "Replace", "find": find, "with": with, "ignore_case": ignore_case }))
    };
    assert_eq!(replace("BLADE", "$1", false), json!({ "changed": 0, "selected": 3 }));
    assert_eq!(replace("BLADE", "$1", true), json!({ "changed": 2, "selected": 3 }));
    assert_eq!(world.entries()[1..4], ["2 $1", "3 <null>", "7 New $1"]);
    edit(json!({ "kind": "Prefix", "text": "<" }));
    edit(json!({ "kind": "Suffix", "text": ">" }));
    assert_eq!(world.entries()[1..4], ["2 <$1>", "3 <>", "7 <New $1>"]);
    edit(json!({ "kind": "Set", "text": "x" }));
    assert_eq!(world.entries()[1..4], ["2 x", "3 x", "7 x"]);
    let empty = json!({ "kind": "Replace", "find": "", "with": "a", "ignore_case": true });
    assert!(world.try_call("text/selection/edit", json!({ "view": 0, "with": empty })).is_err());

    // The new one has no text of the game
    assert_eq!(world.of_view("text/selection/revert"), 2);
    assert_eq!(world.entries()[1..4], ["2 Sword", "3 <null>", "7 x"]);
    world.settings(|all| all.TextEditor_Include_Vanilla_Cache = false);
    assert!(world.try_call("text/selection/revert", json!({ "view": 0 })).is_err());
}

#[test]
fn restoring_deleted_entries() {
    let world = World::weapons();
    world.select(1, "Replace");
    world.of_view("text/selection/delete");
    world.search("Entries", " Deleted ");
    assert_eq!(world.entries(), ["1 Dagger", "4 Axe"]);
    assert_eq!(world.of_view("text/view")["deleted"], json!({ "count": 2, "selected": 0 }));
    world.select(4, "Replace");
    assert_eq!(world.of_view("text/view")["deleted"]["selected"], 1);
    assert!(world.of_view("text/view")["active"].is_null());
    assert_eq!(world.call("text/deleted/restore", json!({ "view": 0, "all": false })), 1);
    assert_eq!(world.entries(), ["1 Dagger"]);
    assert_eq!(world.call("text/deleted/restore", json!({ "view": 0, "all": true })), 1);
    assert!(world.rows().is_empty());
    world.search("Entries", "");
    assert_eq!(world.ids(), [1, 2, 3, 4, 7, 1000]);
}

#[test]
fn copying_and_pasting() {
    let world = World::weapons();
    assert_eq!(world.call("text/copied", json!(null)), 0);
    world.select(1, "Replace");
    world.select(1000, "Toggle");
    let copied = world.of_view("text/selection/copy");
    assert_eq!(copied, json!({ "count": 2, "text": "1 Dagger\n1000 Up\\nDown" }));
    world.settings(|all| {
        all.TextEditor_Text_Clipboard_Include_ID = false;
        all.TextEditor_Text_Clipboard_Escape_New_Lines = false;
    });
    assert_eq!(world.of_view("text/selection/text"), "Dagger\nUp\nDown");

    let paste = |as_new: bool| world.call("text/paste", json!({ "view": 0, "as_new": as_new }));
    assert_eq!(paste(false), json!({ "added": 0, "changed": 0 }));
    // Those of the group come along: a title, a summary and a description, and a title
    assert_eq!(paste(true), json!({ "added": 4, "changed": 0 }));
    assert_eq!(world.ids(), [1, 2, 3, 4, 7, 1000, 1001]);
    assert_eq!((world.selected().1, world.slots()[1].clone()), (Some("4".to_owned()), json!("A small blade")));

    // Into goods, which have no other files here
    world.show_file(10);
    assert_eq!(paste(false), json!({ "added": 2, "changed": 0 }));
    assert_eq!(world.entries(), ["1 Dagger", "5 Soul", "1000 Up <...>"]);
    // Changed and added in one step
    world.show_file(11);
    world.select(1000, "Replace");
    world.of_view("text/selection/delete");
    world.select(1, "Replace");
    world.call("text/selection/edit", json!({ "view": 0, "with": { "kind": "Set", "text": "x" } }));
    assert_eq!(paste(false), json!({ "added": 1, "changed": 1 }));
    world.undo();
    assert_eq!(world.ids(), [1, 2, 3, 4, 7, 1001]);
    assert_eq!(world.entries()[0], "1 x");

    // Without groups only the text itself
    world.settings(|all| all.TextEditor_Text_Entry_Enable_Grouped_Entries = false);
    assert_eq!(paste(true), json!({ "added": 2, "changed": 0 }));
}

#[test]
fn creating_a_series() {
    let world = World::weapons();
    world.select(1, "Replace");
    let start = world.of_view("text/creator");
    assert_eq!(
        (&start["id"], &start["isNull"], start["slots"].as_array().unwrap().len()),
        (&json!(1), &json!(false), 3)
    );
    assert_eq!(start["slots"][0], json!({ "label": "Title", "text": "Dagger", "hasTemplate": true }));
    assert_eq!(start["slots"][1]["hasTemplate"], false);
    let templates = world.call("text/creator/templates", json!(null));
    assert!(templates.as_array().unwrap().iter().all(|one| !one["name"].as_str().unwrap().starts_with("TEXT_")));

    let create = |first: i32, amount: u32, spacing: i32, is_prefix: bool| {
        let args = json!({
            "view": 0, "first": first, "amount": amount, "spacing": spacing, "is_prefix": is_prefix,
            "texts": ["Dagger", null, "Long"], "template": ["", "Fire "],
        });
        world.call("text/creator/create", args)
    };
    // 1 is the entry itself; the others have a title already
    assert_eq!(create(1, 2, 1, true), json!({ "count": 0, "taken": ["2", "3"] }));
    assert_eq!(create(1, 2, 100, true), json!({ "count": 4, "taken": [] }));
    assert_eq!(world.entries()[4..], ["101 Fire Dagger", "201 Dagger", "1000 Up <...>"]);
    world.select(201, "Replace");
    assert_eq!(world.slots(), [json!("Dagger"), Json::Null, json!("Long")]);
    world.undo();
    assert_eq!(world.ids(), [1, 2, 3, 7, 1000]);
    world.select(1, "Replace");
    assert_eq!(create(-1, 1, 0, false), json!({ "count": 0, "taken": ["-1"] }));
    assert_eq!(create(50, 1, 0, false), json!({ "count": 2, "taken": ["50"] }));
    world.select(3, "Replace");
    assert_eq!(world.of_view("text/creator")["isNull"], true);
    assert_eq!(create(60, 1, 1, true), json!({ "count": 0, "taken": [] }));
}

#[test]
fn finding() {
    let world = World::weapons();
    let find = |id: i32, text: Json, from_selection: bool| {
        world.call("text/view/find", json!({ "view": 0, "id": id, "text": text, "from_selection": from_selection }))
    };
    assert_eq!(find(7, Json::Null, false), true);
    assert_eq!(world.selected().1, Some("7".to_owned()));
    assert_eq!(find(0, json!("BLADE"), false), true);
    assert_eq!(world.selected().1, Some("2".to_owned()));
    assert_eq!(find(0, json!("BLADE"), true), true);
    assert_eq!(world.selected().1, Some("7".to_owned()));
    assert_eq!(find(0, json!("BLADE"), true), true);
    assert_eq!(world.selected().1, Some("2".to_owned()));
    assert_eq!((find(8, Json::Null, false), find(0, json!(""), false)), (json!(false), json!(false)));
    // It takes away a search that hides the entry
    world.search("Entries", "dagger");
    find(7, Json::Null, false);
    assert_eq!(world.of_view("text/view")["searches"]["entries"]["text"], "");
}

#[test]
fn links() {
    let world = World::new();
    world.settings(|all| all.TextEditor_Primary_Category = TextContainerCategory::English);
    let follow = |link: &[&str]| world.host.edit_project(world.id, |project| TextEditor.navigate(project, link));
    follow(&["select", "English", "item", "武器名.fmg", "7"]).unwrap();
    assert_eq!(world.selected().1, Some("7".to_owned()));
    // Only the older container has it, whose name comes behind that of the newer one
    follow(&["select", "English", "item", "武器名.fmg", "77"]).unwrap();
    assert_eq!(world.of_view("text/view")["container"]["name"], "item_dlc1");
    assert_eq!(world.selected().1, Some("77".to_owned()));
    let error = follow(&["select", "English", "item_dlc2", "武器名.fmg", "x"]).unwrap_err();
    assert!(error.message.contains("item_dlc2 › 武器名.fmg"), "{error:?}");
    assert!(follow(&["show"]).is_err());
    // This one is read first
    follow(&["select", "French", "item_dlc2", "武器名.fmg", "1"]).unwrap();
    world.run("text/view/open-container", json!({ "view": 0 })).unwrap();
    assert_eq!(world.entries(), ["1 Dague"]);
    assert_eq!(world.selected().1, Some("1".to_owned()));
}

#[test]
fn references() {
    let world = World::weapons();
    world.select(2, "Replace");
    let reference = world.of_view("text/view/reference");
    assert_eq!((&reference["source"], &reference["unread"]), (&json!("Vanilla"), &Json::Null));
    let texts = |reference: &Json| {
        reference["texts"].as_array().unwrap().iter().map(|one| one["text"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(texts(&reference), ["Sword", "A long blade"]);
    world.settings(|all| {
        all.TextEditor_Contents_Reference_Use_Vanilla = false;
        all.TextEditor_Contents_Reference_Category = TextContainerCategory::French;
    });
    world.select(1, "Replace");
    let reference = world.of_view("text/view/reference");
    assert_eq!(reference["source"], "French");
    world.run("text/read", json!({ "containers": [reference["unread"]] })).unwrap();
    assert_eq!(texts(&world.of_view("text/view/reference")), ["Dague"]);
    let languages = world.call("text/languages", json!(null));
    assert!(languages.as_array().unwrap().contains(&json!({ "language": "French", "category": 3, "name": "French" })));
}

#[test]
fn views_have_their_own_history_and_selection() {
    let world = World::weapons();
    assert!(world.try_call("text/view/close", json!({ "view": 0 })).is_err());
    assert_eq!(world.call("text/view/open", json!(null)), 1);
    assert_eq!(world.call("text/views", json!(null)), json!({ "views": [0, 1], "active": 1 }));
    assert!(world.call("text/view", json!({ "view": 1 }))["container"].is_null());
    world.of_view("text/selection/delete");
    assert!(world.call("edit/undo", json!({ "editor": "text", "view": 1 })).is_null());
    world.of_view("text/view/close");
    assert!(world.call("edit/undo", json!({ "editor": "text", "view": 0 })).is_null());
    assert_eq!(world.call("text/view/open", json!(null)), 0);
    assert!(world.of_view("text/view")["container"].is_null());
}

#[test]
fn saving_what_a_view_shows() {
    let world = World::weapons();
    let save = |scope: SaveScope| TextEditor.save(&TaskContext::detached(&world.host, Some(world.id)), scope).unwrap();
    world.of_view("text/selection/delete");
    world.open("item_dlc2", "French");
    save(SaveScope::Current { view: 0 });
    let is_unsaved = || world.containers().iter().any(|row| row["info"]["unsaved"] == true);
    assert!(is_unsaved());
    save(SaveScope::All);
    assert!(!is_unsaved());
}
