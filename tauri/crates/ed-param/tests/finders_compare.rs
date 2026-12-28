//! The Data Finders, the Modified Filter and the comparison with other projects. `tests/fixtures/finders_compare` is made by
//! `parity-app/Generators/ParamFindersCompare.cs`: what the C# gives for a small project.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::edit_core::ParamViews;
use sb_contract::services::platform::{MessageOptions, PickOptions};
use sb_contract::services::Platform;
use sb_contract::*;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::settings::json::NEWLINE;
use sb_settings::{ParamEditorSettings, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value as Json};

const RULES: &str = "project/.smithbox/Workflow/Modified Filter/Modified Filter.json";

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/finders_compare").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }
}

/// Keeps what is copied.
#[derive(Default)]
struct Desk(Mutex<String>);

impl Platform for Desk {
    fn write_clipboard(&self, text: &str) -> Result<()> {
        text.clone_into(&mut self.0.lock().unwrap());
        Ok(())
    }
    fn read_clipboard(&self) -> Result<String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn pick_file(&self, _: &PickOptions) -> Result<Option<String>> {
        unimplemented!()
    }
    fn pick_files(&self, _: &PickOptions) -> Result<Option<Vec<String>>> {
        unimplemented!()
    }
    fn pick_folder(&self, _: &PickOptions) -> Result<Option<String>> {
        unimplemented!()
    }
    fn pick_save_path(&self, _: &PickOptions) -> Result<Option<String>> {
        unimplemented!()
    }
    fn open_folder(&self, _: &str) -> Result<()> {
        unimplemented!()
    }
    fn reveal_file(&self, _: &str) -> Result<()> {
        unimplemented!()
    }
    fn open_link(&self, _: &str) -> Result<()> {
        unimplemented!()
    }
    fn message(&self, _: &MessageOptions) -> Result<()> {
        unimplemented!()
    }
    fn confirm(&self, _: &MessageOptions) -> Result<bool> {
        unimplemented!()
    }
}

/// The projects "project", which is open, and "other", which isn't.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    events: Arc<Events>,
}

impl World {
    fn new() -> Self {
        Self::with::<&str>(&[])
    }

    /// With these files besides the params, or in place of them.
    fn with<T: AsRef<[u8]>>(files: &[(&str, T)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-finders-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let put = |path: &str, data: &[u8]| {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        };
        for (path, data) in fixture::<BTreeMap<String, String>>("files.json") {
            put(&path, &from_base64(&data));
        }
        files.iter().for_each(|(path, data)| put(path, data.as_ref()));

        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_param::register(&mut registry);
        registry.service::<dyn Platform>(Arc::new(Desk::default()));
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let project = |guid: &str, name: &str, folder_name: &str, game| Descriptor {
            project_guid: guid.to_owned(),
            project_name: name.to_owned(),
            project_type: game,
            project_path: folder.join(folder_name).display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let own = project("own", "project", "project", ProjectType::ER);
        let list = [
            own.clone(),
            project("other", "other", "other", ProjectType::ER),
            project("twin", "other", "project", ProjectType::ER),
            project("gone", "gone", "nowhere", ProjectType::ER),
            project("sekiro", "sekiro", "other", ProjectType::SDT),
        ];
        host.shared.update(|projects: &mut sb_core::app_host::Projects| projects.list = list.map(Arc::new).into());
        let fill = |project: &mut Project| {
            let (model, _) = ProjectModel::open(&own, &project.shared.get::<Settings>(), &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder: folder.clone(), events };
        world.load();
        world
    }

    fn load(&self) {
        ParamEditor.load(&TaskContext::detached(&self.host, Some(self.id))).unwrap();
    }

    fn settings(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn start(&self, name: &str, args: Json) -> Result<TaskId> {
        Ok(TaskId(serde_json::from_value(self.call(name, args)?).unwrap()))
    }

    fn wait(&self, task: TaskId) -> Result<Json> {
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    /// Waits for the answer of a task.
    fn task(&self, name: &str, args: Json) -> Result<Json> {
        self.wait(self.start(name, args)?)
    }

    /// The other projects that are loaded, as name and guid.
    fn loaded(&self) -> Vec<(String, String)> {
        let projects = self.call("param/compare/projects", Json::Null).unwrap();
        let text = |value: &Json| value.as_str().unwrap_or_default().to_owned();
        projects["loaded"]
            .as_array()
            .unwrap()
            .iter()
            .map(|other| (text(&other["name"]), text(&other["guid"])))
            .collect()
    }

    fn banks<R>(&self, read: impl FnOnce(&ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project.parts.get()?))).unwrap()
    }

    fn doc(&self, param: &str) -> u32 {
        self.banks(|banks| banks.primary.get(param).unwrap().id.0)
    }

    /// The row of the project at a place in a param.
    fn row(&self, param: &str, index: usize) -> u32 {
        self.banks(|banks| banks.primary.get(param).unwrap().row_uid(index))
    }

    fn list(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args })).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        (list, window["rows"].as_array().unwrap().clone())
    }

    /// The cells of the results, with a `|` between.
    fn results(&self, state: &Json) -> Vec<String> {
        let args = json!({ "finder": state["search"]["kind"], "run": state["run"] });
        self.list("param/find", args).1.iter().map(cells).collect()
    }

    fn find(&self, search: Json) -> Vec<String> {
        self.results(&self.task("param/find/run", json!({ "search": search })).unwrap())
    }

    /// Changes a field of a row of the project.
    fn set(&self, param: &str, index: usize, field: &str, value: &str) {
        let edit = |project: &mut Project| {
            let banks = project.parts.get_mut::<ParamBanks>()?;
            let doc = banks.primary.get(param).unwrap();
            let (id, row) = (doc.id, doc.row_uid(index));
            let column = *doc.param().column(field).unwrap();
            banks.edit(id)?.set(row, &column, &column.parse_value(value)?).map(drop)
        };
        self.host.edit_project(self.id, edit).unwrap();
    }

    /// Adds rows behind the others.
    fn add(&self, param: &str, ids: std::ops::Range<i32>) {
        let edit = |project: &mut Project| {
            let first = project.ids(ids.len() as u32).start;
            let banks = project.parts.get_mut::<ParamBanks>()?;
            let doc = banks.primary.get(param).unwrap();
            let (id, end) = (doc.id, doc.rows().len());
            let row = |(place, id)| (end + place, first + place as u32, doc.param().new_row(id, None));
            let rows = ids.clone().enumerate().map(row).collect();
            banks.edit(id)?.insert(rows)
        };
        self.host.edit_project(self.id, edit).unwrap();
    }

    fn filter(&self, change: Json) -> Result<Json> {
        self.task("param/filter/change", json!({ "change": change }))
    }

    fn panel(&self) -> Json {
        self.call("param/filter/panel", Json::Null).unwrap()
    }

    /// The rows of each param that a row search finds, by their place.
    fn searched(&self, text: &str) -> BTreeMap<String, Vec<usize>> {
        self.searched_in(text, |_| true)
    }

    fn searched_in(&self, text: &str, params: impl Fn(&str) -> bool) -> BTreeMap<String, Vec<usize>> {
        let read = |project: &Project| {
            let banks = project.parts.get::<ParamBanks>()?;
            let found = |doc: &ed_param::bank::ParamDoc| {
                let rows = ed_param::search_engine::RowSearch::parse(text, true).run(project, 0, doc.id)?;
                Ok((doc.name.clone(), rows.into_iter().map(|row| doc.index(row).unwrap()).collect()))
            };
            banks.primary.docs().filter(|doc| params(&doc.name)).map(found).collect()
        };
        self.host.read_project(self.id, read).unwrap()
    }

    fn path(&self, path: &str) -> PathBuf {
        self.folder.join(path)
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

fn until(is_so: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !is_so() {
        assert!(start.elapsed().as_secs() < 60, "It never came");
        std::thread::yield_now();
    }
}

fn cells(row: &Json) -> String {
    let cells: Vec<_> = row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap()).collect();
    cells.join("|")
}

#[test]
fn bindings() {
    assert_bindings("ed-param/finders_compare", ed_param::finders_compare::register);
}

// ---- Data Finders ----

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Found {
    search: Json,
    targets: Vec<String>,
    results: Vec<String>,
}

/// Whether the results are right where they differ from the C# on purpose. The top of `finders_compare/mod.rs` has the reasons.
fn instead(case: &Found, ours: &[String]) -> Option<bool> {
    let search = &case.search;
    match (search["kind"].as_str()?, search["text"].as_str()?) {
        // Every field, and not only those with two `_` in a row
        ("FieldNames", "") if search["exact"] == true => Some(ours.len() > 100),
        ("FieldNames", "weight") if case.targets == ["equipparamaccessory"] => {
            Some(ours == ["EquipParamAccessory|weight|Weight"])
        }
        ("FieldValues", "NaN") => Some(ours == ["EquipParamAccessory|1010||weight|Weight|NaN"]),
        // Whole numbers lie between them too
        ("FieldValues", "") if search["end"] == "Infinity" => {
            Some(ours.len() == 10 && ours.iter().all(|found| found.contains("|disableParam_NT|")))
        }
        _ => None,
    }
}

#[test]
fn finds_what_csharp_finds() {
    let world = World::new();
    let cases: Vec<Found> = fixture("finds.json");
    let (mut wrong, mut changed) = (Vec::new(), 0);
    for case in &cases {
        let args = json!({ "search": case.search, "targets": case.targets });
        let state = world.task("param/find/run", args).unwrap();
        let mut ours = world.results(&state);
        assert_eq!(
            (state["total"].as_u64(), state["listed"].as_u64()),
            (Some(ours.len() as u64), Some(ours.len() as u64))
        );
        // The C# has no names of the fields there
        if case.search["kind"] == "ValueSets" {
            ours.iter_mut().for_each(|found| found.truncate(found.rfind('|').unwrap()));
        }
        if case.search["kind"] == "RowIds" {
            ours.iter_mut().for_each(|found| *found = found.splitn(3, '|').take(2).collect::<Vec<_>>().join("|"));
        }
        if let Some(instead) = instead(case, &ours) {
            assert!(instead, "{case:?} {ours:?}");
            changed += 1;
            continue;
        }
        // It mixes those of a param
        let mut theirs = case.results.clone();
        ours.sort();
        theirs.sort();
        if ours != theirs {
            let missing: Vec<_> = theirs.iter().filter(|found| !ours.contains(found)).collect();
            let more: Vec<_> = ours.iter().filter(|found| !theirs.contains(found)).collect();
            wrong.push(format!("{} {:?}\n  missing {missing:?}\n  more {more:?}", case.search, case.targets));
        }
    }
    assert!(wrong.is_empty(), "{} of {}\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    assert_eq!((cases.len(), changed), (84, 4));
}

#[test]
fn finds_what_csharp_should_have_found() {
    let world = World::new();
    let values = |text: &str| {
        world.find(
            json!({ "kind": "FieldValues", "text": text, "range": false, "start": "", "end": "", "firstOnly": false }),
        )
    };
    let between = |start: &str, end: &str| {
        let search =
            json!({ "kind": "FieldValues", "text": "", "range": true, "start": start, "end": end, "firstOnly": false });
        world.find(search)
    };
    // One of the limits is no value of the field: u8 in the first, s8 in the second
    assert!(between("120", "100000").contains(&"GrassTypeParam|2||windCycle|Wind Speed|120".to_owned()));
    assert!(between("-1000", "-2").contains(&"GrassTypeParam|2||flatSlant|Plane Angle|-2".to_owned()));
    // 299.5 has a decimal, and 300 is between
    assert!(between("299.5", "300.5").iter().any(|found| found.contains("|lodRange|")));
    // No longer the name of the field before
    assert!(!values("0").iter().any(|found| found.contains("|pad")));

    let names = |text: &str, exact: bool| {
        world.find(json!({ "kind": "FieldNames", "text": text, "exact": exact, "communityNames": false, "descriptions": false }))
    };
    assert_eq!(names("  weight  ", false), names("weight", false));
    assert_eq!(names("weight ", true), names("weight", true));
    let sets = |kind: &str, text: &str| world.find(json!({ "kind": kind, "text": text }));
    assert_eq!(sets("ValueSets", " 0.10  1.0"), ["EquipParamAccessory|weight|Weight"]);
    assert_eq!(sets("IdSets", " 100  0200 "), ["EquipMtrlSetParam", "EquipParamAccessory", "SpEffectSetParam"]);

    for (search, message) in [
        (json!({ "kind": "IdSets", "text": "100 x" }), "\"x\" isn't a row ID."),
        (json!({ "kind": "IdSets", "text": " " }), "Enter at least one value to look for."),
        (json!({ "kind": "ValueSets", "text": "" }), "Enter at least one value to look for."),
    ] {
        let error = world.task("param/find/run", json!({ "search": search })).unwrap_err();
        assert_eq!((error.code, &*error.message), (ErrorCode::Invalid, message));
    }
    assert!(world.call("param/find/run", json!({ "search": { "kind": "RowIds", "id": 1e12 } })).is_err());
}

#[test]
fn results_lead_to_their_place() {
    let world = World::new();
    assert_eq!(world.call("param/find/state", json!({ "finder": "FieldValues" })).unwrap(), Json::Null);
    let state = world.task("param/find/value", json!({ "value": "300" })).unwrap();
    assert_eq!(world.call("param/find/state", json!({ "finder": "FieldValues" })).unwrap(), state);
    assert_eq!((&state["params"], &state["search"]["text"]), (&json!(4), &json!("300")));
    let args = json!({ "finder": "FieldValues", "run": state["run"] });
    let (list, rows) = world.list("param/find", args.clone());
    assert_eq!(world.results(&state)[4], "EquipParamAccessory|400||equipModelId|Equip Model ID|300");
    // By param, then by row and field
    let params: Vec<_> = rows.iter().map(|row| row["cells"][0].as_str().unwrap()).collect();
    assert!(params.is_sorted(), "{params:?}");

    world.changes();
    let go = |hit: u32, run: &Json| {
        world.call("param/find/go", json!({ "finder": "FieldValues", "run": run, "hit": hit })).unwrap()
    };
    assert_eq!(go(4, &state["run"]), json!({ "view": 0, "field": "equipModelId" }));
    let fields = || world.call("param/fields/panel", json!({ "view": 0 })).unwrap();
    let first = fields();
    assert_eq!(first["reveal"]["path"], "equipModelId");
    world.call("param/view/search", json!({ "view": 0, "fields": "weight" })).unwrap();
    assert_eq!(fields()["reveal"], Json::Null);
    go(4, &state["run"]);
    let second = fields();
    assert_eq!(second["search"], "");
    assert_ne!(first["reveal"]["request"], second["reveal"]["request"]);
    world.call("param/view/search", json!({ "view": 0, "fields": "equipModel" })).unwrap();
    go(4, &state["run"]);
    assert_eq!(fields()["search"], "equipModel");
    world.call("param/view/search", json!({ "view": 0, "fields": "" })).unwrap();
    let shown = || {
        let read = |project: &Project| {
            let view = project.parts.get::<ParamViews>()?.get(0)?;
            Ok((view.param().map(|doc| doc.0), view.active_row()))
        };
        world.host.read_project(world.id, read).unwrap()
    };
    let accessories = world.doc("EquipParamAccessory");
    assert_eq!(shown(), (Some(accessories), Some(world.row("EquipParamAccessory", 4))));
    assert!(world.changes().contains(&event::ViewChange::Selection));
    assert_eq!(world.list("param/find", args.clone()).1[4]["active"], true);
    // The value that it has now
    world.set("EquipParamAccessory", 4, "equipModelId", "301");
    assert_eq!(world.results(&state)[4], "EquipParamAccessory|400||equipModelId|Equip Model ID|301");

    // Another search, or the same one again, is another list
    let click = json!({ "list": list, "rows": { "kind": "One", "id": 0 }, "mode": "Replace" });
    world.call("list/select", click).unwrap();
    assert_eq!(shown().0, Some(world.doc("EquipMtrlSetParam")));
    let next = world.task("param/find/value", json!({ "value": "-1" })).unwrap();
    assert_eq!(go(4, &state["run"]), Json::Null);
    assert!(world.list("param/find", args).1.is_empty());
    let set = world.task("param/find/run", json!({ "search": { "kind": "IdSets", "text": "100" } })).unwrap();
    let hit = json!({ "finder": "IdSets", "run": set["run"], "hit": 1 });
    // The row that was active in the param stays
    assert_eq!(world.call("param/find/go", hit).unwrap(), json!({ "view": 0, "field": null }));
    assert_eq!(shown(), (Some(accessories), Some(world.row("EquipParamAccessory", 4))));

    for wrong in ["", "x", "1.5", "99999999999999999999"] {
        let error = world.task("param/find/value", json!({ "value": wrong })).unwrap_err();
        assert_eq!(error.message, format!("\"{wrong}\" isn't a whole number."));
    }
    world.call("param/find/clear", json!({ "finder": "IdSets" })).unwrap();
    assert_eq!(world.call("param/find/state", json!({ "finder": "IdSets" })).unwrap(), Json::Null);
    // Every id is another when the params are loaded again
    world.load();
    assert_eq!(world.call("param/find/state", json!({ "finder": "FieldValues" })).unwrap(), Json::Null);
    assert_eq!(go(0, &next["run"]), Json::Null);
    assert!(world.results(&next).is_empty());
}

#[test]
fn says_what_was_searched() {
    let world = World::new();
    let search = json!({ "kind": "RowNames", "text": "Sword", "index": null });
    let targets = json!(["", " equipParamAccessory ", "Nothing"]);
    let state = world.task("param/find/run", json!({ "search": search, "targets": targets })).unwrap();
    assert_eq!(state["targets"], json!(["equipParamAccessory", "Nothing"]));
    assert_eq!((&state["unknown"], &state["params"]), (&json!(["Nothing"]), &json!(1)));
    let unknown = world.task("param/find/run", json!({ "search": search, "targets": ["Nothing"] })).unwrap();
    assert_eq!((&unknown["params"], &unknown["total"]), (&json!(0), &json!(0)));
    let blank = world.task("param/find/run", json!({ "search": search, "targets": [" "] })).unwrap();
    assert_eq!(blank["params"], 4);
    let names = world.call("param/find/params", Json::Null).unwrap();
    assert_eq!(names, json!(["EquipMtrlSetParam", "EquipParamAccessory", "GrassTypeParam", "SpEffectSetParam"]));
}

/// "Search for References" uses the finder as the user has set it.
#[test]
fn a_value_is_found_with_the_options_of_the_finder() {
    let world = World::new();
    let find = |args: Json| world.task("param/find/value", args).unwrap();
    let everywhere = world.results(&find(json!({ "value": "300" })));
    let state = find(json!({ "value": "300", "firstOnly": true, "targets": ["EquipParamAccessory"] }));
    assert_eq!((&state["targets"], &state["search"]["firstOnly"]), (&json!(["EquipParamAccessory"]), &json!(true)));
    let some = world.results(&state);
    assert!(some.iter().all(|found| found.starts_with("EquipParamAccessory|") && everywhere.contains(found)));
    // 400 has the value in two fields
    let of_400 = |found: &[String]| found.iter().filter(|found| found.contains("|400|")).count();
    assert_eq!((of_400(&everywhere), of_400(&some)), (2, 1));
}

/// The state says why there are fewer in the list than were found.
#[test]
fn results_whose_rows_were_deleted_are_counted() {
    let world = World::new();
    let found = world.task("param/find/value", json!({ "value": "300" })).unwrap();
    let state = || world.call("param/find/state", json!({ "finder": "FieldValues" })).unwrap();
    let all = world.results(&found);
    assert_eq!(state()["gone"], 0);
    world.call("param/row/delete", json!({ "view": 0, "rows": [world.row("EquipParamAccessory", 4)] })).unwrap();
    let left: Vec<_> = all.iter().filter(|found| !found.contains("|400|")).cloned().collect();
    assert_eq!(world.results(&found), left);
    let (total, gone) = (all.len(), all.len() - left.len());
    assert_eq!((&state()["total"], &state()["gone"]), (&json!(total), &json!(gone)));
    world.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    assert_eq!((world.results(&found), state()), (all, found.clone()));
}

/// Also when the one that was started before it takes longer.
#[test]
fn the_search_that_was_started_last_is_kept() {
    let world = World::new();
    world.add("EquipParamAccessory", 10_000..40_000);
    let find = |text: &str, targets: Json| {
        let search =
            json!({ "kind": "FieldValues", "text": text, "range": false, "start": "", "end": "", "firstOnly": false });
        world.start("param/find/run", json!({ "search": search, "targets": targets })).unwrap()
    };
    let slow = find("300", json!([]));
    let info = || world.host.shared.tasks().list().into_iter().find(|task| task.id == slow).unwrap();
    until(|| info().message == "EquipParamAccessory");
    let last = world.wait(find("5", json!(["GrassTypeParam"]))).unwrap();
    assert_eq!(info().state, TaskState::Running, "The first was too quick to tell");
    let first = world.wait(slow).unwrap();
    assert!(first["run"].as_u64() < last["run"].as_u64());
    assert_eq!(world.call("param/find/state", json!({ "finder": "FieldValues" })).unwrap(), last);
}

/// More than a list has room for are counted, and the state says so.
#[test]
fn long_results_are_cut_and_say_so() {
    let world = World::new();
    world.add("EquipParamAccessory", 10_000..13_000);
    let search =
        json!({ "kind": "FieldValues", "text": "", "range": true, "start": "-1", "end": "1000", "firstOnly": false });
    let state = world.task("param/find/run", json!({ "search": search })).unwrap();
    assert_eq!(state["listed"], 100_000);
    assert!(state["total"].as_u64().unwrap() > 100_000, "{state}");

    world.filter(json!({ "kind": "Add" })).unwrap();
    let doc = world.doc("EquipParamAccessory");
    let (_, rows) = world.list("param/filter/results", json!({ "open": [doc] }));
    let texts: Vec<_> = rows.iter().map(cells).collect();
    assert_eq!(texts[..3], ["EquipMtrlSetParam|3", "EquipParamAccessory|3006", "100|Sword of Night"]);
    assert_eq!(texts[501..], ["10493|", "... and 2506 more rows", "GrassTypeParam|2", "SpEffectSetParam|1"]);
}

// ---- Modified Filter ----

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Filtered {
    file: String,
    active: bool,
    rows: BTreeMap<String, Vec<usize>>,
    totals: Option<Vec<u64>>,
}

/// Where the searches of the rules are better than those of the C# (`search_engine`).
fn as_searched(mut case: Filtered) -> Filtered {
    if case.file.contains("!Equip.*") {
        // The C# looks for a name with the `!` in it, which none has
        for (_, rows) in case.rows.iter_mut().filter(|(param, _)| param.starts_with("Equip")) {
            case.totals.iter_mut().for_each(|totals| totals[0] -= rows.len() as u64);
            rows.clear();
        }
    }
    if case.file.contains("vanillaprop") {
        // The second row with an ID is compared with the second of the game, not with its first
        case.totals.iter_mut().for_each(|totals| totals[2] -= 1);
    }
    case
}

#[test]
fn matches_what_csharp_matches() {
    let world = World::new();
    for case in fixture::<Vec<Filtered>>("filters.json").into_iter().map(as_searched) {
        fs::create_dir_all(world.path(RULES).parent().unwrap()).unwrap();
        fs::write(world.path(RULES), &case.file).unwrap();
        let panel = world.task("param/filter/load", Json::Null).unwrap();
        assert_eq!((&panel["loaded"], &panel["problem"]), (&json!(true), &Json::Null), "{}", case.file);
        assert_eq!(panel["active"], case.active);
        let rows = &case.rows;
        // The others don't need the other project
        if !["auxparam", "conflicts"].iter().any(|name| case.file.contains(name)) {
            assert_eq!(world.searched("modifiedfilter"), *rows, "{}", case.file);
        }
        world.task("param/compare/load", json!({ "guid": "other" })).unwrap();
        assert_eq!(world.searched("modifiedfilter"), *rows, "{}", case.file);
        let panel = world.panel();
        assert_eq!(panel["rows"], rows.values().map(Vec::len).sum::<usize>(), "{}", case.file);
        assert_eq!(panel["params"], rows.values().filter(|rows| !rows.is_empty()).count());
        if let Some(totals) = case.totals {
            let counts: Vec<_> =
                panel["rules"].as_array().unwrap().iter().map(|rule| rule["count"].as_u64().unwrap()).collect();
            assert_eq!(counts, totals, "{}", case.file);
        }
        // Written again it is the same, down to the last byte
        let (on, off) = (panel["enabled"] == true, panel["enabled"] == false);
        world.filter(json!({ "kind": "Enabled", "enabled": off })).unwrap();
        assert_ne!(fs::read_to_string(world.path(RULES)).unwrap(), case.file);
        world.filter(json!({ "kind": "Enabled", "enabled": on })).unwrap();
        let written = fs::read_to_string(world.path(RULES)).unwrap();
        assert_eq!(written, case.file.replace("Selector\": null", "Selector\": \"\"").replace('\n', NEWLINE));
        world.call("param/compare/unload", json!({})).unwrap();
    }
}

#[test]
fn rules_can_be_changed() {
    let world = World::new();
    let panel = world.panel();
    assert_eq!((&panel["loaded"], &panel["rules"]), (&json!(false), &json!([])));
    assert!(world.searched("modifiedfilter").values().all(Vec::is_empty));
    world.changes();
    world.filter(json!({ "kind": "Add" })).unwrap();
    // So that the lists ask again
    assert!(world.changes().contains(&event::ViewChange::Filter));
    let panel = world.filter(json!({ "kind": "Add" })).unwrap();
    let rule = |panel: &Json, index: usize| panel["rules"][index]["id"].clone();
    let (first, second) = (rule(&panel, 0), rule(&panel, 1));
    let edit = json!({ "kind": "Edit", "rule": first, "params": "EquipParamAccessory", "rows": "id 100" });
    world.filter(edit).unwrap();
    let panel = world.filter(json!({ "kind": "Edit", "rule": second, "rows": "prop nothing 1" })).unwrap();
    assert_eq!((&panel["rules"][0]["count"], &panel["rules"][0]["error"]), (&json!(1), &Json::Null));
    assert_eq!((&panel["rules"][1]["count"], &panel["rules"][1]["failed"]), (&json!(0), &json!(4)));
    let error = panel["rules"][1]["error"].as_str().unwrap();
    assert!(error.contains(r#"no field named "nothing""#), "{error}");
    assert_eq!((&panel["params"], &panel["rows"]), (&json!(1), &json!(1)));

    // The filter in its own rule neither recurses nor matches
    for selector in ["modifiedfilter", "!modifiedfilter", "semijoin ID EquipParamAccessory refId modifiedfilter"] {
        let panel = world.filter(json!({ "kind": "Edit", "rule": second, "rows": selector })).unwrap();
        let error = panel["rules"][1]["error"].as_str().unwrap();
        assert!(error.ends_with("the Modified Filter can't be used here"), "{error}");
        assert_eq!(panel["rows"], 1);
    }

    // Scripts can still use the first rule, even with a recursive rule alongside it.
    // Two rows share ID 100. Only Sword of Night is modified, but the join by ID finds both swords.
    for (rows, expected) in [("modifiedfilter", 1), ("semijoin ID EquipParamAccessory ID modifiedfilter", 2)] {
        let script = format!("EquipParamAccessory: {rows}: Name: = Matched");
        let result = world
            .host
            .edit_project(world.id, |project| ed_param::mass_edit_engine::preview(project, 0, &script))
            .unwrap();
        assert_eq!(result.changed, expected, "{script}: {result:?}");
    }

    // Mass edit finds nothing with these, and with a `!` everything, without a word
    for (selector, name) in [
        ("Sword", "Sword"),
        ("NAME Sword", "NAME"),
        ("!Sword", "Sword"),
        ("! id 100", ""),
        ("id 100 && Sword of Night", "Sword"),
        ("!semijoin refId EquipParamAccessory ID semijoin refId EquipParamAccessory ID Sword", "Sword"),
    ] {
        let panel = world.filter(json!({ "kind": "Edit", "rule": second, "rows": selector })).unwrap();
        let error = format!("there is no search command named \"{name}\"");
        assert_eq!(
            (&panel["rules"][1]["error"], &panel["rules"][1]["count"]),
            (&json!(error), &json!(0)),
            "{selector}"
        );
        assert_eq!(panel["rows"], 1);
    }

    let order = |panel: Json| (rule(&panel, 0), rule(&panel, 1));
    let step = |rule: &Json, up: bool| world.filter(json!({ "kind": "Move", "rule": rule, "up": up })).unwrap();
    assert_eq!(order(step(&first, false)), (second.clone(), first.clone()));
    assert_eq!(order(step(&first, false)), (second.clone(), first.clone()));
    assert_eq!(order(step(&first, true)), (first.clone(), second.clone()));
    let panel = world.filter(json!({ "kind": "Edit", "rule": first, "enabled": false })).unwrap();
    assert_eq!((&panel["rules"][0]["params"], &panel["rules"][0]["count"]), (&json!("EquipParamAccessory"), &json!(0)));
    let panel = world.filter(json!({ "kind": "Remove", "rule": first })).unwrap();
    assert_eq!((panel["rules"].as_array().unwrap().len(), rule(&panel, 0)), (1, second));
    let error = world.filter(json!({ "kind": "Remove", "rule": first })).unwrap_err();
    assert_eq!((error.code, &*error.message), (ErrorCode::NotFound, "The rule isn't there any more."));
    let panel = world.filter(json!({ "kind": "Clear" })).unwrap();
    assert_eq!((&panel["rules"], &panel["active"]), (&json!([]), &json!(false)));
    let file = "{\n  \"Enabled\": true,\n  \"MatchMode\": 0,\n  \"Rules\": []\n}".replace('\n', NEWLINE);
    assert_eq!(fs::read_to_string(world.path(RULES)).unwrap(), file);
}

/// Results are kept, so each thing they depend on has to be noticed.
#[test]
fn matches_follow_every_change() {
    let world = World::new();
    let rows = |param: &str| world.searched("modifiedfilter").remove(param).unwrap();
    let rule = world.filter(json!({ "kind": "Add" })).unwrap()["rules"][0]["id"].clone();
    let select = |rows: &str| world.filter(json!({ "kind": "Edit", "rule": rule, "rows": rows })).unwrap();
    select("prop sellValue 300");
    assert_eq!(rows("EquipParamAccessory"), [4]);
    world.set("EquipParamAccessory", 0, "sellValue", "300");
    assert_eq!(rows("EquipParamAccessory"), [0, 4]);
    world.set("EquipParamAccessory", 4, "sellValue", "1");
    assert_eq!(rows("EquipParamAccessory"), [0]);
    // As the game has it
    world.set("EquipParamAccessory", 0, "sellValue", "5");
    assert_eq!(rows("EquipParamAccessory"), [0; 0]);

    // Rows whose material is an accessory with a price
    select("semijoin materialId01 EquipParamAccessory ID prop basicPrice 1000");
    assert_eq!(rows("EquipMtrlSetParam"), [3]);
    world.set("EquipParamAccessory", 8, "basicPrice", "1");
    assert_eq!(rows("EquipMtrlSetParam"), [0; 0]);
    world.set("EquipParamAccessory", 3, "basicPrice", "1000");
    assert_eq!(rows("EquipMtrlSetParam"), [1]);

    let panel = select("auxprop other weight 0.25");
    assert!(panel["rules"][0]["error"].as_str().unwrap().contains("other"), "{panel}");
    world.task("param/compare/load", json!({ "guid": "other" })).unwrap();
    assert_eq!(rows("EquipParamAccessory"), [2]);
    world.call("param/compare/unload", json!({ "name": "other" })).unwrap();
    assert_eq!(rows("EquipParamAccessory"), [0; 0]);
    // The rules stay when the params are loaded again
    select("id 200");
    world.load();
    assert_eq!((rows("EquipParamAccessory"), rows("EquipMtrlSetParam")), (vec![2], vec![1]));
    // A selection is that of a view, and the filter is for all
    let row = world.row("EquipParamAccessory", 2);
    let select_row = json!({ "view": 0, "param": world.doc("EquipParamAccessory") });
    world.call("param/view/select-param", select_row).unwrap();
    world
        .call("param/view/select-rows", json!({ "view": 0, "rows": [row], "mode": "Replace", "active": row }))
        .unwrap();
    select("selected");
    assert_eq!(rows("EquipParamAccessory"), [0; 0]);
}

#[test]
fn rules_of_a_strange_file_are_not_lost() {
    let world = World::with(&[(RULES, "{}")]);
    let read = |text: &str| {
        fs::write(world.path(RULES), text).unwrap();
        world.task("param/filter/load", Json::Null).unwrap()
    };
    // What a newer version might add stays, where it was
    let newer = "\u{feff}{ \"Version\": 7, \"Rules\": [ { \"RowSelector\": \"id 1\", \"Color\": [1.50, \"é\"] }, { \"ParamSelector\": \"x\" } ], \"MatchMode\": 1 }";
    let panel = read(newer);
    assert_eq!((&panel["problem"], &panel["mode"], &panel["enabled"]), (&Json::Null, &json!("All"), &json!(true)));
    let first = panel["rules"][0]["id"].clone();
    world.filter(json!({ "kind": "Move", "rule": first, "up": false })).unwrap();
    let written: Json = serde_json::from_slice(&fs::read(world.path(RULES)).unwrap()).unwrap();
    let rules = json!([
        { "Enabled": true, "ParamSelector": "x", "RowSelector": "" },
        { "Enabled": true, "ParamSelector": "", "RowSelector": "id 1", "Color": [1.5, "é"] },
    ]);
    assert_eq!(written, json!({ "Enabled": true, "MatchMode": 1, "Rules": rules, "Version": 7 }));
    let backup = RULES.to_owned() + ".bak";
    assert!(!world.path(&backup).exists());

    // What can be read is used, and the file is kept before it is written over
    for (text, rules) in [
        (r#"{ "MatchMode": 5, "Rules": [ { "RowSelector": "id 1" } ] }"#, 1),
        (r#"{ "Rules": [ 1, { "Enabled": "yes", "RowSelector": "id 1" }, { "ParamSelector": {} } ] }"#, 2),
        (r#"{ "Rules": "none" }"#, 0),
        (r#"{ "Rules": [ { "RowSelector": "id 1" } "#, 0),
        ("[]", 0),
        ("", 0),
    ] {
        let panel = read(text);
        let problem = panel["problem"].as_str().unwrap_or_default();
        assert!(problem.contains("Modified Filter.json") && problem.contains(".bak"), "{text}: {problem}");
        assert_eq!(panel["rules"].as_array().unwrap().len(), rules, "{text}");
        assert_eq!(fs::read_to_string(world.path(RULES)).unwrap(), text);
        let panel = world.filter(json!({ "kind": "Add" })).unwrap();
        assert_eq!((panel["rules"].as_array().unwrap().len(), &panel["problem"]), (rules + 1, &Json::Null));
        assert_eq!(fs::read_to_string(world.path(&backup)).unwrap(), text);
        let written = fs::read_to_string(world.path(RULES)).unwrap();
        read("{}");
        let panel = read(&written);
        assert_eq!((panel["rules"].as_array().unwrap().len(), &panel["problem"]), (rules + 1, &Json::Null));
    }
}

#[test]
fn rules_that_another_program_wrote_win() {
    let world = World::with(&[(RULES, r#"{ "Rules": [ { "RowSelector": "id 1" } ] }"#)]);
    world.task("param/filter/load", Json::Null).unwrap();
    let theirs = r#"{ "Rules": [ { "RowSelector": "id 100" }, { "RowSelector": "id 200" } ] }"#;
    fs::write(world.path(RULES), theirs).unwrap();
    let error = world.filter(json!({ "kind": "Clear" })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read_to_string(world.path(RULES)).unwrap(), theirs);
    assert_eq!(world.panel()["rules"][1]["rows"], "id 200");
    world.filter(json!({ "kind": "Clear" })).unwrap();
    // One that can't be written: the rules are used all the same, and the user hears of it
    fs::remove_file(world.path(RULES)).unwrap();
    world.task("param/filter/load", Json::Null).unwrap();
    fs::remove_dir(world.path(RULES).parent().unwrap()).unwrap();
    fs::write(world.path(RULES).parent().unwrap(), "in the way").unwrap();
    let error = world.filter(json!({ "kind": "Add" })).unwrap_err();
    assert!(error.message.starts_with("The rules couldn't be saved in "), "{}", error.message);
    let panel = world.panel();
    assert_eq!((&panel["problem"], &panel["rows"]), (&json!(error.message), &json!(12)));
}

#[test]
fn rows_and_params_are_marked() {
    let world = World::new();
    let rule = world.filter(json!({ "kind": "Add" })).unwrap()["rules"][0]["id"].clone();
    let edit = json!({ "kind": "Edit", "rule": rule, "params": "Equip.*", "rows": "id 200" });
    world.filter(edit).unwrap();
    let doc = world.doc("EquipParamAccessory");
    let row = |index| world.row("EquipParamAccessory", index);
    let marks = || {
        let rows: Vec<_> = (0..10).map(row).chain([u32::MAX]).collect();
        let params: Vec<_> = ["GrassTypeParam", "EquipParamAccessory"].map(|param| world.doc(param)).into();
        world.call("param/filter/marks", json!({ "param": doc, "rows": rows, "params": params })).unwrap()
    };
    let mark = |index, filter: bool, others: Json| json!({ "row": row(index), "filter": filter, "others": others });
    let round = || world.panel()["round"].clone();
    let expected = json!({ "round": round(), "rows": [mark(2, true, Json::Null)], "params": [doc] });
    assert_eq!(marks(), expected);
    world.task("param/compare/load", json!({ "guid": "other" })).unwrap();
    let rows = json!([
        // By ID, as in C#: the other has another price for the first row with this ID
        mark(1, false, json!("Conflict")),
        mark(0, false, json!("Changed")),
        mark(2, true, json!("Conflict")),
        mark(5, false, json!("Changed")),
        mark(6, false, json!("Changed")),
        mark(7, false, json!("Conflict")),
        mark(8, false, json!("Conflict")),
    ]);
    let mut ours = marks();
    let sort = |rows: &mut Json| rows.as_array_mut().unwrap().sort_by_key(|row| row["row"].as_u64());
    let mut rows = rows;
    sort(&mut rows);
    sort(&mut ours["rows"]);
    assert_eq!(ours["rows"], rows);
    let nothing = json!({ "round": round(), "rows": [], "params": [] });
    assert_eq!(world.call("param/filter/marks", json!({})).unwrap(), nothing);
}

/// A conflict is a row that both changed, and not in the same way. A row that the project added can be one, too.
#[test]
fn the_same_change_is_no_conflict() {
    let world = World::new();
    let conflicts = || {
        let rows: Vec<_> = (0..10).map(|index| world.row("EquipParamAccessory", index)).collect();
        let args = json!({ "param": world.doc("EquipParamAccessory"), "rows": rows });
        let marks = world.call("param/filter/marks", args).unwrap()["rows"].as_array().unwrap().clone();
        let is_conflict = |mark: &&Json| mark["others"] == "Conflict";
        marks.iter().filter(is_conflict).map(|mark| mark["row"].clone()).collect::<Vec<_>>()
    };
    // The project itself, as it was saved
    world.task("param/compare/load", json!({ "guid": "twin" })).unwrap();
    assert_eq!(conflicts(), [0; 0]);
    let added = world.row("EquipParamAccessory", 4);
    assert_eq!(world.banks(|banks| banks.status(added)), VanillaStatus::Added);
    world.set("EquipParamAccessory", 4, "sellValue", "7");
    assert_eq!(conflicts(), [added]);
}

#[test]
fn matches_are_listed_by_param() {
    let world = World::new();
    assert!(world.list("param/filter/results", json!({})).1.is_empty());
    world.filter(json!({ "kind": "Add" })).unwrap();
    let doc = world.doc("EquipParamAccessory");
    let (list, rows) = world.list("param/filter/results", json!({ "open": [doc] }));
    let shown: Vec<_> = rows.iter().map(|row| (cells(row), row["depth"].clone(), row["open"].clone())).collect();
    let texts: Vec<_> = shown.iter().map(|(text, ..)| text.as_str()).collect();
    // By ID
    let below = ["100|Sword of Night", "200|", "300|[Boss] Key 鍵", "400|", "1000|Twice", "1010|"];
    assert_eq!(texts[..2], ["EquipMtrlSetParam|3", "EquipParamAccessory|6"]);
    assert_eq!(texts[2..8], below);
    assert_eq!(texts[8..], ["GrassTypeParam|2", "SpEffectSetParam|1"]);
    assert_eq!((&shown[1].1, &shown[1].2), (&json!(0), &json!(true)));
    // A click on a param shows it, so it isn't a heading
    assert_ne!(rows[0]["heading"], true);
    assert_eq!((&shown[2].1, &shown[2].2), (&json!(1), &Json::Null));

    let click = |id: &Json| {
        let args = json!({ "list": list, "rows": { "kind": "One", "id": id }, "mode": "Replace" });
        world.call("list/select", args).unwrap();
        let read = |project: &Project| {
            let view = project.parts.get::<ParamViews>()?.get(0)?;
            Ok((view.param().map(|doc| doc.0), view.active_row()))
        };
        world.host.read_project(world.id, read).unwrap()
    };
    assert_eq!(click(&rows[6]["id"]), (Some(doc), Some(world.row("EquipParamAccessory", 7))));
    assert_eq!(click(&rows[0]["id"]), (Some(world.doc("EquipMtrlSetParam")), None));
    assert_eq!(click(&rows[1]["id"]), (Some(doc), Some(world.row("EquipParamAccessory", 7))));
    let docs = world.call("list/refresh", json!({ "list": list })).unwrap()["docs"].clone();
    assert_eq!(docs.as_array().unwrap().len(), 4);

    // The page makes the list anew after a change of the rules or of the other projects, not after one of the rows
    let round = || world.panel()["round"].as_u64().unwrap();
    let first = round();
    world.set("EquipParamAccessory", 0, "sellValue", "300");
    assert_eq!(round(), first);
    world.filter(json!({ "kind": "Mode", "mode": "All" })).unwrap();
    assert_eq!(round(), first + 1);
    world.task("param/compare/load", json!({ "guid": "other" })).unwrap();
    assert_eq!(round(), first + 2);
}

// ---- Comparison ----

#[test]
fn other_projects_can_be_loaded() {
    let world = World::new();
    let projects = world.call("param/compare/projects", Json::Null).unwrap();
    let guids: Vec<_> = projects["available"].as_array().unwrap().iter().map(|other| other["guid"].clone()).collect();
    // Not itself, and not one of another game
    assert_eq!(guids, ["other", "twin", "gone"]);
    assert_eq!((&projects["version"], &projects["loaded"]), (&json!("1.16.0.1000"), &json!([])));

    world.changes();
    let projects = world.task("param/compare/load", json!({ "guid": "other" })).unwrap();
    assert_eq!(projects["loaded"], json!([{ "name": "other", "guid": "other", "version": "1.16.0.1000" }]));
    assert!(world.changes().contains(&event::ViewChange::Filter));
    let accessory = world.searched_in("auxprop other weight 0.25", |param| param == "EquipParamAccessory");
    assert_eq!(accessory["EquipParamAccessory"], [2]);
    // Again, and one with the same name
    world.task("param/compare/load", json!({ "guid": "other" })).unwrap();
    let projects = world.task("param/compare/load", json!({ "guid": "twin" })).unwrap();
    let names: Vec<_> = projects["loaded"].as_array().unwrap().iter().map(|other| other["name"].clone()).collect();
    assert_eq!(names, ["other", "other (2)"]);
    assert_eq!(projects["available"][1]["loaded"], true);

    let error = world.task("param/compare/load", json!({ "guid": "gone" })).unwrap_err();
    assert!(error.message.starts_with("Failed to set up the auxiliary param bank for gone. "), "{}", error.message);
    for guid in ["own", "sekiro", "nobody"] {
        let error = world.task("param/compare/load", json!({ "guid": guid })).unwrap_err();
        assert_eq!(error.message, "There is no such project of this game any more.");
    }
    world.call("param/compare/unload", json!({ "name": "other" })).unwrap();
    let projects = world.call("param/compare/projects", Json::Null).unwrap();
    assert_eq!(projects["loaded"], json!([{ "name": "other (2)", "guid": "twin", "version": "1.16.0.1000" }]));
    assert_eq!(projects["available"][0]["loaded"], false);
    world.call("param/compare/unload", json!({ "name": null })).unwrap();
    assert_eq!(world.call("param/compare/projects", Json::Null).unwrap()["loaded"], json!([]));
}

/// Once the params are there everybody has to hear of them, and a cancel is too late.
#[test]
fn a_cancelled_load_leaves_nothing_half_done() {
    let world = World::new();
    let cancel = |task| world.host.shared.tasks().cancel(task).unwrap();
    for _ in 0..2 {
        world.changes();
        let task = world.start("param/compare/load", json!({ "guid": "other" })).unwrap();
        until(|| world.banks(|banks| !banks.others.is_empty()));
        cancel(task);
        let projects = world.wait(task).unwrap();
        assert_eq!(projects["loaded"], json!([{ "name": "other", "guid": "other", "version": "1.16.0.1000" }]));
        assert_eq!(projects["available"][0]["loaded"], true);
        assert!(world.changes().contains(&event::ViewChange::Filter));
        world.call("param/compare/unload", json!({})).unwrap();
    }
    // Before that nothing is loaded, and the name is free
    let task = world.start("param/compare/load", json!({ "guid": "other" })).unwrap();
    cancel(task);
    if let Err(error) = world.wait(task) {
        assert_eq!((error.code, world.loaded()), (ErrorCode::Cancelled, Vec::new()));
        world.task("param/compare/load", json!({ "guid": "twin" })).unwrap();
        assert_eq!(world.loaded(), [("other".to_owned(), "twin".to_owned())]);
    }
}

/// They have the same name, so one could take the place of the other.
#[test]
fn projects_can_be_loaded_at_once() {
    let world = World::new();
    let load = json!({ "guid": "twin" });
    for (command, args) in [("param/compare/load", load), ("param/report/make", json!({ "against": "twin" }))] {
        for _ in 0..2 {
            let first = world.start("param/compare/load", json!({ "guid": "other" })).unwrap();
            let second = world.start(command, args.clone()).unwrap();
            world.wait(first).unwrap();
            world.wait(second).unwrap();
            let mut loaded = world.loaded();
            loaded.sort();
            let names: Vec<_> = loaded.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(names, ["other", "other (2)"]);
            loaded.sort_by(|a, b| a.1.cmp(&b.1));
            let guids: Vec<_> = loaded.iter().map(|(_, guid)| guid.as_str()).collect();
            assert_eq!(guids, ["other", "twin"]);
            world.call("param/compare/unload", json!({})).unwrap();
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Report {
    against: String,
    targets: Vec<String>,
    own_names: bool,
    text: String,
}

#[test]
fn reports_what_csharp_reports() {
    let world = World::new();
    let copied = || {
        world.task("param/report/copy", Json::Null).unwrap();
        world.host.shared.service::<dyn Platform>().unwrap().read_clipboard().unwrap()
    };
    assert_eq!(world.task("param/report/copy", Json::Null).unwrap_err().message, "There is no report yet.");
    assert_eq!(world.call("param/report/state", Json::Null).unwrap(), Json::Null);
    let names = || {
        world.banks(|banks| {
            let doc = banks.primary.get("EquipParamAccessory").unwrap();
            (doc.changes(), doc.param().rows().iter().map(|row| row.name.clone()).collect::<Vec<_>>())
        })
    };
    let before = names();
    for case in fixture::<Vec<Report>>("reports.json") {
        // Loaded only now, by the first report that needs it
        let against = Some(&case.against).filter(|against| *against != "Vanilla");
        let args = json!({ "against": against, "importOwnNames": case.own_names, "targets": case.targets });
        let state = world.task("param/report/make", args).unwrap();
        assert_eq!(copied(), case.text.replace('\n', NEWLINE), "{case:?}");
        let lines: Vec<_> = world.list("param/report", json!({ "run": state["run"] })).1.iter().map(cells).collect();
        assert_eq!(lines, case.text.lines().collect::<Vec<_>>());
        assert_eq!((&state["lines"], &state["against"]), (&json!(lines.len()), &json!(case.against)));
        assert_eq!(world.call("param/report/state", Json::Null).unwrap(), state);
        assert!(state["warnings"].as_array().unwrap().is_empty());
        if case.targets == ["GrassTypeParam", "Nothing"] {
            assert_eq!((&state["params"], &state["different"]), (&json!(1), &json!(1)));
            assert_eq!(state["unknown"], json!(["Nothing"]));
        }
    }
    // The names were only for the report
    assert_eq!(names(), before);
    world.call("param/report/clear", Json::Null).unwrap();
    assert_eq!(world.call("param/report/state", Json::Null).unwrap(), Json::Null);
}

/// The C# ends with an error there.
#[test]
fn a_report_names_the_fields_that_one_version_does_not_have() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Versions {
        old: String,
        new: String,
    }
    let Versions { old, new } = fixture("versions.json");
    let (old, new) = (from_base64(&old), from_base64(&new));
    let report = |own: &[u8], other: &[u8]| {
        let world = World::with(&[("project/regulation.bin", own), ("other/regulation.bin", other)]);
        let state = world.task("param/report/make", json!({ "against": "other" })).unwrap();
        let lines = world.list("param/report", json!({ "run": state["run"] })).1.iter().map(cells).collect::<Vec<_>>();
        // Without the heading
        (state, lines[2..].join("\n"))
    };
    let fields = "disableMount_ThrowingWep, canMountWep_HandToHand, canMountWep_PerfumeBottle, canMountWep_ThrustingShield, \
        canMountWep_ThrowingWeapon, canMountWep_ReverseHandSword, canMountWep_LightGreatsword, canMountWep_GreatKatana, \
        canMountWep_BeastClaw";
    for (own, other, without, change) in [(&new, &old, "other", "2 -> 3"), (&old, &new, "project", "3 -> 2")] {
        let (state, text) = report(own, other);
        // 100 is different only in one of the fields
        let missing = format!("  Not compared, because [{without}] doesn't have these fields: {fields}");
        assert_eq!(text, format!("\n[-- EquipParamGem --]\n{missing}\n\n  200:\n    [sortId]: {change}\n"));
        let warning = "project and other have different versions of some params. Fields that only one of them has \
            aren't compared. The report says which.";
        assert_eq!((&state["different"], &state["warnings"]), (&json!(1), &json!([warning])));
    }
}

#[test]
fn a_report_can_name_rows_as_the_other_side() {
    let world = World::new();
    let lines = |args: Json| {
        let state = world.task("param/report/make", args).unwrap();
        world.list("param/report", json!({ "run": state["run"] })).1.iter().map(cells).collect::<Vec<_>>()
    };
    // 1010 has no name here
    assert!(lines(json!({})).contains(&"  1010:".to_owned()));
    let named = lines(json!({ "importOtherNames": true }));
    assert!(named.contains(&"  1010 Cerulean Amber Medallion:".to_owned()), "{named:?}");
    assert!(named.contains(&"  200:".to_owned()));
    // `Mine` stays with the setting, and is replaced without it
    let own = |world: &World| {
        world.set("EquipParamAccessory", 6, "sortId", "9");
        lines(json!({ "importOwnNames": true, "targets": ["EquipParamAccessory"] }))
    };
    assert!(own(&world).contains(&"  1000 Crimson Amber Medallion:".to_owned()));
    world.settings(|settings| settings.Param_RowNameImport_ReplaceEmptyNamesOnly = true);
    assert!(own(&world).contains(&"  1000 Mine:".to_owned()));
    // A language that isn't there leaves the names as they are, and says so
    world.settings(|settings| settings.ParamEditor_Import_Language = "Elvish".to_owned());
    let state = world.task("param/report/make", json!({ "importOwnNames": true })).unwrap();
    assert_eq!(state["warnings"].as_array().unwrap().len(), 1, "{state}");
    // A project that can't be read is no reason to compare with the game instead
    let error = world.task("param/report/make", json!({ "against": "gone" })).unwrap_err();
    assert!(error.message.contains("gone"), "{}", error.message);
    assert_eq!(world.call("param/report/state", Json::Null).unwrap(), state);
}
