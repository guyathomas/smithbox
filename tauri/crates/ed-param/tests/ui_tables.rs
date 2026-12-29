//! `tests/fixtures/ui_tables` is made by `parity-app/Generators/ParamUiTables.cs`: what C# does with the groups of a small
//! param. The project here is made up from its rows.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ed_param::assets::ParamAssets;
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::edit_core::{navigate, ParamViews};
use flate2::read::GzDecoder;
use sb_containers::binder::FileFlags;
use sb_containers::{encrypt_regulation, BinderFile, Bnd4, DcxType, Game};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::json::NEWLINE;
use sb_settings::localization::Argument;
use sb_settings::{Assets, Localization, ParamEditorSettings, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

const TABLE: &str = "ItemTableParam";
/// Of the regulation.
const VERSION: u64 = 10_220_000;
const NAMES: &str = "project/.smithbox/Project/Param Table Names/English/ItemTableParam.json";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edits {
    rows: Vec<Row>,
    names: Vec<Name>,
    chances: Vec<GroupChances>,
    cases: Vec<Case>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    id: i32,
    name: String,
    weight: u16,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Name {
    id: i32,
    name: String,
}

/// `rows` has the percentage, the weight and the total for each row of the param, or nothing for one of another group.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GroupChances {
    group: i32,
    rows: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    group: i32,
    id: i32,
    text: Option<String>,
    offset: i32,
    amount: i32,
    allow: bool,
    selected: Vec<usize>,
    is_named: bool,
    steps: usize,
    rows: String,
    new_group: i32,
    group_after_undo: i32,
    file: Option<String>,
}

fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_tables").join(name);
    let mut text = Vec::new();
    let file = fs::File::open(&path).unwrap();
    if name.ends_with(".gz") { GzDecoder::new(file).read_to_end(&mut text) } else { (&file).read_to_end(&mut text) }
        .unwrap();
    serde_json::from_slice(&text).unwrap()
}

fn row(id: i32, name: &str, weight: u16) -> Row {
    Row { id, name: name.to_owned(), weight }
}

fn param(file: &str, rows: &[Row]) -> Vec<u8> {
    let xml = fs::read(Assets::path("PARAM").join(format!("NR/Defs/{file}.xml"))).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&xml, true).unwrap()), false, VERSION).unwrap();
    let weight = param.column("chanceWeight").cloned();
    for one in rows {
        let mut row = param.new_row(one.id, Some(one.name.clone()));
        if let Some(weight) = &weight {
            weight.write(&mut row.data, false, &Value::U16(one.weight)).unwrap();
        }
        param.add_row(row).unwrap();
    }
    param.to_bytes().unwrap()
}

fn regulation(params: &[(&str, &[Row])]) -> Vec<u8> {
    let file = |(index, (name, rows)): (usize, &(&str, &[Row]))| {
        let path = format!("N:\\NR\\data\\Param\\param\\GameParam\\{name}.param");
        BinderFile::new(FileFlags::FLAG1, index as i32, Some(path), param(name, rows))
    };
    let files = params.iter().enumerate().map(file).collect();
    let binder = Bnd4 { files, version: VERSION.to_string(), ..Bnd4::default() };
    encrypt_regulation(&binder, DcxType::DcxZstd, Game::Nr, None).unwrap()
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
    /// With the rows of the fixture, and the names that it has for the groups.
    fn new() -> Self {
        let edits: Edits = fixture("edits.json.gz");
        let world = Self::of(&edits.rows);
        world.name(&edits);
        world
    }

    fn of(rows: &[Row]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-tables-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project/.smithbox/Project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let magic = [row(1, "Pebble", 0), row(1, "Second", 0), row(2, "Comet", 0)];
        // The game has neither the weight of the group 300 nor the last row
        let mut game = rows.to_vec();
        game.pop();
        game.iter_mut().filter(|row| row.id == 300).for_each(|row| row.weight += 1);
        fs::write(folder.join("game/regulation.bin"), regulation(&[(TABLE, &game), ("Magic", &magic)])).unwrap();
        fs::write(folder.join("project/regulation.bin"), regulation(&[(TABLE, rows), ("Magic", &magic)])).unwrap();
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
            project_type: ProjectType::NR,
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
        let world = Self { host, id, folder, events };
        world.load();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    /// Loads the params and shows the table. The names that come with the app are taken out.
    fn load(&self) {
        ParamEditor.load(&self.cx()).unwrap();
        self.names(|names| names.clear());
        self.show(TABLE);
    }

    fn save(&self) -> SaveReport {
        ParamEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    fn names(&self, change: impl FnOnce(&mut Vec<(i32, String)>)) {
        let edit = |project: &mut Project| {
            let all = &mut project.parts.get_mut::<ParamAssets>()?.table_names;
            let mut names = all.shift_remove(TABLE).into_iter().flatten().collect();
            change(&mut names);
            if !names.is_empty() {
                all.insert(TABLE.to_owned(), names.into_iter().collect());
            }
            Ok(())
        };
        self.host.edit_project(self.id, edit).unwrap();
    }

    fn name(&self, edits: &Edits) {
        self.names(|names| *names = edits.names.iter().map(|name| (name.id, name.name.clone())).collect());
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

    fn show(&self, param: &str) {
        self.call("param/view/select-param", json!({ "view": 0, "param": self.doc(param) })).unwrap();
    }

    fn open(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args })).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        (list, window["rows"].as_array().unwrap().clone())
    }

    fn groups(&self, search: &str) -> (Json, Vec<Json>) {
        self.open("param/tables", json!({ "view": 0, "param": self.doc(TABLE), "search": search }))
    }

    /// The cells of the groups that pass a search.
    fn found(&self, search: &str) -> Vec<Vec<String>> {
        self.groups(search).1.iter().map(cells).collect()
    }

    /// The first row of a group.
    fn group(&self, id: i32) -> u32 {
        let (_, groups) = self.groups("");
        let id = id.to_string();
        let found = groups.iter().find(|group| group["cells"][0] == id);
        found.unwrap_or_else(|| panic!("{id}: {groups:?}"))["id"].as_u64().unwrap() as u32
    }

    fn choose(&self, id: i32) {
        let (list, _) = self.groups("");
        let args = json!({ "list": list, "rows": { "kind": "One", "id": self.group(id) }, "mode": "Replace" });
        self.call("list/select", args).unwrap();
    }

    /// The group that is chosen in the list.
    fn chosen(&self) -> Option<i32> {
        let (_, groups) = self.groups("");
        let chosen: Vec<_> = groups.iter().filter(|group| group["selected"] == true).collect();
        assert!(chosen.len() < 2 && chosen.iter().all(|group| group["active"] == true), "{chosen:?}");
        let first = chosen.first().map(|group| group["id"].clone()).unwrap_or(Json::Null);
        assert_eq!(self.panel("table")["group"], first);
        chosen.first().map(|group| group["cells"][0].as_str().unwrap().parse().unwrap())
    }

    fn row_list(&self, param: &str) -> (Json, Vec<Json>) {
        self.open("param/rows", json!({ "view": 0, "param": self.doc(param) }))
    }

    /// The names in the list of rows.
    fn shown_rows(&self) -> Vec<String> {
        self.row_list(TABLE).1.iter().map(|row| cells(row)[1].clone()).collect()
    }

    fn panel(&self, which: &str) -> Json {
        self.call(&format!("param/{which}/panel"), json!({ "view": 0 })).unwrap()
    }

    fn selected(&self) -> Vec<u32> {
        let read = |project: &Project| Ok(project.parts.get::<ParamViews>()?.get(0)?.rows().to_vec());
        self.host.read_project(self.id, read).unwrap()
    }

    fn select(&self, rows: &[u32]) {
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() });
        self.call("param/view/select-rows", args).unwrap();
    }

    fn uids(&self) -> Vec<u32> {
        let read =
            |project: &Project| Ok(project.parts.get::<ParamBanks>()?.primary.get(TABLE).unwrap().rows().to_vec());
        self.host.read_project(self.id, read).unwrap()
    }

    /// The rows of the table and the names of its groups, as the fixture has them.
    fn dump(&self) -> String {
        let read = |project: &Project| {
            let param = project.parts.get::<ParamBanks>()?.primary.get(TABLE).unwrap().param();
            let weight = param.column("chanceWeight").unwrap();
            let mut lines = Vec::new();
            for (index, row) in param.rows().iter().enumerate() {
                let weight = param.value(index, weight).unwrap().to_i32().unwrap();
                lines.push(format!("{}:{}:{weight}", row.id, row.name.as_deref().unwrap_or_default()));
            }
            let names = project.parts.get::<ParamAssets>()?.table_names.get(TABLE);
            lines.extend(names.into_iter().flatten().map(|(id, name)| format!("name {id}:{name}")));
            Ok(lines.join("\n"))
        };
        self.host.read_project(self.id, read).unwrap()
    }

    fn undo(&self) -> bool {
        self.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap() != Json::Null
    }

    fn redo(&self) {
        self.call("edit/redo", json!({ "editor": "param", "view": 0 })).unwrap();
    }

    fn unsaved(&self) -> Vec<String> {
        let read = |project: &Project| Ok(ParamEditor.unsaved(project).into_iter().map(|file| file.name).collect());
        self.host.read_project(self.id, read).unwrap()
    }

    fn text(&self, key: &str, values: &[&dyn Argument]) -> String {
        self.host.shared.get::<Localization>().format(key, values)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn cells(row: &Json) -> Vec<String> {
    row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap().to_owned()).collect()
}

#[test]
fn bindings() {
    assert_bindings("ed-param/ui_tables", ed_param::ui_tables::register);
}

/// Every edit that C# made of the same rows, with the names and the file it wrote of them, and its undo.
#[test]
fn edits_as_in_the_csharp() {
    let edits: Edits = fixture("edits.json.gz");
    let (named, unnamed) = (World::new(), World::of(&edits.rows));
    for case in &edits.cases {
        let world = if case.is_named { &named } else { &unnamed };
        let file = world.folder.join(NAMES);
        world.settings(|settings| {
            settings.Param_Toolbar_Duplicate_Offset = case.offset;
            settings.Param_Toolbar_Duplicate_Amount = case.amount;
            settings.Param_TableGroupView_AllowDuplicateInject = case.allow;
        });
        let names = |dump: &str| dump.split_once("\nname").map(|(_, names)| names.to_owned());
        let before = world.dump();
        world.choose(case.group);
        let group = world.group(case.group);
        let id = case.id.to_string();
        let answer = match case.kind.as_str() {
            "SetId" => world.call("param/table/set-id", json!({ "view": 0, "group": group, "id": id })),
            "Rename" => world.call("param/table/rename", json!({ "group": group, "name": case.text })),
            "New" => world.call("param/table/add", json!({ "view": 0, "id": id })),
            "Delete" => world.call("param/table/delete", json!({ "view": 0, "group": group })),
            "Duplicate" => world.call("param/table/duplicate", json!({ "view": 0, "group": group })),
            "DuplicateRows" => {
                let uids = world.uids();
                world.select(&case.selected.iter().map(|index| uids[*index]).collect::<Vec<_>>());
                world.call("param/row/duplicate", json!({ "view": 0, "rows": null }))
            }
            kind => panic!("{kind}"),
        };
        let did = answer.is_ok_and(|changes| changes != Json::Null);
        assert_eq!(did, case.steps > 0, "{case:?}");
        assert_eq!(world.dump(), case.rows, "{case:?}");
        // C# has -1 for none
        let chosen = (case.kind != "Delete").then_some(case.new_group);
        assert_eq!(world.chosen(), chosen, "{case:?}");

        assert_eq!(world.save().failed, [], "{case:?}");
        match fs::read_to_string(&file) {
            Ok(written) => {
                fs::remove_file(&file).unwrap();
                let expected = case.file.as_ref().map(|text| text.replace('\n', NEWLINE));
                assert_eq!(Some(written), expected, "{case:?}");
            }
            Err(_) => assert_eq!(names(&case.rows), names(&before), "{case:?}: the names aren't saved"),
        }
        assert_eq!(world.undo(), did, "{case:?}");
        assert_eq!(world.dump(), before, "{case:?}");
        // After that of Delete C# has none here too
        let chosen_before = if case.kind == "Delete" { case.group } else { case.group_after_undo };
        assert_eq!(world.chosen(), Some(chosen_before), "{case:?}");
        if did {
            world.redo();
            assert_eq!(world.dump(), case.rows, "{case:?}");
            assert_eq!(world.chosen(), chosen, "{case:?}");
            world.undo();
            world.save();
            let _ = fs::remove_file(&file);
        }
    }
}

#[test]
fn offsets_as_in_the_csharp() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Numbers {
        offsets: Vec<String>,
    }
    let mut last = (String::new(), None);
    for line in fixture::<Numbers>("numbers.json").offsets {
        let [ids, offset, amount, free] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        if last.0 != ids {
            let rows: Vec<_> = ids.split(',').map(|id| row(id.parse().unwrap(), "", 1)).collect();
            last = (ids.to_owned(), Some((World::of(&rows), rows[0].id)));
        }
        let (world, id) = last.1.as_ref().unwrap();
        world.settings(|settings| {
            settings.Param_Toolbar_Duplicate_Offset = offset.parse().unwrap();
            settings.Param_Toolbar_Duplicate_Amount = amount.parse().unwrap();
        });
        let answer = world.call("param/table/duplicate", json!({ "view": 0, "group": world.group(*id) }));
        let Err(error) = answer else {
            // Nothing is suggested when the offset is free
            assert_eq!(offset, free, "{line}");
            world.undo();
            continue;
        };
        if error.message == world.text("PARAM_PasteMenu_ID_Out_Of_Range", &[]) {
            continue;
        }
        let expected = match free {
            "-" => world.text("PARAM_TableWindow_Duplicate_Error_Abort", &[]),
            free => {
                let offset: i64 = offset.parse().unwrap();
                let copies = (1..=amount.parse().unwrap()).map(|copy| (i64::from(*id) + copy * offset).to_string());
                let used = copies.into_iter().find(|copy| ids.split(',').any(|id| id == copy)).unwrap();
                world.text("PARAM_TableWindow_Duplicate_Error_Abort_Suggest", &[&used, &free])
            }
        };
        assert_eq!(error.message, expected, "{line}");
    }
}

/// With each one after the first the last copy is out of range, and there are a million to try.
#[test]
fn an_offset_that_cannot_be_free_is_given_up() {
    let offset = 2_147_483;
    let world = World::of(&[row(0, "", 1), row(offset, "", 1), row(offset + 1, "", 1)]);
    world.settings(|settings| {
        settings.Param_Toolbar_Duplicate_Offset = offset;
        settings.Param_Toolbar_Duplicate_Amount = 1000;
    });
    let started = Instant::now();
    let answer = world.call("param/table/duplicate", json!({ "view": 0, "group": world.group(0) }));
    assert_eq!(answer.unwrap_err().message, world.text("PARAM_TableWindow_Duplicate_Error_Abort", &[]));
    let took = started.elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// Beside the rows of the group that is shown, and beside no others.
#[test]
fn chances_as_in_the_csharp() {
    let world = World::new();
    world.settings(|settings| settings.ParamEditor_Row_List_Pinned_Stay_Visible = true);
    let edits: Edits = fixture("edits.json.gz");
    for GroupChances { group, rows } in edits.chances {
        world.choose(group);
        // Those of a group without a weight have none either
        let expected: Vec<_> = rows.iter().map(String::as_str).filter(|chance| !chance.is_empty()).collect();
        let (_, shown) = world.row_list(TABLE);
        let chances: Vec<_> = shown
            .iter()
            .map(|row| {
                let cells = cells(row);
                let about: Vec<_> =
                    cells[4].split(|c: char| !c.is_ascii_digit()).filter(|part| !part.is_empty()).collect();
                format!("{} {}", cells[3], about.join(" "))
            })
            .filter(|chance| chance != " ")
            .collect();
        assert_eq!(chances, expected);
        assert_eq!(world.panel("rows")["hasChances"], true);
    }
}

#[test]
fn the_groups_of_a_param() {
    let world = World::new();
    assert_eq!(world.chosen(), None);
    let (_, groups) = world.groups("");
    let first = &fixture::<Edits>("edits.json.gz").names[1].name;
    assert_eq!(cells(&groups[0]), ["100", first, "", "4", "40"]);
    let all: Vec<_> = groups.iter().map(cells).collect();
    assert_eq!(all[1], ["101", "", "", "2", "0"]);
    // Its name is empty
    assert_eq!(all[2], ["300", "", "Far", "1", "1"]);
    assert_eq!(all[3], ["200", "Second", "", "2", "65,536"]);
    assert_eq!(all[4], ["2147483000", "", "Last", "1", "3"]);
    let states: Vec<_> = groups.iter().map(|group| group["vanilla"].as_str().unwrap()).collect();
    assert_eq!(states, ["Unchanged", "Unchanged", "Modified", "Unchanged", "Added"]);

    let panel = world.panel("table");
    assert_eq!((&panel["state"], &panel["paramName"]), (&json!("Shown"), &json!(TABLE)));
    assert_eq!((&panel["found"], &panel["total"], &panel["hasWeights"]), (&json!("5"), &json!("5"), &json!(true)));
}

#[test]
fn searching_groups() {
    let world = World::new();
    let ids = |search: &str| world.found(search).into_iter().map(|cells| cells[0].clone()).collect::<Vec<_>>();
    assert_eq!(ids("10"), ["100", "101"]);
    assert_eq!(ids("SECOND"), ["200"]);
    // The name that is shown instead of one
    assert_eq!(ids("far"), ["300"]);
    // Low is a row of a group with a name
    assert!(ids("low").is_empty());
    // Of the three sigmas, the last is for the end of a word
    world.call("param/table/rename", json!({ "group": world.group(101), "name": "ΟΔΟΣ" })).unwrap();
    assert_eq!((ids("οδοσ"), ids("οδος")), (vec!["101".to_owned()], vec!["101".to_owned()]));

    world.events.0.lock().unwrap().clear();
    world.call("param/table/search", json!({ "view": 0, "text": "10" })).unwrap();
    let is_filter =
        |event: &Event| matches!(event, Event::ViewChanged(event) if event.change == event::ViewChange::Filter);
    assert!(world.events.0.lock().unwrap().iter().any(is_filter));
    let panel = world.panel("table");
    assert_eq!((&panel["search"], &panel["found"], &panel["total"]), (&json!("10"), &json!("2"), &json!("5")));

    world.settings(|settings| settings.ParamEditor_Table_List_Search_Rows = true);
    let counts = |search: &str| world.found(search).into_iter().map(|cells| (cells[0].clone(), cells[3].clone()));
    let is = |id: &str, count: &str| (id.to_owned(), count.to_owned());
    assert_eq!(counts("name (Sword|Axe|Low)").collect::<Vec<_>>(), [is("100", "2 / 4"), is("200", "1 / 2")]);
    assert_eq!(counts("prop chanceWeight 65535").collect::<Vec<_>>(), [is("200", "1 / 2")]);
    assert_eq!(counts("  ").count(), 5);

    // One that doesn't work shows every group, and why
    world.call("param/table/search", json!({ "view": 0, "text": "id (" })).unwrap();
    let panel = world.panel("table");
    assert!(panel["searchError"].is_string(), "{panel}");
    assert_eq!(panel["found"], "5");
    assert_eq!(counts("id (").next_back(), Some(is("2147483000", "1")));
}

/// Also one that a link opens, which gets the number of the closed one.
#[test]
fn a_new_view_has_no_search() {
    let world = World::new();
    let view = world.call("param/view/open", Json::Null).unwrap();
    world.call("param/table/search", json!({ "view": view, "text": "fire" })).unwrap();
    world.call("param/view/close", json!({ "view": view })).unwrap();
    world.host.edit_project(world.id, |project| navigate(project, &["select", "new", TABLE])).unwrap();
    let panel = world.call("param/table/panel", json!({ "view": view })).unwrap();
    assert_eq!((&panel["search"], &panel["found"]), (&json!(""), &json!("5")));
}

/// Scrolling asks for the counts again, also after the param has changed.
#[test]
fn the_counts_of_a_search_stay_right() {
    let world = World::new();
    world.settings(|settings| settings.ParamEditor_Table_List_Search_Rows = true);
    let (list, rows) = world.groups("name Sword");
    assert_eq!(cells(&rows[0])[3], "1 / 4");
    let uids = world.uids();
    world.call("param/row/rename", json!({ "view": 0, "rows": [uids[2]], "name": "Sword" })).unwrap();
    let window = world.call("list/window", json!({ "list": list, "first": 0, "count": 1 })).unwrap();
    assert_eq!(cells(&window["rows"][0])[3], "2 / 4");
    let other = world.call("list/window", json!({ "list": world.groups("").0, "first": 0, "count": 1 })).unwrap();
    assert_eq!(cells(&other["rows"][0])[3], "4");
}

#[test]
fn the_list_of_rows_has_those_of_the_group() {
    let world = World::new();
    assert!(world.shown_rows().is_empty());
    let panel = world.panel("rows");
    assert_eq!((&panel["inGroups"], &panel["group"], &panel["total"]), (&json!(true), &Json::Null, &json!(10)));
    assert_eq!((&panel["found"], &panel["hasChances"]), (&json!(0), &json!(false)));

    world.choose(100);
    assert_eq!(world.shown_rows(), ["", "Sword", "Axe", "Later"]);
    let panel = world.panel("rows");
    assert_eq!((&panel["group"], &panel["found"]), (&json!(100), &json!(4)));
    world.call("param/rows/select-all", json!({ "view": 0 })).unwrap();
    assert_eq!(world.selected().len(), 4);
    world.select(&[world.uids()[1]]);
    world.call("param/view/search", json!({ "view": 0, "rows": "name (Sword|Low|Later)" })).unwrap();
    assert_eq!(world.panel("rows")["found"], 2);
    world.call("param/rows/select-all", json!({ "view": 0 })).unwrap();
    assert_eq!(world.selected().len(), 2);
    world.call("param/view/search", json!({ "view": 0, "rows": "" })).unwrap();

    // Down goes behind the next row of the group, not the next of the param
    let uids = world.uids();
    world.select(&[uids[2]]);
    world.call("param/rows/step", json!({ "view": 0, "down": true })).unwrap();
    assert_eq!(world.shown_rows(), ["", "Sword", "Later", "Axe"]);
    world.undo();

    // A field to compare stays before the chance
    world.call("param/fields/compare", json!({ "view": 0, "param": TABLE, "path": "chanceWeight" })).unwrap();
    let (_, rows) = world.row_list(TABLE);
    assert_eq!(cells(&rows[1])[..4], ["100", "Sword", "15", "37.500%"]);

    // Another param has all its rows, and no chances
    world.show("Magic");
    let (_, rows) = world.row_list("Magic");
    assert_eq!(rows.iter().map(cells).collect::<Vec<_>>(), [["1", "Pebble"], ["1", "Second"], ["2", "Comet"]]);
    let panel = world.panel("rows");
    assert_eq!(
        (&panel["inGroups"], &panel["group"], &panel["hasChances"]),
        (&json!(false), &Json::Null, &json!(false))
    );
    let panel = world.panel("table");
    assert_eq!((&panel["state"], &panel["paramName"]), (&json!("None"), &json!("Magic")));
    // It has the group again that it was left with
    world.show(TABLE);
    assert_eq!(world.chosen(), Some(100));
}

#[test]
fn without_the_list_of_groups_all_rows_are_shown() {
    let world = World::new();
    world.settings(|settings| {
        settings.ParamEditor_Display_Table_List = false;
        settings.Param_Toolbar_Duplicate_Offset = 7;
    });
    assert_eq!(world.shown_rows().len(), 10);
    assert_eq!(world.panel("table")["state"], "Hidden");
    assert_eq!(world.panel("rows")["inGroups"], false);
    assert!(world.found("").is_empty());
    let (_, rows) = world.row_list(TABLE);
    assert_eq!(cells(&rows[1]), ["100", "Sword"]);
    // And Duplicate gives a new ID
    world.select(&[world.uids()[1]]);
    world.call("param/row/duplicate", json!({ "view": 0, "rows": null })).unwrap();
    assert!(world.dump().contains("107:Sword_1:15"));
}

/// A link, an undo and a pinned row can be in another group.
#[test]
fn the_group_follows_the_active_row() {
    let world = World::new();
    let uids = world.uids();
    world.select(&[uids[6]]);
    world.call("param/row/delete", json!({ "view": 0, "rows": null })).unwrap();
    world.choose(300);
    world.undo();
    assert_eq!(world.chosen(), Some(200));
    assert_eq!(world.selected(), [uids[6]]);

    world.call("param/rows/pin", json!({ "view": 0, "change": "Pin" })).unwrap();
    world.choose(100);
    let args = json!({ "view": 0, "param": world.doc(TABLE), "pinned": true });
    let (list, pinned) = world.open("param/rows", args);
    // It has no chance beside the rows of another group
    assert_eq!(cells(&pinned[0]), ["200", "Low", "", "", ""]);
    world
        .call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": uids[6] }, "mode": "Replace" }))
        .unwrap();
    assert_eq!(world.chosen(), Some(200));
    world.call("param/view/back", json!({ "view": 0 })).unwrap();
    assert_eq!(world.chosen(), Some(100));
    let link = format!("select/-1/{TABLE}/300");
    let link: Vec<_> = link.split('/').collect();
    world.host.edit_project(world.id, |project| navigate(project, &link)).unwrap();
    assert_eq!((world.chosen(), world.shown_rows()), (Some(300), vec!["Far".to_owned()]));
}

/// The undo of a copy takes the active row away, but not its group.
#[test]
fn a_group_stays_when_its_active_row_is_undone() {
    let world = World::new();
    let uids = world.uids();
    world.select(&[uids[1]]);
    world.call("param/row/duplicate", json!({ "view": 0, "rows": null })).unwrap();
    let copy = world.uids().into_iter().find(|row| !uids.contains(row)).unwrap();
    world.select(&[copy]);
    world.undo();
    assert_eq!((world.chosen(), world.shown_rows().len(), world.selected()), (Some(100), 4, vec![]));
    assert_eq!(world.panel("rows")["hasChances"], true);
    world.redo();
    assert_eq!((world.chosen(), world.shown_rows().len()), (Some(100), 5));
    world.undo();

    // What is undone next goes back to it
    world.call("param/table/add", json!({ "view": 0, "id": "5" })).unwrap();
    assert_eq!(world.chosen(), Some(5));
    world.undo();
    assert_eq!((world.chosen(), world.selected()), (Some(100), vec![uids[0]]));

    // A link to an ID that no row has chooses none
    world.select(&[copy, uids[1]]);
    world.host.edit_project(world.id, |project| navigate(project, &["select", "-1", TABLE, "5"])).unwrap();
    assert_eq!(world.chosen(), None);
}

#[test]
fn a_group_stays_when_its_active_row_is_deleted_in_another_view() {
    let world = World::new();
    let uids = world.uids();
    let other = world.call("param/view/open", Json::Null).unwrap();
    world.call("param/view/select-param", json!({ "view": other, "param": world.doc(TABLE) })).unwrap();
    for view in [&json!(0), &other] {
        let args = json!({ "view": view, "rows": [uids[1]], "mode": "Replace", "active": uids[1] });
        world.call("param/view/select-rows", args).unwrap();
    }
    let shown = || {
        let panel = |which: &str| world.call(&format!("param/{which}/panel"), json!({ "view": other })).unwrap();
        assert_eq!(panel("table")["group"].is_null(), panel("rows")["group"].is_null());
        (panel("rows")["group"].as_i64(), panel("rows")["found"].as_u64().unwrap())
    };
    world.call("param/table/delete-rows", json!({ "view": 0 })).unwrap();
    assert_eq!(shown(), (Some(100), 3));
    // A new ID doesn't lose it either
    world.call("param/table/set-id", json!({ "view": other, "group": uids[0], "id": "150" })).unwrap();
    assert_eq!(shown(), (Some(150), 3));
    world.undo();
    assert_eq!(shown(), (Some(100), 3));
    world.call("param/table/delete", json!({ "view": 0, "group": uids[0] })).unwrap();
    assert_eq!(shown(), (None, 0));
    world.undo();
    world.undo();
    assert_eq!(shown(), (Some(100), 4));
}

/// To rename a group that is shown doesn't need its rows to be selected anew.
#[test]
fn a_group_that_is_shown_keeps_its_selection() {
    let world = World::new();
    let uids = world.uids();
    world.select(&[uids[8], uids[1]]);
    world.choose(100);
    assert_eq!(world.selected().len(), 2);
    world.choose(200);
    assert_eq!(world.selected(), [uids[6]]);

    // A click in the list of a param that was left meanwhile
    let (list, _) = world.groups("");
    world.show("Magic");
    let args = json!({ "list": list, "rows": { "kind": "One", "id": uids[0] }, "mode": "Replace" });
    world.call("list/select", args).unwrap();
    assert!(world.selected().is_empty());
}

#[test]
fn deleting_rows_stays_in_the_group() {
    let world = World::new();
    let uids = world.uids();
    let delete = || world.call("param/table/delete-rows", json!({ "view": 0 })).unwrap();
    assert_eq!(delete(), Json::Null);
    world.select(&[uids[1], uids[2]]);
    delete();
    assert_eq!(world.selected(), [uids[8]]);
    delete();
    assert_eq!(world.selected(), [uids[0]]);
    delete();
    assert_eq!((world.chosen(), world.selected()), (None, vec![]));
    assert_eq!(delete(), Json::Null);
    world.undo();
    assert_eq!((world.chosen(), world.selected()), (Some(100), vec![uids[0]]));
    world.undo();
    world.undo();
    assert_eq!(world.uids(), uids);
    assert_eq!(world.selected(), [uids[1], uids[2]]);

    // A pinned one of another group can be selected too
    world.select(&[uids[6]]);
    world.select(&[uids[6], uids[1]]);
    delete();
    assert_eq!(world.uids().len(), uids.len() - 2);
    assert_eq!((world.chosen(), world.selected()), (Some(200), vec![uids[7]]));
    world.undo();
    assert_eq!(world.uids(), uids);
    assert_eq!((world.chosen(), world.selected()), (Some(200), vec![uids[6], uids[1]]));
    // Or only it
    world.select(&[uids[7]]);
    let toggle = |row: u32| {
        let args = json!({ "view": 0, "rows": [row], "mode": "Toggle", "active": row });
        world.call("param/view/select-rows", args).unwrap();
    };
    toggle(uids[1]);
    toggle(uids[7]);
    delete();
    assert!(!world.uids().contains(&uids[1]));
    assert_eq!((world.chosen(), world.selected()), (Some(200), vec![]));
}

#[test]
fn a_new_group_gets_a_free_id() {
    let world = World::new();
    let param = world.doc(TABLE);
    let free = |after: Json| world.call("param/table/free-id", json!({ "param": param, "after": after })).unwrap();
    assert_eq!(free(Json::Null), "0");
    assert_eq!(free(json!(world.group(100))), "102");
    let check_for = |group: Json, id: &str| {
        world.call("param/table/check-id", json!({ "param": param, "id": id, "group": group })).unwrap()
    };
    let check = |id: &str| check_for(Json::Null, id);
    assert_eq!(check("102"), Json::Null);
    assert_eq!(check("100"), world.text("PARAM_TableWindow_New_Group_ID_Used", &[&102]));
    assert!(check("a").is_string() && check("2147483648").is_string());
    // A group can keep its own, however it is written
    assert_eq!(check_for(json!(world.group(100)), "0100"), Json::Null);
    assert!(check_for(json!(world.group(300)), "0100").is_string());

    let add = |id: &str| world.call("param/table/add", json!({ "view": 0, "id": id }));
    let used = world.text("PARAM_TableWindow_Change_ID_Error_Used", &[&100, &102]);
    assert_eq!(add("100").unwrap_err().message, used);
    let set = json!({ "view": 0, "group": world.group(300), "id": "100" });
    assert_eq!(world.call("param/table/set-id", set).unwrap_err().message, used);
    assert!(add("").is_err());
    add("250").unwrap();
    assert_eq!((world.chosen(), world.shown_rows()), (Some(250), vec![String::new()]));
}

#[test]
fn wrong_duplicates_are_refused() {
    let world = World::new();
    let duplicate = |id: i32| world.call("param/table/duplicate", json!({ "view": 0, "group": world.group(id) }));
    let set = |offset, amount| {
        world.settings(|settings| {
            settings.Param_Toolbar_Duplicate_Offset = offset;
            settings.Param_Toolbar_Duplicate_Amount = amount;
        });
    };
    let before = world.dump();
    set(1000, 1);
    let out = world.text("PARAM_PasteMenu_ID_Out_Of_Range", &[]);
    assert_eq!(duplicate(2_147_483_000).unwrap_err().message, out);
    set(1, i32::MAX);
    assert_eq!(duplicate(100).unwrap_err().code, ErrorCode::Refused);
    for amount in [0, -1] {
        set(1, amount);
        assert_eq!(duplicate(100).unwrap(), Json::Null);
    }
    let gone = world.call("param/table/duplicate", json!({ "view": 0, "group": 9_999_999 }));
    assert_eq!(gone.unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.dump(), before);
    assert!(!world.undo());
}

#[test]
fn names_are_a_document_of_their_own() {
    let world = World::new();
    world.settings(|settings| settings.ParamEditor_Allow_Unmodified_Save = false);
    let file = world.folder.join(NAMES);
    let rename = |name: &str| {
        world.call("param/table/rename", json!({ "group": world.group(100), "name": name })).unwrap();
    };
    assert!(world.unsaved().is_empty());
    rename("New");
    let name = format!("Param Table Names/English/{TABLE}.json");
    assert_eq!(world.unsaved(), [name.as_str()]);
    let docs = world.panel("table")["docs"].as_array().unwrap().clone();
    assert_eq!((docs.len(), docs[0].clone()), (2, json!(world.doc(TABLE))));

    world.undo();
    assert!(world.unsaved().is_empty());
    let report = world.save();
    assert!(report.failed.is_empty() && !file.exists());

    // The param stays as it was on disk
    let regulation = world.folder.join("project/regulation.bin");
    let before = fs::read(&regulation).unwrap();
    world.redo();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.unsaved().is_empty());
    assert!(fs::read_to_string(&file).unwrap().contains("\"Name\": \"New\""));
    assert_eq!(fs::read(&regulation).unwrap(), before);
    let backups = fs::read_dir(file.parent().unwrap()).unwrap().count();
    assert_eq!(backups, 1);

    // Undone after the save, it is unsaved again
    world.undo();
    assert_eq!(world.unsaved(), [name.as_str()]);
    world.save();
    assert!(!fs::read_to_string(&file).unwrap().contains("\"Name\": \"New\""));

    // The names are read again with the params
    rename("Lost");
    ParamEditor.load(&world.cx()).unwrap();
    assert!(world.unsaved().is_empty());
    world.show(TABLE);
    assert!(!world.dump().contains("Lost"));
    rename("Kept");
    world.save();
    ParamEditor.load(&world.cx()).unwrap();
    assert!(world.dump().contains("name 100:Kept"));
}

/// In a folder where the file can't be made.
#[test]
fn names_that_cannot_be_written_do_not_hold_the_params() {
    let world = World::new();
    let blocked = world.folder.join(NAMES);
    fs::create_dir_all(blocked.join("folder")).unwrap();
    world.call("param/table/rename", json!({ "group": world.group(100), "name": "New" })).unwrap();
    world.call("param/table/add", json!({ "view": 0, "id": "5" })).unwrap();
    let regulation = world.folder.join("project/regulation.bin");
    let before = fs::read(&regulation).unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_ne!(fs::read(&regulation).unwrap(), before);
    assert_eq!(world.unsaved(), [format!("Param Table Names/English/{TABLE}.json")]);
}

/// The user can set another language for the names before the first rename, or before the save.
#[test]
fn names_stay_in_their_language() {
    for renames_first in [true, false] {
        let world = World::new();
        let rename = || {
            world.call("param/table/rename", json!({ "group": world.group(100), "name": "New" })).unwrap();
        };
        if renames_first {
            rename();
        }
        world.settings(|settings| settings.ParamEditor_Import_Language = "Japanese".to_owned());
        if !renames_first {
            rename();
        }
        world.save();
        assert!(world.folder.join(NAMES).exists(), "{renames_first}");
        assert!(!world.folder.join(NAMES.replace("English", "Japanese")).exists(), "{renames_first}");
    }
}

/// A change of ID and the name that goes with it are one step for the marks too.
#[test]
fn a_change_of_id_marks_both_files() {
    let world = World::new();
    world.call("param/table/set-id", json!({ "view": 0, "group": world.group(300), "id": "301" })).unwrap();
    assert_eq!(world.unsaved().len(), 1);
    world.undo();
    world.call("param/table/set-id", json!({ "view": 0, "group": world.group(200), "id": "201" })).unwrap();
    assert_eq!(world.unsaved().len(), 2);
    world.undo();
    assert!(world.unsaved().is_empty());
}

/// A project can make any param one that is listed by groups.
#[test]
fn a_table_param_of_the_project() {
    let world = World::new();
    let path = world.folder.join("project/.smithbox/Project/Table Params.json");
    fs::write(path, r#"{ "Params": ["Magic"] }"#).unwrap();
    world.load();
    world.show("Magic");
    let args = json!({ "view": 0, "param": world.doc("Magic"), "search": "" });
    let groups: Vec<_> = world.open("param/tables", args).1.iter().map(cells).collect();
    assert_eq!(groups, [["1", "", "Pebble", "2", ""], ["2", "", "Comet", "1", ""]]);
    assert_eq!(world.panel("table")["hasWeights"], false);
    world.host.edit_project(world.id, |project| navigate(project, &["select", "-1", "Magic", "2"])).unwrap();
    assert_eq!(world.row_list("Magic").1.iter().map(cells).collect::<Vec<_>>(), [["2", "Comet"]]);
}

#[test]
fn a_param_with_the_most_rows() {
    let rows: Vec<_> = (0..65_535).map(|index| row(index / 5, if index % 7 == 0 { "Item" } else { "" }, 10)).collect();
    let world = World::of(&rows);
    let started = Instant::now();
    assert_eq!(world.found("").len(), 1000);
    assert_eq!(world.panel("table")["total"], "13,107");
    world.settings(|settings| settings.ParamEditor_Table_List_Search_Rows = true);
    assert_eq!(world.found("name Item").len(), 1000);
    let list = world.groups("").0;
    let last = world.uids()[65_530];
    world
        .call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": last }, "mode": "Replace" }))
        .unwrap();
    assert_eq!(world.shown_rows().len(), 5);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
    println!("{took:?}");
}
