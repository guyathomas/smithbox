//! `tests/fixtures/ui_mass_edit` is made by `parity-app/Generators/ParamUiMassEdit.cs`: what the planner of the C# finds and
//! plans in a small project.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::assets::ParamAssets;
use ed_param::bank::{ParamBanks, ParamDoc, ParamEditor};
use ed_param::edit_core::{integer_range, ParamField, ParamViews};
use ed_param::ui_mass_edit::*;
use flate2::read::GzDecoder;
use sb_contract::*;
use sb_io::encoding::encode_utf16;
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
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_mass_edit/planner.json.gz");
    serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap()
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

    fn plan(&self, steps: &[&str]) -> Json {
        let steps: Vec<_> = steps.iter().map(|text| step(text)).collect();
        self.call("param/structured/plan", json!({ "view": 0, "steps": steps }))
    }

    /// `param/structured/apply` or `delete`, for what is there now.
    fn run(&self, action: &str) -> Result<Json> {
        let state = self.state();
        let args = json!({ "view": 0, "plan": state["plan"]["id"], "found": state["found"]["id"] });
        self.try_call(&format!("param/structured/{action}"), args)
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
            // The C# compares the field with a double, which is another number
            let is_shown = case.filter.conditions == ["materialParamValue0\tEquals\t0.1\t"];
            let wanted = if is_shown { "MaterialEx/0" } else { &case.found };
            assert_eq!(names(banks, &found), wanted, "{:?}", case.filter);
        }
    });
}

#[test]
fn a_field_is_the_number_that_it_shows() {
    let world = World::new();
    world.read(|project, banks| {
        let words = project.shared.get::<Localization>();
        let rows = |comparison, value: &str, value2: &str| {
            let field = "materialParamValue0".to_owned();
            let condition = Condition { field, comparison, value: value.to_owned(), value2: value2.to_owned() };
            let filter = Filter { conditions: vec![condition], ..Filter::default() };
            if let Some(problem) = filter_problem(&filter, &words) {
                return problem;
            }
            let found = find(banks, &docs(banks, &["MaterialEx".to_owned()]), None, &filter).unwrap();
            found.iter().map(|found| banks.find(found.row).unwrap().1.to_string()).collect::<Vec<_>>().join(" ")
        };
        // They show 0.1, 2.5 and -1.05
        assert_eq!(rows(Comparison::Equals, "0.1", ""), "0");
        assert_eq!(rows(Comparison::Equals, "-1.05", ""), "2");
        assert_eq!(rows(Comparison::NotEquals, "0.1", ""), "1 2");
        assert_eq!(rows(Comparison::AtMost, "0.1", ""), "0 2");
        assert_eq!(rows(Comparison::AtLeast, "0.1", ""), "0 1");
        assert_eq!(rows(Comparison::Between, "0.1", "-1.05"), "0 2");
        assert_eq!(rows(Comparison::NotEquals, "NaN", ""), "0 1 2");
        let problem = "The condition on materialParamValue0 needs a number, not: NaN";
        assert_eq!(rows(Comparison::Between, "NaN", "5"), problem);
        assert_eq!(rows(Comparison::AtMost, "NaN", ""), problem);
    });
}

/// Without the engine's part of a reason. In the C# that is the text of an exception.
fn shortened(reason: &str) -> &str {
    let is_ours = ["the random range needs two numbers", "to copy from"].iter().any(|end| reason.ends_with(end));
    reason.split_once(": ").filter(|_| !is_ours).map_or(reason, |(start, _)| start)
}

#[test]
fn planning() {
    let world = World::new();
    let fixture = fixture();
    world.read(|project, banks| {
        let words = project.shared.get::<Localization>();
        let mut too_large = 0;
        for case in &fixture.plans {
            let steps: Vec<_> = case.steps.iter().map(|text| step(text)).collect();
            let plan = plan(banks, &words, &all(banks, &case.params), &steps).unwrap();
            let changes: Vec<_> = plan
                .changes
                .iter()
                .map(|change| {
                    format!("{} {}: {} -> {}", name(banks, &change.found), change.name, change.old, change.new)
                })
                .collect();
            let mut skips: Vec<_> = plan
                .skips
                .iter()
                .flat_map(|(reason, rows)| rows.iter().map(|found| (shortened(reason).to_owned(), name(banks, found))))
                .collect();

            let mut wanted_skips: Vec<_> = case
                .skips
                .iter()
                .flat_map(|skips| {
                    skips.rows.split(' ').map(|row| (shortened(&skips.reason).to_owned(), row.to_owned()))
                })
                .collect();
            let mut wanted = Vec::new();
            for change in &case.changes {
                let (row, rest) = change.split_once(' ').unwrap();
                let (field, values) = rest.split_once(": ").unwrap();
                let param = banks.primary.get(row.split_once('/').unwrap().0).unwrap().param();
                let range = integer_range(&ParamField::of(param, field).unwrap());
                let new = values.split_once(" -> ").unwrap().1.parse::<i64>();
                match range.zip(new.ok()) {
                    // The C# writes only the lower bits
                    Some(((min, max), new)) if !(min..=max).contains(&new) => {
                        wanted_skips.push((format!("{field} can't take the new value"), row.to_owned()));
                        too_large += 1;
                    }
                    _ => wanted.push(change.clone()),
                }
            }
            assert_eq!(changes, wanted, "{:?}", case.steps);
            skips.sort();
            wanted_skips.sort();
            assert_eq!(skips, wanted_skips, "{:?}", case.steps);
            assert_eq!(plan.unchanged, case.unchanged, "{:?}", case.steps);
            if changes.len() == case.changes.len() {
                assert_eq!((plan.rows, plan.params), (case.row_count, case.param_count));
            }
        }
        assert_eq!(too_large, 14);
        let params = ["RuntimeBoneControlParam", "EquipMtrlSetParam", "MaterialEx"].map(str::to_owned);
        let labels: Vec<_> = all(banks, &params).iter().map(|found| found.label(banks).unwrap()).collect();
        assert_eq!(labels, fixture.labels);
    });
}

#[test]
fn reasons_why_a_value_is_skipped() {
    let world = World::new();
    let reason = |text: &str| {
        let plan = world.plan(&[text])["plan"].clone();
        assert_eq!(plan["changes"], 0, "{text}");
        // One for all rows, whatever is in them
        assert_eq!(plan["skips"].as_array().unwrap().len(), 1, "{text}");
        assert_eq!(plan["skips"][0]["count"], plan["skipped"]);
        plan["skips"][0]["reason"].as_str().unwrap().to_owned()
    };
    world.find("ChosenParams", &["EquipMtrlSetParam"], "100");
    for (text, wanted) in [
        (
            "isDisableDispNum01\tSet\t2\t",
            "isDisableDispNum01 can't take the new value: 2 doesn't fit here. It has to be from 0 to 1",
        ),
        (
            "itemNum01\tSet\t128\t",
            "itemNum01 can't take the new value: 128 doesn't fit here. It has to be from -128 to 127",
        ),
        ("materialId01\tAdd\tx\t", "materialId01 can't take the new value: \"100x\" isn't a whole number"),
        ("materialId01\tSubtract\tx\t", "materialId01 can't take the new value: \"x\" isn't a number"),
        ("Name\tAtLeast\t2\t", "Name can't take the new value: \"first\" isn't a number, so this can't be computed"),
    ] {
        assert_eq!(reason(text), wanted);
    }

    world.find("ChosenParams", &["EquipMtrlSetParam"], "100-300");
    let whole = "materialId01 can't take the new value: it has to be a whole number from -2147483648 to 2147483647";
    assert_eq!(reason("materialId01\tMultiplyBy\t100000000\t"), whole);
    assert_eq!(reason("materialId01\tAdd\tx\t"), whole);
    // The same for every row, so nothing has to be left out
    assert_eq!(reason("materialId01\tSet\tx\t"), "materialId01 can't take the new value: \"x\" isn't a whole number");
    // There is nothing to round, where the C# fails
    let plan = world.plan(&["materialId01\tRound\t1\t"])["plan"].clone();
    assert_eq!((&plan["unchanged"], &plan["skipped"]), (&json!(4), &json!(0)));

    world.find("ChosenParams", &["MaterialEx"], "");
    let number = "materialParamValue0 can't take the new value: it has to be a number";
    assert_eq!(reason("materialParamValue0\tAdd\tx\t"), number);
    // Steps with different reasons, although the field is the same
    let plan = world.plan(&["materialParamValue0\tSet\tx\t", "materialParamValue0\tAdd\ty\t"])["plan"].clone();
    let count =
        |at: usize| (plan["skips"][at]["reason"].as_str().unwrap().to_owned(), plan["skips"][at]["count"].clone());
    let set = "materialParamValue0 can't take the new value: \"x\" isn't a number".to_owned();
    assert_eq!([count(0), count(1)], [(set, json!(3)), (number.to_owned(), json!(3))]);
}

#[test]
fn random_values_stay_between_the_ends() {
    let world = World::new();
    world.read(|project, banks| {
        let words = project.shared.get::<Localization>();
        let found = all(banks, &["MaterialEx".to_owned()]);
        let given = |text: &str| plan(banks, &words, &found, &[step(text)]).unwrap();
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
        for ends in ["NaN\t1", "0\tInfinity"] {
            let plan = given(&format!("materialParamValue0\tSetRandom\t{ends}"));
            let reason = "materialParamValue0 can't take the new value: the random range needs two numbers";
            assert_eq!(plan.changes, []);
            assert_eq!(plan.skips.keys().collect::<Vec<_>>(), [reason]);
        }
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
    assert_eq!(world.plan(&["materialId\tAdd\t\t", "\tSet\t1\t"])["plan"], Json::Null);
    let state =
        world.plan(&["materialId\tAdd\t2\t", "Name\tSet\tx\t", "materialId01\tAdd\t0\t", "materialId\tAdd\t\t"]);
    let plan = &state["plan"];
    assert_eq!(plan["steps"].as_array().unwrap().len(), 4);
    assert_eq!(["changes", "rows", "params", "unchanged", "skipped"].map(|name| &plan[name]), [7, 5, 2, 3, 5]);
    assert_eq!(
        plan["skips"],
        json!([
            { "reason": "The row's param has no field materialId", "count": 3 },
            { "reason": "The row's param has no field materialId01", "count": 2 }
        ])
    );
    assert_eq!(texts(json!({ "view": 0, "skipped": 1 })), ["MaterialEx  200", "MaterialEx  300  3"]);
    let changes = || world.texts("param/structured/changes", json!({ "view": 0 }));
    assert_eq!(
        changes()[..2],
        ["EquipMtrlSetParam  200  Second  Name: Second -> x", "EquipMtrlSetParam  300  Name:  -> x"]
    );
    assert_eq!(changes()[3], "MaterialEx  200  materialId: 0 -> 2");
    assert_eq!(world.texts("param/structured/changes", json!({ "view": 0, "search": "materialid" })).len(), 2);

    let state = world.run("apply").unwrap();
    assert_eq!(state["applied"], json!({ "action": "Edit", "count": 7 }));
    assert_eq!((&state["plan"], &state["found"]["stale"]), (&Json::Null, &json!(true)));
    assert_eq!(texts(json!({ "view": 0 }))[1], "EquipMtrlSetParam  300  x");
    let steps = world.call("edit/steps", json!({ "editor": "param", "view": 0 }));
    assert_eq!(steps["undo"][0]["name"], "Structured Mass Edit: 7 fields in 5 rows", "{steps}");
    // Not again on top of it
    assert_eq!(world.plan(&["materialId\tAdd\t2\t"])["plan"], Json::Null);
    let error = world.try_call("param/structured/apply", json!({ "view": 0, "plan": plan["id"] })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);

    world.call("edit/undo", json!({ "editor": "param", "view": 0 }));
    assert_eq!(texts(json!({ "view": 0 }))[1], "EquipMtrlSetParam  300");
    assert_eq!(world.state()["found"]["stale"], true);
}

#[test]
fn only_what_the_user_sees_is_applied() {
    let world = World::new();
    let of = |name: &str, state: &Json| state[name]["id"].clone();
    let refused = |name: &str, args: Json| {
        let error = world.try_call(name, args).unwrap_err();
        assert_eq!(
            error.message,
            "What is shown was just being replaced, so nothing was changed. Look at it again first."
        );
    };
    let first = world.find("ChosenParams", &["MaterialEx"], "200");
    let second = world.find("ChosenParams", &["MaterialEx"], "300");
    refused("param/structured/delete", json!({ "view": 0, "found": of("found", &first) }));
    let first = world.plan(&["materialId\tSet\t8\t"]);
    let second_plan = world.plan(&["materialId\tSet\t9\t"]);
    refused("param/structured/apply", json!({ "view": 0, "plan": of("plan", &first) }));
    assert_eq!(world.state(), second_plan);
    world.call("param/structured/delete", json!({ "view": 0, "found": of("found", &second) }));
    let names = world.read(|_, banks| banks.primary.get("MaterialEx").unwrap().rows().len());
    assert_eq!(names, 2);
}

#[test]
fn what_a_script_takes_back_leaves_a_plan_as_it_is() {
    let world = World::new();
    world.find("AllParams", &[], "200-300");
    let state = world.plan(&["materialId\tAdd\t2\t"]);
    let run = |how: &str, script: &str| world.call(how, json!({ "view": 0, "script": script }))["outcome"].clone();
    let script = "param MaterialEx: id .*: materialId: = 7;";
    assert_eq!(run("param/mass-edit/preview", script), "Success");
    assert_eq!(
        run("param/mass-edit/apply", &format!("{script} param MaterialEx: id .*: materialId: = x;")),
        "OperationError"
    );
    assert_eq!(world.state(), state);
    assert_eq!(world.run("apply").unwrap()["applied"], json!({ "action": "Edit", "count": 2 }));

    world.find("AllParams", &[], "200-300");
    assert_eq!(run("param/mass-edit/apply", script), "Success");
    assert_eq!(world.state()["found"]["stale"], true);

    world.find("AllParams", &[], "200-300");
    world.plan(&["materialId\tAdd\t2\t"]);
    ParamEditor.load(&TaskContext::detached(&world.host, Some(world.id))).unwrap();
    assert_eq!(world.state()["found"]["stale"], true);
    assert_eq!(world.run("apply").unwrap_err().code, ErrorCode::Refused);
}

#[test]
fn a_view_that_is_closed_leaves_nothing_for_the_next() {
    let world = World::new();
    let view = world.call("param/view/open", Json::Null);
    let filter = json!({ "ids": "", "name": "", "exactName": false, "modifiedOnly": false, "conditions": [] });
    let query = json!({ "scope": "AllParams", "params": [], "filter": filter });
    assert_eq!(world.call("param/structured/find", json!({ "view": view, "query": query }))["found"]["rows"], 9);
    world.call("param/view/close", json!({ "view": view }));
    assert_eq!(world.call("param/view/open", Json::Null), view);
    assert_eq!(world.call("param/structured/state", json!({ "view": view }))["found"], Json::Null);
}

#[test]
fn deleting_what_was_found() {
    let world = World::new();
    world.find("AllParams", &[], "300");
    let count = |world: &World| world.read(|_, banks| banks.primary.docs().map(|doc| doc.rows().len()).sum::<usize>());
    assert_eq!(count(&world), 9);
    // What else is selected stays so
    world.select("EquipMtrlSetParam", &[1, 0]);
    let selected = || {
        let of = |project: &Project, _: &ParamBanks| {
            let view = project.parts.get::<ParamViews>().unwrap().get(0).unwrap();
            (view.active_row(), view.rows().to_vec())
        };
        world.read(of)
    };
    let before = selected();
    let state = world.run("delete").unwrap();
    assert_eq!(state["applied"], json!({ "action": "Delete", "count": 3 }));
    assert_eq!((count(&world), selected()), (6, before.clone()));
    assert_eq!(world.texts("param/structured/matches", json!({ "view": 0 })), [""; 0]);
    world.call("edit/undo", json!({ "editor": "param", "view": 0 }));
    assert_eq!((count(&world), selected()), (9, before));
    assert_eq!(world.texts("param/structured/matches", json!({ "view": 0 })).len(), 3);

    // Rows that were found before something else was done aren't deleted
    assert_eq!(world.run("delete").unwrap_err().code, ErrorCode::Refused);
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

    // Only one of several changes of a row is the active one, so that the arrow keys go on from there
    world.plan(&["ID\tAdd\t1\t", "Name\tSet\tx\t"]);
    let changes = |click: Option<usize>| {
        let (list, rows) = world.open("param/structured/changes", json!({ "view": 0 }));
        if let Some(click) = click {
            world.call("list/select", one(&list, &rows[click]));
        }
        let rows = world.open("param/structured/changes", json!({ "view": 0 })).1;
        let which = |name: &str| (0..rows.len()).filter(|at| rows[*at][name] == true).collect::<Vec<_>>();
        (which("active"), which("selected"))
    };
    assert_eq!(changes(None), (vec![4], vec![4, 5]));
    assert_eq!(changes(Some(3)), (vec![3], vec![2, 3]));
    assert_eq!(changes(Some(2)), (vec![2], vec![2, 3]));
    let row = world.read(|_, banks| banks.primary.get("EquipMtrlSetParam").unwrap().row_uid(2));
    world.call("param/view/select-rows", json!({ "view": 0, "rows": [row], "mode": "Replace", "active": row }));
    assert_eq!(changes(None), (vec![0], vec![0, 1]));
}

#[test]
fn a_link_with_a_script_does_not_run_it() {
    let world = World::new();
    world.select("MaterialEx", &[0]);
    let changed = || {
        let steps = world.call("edit/steps", json!({ "editor": "param", "view": 0 }));
        (steps, world.read(|project, _| ParamEditor.unsaved(project).len()))
    };
    let before = changed();
    let script = "selection: materialId: = 7; selection: Name: = a/b;";
    let go = |link: &str| {
        let command: Vec<_> = link.split('/').collect();
        world.host.edit_project(world.id, |project| ParamEditor.navigate(project, &command)).unwrap();
    };
    go("menu/massEditRegex");
    go(&format!("menu/massEditRegex/{script}"));
    assert_eq!(changed(), before);
    // It would have changed something
    assert_eq!(world.call("param/mass-edit/apply", json!({ "view": 0, "script": script }))["changed"], 2);
    assert_ne!(changed(), before);
}

/// The commands are as `autofill.ts` writes them.
#[test]
fn commands_of_the_autofill_menu_are_read_as_they_are_meant() {
    let world = World::new();
    let named = || {
        world.read(|_, banks| {
            let rows = banks.primary.get("MaterialEx").unwrap().param().rows();
            rows.iter().find(|row| row.id == 200).unwrap().name.clone().unwrap_or_default()
        })
    };
    for (script, name) in [
        (r#"param MaterialEx: id 200: !materialId && Name: = "A\";"#, r"A\"),
        (r#"param MaterialEx: name A\\ : Name: replace "\":/;"#, "A/"),
        (r#"param MaterialEx: name A/: Name: = "$5";"#, "$5"),
    ] {
        let done = world.call("param/mass-edit/apply", json!({ "view": 0, "script": script }));
        assert_eq!((&done["outcome"], &*named()), (&json!("Success"), name), "{script}: {done}");
    }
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

    // Written by another program
    for (name, data) in [
        ("Little", [&[0xff, 0xfe][..], &encode_utf16("newvar é:1;", false)].concat()),
        ("Big", [&[0xfe, 0xff][..], &encode_utf16("newvar é:1;", true)].concat()),
        ("Marked", "\u{feff}newvar é:1;".into()),
    ] {
        let file = Path::new(&folder()).join(format!("{name}.txt"));
        fs::write(&file, data).unwrap();
        let scripts = world.task("param/scripts/list", Json::Null).unwrap();
        let script = scripts.as_array().unwrap().iter().find(|script| script["file"] == name).unwrap();
        assert_eq!(script["text"], "newvar é:1;\n", "{name}");
        fs::remove_file(file).unwrap();
    }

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
