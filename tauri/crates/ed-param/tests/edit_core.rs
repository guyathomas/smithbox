//! `tests/fixtures/edit_core` is made by `parity-app/Generators/ParamEditCore.cs`: a small project of Sekiro, and what the
//! C# actions make of its params.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::assets::ParamAssets;
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::edit_core::*;
use parking_lot::Mutex;
use sb_contract::event::ViewChange;
use sb_contract::*;
use sb_edit::testing::{assert_undo, Reports};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_params::{DetachedRow, Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, ParamEditorSettings, ParamRowCopyBehavior, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

#[test]
fn bindings_are_current() {
    assert_bindings("ed-param/edit_core", ed_param::edit_core::register);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Actions {
    files: BTreeMap<String, String>,
    loaded: BTreeMap<String, Dump>,
    cases: Vec<Case>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Dump {
    rows: Vec<String>,
    data: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    param: String,
    rows: Vec<usize>,
    offset: i32,
    amount: i32,
    references: Vec<String>,
    target: Option<String>,
    replace: bool,
    before: usize,
    after: Dump,
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/edit_core").join(format!("{name}.json"));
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
        self.0.lock().push(event.clone());
    }
}

/// A project in a folder of its own, with its params loaded.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    events: Arc<Events>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new(files: &BTreeMap<String, String>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-edit-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), from_base64(data)).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let descriptor = Descriptor {
            project_type: ProjectType::SDT,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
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
        let world = Self { host, id, folder, events };
        world.load();
        world
    }

    fn sekiro() -> Self {
        Self::new(&fixture::<Actions>("actions").files)
    }

    fn load(&self) {
        ParamEditor.load(&TaskContext::detached(&self.host, Some(self.id))).unwrap();
    }

    fn call<T: DeserializeOwned>(&self, name: &str, args: serde_json::Value) -> Result<T> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// An edit that does something.
    fn run(&self, name: &str, args: serde_json::Value) {
        let changes: serde_json::Value = self.call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!changes.is_null(), "{name} did nothing");
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn set(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    fn doc(&self, param: &str) -> DocId {
        self.read(|_, banks| banks.primary.get(param).unwrap().id)
    }

    fn rows(&self, param: &str) -> Vec<u32> {
        self.read(|_, banks| banks.primary.get(param).unwrap().rows().to_vec())
    }

    fn dump(&self, param: &str) -> Dump {
        self.read(|_, banks| dump(banks.primary.get(param).unwrap().param()))
    }

    fn view<R>(&self, view: u32, read: impl FnOnce(&ParamView) -> R) -> R {
        self.read(|project, _| read(project.parts.get::<ParamViews>().unwrap().get(view).unwrap()))
    }

    fn select(&self, param: &str, rows: &[usize]) -> Vec<u32> {
        let doc = self.doc(param);
        self.call::<()>("param/view/select-param", json!({ "view": 0, "param": doc })).unwrap();
        let all = self.rows(param);
        let rows: Vec<_> = rows.iter().map(|row| all[*row]).collect();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": null });
        self.call::<()>("param/view/select-rows", args).unwrap();
        rows
    }

    fn undo(&self) -> bool {
        self.edit(|project| project.undo(HISTORY)).unwrap().is_some()
    }

    fn events(&self) -> Vec<Event> {
        std::mem::take(&mut self.events.0.lock())
    }
}

fn hash(data: &[u8]) -> String {
    let start = 0xcbf2_9ce4_8422_2325_u64;
    let hash = data.iter().fold(start, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

/// Rows without a name are the same as those with an empty one: not all files can tell.
fn dump(param: &Param) -> Dump {
    let rows = param.rows().iter().map(|row| format!("{}:{}", row.id, row.name.as_deref().unwrap_or_default()));
    let data = (0..param.rows().len()).map(|row| hash(param.row_data(row).unwrap()));
    Dump { rows: rows.collect(), data: data.collect() }
}

/// All of the params as they would be saved, the ids of the rows, and what the view has selected.
type Snapshot = (Vec<(String, String, Vec<u32>)>, Vec<Option<(Option<u32>, Vec<u32>)>>);

fn snapshot(project: &Project) -> Snapshot {
    let banks = project.parts.get::<ParamBanks>().unwrap();
    let docs = banks.primary.docs();
    let docs = docs.map(|doc| (doc.name.clone(), hash(&doc.param().to_bytes().unwrap()), doc.rows().to_vec()));
    let views = project.parts.get::<ParamViews>().unwrap();
    let selected = views.open_views().map(|(_, view)| {
        let mut rows = view.rows().to_vec();
        rows.sort_unstable();
        Some((view.active_row(), rows))
    });
    (docs.collect(), selected.collect())
}

fn undo_and_redo(world: &World, action: impl Action + 'static) -> Reports {
    world.edit(|project| Ok(assert_undo(project, HISTORY, Box::new(action), snapshot))).unwrap()
}

fn case(world: &World, case: &Case) {
    let name = format!("{case:?}").split(", after").next().unwrap().to_owned();
    let rows = world.select(&case.param, &case.rows);
    let selected = json!({ "view": 0, "rows": null });
    world.set(|settings| {
        settings.Param_Toolbar_Duplicate_Offset = case.offset;
        settings.Param_Toolbar_Duplicate_Amount = case.amount;
        let has = |kind: &str| case.references.iter().any(|reference| reference == kind);
        settings.Param_Toolbar_Duplicate_AffectAttackField = has("Attack");
        settings.Param_Toolbar_Duplicate_AffectBulletField = has("Bullet");
        settings.Param_Toolbar_Duplicate_AffectBehaviorField = has("Behavior");
        settings.Param_Toolbar_Duplicate_AffectSpEffectField = has("SpEffect");
        settings.Param_Toolbar_Duplicate_AffectSourceField = has("Source");
        settings.Param_Toolbar_CommutativeDuplicate_Offset = case.offset;
        settings.Param_Toolbar_CommutativeDuplicate_ReplaceExistingRows = case.replace;
    });
    let paste = |place: serde_json::Value| {
        world.call::<serde_json::Value>("param/row/copy", selected.clone()).unwrap();
        world.select(&case.param, &[case.before]);
        world.call("param/row/paste", json!({ "view": 0, "place": place, "select": false }))
    };
    let doc = world.doc(&case.param);
    let _: serde_json::Value = match case.kind.as_str() {
        "Duplicate" => world.call("param/row/duplicate", selected),
        "DuplicateTo" => {
            let target = world.doc(case.target.as_deref().unwrap());
            world.call("param/row/duplicate-to", json!({ "view": 0, "rows": null, "target": target }))
        }
        "Delete" => world.call("param/row/delete", selected),
        "ResetRows" => world.call("param/row/reset", selected),
        "Paste" => paste(json!({ "kind": "Offset", "offset": case.offset.to_string() })),
        "PasteAfter" => paste(json!({ "kind": "AfterSelection" })),
        "Move" => {
            let all = world.rows(&case.param);
            let (target, after) = match all.get(case.before) {
                Some(row) => (*row, false),
                None => (*all.last().unwrap(), true),
            };
            world.call("param/row/move", json!({ "view": 0, "rows": rows, "target": target, "after": after }))
        }
        "Sort" => world.call("param/row/sort", json!({ "view": 0 })),
        "ResetParam" => world.call("param/reset", json!({ "param": doc })),
        kind => panic!("{kind}"),
    }
    .unwrap_or_else(|error| panic!("{name}: {error}"));

    let mut expected = case.after.clone();
    for row in &mut expected.rows {
        // C# gives the copy of a row without a name the name "_1"
        if row.ends_with(":_1") || row.ends_with(":-") {
            row.truncate(row.rfind(':').unwrap() + 1);
        }
    }
    assert_eq!(world.dump(case.target.as_ref().unwrap_or(&case.param)), expected, "{name}");
}

#[test]
fn actions_do_what_csharp_does() {
    let actions: Actions = fixture("actions");
    let world = World::new(&actions.files);
    let start = world.read(|project, _| snapshot(project).0);
    for (name, loaded) in &actions.loaded {
        assert_eq!(world.dump(name), *loaded, "{name}");
    }
    assert!(actions.cases.len() > 300);
    for one in &actions.cases {
        case(&world, one);
        while world.undo() {}
        assert!(world.read(|project, _| snapshot(project).0) == start, "{one:?} wasn't undone");
        assert!(world.read(|project, _| project.documents().unsaved("param").next().is_none()));
    }
}

#[test]
fn every_action_can_be_undone() {
    let world = World::sekiro();
    let name = "AtkParam_Npc";
    let doc = world.doc(name);
    let rows = world.select(name, &[5, 2, 3]);
    let words = world.host.shared.get::<Localization>();

    // Every kind of field, in two params and all at once
    let set = world.read(|project, banks| {
        let mut edits = Vec::new();
        for name in ["AtkParam_Npc", "Bullet"] {
            let doc = banks.primary.get(name).unwrap();
            edits.push(FieldEdit { row: doc.row_uid(1), field: ParamField::Id, value: Value::I32(-4) });
            edits
                .push(FieldEdit { row: doc.row_uid(5), field: ParamField::Name, value: Value::Text("名".to_owned()) });
            for column in doc.param().columns() {
                let field = ParamField::Column(*column);
                let value = field_value(doc, doc.row_uid(2), &field).unwrap();
                let text = if matches!(value, Value::Bytes(_)) { value.to_string() } else { "1".to_owned() };
                let value = parse_field(&field, &text, InputRules::default(), &words).unwrap();
                edits.push(FieldEdit { row: doc.row_uid(2), field, value });
            }
        }
        SetFields::new(project, edits).unwrap().unwrap()
    });
    let reports = undo_and_redo(&world, set);
    assert_eq!(reports.applied.docs.len(), 2);

    let order = world.read(|project, banks| ReorderRows::sorted(project, banks.primary.get(name).unwrap()).unwrap());
    undo_and_redo(&world, order);

    // Taken and free IDs, selected afterwards
    let copies = |world: &World| {
        world.read(|_, banks| {
            let param = banks.primary.get(name).unwrap().param();
            let copy = |row: &usize| param.copy_row(*row).unwrap();
            let mut copies: Vec<_> = [0, 1, 1, 8].iter().map(copy).collect();
            copies[3].id = 7;
            copies
        })
    };
    for place in [Place::At(3), Place::ById(IfTaken::Next(2)), Place::ById(IfTaken::Replace), Place::InGroup] {
        world.select(name, &[4, 6]);
        let insert = InsertRows::new(doc, copies(&world), place, NewNames::Suffix).selected_in(0);
        let reports = undo_and_redo(&world, insert);
        let new = reports.applied.reveal.unwrap().objects;
        assert_eq!(world.view(0, |view| (view.active_row(), view.rows().to_vec())), (Some(new[0]), new), "{place:?}");
        assert_eq!(world.read(|project, _| project.steps(HISTORY).undo[0].name.clone()), "Add Rows");
    }

    let reset = world.read(|project, banks| {
        let doc = banks.primary.get(name).unwrap();
        reset_rows(project, doc, doc.rows()).unwrap().unwrap()
    });
    undo_and_redo(&world, reset);

    // The one behind them is selected, and after an undo they are
    world.select(name, &[1]);
    let selected = rows.clone();
    world
        .call::<()>("param/view/select-rows", json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows[1] }))
        .unwrap();
    let delete = world.read(|project, _| DeleteRows::new(project, doc, selected, Some(0)));
    undo_and_redo(&world, delete);
    assert_eq!(world.view(0, |view| view.rows().len()), 1);

    // A view that has an added row selected loses it
    let reset =
        world.read(|project, banks| ResetToVanilla::new(project, banks.primary.get(name).unwrap()).unwrap().unwrap());
    let counts = reset.counts();
    assert!(counts.changed > 0 && counts.removed > 0 && counts.restored > 0, "{counts:?}");
    // Its undo doesn't select the rows again, as in C#
    world
        .call::<()>("param/view/select-rows", json!({ "view": 0, "rows": [], "mode": "Replace", "active": null }))
        .unwrap();
    undo_and_redo(&world, reset);
    let vanilla = world.read(|_, banks| banks.vanilla.get(name).unwrap().param().rows().len());
    assert_eq!(world.rows(name).len(), vanilla);
    assert!(
        world.read(|project, banks| ResetToVanilla::new(project, banks.primary.get(name).unwrap()).unwrap().is_none())
    );

    while world.undo() {}
    assert_eq!(world.dump(name), fixture::<Actions>("actions").loaded[name]);
}

#[test]
fn what_cannot_be_done_changes_nothing() {
    let world = World::sekiro();
    let start = world.read(|project, _| snapshot(project));
    let (doc, rows) = (world.doc("BehaviorParam"), world.rows("BehaviorParam"));
    let row = |id: i32, size: usize| DetachedRow { id, name: None, data: vec![0; size] };
    let size = world.read(|_, banks| banks.doc(doc).unwrap().param().row_size().unwrap() as usize);

    let insert = |rows: Vec<DetachedRow>| {
        let action = InsertRows::new(doc, rows, Place::ById(IfTaken::Next(1)), NewNames::Keep);
        world.edit(|project| project.execute(HISTORY, Box::new(action)).map(drop)).unwrap_err().code
    };
    assert_eq!(insert(vec![row(1, size), row(1, size + 1)]), ErrorCode::Invalid);
    assert_eq!(insert(vec![row(i32::MAX, size), row(i32::MAX, size)]), ErrorCode::Invalid);
    assert_eq!(insert((0..65530).map(|id| row(id, size)).collect()), ErrorCode::Refused);

    // One edit of several is wrong
    let vanilla = world.read(|_, banks| banks.vanilla.get("BehaviorParam").unwrap().row_uid(0));
    let id = |row: u32, value: Value| FieldEdit { row, field: ParamField::Id, value };
    for wrong in [id(u32::MAX, Value::I32(1)), id(vanilla, Value::I32(1)), id(rows[1], Value::Text("1".to_owned()))] {
        let edits = vec![id(rows[0], Value::I32(5)), wrong.clone()];
        let result = world.read(|project, _| SetFields::new(project, edits).map(|_| ()));
        assert!(result.is_err(), "{wrong:?}");
    }
    // One of the rows goes away between making the action and doing it
    let set = world.read(|project, _| {
        SetFields::new(project, vec![id(rows[0], Value::I32(5)), id(rows[1], Value::I32(5))]).unwrap().unwrap()
    });
    world.run("param/row/delete", json!({ "view": 0, "rows": [rows[1]] }));
    assert!(world.edit(|project| project.execute(HISTORY, Box::new(set)).map(drop)).is_err());
    assert!(world.undo());

    // Nothing to do isn't an error, and no step
    for (name, args) in [
        ("param/row/delete", json!({ "view": 0, "rows": null })),
        ("param/row/delete", json!({ "view": 0, "rows": [] })),
        ("param/row/rename", json!({ "view": 0, "rows": [rows[0]], "name": "BehaviorParam 500 0" })),
        ("param/row/move", json!({ "view": 0, "rows": [rows[1], rows[0]], "target": rows[2], "after": false })),
        ("param/row/sort", json!({ "view": 0 })),
    ] {
        assert!(world.call::<Option<serde_json::Value>>(name, args).unwrap().is_none(), "{name}");
    }
    let code = |name: &str, args| world.call::<serde_json::Value>(name, args).unwrap_err().code;
    assert_eq!(code("param/row/delete", json!({ "view": 0, "rows": [u32::MAX] })), ErrorCode::NotFound);
    assert_eq!(code("param/row/set-id", json!({ "view": 0, "rows": [rows[0]], "id": "1x" })), ErrorCode::Invalid);
    let other = world.rows("Bullet")[0];
    assert_eq!(code("param/row/delete", json!({ "view": 0, "rows": [rows[0], other] })), ErrorCode::Invalid);
    assert_eq!(code("param/row/reset", json!({ "view": 0, "rows": [vanilla] })), ErrorCode::NotFound);

    assert!(world.read(|project, _| snapshot(project)) == start);
    assert!(!world.undo());
}

#[test]
fn a_deleted_row_comes_back_as_itself() {
    let world = World::sekiro();
    let row = world.select("Bullet", &[4])[0];
    world.run("param/row/rename", json!({ "view": 0, "rows": null, "name": "first" }));
    world.run("param/row/delete", json!({ "view": 0, "rows": null }));
    assert_eq!(world.view(0, ParamView::active_row), Some(world.rows("Bullet")[4]));
    assert!(world.undo());
    assert_eq!(world.view(0, ParamView::active_row), Some(row));
    // So a step from before the deletion still finds it
    assert!(world.undo());
    assert_eq!(world.dump("Bullet").rows[4], "101:Bullet 101 0");
}

#[test]
fn editing_an_id_and_name_has_one_undo_step() {
    let world = World::sekiro();
    let rows = world.select("Bullet", &[3, 4]);
    let old = world.dump("Bullet").rows;
    let rename = |id: &str| json!({ "view": 0, "rows": rows, "name": "new", "id": id });
    assert!(world.call::<serde_json::Value>("param/row/rename", rename("invalid")).is_err());
    assert_eq!(world.dump("Bullet").rows, old);
    world.run("param/row/rename", rename("77"));
    assert_eq!(world.dump("Bullet").rows[3..5], ["77:new", "77:new"]);
    assert!(world.undo());
    assert_eq!(world.dump("Bullet").rows, old);
    assert!(!world.undo());
}

#[test]
fn an_edit_reaches_the_row_it_was_begun_for() {
    let world = World::sekiro();
    let row = world.select("Bullet", &[4])[0];
    // The user types, then clicks another row or param; the text is committed after that
    world.select("BehaviorParam", &[0]);
    world.run("param/row/set-id", json!({ "view": 0, "rows": [row], "id": " f77 " }));
    assert_eq!(world.dump("Bullet").rows[4], "77:Bullet 101 0");
    assert_eq!(world.view(0, ParamView::param), Some(world.doc("BehaviorParam")));
}

#[test]
fn a_new_row_has_the_default_values() {
    let world = World::sekiro();
    world.select("BehaviorParam", &[1]);
    world.run("param/row/add", json!({ "view": 0, "id": null }));
    assert_eq!(world.dump("BehaviorParam").rows[4..6], ["101:BehaviorParam 101 0", "102:"]);
    world.run("param/row/add", json!({ "view": 0, "id": "250" }));
    world.read(|project, banks| {
        let doc = banks.primary.get("BehaviorParam").unwrap();
        let row = project.parts.get::<ParamViews>().unwrap().get(0).unwrap().active_row().unwrap();
        assert_eq!(doc.param().rows()[doc.index(row).unwrap()].id, 250);
        let value = |name| field_value(doc, row, &ParamField::of(doc.param(), name).unwrap()).unwrap().to_string();
        assert_eq!((value("refId"), value("stamina"), value("Name")), ("-1".to_owned(), "0".to_owned(), String::new()));
    });
}

#[test]
fn views_and_back() {
    let world = World::sekiro();
    let events = |change: ViewChange| {
        let found = world.events().into_iter();
        found.filter(|event| matches!(event, Event::ViewChanged(event) if event.change == change)).count()
    };
    let state = |view: u32| world.call::<serde_json::Value>("param/view/state", json!({ "view": view })).unwrap();
    let back = || world.call::<()>("param/view/back", json!({ "view": 0 })).unwrap();

    let first = world.select("Bullet", &[2]);
    assert_eq!(events(ViewChange::Active), 2, "loaded and selected");
    let second = world.select("BehaviorParam", &[3, 5, 1]);
    assert_eq!(state(0)["activeRow"], json!(second[0]));
    assert_eq!(state(0)["selectedCount"], json!(3));
    assert_eq!(world.view(0, |view| view.rows().to_vec()), second);

    // The other param kept its row
    world.select("AtkParam_Npc", &[0]);
    assert_eq!(state(0)["canGoBack"], json!(true));
    back();
    assert_eq!(state(0)["paramName"], json!("BehaviorParam"));
    assert_eq!(state(0)["activeRow"], json!(second[0]));
    back();
    assert_eq!(state(0)["paramName"], json!("Bullet"));
    assert_eq!(state(0)["activeRow"], json!(first[0]));

    // Toggling and adding leave the active row
    let rows = world.rows("Bullet");
    let select = |mode: &str, picked: &[u32]| {
        world.call::<()>("param/view/select-rows", json!({ "view": 0, "rows": picked, "mode": mode, "active": null }))
    };
    select("Add", &[rows[3], rows[4]]).unwrap();
    select("Toggle", &[rows[4], rows[5]]).unwrap();
    assert_eq!(
        world.view(0, |view| (view.active_row(), view.rows().to_vec())),
        (Some(rows[2]), vec![rows[2], rows[3], rows[5]])
    );
    assert_eq!(select("Replace", &[u32::MAX]).unwrap_err().code, ErrorCode::NotFound);

    // A second view, and a delete that both have selected
    let view: u32 = world.call("param/view/open", json!(null)).unwrap();
    assert_eq!(view, 1);
    world.call::<()>("param/view/select-param", json!({ "view": 1, "param": world.doc("Bullet") })).unwrap();
    world
        .call::<()>(
            "param/view/select-rows",
            json!({ "view": 1, "rows": [rows[3]], "mode": "Replace", "active": null }),
        )
        .unwrap();
    world.run("param/row/delete", json!({ "view": 0, "rows": [rows[3]] }));
    assert_eq!(world.view(1, |view| (view.active_row(), view.rows().len())), (None, 0));
    // Several views have one history
    assert!(world.undo());

    let views: serde_json::Value = world.call("param/views", json!(null)).unwrap();
    assert_eq!(views[1], json!({ "view": 1, "active": true, "shown": "Bullet" }));
    world.call::<()>("param/view/close", json!({ "view": 0 })).unwrap();
    assert_eq!(world.call::<()>("param/view/close", json!({ "view": 1 })).unwrap_err().code, ErrorCode::Refused);
    // The number is free for the next one
    assert_eq!(world.call::<u32>("param/view/open", json!(null)).unwrap(), 0);
}

#[test]
fn views_without_params_that_are_gone() {
    let world = World::sekiro();
    let bullet = world.doc("Bullet");
    let attacks = world.doc("AtkParam_Npc");
    let bullets = world.select("Bullet", &[2]);
    world.select("BehaviorParam", &[1]);
    world.select("AtkParam_Npc", &[0]);
    let gone = [world.doc("BehaviorParam")];
    let other: u32 = world.call("param/view/open", json!(null)).unwrap();
    world.call::<()>("param/view/select-param", json!({ "view": other, "param": gone[0] })).unwrap();
    let third: u32 = world.call("param/view/open", json!(null)).unwrap();
    world.call::<()>("param/view/select-param", json!({ "view": third, "param": bullet })).unwrap();
    world.events();

    world
        .edit(|project| {
            ParamViews::forget(project, &gone);
            Ok(())
        })
        .unwrap();
    let told = world.events().into_iter().map(|event| match event {
        Event::ViewChanged(event) => (event.view, event.change),
        event => panic!("{event:?}"),
    });
    assert_eq!(told.collect::<Vec<_>>(), [(0, ViewChange::Active), (other, ViewChange::Active)]);
    // The first view goes on where it was, and Back passes over the param
    let shown = || world.view(0, |view| (view.param(), view.active_row()));
    assert_eq!(shown().0, Some(attacks));
    world.call::<()>("param/view/back", json!({ "view": 0 })).unwrap();
    assert_eq!(shown(), (Some(bullet), Some(bullets[0])));
    assert_eq!(world.view(other, |view| (view.param(), view.can_go_back())), (None, false));
    assert_eq!(world.view(third, |view| view.param()), Some(bullet));
}

/// Back must do something each time.
#[test]
fn back_after_a_param_between_two_others_is_gone() {
    let world = World::sekiro();
    let (bullet, gone) = (world.doc("Bullet"), world.doc("BehaviorParam"));
    let select = |param: DocId| {
        world.call::<()>("param/view/select-param", json!({ "view": 0, "param": param })).unwrap();
    };
    let forget = || {
        let forget = |project: &mut Project| {
            ParamViews::forget(project, &[gone]);
            Ok(())
        };
        world.edit(forget).unwrap();
    };
    let state = || world.view(0, |view| (view.param(), view.rows().to_vec(), view.can_go_back()));
    let back = || {
        world.call::<()>("param/view/back", json!({ "view": 0 })).unwrap();
        state()
    };
    let rows = world.select("Bullet", &[2, 3]);
    world.select("BehaviorParam", &[1]);
    select(bullet);
    forget();
    assert_eq!(state(), (Some(bullet), rows.clone(), true));
    assert_eq!(back(), (Some(bullet), Vec::new(), false));

    world.select("Bullet", &[2]);
    world.select("BehaviorParam", &[1]);
    select(bullet);
    let attacks = world.doc("AtkParam_Npc");
    select(attacks);
    forget();
    assert_eq!(back(), (Some(bullet), vec![rows[0]], true));
    assert_eq!(back(), (Some(bullet), Vec::new(), false));
}

#[test]
fn views_stay_when_the_params_are_read_again() {
    let world = World::sekiro();
    world.select("Bullet", &[2]);
    world.call::<()>("param/view/search", json!({ "view": 0, "rows": "id 100", "fields": null })).unwrap();
    world.call::<serde_json::Value>("param/row/copy", json!({ "view": 0, "rows": null })).unwrap();
    world.load();
    assert_eq!(world.view(0, |view| view.param()), Some(world.doc("Bullet")));
    assert_eq!(world.view(0, |view| (view.active_row(), view.row_search().to_owned())), (None, "id 100".to_owned()));
    assert_eq!(world.call::<Option<ClipboardAnswer>>("param/clipboard", json!(null)).unwrap(), None);
    world.edit(ed_param::bank::unload).unwrap();
    assert!(world.call::<serde_json::Value>("param/views", json!(null)).is_err());
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClipboardAnswer {
    name: String,
    count: usize,
    min_id: i32,
    max_id: i32,
}

#[test]
fn the_clipboard() {
    let world = World::sekiro();
    let all = json!({ "view": 0, "rows": null });
    let paste = |place| {
        world.call::<serde_json::Value>("param/row/paste", json!({ "view": 0, "place": place, "select": true }))
    };
    let by = |offset: &str| json!({ "kind": "Offset", "offset": offset });
    assert_eq!(paste(by("0")).unwrap_err().code, ErrorCode::Refused);

    world.select("Bullet", &[5, 0, 4]);
    let text = |behavior| {
        world.set(|settings| settings.Param_RowCopyBehavior = behavior);
        world.call::<serde_json::Value>("param/row/copy", all.clone()).unwrap()["text"].as_str().unwrap().to_owned()
    };
    assert_eq!(text(ParamRowCopyBehavior::ID), "500\n101\n200");
    assert_eq!(text(ParamRowCopyBehavior::ID_Name), "500;Bullet 500 0\n101;Bullet 101 0\n200;");
    let info: ClipboardAnswer = world.call("param/clipboard", json!(null)).unwrap();
    assert_eq!(info, ClipboardAnswer { name: "Bullet".to_owned(), count: 3, min_id: 101, max_id: 500 });

    for (offset, code) in [("", ErrorCode::Invalid), ("1x", ErrorCode::Invalid), ("2147483600", ErrorCode::Invalid)] {
        assert_eq!(paste(by(offset)).unwrap_err().code, code, "{offset}");
    }
    world.select("Bullet", &[]);
    assert_eq!(paste(json!({ "kind": "AfterSelection" })).unwrap_err().code, ErrorCode::Refused);

    // They are selected, and after an undo what was before
    let before = world.select("Bullet", &[1, 2]);
    paste(by(" +1000 ")).unwrap();
    let selected = world.view(0, |view| view.rows().to_vec());
    let ids = |rows: &[u32]| {
        world.read(|_, banks| {
            rows.iter()
                .map(|row| banks.find(*row).map(|(doc, i)| doc.param().rows()[i].id).unwrap())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(ids(&selected), [1500, 1101, 1200]);
    assert!(world.undo());
    assert_eq!(world.view(0, |view| (view.active_row(), view.rows().to_vec())), (Some(before[0]), before));

    world.select("BehaviorParam", &[1]);
    let error = paste(by("0")).unwrap_err();
    assert!(error.message.contains("Bullet") && error.message.contains("BehaviorParam"), "{error}");
}

#[test]
fn links() {
    let world = World::sekiro();
    let go = |link: &str| world.edit(|project| ParamEditor.navigate(project, &link.split('/').collect::<Vec<_>>()));
    let rows = world.rows("Bullet");
    let shown = |view: u32| world.view(view, |view| (view.param(), view.active_row(), view.rows().to_vec()));
    let (bullet, behavior) = (Some(world.doc("Bullet")), Some(world.doc("BehaviorParam")));

    go("select/-1/Bullet/101").unwrap();
    assert_eq!(shown(0), (bullet, Some(rows[4]), vec![rows[4]]));
    go("select/-1/Bullet/300/addOnly").unwrap();
    assert_eq!(shown(0), (bullet, Some(rows[4]), vec![rows[4], rows[6]]));
    // Only the param, or one row after another, or one that isn't there
    go("view/0/BehaviorParam").unwrap();
    assert_eq!(shown(0), (behavior, None, vec![]));
    go("select/new/Bullet/200/refId").unwrap();
    assert_eq!(shown(1), (bullet, Some(rows[5]), vec![rows[5]]));
    assert_eq!(world.read(|project, _| project.parts.get::<ParamViews>().unwrap().active()), 1);
    go("select/0/Bullet/12345").unwrap();
    assert_eq!(shown(0), (bullet, None, vec![]));
    // A view that was closed is the active one
    go("select/7/Bullet/500").unwrap();
    assert_eq!(shown(0), (bullet, Some(rows[0]), vec![rows[0]]));
    go("search/id 1/2").unwrap();
    assert_eq!(world.view(0, |view| view.row_search().to_owned()), "id 1/2");
    go("back").unwrap();
    go("menu/ctrlVPopup").unwrap();
    for window in ["CSVImport", "CSVExport/AllRows", "SingleCSVImport/refId", "SingleCSVExport/Name/2"] {
        go(&format!("menu/massEdit{window}")).unwrap();
    }

    assert_eq!(go("select/new/Nothing/1").unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.read(|project, _| project.parts.get::<ParamViews>().unwrap().open_views().count()), 2);
    for wrong in ["", "select", "select/-1", "nothing", "menu/x", "menu/massEditSingleCSVImport"] {
        assert_eq!(go(wrong).unwrap_err().code, ErrorCode::Unsupported, "{wrong}");
    }
}

#[test]
fn options_of_the_duplicate_menu() {
    let world = World::sekiro();
    world.select("AtkParam_Npc", &[1]);
    let options: serde_json::Value = world.call("param/row/duplicate-options", json!({ "view": 0 })).unwrap();
    assert_eq!(options["targets"], json!([{ "param": world.doc("AtkParam_Pc"), "name": "AtkParam_Pc" }]));
    assert_eq!(options["fields"][0], json!({ "field": "spEffectId0", "kinds": ["SpEffect"] }));
    let bullet = world.doc("Bullet");
    let wrong = json!({ "view": 0, "rows": null, "target": bullet });
    assert_eq!(world.call::<serde_json::Value>("param/row/duplicate-to", wrong).unwrap_err().code, ErrorCode::Invalid);

    world.set(|settings| settings.Param_Toolbar_Duplicate_Amount = i32::MAX);
    let error = world.call::<serde_json::Value>("param/row/duplicate", json!({ "view": 0, "rows": null })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    assert!(error.message.contains("65535"), "{error}");
}

fn behavior() -> ParamDef {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = path.join("../../../src/Smithbox.Data/Assets/PARAM/SDT/Defs/BehaviorParam.xml");
    ParamDef::from_xml(&fs::read(path).unwrap(), true).unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Integers {
    r#type: String,
    bits: i32,
    min: i64,
    max: i64,
    values: Vec<(String, Option<String>, Option<String>)>,
}

fn param_of(fields: &str) -> Param {
    let xml = format!(
        "<PARAMDEF XmlVersion=\"3\"><ParamType>T</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian>\
         <Unicode>True</Unicode><FormatVersion>203</FormatVersion><Fields>{fields}</Fields></PARAMDEF>"
    );
    let mut param =
        Param::from_paramdef(Arc::new(ParamDef::from_xml(xml.as_bytes(), true).unwrap()), false, u64::MAX).unwrap();
    let row = param.new_row(1, None);
    param.add_row(row).unwrap();
    param
}

#[test]
fn whole_numbers_as_csharp_reads_them() {
    let world = World::sekiro();
    let words = world.host.shared.get::<Localization>();
    for case in fixture::<Vec<Integers>>("integers") {
        let ty = match case.r#type.as_str() {
            "SByte" => "s8",
            "Byte" => "u8",
            "Int16" => "s16",
            "UInt16" => "u16",
            "Int32" => "s32",
            "UInt32" => "u32",
            other => panic!("{other}"),
        };
        let bits = if case.bits > 0 { format!(":{}", case.bits) } else { String::new() };
        let param = param_of(&format!("<Field Def=\"{ty} a{bits}\" />"));
        let field = ParamField::of(&param, "a").unwrap();
        assert_eq!(integer_range(&field), Some((case.min, case.max)), "{ty}{bits}");
        for (text, plain, clamped) in case.values {
            for (clamp, expected) in [(false, plain), (true, clamped)] {
                let rules = InputRules { clamp, ..InputRules::default() };
                let value = parse_field(&field, &text, rules, &words);
                let shown = value.as_ref().ok().map(ToString::to_string);
                assert_eq!(shown, expected, "{ty}{bits} {text:?} {clamp}");
                if let Err(error) = value {
                    assert!(error.message.contains(&case.max.to_string()), "{error}");
                }
            }
        }
    }
}

#[test]
fn texts_of_other_fields() {
    let world = World::sekiro();
    let words = world.host.shared.get::<Localization>();
    let param = param_of(
        "<Field Def=\"dummy8 bytes[3]\" /><Field Def=\"fixstr text[4]\" />\
         <Field Def=\"f32 float\" /><Field Def=\"f64 double\" />",
    );
    let plain = InputRules::default();
    let percent = InputRules { inverted_percentage: true, ..plain };
    let parse =
        |name: &str, text: &str, rules| parse_field(&ParamField::of(&param, name).unwrap(), text, rules, &words);

    let bytes = parse("bytes", "[1|0|255]", plain).unwrap();
    assert_eq!(bytes, Value::Bytes(vec![1, 0, 255]));
    assert_eq!(format_field(&bytes, plain), "[1|0|255]");
    for wrong in ["", "[1|2]", "[1|2|256]", "1|2|3", "[1|2|3", "[1|2|x]"] {
        let error = parse("bytes", wrong, plain).unwrap_err();
        assert!(error.message.contains("3 numbers"), "{error}");
    }
    assert_eq!(parse("text", " a ", plain).unwrap(), Value::Text(" a ".to_owned()));

    assert_eq!(parse("float", "75", percent).unwrap(), Value::F32(0.25));
    assert_eq!(format_field(&Value::F32(0.25), percent), "75");
    for tenths in -1000..=1000 {
        // All that the games have are of a few decimals. In C# they show no more than that either
        let shown = sb_params::format_f64(f64::from(tenths) / 10.0);
        let value = parse("float", &shown, percent).unwrap();
        assert_eq!(format_field(&value, percent), shown);
        assert_eq!(parse("float", &format_field(&value, percent), percent).unwrap(), value);
    }
    // More decimals than C# shows
    assert_eq!(format_field(&Value::F32(0.123_456_7), percent), "87.65433");
    for (value, text) in [(0.1, "0.1"), (1e-7, "0.0000001"), (-2.5e-6, "-0.0000025"), (1e-20, "1E-20"), (1e10, "1E+10")]
    {
        assert_eq!(format_field(&Value::F32(value), plain), text);
        assert_eq!(parse("float", text, plain).unwrap(), Value::F32(value));
        assert_eq!(
            parse("double", text, plain).unwrap().to_string(),
            text.parse::<f64>().map(sb_params::format_f64).unwrap()
        );
    }
    assert!(parse("float", "1.x", plain).is_err());
    // A decimal point, and never 15 without a word
    for (text, value) in [("1,5", 1.5), ("-0,25", -0.25), ("1,000", 1.0), (",5", 0.5)] {
        assert_eq!(parse("float", text, plain).unwrap(), Value::F32(value), "{text}");
        assert_eq!(parse("double", text, plain).unwrap(), Value::F64(value.into()), "{text}");
    }
    assert_eq!(parse("float", "12,5", percent).unwrap(), Value::F32(0.875));
    for wrong in ["1,000.5", "1.000,5", "1,000,000", ","] {
        assert_eq!(parse("float", wrong, plain).unwrap_err().code, ErrorCode::Invalid, "{wrong}");
        assert_eq!(parse("double", wrong, plain).unwrap_err().code, ErrorCode::Invalid, "{wrong}");
    }

    let step = |name: &str, value: Value, steps| {
        step_field(&ParamField::of(&param, name).unwrap(), &value, steps, plain, &words)
    };
    assert_eq!(step("float", Value::F32(1.0), 3.0).unwrap(), Value::F32(1.3));
    assert!(step("bytes", bytes, 1.0).is_err());
    assert!(step("text", Value::Text("a".to_owned()), 1.0).is_err());
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Groups {
    ids: Vec<i32>,
    groups: Vec<Group>,
    places: Vec<PlaceOf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Group {
    id: i32,
    rows: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PlaceOf {
    id: i32,
    index: usize,
    found: i64,
    insert: usize,
}

#[test]
fn rows_with_one_id() {
    let def = Arc::new(behavior());
    for case in fixture::<Vec<Groups>>("groups") {
        let mut param = Param::from_paramdef(def.clone(), false, u64::MAX).unwrap();
        for id in &case.ids {
            let row = param.new_row(*id, None);
            param.add_row(row).unwrap();
        }
        let groups: Vec<_> = row_groups(&param).into_iter().collect();
        let expected: Vec<_> = case.groups.into_iter().map(|group| (group.id, group.rows)).collect();
        assert_eq!(groups, expected);
        for PlaceOf { id, index, found, insert } in case.places {
            let name = format!("{id} {index} in {:?}", case.ids);
            assert_eq!(row_at_position(&param, id, index), usize::try_from(found).ok(), "{name}");
            assert_eq!(group_index(&param, id, index), insert, "{name}");
        }
        let all: Vec<_> = (0..param.rows().len()).collect();
        assert!(group_equals(&param, &all, &param, &all));
        assert!(all.is_empty() || !group_equals(&param, &all[1..], &param, &all));
    }
    let world = World::sekiro();
    world.read(|project, _| assert!(!is_table_param(project.parts.get::<ParamAssets>().unwrap(), "Bullet")));
}

#[test]
fn back_after_a_deletion() {
    let world = World::sekiro();
    let can_go_back = || {
        world.call::<serde_json::Value>("param/view/state", json!({ "view": 0 })).unwrap()["canGoBack"] == json!(true)
    };
    world.select("Bullet", &[4]);
    let before = can_go_back();
    world.run("param/row/delete", json!({ "view": 0, "rows": null }));
    assert_eq!(can_go_back(), before);
    assert!(world.undo());
    assert_eq!(world.view(0, ParamView::active_row), Some(world.rows("Bullet")[4]));
}

#[test]
fn many_rows_can_be_replaced() {
    let world = World::sekiro();
    let doc = world.doc("BehaviorParam");
    let size = world.read(|_, banks| banks.doc(doc).unwrap().param().row_size().unwrap() as usize);
    let rows = |byte: u8| (0..20_000).map(|id| DetachedRow { id, name: None, data: vec![byte; size] }).collect();
    let insert = |byte: u8| InsertRows::new(doc, rows(byte), Place::ById(IfTaken::Replace), NewNames::Keep);
    world.edit(|project| project.execute(HISTORY, Box::new(insert(1)))).unwrap();
    let (before, start) = (world.dump("BehaviorParam"), std::time::Instant::now());
    world.edit(|project| project.execute(HISTORY, Box::new(insert(2)))).unwrap();
    // It took far longer when each row was looked for among all others
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    assert_ne!(world.dump("BehaviorParam"), before);
    assert!(world.undo());
    assert_eq!(world.dump("BehaviorParam"), before);
}

#[test]
fn a_reference_that_is_no_id_stays() {
    let world = World::sekiro();
    let (doc, column) = world.read(|_, banks| {
        let float = |doc: &ed_param::bank::ParamDoc| {
            let columns = doc.param().columns();
            columns.iter().find(|column| column.display_type() == sb_params::paramdef::DefType::F32).copied()
        };
        banks.primary.docs().find_map(|doc| Some((doc.id, float(doc)?))).unwrap()
    });
    for (value, moved) in [(f32::NAN, f32::NAN), (1e30, 1e30), (-1.0, -1.0), (20.0, 27.0)] {
        let uid = world
            .edit(|project| {
                let banks = project.parts.get::<ParamBanks>()?;
                let param = banks.doc(doc).unwrap().param();
                let mut row = param.copy_row(0).unwrap();
                row.id = param.rows()[0].id;
                column.write(&mut row.data, param.big_endian, &Value::F32(value))?;
                let action = InsertRows::new(doc, vec![row], Place::ById(IfTaken::Next(7)), NewNames::Keep);
                let changes = project.execute(HISTORY, Box::new(action.moving(vec![column])))?;
                let ChangedIds::These(ids) = changes.ids else { panic!() };
                Ok(ids[0])
            })
            .unwrap();
        let found = world.read(|_, banks| field_value(banks.doc(doc).unwrap(), uid, &ParamField::Column(column)));
        assert_eq!(found.unwrap(), Value::F32(moved));
        assert!(world.undo());
    }
}

/// xorshift, so that a failure comes again.
struct Dice(u32);

impl Dice {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % count.max(1)
    }
}

/// Edits, saves in between, and goes back and forth. Many rows have an ID that others have too.
#[test]
fn any_order_of_edits_can_be_undone_also_after_saving() {
    let world = World::sekiro();
    let name = "BehaviorParam";
    let doc = world.doc(name);
    let state = || world.read(|project, _| snapshot(project).0);
    let is_unsaved = || world.read(|project, _| project.documents().unsaved("param").next().is_some());
    let save = || {
        let cx = TaskContext::detached(&world.host, Some(world.id));
        let report = ParamEditor.save(&cx, SaveScope::All).unwrap();
        assert!(report.failed.is_empty(), "{report:?}");
        assert!(!is_unsaved());
    };
    let mut dice = Dice(0x5EED);
    let mut states = vec![state()];
    let mut kinds = [0; 9];
    let mut saved = 0;
    for round in 0..250 {
        let count = world.rows(name).len();
        let mut picked: Vec<_> = (0..1 + dice.below(4)).map(|_| dice.below(count)).collect();
        picked.sort_unstable();
        picked.dedup();
        world.select(name, &picked);
        let all = world.rows(name);
        let ids: Vec<_> = world.read(|_, banks| banks.doc(doc).unwrap().param().rows().iter().map(|r| r.id).collect());
        let target = all[dice.below(count)];
        let mut kind = dice.below(9);
        if count < 8 && kind == 3 {
            kind = 0;
        }
        let view = json!({ "view": 0, "rows": null });
        let paste = |place: serde_json::Value| {
            world.call::<serde_json::Value>("param/row/copy", view.clone()).unwrap();
            ("param/row/paste", json!({ "view": 0, "place": place, "select": true }))
        };
        let (command, args) = match kind {
            0 => ("param/row/duplicate", view.clone()),
            1 => paste(json!({ "kind": "AfterSelection" })),
            2 => paste(json!({ "kind": "Offset", "offset": "0" })),
            3 => ("param/row/delete", view.clone()),
            4 => {
                let args = json!({ "view": 0, "rows": null, "target": target, "after": dice.below(2) == 0 });
                ("param/row/move", args)
            }
            // The ID of another row
            5 => {
                let id: i32 = ids[dice.below(count)];
                ("param/row/set-id", json!({ "view": 0, "rows": null, "id": id.to_string() }))
            }
            6 => ("param/row/rename", json!({ "view": 0, "rows": null, "name": format!("name {round}") })),
            7 if dice.below(5) == 0 => ("param/row/sort", json!({ "view": 0 })),
            _ => ("param/row/reset", view.clone()),
        };
        let changes = world.call::<Option<serde_json::Value>>(command, args);
        // A row that the game doesn't have can't be reset
        let did = match changes {
            Ok(changes) => changes.is_some(),
            Err(error) if command == "param/row/reset" => {
                assert_eq!(error.code, ErrorCode::NotFound);
                false
            }
            Err(error) => panic!("{command}: {error}"),
        };
        if did {
            kinds[kind] += 1;
            states.push(state());
        }
        assert!(state() == *states.last().unwrap(), "{command} changed something and says it didn't");
        if round == 120 {
            save();
            saved = states.len() - 1;
        }
    }
    assert!(kinds.iter().take(7).all(|count| *count > 5), "{kinds:?}");

    let redo = || world.edit(|project| project.redo(HISTORY)).unwrap().is_some();
    // Fewer steps than the history keeps
    let steps = states.len() - 1;
    for at in (0..steps).rev() {
        assert!(world.undo(), "{at}");
        assert!(state() == states[at], "undo to {at}");
        assert_eq!(is_unsaved(), at != saved, "{at}");
    }
    assert!(!world.undo());
    // What was undone behind a save is what the next one writes
    save();
    for (at, expected) in states.iter().enumerate().skip(1) {
        assert!(redo(), "{at}");
        assert!(state() == *expected, "redo to {at}");
        assert!(is_unsaved() || *expected == states[0], "{at}");
    }
    assert!(!redo());
    for _ in 0..steps {
        assert!(world.undo());
    }
    assert!(!is_unsaved());
    let start = world.dump(name);
    world.load();
    assert_eq!(world.dump(name), start);
}

#[test]
fn commands_after_the_params_were_closed() {
    let world = World::sekiro();
    let (doc, other) = (world.doc("Bullet"), world.doc("BehaviorParam"));
    let row = world.select("Bullet", &[4])[0];
    world.run("param/row/rename", json!({ "view": 0, "rows": null, "name": "first" }));
    world.edit(ed_param::bank::unload).unwrap();
    let rows = json!({ "view": 0, "rows": [row] });
    for (name, args) in [
        ("param/row/duplicate", rows.clone()),
        ("param/row/duplicate-to", json!({ "view": 0, "rows": [row], "target": other })),
        ("param/row/delete", rows.clone()),
        ("param/row/copy", rows.clone()),
        ("param/row/paste", json!({ "view": 0, "place": { "kind": "AfterSelection" }, "select": true })),
        ("param/row/set-id", json!({ "view": 0, "rows": [row], "id": "1" })),
        ("param/row/rename", json!({ "view": 0, "rows": [row], "name": "a" })),
        ("param/row/move", json!({ "view": 0, "rows": [row], "target": row, "after": true })),
        ("param/row/sort", json!({ "view": 0 })),
        ("param/row/reset", rows),
        ("param/reset", json!({ "param": doc })),
        ("param/view/select-param", json!({ "view": 0, "param": doc })),
    ] {
        let error = world.call::<serde_json::Value>(name, args).unwrap_err();
        assert!(!matches!(error.code, ErrorCode::Internal), "{name}: {error:?}");
    }
    assert!(!world.undo());
}
