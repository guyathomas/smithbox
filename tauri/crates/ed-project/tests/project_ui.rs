use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::{env, fs};

use ed_project::project_ui;
use sb_contract::{assert_bindings, Call, ErrorCode, Host, ProjectId, Registry, Result, Shared};
use sb_core::app_host::testing::start_in;
use sb_core::app_host::{self, log};
use sb_settings::Settings;
use serde_json::{json, Value};

const ER: i32 = 8;

#[test]
fn bindings() {
    assert_bindings("ed-project/project_ui", project_ui::register);
}

/// The program with an empty list, and beside it a folder for a mod and one for the game.
struct Program {
    root: PathBuf,
    host: Arc<Host>,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn start() -> Program {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!("ed-project-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
    let root = env::temp_dir().join(name);
    for folder in ["app", "mod", "game", "mods"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    log::init();
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    registry.module("sb-core/app_host", app_host::register);
    registry.module("ed-project/project_ui", project_ui::register);
    let host = Host::new(Shared::default(), registry);
    start_in(&host, &root.join("app")).unwrap();
    Program { root, host }
}

impl Program {
    fn path(&self, name: &str) -> String {
        self.root.join(name).display().to_string()
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let file = self.root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    fn settings(&self, change: impl Fn(&mut Settings)) {
        self.host.shared.update(change);
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let call = Call { name: name.to_owned(), project: None, args };
        Ok(serde_json::from_str(&self.host.call(call)?.into_json()?)?)
    }

    fn task(&self, name: &str, args: Value) -> Result<Value> {
        let task = serde_json::from_value(self.call(name, args)?)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    fn new_project(&self, more: Value) -> Value {
        let mut new = json!({
            "game": ER, "name": "Mod", "projectPath": self.path("mod"), "dataPath": self.path("game"), "folderTag": "",
            "editorsOff": [],
        });
        new.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        new
    }

    fn create(&self, more: Value) -> String {
        guid(&self.task("project/create", self.new_project(more)).unwrap())
    }

    fn list(&self) -> Vec<Value> {
        self.call("project/list", Value::Null).unwrap()["projects"].as_array().unwrap().clone()
    }

    fn descriptor(&self, guid: &str) -> PathBuf {
        self.root.join(format!("app/Projects/{guid}.json"))
    }

    /// Field and key of each problem.
    fn check(&self, form: Value) -> (Value, Vec<(String, String)>) {
        let mut form = self.new_project(form);
        form.as_object_mut().unwrap().entry("guid").or_insert(Value::Null);
        let result = self.task("project/check", form).unwrap();
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let problems = result["problems"].as_array().unwrap().iter();
        let problems = problems.map(|problem| (text(&problem["field"]), text(&problem["key"]))).collect();
        (result, problems)
    }
}

fn guid(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

#[test]
fn a_new_project_is_the_file_of_the_c_sharp_program() {
    let program = start();
    let new = json!({ "name": "  Zoë's \"mod\" ", "folderTag": "a+b", "editorsOff": ["sound"] });
    let guid = program.create(new);
    let quoted = |text: &str| serde_json::to_string(text).unwrap();
    let expected = include_str!("fixtures/project_ui/created.json")
        .replace("00000000-0000-0000-0000-000000000000", &guid)
        .replace("\"PROJECT\"", &quoted(&program.path("mod")))
        .replace("\"DATA\"", &quoted(&program.path("game")));
    let written = fs::read_to_string(program.descriptor(&guid)).unwrap();
    assert_eq!(written.replace("\r\n", "\n"), expected.replace("\r\n", "\n"));
}

#[test]
fn create_open_and_remove() {
    let program = start();
    program.write("mod/note.txt", b"mine");
    let guid = program.create(json!({ "name": "" }));
    assert_eq!(program.list()[0]["configuration"]["name"], "mod", "the name of the folder");

    let id: ProjectId = serde_json::from_value(program.task("project/open", json!({ "guid": guid })).unwrap()).unwrap();
    assert_eq!(program.list()[0]["open"], json!(id));

    program.task("project/remove", json!({ "guid": guid, "discard": false })).unwrap();
    assert!(program.list().is_empty());
    assert!(!program.descriptor(&guid).exists());
    assert_eq!(fs::read(program.root.join("mod/note.txt")).unwrap(), b"mine", "the mod itself stays");
}

#[test]
fn what_is_wrong_is_refused() {
    let program = start();
    for wrong in [
        json!({ "game": 0 }),
        json!({ "dataPath": program.path("gone") }),
        json!({ "projectPath": program.path("gone") }),
        json!({ "projectPath": "" }),
        json!({ "editorsOff": ["nonsense"] }),
    ] {
        let error = program.task("project/create", program.new_project(wrong.clone())).unwrap_err();
        assert_eq!(error.code, ErrorCode::Invalid, "{wrong}");
    }
    assert!(program.list().is_empty());
}

#[test]
fn the_form_is_checked() {
    let program = start();
    let pair = |field: &str, key: &str| (field.to_owned(), key.to_owned());

    let (result, problems) = program.check(json!({ "dataPath": program.path("gone"), "game": 0 }));
    let missing = pair("DataPath", "PROJECT_Field_Data_Path_Not_Found");
    assert_eq!(problems, [pair("Game", "PROJECT_Field_Type_Missing"), missing]);
    assert_eq!((&result["hasDataFolder"], &result["hasProjectFolder"]), (&json!(false), &json!(true)));

    // A folder that is there but isn't the game's
    let (_, problems) = program.check(json!({}));
    assert!(problems.contains(&pair("DataPath", "PROJECT_Warning_No_Oodle")), "{problems:?}");
    // Dark Souls III has no Oodle
    let (_, problems) = program.check(json!({ "game": 5 }));
    assert!(!problems.iter().any(|(_, key)| key.contains("Oodle")), "{problems:?}");
    program.write("game/oo2core_6_win64.dll", b"");
    let (_, problems) = program.check(json!({}));
    let key = if cfg!(windows) { None } else { Some("PLATFORM_Oodle_Missing") };
    assert_eq!(problems.iter().map(|(_, key)| key.as_str()).find(|key| key.contains("Oodle")), key);

    // Another project with that folder, but not the project itself
    let guid = program.create(json!({}));
    let duplicate = pair("ProjectPath", "PROJECT_Configuration_Warning_Duplicate_Project_Path");
    assert!(program.check(json!({})).1.contains(&duplicate));
    assert!(!program.check(json!({ "guid": guid })).1.contains(&duplicate));
}

#[test]
fn a_folder_is_made_in_the_default_mod_folder() {
    let program = start();
    assert_eq!(program.check(json!({})).0["newFolder"], Value::Null);
    assert_eq!(program.task("project/create-folder", json!("Mod")).unwrap_err().code, ErrorCode::Refused);

    let mods = program.path("mods");
    program.settings(|settings| settings.project.Project_Default_Mod_Directory.clone_from(&mods));
    let folder = program.check(json!({})).0["newFolder"].clone();
    assert_eq!(program.task("project/create-folder", json!("Mod")).unwrap(), folder);
    assert_eq!(PathBuf::from(guid(&folder)), program.root.join("mods").join("Mod"));
    assert!(program.root.join("mods/Mod").is_dir());
}

#[test]
fn a_project_json_is_imported() {
    let program = start();
    let legacy = |name: &str, game: i32| {
        json!({ "ProjectName": name, "GameRoot": program.path("gone"), "GameType": game }).to_string()
    };
    program.write("mod/project.json", legacy("Old", 5).as_bytes());
    let id = guid(&program.task("project/import", json!(program.path("mod/project.json"))).unwrap());
    let listed = &program.list()[0]["configuration"];
    assert_eq!((&listed["guid"], &listed["name"]), (&json!(id), &json!("Old")));
    // Its game folder can be corrected afterwards
    assert_eq!(listed["dataPath"], json!(program.path("gone")));
    assert_eq!(PathBuf::from(guid(&listed["projectPath"])), program.root.join("mod"));

    program.write("mods/project.json", legacy("No game", 0).as_bytes());
    program.write("game/project.json", b"{ damaged");
    for file in ["mods/project.json", "game/project.json", "gone/project.json"] {
        program.task("project/import", json!(program.path(file))).unwrap_err();
    }
    assert_eq!(program.list().len(), 1);
}

#[test]
fn the_list_is_searched() {
    let program = start();
    let first = program.create(json!({ "name": "Convergence" }));
    program.create(json!({ "name": "Reforged" }));
    assert_eq!(program.call("project/search", json!({ "text": "converg", "exact": false })).unwrap(), json!([first]));
    assert_eq!(program.call("project/search", json!({ "text": "converg", "exact": true })).unwrap(), json!([]));
}

#[test]
fn profiles_for_me3() {
    let program = start();
    let guid = program.create(json!({}));
    let state = || program.task("project/me3", json!(guid)).unwrap();
    assert_eq!(state(), json!({ "isSupported": true, "profile": null, "hasFolder": false }));
    program.task("project/create-profile", json!(guid)).unwrap_err();

    let folder = program.path("mods");
    program.settings(|settings| settings.project.Project_ME3_Profile_Directory.clone_from(&folder));
    let profile = program.task("project/create-profile", json!(guid)).unwrap();
    assert_eq!(state(), json!({ "isSupported": true, "profile": profile, "hasFolder": true }));
}

#[test]
fn a_review_cannot_follow_a_project_to_new_folders() {
    let program = start();
    let guid = program.create(json!({}));
    for folder in ["mod", "mods"] {
        program.write(&format!("{folder}/map.msb.bak"), b"original");
        program.write(&format!("{folder}/.backup/2026/map.msb"), b"copy");
    }
    let find = |kind: &str| program.task("project/find-backups", json!({ "guid": guid, "kind": kind })).unwrap();
    let change = |field: &str, folder: &str| {
        let mut settings = program.list()[0]["configuration"].clone();
        settings[field] = json!(program.path(folder));
        program.task("project/save-descriptor", settings).unwrap();
    };
    let reject = |question: &Value| {
        assert_eq!(question["count"], 1);
        let error = program.task("project/delete-backups", question["id"].clone()).unwrap_err();
        assert_eq!(error.code, ErrorCode::Conflict);
    };
    let question = find("Folders");
    change("projectPath", "mods");
    reject(&question);
    let question = find("Files");
    change("dataPath", "mods");
    reject(&question);
    let protected = find("Files");
    assert_eq!(protected["count"], 0);
    assert_eq!(protected["keptOriginals"], true);
    for folder in ["mod", "mods"] {
        assert_eq!(fs::read(program.root.join(folder).join("map.msb.bak")).unwrap(), b"original");
        assert_eq!(fs::read(program.root.join(folder).join(".backup/2026/map.msb")).unwrap(), b"copy");
    }
}

#[test]
fn only_the_backups_that_were_shown_are_deleted() {
    let program = start();
    for file in ["regulation.bin", "regulation.bin.prev", "map/a.msb.bak", ".backup/2026/regulation.bin"] {
        program.write(&format!("mod/{file}"), &[0; 1536]);
    }
    let guid = program.create(json!({}));
    let find = |kind: &str| program.task("project/find-backups", json!({ "guid": guid, "kind": kind })).unwrap();
    let is_there = |file: &str| program.root.join("mod").join(file).exists();

    let old = find("Folders");
    assert_eq!((&old["count"], &old["size"], &old["last"]), (&json!(1), &json!("1.5 KB"), &json!("2026")));
    let found = find("Files");
    assert_eq!((&found["count"], &found["bakCount"], &found["size"]), (&json!(2), &json!(1), &json!("3 KB")));
    let error = program.task("project/delete-backups", old["id"].clone()).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);

    program.write("mod/new.prev", b"");
    assert_eq!(program.task("project/delete-backups", found["id"].clone()).unwrap(), json!([]));
    assert!(!is_there("regulation.bin.prev") && !is_there("map/a.msb.bak"));
    assert!(is_there("regulation.bin") && is_there("new.prev") && is_there(".backup/2026/regulation.bin"));
    // Once only
    program.task("project/delete-backups", found["id"].clone()).unwrap_err();

    assert_eq!(program.task("project/delete-backups", find("Folders")["id"].clone()).unwrap(), json!([]));
    assert!(!is_there(".backup/2026"));
}

#[test]
fn originals_of_the_game_stay() {
    let program = start();
    program.write("game/a.bak", b"");
    let guid = program.create(json!({ "projectPath": program.path("game") }));
    let found = program.task("project/find-backups", json!({ "guid": guid, "kind": "Files" })).unwrap();
    assert_eq!((&found["count"], &found["keptOriginals"]), (&json!(0), &json!(true)));
}
