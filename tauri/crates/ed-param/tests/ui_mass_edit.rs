//! `tests/fixtures/ui_mass_edit` is made by `parity-app/Generators/ParamUiMassEdit.cs`: what the planner of the C# finds and
//! plans in a small project, and what each operation of its engine gave it. The operations here answer from that list.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::assets::ParamAssets;
use ed_param::bank::{ParamBanks, ParamDoc, ParamEditor};
use ed_param::ui_mass_edit::*;
use sb_contract::*;
use sb_params::{DefType, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    files: BTreeMap<String, String>,
    operators: Vec<OperatorsCase>,
    complete: Vec<CompleteCase>,
    ids: Vec<IdsCase>,
    fields: Vec<FieldsCase>,
    finds: Vec<FindCase>,
    plans: Vec<PlanCase>,
    labels: Vec<String>,
    /// The operation, the type of the value, its text, the arguments, and `=` with the result or `!` with the error.
    calls: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OperatorsCase {
    kind: String,
    operators: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CompleteCase {
    step: String,
    kinds: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct IdsCase {
    text: String,
    ranges: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FieldsCase {
    params: Vec<String>,
    of_params: Vec<String>,
    of_rows: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FindCase {
    params: Vec<String>,
    selected: Option<Vec<usize>>,
    filter: FilterCase,
    problem: Option<String>,
    found: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FilterCase {
    #[serde(rename = "IDs")]
    ids: String,
    name: String,
    exact_name: bool,
    modified_only: bool,
    conditions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PlanCase {
    params: Vec<String>,
    steps: Vec<String>,
    changes: Vec<String>,
    skips: Vec<SkipsCase>,
    row_count: usize,
    param_count: usize,
    unchanged: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SkipsCase {
    reason: String,
    rows: String,
}

const KINDS: [FieldKind; 3] = [FieldKind::Number, FieldKind::Text, FieldKind::Unsupported];

fn fixture() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_mass_edit/planner.json");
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

fn named<T: for<'a> Deserialize<'a>>(name: &str) -> T {
    serde_json::from_value(json!(name)).unwrap()
}

fn step(text: &str) -> Step {
    let [field, operator, value, value2] = text.split('\t').collect::<Vec<_>>().try_into().unwrap();
    Step { field: field.into(), operator: named(operator), value: value.into(), value2: value2.into() }
}

impl FilterCase {
    fn read(&self) -> Filter {
        let condition = |text: &String| {
            let [field, comparison, value, value2] = text.split('\t').collect::<Vec<_>>().try_into().unwrap();
            let comparison = named(comparison);
            Condition { field: field.into(), comparison, value: value.into(), value2: value2.into() }
        };
        Filter {
            ids: self.ids.clone(),
            name: self.name.clone(),
            exact_name: self.exact_name,
            modified_only: self.modified_only,
            conditions: self.conditions.iter().map(condition).collect(),
        }
    }
}

/// The operations of the C#, as far as the fixture has them.
struct Operations(HashMap<String, Result<String, String>>);

impl Operations {
    fn new(calls: &[String]) -> Self {
        let call = |call: &String| {
            let (call, result) = call.rsplit_once('\n').unwrap();
            let is_result = result.starts_with('=');
            let result = result[1..].to_owned();
            (call.to_owned(), if is_result { Ok(result) } else { Err(result) })
        };
        Self(calls.iter().map(call).collect())
    }

    fn run(&self, name: &str, value: &Value, args: &[String]) -> Result<Value> {
        let (type_name, to) = match value {
            Value::I8(_) => ("SByte", DefType::S8),
            Value::U8(_) => ("Byte", DefType::U8),
            Value::I16(_) => ("Int16", DefType::S16),
            Value::U16(_) => ("UInt16", DefType::U16),
            Value::I32(_) => ("Int32", DefType::S32),
            Value::U32(_) => ("UInt32", DefType::U32),
            Value::F32(_) => ("Single", DefType::F32),
            Value::F64(_) => ("Double", DefType::F64),
            Value::Bytes(_) => ("Byte[]", DefType::Dummy8),
            Value::Text(_) => ("String", DefType::FixStrW),
        };
        let call = format!("{name}\n{type_name}\n{value}\n{}", args.join("\n"));
        let result = self.0.get(&call).unwrap_or_else(|| panic!("the C# didn't run {call:?}"));
        let text = result.clone().map_err(AppError::invalid)?;
        Ok(match value {
            Value::Bytes(old) => Value::parse_bytes(&text, old.len())?,
            _ => Value::Text(text).convert(to, false)?,
        })
    }
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-mass-edit-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in &fixture().files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), from_base64(data)).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::ER,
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
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn try_call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn call(&self, name: &str, args: Json) -> Json {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn task(&self, name: &str, args: Json) -> Result<Json> {
        let task = serde_json::from_value(self.call(name, args)).unwrap();
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    fn show(&self, param: &str) {
        let doc = self.read(|_, banks| banks.primary.get(param).unwrap().id);
        self.call("param/view/select-param", json!({ "view": 0, "param": doc }));
    }

    fn select(&self, param: &str, places: &[usize]) {
        self.show(param);
        let rows: Vec<_> = self.read(|_, banks| {
            let doc = banks.primary.get(param).unwrap();
            places.iter().map(|place| doc.row_uid(*place)).collect()
        });
        self.call("param/view/select-rows", json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows[0] }));
    }

    fn find(&self, scope: &str, params: &[&str], ids: &str) -> Json {
        let filter = json!({ "ids": ids, "name": "", "exactName": false, "modifiedOnly": false, "conditions": [] });
        let query = json!({ "scope": scope, "params": params, "filter": filter });
        self.call("param/structured/find", json!({ "view": 0, "query": query }))
    }

    fn state(&self) -> Json {
        self.call("param/structured/state", json!({ "view": 0 }))
    }

    /// Plans with operations that put the operation and its arguments behind a text, and add to a number.
    fn plan(&self, steps: &[&str]) -> State {
        let steps = Steps { view: 0, steps: steps.iter().map(|text| step(text)).collect() };
        let operate = |name: &str, value: &Value, args: &[String]| match value {
            Value::Text(text) => Ok(Value::Text(format!("{text}{name}{}", args.join(",")))),
            Value::I32(value) => {
                Value::Text(args[0].clone()).to_i32().map(|by| Value::I32(value + by)).map_err(Into::into)
            }
            _ => Err(AppError::invalid("no")),
        };
        self.host.edit_project(self.id, |project| plan_with(project, steps, &operate)).unwrap()
    }

    /// The list, and its texts.
    fn open(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args }))["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        (list, window["rows"].as_array().unwrap().clone())
    }

    fn texts(&self, source: &str, args: Json) -> Vec<String> {
        self.open(source, args).1.iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// `param/place`
fn name(banks: &ParamBanks, found: &Match) -> String {
    let doc = banks.doc(found.doc).unwrap();
    format!("{}/{}", doc.name, doc.index(found.row).unwrap())
}

fn names(banks: &ParamBanks, found: &[Match]) -> String {
    found.iter().map(|found| name(banks, found)).collect::<Vec<_>>().join(" ")
}

fn docs<'a>(banks: &'a ParamBanks, params: &[String]) -> Vec<&'a ParamDoc> {
    params.iter().filter_map(|param| banks.primary.get(param)).collect()
}

fn all(banks: &ParamBanks, params: &[String]) -> Vec<Match> {
    find(banks, &docs(banks, params), None, &Filter::default()).unwrap()
}

#[test]
fn bindings() {
    assert_bindings("ed-param/ui_mass_edit", ed_param::ui_mass_edit::register);
}

#[test]
fn operators_of_each_kind() {
    let fixture = fixture();
    for (kind, case) in KINDS.iter().zip(&fixture.operators) {
        assert_eq!(format!("{kind:?}"), case.kind);
        let operators: Vec<_> = Operator::of(*kind).iter().map(|operator| format!("{operator:?}")).collect();
        assert_eq!(operators.join(" "), case.operators);
    }
    for case in &fixture.complete {
        let kinds = KINDS.iter().filter(|kind| step(&case.step).is_complete(**kind));
        assert_eq!(kinds.map(|kind| format!("{kind:?}")).collect::<Vec<_>>().join(" "), case.kinds, "{:?}", case.step);
    }
}

#[test]
fn ids() {
    for case in fixture().ids {
        let range = |(first, last): &(i32, i32)| format!("{first}..{last}");
        let ranges = parse_ids(&case.text).map(|ids| ids.iter().map(range).collect::<Vec<_>>().join(" "));
        assert_eq!(ranges, case.ranges, "{:?}", case.text);
    }
}

#[test]
fn fields_of_params_and_rows() {
    let world = World::new();
    world.read(|project, banks| {
        let assets = project.parts.get::<ParamAssets>().unwrap();
        let written = |params: Vec<(&ParamDoc, usize)>| -> Vec<_> {
            let text = |info: &FieldInfo| {
                format!("{}\t{}\t{:?}\t{}\t{}", info.field, info.name, info.kind, info.type_name, info.count)
            };
            fields(assets, "English", &params).iter().map(text).collect()
        };
        for case in fixture().fields {
            let docs = docs(banks, &case.params);
            assert_eq!(written(docs.iter().map(|doc| (*doc, 1)).collect()), case.of_params);
            assert_eq!(written(docs.iter().map(|doc| (*doc, doc.rows().len())).collect()), case.of_rows);
        }
    });
}

#[test]
fn finding() {
    let world = World::new();
    world.read(|project, banks| {
        let words = project.shared.get::<Localization>();
        for case in fixture().finds {
            let filter = case.filter.read();
            assert_eq!(filter_problem(&filter, &words), case.problem, "{:?}", case.filter);
            if case.problem.is_some() {
                continue;
            }
            let params = docs(banks, &case.params);
            let limit: Option<HashSet<_>> =
                case.selected.map(|places| places.iter().map(|place| params[0].row_uid(*place)).collect());
            let found = find(banks, &params, limit.as_ref(), &filter).unwrap();
            assert_eq!(names(banks, &found), case.found, "{:?}", case.filter);
        }
    });
}

#[test]
fn planning() {
    let world = World::new();
    let fixture = fixture();
    let operations = Operations::new(&fixture.calls);
    world.read(|project, banks| {
        let words = project.shared.get::<Localization>();
        for case in &fixture.plans {
            let steps: Vec<_> = case.steps.iter().map(|text| step(text)).collect();
            let run = |name: &str, value: &Value, args: &[String]| operations.run(name, value, args);
            let plan = plan(banks, &words, &run, &all(banks, &case.params), &steps).unwrap();
            let change = |change: &Change| {
                format!("{} {}: {} -> {}", name(banks, &change.found), change.name, change.old, change.new)
            };
            assert_eq!(plan.changes.iter().map(change).collect::<Vec<_>>(), case.changes, "{:?}", case.steps);
            let skips: Vec<_> = plan.skips.iter().map(|(reason, rows)| (reason.clone(), names(banks, rows))).collect();
            let wanted: Vec<_> = case.skips.iter().map(|skips| (skips.reason.clone(), skips.rows.clone())).collect();
            assert_eq!(skips, wanted, "{:?}", case.steps);
            assert_eq!((plan.rows, plan.params, plan.unchanged), (case.row_count, case.param_count, case.unchanged));
        }
        let params = ["RuntimeBoneControlParam", "EquipMtrlSetParam", "MaterialEx"].map(str::to_owned);
        let labels: Vec<_> = all(banks, &params).iter().map(|found| found.label(banks).unwrap()).collect();
        assert_eq!(labels, fixture.labels);
    });
}

#[test]
fn random_values_stay_between_the_ends() {
    let world = World::new();
    world.read(|project, banks| {
        let words = project.shared.get::<Localization>();
        let found = all(banks, &["MaterialEx".to_owned()]);
        let given = |text: &str| {
            let set = |name: &str, value: &Value, args: &[String]| {
                assert_eq!((name, args.len()), ("=", 1));
                Ok(Value::Text(args[0].clone())
                    .convert(if matches!(value, Value::F32(_)) { DefType::F32 } else { DefType::S32 }, false)?)
            };
            plan(banks, &words, &set, &found, &[step(text)]).unwrap()
        };
        let mut seen = HashSet::new();
        for _ in 0..100 {
            for change in given("materialId\tSetRandomInteger\t2.9\t-1.5").changes {
                seen.insert(change.new.to_i32().unwrap());
            }
            for change in given("materialParamValue0\tSetRandom\t-0.5\t0.5").changes {
                assert!((-0.5..=0.5).contains(&change.new.to_f32().unwrap()), "{}", change.new);
            }
        }
        // 0 is what is there
        assert_eq!(seen, HashSet::from([-1, 1, 2]));

        // The C# gave 2
        let skips = given("materialId\tSetRandomInteger\t1.2\t1.8").skips;
        let reason = "materialId can't take the new value: there is no whole number between 1.2 and 1.8";
        assert_eq!(skips.keys().collect::<Vec<_>>(), [reason]);
    });
}

#[test]
fn finding_and_changing_in_a_view() {
    let world = World::new();
    assert_eq!(
        world.call("param/structured/params", Json::Null),
        json!(["EquipMtrlSetParam", "MaterialEx", "RuntimeBoneControlParam"])
    );
    let state = world.state();
    assert_eq!((&state["param"], &state["found"]), (&Json::Null, &Json::Null));

    let state = world.find("ChosenParams", &["MaterialEx", "EquipMtrlSetParam", "Gone"], "200-300");
    let found = &state["found"];
    assert_eq!((&found["rows"], &found["params"], &found["stale"]), (&json!(5), &json!(2), &json!(false)));
    let texts = |args: Json| world.texts("param/structured/matches", args);
    assert_eq!(
        texts(json!({ "view": 0 })),
        [
            "EquipMtrlSetParam  200  Second",
            "EquipMtrlSetParam  300",
            "EquipMtrlSetParam  300  second",
            "MaterialEx  200",
            "MaterialEx  300  3"
        ]
    );
    assert_eq!(
        texts(json!({ "view": 0, "search": "second + !200 | ex  200" })),
        ["EquipMtrlSetParam  300  second", "MaterialEx  200"]
    );
    assert_eq!(texts(json!({ "view": 0, "search": "materialex  200", "exact": true })), ["MaterialEx  200"]);
    let shown =
        |search: &str| world.call("param/structured/shown", json!({ "view": 0, "search": search, "exact": false }));
    assert_eq!((shown("ex  200"), shown("")), (json!(1), json!(5)));

    // Steps that aren't filled in are left out
    assert!(world.plan(&["materialId\tAdd\t\t", "\tSet\t1\t"]).plan.is_none());
    let state =
        world.plan(&["materialId\tAdd\t2\t", "Name\tSet\tx\t", "materialId01\tAdd\t0\t", "materialId\tAdd\t\t"]);
    let plan = state.plan.unwrap();
    assert_eq!((plan.steps.len(), plan.changes, plan.rows, plan.params, plan.unchanged), (4, 7, 5, 2, 3));
    let skips: Vec<_> = plan.skips.iter().map(|skips| (skips.reason.as_str(), skips.count)).collect();
    assert_eq!(
        skips,
        [("The row's param has no field materialId", 3), ("The row's param has no field materialId01", 2)]
    );
    assert_eq!(texts(json!({ "view": 0, "skipped": 1 })), ["MaterialEx  200", "MaterialEx  300  3"]);
    let changes = || world.texts("param/structured/changes", json!({ "view": 0 }));
    assert_eq!(
        changes()[..2],
        ["EquipMtrlSetParam  200  Second  Name: Second -> Second=x", "EquipMtrlSetParam  300  Name:  -> =x"]
    );
    assert_eq!(changes()[3], "MaterialEx  200  materialId: 0 -> 2");
    assert_eq!(world.texts("param/structured/changes", json!({ "view": 0, "search": "materialid" })).len(), 2);

    let state = world.call("param/structured/apply", json!({ "view": 0 }));
    assert_eq!(state["applied"], json!({ "action": "Edit", "count": 7 }));
    assert_eq!((&state["plan"], &state["found"]["stale"]), (&Json::Null, &json!(true)));
    assert_eq!(texts(json!({ "view": 0 }))[1], "EquipMtrlSetParam  300  =x");
    let steps = world.call("edit/steps", json!({ "editor": "param", "view": 0 }));
    assert_eq!(steps["undo"][0]["name"], "Structured Mass Edit: 7 fields in 5 rows", "{steps}");
    // Not again on top of it
    assert!(world.plan(&["materialId\tAdd\t2\t"]).plan.is_none());
    let error = world.try_call("param/structured/apply", json!({ "view": 0 })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);

    world.call("edit/undo", json!({ "editor": "param", "view": 0 }));
    assert_eq!(texts(json!({ "view": 0 }))[1], "EquipMtrlSetParam  300");
    assert_eq!(world.state()["found"]["stale"], true);
}

#[test]
fn deleting_what_was_found() {
    let world = World::new();
    world.find("AllParams", &[], "300");
    let count = |world: &World| world.read(|_, banks| banks.primary.docs().map(|doc| doc.rows().len()).sum::<usize>());
    assert_eq!(count(&world), 9);
    let state = world.call("param/structured/delete", json!({ "view": 0 }));
    assert_eq!(state["applied"], json!({ "action": "Delete", "count": 3 }));
    assert_eq!(count(&world), 6);
    assert_eq!(world.texts("param/structured/matches", json!({ "view": 0 })), [""; 0]);
    world.call("edit/undo", json!({ "editor": "param", "view": 0 }));
    assert_eq!(count(&world), 9);
    assert_eq!(world.texts("param/structured/matches", json!({ "view": 0 })).len(), 3);

    // Rows that were found before something else was done aren't deleted
    assert!(world.try_call("param/structured/delete", json!({ "view": 0 })).is_err());
    assert_eq!(count(&world), 9);
}

#[test]
fn a_view_that_shows_something_else_makes_it_stale() {
    let world = World::new();
    let is_stale = || world.state()["found"]["stale"].clone();
    assert_eq!(world.find("SelectedRows", &[], "")["found"]["rows"], 0);
    world.select("EquipMtrlSetParam", &[2, 0]);
    assert_eq!((&world.state()["param"], &world.state()["selected"]), (&json!("EquipMtrlSetParam"), &json!(2)));
    assert_eq!(is_stale(), true);

    assert_eq!(world.find("SelectedRows", &[], "")["found"]["rows"], 2);
    assert_eq!(is_stale(), false);
    world.select("EquipMtrlSetParam", &[2]);
    assert_eq!(is_stale(), true);

    assert_eq!(world.find("ActiveParam", &[], "")["found"]["rows"], 4);
    world.select("EquipMtrlSetParam", &[1]);
    assert_eq!(is_stale(), false);
    world.show("MaterialEx");
    assert_eq!(is_stale(), true);

    world.find("AllParams", &[], "");
    world.show("EquipMtrlSetParam");
    assert_eq!(is_stale(), false);

    world.call("param/structured/clear", json!({ "view": 0 }));
    assert_eq!(world.state()["found"], Json::Null);
}

#[test]
fn a_click_shows_the_row() {
    let world = World::new();
    world.find("AllParams", &[], "300");
    let (list, rows) = world.open("param/structured/matches", json!({ "view": 0 }));
    assert_eq!(rows[1]["cells"][0], "EquipMtrlSetParam  300  second");
    let one = |list: &Json, row: &Json| json!({ "list": list, "rows": { "kind": "One", "id": row["id"] }, "mode": "Replace" });
    world.call("list/select", one(&list, &rows[1]));
    // The second row with this ID, not the first
    let (_, rows) = world.open("param/structured/matches", json!({ "view": 0 }));
    let selected: Vec<_> = rows.iter().map(|row| row["selected"] == true).collect();
    assert_eq!(selected, [false, true, false]);
    assert_eq!(world.state()["param"], "EquipMtrlSetParam");

    world.plan(&["materialId\tAdd\t2\t"]);
    let (list, rows) = world.open("param/structured/changes", json!({ "view": 0 }));
    world.call("list/select", one(&list, &rows[0]));
    assert_eq!((&world.state()["param"], &world.state()["selected"]), (&json!("MaterialEx"), &json!(1)));
}

#[test]
fn a_filter_with_a_problem_finds_nothing() {
    let world = World::new();
    world.find("AllParams", &[], "");
    let state = world.find("AllParams", &[], " 1x ");
    assert_eq!((&state["problem"], &state["found"]), (&json!("The row IDs can't be read: 1x"), &Json::Null));
}

#[test]
fn fields_say_how_many_have_them() {
    let world = World::new();
    let of = json!({ "kind": "Scope", "scope": "ChosenParams", "params": ["EquipMtrlSetParam", "MaterialEx"] });
    let answer = world.call("param/structured/fields", json!({ "view": 0, "of": of }));
    let field = |name: &str| {
        let fields = answer["fields"].as_array().unwrap();
        fields.iter().find(|field| field["field"] == name).unwrap()["label"].as_str().unwrap().to_owned()
    };
    assert_eq!((&*field("ID"), &*field("Name")), ("ID", "Name"));
    assert!(field("materialId").ends_with("  (in 1 of 2)"), "{}", field("materialId"));
    world.find("AllParams", &[], "300");
    let answer = world.call("param/structured/fields", json!({ "view": 0, "of": { "kind": "Found" } }));
    let id = answer["fields"].as_array().unwrap().iter().find(|field| field["field"] == "materialId01").unwrap();
    assert!(id["label"].as_str().unwrap().ends_with("  (in 2 of 3)"), "{id}");
    assert_eq!(answer["operators"][2], json!(["Unsupported", ["Set"]]));
}

#[test]
fn scripts_of_the_program_and_the_project() {
    let world = World::new();
    let names = || {
        let scripts = world.task("param/scripts/list", Json::Null).unwrap();
        scripts.as_array().unwrap().iter().map(|script| script["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(names(), ["FieldMerge", "QuickMerge", "GenerateAffinity", "GenerateAlteration"]);
    let folder = || world.task("param/scripts/folder", Json::Null).unwrap().as_str().unwrap().to_owned();
    assert_eq!(fs::read_dir(folder()).unwrap().count(), 0);

    let save =
        |name: &str| world.task("param/scripts/save", json!({ "name": name, "text": "newvar é:1;\nvars é: + 1;" }));
    let place = save("Größe").unwrap();
    assert_eq!(fs::read_to_string(place.as_str().unwrap()).unwrap(), "newvar é:1;\nvars é: + 1;");
    assert_eq!(names().last().unwrap(), "Project: Größe");
    let scripts = world.task("param/scripts/list", Json::Null).unwrap();
    let script = scripts.as_array().unwrap().last().unwrap().clone();
    assert_eq!((&script["file"], &script["text"]), (&json!("Größe"), &json!("newvar é:1;\nvars é: + 1;")));
    assert!(Path::new(&folder()).join("Größe.txt").exists());

    for (name, message) in [
        ("", "The Mass Edit template name can't be empty."),
        ("Größe", "A Mass Edit template with this name already exists: Größe."),
    ] {
        assert_eq!(save(name).unwrap_err().message, message);
    }
    for name in ["../x", "a/b", "CON", "x.", "Project: x"] {
        assert_eq!(save(name).unwrap_err().code, ErrorCode::Invalid, "{name}");
    }
}
