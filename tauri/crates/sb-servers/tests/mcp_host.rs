//! `tests/fixtures/mcp_host` is made by `parity-app/Generators/CoreMcpHost.cs`: what the C# program's server answers, with
//! a small project of Sekiro. The rest is what the Rust server does with clients and settings that do something else.

mod mcp_data;
mod mcp_scene;
mod mcp_scripts;
mod support;

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs, thread};

use sb_contract::*;
use sb_core::app_host::{log, Projects};
use sb_edit::Edit;
use sb_project::vfs::ProjectFiles;
use sb_servers::mcp_host::*;
use serde::Deserialize;
use serde_json::{json, Value};

use support::*;

#[test]
fn bindings() {
    assert_bindings("sb-servers/mcp_host", sb_servers::mcp_host::register);
}

/// Tools and editors that later packages will have, as empty ones.
struct Later(&'static str, Vec<&'static str>);

impl ToolSource for Later {
    fn group(&self) -> Option<&'static str> {
        Some(self.0)
    }

    fn tools(&self) -> Vec<Tool> {
        self.1.iter().map(|name| Tool::reads(name, "", "").runs(|_| Ok(Value::Null))).collect()
    }

    fn resources(&self) -> Vec<Resource> {
        let uris: &[_] = match self.0 {
            "params" => &["smithbox://params/{param}", "smithbox://reference/mass-edit"],
            "emevd" => &["smithbox://emevd/instructions"],
            "esd" => &["smithbox://esd/{kind}"],
            "timeacts" => &["smithbox://timeacts/events"],
            _ => &[],
        };
        let resource = |uri: &&'static str| Resource {
            uri,
            name: "name",
            title: "Title",
            description: "",
            mime_type: "text/markdown",
            read: |call| match call.trimmed("param") {
                Some("none") => Err(ToolError::new("No such param.")),
                param => Ok(format!("about {}", param.unwrap_or("nothing"))),
            },
        };
        uris.iter().map(resource).collect()
    }
}

impl EditorPart for Later {
    fn name(&self) -> &'static str {
        self.0
    }

    fn id(&self) -> &'static str {
        self.0
    }

    fn require(&self, _: &Project) -> ToolResult<()> {
        Err(ToolError::new("Not in this project."))
    }

    fn history(&self, _: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(HistoryId { editor: self.0, view: 0 })
    }

    fn words(&self) -> (&'static str, &'static str) {
        ("later", "later file(s)")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Group {
    key: String,
    loc_key: String,
    tools: Vec<String>,
}

/// All that is in the C# program and not here yet.
fn later(r: &mut Registry) {
    for group in fixture::<Vec<Group>>("groups") {
        let names = group.tools.into_iter().filter(|name| name != "find_row_references");
        let names = names.map(|name| &*name.leak()).collect();
        r.service::<dyn ToolSource>(Arc::new(Later(group.key.leak(), names)));
    }
    let is_missing = |name: &str| !["params", "text"].contains(&name);
    for (name, _) in EDITORS.iter().filter(|(name, _)| is_missing(name)) {
        r.service::<dyn EditorPart>(Arc::new(Later(name, Vec::new())));
    }
    r.service::<dyn ToolSource>(Arc::new(Captures));
}

struct Captures;

impl ToolSource for Captures {
    fn group(&self) -> Option<&'static str> {
        None
    }

    fn tools(&self) -> Vec<Tool> {
        Later("", vec!["compare_captures", "list_captures"]).tools()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    project: Option<String>,
    settings: Option<Value>,
    offered: Option<Vec<String>>,
    call: Option<String>,
    #[serde(default)]
    arguments: Value,
    /// Of a tool that another package has.
    only_here: Option<bool>,
    #[serde(default)]
    answer: Value,
    #[serde(default)]
    value: Value,
}

impl Step {
    /// What the Rust server answers instead, on purpose.
    fn change(&mut self, tool: &str, ours: &Value) {
        if tool == "get_status" {
            if let Some(Value::Array(groups)) = self.value.pointer_mut("/toolGroups") {
                groups.retain(|group| group == "params");
            }
            // In C#, a param stays unsaved after everything was undone
            if let Some(Value::Object(unsaved)) = self.value.pointer_mut("/unsaved") {
                unsaved.retain(|editor, _| editor != "params" || ours["unsaved"][editor].is_array());
            }
        }
        // The C# program forgets to name these steps
        if self.value["undone"] == "(unnamed action)" {
            let is_text = self.arguments["editor"] != "params";
            assert_eq!(ours["undone"].as_str().unwrap().starts_with("AI edit: revert GoodsName.fmg"), is_text);
            assert_eq!(ours["undone"] == "Reset Param to Vanilla", !is_text);
            self.value["undone"] = ours["undone"].clone();
        }
    }
}

/// Where the answers differ, by tool and arguments: names of files are found in any case, as in the archives and on
/// Windows, and neither a file is a folder nor a number an alias type.
fn is_different(tool: &str, arguments: &Value) -> bool {
    match tool {
        "list_files" => ["/CHR", "/chr/c3000.chrbnd.dcx"].iter().any(|folder| arguments["folder"] == *folder),
        "get_file_info" => arguments["path"] == "/CHR/C3010.chrbnd.dcx",
        "list_aliases" => ["1", "99", "Characters,Assets"].iter().any(|kind| arguments["type"] == *kind),
        "compare_vanilla" | "revert_to_vanilla" if arguments["editor"] == "text" => {
            let is_other_language = arguments["file"].as_str().is_some_and(|file| file.starts_with("msg/frafr"));
            // Of several entries with the same ID, C# compares all with the game's last one
            let is_repeated =
                arguments["fmg"] == "Twice.fmg" && !["500", "700"].iter().any(|id| arguments["item"] == *id);
            is_other_language || is_repeated
        }
        _ => false,
    }
}

#[test]
fn tools_answer_like_those_of_the_c_sharp_program() {
    let world = World::new();
    let session = world.session();
    let known = session.tools();
    let folder = serde_json::to_string(&world.folder.0).unwrap();
    let mut wrong = Vec::new();
    for (index, mut step) in fixture::<Vec<Step>>("calls").into_iter().enumerate() {
        match step.project.as_deref() {
            Some("loading") => {
                let guid = Some(world.guid.clone());
                world.host.shared.update(|projects: &mut Projects| projects.loading = guid);
            }
            Some("ready") => {
                world.host.shared.update(|projects: &mut Projects| projects.loading = None);
                world.open();
            }
            _ => {}
        }
        if let Some(settings) = step.settings.take() {
            world.set(settings);
        }
        if let Some(mut offered) = step.offered.take() {
            offered.retain(|tool| known.contains(tool));
            assert_eq!(session.tools(), offered);
        }
        let Some(tool) = step.call.take() else { continue };
        let mut params = json!({ "name": tool });
        if !step.arguments.is_null() {
            params["arguments"] = step.arguments.clone();
        }
        if step.only_here == Some(true) {
            let answer = session.request("tools/call", params);
            assert_eq!(answer["error"], json!({ "code": -32602, "message": format!("Unknown tool: '{tool}'") }));
            continue;
        }
        let call = || {
            let mut answer = session.request("tools/call", params.clone());
            let text = answer.get_mut("result").and_then(|result| result.pointer_mut("/content/0/text"));
            let json = text.filter(|text| text.as_str().unwrap().starts_with('{'));
            let value = json.map(|json| {
                let text =
                    json.take().as_str().unwrap().replace(folder.trim_matches('"'), "<temp>").replace(r"\\", "/");
                *json = "".into();
                serde_json::from_str(&text).unwrap()
            });
            (Value::Object(answer), value.unwrap_or(Value::Null))
        };
        let (mut answer, mut value) = call();
        while value["status"] == "unknown (being compared; ask again)" {
            thread::sleep(Duration::from_millis(5));
            (answer, value) = call();
        }
        step.change(&tool, &value);
        // The folder separator of Windows
        step.value = serde_json::from_str(&step.value.to_string().replace(r"\\", "/")).unwrap();
        let is_same = answer == step.answer && value == step.value;
        if is_same == is_different(&tool, &step.arguments) {
            let (arguments, their_answer, their_value) = (step.arguments, step.answer, step.value);
            wrong.push(format!(
                "{index} {tool} {arguments}\n  C#   {their_answer} {their_value}\n  Rust {answer} {value}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_file_of_many_gigabytes() {
    use std::io::{Seek, Write};
    let world = World::new();
    world.open();
    let session = world.session();
    let path = world.folder.0.join("game/Big.bdt");
    let mut file = fs::File::create(&path).unwrap();
    // Takes no time, because nothing is written
    let size = i64::from(i32::MAX) + 17;
    file.set_len(size as u64).unwrap();
    let mut starts_with = |head: &[u8; 4]| {
        file.rewind().unwrap();
        file.write_all(head).unwrap();
    };

    starts_with(b"TEST");
    let read = |offset: i32| session.value("read_file", json!({ "path": "/Big.bdt", "offset": offset, "length": 4 }));
    // An offset can't be larger, as in the C# program
    for (offset, content) in [(0, "00000000: 54 45 53 54 "), (i32::MAX, "7FFFFFFF: 00 00 00 00 ")] {
        let expected = json!({
            "path": "/Big.bdt", "size": size, "offset": offset, "length": 4, "more": true, "mode": "hex",
            "content": content
        });
        assert_eq!(read(offset), expected);
    }
    let info = || session.value("get_file_info", json!({ "path": "/Big.bdt" }));
    let expected = json!({
        "path": "/Big.bdt", "source": "loose", "status": "Unchanged", "size": size, "magic": "TEST"
    });
    assert_eq!(info(), expected);

    // Only what has to be read as a whole is refused
    let too_large = "/Big.bdt is larger than 2 GB, which is too much to read at once.";
    let refused = |tool: &str| (format!("An error occurred invoking '{tool}': {too_large}"), true);
    let entry = json!({ "path": "/Big.bdt", "entry": "a" });
    starts_with(b"BND4");
    assert_eq!(read(0)["content"], "00000000: 42 4E 44 34 ");
    assert_eq!(info()["containerError"], too_large);
    assert_eq!(session.tool("read_file", entry.clone()), refused("read_file"));
    starts_with(b"DCX\0");
    for tool in ["read_file", "get_file_info"] {
        assert_eq!(session.tool(tool, entry.clone()), refused(tool));
        assert_eq!(session.tool(tool, json!({ "path": "/Big.bdt" })), refused(tool));
    }

    starts_with(b"TEST");
    fs::rename(&path, world.folder.0.join("project/Big.bdt")).unwrap();
    let info = info();
    assert_eq!((&info["source"], &info["status"]), (&json!("project"), &json!("unknown (larger than 2 GB)")));
}

#[test]
fn texts_of_other_languages_and_with_the_same_id() {
    let world = World::new();
    // Damaged, which shows when somebody asks for it
    for name in ["project/msg/deude/item.msgbnd.dcx", "game/msg/itait/item.msgbnd.dcx"] {
        let path = world.folder.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"BND4").unwrap();
    }
    let files = [("project/msg/frafr", "project/msg/itait"), ("game/msg/frafr", "game/msg/deude")];
    for (from, to) in files.map(|(from, to)| (world.folder.0.join(from), world.folder.0.join(to))) {
        fs::create_dir_all(&to).unwrap();
        fs::copy(from.join("item.msgbnd.dcx"), to.join("item.msgbnd.dcx")).unwrap();
    }
    world.open();
    let session = world.session();
    let of = |file: &str, fmg: &str| json!({ "editor": "text", "file": file, "fmg": fmg });
    let compare = |file: &str, fmg: &str| session.value("compare_vanilla", of(file, fmg))["modified"].clone();
    let revert = |file: &str, fmg: &str| {
        let answer = session.value("revert_to_vanilla", of(file, fmg));
        (answer["entriesReverted"].clone(), answer["entriesRestored"].clone())
    };

    // C# only reads the game's copy when the user opens the file, and says that the game doesn't have it
    let french = "msg/frafr/item.msgbnd.dcx";
    assert_eq!(compare(french, "10"), json!([{ "id": 200, "text": "autre bouclier", "vanilla": "bouclier" }]));
    assert_eq!(revert(french, "10"), (json!(1), json!(0)));
    assert_eq!(compare(french, "10"), json!([]));
    for (language, whose) in [("deude", ""), ("itait", "The game's ")] {
        let (text, is_error) = session.tool("compare_vanilla", of(&format!("/msg/{language}/item.msgbnd.dcx"), "10"));
        let problem = format!("{whose}/msg/{language}/item.msgbnd.dcx can't be read. Check the Smithbox log.");
        assert_eq!((text, is_error), (format!("An error occurred invoking 'compare_vanilla': {problem}"), true));
    }

    // The first with an ID is compared with the first of the game, and so on. C# takes the game's last for all, so that it
    // would also change the first text of 500, which is as in the game
    let (items, changed) = ("msg/engus/item.msgbnd.dcx", json!("changed"));
    let both = json!([
        { "id": 500, "text": changed, "vanilla": "second" }, { "id": 600, "text": changed, "vanilla": "first" }
    ]);
    assert_eq!(compare(items, "Twice.fmg"), both);
    let one = |id: &str| {
        let mut arguments = of(items, "Twice.fmg");
        arguments["item"] = id.into();
        let answer = session.value("compare_vanilla", arguments);
        ["status", "current", "vanilla"].map(|key| answer[key].as_str().unwrap_or_default().to_owned())
    };
    assert_eq!(one("600"), ["modified", "changed", "first"]);
    assert_eq!(revert(items, "Twice.fmg"), (json!(2), json!(0)));
    assert_eq!((one("500"), one("600")), (["unchanged", "first", "first"].map(str::to_owned), one("500")));
    // One step
    let undone = session.value("undo", json!({ "editor": "text" }));
    assert_eq!(undone["undone"], "AI edit: revert Twice.fmg to vanilla");
    assert_eq!(compare(items, "Twice.fmg"), both);
}

#[test]
fn an_editor_without_a_part_says_so() {
    let world = World::new();
    world.open();
    let session = world.session();
    let missing = "This version of Smithbox doesn't have the part for the Map Editor yet.";
    for (tool, arguments) in [
        ("undo", json!({ "editor": "map" })),
        ("save", json!({ "target": "maps" })),
        ("run_checks", json!({ "editor": "maps" })),
        ("compare_vanilla", json!({ "editor": "maps", "file": "m10_00_00_00" })),
        ("revert_to_vanilla", json!({ "editor": "maps", "file": "m10_00_00_00", "item": "c3000_0001" })),
    ] {
        assert_eq!(session.tool(tool, arguments), (format!("An error occurred invoking '{tool}': {missing}"), true));
    }
}

#[test]
fn the_user_can_undo_what_a_tool_did() {
    let world = World::new();
    world.open();
    let session = world.session();
    let unsaved = || session.value("get_status", json!({}))["unsaved"].clone();
    let revert = json!({ "editor": "params", "file": "Bullet", "item": "101" });
    session.value("revert_to_vanilla", revert.clone());
    assert_eq!(unsaved(), json!({ "params": ["Bullet"] }));
    let project = world.host.shared.get::<Projects>().selected;
    let call = |name: &str| {
        let args = json!({ "editor": "param", "view": 0 });
        world.host.call(Call { name: name.to_owned(), project, args }).unwrap();
    };
    call("edit/undo");
    assert_eq!(unsaved(), json!({}));
    call("edit/redo");
    assert_eq!(unsaved(), json!({ "params": ["Bullet"] }));
    assert_eq!(
        session.value("undo", json!({ "editor": "params" })),
        json!({ "undone": "AI edit: revert Bullet row 101 to vanilla" })
    );
}

#[test]
fn the_log_reads_like_that_of_the_c_sharp_program() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Case {
        arguments: Value,
        answer: Value,
        value: Value,
    }
    const CATEGORY: &str = "sb_servers::CoreMcpHost";
    log::init();
    let world = World::alone();
    let session = world.session();
    let before = session.value("get_recent_logs", json!({ "limit": 1 }))["next"].as_u64().unwrap();
    tracing::debug!(target: CATEGORY, "First \"message\"");
    tracing::info!(target: CATEGORY, "Second message");
    tracing::warn!(target: CATEGORY, "Third message");
    tracing::error!(target: CATEGORY, details = "InvalidOperationException: the reason", "Fourth message");
    for case in fixture::<Vec<Case>>("logs") {
        let mut arguments = case.arguments.clone();
        arguments["since"] = (before + arguments["since"].as_u64().unwrap()).into();
        if case.answer["result"]["isError"] == true {
            let text = case.answer["result"]["content"][0]["text"].as_str().unwrap().to_owned();
            assert_eq!(session.tool("get_recent_logs", arguments), (text, true));
            continue;
        }
        let mut value = session.value("get_recent_logs", arguments);
        value["next"] = (value["next"].as_u64().unwrap() - before).into();
        for message in value["messages"].as_array_mut().unwrap() {
            message["seq"] = (message["seq"].as_u64().unwrap() - before).into();
            assert_eq!(message["time"].as_str().unwrap().len(), "12:34:56".len());
            message["time"] = "".into();
            assert_eq!(message["category"], CATEGORY);
            message["category"] = "Smithbox.Parity.CoreMcpHostFixtures.CoreMcpHost".into();
        }
        assert_eq!(value, case.value, "{}", case.arguments);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Exchange {
    name: String,
    method: String,
    path: Option<String>,
    /// "known" or "unknown", with a session.
    with: Option<String>,
    headers: HashMap<String, String>,
    body: Option<String>,
    status: u16,
    content_type: Option<String>,
    new_session: bool,
    messages: Vec<Value>,
    text: Option<String>,
}

#[test]
fn clients_of_each_protocol_version_see_what_the_c_sharp_program_shows() {
    let world = World::with(later);
    let session = world.session();
    let differences = [
        ("other version header", 200, None),
        ("no tool", 200, Some(-32602)),
        // Only the texts, which come from the libraries
        ("no session", 400, Some(-32000)),
        ("no session, no version", 400, Some(-32000)),
        ("accept", 406, Some(-32000)),
        ("get without session", 400, Some(-32000)),
        ("no json", 400, Some(-32700)),
        ("batch", 400, Some(-32600)),
        ("newest without headers", 400, Some(-32020)),
        ("newest without meta", 400, Some(-32602)),
        ("newest initialize", 200, Some(-32022)),
        ("newest ping", 404, Some(-32601)),
    ];
    let mut wrong = Vec::new();
    for exchange in fixture::<Vec<Exchange>>("protocol") {
        let mut headers: Vec<_> = exchange.headers.iter().map(|(name, value)| (&**name, &**value)).collect();
        match exchange.with.as_deref() {
            Some("known") => headers.push(("Mcp-Session-Id", &session.id)),
            Some(_) => headers.push(("Mcp-Session-Id", "nothing")),
            None => {}
        }
        let path = exchange.path.as_deref().unwrap_or("/mcp");
        let reply = world.client().send(&exchange.method, path, &headers, &exchange.body.unwrap_or_default());
        let text = if reply.messages.is_empty() { Some(reply.text) } else { None };
        // Later it is only an echo
        let new_session = if exchange.with.is_none() { reply.session.is_some() } else { exchange.new_session };
        if let Some((name, status, code)) = differences.iter().find(|(name, ..)| *name == exchange.name) {
            assert_eq!((reply.status, reply.messages[0]["error"]["code"].as_i64()), (*status, *code), "{name}");
            continue;
        }
        let theirs =
            (exchange.status, &exchange.content_type, exchange.new_session, &exchange.messages, &exchange.text);
        let ours = (reply.status, &reply.content_type, new_session, &reply.messages, &text);
        if theirs != ours {
            wrong.push(format!("{}\n  C#   {theirs:?}\n  Rust {ours:?}", exchange.name));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn all_that_is_listed_reads_like_that_of_the_c_sharp_program() {
    let world = World::new();
    let session = world.session();
    let theirs: Value = fixture("tools");
    let ours = session.request("tools/list", Value::Null);
    for tool in ours["result"]["tools"].as_array().unwrap() {
        let same = theirs["tools"].as_array().unwrap().iter().find(|other| other["name"] == tool["name"]);
        let same = same.unwrap();
        assert_eq!(tool, same);
        // In this order a model reads them
        let names = |tool: &Value| -> Vec<String> {
            tool["inputSchema"]["properties"].as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(names(tool), names(same));
    }
    let prompts = session.request("prompts/list", Value::Null);
    let names: Vec<_> = prompts["result"]["prompts"].as_array().unwrap().iter().map(|prompt| &prompt["name"]).collect();
    assert_eq!(names, ["review_changes"]);
    assert_eq!(session.request("resources/list", Value::Null)["result"], json!({ "resources": [] }));
    assert_eq!(session.request("resources/templates/list", Value::Null)["result"], json!({ "resourceTemplates": [] }));

    let world = World::with(later);
    let session = world.session();
    let theirs: Value = fixture("prompts");
    assert_eq!(session.request("prompts/list", Value::Null)["result"], theirs["List"]);
    for prompt in theirs["Get"].as_array().unwrap() {
        let answer =
            session.request("prompts/get", json!({ "name": prompt["Name"], "arguments": prompt["Arguments"] }));
        assert_eq!(Value::Object(answer), prompt["Answer"]);
    }
    for (group, (key, name)) in fixture::<Vec<Group>>("groups").iter().zip(GROUPS) {
        assert_eq!((&*group.key, &*group.loc_key), (key, name));
    }
}

#[test]
fn resources() {
    let world = World::with(later);
    let session = world.session();
    let theirs: Value = fixture("resources");
    let read = |uri: &str| Value::Object(session.request("resources/read", json!({ "uri": uri })));
    assert_eq!(read("smithbox://nothing"), theirs["Unknown"]);
    let text = |uri: &str| {
        json!({ "result": { "contents": [{
        "uri": uri, "mimeType": "text/markdown",
        "text": if uri.ends_with("%20Param") { "about Some Param" } else { "about nothing" }
    }] } })
    };
    for uri in ["smithbox://params/Some%20Param", "smithbox://reference/mass-edit"] {
        assert_eq!(read(uri), text(uri));
    }
    // As the C# server says that no project is open
    let error = json!({ "error": { "code": -32603, "message": "No such param." } });
    assert_eq!(read("smithbox://params/none"), error);
    assert_eq!(theirs["WithoutProject"]["error"]["code"], error["error"]["code"]);
    for uri in ["smithbox://params/", "smithbox://params/a/b", "smithbox://params"] {
        assert_eq!(read(uri)["error"]["code"], -32002);
    }
    let count = |method: &str, key: &str| session.request(method, Value::Null)["result"][key].as_array().unwrap().len();
    assert_eq!((count("resources/list", "resources"), count("resources/templates/list", "resourceTemplates")), (3, 2));
}

const REVERT: &str = r#"{ "editor": "params", "file": "Bullet", "item": "101" }"#;

fn revert_call(id: u32) -> String {
    let arguments: Value = serde_json::from_str(REVERT).unwrap();
    message(id, "tools/call", json!({ "name": "revert_to_vanilla", "arguments": arguments }))
}

#[test]
fn a_call_that_waited_only_does_what_is_still_wanted() {
    let world = World::new();
    world.open();
    let session = world.session();
    let (port, project) = (world.port, world.project());
    let steps = || {
        let steps = |project: &Project| Ok(project.steps(ed_param::edit_core::HISTORY).undo.len());
        world.host.read_project(project, steps).unwrap()
    };
    // What a call answers during which this happens
    let waiting = |tool: &str, arguments: Value, happens: &dyn Fn()| {
        let hold = world.hold();
        thread::scope(|scope| {
            let call = scope.spawn(move || Client::new(port).initialize().tool(tool, arguments));
            thread::sleep(Duration::from_millis(100));
            happens();
            drop(hold);
            let (text, is_error) = call.join().unwrap();
            assert!(is_error, "{text}");
            text
        })
    };
    let revert = || serde_json::from_str::<Value>(REVERT).unwrap();

    let text = waiting("revert_to_vanilla", revert(), &|| world.set(json!({ "Mcp_Allow_Edits": false })));
    assert!(text.contains("Edits are turned off in Smithbox"), "{text}");
    world.set(json!({ "Mcp_Allow_Edits": true }));
    assert_eq!(steps(), 0);

    let select = |id: Option<ProjectId>| world.host.shared.update(|projects: &mut Projects| projects.selected = id);
    let text = waiting("revert_to_vanilla", revert(), &|| select(None));
    assert!(text.contains("No project is open in Smithbox"), "{text}");
    select(Some(project));
    assert_eq!(steps(), 0);

    let hold = world.hold();
    let start = std::time::Instant::now();
    session.leave(&revert_call(77), || start.elapsed() > Duration::from_millis(100));
    let cancelled = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 77 } });
    assert_eq!(session.post(&cancelled.to_string()).status, 202);
    // It is only noted by then. The next message comes after it
    session.request("ping", Value::Null);
    drop(hold);
    thread::sleep(Duration::from_millis(50));
    assert_eq!(steps(), 0);

    session.value("revert_to_vanilla", revert());
    let text = waiting("save", json!({ "target": "params" }), &|| world.set(json!({ "Mcp_Allow_Saving": false })));
    assert!(text.contains("Saving is turned off in Smithbox"), "{text}");
    assert_eq!(session.value("get_status", json!({}))["unsaved"], json!({ "params": ["Bullet"] }));
    session.value("undo", json!({ "editor": "params" }));

    let hold = world.hold();
    let start = std::time::Instant::now();
    session.leave(&revert_call(78), || start.elapsed() > Duration::from_millis(100));
    world.set(json!({ "Mcp_Enable_Server": false }));
    world.wait_for(false);
    drop(hold);
    thread::sleep(Duration::from_millis(50));
    assert_eq!(steps(), 0);
}

#[test]
fn a_call_that_waits_too_long_is_given_up() {
    let world = World::new();
    world.open();
    world.host.shared.update(|limits: &mut Limits| limits.wait = Duration::from_millis(100));
    let session = world.session();
    let hold = world.hold();
    let late = "Smithbox did not respond in time. It may be busy (loading, saving or showing a dialog). Try again.";
    for tool in ["get_status", "find_row_references", "revert_to_vanilla"] {
        let mut arguments: Value = serde_json::from_str(REVERT).unwrap();
        (arguments["param"], arguments["id"]) = ("Bullet".into(), 101.into());
        assert_eq!(session.tool(tool, arguments), (format!("An error occurred invoking '{tool}': {late}"), true));
    }
    drop(hold);
    thread::sleep(Duration::from_millis(50));
    assert_eq!(session.value("get_status", json!({}))["unsaved"], json!({}));
}

#[test]
fn the_server_doesn_t_wait_for_the_project() {
    let world = World::new();
    world.open();
    let session = world.session();
    let tools = session.tools();
    let hold = world.hold();
    // As they were, because nobody knows better
    assert_eq!(session.tools(), tools);
    world.set(json!({ "Mcp_Tool_Groups": { "params": "Off" } }));
    let start = std::time::Instant::now();
    for running in [false, true, false] {
        thread::sleep(Duration::from_millis(20));
        world.set(json!({ "Mcp_Enable_Server": running }));
        world.wait_for(running);
    }
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    assert!(!is_reachable(world.port));
    drop(hold);
}

#[test]
fn a_save_during_which_somebody_edits() {
    let world = World::new();
    world.open();
    let session = world.session();
    let row = |file: &str| json!({ "editor": "params", "file": file, "item": "101" });
    session.value("revert_to_vanilla", row("Bullet"));
    let files = |project: &Project| Ok(project.parts.get::<ProjectFiles>()?.clone());
    let files = world.host.read_project(world.project(), files).unwrap();
    let port = world.port;
    let is_first = AtomicBool::new(true);
    files.before_write(move |_| {
        if is_first.swap(false, SeqCst) {
            let edit = move || Client::new(port).initialize().value("revert_to_vanilla", row("AtkParam_Npc"));
            thread::spawn(edit).join().unwrap();
        }
        Ok(())
    });
    let saved = session.value("save", json!({ "target": "params" }));
    assert_eq!(saved, json!({ "params": "Saved 1 modified param(s)." }));
    assert_eq!(session.value("get_status", json!({}))["unsaved"], json!({ "params": ["AtkParam_Npc"] }));

    files.before_write(|_| Err(AppError::refused("no space left")));
    let revert = json!({ "editor": "text", "file": "msg/engus/item.msgbnd.dcx", "fmg": "10" });
    session.value("revert_to_vanilla", revert);
    let saved = session.value("save", json!({ "target": "all" }));
    let texts = "1 text file(s) not saved: /msg/engus/item.msgbnd.dcx. Check the Smithbox log.";
    assert_eq!(saved, json!({ "params": "The param save failed. Check the Smithbox log.", "text": texts }));
}

fn is_reachable(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

#[test]
fn the_server_follows_the_settings() {
    let world = World::without_server(|_| {});
    let url = |port: u16| format!("http://127.0.0.1:{port}/mcp");
    let status = world.status();
    assert_eq!(
        (&status["running"], &status["error"], &status["url"]),
        (&false.into(), &Value::Null, &url(22730).into())
    );
    assert_eq!(status["groups"], json!([{ "key": "params", "nameKey": "PREF_Mcp_Group_Params" }]));

    sb_servers::mcp_host::start(&world.host, "3.0.0");
    world.set(json!({ "Mcp_Port": world.port }));
    thread::sleep(Duration::from_millis(50));
    assert!(!is_reachable(world.port), "it is off");
    world.set(json!({ "Mcp_Enable_Server": true }));
    world.wait_for(true);
    let session = world.session();
    let mut listener = session.listen();
    assert!(std::net::TcpStream::connect(("127.0.0.2", world.port)).is_err(), "only this address");

    let other = free_port();
    world.set(json!({ "Mcp_Port": other }));
    wait_until("the server moves", || world.status()["url"] == url(other) && is_reachable(other));
    assert!(!is_reachable(world.port));
    assert!(listener.is_ended());
    Client::new(other).initialize();

    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    world.set(json!({ "Mcp_Port": port }));
    wait_until("the port is refused", || world.status()["error"].is_string());
    let status = world.status();
    assert!(status["error"].as_str().unwrap().contains(&port.to_string()));
    assert_eq!((&status["running"], &status["url"]), (&false.into(), &url(port).into()));
    assert!(!is_reachable(other));

    world.set(json!({ "Mcp_Port": 70000 }));
    wait_until("the port is wrong", || world.status()["error"].as_str().unwrap().contains("70000"));
    world.set(json!({ "Mcp_Port": other }));
    world.wait_for(true);
    assert_eq!(world.status()["error"], Value::Null);
    world.set(json!({ "Mcp_Enable_Server": false }));
    world.wait_for(false);
    assert!(!is_reachable(other));
}

#[test]
fn the_server_ends_with_the_program() {
    let world = World::new();
    let port = world.port;
    let session = world.session();
    let mut listener = session.listen();
    drop(world);
    assert!(listener.is_ended());
    wait_until("the port is free", || !is_reachable(port));
}

#[test]
fn clients_hear_when_the_tools_change() {
    let world = World::new();
    world.open();
    let (one, other) = (world.session(), world.session());
    let mut listeners = [one.listen(), other.listen()];
    let has = |session: &Session| session.tools().contains(&"find_row_references".to_owned());
    // Neither of these offers other tools
    world.set(json!({ "Mcp_Allow_Edits": false }));
    world.set(json!({ "Mcp_Tool_Groups": { "params": "On" } }));
    for listener in &mut listeners {
        assert_eq!(listener.next(Duration::from_millis(100)), None);
    }
    assert!(has(&one) && has(&other));
    for (mode, offered) in [("Off", false), ("Auto", true)] {
        world.set(json!({ "Mcp_Tool_Groups": { "params": mode } }));
        for listener in &mut listeners {
            let changed = listener.next(LONG).expect("nothing was said");
            assert_eq!(changed["method"], "notifications/tools/list_changed");
        }
        assert_eq!((has(&one), has(&other)), (offered, offered));
    }
}

#[test]
fn only_programs_of_this_computer_are_answered() {
    let world = World::new();
    let ping = message(1, "initialize", initialize_params("2025-06-18"));
    let status = |header: &str, value: &str| world.client().send("POST", "/mcp", &[(header, value)], &ping).status;
    let port = world.port;
    for host in ["evil.example", "127.0.0.1.evil.example", "192.168.0.1", "localhost.evil.example", "0.0.0.0"] {
        assert_eq!(status("Host", &format!("{host}:{port}")), 403, "{host}");
    }
    for host in ["localhost", "127.0.0.1", "[::1]", "LOCALHOST"] {
        assert_eq!(status("Host", &format!("{host}:{port}")), 200, "{host}");
    }
    for origin in ["https://evil.example", "http://localhost.evil.example", "null", "file://", "http://192.168.0.1:80"]
    {
        assert_eq!(status("Origin", origin), 403, "{origin}");
    }
    for origin in ["http://localhost:5173", "http://localhost", "https://127.0.0.1:8443", "http://[::1]:80"] {
        assert_eq!(status("Origin", origin), 200, "{origin}");
    }
    // Before anything else, whatever is asked
    let get = world.client().send("GET", "/mcp", &[("Origin", "https://evil.example")], "");
    assert_eq!(get.status, 403);

    // Without the header at all
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(LONG)).unwrap();
    let length = ping.len();
    let request =
        format!("POST /mcp HTTP/1.0\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{ping}");
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.split(' ').nth(1).unwrap();
    assert!(["400", "403"].contains(&status), "{answer}");

    let large = "x".repeat(30_000_001);
    assert_eq!(world.client().send("POST", "/mcp", &[], &large).status, 413);
    assert_eq!(world.client().send("POST", "/mcp", &[], &large[..1_000_000]).status, 400);
}

/// The status that the server answers to a request whose body doesn't come.
fn stalled(port: u16, host: &str, length: usize) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(LONG)).unwrap();
    let request = format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nContent-Length: {length}\r\n\r\n{{");
    stream.write_all(request.as_bytes()).unwrap();
    let mut status = [0; 12];
    stream.read_exact(&mut status).unwrap();
    String::from_utf8(status.to_vec()).unwrap()
}

#[test]
fn a_request_that_never_ends() {
    let world = World::new();
    // Whoever may not ask hears it before anything is read
    world.host.shared.update(|limits: &mut Limits| limits.request = Duration::MAX);
    assert_eq!(stalled(world.port, "evil.example", 29_000_000), "HTTP/1.1 403");
    world.host.shared.update(|limits: &mut Limits| limits.request = Duration::from_millis(50));
    assert_eq!(stalled(world.port, "localhost", 100), "HTTP/1.1 408");
}

#[test]
fn clients_that_leave_their_sessions_behind() {
    let world = World::new();
    world.host.shared.update(|limits: &mut Limits| limits.sessions = 4);
    let is_there = |session: &Session| session.post(&message(1, "ping", Value::Null)).status == 200;
    // The one that listens is in use, however long ago it asked something
    let listening = world.session();
    let mut listener = listening.listen();
    let (asks_again, left, closed) = (world.session(), world.session(), world.session());
    assert_eq!(closed.client.send("DELETE", "/mcp", &closed.headers(), "").status, 200);
    let after_closed = world.session();
    assert!(is_there(&asks_again));
    let new = world.session();
    assert_eq!(left.post(&message(1, "ping", Value::Null)).status, 404);
    for session in [&listening, &asks_again, &after_closed, &new] {
        assert!(is_there(session));
    }
    world.set(json!({ "Mcp_Tool_Groups": { "params": "Off" } }));
    assert_eq!(listener.next(LONG).unwrap()["method"], "notifications/tools/list_changed");
}

/// What tools can do that none of the core tools does.
#[derive(Default)]
struct Odd {
    running: AtomicU32,
    is_over: AtomicBool,
    was_cancelled: AtomicBool,
}

struct OddTools(Arc<Odd>);

impl ToolSource for OddTools {
    fn group(&self) -> Option<&'static str> {
        None
    }

    fn tools(&self) -> Vec<Tool> {
        let odd = self.0.clone();
        let slow = Tool::reads("slow", "", "").runs(move |call| {
            odd.running.fetch_add(1, SeqCst);
            while !odd.is_over.load(SeqCst) && !call.is_cancelled() {
                thread::sleep(Duration::from_millis(2));
            }
            odd.was_cancelled.fetch_or(call.is_cancelled(), SeqCst);
            odd.running.fetch_sub(1, SeqCst);
            Ok(json!({ "slow": true }))
        });
        let progress = Tool::reads("progress", "", "").runs(|call| {
            call.progress("a", Some(0.5));
            for text in ["b", "b", "c"] {
                call.progress(text, None);
            }
            Ok(json!({}))
        });
        let panics = Tool::reads("panics", "", "").runs(|call| -> ToolResult<Value> { panic!("{}", call.text("why")) });
        let fails =
            Tool::reads("fails", "", "").runs(|_| -> ToolResult<Value> { Err(AppError::internal("C:/secret").into()) });
        let picture =
            Tool::reads("picture", "", "").runs(|_| Ok(Reply::picture(vec![1, 2, 3, 4], json!({ "shows": 1 }))));
        vec![slow, progress, panics, fails, picture]
    }
}

#[test]
fn a_client_that_leaves_and_one_that_cancels() {
    let odd = Arc::<Odd>::default();
    let tools = OddTools(odd.clone());
    let world = World::with(|r| r.service::<dyn ToolSource>(Arc::new(tools)));
    let (one, other) = (world.session(), world.session());
    let is_running = || odd.running.load(SeqCst) == 1;
    let ends = || wait_until("the tool ends", || !is_running());
    let slow = |id: u32| message(id, "tools/call", json!({ "name": "slow" }));

    one.leave(&slow(101), is_running);
    // It goes on, and holds up nobody
    assert_eq!(other.value("get_status", json!({}))["smithboxVersion"], "3.0.0");
    assert_eq!(one.value("get_status", json!({}))["smithboxVersion"], "3.0.0");
    odd.is_over.store(true, SeqCst);
    ends();
    assert!(!odd.was_cancelled.load(SeqCst));

    odd.is_over.store(false, SeqCst);
    one.leave(&slow(102), is_running);
    let cancelled = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 102 } });
    assert_eq!(one.post(&cancelled.to_string()).status, 202);
    ends();
    assert!(odd.was_cancelled.load(SeqCst));

    // Nor does one that runs keep the server from stopping
    one.leave(&slow(103), is_running);
    world.set(json!({ "Mcp_Enable_Server": false }));
    world.wait_for(false);
    odd.is_over.store(true, SeqCst);
    ends();
}

#[test]
fn what_tools_can_answer() {
    let world = World::with(|r| r.service::<dyn ToolSource>(Arc::new(OddTools(Arc::default()))));
    let session = world.session();
    for name in ["panics", "fails"] {
        assert_eq!(session.tool(name, json!({})), (format!("An error occurred invoking '{name}'."), true));
    }
    let picture = session.request("tools/call", json!({ "name": "picture" }));
    let image = json!({ "type": "image", "data": "AQIDBA==", "mimeType": "image/png" });
    assert_eq!(picture["result"]["content"], json!([image, { "type": "text", "text": r#"{"shows":1}"# }]));

    let params = json!({ "name": "progress", "_meta": { "progressToken": "p" } });
    let reply = session.post(&message(9, "tools/call", params));
    let steps: Vec<_> = reply.messages.iter().filter(|message| message["method"] == "notifications/progress").collect();
    let step = |index: usize| steps[index]["params"].clone();
    assert_eq!(step(0), json!({ "progressToken": "p", "progress": 0.5, "total": 1.0, "message": "a" }));
    // Its steps, when it doesn't know how far it is, and none for a text that the client has
    assert_eq!(step(1), json!({ "progressToken": "p", "progress": 1.0, "message": "b" }));
    assert_eq!(step(2), json!({ "progressToken": "p", "progress": 2.0, "message": "c" }));
    assert_eq!((steps.len(), &reply.messages.last().unwrap()["id"]), (3, &json!(9)));
}

/// An editor of a later package, with its data loaded.
struct Maps;

impl EditorPart for Maps {
    fn name(&self) -> &'static str {
        "maps"
    }

    fn id(&self) -> &'static str {
        "map"
    }

    fn require(&self, _: &Project) -> ToolResult<()> {
        Ok(())
    }

    fn history(&self, _: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(HistoryId { editor: "map", view: 0 })
    }

    fn words(&self) -> (&'static str, &'static str) {
        ("map", "map(s)")
    }

    fn check(&self, call: &ToolCall) -> ToolResult<Checked> {
        let file = call.trimmed("file").ok_or_else(|| ToolError::new("Give a map."))?.to_owned();
        let issue = |is_error: bool| Issue {
            severity: if is_error {
                sb_servers::mcp_host::IssueSeverity::Error
            } else {
                sb_servers::mcp_host::IssueSeverity::Warning
            },
            file: Some(file.clone()),
            location: None,
            kind: "Name".to_owned(),
            message: "A name is there twice".to_owned(),
        };
        Ok(Checked { files: vec![file.clone()], issues: vec![issue(false), issue(true)] })
    }

    fn compare(&self, call: &ToolCall) -> ToolResult<Value> {
        Ok(json!({ "same": call.text("item") }))
    }
}

#[test]
fn an_editor_registers_its_part() {
    let world = World::with(|r| {
        r.service::<dyn EditorPart>(Arc::new(Maps));
        r.service::<dyn ToolSource>(Arc::new(Later("maps", vec!["list_maps"])));
    });
    world.open();
    let session = world.session();
    assert!(session.tools().contains(&"list_maps".to_owned()));
    let status = session.value("get_status", json!({}));
    assert_eq!((&status["editors"]["maps"], &status["toolGroups"]), (&true.into(), &json!(["params", "maps"])));
    assert_eq!(session.value("save", json!({ "target": "all" }))["maps"], "No unsaved map changes.");
    let compared = session.value("compare_vanilla", json!({ "editor": "map", "file": "m10", "item": "c0000" }));
    assert_eq!(compared, json!({ "same": "c0000" }));
    let checked = session.value("run_checks", json!({ "editor": "maps", "file": "m10" }));
    assert_eq!((&checked["errors"], &checked["warnings"]), (&json!(1), &json!(1)));
    for (tool, arguments, text) in [
        ("undo", json!({ "editor": "maps" }), "There is nothing to undo."),
        ("run_checks", json!({ "editor": "maps" }), "Give a map."),
        (
            "revert_to_vanilla",
            json!({ "editor": "maps", "file": "m10" }),
            "Reverting maps isn't available here yet. The user can revert it in Smithbox's maps editor.",
        ),
    ] {
        assert_eq!(session.tool(tool, arguments).0, format!("An error occurred invoking '{tool}': {text}"));
    }
}

/// The bridge as a client starts it, line by line.
struct Bridge {
    process: Child,
    lines: Receiver<String>,
}

impl Bridge {
    fn start(arguments: &[&str]) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_smithbox-mcp"));
        if let Ok(other) = std::env::var("OTHER_BRIDGE") {
            command = Command::new("dotnet");
            command.arg(other);
        }
        command.args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut process = command.spawn().unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        let (sender, lines) = channel();
        thread::spawn(move || output.lines().map_while(std::io::Result::ok).try_for_each(|line| sender.send(line)));
        Self { process, lines }
    }

    fn write(&mut self, message: &str) {
        self.process.stdin.as_mut().unwrap().write_all(format!("{message}\n").as_bytes()).unwrap();
    }

    fn read(&self) -> Value {
        serde_json::from_str(&self.lines.recv_timeout(LONG).expect("the bridge says nothing")).unwrap()
    }

    fn ask(&mut self, message: &str) -> Value {
        self.write(message);
        self.read()
    }

    fn close_input(&mut self) {
        self.process.stdin = None;
    }

    /// The exit code and what it wrote for the user.
    fn end(&mut self) -> (Option<i32>, String) {
        let start = std::time::Instant::now();
        let status = loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                break status;
            }
            assert!(start.elapsed() < LONG, "the bridge doesn't end");
            thread::sleep(Duration::from_millis(5));
        };
        let mut text = String::new();
        self.process.stderr.take().unwrap().read_to_string(&mut text).unwrap();
        (status.code(), text)
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

#[test]
fn the_bridge_passes_messages_on() {
    let odd = Arc::<Odd>::default();
    let tools = OddTools(odd.clone());
    let world = World::with(|r| r.service::<dyn ToolSource>(Arc::new(tools)));
    world.open();
    let mut bridge = Bridge::start(&["--port", &world.port.to_string()]);
    let answer = bridge.ask(&message(0, "initialize", initialize_params("2025-06-18")));
    assert_eq!((&answer["id"], &answer["result"]["serverInfo"]["name"]), (&json!(0), &json!("Smithbox")));
    bridge.write(INITIALIZED);
    let tools = bridge.ask(&message("a", "tools/list", Value::Null));
    assert_eq!((&tools["id"], tools["result"]["tools"].as_array().unwrap().len()), (&json!("a"), 19));
    // An error of the server
    let unknown = bridge.ask(&message(2, "tools/call", json!({ "name": "nothing" })));
    assert_eq!(unknown["error"], json!({ "code": -32602, "message": "Unknown tool: 'nothing'" }));
    // Nobody waits for an answer to a line that is no message
    bridge.write("{");
    bridge.write("");
    // What the server says by itself
    world.set(json!({ "Mcp_Tool_Groups": { "params": "Off" } }));
    assert_eq!(bridge.read()["method"], "notifications/tools/list_changed");

    // A client can cancel a call that runs, and ask something else
    bridge.write(&message(3, "tools/call", json!({ "name": "slow" })));
    wait_until("the tool runs", || odd.running.load(SeqCst) == 1);
    assert_eq!(bridge.ask(&message(4, "ping", Value::Null))["id"], 4);
    bridge.write(
        &json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 3 } }).to_string(),
    );
    wait_until("the tool ends", || odd.running.load(SeqCst) == 0);
    bridge.close_input();
    assert_eq!(bridge.end(), (Some(0), "This isn't a message: {\n".to_owned()));
}

#[test]
fn the_bridge_keeps_the_order_of_calls() {
    let odd = Arc::<Odd>::default();
    let tools = OddTools(odd.clone());
    let world = World::with(|r| r.service::<dyn ToolSource>(Arc::new(tools)));
    world.open();
    let mut bridge = Bridge::start(&["--port", &world.port.to_string()]);
    let undo = |id: u32| message(id, "tools/call", json!({ "name": "undo", "arguments": { "editor": "params" } }));
    // As a client that writes them all into a pipe. An undo without an edit before it fails
    let mut lines = vec![message(0, "initialize", initialize_params("2025-06-18")), INITIALIZED.to_owned()];
    for id in (1..40).step_by(2) {
        lines.extend([revert_call(id), undo(id + 1)]);
    }
    bridge.write(&lines.join("\n"));
    assert_eq!(bridge.read()["id"], 0);
    for id in 1..=40 {
        let answer = bridge.read();
        assert_eq!((&answer["id"], &answer["result"]["isError"]), (&json!(id), &Value::Null), "{answer}");
    }

    // The rest passes by, and what is cancelled while it waits doesn't happen
    bridge.write(&message(41, "tools/call", json!({ "name": "slow" })));
    bridge.write(&revert_call(42));
    bridge.write(&message(43, "tools/call", json!({ "name": "get_status" })));
    wait_until("the tool runs", || odd.running.load(SeqCst) == 1);
    let cancel =
        |id: u32| json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": id } });
    bridge.write(&cancel(42).to_string());
    assert_eq!(bridge.ask(&message(44, "ping", Value::Null))["id"], 44);
    bridge.write(&cancel(41).to_string());
    let answer = bridge.read();
    let status: Value = serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((&answer["id"], &status["unsaved"]), (&json!(43), &json!({})));
    bridge.close_input();
    assert_eq!(bridge.end(), (Some(0), String::new()));
}

const UNREACHABLE: &str = "Start Smithbox, open a project, and turn on Settings > System > MCP Server > Enable MCP \
    Server (the port must match).";

#[test]
fn the_bridge_without_smithbox() {
    let port = free_port();
    let mut bridge = Bridge::start(&["--url", &format!("http://127.0.0.1:{port}/mcp")]);
    let answer = bridge.ask(&message(7, "initialize", initialize_params("2025-06-18")));
    let text = answer["error"]["message"].as_str().unwrap().to_owned();
    assert_eq!((&answer["id"], &answer["error"]["code"]), (&json!(7), &json!(-32603)));
    assert!(text.starts_with(&format!("Could not reach Smithbox at http://127.0.0.1:{port}/mcp (")), "{text}");
    assert!(text.ends_with(UNREACHABLE), "{text}");
    let (code, written) = bridge.end();
    assert_eq!((code, written.trim_end()), (Some(1), &*text));

    let (code, text) = Bridge::start(&["--port", "x"]).end();
    let usage = "Usage: Smithbox.Mcp [--port <port>] [--url <http://127.0.0.1:port/mcp>]";
    assert_eq!((code, text.replace('\r', "")), (Some(2), format!("Invalid port 'x'.\n{usage}\n")));
}

#[test]
fn the_bridge_ends_with_smithbox() {
    let odd = Arc::<Odd>::default();
    let tools = OddTools(odd.clone());
    let world = World::with(|r| r.service::<dyn ToolSource>(Arc::new(tools)));
    let start = || {
        let mut bridge = Bridge::start(&["--port", &world.port.to_string()]);
        bridge.ask(&message(0, "initialize", initialize_params("2025-06-18")));
        bridge.write(INITIALIZED);
        bridge.ask(&message(1, "ping", Value::Null));
        bridge
    };
    let (mut busy, mut idle, mut late) = (start(), start(), start());
    busy.write(&message(2, "tools/call", json!({ "name": "slow" })));
    wait_until("the tool runs", || odd.running.load(SeqCst) == 1);
    world.set(json!({ "Mcp_Enable_Server": false }));
    world.wait_for(false);
    // One that waits for an answer hears of it at once, another with its next message
    for answer in [busy.read(), idle.ask(&message(2, "ping", Value::Null))] {
        assert_eq!((&answer["id"], &answer["error"]["code"]), (&json!(2), &json!(-32603)));
        assert!(answer["error"]["message"].as_str().unwrap().ends_with(UNREACHABLE), "{answer}");
    }
    odd.is_over.store(true, SeqCst);
    world.set(json!({ "Mcp_Enable_Server": true }));
    world.wait_for(true);
    let answer = late.ask(&message(2, "ping", Value::Null));
    assert_eq!(answer["error"], json!({ "code": -32001, "message": "Session not found" }));
    for bridge in [&mut busy, &mut idle, &mut late] {
        assert_eq!(bridge.end().0, Some(1));
    }
}

#[test]
fn the_bridge_reads_a_pipe() {
    let world = World::new();
    let mut bridge = Bridge::start(&["--port", &world.port.to_string()]);
    let list = message(1, "tools/list", Value::Null);
    // All at once, and the last one without the end of the line
    let input = bridge.process.stdin.as_mut().unwrap();
    let first = message(0, "initialize", initialize_params("2025-06-18"));
    input.write_all(format!("{first}\n{INITIALIZED}\n{list}").as_bytes()).unwrap();
    bridge.close_input();
    assert_eq!(bridge.read()["id"], 0);
    assert_eq!(bridge.read()["result"]["tools"].as_array().unwrap().len(), 14);
    assert_eq!(bridge.end(), (Some(0), String::new()));
}

/// The capture mode with these arguments, in a folder of its own.
fn capture_in(folder: &TempFolder, arguments: &[&str]) -> Option<u8> {
    let _log = LOGGING.read_recursive();
    let root = ["--mcp-root".into(), folder.0.join("capture").into()];
    let arguments = arguments.iter().map(OsString::from).chain(root);
    capture(arguments, "3.0.0", |shared| Host::new(shared, registry(|_| {})))
}

/// What is in a folder.
fn tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    entries
        .flat_map(
            |path| if path.is_dir() { tree(&path) } else { BTreeMap::from([(path.clone(), fs::read(path).unwrap())]) },
        )
        .collect()
}

/// For the capture mode in a process of its own: whether the settings that it finds want loose files.
const CHILD: &str = "MCP_HOST_CAPTURE";

/// A user whose settings are read, but in whose folder nothing changes.
#[test]
fn the_capture_mode() {
    if let Ok(prefers_loose) = env::var(CHILD) {
        return the_capture_mode_of_a_user(prefers_loose == "true");
    }
    let user = TempFolder::new();
    let smithbox =
        user.0.join(if cfg!(target_os = "macos") { "Library/Application Support/Smithbox" } else { "Smithbox" });
    let write = |name: &str, text: &str| {
        let path = smithbox.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    let run = |prefers_loose: bool| {
        let before = tree(&user.0);
        let output = Command::new(env::current_exe().unwrap())
            .args(["the_capture_mode", "--exact", "--nocapture"])
            .envs(["LOCALAPPDATA", "XDG_DATA_HOME", "HOME"].map(|name| (name, &user.0)))
            .env(CHILD, prefers_loose.to_string())
            .env_remove("SMITHBOX_APP_DATA")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(tree(&user.0), before);
    };
    // Only Smithbox 2 was used so far
    write("Projects/a.json", "{}");
    write("Configuration/Configuration.json", r#"{"Project_VFS_Prefer_Loose_Files": true}"#);
    run(true);
    // Version 3 has settings that are damaged
    write("v3/Configuration/Configuration.json", "{");
    run(false);
}

fn the_capture_mode_of_a_user(prefers_loose: bool) {
    let folder = TempFolder::with_files();
    // The game's own files, as nobody changed them
    let game = folder.0.join("game");
    fs::write(folder.0.join("games.txt"), format!("ER: nowhere\r\nsdt : \"{}\" \r\n", game.display())).unwrap();
    let game_data = folder.0.join("games.txt").display().to_string();
    let port = free_port();
    let port_text = port.to_string();
    // It ends by itself when something here fails
    let end = ["--mcp-port", &port_text, "--mcp-idle-minutes", "0.2"];
    let arguments = [&["--mcp-capture", "SDT", "--game-data", &game_data][..], &end].concat();
    thread::scope(|scope| {
        let running = scope.spawn(|| capture_in(&folder, &arguments));
        wait_until("the server runs", || is_reachable(port) || running.is_finished());
        let session = Client::new(port).initialize();
        assert!(session.tools().contains(&"shutdown".to_owned()));
        let status = || session.value("get_status", json!({}));
        wait_until("the project is open", || status()["captureMode"] == "Ready");
        let status = status();
        assert_eq!(
            (&status["project"]["game"], &status["project"]["name"]),
            (&json!("SDT"), &json!("MCP Capture SDT"))
        );
        let allowed = ["allowEdits", "allowSaving", "allowFileAccess"].map(|key| status[key] == true);
        assert_eq!(allowed, [true, false, false]);
        let info = session.value("get_project_info", json!({}));
        assert_eq!(info["settings"]["preferLooseFiles"], prefers_loose);

        let row = json!({ "editor": "params", "file": "Bullet", "item": "100" });
        assert_eq!(session.value("compare_vanilla", row)["status"], "unchanged");
        let (text, _) = session.tool("save", json!({ "target": "params" }));
        assert!(text.ends_with("This is Smithbox's headless capture mode: saving is never allowed in it."), "{text}");
        assert_eq!(session.value("shutdown", json!({})), json!({ "closing": true }));
        assert_eq!(running.join().unwrap(), Some(0));
    });
    assert!(!is_reachable(port));
    let log = fs::read_to_string(folder.0.join("capture/mcp-capture.log")).unwrap();
    let ready = log.lines().find_map(|line| line.split_once("SDT: ready in ").map(|(_, t)| t));
    assert!(
        ready.is_some_and(|t| t.split_once(':').is_some_and(|(minutes, seconds)| {
            // Check the duration format independently of how fast the runner is.
            minutes.len() >= 2
                && minutes.bytes().all(|b| b.is_ascii_digit())
                && seconds.len() == 2
                && seconds.bytes().all(|b| b.is_ascii_digit())
                && seconds.parse::<u8>().is_ok_and(|n| n < 60)
        })) && log.trim_end().ends_with("Done"),
        "{log}"
    );
    // Also for a crash log
    assert_eq!(sb_settings::AppData::root(), folder.0.join("capture/.app"));
}

#[test]
fn the_capture_mode_that_can_t_start() {
    let folder = TempFolder::new();
    assert_eq!(capture(["--port", "5"].map(OsString::from).into_iter(), "", |_| unreachable!()), None);
    assert_eq!(capture_in(&folder, &["--mcp-capture", "SDT", "--mcp-port", "x"]), Some(2));
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    assert_eq!(capture_in(&folder, &["--mcp-capture", "SDT", "--mcp-port", &port]), Some(1));
    // Without a project it stays up, until nobody asks any more
    let port = free_port().to_string();
    let arguments = ["--mcp-capture", "SDT", "--mcp-port", &port, "--mcp-idle-minutes", "0.005"];
    assert_eq!(capture_in(&folder, &arguments), Some(1));
    let log = fs::read_to_string(folder.0.join("capture/mcp-capture.log")).unwrap();
    assert!(log.contains("No tool call for 0.005 minutes: closing"), "{log}");
}
