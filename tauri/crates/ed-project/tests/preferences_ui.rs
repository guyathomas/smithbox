use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::{env, fs};

use ed_param::assets::{Language, ParamAssets, ReloaderOffsets};
use ed_project::{preferences_ui, project_ui};
use parking_lot::Mutex;
use sb_contract::{
    assert_bindings, Call, ErrorCode, Event, EventSink, Host, Project, ProjectId, Registry, Result, Shared,
    TaskContext, TaskId,
};
use sb_core::app_host::testing::start_in;
use sb_core::app_host::{self, log};
use sb_settings::{Localization, Settings};
use serde_json::{json, Value};

#[test]
fn bindings() {
    assert_bindings("ed-project/preferences_ui", preferences_ui::register);
}

struct Program {
    root: PathBuf,
    host: Arc<Host>,
    events: Arc<Events>,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<&'static str>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        match event {
            Event::SettingsChanged(_) => self.0.lock().push("settings"),
            Event::LocaleChanged => self.0.lock().push("locale"),
            _ => {}
        }
    }
}

fn start() -> Program {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!("ed-project-preferences-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
    let root = env::temp_dir().join(name);
    for folder in ["app/Configuration", "mod", "game"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    // Otherwise the language of the machine is taken
    let startup = json!({ "SetProgramLanguage": true, "Program_Language": "English" });
    fs::write(root.join("app/Configuration/Startup.json"), startup.to_string()).unwrap();
    log::init();
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    sb_settings::register(&mut registry);
    registry.module("sb-core/app_host", app_host::register);
    registry.module("ed-project/project_ui", project_ui::register);
    registry.module("ed-project/preferences_ui", preferences_ui::register);
    let host = Host::new(Shared::default(), registry);
    let events = Arc::new(Events::default());
    host.subscribe(events.clone());
    start_in(&host, &root.join("app")).unwrap();
    Program { root, host, events }
}

impl Program {
    fn call_in(&self, project: Option<ProjectId>, name: &str, args: Value) -> Result<Value> {
        let call = Call { name: name.to_owned(), project, args };
        Ok(serde_json::from_str(&self.host.call(call)?.into_json()?)?)
    }

    fn task_in(&self, project: Option<ProjectId>, name: &str, args: Value) -> Result<Value> {
        let task = serde_json::from_value(self.call_in(project, name, args)?)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        self.call_in(None, name, args)
    }

    fn task(&self, name: &str, args: Value) -> Result<Value> {
        self.task_in(None, name, args)
    }

    fn take_events(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.events.0.lock())
    }

    /// The texts of an action's bindings: `Ctrl+S`.
    fn keys(&self, device: &str, action: &str) -> Vec<String> {
        let table = self.call("settings/keybinds", Value::Null).unwrap();
        let info = table[device].as_array().unwrap().iter().find(|info| info["id"] == action).unwrap();
        info["bindings"].as_array().unwrap().iter().map(|b| b["text"].as_str().unwrap().to_owned()).collect()
    }

    fn open_project(&self) -> ProjectId {
        let path = |name: &str| self.root.join(name).display().to_string();
        let new = json!({
            "game": 8, "name": "Mod", "projectPath": path("mod"), "dataPath": path("game"), "folderTag": "",
            "editorsOff": [],
        });
        let guid = self.task("project/create", new).unwrap();
        serde_json::from_value(self.task("project/open", json!({ "guid": guid })).unwrap()).unwrap()
    }
}

fn press(action: &str, index: u32, pressed: Value) -> Value {
    json!({ "action": action, "index": index, "pressed": pressed, "ctrl": true, "shift": false, "alt": true })
}

#[test]
fn a_shortcut_is_changed_cleared_and_reset() {
    let program = start();
    assert_eq!(program.keys("keys", "Save"), ["Ctrl+S"]);

    let key = json!({ "kind": "Key", "code": "KeyQ" });
    program.call("settings/set-binding", press("Save", 0, key.clone())).unwrap();
    assert_eq!(program.keys("keys", "Save"), ["Ctrl+Alt+Q"]);
    program.call("settings/set-binding", press("Save", 1, json!({ "kind": "Key", "code": "F5" }))).unwrap();
    assert_eq!(program.keys("keys", "Save"), ["Ctrl+Alt+Q", "Ctrl+Alt+F5"]);
    assert_eq!(program.take_events(), ["settings", "settings"]);

    for wrong in [
        press("Save", 3, key.clone()),
        press("Nonsense", 0, key),
        press("Save", 0, json!({ "kind": "Key", "code": "MediaPlayPause" })),
        // An action of the mouse
        press("Save", 0, json!({ "kind": "Button", "button": 1 })),
    ] {
        assert_eq!(program.call("settings/set-binding", wrong).unwrap_err().code, ErrorCode::Invalid);
    }
    assert_eq!(program.keys("keys", "Save"), ["Ctrl+Alt+Q", "Ctrl+Alt+F5"]);

    let save = json!({ "device": "Keyboard", "action": "Save" });
    program.call("settings/clear-bindings", save.clone()).unwrap();
    assert_eq!(program.keys("keys", "Save"), ["Ctrl+Unknown"], "the modifiers stay");
    program.call("settings/reset-bindings", save).unwrap();
    assert_eq!(program.keys("keys", "Save"), ["Ctrl+S"]);
}

#[test]
fn a_mouse_button_is_changed_and_all_are_reset() {
    let program = start();
    let action = "Viewport_Picking_Action";
    let before = program.keys("mouse", action);
    program.call("settings/set-binding", press(action, 0, json!({ "kind": "Button", "button": 3 }))).unwrap();
    assert_eq!(program.keys("mouse", action), ["Ctrl+Alt+Button1"]);
    program.call("settings/clear-bindings", json!({ "device": "Mouse", "action": action })).unwrap();
    assert_eq!(program.keys("mouse", action), ["None"]);

    program.call("settings/set-binding", press("Undo", 0, json!({ "kind": "Key", "code": "KeyU" }))).unwrap();
    program.call("settings/reset-bindings", Value::Null).unwrap();
    assert_eq!((program.keys("mouse", action), program.keys("keys", "Undo")), (before, vec!["Ctrl+Z".to_owned()]));
}

#[test]
fn all_settings_are_reset() {
    let program = start();
    program.task("settings/select-theme", json!("Amethyst")).unwrap();
    program.call("settings/set", json!({ "values": { "Mcp_Port": 1234 } })).unwrap();
    program.task("settings/reset", Value::Null).unwrap();
    assert_eq!(*program.host.shared.get::<Settings>(), Settings::default());
    assert_eq!(program.call("settings/theme", Value::Null).unwrap()["name"], "");
}

#[test]
fn the_language_is_chosen() {
    let program = start();
    let languages = program.call("settings/languages", Value::Null).unwrap();
    assert_eq!(languages["selected"], "English");
    assert_eq!(languages["languages"][1], json!({ "name": "Chinese", "key": "SYS_Language_Chinese" }));

    program.task("settings/select-language", json!("Chinese")).unwrap();
    assert_eq!(program.call("settings/languages", Value::Null).unwrap()["selected"], "Chinese");
    assert_ne!(program.host.shared.get::<Localization>().get("PREF_Category_General"), "General");
    assert_eq!(program.take_events(), ["locale"]);
}

#[test]
fn a_changed_colour_of_a_theme_is_kept() {
    let program = start();
    let themes = program.task("settings/themes", Value::Null).unwrap();
    assert!(themes["names"].as_array().unwrap().contains(&json!("Amethyst")), "{themes}");

    let selected = |program: &Program| program.host.shared.get::<Settings>().interface.Interface_Selected_Theme.clone();
    program.task("settings/select-theme", json!("Amethyst")).unwrap();
    assert_eq!(selected(&program), "Amethyst");
    let theme = program.call("settings/theme", Value::Null).unwrap();

    // The same colour again isn't a change
    let same = json!({ "name": "ImGui_MainBg", "color": theme["colors"]["ImGui_MainBg"] });
    program.call("settings/set-theme-color", same.clone()).unwrap();
    assert_eq!(selected(&program), "Amethyst");

    let color = json!({ "name": "ImGui_MainBg", "color": [0.25, 0.5, 0.75, 1.0] });
    program.call("settings/set-theme-color", color.clone()).unwrap();
    app_host::save_state(&program.host.shared);

    // The next start of the program
    let again = Host::new(Shared::default(), Registry::default());
    start_in(&again, &program.root.join("app")).unwrap();
    let colors = again.shared.get::<sb_settings::Theme>();
    assert_eq!(again.shared.get::<Settings>().interface.Interface_Selected_Theme, "");
    assert_eq!(colors.color("ImGui_MainBg"), Some([0.25, 0.5, 0.75, 1.0]));
    let border = serde_json::from_value::<[f32; 4]>(theme["colors"]["ImGui_Border"].clone()).unwrap();
    assert_eq!(colors.color("ImGui_Border"), Some(border), "the others are the theme's");

    for wrong in
        [json!({ "name": "Nonsense", "color": [0, 0, 0, 1] }), json!({ "name": "ImGui_MainBg", "color": [2, 0, 0, 1] })]
    {
        assert_eq!(program.call("settings/set-theme-color", wrong).unwrap_err().code, ErrorCode::Invalid);
    }
    let missing = program.task("settings/select-theme", json!("../nope")).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
    assert_eq!(selected(&program), "");

    // One that is changed and changed back before the files are saved: the others are the theme's from now on
    program.task("settings/select-theme", json!("Amethyst")).unwrap();
    program.call("settings/set-theme-color", color).unwrap();
    program.call("settings/set-theme-color", same).unwrap();
    app_host::save_state(&program.host.shared);
    let again = Host::new(Shared::default(), Registry::default());
    start_in(&again, &program.root.join("app")).unwrap();
    let amethyst = program.host.shared.get::<sb_settings::Theme>();
    assert_eq!(
        again.shared.get::<sb_settings::Theme>().colors().collect::<Vec<_>>(),
        amethyst.colors().collect::<Vec<_>>()
    );
}

#[test]
fn a_theme_is_not_replaced_without_asking() {
    let program = start();
    let export = |name: &str| program.task("settings/export-theme", json!({ "name": name, "overwrite": false }));
    assert_eq!(export("Amethyst").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(export("a/b").unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn what_a_project_can_choose_from() {
    let program = start();
    let id = program.open_project();
    let project = Some(id);
    let missing = program.call_in(project, "settings/param-choices", Value::Null).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotLoaded);
    assert_eq!(
        program.task_in(project, "settings/reload-param-meta", Value::Null).unwrap_err().code,
        ErrorCode::NotLoaded
    );

    let language = |name: &str| Language { name: name.to_owned(), key: format!("KEY_{name}"), ..Language::default() };
    let version = |version: &str| (version.to_owned(), ReloaderOffsets::default());
    let assets = ParamAssets {
        annotation_languages: vec![language("English"), language("Chinese")],
        row_name_languages: vec![language("Japanese")],
        reloader_offsets: [version("1.16"), version("1.15")].into_iter().collect(),
        ..ParamAssets::default()
    };
    let cx = TaskContext::detached(&program.host, project);
    cx.edit(|project| {
        project.parts.insert(assets);
        Ok(())
    })
    .unwrap();
    assert_eq!(
        program.call_in(project, "settings/param-choices", Value::Null).unwrap(),
        json!({
            "annotationLanguages": [
                { "name": "English", "key": "KEY_English" }, { "name": "Chinese", "key": "KEY_Chinese" },
            ],
            "importLanguages": [{ "name": "Japanese", "key": "KEY_Japanese" }],
            "reloaderVersions": ["1.16", "1.15"],
        })
    );

    let languages = program.task_in(project, "settings/text-languages", Value::Null).unwrap();
    assert_eq!(languages[1], json!({ "name": "French", "key": "TEXT_Language_French" }));

    program.take_events();
    program.call("settings/set", json!({ "values": { "Param_Editor_Enable_Param_Meta_Override": true } })).unwrap();
    program.task_in(project, "settings/reload-param-meta", Value::Null).unwrap();
    cx.read(|project| {
        let assets = project.parts.get::<ParamAssets>()?;
        assert!(assets.meta("EQUIP_PARAM_WEAPON_ST").is_some());
        assert_eq!(assets.reloader_offsets.len(), 2, "the rest stays");
        Ok(())
    })
    .unwrap();
    assert!(program.root.join("mod/.smithbox/Assets/PARAM/ER").is_dir(), "the project got its own copies");
    assert_eq!(program.take_events(), ["settings", "settings"]);

    // However fast it is switched, the last setting counts
    let own = program.root.join("mod/.smithbox/Assets/PARAM/ER/Param Meta/EquipParamWeapon.xml");
    let text = fs::read_to_string(&own).unwrap();
    fs::write(&own, text.replace("OffsetSize=\"100\"", "OffsetSize=\"7\"")).unwrap();
    let offset = || {
        let of = |project: &mut Project| {
            Ok(project.parts.get::<ParamAssets>()?.meta("EQUIP_PARAM_WEAPON_ST").unwrap().offset_size)
        };
        cx.edit(of).unwrap()
    };
    let switch = |on: bool| -> TaskId {
        program.call("settings/set", json!({ "values": { "Param_Editor_Enable_Param_Meta_Override": on } })).unwrap();
        serde_json::from_value(program.call_in(project, "settings/reload-param-meta", Value::Null).unwrap()).unwrap()
    };
    for (first, last, expected) in [(false, true, 7), (true, false, 100)] {
        for task in [switch(first), switch(last)] {
            program.host.shared.tasks().wait(task).unwrap();
        }
        assert_eq!(offset(), expected);
    }
}

#[test]
fn saving_writes_the_files_at_once() {
    let program = start();
    let file = program.root.join("app/Configuration/Configuration.json");
    program.call("settings/set", json!({ "values": { "System_Ignore_Read_Asserts": true } })).unwrap();
    program.task("settings/save", json!("Preferences")).unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(saved["System_Ignore_Read_Asserts"], true);
    let lines = program.call("log/lines", json!({ "after": null })).unwrap();
    let texts: Vec<_> = lines.as_array().unwrap().iter().map(|line| line["text"].as_str().unwrap()).collect();
    assert!(texts.contains(&"Preferences saved."), "{texts:?}");
}
