mod animations;
mod bhv;
mod cutscenes;
mod emevd;
mod esd;
mod fx;
mod havok;
mod lua;
mod timeacts;

use super::support::World;
use sb_servers::mcp_host::scripts;
use serde_json::{json, Value};

#[test]
fn script_tools_have_linked_schemas_defaults_and_argument_order() {
    let world = World::with(scripts::register);
    let session = world.session();
    let actual = session.request("tools/list", Value::Null);
    let expected: Value = super::support::fixture("tools");
    let ours = actual["result"]["tools"].as_array().unwrap();
    let theirs = expected["tools"].as_array().unwrap();
    let groups: Vec<Value> = super::support::fixture("groups");
    for group in groups.iter().filter(|g| {
        matches!(
            g["Key"].as_str(),
            Some(
                "animations"
                    | "behaviors"
                    | "bhv"
                    | "havok"
                    | "cutscenes"
                    | "lua"
                    | "emevd"
                    | "esd"
                    | "fx"
                    | "timeacts"
            )
        )
    }) {
        for name in group["Tools"].as_array().unwrap() {
            if name.as_str().unwrap().starts_with("render_") {
                continue;
            }
            let actual = ours.iter().find(|tool| tool["name"] == *name).unwrap_or_else(|| panic!("missing {name}"));
            let expected = theirs.iter().find(|tool| tool["name"] == *name).unwrap();
            assert_eq!(actual, expected, "{name}");
            let keys = |tool: &Value| {
                tool["inputSchema"]["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>()
            };
            assert_eq!(keys(actual), keys(expected), "{name}");
        }
    }
}
