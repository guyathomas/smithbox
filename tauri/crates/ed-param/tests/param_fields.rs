//! The property grid's commands and those of the field panel, with a made-up project for Sekiro.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use ed_param::bank::{ParamBanks, ParamEditor};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Assets, ParamEditorSettings, ParamFieldNameMode, Settings};
use serde_json::{json, Value as Json};

const PARAMS: &str = "param/gameparam/gameparam.parambnd.dcx";

/// What differs from the values that the paramdef gives.
type RowOf<'a> = (i32, &'a str, &'a [(&'a str, &'a str)]);

fn param(file: &str, rows: &[RowOf]) -> Vec<u8> {
    let xml = fs::read(Assets::path("PARAM").join(format!("SDT/Defs/{file}.xml"))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, 0).unwrap();
    param.format_2d =
        FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
    param.format_2e = FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
    param.paramdef_format_version = 203;
    for (index, (id, name, values)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, Some((*name).to_owned()))).unwrap();
        for column in param.columns().to_vec() {
            let value = sb_params::param_util::convert_default_value(param.field(&column).unwrap()).unwrap();
            // One that does not fit leaves 0
            let _ = param.set_value(index, &column, &value);
        }
        for (field, text) in *values {
            let column = *param.column(field).unwrap_or_else(|| panic!("{field}"));
            param.set_value(index, &column, &column.parse_value(text).unwrap()).unwrap();
        }
    }
    param.to_bytes().unwrap()
}

fn params(weapons: &[RowOf], lots: &[RowOf]) -> Vec<u8> {
    let files = [("EquipParamWeapon", weapons), ("ItemLotParam", lots)];
    let files = files.iter().enumerate().map(|(index, (name, rows))| {
        let path = format!("N:\\NTC\\data\\Param\\param\\GameParam\\{name}.param");
        BinderFile::new(FileFlags::FLAG1, index as i32, Some(path), param(name, rows))
    });
    Bnd4 { files: files.collect(), version: "07D7R6".to_owned(), ..Bnd4::default() }.to_bytes().unwrap()
}

const LOTS: &[RowOf] = &[(
    10,
    "Gun Fort - Pellet",
    &[
        ("lotItemId01", "3000"),
        ("lotItemCategory01", "1"),
        ("lotItemBasePoint01", "750"),
        ("lotItemNum01", "1"),
        ("lotItemId02", "3010"),
        ("lotItemCategory02", "1"),
        ("lotItemBasePoint02", "250"),
        ("lotItemNum02", "2"),
        ("enableLuck01", "1"),
    ],
)];

/// The game's params and those of the project.
fn files() -> BTreeMap<String, Vec<u8>> {
    let game: &[RowOf] = &[
        (1000, "", &[("weight", "2.5"), ("attackBasePhysics", "80")]),
        (2000, "", &[("weight", "4")]),
        (2000, "", &[("weight", "6")]),
        (3000, "", &[]),
    ];
    let project: &[RowOf] = &[
        (1000, "Kusabimaru", &[("weight", "2.5"), ("attackBasePhysics", "95"), ("rightHandEquipable", "0")]),
        (2000, "Mortal Blade", &[("weight", "4")]),
        (2000, "Mortal Blade (second)", &[("weight", "5")]),
        (3000, "Shuriken Wheel", &[]),
        (3500, "New", &[]),
    ];
    BTreeMap::from([
        (format!("game/{PARAMS}"), params(game, LOTS)),
        (format!("project/{PARAMS}"), params(project, LOTS)),
    ])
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
    /// Of the project, by the name of the param.
    rows: BTreeMap<String, Vec<u32>>,
}

impl World {
    fn new() -> Self {
        Self::of(ProjectType::SDT, &files())
    }

    fn of(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-fields-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        fs::create_dir_all(folder.join("project")).unwrap();
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: game,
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
        let read = |project: &Project| {
            let docs = project.parts.get::<ParamBanks>()?.primary.docs();
            Ok(docs.map(|doc| (doc.name.clone(), doc.rows().to_vec())).collect())
        };
        let rows = host.read_project(id, read).unwrap();
        Self { host, id, folder, events, rows }
    }

    fn settings(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn row(&self, param: &str, index: usize) -> u32 {
        self.rows[param][index]
    }

    fn show(&self, param: &str, rows: &[usize]) {
        let read = |project: &Project| Ok(project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id);
        let doc = self.host.read_project(self.id, read).unwrap();
        self.call("param/view/select-param", json!({ "view": 0, "param": doc })).unwrap();
        let rows: Vec<_> = rows.iter().map(|index| self.row(param, *index)).collect();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() });
        self.call("param/view/select-rows", args).unwrap();
    }

    fn panel(&self) -> Json {
        self.call("param/fields/panel", json!({ "view": 0 })).unwrap()
    }

    fn search(&self, text: &str) {
        self.call("param/view/search", json!({ "view": 0, "fields": text })).unwrap();
    }

    fn grid(&self) -> Json {
        self.grid_with(&[])
    }

    fn grid_with(&self, open: &[&str]) -> Json {
        self.call("props/rows", json!({ "target": self.panel()["target"], "open": open })).unwrap()
    }

    fn send(&self, edit: Json) -> Result<Json> {
        let history = json!({ "editor": "param", "view": 0 });
        self.call("props/edit", json!({ "target": self.panel()["target"], "history": history, "edit": edit }))
    }

    fn set(&self, path: &str, text: &str) -> Result<Json> {
        self.send(json!({ "kind": "Set", "path": path, "text": [text] }))
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    }

    fn value(&self, param: &str, index: usize, field: &str) -> Value {
        let row = self.row(param, index);
        let read = |project: &Project| {
            let (doc, index) = project.parts.get::<ParamBanks>()?.find(row).unwrap();
            Ok(doc.param().value(index, doc.param().column(field).unwrap())?)
        };
        self.host.read_project(self.id, read).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn at<'a>(grid: &'a Json, path: &str) -> &'a Json {
    let rows = grid["rows"].as_array().unwrap();
    rows.iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("no row {path}"))
}

fn paths(grid: &Json) -> Vec<&str> {
    grid["rows"].as_array().unwrap().iter().map(|row| row["path"].as_str().unwrap()).collect()
}

fn texts(row: &Json) -> Vec<&str> {
    row["cells"].as_array().unwrap().iter().map(|cell| cell["text"][0].as_str().unwrap_or("none")).collect()
}

#[test]
fn bindings() {
    assert_bindings("ed-param/ui_fields", ed_param::ui_fields::register);
}

/// For the browser tests, which need the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_tests() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_fields_project");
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
fn the_field_menu_uses_the_clicked_row_and_its_storage_type() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    let row = world.panel()["target"]["objects"][0].clone();
    let info = |path: &str| world.call("param/fields/information", json!({ "row": row, "path": path }));
    world.settings(|settings| {
        settings.ParamEditor_Field_Context_Display_Field_Description = false;
        settings.ParamEditor_Field_Context_Display_Field_Attributes = false;
    });
    let name = info("attackBasePhysics").unwrap();
    assert!(name["name"].as_str().unwrap().starts_with("attackBasePhysics  /  "));
    assert!(name["attributes"].is_null() && name["description"].is_null());
    world.settings(|settings| {
        settings.ParamEditor_Field_Context_Display_Field_Description = true;
        settings.ParamEditor_Field_Context_Display_Field_Attributes = true;
    });
    world.show("ItemLotParam", &[0]);
    let value = info("attackBasePhysics").unwrap();
    assert!(value["description"].is_string());
    assert_eq!(value["attributes"]["kind"], "UInt16");
    assert_eq!(value["attributes"]["range"], json!(["0", "65535"]));
    let bit = info("rightHandEquipable").unwrap();
    assert_eq!(bit["attributes"]["bits"], 1);
    assert_eq!(bit["attributes"]["range"], json!(["0", "1"]));
    assert!(info("doesNotExist").is_err());
}

#[test]
fn a_row_beside_the_games() {
    let world = World::new();
    assert_eq!(world.panel()["target"], Json::Null);
    world.show("EquipParamWeapon", &[0]);
    let grid = world.grid();
    let labels: Vec<_> = grid["columns"].as_array().unwrap().iter().map(|column| &column["label"]).collect();
    assert_eq!(labels, ["Project", "Vanilla"]);
    assert_eq!(&paths(&grid)[..4], ["Name", "ID", "-", "behaviorVariationId"]);
    assert_eq!(texts(at(&grid, "Name")), ["Kusabimaru", ""]);
    assert_eq!(at(&grid, "Name")["cells"][0]["differs"], false);
    assert_eq!(texts(at(&grid, "ID")), ["1000", "1000"]);
    let attack = at(&grid, "attackBasePhysics");
    assert_eq!((texts(attack), &attack["cells"][0]["differs"]), (vec!["95", "80"], &json!(true)));
    assert_eq!(attack["name"], "attackBasePhysics");
    assert!(attack["label"].as_str().unwrap().ends_with(" (attackBasePhysics)"), "{}", attack["label"]);
    assert_eq!(at(&grid, "weight")["cells"][0]["differs"], false);
    let usable = at(&grid, "rightHandEquipable");
    assert_eq!((&usable["widget"], texts(usable)), (&json!({ "kind": "Bool" }), vec!["False", "True"]));

    world.settings(|settings| settings.Param_ShowVanillaColumn = false);
    let grid = world.grid();
    assert_eq!(texts(at(&grid, "attackBasePhysics")), ["95"]);
    assert_eq!(at(&grid, "attackBasePhysics")["cells"][0]["differs"], true);
}

#[test]
fn rows_with_one_id_and_rows_the_game_does_not_have() {
    let world = World::new();
    world.show("EquipParamWeapon", &[2]);
    assert_eq!(texts(at(&world.grid(), "weight")), ["5", "6"]);
    world.show("EquipParamWeapon", &[4]);
    let grid = world.grid();
    assert_eq!(texts(at(&grid, "weight")), ["1", "none"]);
    assert_eq!(at(&grid, "weight")["cells"][0]["differs"], false);
}

#[test]
fn an_edit_and_its_undo() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    assert_ne!(world.set("weight", "3.25").unwrap(), Json::Null);
    assert_eq!(world.value("EquipParamWeapon", 0, "weight"), Value::F32(3.25));
    // The value it has already is no step
    assert_eq!(world.set("weight", "3.25").unwrap(), Json::Null);
    world.undo();
    assert_eq!(world.value("EquipParamWeapon", 0, "weight"), Value::F32(2.5));

    world.set("rightHandEquipable", "true").unwrap();
    assert_eq!(texts(at(&world.grid(), "rightHandEquipable")), ["True", "True"]);
    world.set("rightHandEquipable", "False").unwrap();
    assert_eq!(texts(at(&world.grid(), "rightHandEquipable")), ["False", "True"]);

    world.set("Name", "Another").unwrap();
    world.set("ID", "1001").unwrap();
    let grid = world.grid();
    assert_eq!((texts(at(&grid, "Name")), texts(at(&grid, "ID"))), (vec!["Another", "none"], vec!["1001", "none"]));
    world.undo();
    world.send(json!({ "kind": "Revert", "path": "attackBasePhysics" })).unwrap();
    assert_eq!(world.value("EquipParamWeapon", 0, "attackBasePhysics"), Value::U16(80));
    world.send(json!({ "kind": "Step", "path": "weight", "part": 0, "steps": 5.0 })).unwrap();
    assert_eq!(world.value("EquipParamWeapon", 0, "weight"), Value::F32(3.0));
}

#[test]
fn wrong_values_change_nothing() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    for (path, text, message) in [
        ("attackBasePhysics", "70000", "UInt16"),
        ("attackBasePhysics", "-1", "UInt16"),
        ("attackBasePhysics", "1.5", "UInt16"),
        ("rightHandEquipable", "2", "1"),
        ("weight", "heavy", "heavy"),
        ("ID", "x", "Int32"),
    ] {
        let error = world.set(path, text).unwrap_err();
        assert_eq!(error.code, ErrorCode::Invalid);
        assert!(error.message.contains(message), "{path} {text}: {}", error.message);
    }
    assert_eq!(world.set("nothing", "1").unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.value("EquipParamWeapon", 0, "attackBasePhysics"), Value::U16(95));
    world.settings(|settings| settings.ParamEditor_Field_Input_Clamp_Out_Of_Range = true);
    world.set("attackBasePhysics", "70000").unwrap();
    assert_eq!(world.value("EquipParamWeapon", 0, "attackBasePhysics"), Value::U16(65535));
}

#[test]
fn a_search_that_arrives_after_switching_params() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    let first = world.panel()["doc"].clone();
    world.show("ItemLotParam", &[0]);
    let second = world.panel()["doc"].clone();
    assert_ne!(first, second);
    let search = |param: &Json| {
        world.call("param/view/search", json!({ "view": 0, "param": param, "fields": "lotItemId" })).unwrap();
    };
    search(&first);
    assert_eq!(world.panel()["search"], "");
    search(&second);
    assert_eq!(world.panel()["search"], "lotItemId");
}

#[test]
fn searching() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    world.search("modified");
    assert_eq!(paths(&world.grid()), ["Name", "ID", "-", "attackBasePhysics", "-", "rightHandEquipable"]);
    let panel = world.panel();
    assert_eq!((&panel["found"], &panel["search"]), (&json!(2), &json!("modified")));
    world.search("attackbase");
    assert!(paths(&world.grid()).len() > 6);
    world.search("no such field");
    assert_eq!(paths(&world.grid()), ["Name", "ID"]);
    world.search("(");
    let panel = world.panel();
    assert!(panel["searchError"].is_string());
    assert_eq!(panel["found"], panel["total"]);
    assert!(paths(&world.grid()).len() > 100);
}

#[test]
fn pinning() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    let pin = |change: Json| {
        world.events.0.lock().unwrap().clear();
        world.call("param/fields/pin", json!({ "param": "EquipParamWeapon", "change": change })).unwrap();
        assert!(world.events.0.lock().unwrap().iter().any(|event| matches!(event, Event::ViewChanged(_))));
        world.panel()["pins"].clone()
    };
    pin(json!({ "kind": "Pin", "field": "weight" }));
    pin(json!({ "kind": "Pin", "field": "weight" }));
    assert_eq!(pin(json!({ "kind": "Pin", "field": "sortId" })), json!(["weight", "sortId"]));
    assert_eq!(pin(json!({ "kind": "Up", "field": "sortId" })), json!(["sortId", "weight"]));
    assert_eq!(pin(json!({ "kind": "Up", "field": "sortId" })), json!(["sortId", "weight"]));
    assert_eq!(&paths(&world.grid())[..5], ["Name", "ID", "sortId", "weight", "-"]);
    // Pinned fields stay in their place too, and are found like the others
    assert_eq!(paths(&world.grid()).iter().filter(|path| **path == "weight").count(), 2);
    world.search("sortId");
    assert_eq!(paths(&world.grid()), ["Name", "ID", "sortId", "-", "sortId"]);
    world.search("");
    world.settings(|settings| settings.ParamEditor_Field_List_Pinned_Stay_Visible = false);
    assert_eq!(&paths(&world.grid())[..3], ["Name", "ID", "-"]);
    assert_eq!(pin(json!({ "kind": "Down", "field": "sortId" })), json!(["weight", "sortId"]));
    assert_eq!(pin(json!({ "kind": "Unpin", "field": "weight" })), json!(["sortId"]));
    assert_eq!(pin(json!({ "kind": "Clear" })), json!([]));
    pin(json!({ "kind": "Pin", "field": "weight" }));
    assert_eq!(pin(json!({ "kind": "ClearAll" })), json!([]));
}

#[test]
fn a_compared_row_and_a_reset_of_several() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0, 2, 4]);
    let compared = world.row("EquipParamWeapon", 1);
    world.call("param/view/compare", json!({ "view": 0, "row": compared, "field": 3 })).unwrap();
    let grid = world.grid();
    assert_eq!(texts(at(&grid, "weight")), ["2.5", "2.5", "4"]);
    assert_eq!(grid["columns"][2], json!({ "label": "Row 2000", "kind": "Compared" }));
    let panel = world.panel();
    assert_eq!((&panel["compareField"], &panel["resettable"]), (&json!("weight"), &json!(2)));

    let reset =
        |param: &str, path: &str| world.call("param/fields/reset", json!({ "view": 0, "param": param, "path": path }));
    assert_ne!(reset("EquipParamWeapon", "weight").unwrap(), Json::Null);
    assert_eq!(world.value("EquipParamWeapon", 2, "weight"), Value::F32(6.0));
    assert_eq!(world.value("EquipParamWeapon", 4, "weight"), Value::F32(1.0));
    assert_eq!(reset("EquipParamWeapon", "weight").unwrap(), Json::Null);
    assert_eq!(reset("ItemLotParam", "weight").unwrap_err().code, ErrorCode::Conflict);
    world.undo();
    assert_eq!(world.value("EquipParamWeapon", 2, "weight"), Value::F32(5.0));

    let compare = |path: Json| {
        world.call("param/fields/compare", json!({ "view": 0, "param": "EquipParamWeapon", "path": path }))
    };
    compare(json!("sortId")).unwrap();
    assert_eq!(world.panel()["compareField"], "sortId");
    compare(Json::Null).unwrap();
    assert_eq!(world.panel()["compareField"], Json::Null);
    assert_eq!(compare(json!("ID")).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(world.grid()["columns"].as_array().unwrap().len(), 3);

    world.call("param/row/delete", json!({ "view": 0, "rows": [compared] })).unwrap();
    assert_eq!(world.grid()["columns"].as_array().unwrap().len(), 2);
}

#[test]
fn several_rows_at_once() {
    let world = World::new();
    let rows = [world.row("EquipParamWeapon", 0), world.row("EquipParamWeapon", 1)];
    let target = json!({ "source": "param/row", "objects": rows });
    let grid = world.call("props/rows", json!({ "target": target, "open": [] })).unwrap();
    assert_eq!(at(&grid, "weight")["cells"][0]["mixed"], true);
    let edit = json!({ "kind": "Set", "path": "weight", "text": ["7"] });
    let history = json!({ "editor": "param", "view": 0 });
    world.call("props/edit", json!({ "target": target, "history": history, "edit": edit })).unwrap();
    for index in [0, 1] {
        assert_eq!(world.value("EquipParamWeapon", index, "weight"), Value::F32(7.0));
    }
    let lot = json!({ "source": "param/row", "objects": [rows[0], world.row("ItemLotParam", 0)] });
    assert_eq!(world.call("props/rows", json!({ "target": lot, "open": [] })).unwrap_err().code, ErrorCode::Invalid);
    let gone = json!({ "source": "param/row", "objects": [4_000_000] });
    assert_eq!(world.call("props/rows", json!({ "target": gone, "open": [] })).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn groups_and_names_follow_the_settings() {
    let world = World::new();
    world.show("ItemLotParam", &[0]);
    let grid = world.grid();
    let heading =
        grid["rows"].as_array().unwrap().iter().find(|row| row["path"].as_str().unwrap().starts_with("group:"));
    let heading = heading.unwrap();
    assert_eq!((&heading["widget"]["kind"], &heading["children"]), (&json!("Group"), &json!(0)));
    world.settings(|settings| {
        settings.ParamEditor_Field_List_Field_Layout_Display_Type = sb_settings::FieldLayoutMode::Collapsible;
        settings.ParamEditor_FieldNameMode = ParamFieldNameMode::Source;
        settings.ParamEditor_Field_List_Display_Offsets = true;
    });
    let path = heading["path"].as_str().unwrap();
    let grid = world.grid();
    let count = at(&grid, path)["children"].as_u64().unwrap() as usize;
    assert!(count > 0);
    assert_eq!(at(&grid, "lotItemId01")["label"], "0x0 lotItemId01");
    assert_eq!(at(&grid, "lotItemId01")["depth"], 1);
    let closed = world.grid_with(&[path]);
    assert!(paths(&closed).len() < paths(&grid).len());
    assert_eq!(at(&closed, path)["children"], count);
    let options =
        json!({ "source": "param/row", "name": at(&grid, "lotItemCategory01")["widget"]["options"]["Named"] });
    let options = world.call("props/options", options).unwrap();
    assert!(options[0]["label"].as_str().unwrap().starts_with(&format!("{}: ", options[0]["value"].as_str().unwrap())));
}

/// Dark Souls III has params without rows.
#[test]
fn a_stay_param() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_bank/ds3.json");
    let case: Json = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let files = case["Files"].as_object().unwrap().iter();
    let files = files.map(|(path, data)| (path.clone(), from_base64(data.as_str().unwrap()))).collect();
    let world = World::of(ProjectType::DS3, &files);
    let read = |project: &Project| Ok(project.parts.get::<ParamBanks>()?.primary.stay_params()[0].id);
    let stay = world.host.read_project(world.id, read).unwrap();
    world.call("param/view/select-param", json!({ "view": 0, "param": stay })).unwrap();
    let panel = world.panel();
    assert_eq!((&panel["isStay"], &panel["target"]["source"]), (&json!(true), &json!("param/stay")));
    let grid = world.grid();
    let field = grid["rows"][0].clone();
    assert_eq!(field["cells"].as_array().unwrap().len(), 2);

    let path = field["path"].as_str().unwrap();
    let text = if texts(&field)[0] == "1" { "2" } else { "1" };
    let result = world.set(path, text);
    assert_ne!(result.unwrap(), Json::Null);
    let grid = world.grid();
    assert_eq!(at(&grid, path)["cells"][0]["differs"], true);
    world.undo();
    assert_eq!(at(&world.grid(), path), &field);

    let search = |param: u32| {
        world
            .call("param/fields/search-stay", json!({ "view": 0, "param": param, "text": path.to_uppercase() }))
            .unwrap();
    };
    assert_eq!(panel["doc"], stay.0);
    search(stay.0.wrapping_add(1));
    assert_eq!(world.panel()["search"], "");
    search(stay.0);
    let grid = world.grid();
    assert!(paths(&grid).contains(&path));
    assert!(paths(&grid).len() < panel["total"].as_u64().unwrap() as usize);
    assert_eq!(world.panel()["search"], path.to_uppercase());
}

fn from_base64(text: &str) -> Vec<u8> {
    let mut bits = 0_u32;
    let mut count = 0;
    let mut bytes = Vec::new();
    for byte in text.bytes().filter(|byte| *byte != b'=') {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    bytes
}

#[test]
fn pin_groups_only_filters_the_editor_grid_and_keeps_the_row_identity() {
    let world = World::new();
    world.show("EquipParamWeapon", &[0]);
    world
        .call(
            "param/fields/pin",
            json!({
                "param": "EquipParamWeapon", "change": { "kind":"Pin", "field":"weight" }
            }),
        )
        .unwrap();
    for separate in [true, false] {
        world.settings(|settings| {
            settings.Param_PinGroups_ShowOnlyPinnedFields = true;
            settings.ParamEditor_Field_List_Pinned_Stay_Visible = separate;
        });
        assert_eq!(paths(&world.grid()), ["Name", "ID", "weight"]);
        assert_eq!(world.panel()["found"], 1);
        world.search("sortId");
        assert_eq!(paths(&world.grid()), ["Name", "ID"]);
        assert_eq!(world.panel()["found"], 0);
        world.search("");
    }
    let target = json!({ "source": "param/row", "objects": [world.row("EquipParamWeapon", 0)] });
    let outside = world.call("props/rows", json!({ "target": target, "open": [] })).unwrap();
    assert!(paths(&outside).contains(&"sortId"));
    world.call("param/pin-groups/clear", json!({"kind":"Fields"})).unwrap();
    assert_eq!(paths(&world.grid()), ["Name", "ID"]);
    world.settings(|settings| settings.Param_PinGroups_ShowOnlyPinnedFields = false);
    assert!(paths(&world.grid()).contains(&"sortId"));
}
