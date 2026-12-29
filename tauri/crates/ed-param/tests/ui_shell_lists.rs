//! The lists of params and rows, with a made-up project for Sekiro.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ed_param::bank::{ParamBanks, ParamEditor};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Assets, ParamEditorSettings, Settings};
use serde_json::{json, Value as Json};

const PARAMS: &str = "param/gameparam/gameparam.parambnd.dcx";

#[path = "ui_shell_lists/categories.rs"]
mod categories;

fn param(file: &str, rows: impl IntoIterator<Item = (i32, String)>) -> Vec<u8> {
    let xml = fs::read(Assets::path("PARAM").join(format!("SDT/Defs/{file}.xml"))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, 0).unwrap();
    param.format_2d =
        FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
    param.format_2e = FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
    param.paramdef_format_version = 203;
    for (id, name) in rows {
        param.add_row(param.new_row(id, Some(name))).unwrap();
    }
    param.to_bytes().unwrap()
}

fn rows(rows: &[(i32, &str)]) -> Vec<(i32, String)> {
    rows.iter().map(|(id, name)| (*id, (*name).to_owned())).collect()
}

fn binder(files: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let files = files.into_iter().enumerate().map(|(index, (name, data))| {
        let path = format!("N:\\NTC\\data\\Param\\param\\GameParam\\{name}.param");
        BinderFile::new(FileFlags::FLAG1, index as i32, Some(path), data)
    });
    Bnd4 { files: files.collect(), version: "07D7R6".to_owned(), ..Bnd4::default() }.to_bytes().unwrap()
}

/// The game's params and those of the project.
fn files() -> BTreeMap<String, Vec<u8>> {
    let game = rows(&[(1000, ""), (2000, ""), (3000, "")]);
    let project = rows(&[(1000, "Kusabimaru"), (2000, "Mortal Blade"), (2000, "Second"), (3000, "Axe"), (3500, "New")]);
    let npcs = || param("NpcParam", rows(&[(1, "Wolf")]));
    let lots = || param("ItemLotParam", rows(&[(10, "Pellet")]));
    let far = || param("ItemLotParam", rows(&[(7, "Far")]));
    let all = |weapons| {
        binder(vec![
            ("NpcParam", npcs()),
            ("EquipParamWeapon", param("EquipParamWeapon", weapons)),
            ("ItemLotParam", lots()),
            ("m11_00_00_00_farmodel", far()),
        ])
    };
    BTreeMap::from([(format!("game/{PARAMS}"), all(game)), (format!("project/{PARAMS}"), all(project))])
}

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    events: Arc<Events>,
}

impl World {
    fn new() -> Self {
        Self::of(&files())
    }

    fn of(files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-lists-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: ProjectType::SDT,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        // Pins are kept in the list of projects
        host.shared
            .update(|projects: &mut sb_core::app_host::Projects| projects.list.push(Arc::new(descriptor.clone())));
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder, events }
    }

    fn settings(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn doc(&self, param: &str) -> u32 {
        let read = |project: &Project| Ok(project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id.0);
        self.host.read_project(self.id, read).unwrap()
    }

    /// The list, and its rows.
    fn open(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args })).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        (list, window["rows"].as_array().unwrap().clone())
    }

    /// The first cell of each row, with `#` before a heading.
    fn params(&self, args: Json) -> Vec<String> {
        let text = |row: &Json| {
            let mark = if row["heading"] == true { "#" } else { "" };
            format!("{mark}{}", row["cells"][0].as_str().unwrap())
        };
        self.open("param/params", args).1.iter().map(text).collect()
    }

    fn show(&self, param: &str) {
        self.call("param/view/select-param", json!({ "view": 0, "param": self.doc(param) })).unwrap();
    }

    fn row_list(&self, param: &str, search: &str) -> (Json, Vec<Json>) {
        self.open("param/rows", json!({ "view": 0, "param": self.doc(param), "search": search }))
    }

    fn ids(&self, param: &str, search: &str) -> Vec<String> {
        self.row_list(param, search).1.iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }

    /// Selects rows by their place in the param.
    fn select(&self, param: &str, places: &[usize]) {
        let (_, rows) = self.row_list(param, "");
        let rows: Vec<_> = places.iter().map(|place| &rows[*place]["id"]).collect();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() });
        self.call("param/view/select-rows", args).unwrap();
    }

    fn panel(&self, which: &str) -> Json {
        self.call(&format!("param/{which}/panel"), json!({ "view": 0 })).unwrap()
    }

    /// The changes of views since the last call.
    fn changes(&self) -> Vec<event::ViewChange> {
        let events = std::mem::take(&mut *self.events.0.lock().unwrap());
        let change = |event| match event {
            Event::ViewChanged(event) => Some(event.change),
            _ => None,
        };
        events.into_iter().filter_map(change).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn bindings() {
    assert_bindings("ed-param/ui_shell_lists", ed_param::ui_shell_lists::register);
}

#[test]
fn params_are_in_their_categories() {
    let world = World::new();
    let shown = world.params(json!({ "view": 0 }));
    let place =
        |name: &str| shown.iter().position(|other| other == name).unwrap_or_else(|| panic!("{name}: {shown:?}"));
    assert_eq!(shown[shown.len() - 2..], ["#Far Model Params", "m11_00_00_00_farmodel"]);
    assert_eq!(shown.iter().filter(|name| !name.starts_with('#')).count(), 4);
    assert!(shown[place("NpcParam") - 1].starts_with('#') || shown[place("NpcParam") - 1] == "ItemLotParam");

    world.settings(|settings| {
        settings.ParamEditor_Param_List_Display_Categories = false;
        settings.ParamEditor_Param_List_Display_FarModelParams = false;
    });
    assert_eq!(world.params(json!({ "view": 0 })), ["EquipParamWeapon", "ItemLotParam", "NpcParam"]);
    world.settings(|settings| settings.ParamEditor_Param_List_Sort_Alphabetically = false);
    assert_eq!(world.params(json!({ "view": 0 })), ["NpcParam", "EquipParamWeapon", "ItemLotParam"]);
    assert_eq!(world.panel("params")["hasFarModels"], true);
}

#[test]
fn a_closed_heading_keeps_its_id() {
    let world = World::new();
    let (_, rows) = world.open("param/params", json!({ "view": 0 }));
    let heading = rows.iter().rev().find(|row| row["heading"] == true).unwrap();
    assert_eq!(heading["open"], true);
    let (_, closed) = world.open("param/params", json!({ "view": 0, "closed": [heading["id"]] }));
    assert_eq!(closed.len(), rows.len() - 1);
    let last = closed.last().unwrap();
    assert_eq!((&last["id"], &last["open"]), (&heading["id"], &json!(false)));
}

#[test]
fn searching_params() {
    let world = World::new();
    world.settings(|settings| settings.ParamEditor_Param_List_Display_Categories = false);
    world.changes();
    world.call("param/params/search", json!({ "view": 0, "text": "lot" })).unwrap();
    assert_eq!(world.changes(), [event::ViewChange::Filter]);
    let panel = world.panel("params");
    assert_eq!((&panel["search"], &panel["found"], &panel["total"]), (&json!("lot"), &json!(1), &json!(4)));
    assert_eq!(world.params(json!({ "view": 0, "search": "lot" })), ["ItemLotParam"]);
    assert_eq!(world.params(json!({ "view": 0, "search": "modified" })), ["EquipParamWeapon"]);

    // One that doesn't work shows every param, and why
    world.call("param/params/search", json!({ "view": 0, "text": "param (" })).unwrap();
    let panel = world.panel("params");
    assert!(panel["searchError"].is_string(), "{panel}");
    assert_eq!(panel["found"], 4);
    assert_eq!(world.params(json!({ "view": 0, "search": "param (" })).len(), 5);
}

#[test]
fn a_click_selects_a_param() {
    let world = World::new();
    let (list, rows) = world.open("param/params", json!({ "view": 0 }));
    let find = |name: &str| rows.iter().find(|row| row["cells"][1] == name).unwrap();
    assert_eq!(
        (&find("EquipParamWeapon")["vanilla"], &find("NpcParam")["vanilla"]),
        (&json!("Modified"), &json!("Unchanged"))
    );
    world.changes();
    let select = |id: &Json| {
        world.call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": id }, "mode": "Replace" }))
    };
    select(&find("NpcParam")["id"]).unwrap();
    assert_eq!(world.changes(), [event::ViewChange::Active]);
    assert_eq!(world.panel("rows")["paramName"], "NpcParam");
    let heading = rows.iter().find(|row| row["heading"] == true).unwrap();
    select(&heading["id"]).unwrap();
    assert_eq!(world.changes(), []);
    let (_, rows) = world.open("param/params", json!({ "view": 0 }));
    let selected: Vec<_> = rows.iter().filter(|row| row["selected"] == true).map(|row| &row["cells"][1]).collect();
    assert_eq!(selected, ["NpcParam"]);
}

#[test]
fn an_unsaved_param_has_a_mark() {
    let world = World::new();
    world.show("NpcParam");
    world.select("NpcParam", &[0]);
    world.call("param/row/rename", json!({ "view": 0, "rows": null, "name": "Dog" })).unwrap();
    let shown = world.params(json!({ "view": 0 }));
    assert!(shown.contains(&"NpcParam*".to_owned()), "{shown:?}");
    world.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    assert!(!world.params(json!({ "view": 0 })).contains(&"NpcParam*".to_owned()));
}

#[test]
fn row_name_prompt_uses_the_import_language_and_records_the_answer() {
    let world = World::new();
    world.settings(|settings| {
        settings.ParamEditor_Annotation_Language = "Japanese".to_owned();
        settings.ParamEditor_Import_Language = "English".to_owned();
    });
    assert_eq!(world.panel("params")["namePrompt"]["language"], "English");
    world.settings(|settings| settings.ParamEditor_Import_Language = "Unavailable".to_owned());
    assert!(world.panel("params")["namePrompt"].is_null());
    world.settings(|settings| settings.ParamEditor_Import_Language = "English".to_owned());
    world.call("param/params/names-answered", Json::Null).unwrap();
    assert!(world.panel("params")["namePrompt"].is_null());
    assert!(
        world.host.shared.get::<sb_core::app_host::Projects>().descriptor("test").unwrap().imported_param_row_names
    );
}

#[test]
fn pinned_params() {
    let world = World::new();
    world.settings(|settings| settings.ParamEditor_Param_List_Display_Categories = false);
    for param in ["NpcParam", "Gone", "NpcParam"] {
        world.call("param/params/pin", json!({ "param": param, "pinned": true })).unwrap();
    }
    assert_eq!(world.panel("params")["pins"], json!(["NpcParam"]));
    assert_eq!(world.params(json!({ "view": 0, "pinned": true, "search": "lot" })), ["NpcParam"]);
    assert_eq!(world.params(json!({ "view": 0 })).len(), 5);
    world.settings(|settings| settings.ParamEditor_Param_List_Pinned_Stay_Visible = false);
    assert_eq!(world.params(json!({ "view": 0 }))[..2], ["NpcParam", "EquipParamWeapon"]);
    world.call("param/params/pin", json!({ "param": "NpcParam", "pinned": false })).unwrap();
    assert_eq!(world.panel("params")["pins"], json!([]));
}

#[test]
fn exporting_a_param() {
    let world = World::new();
    world.call("param/params/export", json!({ "param": world.doc("NpcParam") })).unwrap();
    let path = world.folder.join("project/param/NpcParam.param");
    let until = Instant::now() + Duration::from_secs(20);
    while !path.exists() {
        assert!(Instant::now() < until, "it isn't written");
        std::thread::sleep(Duration::from_millis(20));
    }
    let param = Param::from_bytes(&fs::read(path).unwrap()).unwrap();
    assert_eq!((param.rows().len(), param.rows()[0].id), (1, 1));
}

#[test]
fn rows_beside_the_games() {
    let world = World::new();
    assert_eq!(world.panel("rows")["param"], Json::Null);
    world.show("EquipParamWeapon");
    world.select("EquipParamWeapon", &[1, 4]);
    let (_, rows) = world.row_list("EquipParamWeapon", "");
    let cells: Vec<_> = rows.iter().map(|row| row["cells"].clone()).collect();
    assert_eq!(cells[0], json!(["1000", "Kusabimaru"]));
    let states: Vec<_> = rows.iter().map(|row| row["vanilla"].as_str().unwrap()).collect();
    assert_eq!(states, ["Unchanged", "Unchanged", "Unchanged", "Unchanged", "Added"]);
    let selected: Vec<_> = rows.iter().map(|row| (row["selected"] == true, row["active"] == true)).collect();
    assert_eq!(selected, [(false, false), (true, true), (false, false), (false, false), (true, false)]);
    let panel = world.panel("rows");
    assert_eq!(panel["active"]["id"], 2000);
    assert_eq!((&panel["selected"], &panel["resettable"]), (&json!(2), &json!(1)));

    world.call("param/fields/compare", json!({ "view": 0, "param": "EquipParamWeapon", "path": "weight" })).unwrap();
    assert!(world.panel("rows")["compareField"].as_str().unwrap().ends_with("(weight)"));
    for row in [&rows[1]["id"], &Json::Null] {
        world.call("param/rows/compare", json!({ "view": 0, "row": row })).unwrap();
        assert_eq!(world.panel("rows")["compareRow"]["row"], *row);
        assert!(world.panel("rows")["compareField"].is_string());
    }
    assert_eq!(world.row_list("EquipParamWeapon", "").1[0]["cells"].as_array().unwrap().len(), 3);
}

#[test]
fn searching_rows() {
    let world = World::new();
    world.show("EquipParamWeapon");
    assert_eq!(world.ids("EquipParamWeapon", "added"), ["3500"]);
    world.call("param/view/search", json!({ "view": 0, "rows": "id 2000" })).unwrap();
    let panel = world.panel("rows");
    assert_eq!((&panel["found"], &panel["total"]), (&json!(2), &json!(5)));
    world.call("param/rows/select-all", json!({ "view": 0 })).unwrap();
    assert_eq!(world.panel("rows")["selected"], 2);
    world.call("param/view/search", json!({ "view": 0, "rows": "id (" })).unwrap();
    let panel = world.panel("rows");
    assert!(panel["searchError"].is_string(), "{panel}");
    assert_eq!(panel["found"], 5);
    assert_eq!(world.ids("EquipParamWeapon", "id (").len(), 5);
}

#[test]
fn the_list_of_another_param_selects_nothing() {
    let world = World::new();
    world.show("NpcParam");
    let (list, rows) = world.row_list("NpcParam", "");
    world.show("EquipParamWeapon");
    let args = json!({ "list": list, "rows": { "kind": "One", "id": rows[0]["id"] }, "mode": "Replace" });
    world.call("list/select", args).unwrap();
    assert_eq!(world.panel("rows")["selected"], 0);
    assert_eq!(world.panel("rows")["paramName"], "EquipParamWeapon");
}

#[test]
fn moving_past_the_next_row_that_is_shown() {
    let world = World::new();
    let step = |down: bool| world.call("param/rows/step", json!({ "view": 0, "down": down })).unwrap();
    let names = || {
        let (_, rows) = world.row_list("EquipParamWeapon", "");
        rows.iter().map(|row| row["cells"][1].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    world.show("EquipParamWeapon");
    world.select("EquipParamWeapon", &[0]);
    assert_eq!(step(false), Json::Null);
    step(true);
    assert_eq!(names()[..2], ["Mortal Blade", "Kusabimaru"]);
    // Past the rows that the search hides
    world.call("param/view/search", json!({ "view": 0, "rows": "name (Kusabimaru|New)" })).unwrap();
    step(true);
    assert_eq!(names(), ["Mortal Blade", "Second", "Axe", "New", "Kusabimaru"]);
    assert_eq!(step(true), Json::Null);
    step(false);
    assert_eq!(names(), ["Mortal Blade", "Second", "Axe", "Kusabimaru", "New"]);
    // One that the search hides stays
    world.select("EquipParamWeapon", &[0]);
    assert_eq!(step(true), Json::Null);
    for _ in 0..3 {
        world.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    }
    assert_eq!(names()[0], "Kusabimaru");
}

#[test]
fn pinned_rows() {
    let world = World::new();
    let pin = |change: &str| world.call("param/rows/pin", json!({ "view": 0, "change": change })).unwrap();
    let pinned = || {
        let args = json!({ "view": 0, "param": world.doc("EquipParamWeapon"), "pinned": true });
        let rows = world.open("param/rows", args).1;
        rows.iter().map(|row| row["cells"][1].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    world.show("EquipParamWeapon");
    world.select("EquipParamWeapon", &[4, 2]);
    pin("Pin");
    assert_eq!(world.panel("rows")["pins"], json!([3500, 2000]));
    assert_eq!(pinned(), ["New", "Mortal Blade"]);
    world.settings(|settings| settings.ParamEditor_Row_List_Pinned_Stay_Visible = false);
    assert_eq!(world.ids("EquipParamWeapon", ""), ["3500", "2000", "1000", "2000", "3000"]);
    world.select("EquipParamWeapon", &[0]);
    pin("Unpin");
    assert_eq!(world.panel("rows")["pins"], json!([2000]));
    world.show("NpcParam");
    pin("Clear");
    assert_eq!(pinned(), ["Mortal Blade"]);
    assert_eq!(world.panel("rows")["hasPins"], true);
    pin("ClearAll");
    assert!(pinned().is_empty());
}

#[test]
fn rows_as_text_and_by_id() {
    let world = World::new();
    world.show("EquipParamWeapon");
    let find = |id: i32| world.call("param/rows/select-id", json!({ "view": 0, "id": id })).unwrap();
    assert_eq!(find(5), Json::Null);
    assert_eq!(world.panel("rows")["selected"], 0);
    assert!(find(2000).is_number());
    assert_eq!(world.panel("rows")["active"]["name"], "Mortal Blade");
    world.select("EquipParamWeapon", &[4, 0]);
    let text = |text: &str| world.call("param/rows/text", json!({ "view": 0, "text": text })).unwrap();
    assert_eq!(text("Ids"), "1000\n3500\n");
    assert_eq!(text("Names"), "Kusabimaru\nNew\n");
    assert_eq!(text("IdsAndNames"), "1000;Kusabimaru\n3500;New\n");
}

/// A file has 65535 rows at most.
#[test]
fn the_most_rows_a_file_can_have() {
    let many = || param("NpcParam", (0..65_535).map(|id| (id, format!("Row {id}"))));
    let files = BTreeMap::from([
        (format!("game/{PARAMS}"), binder(vec![("NpcParam", many())])),
        (format!("project/{PARAMS}"), binder(vec![("NpcParam", many())])),
    ]);
    let world = World::of(&files);
    world.show("NpcParam");
    let started = Instant::now();
    assert_eq!(world.row_list("NpcParam", "").1.len(), 1000);
    world.call("param/view/search", json!({ "view": 0, "rows": "name ^Row 9999" })).unwrap();
    assert_eq!(world.panel("rows")["found"], 1);
    world.call("param/view/search", json!({ "view": 0, "rows": "" })).unwrap();
    world.call("param/rows/select-all", json!({ "view": 0 })).unwrap();
    assert_eq!(world.panel("rows")["selected"], 65_535);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(10), "{took:?}");
    println!("{took:?}");
}

#[test]
fn keep_visible_handles_search_duplicates_and_the_pinned_copy_even_before_a_list_refresh() {
    for separate in [true, false] {
        let world = World::new();
        let name = "EquipParamWeapon";
        world.show(name);
        let search = |text| world.call("param/view/search", json!({ "view": 0, "rows": text })).unwrap();
        let pin = || world.call("param/rows/pin", json!({ "view": 0, "change": "Pin" })).unwrap();
        let keep = || world.call("param/rows/keep-visible", json!({ "view": 0 })).unwrap();
        world.select(name, &[2]);
        pin();
        world.select(name, &[1, 2, 4]);
        world.settings(|settings| settings.ParamEditor_Row_List_Pinned_Stay_Visible = separate);
        search("id 3500");
        let panel = world.panel("rows");
        assert_eq!((panel["selected"].as_u64(), panel["hiddenSelected"].as_u64()), (Some(3), Some(1)));
        keep();
        assert_eq!(world.panel("rows")["selected"], 2);
        assert_eq!(world.panel("rows")["hiddenSelected"], 0);
        // Search matches and visible pins can refer to the same internal row.
        search("id 2000");
        assert_eq!(world.panel("rows")["hiddenSelected"], 1);
        world.settings(|settings| settings.Param_PinGroups_ShowOnlyPinnedRows = true);
        search("id 3500");
        assert_eq!(world.panel("rows")["hiddenSelected"], 2);
        keep();
        assert_eq!(world.panel("rows")["selected"], 0);
        assert_eq!(world.panel("rows")["hiddenSelected"], 0);
    }
}

#[test]
fn select_all_right_after_a_search_takes_only_what_it_finds() {
    let world = World::new();
    world.show("EquipParamWeapon");
    // The page hasn't asked for the new rows yet
    let (list, _) = world.row_list("EquipParamWeapon", "");
    let all = || {
        let args = json!({ "list": list, "rows": { "kind": "All" }, "mode": "Replace" });
        world.call("list/select", args).unwrap();
        world.panel("rows")["selected"].clone()
    };
    assert_eq!(all(), 5);
    world.call("param/view/search", json!({ "view": 0, "rows": "id 2000" })).unwrap();
    assert_eq!(all(), 2);
    world.call("param/row/delete", json!({ "view": 0, "rows": null })).unwrap();
    assert_eq!(world.ids("EquipParamWeapon", ""), ["1000", "3000", "3500"]);
    world.call("param/view/search", json!({ "view": 0, "rows": "id 77" })).unwrap();
    assert_eq!(all(), 0);
}

#[test]
fn the_selected_rows_are_known_by_their_ids() {
    let world = World::new();
    world.show("EquipParamWeapon");
    world.select("EquipParamWeapon", &[2, 0]);
    let selected = world.call("param/rows/selected", json!({ "view": 0 })).unwrap();
    // An edit of them stays with them when another param is shown and other rows are selected
    world.show("NpcParam");
    world.select("NpcParam", &[0]);
    world.call("param/row/rename", json!({ "view": 0, "rows": selected, "name": "X" })).unwrap();
    let (_, rows) = world.row_list("EquipParamWeapon", "");
    let names: Vec<_> = rows.iter().map(|row| row["cells"][1].as_str().unwrap()).collect();
    assert_eq!(names, ["X", "Mortal Blade", "X", "Axe", "New"]);
    assert_eq!(world.row_list("NpcParam", "").1[0]["cells"][1], "Wolf");
}

#[test]
fn nothing_moves_past_a_pinned_row_at_the_top() {
    let world = World::new();
    let step = |down: bool| world.call("param/rows/step", json!({ "view": 0, "down": down })).unwrap();
    world.show("EquipParamWeapon");
    world.select("EquipParamWeapon", &[3]);
    world.call("param/rows/pin", json!({ "view": 0, "change": "Pin" })).unwrap();
    world.settings(|settings| settings.ParamEditor_Row_List_Pinned_Stay_Visible = false);
    assert_eq!(world.ids("EquipParamWeapon", ""), ["3000", "1000", "2000", "2000", "3500"]);
    assert_eq!((step(true), step(false)), (Json::Null, Json::Null));
    // Down from the row before the pinned one: past the next one that is seen
    world.select("EquipParamWeapon", &[3]);
    step(true);
    assert_eq!(world.ids("EquipParamWeapon", ""), ["3000", "1000", "2000", "3500", "2000"]);
}

#[test]
fn pin_groups_only_shows_searchable_pins_without_unrelated_duplicates() {
    let world = World::new();
    world.show("EquipParamWeapon");
    world.select("EquipParamWeapon", &[4, 2]);
    world.call("param/rows/pin", json!({ "view": 0, "change": "Pin" })).unwrap();
    world.call("param/params/pin", json!({ "param": "EquipParamWeapon", "pinned": true })).unwrap();
    world.select("EquipParamWeapon", &[]);
    for separate in [true, false] {
        world.settings(|settings| {
            settings.ParamEditor_Param_List_Pinned_Stay_Visible = separate;
            settings.ParamEditor_Row_List_Pinned_Stay_Visible = separate;
            settings.Param_PinGroups_ShowOnlyPinnedParams = true;
            settings.Param_PinGroups_ShowOnlyPinnedRows = true;
        });
        assert_eq!(world.params(json!({ "view": 0 })), ["EquipParamWeapon"]);
        assert_eq!(world.panel("params")["found"], 1);
        assert!(world.params(json!({ "view": 0, "search": "lot" })).is_empty());
        assert_eq!(world.ids("EquipParamWeapon", ""), ["3500", "2000"]);
        assert_eq!(world.panel("rows")["found"], 2);
        let rows = world.row_list("EquipParamWeapon", "id 2000").1;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["cells"][1], "Mortal Blade");
    }
    world.call("param/rows/select-all", json!({ "view": 0 })).unwrap();
    assert_eq!(world.panel("rows")["selected"], 2);
    world.call("param/pin-groups/clear", json!({"kind":"Rows"})).unwrap();
    assert!(world.ids("EquipParamWeapon", "").is_empty());
    assert_eq!(world.panel("params")["found"], 1);
    world.settings(|settings| settings.Param_PinGroups_ShowOnlyPinnedRows = false);
    assert_eq!(world.ids("EquipParamWeapon", "").len(), 5);
}
