//! `tests/fixtures/search_massedit.json` is made by `parity-app/Generators/VisualModelSearchMassedit.cs`: searches of a small
//! model with what the C# finds, and mass edits with what it plans.

mod world;

use std::path::Path;

use base64::prelude::{Engine, BASE64_STANDARD};
use sb_assets::flver::flver2::Flver2;
use sb_contract::ProjectType;
use sb_io::SoulsFile;
use serde::Deserialize;
use serde_json::{json, Value as Json};
use world::*;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cases {
    model: String,
    /// `Name: Text 10`
    fields: Vec<String>,
    searches: Vec<Json>,
    edits: Vec<Json>,
}

fn cases() -> (World, Cases) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/search_massedit.json");
    let cases: Cases = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let model = Flver2::from_bytes(&BASE64_STANDARD.decode(&cases.model).unwrap()).unwrap();
    let world = World::of(ProjectType::SDT, &[("chr/c1000.chrbnd.dcx", binder(&[("c1000", model)]))], &[]);
    world.show(0, "c1000").unwrap().unwrap();
    (world, cases)
}

fn texts(world: &World, source: &str, args: Json) -> Vec<String> {
    world.rows(source, args).into_iter().map(|row| row.cells[0].clone()).collect()
}

fn condition(of: &Json) -> Json {
    json!({ "field": of["Field"], "comparison": of["Comparison"], "value": of["Value"], "value2": of["Value2"] })
}

fn strings(of: &Json) -> Vec<String> {
    serde_json::from_value(of.clone()).unwrap()
}

#[test]
fn searches_find_the_same() {
    let (world, cases) = cases();
    for case in &cases.searches {
        let query = json!({ "model": "", "object": case["Object"], "field": condition(case), "exact": case["Exact"] });
        let run = json!({ "view": 0, "mode": "Local", "scope": "CurrentModel", "list": null, "query": query });
        let state: Json = world.task("model/search/run", run).unwrap();
        let found = match &state["run"] {
            Json::Null => Vec::new(),
            run => texts(&world, "model/search", json!({ "view": 0, "mode": "Local", "run": run })),
        };
        assert_eq!(found, strings(&case["Found"]), "{case}");
    }
}

#[test]
fn mass_edits_plan_the_same() {
    let (world, cases) = cases();
    let find = |kind: &Json, object: &Json, exact: &Json, conditions: Vec<Json>| -> Json {
        let query = json!({
            "scope": "CurrentModel", "list": null, "model": "", "kind": kind, "object": object,
            "conditions": conditions, "exact": exact,
        });
        world.task("model/mass-edit/find", json!({ "view": 0, "query": query })).unwrap()
    };
    let all = find(&Json::Null, &json!(""), &json!(false), Vec::new());
    let fields = all["found"]["fields"].as_array().unwrap().iter();
    let fields = fields.map(|field| {
        let text = |name: &str| field[name].as_str().unwrap().to_owned();
        format!("{}: {} {}", text("path"), text("kind"), field["count"])
    });
    assert_eq!(fields.collect::<Vec<_>>(), cases.fields);

    for case in &cases.edits {
        let conditions = case["Conditions"].as_array().unwrap().iter().map(condition).collect();
        let state = find(&case["Kind"], &case["Object"], &case["Exact"], conditions);
        let found = texts(&world, "model/mass-edit/matches", json!({ "view": 0, "id": state["found"]["id"] }));
        assert_eq!(found, strings(&case["Found"]), "{case}");

        let steps = case["Steps"].as_array().unwrap().iter().map(|step| {
            json!({ "field": step["Field"], "operator": step["Operator"], "value": step["Value"], "value2": step["Value2"] })
        });
        let steps: Vec<_> = steps.collect();
        let state: Json = world.call("model/mass-edit/plan", json!({ "view": 0, "steps": steps })).unwrap();
        let plan = &state["plan"];
        let changes = texts(&world, "model/mass-edit/changes", json!({ "view": 0, "id": plan["id"] }));
        assert_eq!(changes, strings(&case["Changes"]), "{case}");
        let skips = plan["skips"].as_array().unwrap().iter();
        let skips = skips.map(|skip| format!("{} {}", skip["count"], skip["reason"].as_str().unwrap()));
        assert_eq!(skips.collect::<Vec<_>>(), strings(&case["Skips"]), "{case}");
        assert_eq!((&plan["objects"], &plan["unchanged"]), (&case["Objects"], &case["Unchanged"]), "{case}");
    }
}
