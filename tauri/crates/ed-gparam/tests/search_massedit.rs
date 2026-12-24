//! Searches and mass edits, compared with C# on made-up files, and what they do to a project.

mod world;

use base64::prelude::{Engine, BASE64_STANDARD};
use sb_contract::*;
use sb_scripts::gparam::GparamVersion;
use serde::Deserialize;
use serde_json::{json, Value as Json};
use world::{files, sample, World, MAP, OWN};

#[test]
fn bindings() {
    assert_bindings("ed-gparam/search_massedit", ed_gparam::search_massedit::register);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cases {
    files: Vec<FileCase>,
    searches: Vec<SearchCase>,
    edits: Vec<EditCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FileCase {
    name: String,
    data: String,
}

/// The first texts of a list, and a hash of all of them.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Listed {
    count: usize,
    first: Vec<String>,
    hash: String,
}

impl Listed {
    fn new(texts: &[String]) -> Self {
        let bytes = texts.iter().flat_map(|text| text.bytes().chain([b'\n']));
        let hash =
            bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
        Self { count: texts.len(), first: texts.iter().take(3).cloned().collect(), hash: format!("{hash:016x}") }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SearchCase {
    query: Json,
    found: Listed,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditCase {
    query: Json,
    found: Listed,
    steps: Json,
    changes: Listed,
    values: usize,
    field_count: usize,
    unchanged: usize,
    skips: Vec<SkipCase>,
    offset: String,
    copies: Option<Listed>,
    moved: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SkipCase {
    reason: String,
    rows: Listed,
}

/// The files of the fixture, which are the project's only ones.
fn csharp_world() -> (World, Cases) {
    let cases: Cases = serde_json::from_str(include_str!("fixtures/search_massedit/cases.json")).unwrap();
    let file = |file: &FileCase| {
        let path = format!("project/param/drawparam/{}.gparam.dcx", file.name);
        (path, BASE64_STANDARD.decode(&file.data).unwrap())
    };
    let files: Vec<_> = cases.files.iter().map(file).collect();
    (World::of(ProjectType::AC6, &files), cases)
}

trait Texts {
    fn texts(&self, name: &str, args: Json) -> Vec<String>;
}

impl Texts for World {
    fn texts(&self, name: &str, args: Json) -> Vec<String> {
        let rows = self.rows_of(&self.list_with(name, args));
        rows.iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }
}

#[test]
fn searches_as_in_csharp() {
    let (world, cases) = csharp_world();
    for (number, case) in cases.searches.iter().enumerate() {
        let args = json!({ "view": 0, "mode": "Global", "scope": "AllFiles", "query": case.query });
        let state = world.run("gparam/search/run", args).unwrap();
        let texts = world.texts("search", json!({ "view": 0, "mode": "Global", "run": state["run"] }));
        // The program lists the files of the game too, although they aren't there
        let texts: Vec<_> = texts.into_iter().filter(|text| text.starts_with("test_")).collect();
        assert_eq!(Listed::new(&texts), case.found, "{number}: {}\n{texts:#?}", case.query);
    }
}

#[test]
fn plans_as_in_csharp() {
    let (world, cases) = csharp_world();
    for (number, case) in cases.edits.iter().enumerate() {
        let context = || format!("{number}: {} {}", case.query, case.steps);
        let state = world.run("gparam/mass-edit/find", json!({ "view": 0, "query": case.query })).unwrap();
        let texts = world.texts("mass-edit/matches", json!({ "view": 0, "id": state["found"]["id"] }));
        assert_eq!(Listed::new(&texts), case.found, "{}", context());

        let plan = |edit: Json| world.call("gparam/mass-edit/plan", json!({ "view": 0, "edit": edit }))["plan"].clone();
        let planned = plan(json!({ "kind": "Edit", "steps": case.steps }));
        let id = &planned["id"];
        let changes = world.texts("mass-edit/changes", json!({ "view": 0, "id": id }));
        assert_eq!(Listed::new(&changes), case.changes, "{}\n{changes:#?}", context());
        let numbers = ["values", "fields", "unchanged"].map(|key| planned[key].as_u64().unwrap() as usize);
        assert_eq!(numbers, [case.values, case.field_count, case.unchanged], "{}", context());
        let reasons = planned["skips"].as_array().unwrap();
        // C# shows the names of its classes for the types that no game has
        let expected = |reason: &str| {
            let names = [
                ("UshortField", "Unsigned Short"),
                ("UlongField", "Unsigned Long"),
                ("LongField", "Signed Long"),
                ("DoubleField", "Double"),
            ];
            let start = "SoulsFormats.GPARAM+";
            names.iter().fold(reason.to_owned(), |text, (class, name)| text.replace(&format!("{start}{class}"), name))
        };
        assert_eq!(reasons.len(), case.skips.len(), "{}\n{reasons:?}", context());
        for (at, (reason, skip)) in reasons.iter().zip(&case.skips).enumerate() {
            assert_eq!(reason["reason"], expected(&skip.reason), "{}", context());
            let rows = world.texts("mass-edit/changes", json!({ "view": 0, "id": id, "skipped": at }));
            assert_eq!(Listed::new(&rows), skip.rows, "{}: {}", context(), skip.reason);
        }

        let planned = plan(json!({ "kind": "Duplicate", "offset": case.offset }));
        let copies = world.texts("mass-edit/changes", json!({ "view": 0, "id": planned["id"] }));
        assert_eq!(planned["problem"].is_null(), case.copies.is_some(), "{:?}", case.offset);
        if let Some(expected) = &case.copies {
            assert_eq!(Listed::new(&copies), *expected, "{}: {:?}", context(), case.offset);
            assert_eq!(planned["moved"], case.moved, "{}: {:?}", context(), case.offset);
        }
    }
}

fn query(change: Json) -> Json {
    let mut query = json!({
        "file": "", "group": "", "field": "", "exact": false,
        "value": { "part": "Value", "comparison": "Contains", "value": "", "value2": "" },
    });
    merge(&mut query, change);
    query
}

fn merge(into: &mut Json, change: Json) {
    match (into, change) {
        (Json::Object(into), Json::Object(change)) => {
            for (key, value) in change {
                merge(into.entry(key).or_insert(Json::Null), value);
            }
        }
        (into, change) => *into = change,
    }
}

fn mass_query(change: Json) -> Json {
    let mut query = json!({
        "target": "Values", "scope": "AllFiles", "file": "", "group": "", "field": "", "conditions": [], "exact": false,
    });
    merge(&mut query, change);
    query
}

impl World {
    fn search(&self, mode: &str, scope: &str, change: Json) -> (Json, Vec<String>) {
        let args = json!({ "view": 0, "mode": mode, "scope": scope, "query": query(change) });
        let state = self.run("gparam/search/run", args).unwrap();
        let texts = self.texts("search", json!({ "view": 0, "mode": mode, "run": state["run"] }));
        (state, texts)
    }

    fn find(&self, change: Json) -> Json {
        self.run("gparam/mass-edit/find", json!({ "view": 0, "query": mass_query(change) })).unwrap()
    }

    fn plan(&self, edit: Json) -> Json {
        self.call("gparam/mass-edit/plan", json!({ "view": 0, "edit": edit }))["plan"].clone()
    }

    fn step(&self, field: &str, operator: &str, value: &str) -> Json {
        let step = json!({ "field": field, "operator": operator, "value": value });
        self.plan(json!({ "kind": "Edit", "steps": [step] }))
    }

    fn apply(&self, plan: &Json) -> std::result::Result<Json, String> {
        self.run("gparam/mass-edit/apply", json!({ "view": 0, "plan": plan["id"] }))
    }

    fn click(&self, name: &str, args: Json, row: usize) -> Result<Json> {
        let list = self.list_with(name, args);
        self.try_call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": row }, "mode": "Replace" }))
    }

    fn state(&self) -> Json {
        self.call("gparam/mass-edit/state", json!({ "view": 0 }))
    }
}

#[test]
fn a_search_in_the_file_and_in_all() {
    let world = World::new();
    let error = world.run(
        "gparam/search/run",
        json!({ "view": 0, "mode": "Local", "scope": "SelectedFile", "query": query(json!({ "group": "sea" })) }),
    );
    assert_eq!(error.unwrap_err(), "Select a file to search.");

    // Alias and name, and what is found is what was asked for last
    let (state, texts) = world.search("Global", "SelectedFile", json!({ "file": "ashina outskirts" }));
    assert_eq!((texts[0].as_str(), &state["level"]), ("m11_00_0000", &json!("File")));
    let (_, texts) = world.search("Global", "AllFiles", json!({ "file": "m11", "group": "sea waves", "exact": true }));
    assert!(texts.is_empty(), "the file isn't \"m11\": {texts:?}");
    let (_, texts) = world.search("Global", "AllFiles", json!({ "group": "sea waves", "exact": true }));
    assert_eq!(texts, ["m11_00_0000  Sea Waves", "m11_00_9999  Sea Waves"]);

    world.show(MAP, 0, 1);
    let of_id = json!({ "value": { "part": "ID", "comparison": "Equals", "value": "3" } });
    let (state, texts) = world.search("Local", "SelectedField", of_id.clone());
    assert_eq!(texts, ["Sea Waves  >  depth  [3]  ID = 3", "Sea Waves  >  depth  [3]  ID = 3"]);
    assert_eq!((&state["listed"], &state["more"], &state["cancelled"]), (&json!(2), &json!(false), &json!(false)));
    assert_eq!(world.search("Local", "SelectedGroup", of_id).1.len(), 3);
    let shown =
        json!({ "view": 0, "mode": "Local", "run": state["run"], "search": "", "exact": false, "unique": true });
    assert_eq!(world.call("gparam/search/shown", shown), 0, "there was another search");

    // An open file is searched as it is, and another one shows that it isn't about it
    world.set(0, "Value", json!(["77.5"]));
    let (state, texts) = world.search("Global", "AllFiles", json!({ "value": { "value": "77" } }));
    assert_eq!(texts, ["m11_00_0000  Sea Waves  >  depth  [3]  = 77.5"]);
    assert_eq!(state["level"], "Value");
    world.show(OWN, 0, 1);
    let of = |mode: &str| world.call("gparam/search/state", json!({ "view": 0, "mode": mode }));
    assert!(of("Local").is_null() && !of("Global").is_null());
    world.call("gparam/search/clear", json!({ "view": 0, "mode": "Global" }));
    assert!(of("Global").is_null());
}

#[test]
fn only_the_first_of_each_value() {
    let world = World::new();
    let (state, texts) = world.search("Global", "AllFiles", json!({ "field": "depth", "value": { "value": "5" } }));
    assert_eq!(texts.len(), 5);
    let args =
        json!({ "view": 0, "mode": "Global", "run": state["run"], "unique": true, "search": "", "exact": false });
    let unique = world.texts("search", args.clone());
    assert_eq!(unique.len(), 3, "{unique:?}");
    assert_eq!(world.call("gparam/search/shown", args), 3);
}

#[test]
fn a_click_shows_the_result() {
    let world = World::new();
    let (state, texts) = world.search("Global", "AllFiles", json!({ "value": { "value": "2.5" } }));
    assert_eq!(texts.len(), 2);
    let args = json!({ "view": 0, "mode": "Global", "run": state["run"] });
    world.click("search", args.clone(), 1).unwrap();
    // The page opens the file then
    assert_eq!(world.panel()["file"]["name"], "m11_00_9999");
    world.run("gparam/view/open-file", json!({ "view": 0 })).unwrap();
    assert_eq!(
        (&world.panel()["group"]["name"], &world.panel()["field"]["key"]),
        (&json!("Sea Waves"), &json!("depth"))
    );
    let selected = |name: &str, args: &Json| {
        let rows = world.rows_of(&world.list_with(name, args.clone()));
        rows.iter().map(|row| row["selected"].as_bool().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(selected("values", &json!({ "view": 0 })), [false, true, false]);
    assert_eq!(selected("search", &args), [false, true]);

    // One that is deleted is found no more, but the file is shown
    world.call("gparam/values/delete", json!({ "view": 0 }));
    let error = world.click("search", args.clone(), 1).unwrap_err();
    assert_eq!(error.message, "The search result no longer exists. Search again.");
    world.undo();
    world.click("search", args, 1).unwrap();
}

#[test]
fn a_mass_edit_opens_the_files_and_is_one_step() {
    let world = World::new();
    let state = world.find(json!({ "field": "depth" }));
    let found = &state["found"];
    assert_eq!((&found["matches"], &found["fields"], &found["files"]), (&json!(6), &json!(2), &json!(2)));
    assert!(state["plan"].is_null() && found["choices"].is_null());

    let plan = world.step("Value", "Add", "10");
    assert_eq!((&plan["changes"], &plan["values"], &plan["fields"]), (&json!(6), &json!(6), &json!(2)));
    let state = world.apply(&plan).unwrap();
    assert_eq!(state["applied"], json!({ "action": "Edit", "count": 6, "stale": 0 }));
    assert!(state["plan"].is_null());
    world.show(MAP, 0, 1);
    assert_eq!(world.values(), [["3", "0", "19"], ["3", "6.5", "12.5"], ["10", "0", "13.5"]]);
    world.show(OWN, 0, 1);
    assert_eq!(world.values(), [["3", "0", "11.5"], ["3", "6.5", "12.5"], ["10", "0", "13.5"]]);

    // Nothing can be done with it a second time
    assert!(world.step("Value", "Add", "10").is_null());
    let error = world.run("gparam/mass-edit/delete", json!({ "view": 0, "found": state["found"]["id"] }));
    assert!(error.unwrap_err().starts_with("What is shown was just being replaced"));
    world.undo();
    assert_eq!(world.values()[0][2], "1.5");
    world.show(MAP, 0, 1);
    assert_eq!(world.values()[0][2], "9");
}

#[test]
fn what_changed_since_is_left_alone() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.find(json!({ "field": "depth" }));
    let plan = world.step("Value", "Set", "4");
    world.set(0, "Value", json!(["5"]));
    assert_eq!(world.apply(&plan).unwrap()["applied"], json!({ "action": "Edit", "count": 5, "stale": 1 }));
    assert_eq!(world.values().iter().map(|row| row[2].clone()).collect::<Vec<_>>(), ["5", "4", "4"]);
}

#[test]
fn values_are_copied_and_deleted() {
    let world = World::new();
    world.show(MAP, 0, 1);
    let state = world.find(json!({ "scope": "SelectedField" }));
    assert_eq!(state["found"]["matches"], 3);
    let plan = world.plan(json!({ "kind": "Duplicate", "offset": "7" }));
    assert_eq!((&plan["changes"], &plan["moved"]), (&json!(3), &json!(1)));
    assert_eq!(world.apply(&plan).unwrap()["applied"], json!({ "action": "Duplicate", "count": 3, "stale": 0 }));
    let ids = || world.values().iter().map(|row| format!("{} {}", row[0], row[1])).collect::<Vec<_>>();
    assert_eq!(ids(), ["3 0", "3 6.5", "10 0", "11 0", "10 6.5", "17 0"]);

    let above = json!([{ "part": "ID", "comparison": "Greater", "value": "9", "value2": "" }]);
    let state = world.find(json!({ "scope": "SelectedField", "conditions": above }));
    let state = world.run("gparam/mass-edit/delete", json!({ "view": 0, "found": state["found"]["id"] })).unwrap();
    assert_eq!(state["applied"], json!({ "action": "Delete", "count": 4, "stale": 0 }));
    assert_eq!(ids(), ["3 0", "3 6.5"]);
    world.undo();
    world.undo();
    assert_eq!(ids(), ["3 0", "3 6.5", "10 0"]);
}

#[test]
fn groups_and_fields_are_deleted() {
    let world = World::new();
    let state = world.find(json!({ "target": "Groups", "group": "sea" }));
    assert_eq!(state["found"]["matches"], 2);
    // Only values can be edited
    assert!(world.step("Value", "Set", "1").is_null());
    world.run("gparam/mass-edit/delete", json!({ "view": 0, "found": state["found"]["id"] })).unwrap();
    world.show(MAP, 0, 0);
    assert_eq!(world.cells("groups", 0), ["colors", "empty"]);
    world.undo();
    assert_eq!(world.cells("groups", 0), ["Sea Waves", "colors", "empty"]);

    world.show(MAP, 1, 0);
    let state = world.find(json!({ "target": "Fields", "scope": "SelectedGroup" }));
    assert_eq!(state["found"]["matches"], 2);
    let error = world.run(
        "gparam/mass-edit/find",
        json!({ "view": 0, "query": mass_query(json!({ "target": "Groups", "scope": "SelectedGroup" })) }),
    );
    assert!(error.is_err());
}

#[test]
fn another_selection_makes_it_stale() {
    let world = World::new();
    world.show(MAP, 0, 1);
    let error = world
        .run("gparam/mass-edit/find", json!({ "view": 0, "query": mass_query(json!({ "scope": "SelectedValues" })) }));
    assert_eq!(error.unwrap_err(), "Select one or more values to use this scope.");
    world.select("values", 1, "Replace");
    let state = world.find(json!({ "scope": "SelectedValues", "group": "not asked for" }));
    assert_eq!((&state["found"]["matches"], &state["found"]["stale"]), (&json!(1), &json!(false)));
    let plan = world.step("Value", "Set", "1");
    world.select("values", 0, "Replace");
    assert_eq!(world.state()["found"]["stale"], true);
    assert!(world.apply(&plan).unwrap_err().starts_with("The inputs or the selection changed"));
    world.select("values", 1, "Replace");
    world.apply(&plan).unwrap();
    // Those of another file aren't shown
    world.show(OWN, 0, 1);
    assert!(world.state()["found"].is_null());
}

#[test]
fn a_file_without_times_keeps_them() {
    let old = sb_io::SoulsFile::to_bytes(&sample(GparamVersion::V3)).unwrap();
    let mut files = files();
    files.push(("project/param/drawparam/m11_00_8888.gparam.dcx".to_owned(), old));
    let world = World::of(ProjectType::SDT, &files);
    world.find(json!({ "file": "8888", "field": "bytes" }));
    let plan = world.step("TimeOfDay", "Set", "5");
    assert_eq!(plan["skips"], json!([{ "reason": "The file has no times of day", "count": 1 }]));
    assert_eq!(plan["changes"], 0);
}

#[test]
fn a_closed_view_leaves_nothing() {
    let world = World::new();
    assert_eq!(world.call("gparam/view/open", Json::Null), 1);
    let args = json!({ "view": 1, "mode": "Global", "scope": "AllFiles", "query": query(json!({ "group": "sea" })) });
    world.run("gparam/search/run", args).unwrap();
    world.call("gparam/view/close", json!({ "view": 1 }));
    world.call("gparam/view/open", Json::Null);
    assert!(world.call("gparam/search/state", json!({ "view": 1, "mode": "Global" })).is_null());
}
