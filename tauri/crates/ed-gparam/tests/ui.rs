//! The views, their lists and what the page can do with them, with a made-up project for Sekiro.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_gparam::gparam_core::GparamEditor;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_io::{Color, SoulsFile, Vector4};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, GparamVersion, Param};
use sb_settings::{ColorEditDisplayMode, GparamEditorSettings, Settings};
use serde_json::{json, Value as Json};

const MAP: &str = "param/drawparam/m11_00_0000.gparam.dcx";
const OWN: &str = "param/drawparam/m11_00_9999.gparam.dcx";

fn values<T: Clone>(values: &[(i32, f32, T)]) -> Vec<FieldValue<T>> {
    values.iter().map(|(id, time_of_day, value)| (*id, *time_of_day, value.clone())).map(value).collect()
}

fn value<T>((id, time_of_day, value): (i32, f32, T)) -> FieldValue<T> {
    FieldValue { id, time_of_day, value }
}

/// The sea with a switch, a float and nothing; then a group with colours that no annotation knows, and an empty one.
fn sample(version: GparamVersion) -> Gparam {
    let time = if version >= GparamVersion::V5 { 6.5 } else { 0.0 };
    let field = |key: &str, values| Field::new(key, key, values);
    let group = |key: &str, fields| Param { fields, key: key.to_owned(), name: key.to_owned(), comments: Vec::new() };
    let mut gparam = Gparam::new(version);
    gparam.wide_strings = true;
    let color = Vector4::new(0.5, 1.0, 0.0, 2.0);
    let bytes = Color { r: 10, g: 20, b: 30, a: 40 };
    gparam.params = vec![
        group(
            "SeaWave:Editor",
            vec![
                field("Sea Wave  Enable", FieldValues::Byte(values(&[(3, 0.0, 1), (4, 0.0, 0)]))),
                field("depth", FieldValues::Float(values(&[(3, 0.0, 1.5), (3, time, 2.5), (10, 0.0, 3.5)]))),
                field("none", FieldValues::Float(Vec::new())),
            ],
        ),
        group(
            "colors",
            vec![
                field("floats", FieldValues::Vec4(values(&[(0, 0.0, color)]))),
                field("bytes", FieldValues::Color(values(&[(0, 0.0, bytes)]))),
            ],
        ),
        group("empty", vec![field("nothing", FieldValues::Int(Vec::new()))]),
    ];
    gparam
}

/// [`MAP`] in the game, and a changed copy of it and [`OWN`] in the project.
fn files() -> Vec<(String, Vec<u8>)> {
    let game = sample(GparamVersion::V5).to_bytes().unwrap();
    let mut changed = sample(GparamVersion::V5);
    changed.params[0].fields[1].values = FieldValues::Float(values(&[(3, 0.0, 9.0), (3, 6.5, 2.5), (10, 0.0, 3.5)]));
    let changed = changed.to_bytes().unwrap();
    vec![(format!("game/{MAP}"), game.clone()), (format!("project/{MAP}"), changed), (format!("project/{OWN}"), game)]
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new() -> Self {
        Self::of(ProjectType::SDT, &files())
    }

    fn of(game: ProjectType, files: &[(String, Vec<u8>)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("gparam-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_gparam::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_gparam_editor: true,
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
        GparamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    fn settings(&self, change: impl FnOnce(&mut GparamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.gparam_editor));
    }

    fn try_call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn call(&self, name: &str, args: Json) -> Json {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error:?}"))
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

    fn list(&self, name: &str, view: u32) -> Json {
        let args = json!({ "source": format!("gparam/{name}"), "args": { "view": view } });
        self.call("list/open", args)["list"].clone()
    }

    fn rows(&self, name: &str) -> Vec<Json> {
        let list = self.list(name, 0);
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 10_000 }));
        window["rows"].as_array().unwrap().clone()
    }

    /// One cell of each row.
    fn cells(&self, name: &str, cell: usize) -> Vec<String> {
        self.rows(name).iter().map(|row| row["cells"][cell].as_str().unwrap().to_owned()).collect()
    }

    /// Clicks on the row at this place of a list.
    fn select(&self, name: &str, at: usize, mode: &str) {
        let id = self.rows(name)[at]["id"].clone();
        let list = self.list(name, 0);
        self.call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": id }, "mode": mode }));
    }

    /// Shows a file, a group and a field.
    fn show(&self, file: &str, group: usize, field: usize) {
        let name = file.rsplit('/').next().unwrap().split('.').next().unwrap();
        let at = self.cells("files", 2).iter().position(|other| other == name).unwrap();
        self.select("files", at, "Replace");
        self.run("gparam/view/open-file", json!({ "view": 0 })).unwrap();
        self.select("groups", group, "Replace");
        self.select("fields", field, "Replace");
    }

    fn panel(&self) -> Json {
        self.call("gparam/view", json!({ "view": 0 }))
    }

    fn info(&self) -> Json {
        self.call("gparam/field/info", json!({ "view": 0 }))
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "gparam", "view": 0 }));
    }

    fn edit(&self, row: usize, edit: Json) -> Result<Json> {
        let row = self.rows("values")[row]["id"].clone();
        let target = json!({ "source": "gparam/value", "objects": [row] });
        let history = json!({ "editor": "gparam", "view": 0 });
        self.try_call("props/edit", json!({ "target": target, "history": history, "edit": edit }))
    }

    fn set(&self, row: usize, path: &str, text: Json) {
        self.edit(row, json!({ "kind": "Set", "path": path, "text": text })).unwrap();
    }

    /// The cells of each value from the ID on.
    fn values(&self) -> Vec<Vec<String>> {
        let cells = |row: &Json| serde_json::from_value::<Vec<String>>(row["cells"].clone()).unwrap()[1..].to_vec();
        self.rows("values").iter().map(cells).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn bindings() {
    assert_bindings("ed-gparam/ui", ed_gparam::ui::register);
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
fn files_groups_fields_and_values() {
    let world = World::new();
    assert!(world.cells("files", 2).contains(&"m11_00_9999".to_owned()));
    let aliases = world.cells("files", 1);
    assert!(aliases.iter().any(|alias| alias == "Ashina Outskirts"), "{aliases:?}");
    assert!(world.rows("groups").is_empty() && world.info().is_null());

    world.show(MAP, 0, 1);
    let panel = world.panel();
    assert_eq!(panel["file"]["name"], "m11_00_0000");
    assert_eq!((&panel["file"]["isInProject"], &panel["file"]["isInGame"]), (&json!(true), &json!(true)));
    assert_eq!((&panel["group"]["name"], &panel["group"]["count"]), (&json!("Sea Waves"), &json!(3)));
    assert_eq!((&panel["field"]["key"], &panel["hasTimeOfDay"]), (&json!("depth"), &json!(true)));
    world.settings(|settings| settings.GparamEditor_Group_List_Display_Empty_Group = false);
    assert_eq!(world.cells("groups", 0), ["Sea Waves", "colors"]);
    assert_eq!(world.cells("fields", 0), ["[0] Enable Sea Waves", "[1] depth", "[2] none"]);
    assert_eq!(world.values(), [["3", "0", "9"], ["3", "6.5", "2.5"], ["10", "0", "3.5"]]);
    let states = |list: &str| world.rows(list).iter().map(|row| row["vanilla"].clone()).collect::<Vec<_>>();
    assert_eq!(states("groups"), ["Modified", "Unchanged"]);
    assert_eq!(states("fields"), ["Unchanged", "Modified", "Unchanged"]);

    // Another group has no field yet, the same one keeps it
    world.select("groups", 0, "Replace");
    assert_eq!(world.panel()["field"]["key"], "depth");
    world.select("groups", 1, "Replace");
    assert!(world.panel()["field"].is_null());

    world.settings(|settings| settings.GparamEditor_Group_List_Display_Empty_Group = true);
    assert_eq!(world.cells("groups", 0), ["Sea Waves", "colors", "empty"]);
}

#[test]
fn searching() {
    let world = World::new();
    world.show(MAP, 0, 1);
    let search = |list: &str, text: &str, exact: bool| {
        world
            .call("gparam/view/search", json!({ "view": 0, "list": list, "search": { "text": text, "exact": exact } }));
    };
    search("Files", "m11_00_9999", false);
    assert_eq!(world.cells("files", 2), ["m11_00_9999"]);
    search("Groups", "waves", false);
    assert_eq!(world.cells("groups", 1), ["SeaWave:Editor"]);
    search("Groups", "modified", false);
    assert_eq!(world.cells("groups", 1), ["SeaWave:Editor"]);
    search("Fields", "!depth", false);
    assert_eq!(world.cells("fields", 0), ["[0] Enable Sea Waves", "[2] none"]);
    search("Values", "1", false);
    assert_eq!(world.cells("values", 0), ["Row 2"]);
    search("Values", "1", true);
    assert!(world.rows("values").is_empty());
    // What is hidden stays shown in the next list, and typing finds IDs
    search("Values", "", false);
    assert_eq!(world.panel()["field"]["key"], "depth");
    let found = world.call("list/find", json!({ "list": world.list("values", 0), "text": "10", "from": 0 }));
    assert_eq!(found, 2);
}

#[test]
fn selecting_values() {
    let world = World::new();
    world.show(MAP, 0, 1);
    let ids: Vec<_> = world.rows("values").iter().map(|row| row["id"].clone()).collect();
    world.select("values", 2, "Replace");
    world.select("values", 0, "Toggle");
    let panel = world.panel();
    assert_eq!((&panel["rows"], &panel["active"]), (&json!([ids[0], ids[2]]), &ids[0]));
    world.select("values", 0, "Toggle");
    world.select("values", 2, "Toggle");
    let panel = world.panel();
    assert_eq!((&panel["rows"], &panel["active"]), (&json!([ids[2]]), &ids[2]));

    // It comes back with an undo
    world.call("gparam/values/delete", json!({ "view": 0 }));
    assert_eq!(world.panel()["rows"], json!([]));
    world.undo();
    assert_eq!(world.panel()["rows"], json!([ids[2]]));
}

#[test]
fn editing_values() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.set(0, "ID", json!(["7"]));
    world.set(0, "TimeOfDay", json!(["12,25"]));
    world.set(0, "Value", json!(["-0.5"]));
    assert_eq!(world.values()[0], ["7", "12.25", "-0.5"]);
    world.edit(0, json!({ "kind": "Step", "path": "Value", "part": 0, "steps": 2.0 })).unwrap();
    assert_eq!(world.values()[0][2], "-0.3");
    let error = world.edit(0, json!({ "kind": "Set", "path": "ID", "text": ["x"] })).unwrap_err();
    assert!(error.message.contains('x'), "{error:?}");
    let same = world.edit(0, json!({ "kind": "Set", "path": "ID", "text": ["7"] })).unwrap();
    assert!(same.is_null());
    assert_eq!(world.info()["typeName"], "Float");
    assert_eq!(world.info()["widget"], json!({ "kind": "Number", "step": 0.1 }));
    for _ in 0..4 {
        world.undo();
    }
    assert_eq!(world.values()[0], ["3", "0", "9"]);

    // A number that the annotations know as a switch
    world.select("fields", 0, "Replace");
    assert_eq!(world.info()["widget"], json!({ "kind": "Bool" }));
    assert_eq!((&world.values()[0][2], &world.values()[1][2]), (&"True".to_owned(), &"False".to_owned()));
    world.set(1, "Value", json!(["True"]));
    assert_eq!(world.values()[1][2], "True");
}

#[test]
fn editing_colours() {
    let world = World::new();
    world.show(MAP, 1, 0);
    let mode = |mode| world.settings(|settings| settings.GparamEditor_Color_Edit_Mode = mode);
    assert_eq!(world.info()["widget"], json!({ "kind": "Color", "alpha": true, "max": 255.0 }));
    assert_eq!(world.values()[0][2..], ["128", "255", "0", "510"]);
    // Only the part that was typed changes: 128 isn't quite one half
    world.set(0, "Value", json!(["128", "51", null, null]));
    mode(ColorEditDisplayMode::Decimal);
    assert_eq!(world.info()["widget"]["max"], 1.0);
    assert_eq!(world.values()[0][2..], ["0.5", "0.2", "0", "2"]);
    mode(ColorEditDisplayMode::HSV);
    assert_eq!(world.info()["widget"]["name"], "gparam-hsv");
    assert_eq!(world.values()[0][2..], ["0.5", "0.2", "0", "2"]);
    world.settings(|settings| settings.GparamEditor_Value_List_Display_Color_Edit_V4 = false);
    assert_eq!(world.info()["widget"]["kind"], "Vector");
    world.select("values", 0, "Replace");
    assert_eq!(world.call("gparam/value/text", json!({ "view": 0 })), "<0.5, 0.2, 0, 2>");

    world.select("fields", 1, "Replace");
    assert_eq!(world.values()[0][2..], ["10", "20", "30", "40"]);
    world.select("values", 0, "Replace");
    assert_eq!(world.call("gparam/value/text", json!({ "view": 0 })), "Color [A=40, R=10, G=20, B=30]");
}

#[test]
fn colours_of_dark_souls_ii_are_swapped() {
    let bytes = sample(GparamVersion::V2).to_bytes().unwrap();
    let path = "filter/filter_m10_02_00_00.fltparam";
    let world = World::of(ProjectType::DS2S, &[(format!("game/{path}"), bytes)]);
    world.show(path, 1, 1);
    assert_eq!(world.panel()["hasTimeOfDay"], false);
    assert_eq!(world.values()[0], ["0", "", "30", "20", "10", "40"]);
    world.set(0, "Value", json!(["31", null, null, null]));
    assert_eq!(world.values()[0][2..], ["31", "20", "10", "40"]);
    world.select("values", 0, "Replace");
    assert!(world.call("gparam/value/text", json!({ "view": 0 })).as_str().unwrap().contains("B=31"));
    assert!(world.info()["duplicate"]["timeOfDay"].is_null());
}

#[test]
fn duplicating_and_adding() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.select("values", 1, "Replace");
    assert_eq!(world.info()["duplicate"], json!({ "id": 4, "timeOfDay": "6.5" }));
    let to = json!({ "id": "4", "time_of_day": "8" });
    world.call("gparam/values/duplicate", json!({ "view": 0, "to": to }));
    assert_eq!(world.values()[2], ["4", "8", "2.5"]);
    world.call("gparam/view/duplicate-offset", json!({ "view": 0, "offset": 100 }));
    world.call("gparam/values/duplicate", json!({ "view": 0, "to": null }));
    assert!(world.values().contains(&["103", "6.5", "2.5"].map(str::to_owned).to_vec()), "{:?}", world.values());

    // The lowest ID of the group
    world.select("fields", 2, "Replace");
    world.call("gparam/values/add-first", json!({ "view": 0 }));
    assert_eq!(world.values(), [["3", "0", "0"]]);
    assert!(world.call("gparam/values/add-first", json!({ "view": 0 })).is_null());
}

#[test]
fn groups_and_fields_that_are_missing() {
    let world = World::new();
    world.show(MAP, 0, 1);
    let missing = |what: &str| world.call(&format!("gparam/{what}/missing"), json!({ "view": 0 }));
    let ids = |json: &Json| {
        json.as_array().unwrap().iter().map(|one| one["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let fields = ids(&missing("fields"));
    assert!(fields.contains(&"Sea Wave Normal: Id".to_owned()));
    assert!(!fields.contains(&"Sea Wave  Enable".to_owned()));
    world.call("gparam/fields/add", json!({ "view": 0, "ids": ["Sea Wave Normal: Id"] }));
    assert_eq!(world.cells("fields", 1).last().unwrap(), "Sea Wave Normal: Id");
    world.call("gparam/fields/add", json!({ "view": 0, "ids": null }));
    assert!(ids(&missing("fields")).is_empty());

    let groups = ids(&missing("groups"));
    assert!(!groups.is_empty() && !groups.contains(&"SeaWave:Editor".to_owned()));
    world.call("gparam/groups/add", json!({ "view": 0, "ids": [groups[0]] }));
    assert_eq!(world.cells("groups", 1).last().unwrap(), &groups[0]);
    world.undo();
    world.call("gparam/groups/delete", json!({ "view": 0 }));
    assert_eq!(world.cells("groups", 1), ["colors", "empty"]);
    let panel = world.panel();
    assert!(panel["group"].is_null() && panel["field"].is_null());
    world.undo();
    assert_eq!(world.panel()["field"]["key"], "depth");
    world.call("gparam/fields/delete", json!({ "view": 0 }));
    assert!(!world.cells("fields", 1).contains(&"depth".to_owned()));
}

#[test]
fn views_have_their_own_history_and_selection() {
    let world = World::new();
    world.show(MAP, 0, 1);
    assert!(world.try_call("gparam/view/close", json!({ "view": 0 })).is_err());
    assert_eq!(world.call("gparam/view/open", json!(null)), 1);
    assert_eq!(world.call("gparam/views", json!(null)), json!({ "views": [0, 1], "active": 1 }));
    assert!(world.call("gparam/view", json!({ "view": 1 }))["file"].is_null());
    world.set(0, "ID", json!(["7"]));
    world.call("gparam/view/close", json!({ "view": 0 }));
    let undone = world.call("edit/undo", json!({ "editor": "gparam", "view": 0 }));
    assert!(undone.is_null());
    assert_eq!(world.call("gparam/view/open", json!(null)), 0);
    assert!(world.panel()["file"].is_null());
}

#[test]
fn links() {
    let world = World::new();
    let follow =
        |command: &[&str]| world.host.edit_project(world.id, |project| GparamEditor.navigate(project, command));
    follow(&["view", "m11_00_0000", "SeaWave:Editor", "depth", "3"]).unwrap();
    assert!(world.panel()["doc"].is_null());
    world.run("gparam/view/open-file", json!({ "view": 0 })).unwrap();
    // The last one with that ID, as in C#
    let row = world.rows("values")[1]["id"].clone();
    assert_eq!((&world.panel()["rows"], &world.panel()["active"]), (&json!([row]), &row));
    follow(&["view", "m11_00_0000", "colors"]).unwrap();
    let panel = world.panel();
    assert!(panel["group"]["key"] == "colors" && panel["field"].is_null());
    assert!(follow(&["view", "nothing"]).is_err());
    assert!(follow(&["other"]).is_err());
}

#[test]
fn a_file_that_cannot_be_read() {
    let world = World::of(ProjectType::SDT, &[(format!("game/{MAP}"), b"nothing".to_vec())]);
    let at = world.cells("files", 2).iter().position(|name| name == "m11_00_0000").unwrap();
    world.select("files", at, "Replace");
    assert!(world.run("gparam/view/open-file", json!({ "view": 0 })).is_err());
    let panel = world.panel();
    assert!(panel["doc"].is_null() && !panel["error"].as_str().unwrap().is_empty());
    // Another click tries again
    world.select("files", at, "Replace");
    assert!(world.panel()["error"].is_null());
}

#[test]
fn copying_and_deleting_files() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.set(0, "Value", json!(["42"]));
    let copy = |name: &str| world.run("gparam/file/copy-as", json!({ "view": 0, "path": MAP, "name": name }));
    for (name, reason) in
        [(" ", "name"), ("a/b", "a/b"), ("m11_00_9999", "m11_00_9999"), ("M11_00_0000", "M11_00_0000")]
    {
        let error = copy(name).unwrap_err();
        assert!(error.contains(reason), "{name}: {error}");
    }
    copy("m11_00_8888").unwrap();
    let panel = world.panel();
    assert_eq!(panel["file"]["name"], "m11_00_8888");
    assert_eq!((&panel["file"]["isInProject"], &panel["file"]["isInGame"]), (&json!(true), &json!(false)));
    // With what wasn't saved in the other
    world.show("m11_00_8888", 0, 1);
    assert_eq!(world.values()[0][2], "42");

    // The game doesn't have it, so it is gone
    let path = world.panel()["file"]["path"].clone();
    world.run("gparam/file/delete", json!({ "path": path })).unwrap();
    assert!(!world.cells("files", 2).contains(&"m11_00_8888".to_owned()));
    assert!(world.panel()["file"].is_null());
    // The other one is that of the game afterwards
    world.show(MAP, 0, 1);
    world.run("gparam/file/delete", json!({ "path": MAP })).unwrap();
    assert_eq!(world.panel()["file"]["isInProject"], false);
    assert_eq!(world.values()[0][2], "1.5");
    assert!(world.run("gparam/file/delete", json!({ "path": MAP })).is_err());
}

#[test]
fn copies_of_binders() {
    let path = "param/drawparam/m21_00_0000.gparambnd.dcx";
    let file = BinderFile {
        name: Some(r"N:\SPRJ\data\param\drawparam\m21_00_0000.gparam".to_owned()),
        bytes: sample(GparamVersion::V3).to_bytes().unwrap(),
        ..BinderFile::default()
    };
    let binder = Bnd4 { files: vec![file], ..Bnd4::default() }.to_bytes().unwrap();
    let world = World::of(ProjectType::BB, &[(format!("game/{path}"), binder)]);
    world.settings(|settings| settings.GparamEditor_File_List_Display_BB_BND_Files = true);
    assert!(world.cells("files", 0).iter().all(|name| name.ends_with(" [BND]")));
    world.run("gparam/file/copy-as", json!({ "view": 0, "path": path, "name": "m21_00_7777" })).unwrap();
    let copy = world.folder.join("project/param/drawparam/m21_00_7777.gparambnd.dcx");
    let copy = Bnd4::from_bytes(&fs::read(copy).unwrap()).unwrap();
    assert_eq!(copy.files[0].name.as_deref(), Some(r"N:\SPRJ\data\param\drawparam\m21_00_7777.gparam"));
    world.show("m21_00_7777", 0, 1);
    assert_eq!(world.values()[0][2], "1.5");
    world.settings(|settings| settings.GparamEditor_File_List_Display_BB_BND_Files = false);
    assert!(!world.cells("files", 0).iter().any(|name| name.contains("[BND]")));
}

#[test]
fn saving_the_file_of_a_view() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.set(0, "Value", json!(["42"]));
    assert!(world.cells("files", 0).contains(&"m11_00_0000*".to_owned()));
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let report = GparamEditor.save(&cx, SaveScope::Current { view: 0 }).unwrap();
    assert_eq!(report.saved.len(), 1);
    assert!(!world.cells("files", 0).contains(&"m11_00_0000*".to_owned()));
    let saved = fs::read(world.folder.join("project").join(MAP)).unwrap();
    let FieldValues::Float(saved) = &Gparam::from_bytes(&saved).unwrap().params[0].fields[1].values else { panic!() };
    assert_eq!(saved[0].value, 42.0);
}
