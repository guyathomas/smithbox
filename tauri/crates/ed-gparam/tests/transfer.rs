//! Copying, pasting, exporting and importing, compared with C# on made-up files.

mod world;

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};

use base64::prelude::{Engine, BASE64_STANDARD};
use sb_contract::services::platform::{MessageOptions, PickOptions, Platform};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_scripts::gparam::{Gparam, GparamVersion};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use world::{World, MAP, OWN};

#[test]
fn bindings() {
    assert_bindings("ed-gparam/transfer", ed_gparam::transfer::register);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cases {
    files: Vec<String>,
    copies: Vec<CopyCase>,
    texts: Vec<TextCase>,
    pastes: Vec<PasteCase>,
}

/// Places in the file. -1 is nothing.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Selected {
    group: i32,
    field: i32,
    rows: Vec<usize>,
}

/// Its text is the one with the same number.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CopyCase {
    file: usize,
    kind: String,
    selected: Selected,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TextCase {
    text: Option<String>,
    error: Option<String>,
    shown: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PasteCase {
    file: usize,
    text: usize,
    selected: Selected,
    modes: [String; 4],
    error: Option<String>,
    warning: Option<String>,
    description: Option<String>,
    after: Option<String>,
}

/// Only its clipboard is asked for.
#[derive(Default)]
struct Desk(Mutex<String>);

impl Platform for Desk {
    fn pick_file(&self, _: &PickOptions) -> Result<Option<String>> {
        unreachable!()
    }
    fn pick_files(&self, _: &PickOptions) -> Result<Option<Vec<String>>> {
        unreachable!()
    }
    fn pick_folder(&self, _: &PickOptions) -> Result<Option<String>> {
        unreachable!()
    }
    fn pick_save_path(&self, _: &PickOptions) -> Result<Option<String>> {
        unreachable!()
    }
    fn open_folder(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn reveal_file(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn open_link(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn message(&self, _: &MessageOptions) -> Result<()> {
        unreachable!()
    }
    fn confirm(&self, _: &MessageOptions) -> Result<bool> {
        unreachable!()
    }
    fn read_clipboard(&self) -> Result<String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn write_clipboard(&self, text: &str) -> Result<()> {
        text.clone_into(&mut self.0.lock().unwrap());
        Ok(())
    }
}

/// A project with a clipboard.
struct Desktop {
    world: World,
    desk: Arc<Desk>,
}

impl Desktop {
    fn new(world: World) -> Self {
        let desk = Arc::new(Desk::default());
        world.host.shared.provide::<dyn Platform>(desk.clone());
        Self { world, desk }
    }

    fn clipboard(&self) -> String {
        self.desk.0.lock().unwrap().clone()
    }

    fn select(&self, selected: &Selected) {
        for (list, at) in [("groups", selected.group), ("fields", selected.field)] {
            if at >= 0 {
                self.world.select(list, at as usize, "Replace");
            }
        }
        for (number, row) in selected.rows.iter().enumerate() {
            self.world.select("values", *row, if number == 0 { "Replace" } else { "Toggle" });
        }
    }

    fn load(&self, text: &str) -> std::result::Result<Json, String> {
        text.clone_into(&mut self.desk.0.lock().unwrap());
        self.world.run("gparam/transfer/load", json!({ "view": 0, "place": "Paste", "from": { "kind": "Clipboard" } }))
    }

    fn check(&self, mode: Option<i32>) -> Json {
        self.world.call("gparam/transfer/check", json!({ "view": 0, "place": "Paste", "mode": mode }))
    }

    /// What the file of the view would be saved as.
    fn file(&self) -> Gparam {
        let files = |project: &Project| -> Result<Gparam> {
            let shown = project.parts.get::<ed_gparam::ui::GparamViews>()?.get(0)?.shown(project)?;
            Ok(shown.doc.unwrap().to_gparam())
        };
        TaskContext::detached(&self.world.host, Some(self.world.id)).read(files).unwrap()
    }
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("fixtures/transfer/cases.json")).unwrap()
}

/// Nothing but one file, which the view shows.
fn with_file(data: &str) -> Desktop {
    let data = BASE64_STANDARD.decode(data).unwrap();
    let is_ds2 = Gparam::from_bytes(&data).unwrap().version == GparamVersion::V2;
    let (game, path) = match is_ds2 {
        true => (ProjectType::DS2S, "project/filter/m10.fltparam"),
        false => (ProjectType::ER, "project/param/drawparam/m10.gparam.dcx"),
    };
    let desktop = Desktop::new(World::of(game, &[(path.to_owned(), data)]));
    let at = desktop.world.cells("files", 2).iter().position(|name| name == "m10").unwrap();
    desktop.world.select("files", at, "Replace");
    desktop.world.run("gparam/view/open-file", json!({ "view": 0 })).unwrap();
    desktop
}

/// C# has no names of fields and no comments for a file of Dark Souls II, where this has empty ones. Both read them alike.
fn without_empty(json: Json) -> Json {
    match json {
        Json::Array(items) => items.into_iter().map(without_empty).collect(),
        Json::Object(members) => members
            .into_iter()
            .filter(|(name, value)| !(name == "Name" && value == "" || name == "Comments" && value == &json!([])))
            .map(|(name, value)| (name, without_empty(value)))
            .collect(),
        other => other,
    }
}

#[test]
fn copies_as_in_csharp() {
    let cases = cases();
    for (number, (case, text)) in cases.copies.iter().zip(&cases.texts).enumerate() {
        let desktop = with_file(&cases.files[case.file]);
        desktop.select(&case.selected);
        let copied = desktop.world.run("gparam/transfer/copy", json!({ "view": 0, "kind": case.kind }));
        assert_eq!(copied.as_ref().err(), case.error.as_ref(), "{number}");
        if copied.is_ok() {
            // It has the line breaks of the system
            let (copied, expected) = (desktop.clipboard().replace("\r\n", "\n"), text.text.clone().unwrap());
            if expected.contains(r#""Game": "DS2S""#) {
                let read = |text: &str| without_empty(serde_json::from_str(text).unwrap());
                assert_eq!(read(&copied), read(&expected), "{number}");
            } else {
                assert_eq!(copied, expected, "{number}");
            }
        }
    }
}

#[test]
fn texts_are_read_as_in_csharp() {
    let cases = cases();
    let desktop = with_file(&cases.files[0]);
    for (number, case) in cases.texts.iter().enumerate() {
        let text = case.text.as_deref().unwrap_or_default();
        let loaded = desktop.load(text);
        let start = "The clipboard doesn't hold GPARAM data: ";
        match (&case.error, loaded) {
            (None, Ok(loaded)) => {
                let shown = loaded["description"].as_str().unwrap().replace("the clipboard", "here");
                assert_eq!(Some(shown), case.shown, "{number}: {text}");
            }
            // What comes after it is another text in each program
            (Some(error), Err(message)) if error == "invalid" => {
                assert!(
                    message.starts_with(&format!("{start}The data couldn't be read: ")),
                    "{number}: {message}\n{text}"
                );
            }
            (Some(error), Err(message)) => assert_eq!(message, format!("{start}{error}"), "{number}: {text}"),
            (error, loaded) => panic!("{number}: {error:?}, but {loaded:?}\n{text}"),
        }
    }
}

#[test]
fn pastes_as_in_csharp() {
    let cases = cases();
    let mut opened = HashMap::new();
    for (number, case) in cases.pastes.iter().enumerate() {
        // Opening a project takes most of the time. Where nothing is selected in a list, it has to be new, though
        if case.selected.group < 0 || case.selected.field < 0 || case.selected.rows.is_empty() {
            opened.remove(&case.file);
        }
        let desktop = opened.entry(case.file).or_insert_with(|| with_file(&cases.files[case.file]));
        desktop.select(&case.selected);
        let before = desktop.file();
        let loaded = desktop.load(cases.texts[case.text].text.as_deref().unwrap()).unwrap();
        let mode = match (loaded["kind"].as_str().unwrap(), &case.modes) {
            ("Gparam", [mode, ..]) | ("Group", [_, mode, ..]) | ("Field", [_, _, mode, _]) | (_, [.., mode]) => mode,
        };
        let mode = match mode.as_str() {
            "ReplaceAll" | "MatchKey" | "InsertAfter" => 0,
            "Merge" | "AddMissing" | "ReplaceSelection" => 1,
            _ => 2,
        };
        let check = desktop.check(Some(mode));
        // C# repeats the type as it is in the text, and an old export has `Float` for `float`
        let lower = |text: Option<&str>| text.map(str::to_lowercase);
        assert_eq!(lower(check["error"].as_str()), lower(case.error.as_deref()), "{number}");
        let expected = json!([case.warning, case.description]);
        assert_eq!(json!([check["warning"], check["description"]]), expected, "{number}");

        let args = json!({ "view": 0, "place": "Paste", "id": loaded["id"], "mode": mode });
        let applied = desktop.world.try_call("gparam/transfer/apply", args);
        assert_eq!(applied.is_ok(), case.error.is_none(), "{number}: {applied:?}");
        let Some(after) = &case.after else { continue };
        let after = Gparam::from_bytes(&BASE64_STANDARD.decode(after).unwrap()).unwrap();
        let now = Gparam::from_bytes(&desktop.file().to_bytes().unwrap()).unwrap();
        assert_eq!(now, after, "{number}: {:?}", case.description);
        if desktop.file() != before {
            desktop.world.undo();
            assert_eq!(desktop.file(), before, "{number}");
        }
    }
}

#[test]
fn a_file_and_the_tool() {
    let desktop = Desktop::new(World::new());
    let world = &desktop.world;
    world.show(MAP, 0, 1);
    let path = world.folder.join("sea");
    let export = json!({ "view": 0, "kind": "Field", "path": path });
    let message = world.run("gparam/transfer/export", export).unwrap();
    let path = format!("{}.json", path.display());
    assert_eq!(message, format!("Exported field: {path}"));
    assert!(fs::read_to_string(&path).unwrap().contains("\"Key\": \"depth\""));

    let load = |path: &str| {
        let from = json!({ "kind": "File", "path": path });
        world.run("gparam/transfer/load", json!({ "view": 0, "place": "Tool", "from": from }))
    };
    let loaded = load(&path).unwrap();
    assert!(loaded["description"].as_str().unwrap().ends_with("Read from: the file sea.json"), "{loaded}");
    let items = json!({ "view": 0, "place": "Tool", "id": loaded["id"] });
    let items = world.rows_of(&world.list_with("transfer/items", items));
    assert_eq!(items.len(), 1);
    assert!(items[0]["cells"][0].as_str().unwrap().ends_with("(depth): Float, 3 value(s)"), "{items:?}");

    // It stays for other targets
    let apply = |id: &Json| {
        world.try_call("gparam/transfer/apply", json!({ "view": 0, "place": "Tool", "id": id, "mode": null }))
    };
    world.show(OWN, 1, 0);
    apply(&loaded["id"]).unwrap();
    assert_eq!(world.cells("fields", 1), ["floats", "bytes", "depth"]);
    world.show(OWN, 2, 0);
    apply(&loaded["id"]).unwrap();
    assert_eq!(world.cells("fields", 1), ["nothing", "depth"]);
    assert!(apply(&json!(0)).is_err());

    // What was loaded stays when the next one can't be read
    fs::write(&path, "{}").unwrap();
    assert!(load(&path).unwrap_err().starts_with(&format!("{path} can't be imported: ")));
    assert!(load("/nowhere").unwrap_err().starts_with("Failed to read /nowhere. "));
    let of_tool = json!({ "view": 0, "place": "Tool" });
    assert_eq!(world.call("gparam/transfer/loaded", of_tool.clone())["id"], loaded["id"]);
    world.run("gparam/transfer/copy-loaded", of_tool.clone()).unwrap();
    assert!(desktop.clipboard().contains("depth"));
    world.call("gparam/transfer/clear", of_tool.clone());
    assert!(world.call("gparam/transfer/loaded", of_tool).is_null());
}

#[test]
fn numbers_that_json_does_not_have() {
    let desktop = Desktop::new(World::new());
    desktop.world.show(MAP, 0, 1);
    desktop.world.set(0, "Value", json!(["NaN"]));
    desktop.world.select("values", 0, "Replace");
    let copied = desktop.world.run("gparam/transfer/copy", json!({ "view": 0, "kind": "Values" }));
    assert_eq!(copied.unwrap_err(), "A number in it is infinite or not a number, which JSON can't hold.");
}
