//! The files of the C# program (`parity-app/Generators/CoreSettings.cs`), read and written here.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{assert_bindings, Call, ErrorCode, Event, Host, ProjectType, Registry, Shared};
use sb_settings::json::{self, Encoder, NEWLINE};
use sb_settings::*;
use serde_json::{json, Value};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/settings");

/// A file the C# program wrote on Linux, as it would write it on this system.
fn fixture(name: &str) -> String {
    let text = fs::read_to_string(Path::new(FIXTURES).join(name)).unwrap().replace("\r\n", "\n");
    let text = if cfg!(windows) { text.replace("\"Assets/Fonts/", "\"Assets\\\\Fonts\\\\") } else { text };
    text.replace('\n', NEWLINE)
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("sb-settings-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn with(files: &[(&str, &str)]) -> Self {
        let folder = Self::new();
        files.iter().for_each(|(name, text)| folder.put(name, text));
        folder
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_str(&self.text(name)).unwrap()
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn load(&self) -> Shared {
        let shared = Shared::default();
        load_from(&shared, &self.0);
        shared
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[track_caller]
fn assert_same(found: &str, expected: &str) {
    for (number, (found, expected)) in found.lines().zip(expected.lines()).enumerate() {
        assert_eq!(found, expected, "line {}", number + 1);
    }
    assert_eq!(found.len(), expected.len());
    assert!(found == expected);
}

#[test]
fn bindings_are_up_to_date() {
    assert_bindings("sb-settings/settings", sb_settings::settings::register);
}

#[test]
fn json_is_written_as_dotnet_writes_it() {
    let strings: Vec<String> = json::from_str(&fixture("json/strings.default.json")).unwrap();
    assert_same(&json::to_string(&strings, Encoder::Default).unwrap(), &fixture("json/strings.default.json"));
    assert_same(&json::to_string(&strings, Encoder::Relaxed).unwrap(), &fixture("json/strings.relaxed.json"));

    let bits: Vec<u32> = json::from_str(&fixture("json/single-bits.json")).unwrap();
    let singles: Vec<f32> = bits.into_iter().map(f32::from_bits).collect();
    assert_same(&json::to_string(&singles, Encoder::Default).unwrap(), &fixture("json/singles.json"));
    let read: Vec<f32> = json::from_str(&fixture("json/singles.json")).unwrap();
    assert_eq!(read, singles);
    let doubles: Vec<f64> = json::from_str(&fixture("json/doubles.json")).unwrap();
    assert_same(&json::to_string(&doubles, Encoder::Default).unwrap(), &fixture("json/doubles.json"));
}

#[test]
fn text_files_are_decoded_by_their_bom() {
    assert_eq!(json::decode("é".as_bytes()), "é");
    assert_eq!(json::decode(b"\xEF\xBB\xBF{}"), "{}");
    assert_eq!(json::decode(b"\xFF\xFE{\0}\0"), "{}");
    assert_eq!(json::decode(b"\xFE\xFF\0{\0}"), "{}");
    assert_eq!(json::decode(b"\xFF\xFE{"), "");
}

#[test]
fn an_update_keeps_what_only_the_file_has() {
    use sb_contract::Descriptor;
    let old = Descriptor { project_name: "Old".into(), project_type: ProjectType::ER, ..Descriptor::default() };
    let new = Descriptor { project_name: "New".into(), ..old.clone() };
    let text = r#"{ "FolderTag": "theirs", "ProjectName": "Old", "Newer": [1.0, 12345678901234567890123] }"#;
    let updated = json::update(text, &old, &new, Encoder::Default).unwrap();
    let found: Value = serde_json::from_str(&updated).unwrap();
    assert_eq!((&found["FolderTag"], &found["ProjectName"]), (&json!("theirs"), &json!("New")));
    assert!(updated.contains("1.0") && updated.contains("12345678901234567890123"), "{updated}");
    assert_eq!(json::update("[]", &old, &new, Encoder::Default).unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn the_first_start_writes_the_files_of_the_first_start_of_csharp() {
    let folder = Folder(Folder::new().0.join("Configuration"));
    let shared = folder.load();
    let files = ["Configuration.json", "Interface.json", "Keybinds.json", "Mousebinds.json", "Startup.json"];
    assert_eq!(folder.names(), files, "and no temporary file");
    assert_same(&folder.text("Configuration.json"), &fixture("configuration/default.json"));
    assert_same(&folder.text("Interface.json"), &fixture("interface/default.json"));
    assert_same(&folder.text("Keybinds.json"), &fixture("keybinds/default.json"));
    assert_same(&folder.text("Mousebinds.json"), &fixture("mousebinds/default.json"));
    // C# too remembers that it looked for the language of the system
    let startup =
        fixture("startup/default.json").replace("\"SetProgramLanguage\": false", "\"SetProgramLanguage\": true");
    assert_same(&folder.text("Startup.json"), &startup);
    save_changed(&shared).unwrap();
}

#[test]
fn every_value_of_csharp_is_read_and_written() {
    let theirs = Folder::with(&[
        ("Configuration.json", &fixture("configuration/changed.json")),
        ("Interface.json", &fixture("interface/changed.json")),
        ("Keybinds.json", &fixture("keybinds/changed.json")),
        ("Mousebinds.json", &fixture("mousebinds/changed.json")),
    ]);
    // The theme that is selected there doesn't exist, so Interface.json counts
    let read = theirs.load();
    let settings = read.get::<Settings>();
    assert_eq!(settings.changed_keys(&Settings::default()).len(), json_keys("configuration/default.json"));

    // Written from the values alone, over files that have only defaults
    let ours = Folder::new();
    let written = ours.load();
    written.update(|value: &mut Settings| *value = Settings::clone(&settings));
    written.update(|value: &mut Theme| *value = Theme::clone(&read.get()));
    written.update(|value: &mut Keybinds| *value = Keybinds::clone(&read.get()));
    save_changed(&written).unwrap();
    // The scale is out of range in the file, and corrected when it is read
    let changed = fixture("configuration/changed.json");
    let corrected = changed.lines().map(|line| match line.trim_start() {
        line if line.starts_with("\"Interface_UI_Scale\"") => "  \"Interface_UI_Scale\": 4,",
        line if line.starts_with("\"Interface_Font_Size\"") => "  \"Interface_Font_Size\": 32,",
        _ => line,
    });
    assert_same(&ours.text("Configuration.json"), &corrected.collect::<Vec<_>>().join(NEWLINE));
    assert_same(&ours.text("Interface.json"), &fixture("interface/changed.json"));
    assert_same(&ours.text("Keybinds.json"), &fixture("keybinds/changed.json"));
    assert_same(&ours.text("Mousebinds.json"), &fixture("mousebinds/changed.json"));
}

fn json_keys(name: &str) -> usize {
    serde_json::from_str::<serde_json::Map<String, Value>>(&fixture(name)).unwrap().len()
}

#[test]
fn a_file_is_corrected_as_csharp_does() {
    for name in ["unknown", "grids", "clamped"] {
        let folder = Folder::with(&[("Configuration.json", &fixture(&format!("configuration/{name}.json")))]);
        folder.load();
        assert_same(&folder.text("Configuration.json"), &fixture(&format!("configuration/{name}.saved.json")));
    }
    for name in ["no-vanilla", "map-vanilla"] {
        let folder = Folder::with(&[("Interface.json", &fixture(&format!("interface/{name}.json")))]);
        folder.load();
        assert_same(&folder.text("Interface.json"), &fixture(&format!("interface/{name}.saved.json")));
    }
}

#[test]
fn a_file_of_csharp_isnt_touched_without_a_change() {
    let text = fixture("configuration/default.json").replace("  ", "\t");
    let folder = Folder::with(&[("Configuration.json", &text)]);
    let shared = folder.load();
    save_changed(&shared).unwrap();
    assert_same(&folder.text("Configuration.json"), &text);
}

#[test]
fn a_save_keeps_what_the_other_program_wrote_meanwhile() {
    let folder = Folder::new();
    let shared = folder.load();
    let mut other = folder.json("Configuration.json");
    other["Viewport_Frame_Rate"] = json!(144.0);
    other["Mcp_Tool_Groups"] = json!({ "theirs": "On" });
    other["ModelEditor_Grids"]["Primary"]["Newer"] = json!([1, 2]);
    other["ModelEditor_Grids"]["Primary"]["Size"] = json!(5);
    other["Newer"] = json!({ "a": null });
    folder.put("Configuration.json", &other.to_string());
    let mut keys = folder.json("Keybinds.json");
    keys["Entries"]["Newer_Action"] = json!([{ "Key": 1 }]);
    folder.put("Keybinds.json", &keys.to_string());

    shared.update(|settings: &mut Settings| {
        settings.project.Project_Enable_Backup_Saves = false;
        settings.program.Mcp_Tool_Groups.insert("ours".into(), "Off".into());
        settings.model_editor.ModelEditor_Grids.Primary.Display = true;
    });
    shared.update(|keybinds: &mut Keybinds| keybinds.keys.set(KeybindId::Save, vec![]));
    save_changed(&shared).unwrap();

    let saved = folder.json("Configuration.json");
    other["Project_Enable_Backup_Saves"] = json!(false);
    other["Mcp_Tool_Groups"]["ours"] = json!("Off");
    other["ModelEditor_Grids"]["Primary"]["Display"] = json!(true);
    assert_eq!(saved, other);
    keys["Entries"]["Save"] = json!([]);
    assert_eq!(folder.json("Keybinds.json"), keys);

    // What is taken out here goes, what the other program added stays
    shared.update(|settings: &mut Settings| settings.program.Mcp_Tool_Groups.clear());
    save_changed(&shared).unwrap();
    assert_eq!(folder.json("Configuration.json")["Mcp_Tool_Groups"], json!({ "theirs": "On" }));
}

#[test]
fn a_broken_file_is_kept_as_bak() {
    for broken in ["{ \"Interface_UI_Scale\": 2,", "null", "[]", "", &"{\"a\":".repeat(100)] {
        let folder = Folder::with(&[
            ("Configuration.json", broken),
            ("Interface.json", broken),
            ("Keybinds.json", broken),
            ("Startup.json", broken),
        ]);
        let shared = folder.load();
        assert_eq!(*shared.get::<Settings>(), Settings::default());
        for name in ["Configuration.json", "Interface.json", "Keybinds.json", "Startup.json"] {
            assert_eq!(folder.text(&format!("{name}.bak")), broken);
        }
        assert_same(&folder.text("Configuration.json"), &fixture("configuration/default.json"));
        assert_same(&folder.text("Keybinds.json"), &fixture("keybinds/default.json"));
    }
}

#[test]
fn a_file_that_breaks_while_the_program_runs_is_kept_too() {
    let folder = Folder::new();
    let shared = folder.load();
    folder.put("Configuration.json", "{ half");
    shared.update(|settings: &mut Settings| settings.interface.Interface_UI_Scale = 2.0);
    save_changed(&shared).unwrap();
    assert_eq!(folder.text("Configuration.json.bak"), "{ half");
    assert_eq!(folder.json("Configuration.json")["Interface_UI_Scale"], json!(2));
    assert_eq!(folder.json("Configuration.json").as_object().unwrap().len(), json_keys("configuration/default.json"));
}

#[test]
fn a_broken_file_that_cant_be_copied_is_never_written() {
    let folder = Folder::with(&[("Configuration.json", "broken"), ("Startup.json", "broken")]);
    for name in ["Configuration.json.bak", "Startup.json.bak"] {
        fs::create_dir(folder.0.join(name)).unwrap();
    }
    let shared = folder.load();
    shared.update(|settings: &mut Settings| settings.interface.Interface_UI_Scale = 2.0);
    save_changed(&shared).unwrap();
    assert_eq!(folder.text("Configuration.json"), "broken");
    assert_eq!(folder.text("Startup.json"), "broken");
}

#[test]
fn a_failed_save_is_tried_again() {
    let folder = Folder::new();
    let shared = folder.load();
    // A folder in its place can neither be read nor replaced
    let file = folder.0.join("Configuration.json");
    let before = folder.text("Configuration.json");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    shared.update(|settings: &mut Settings| settings.interface.Interface_UI_Scale = 2.0);
    shared.update(|keybinds: &mut Keybinds| keybinds.keys.set(KeybindId::Save, vec![]));
    assert_eq!(save_changed(&shared).unwrap_err().code, ErrorCode::Io);
    assert_eq!(folder.json("Keybinds.json")["Entries"]["Save"], json!([]), "the others are saved");

    fs::remove_dir(&file).unwrap();
    folder.put("Configuration.json", &before);
    save_changed(&shared).unwrap();
    assert_eq!(folder.json("Configuration.json")["Interface_UI_Scale"], json!(2));
}

#[test]
fn a_value_that_cant_be_read_costs_only_itself() {
    let folder = Folder::with(&[
        ("Configuration.json", r#"{ "Viewport_Frame_Rate": "fast", "Mcp_Port": 7, "Interface_Selected_Theme": null }"#),
        (
            "Keybinds.json",
            r#"{ "Entries": { "Undo": 5, "Redo": [{ "Key": 9 }], "105": [], "Save": null, "Gone": [] } }"#,
        ),
        ("Interface.json", r#"{ "ImGui_MainBg": 1, "ImGui_ChildBg": { "X": 1 }, "Newer": 1 }"#),
    ]);
    let shared = folder.load();
    let settings = shared.get::<Settings>();
    assert_eq!(settings.viewport.Viewport_Frame_Rate, Settings::default().viewport.Viewport_Frame_Rate);
    assert_eq!(settings.program.Mcp_Port, 7);
    let keybinds = shared.get::<Keybinds>();
    assert_eq!(keybinds.keys.get(KeybindId::Undo), KeybindId::Undo.defaults());
    assert_eq!(keybinds.keys.get(KeybindId::Save), KeybindId::Save.defaults());
    assert_eq!(keybinds.keys.get(KeybindId::Redo), [Binding::new(9, false, false, false)]);
    assert_eq!(shared.get::<Theme>().color("ImGui_ChildBg"), Some([1.0, 0.0, 0.0, 0.0]));

    // They stay in the files until someone sets them
    assert_eq!(folder.json("Configuration.json")["Viewport_Frame_Rate"], json!("fast"));
    assert_eq!(folder.json("Configuration.json")["Interface_Selected_Theme"], json!(null));
    let entries = &folder.json("Keybinds.json")["Entries"];
    assert_eq!((&entries["Undo"], &entries["105"], &entries["Gone"]), (&json!(5), &json!([]), &json!([])));
    assert_eq!(folder.json("Interface.json")["ImGui_MainBg"], json!(1));
    assert_eq!(folder.json("Interface.json")["Newer"], json!(1));
    shared.update(|settings: &mut Settings| settings.viewport.Viewport_Frame_Rate = 30.0);
    save_changed(&shared).unwrap();
    assert_eq!(folder.json("Configuration.json")["Viewport_Frame_Rate"], json!(30));
}

#[test]
fn a_number_json_cant_hold_doesnt_reach_the_file() {
    let folder = Folder::new();
    let shared = folder.load();
    shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Frame_Rate = f32::NAN;
        settings.map_editor.SavedPosition.y = f32::INFINITY;
        settings.program.Mcp_Port = 7;
    });
    save_changed(&shared).unwrap();
    let saved = folder.text("Configuration.json");
    assert_same(&saved, &fixture("configuration/default.json").replace("\"Mcp_Port\": 22730", "\"Mcp_Port\": 7"));
}

#[test]
fn nothing_is_written_before_it_was_loaded() {
    let shared = Shared::default();
    shared.update(|settings: &mut Settings| settings.program.Mcp_Port = 7);
    save_changed(&shared).unwrap();
}

/// FNV-1a
fn hash(text: &str) -> String {
    let hash =
        text.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{hash:016X}")
}

fn theme_text(theme: &Theme) -> String {
    let folder = Folder::new();
    let shared = folder.load();
    shared.update(|value: &mut Theme| *value = theme.clone());
    save_changed(&shared).unwrap();
    folder.text("Interface.json").replace("\r\n", "\n")
}

#[test]
fn the_themes_are_those_of_csharp() {
    let expected: BTreeMap<String, String> = json::from_str(&fixture("interface/themes.json")).unwrap();
    let mut names = Theme::names();
    names.sort();
    assert_eq!(names, expected.keys().cloned().collect::<Vec<_>>());

    let folder = Folder::new();
    let shared = folder.load();
    for (name, hash_of_csharp) in expected {
        select_theme(&shared, &name);
        assert_eq!(shared.get::<Theme>().name, name);
        assert_eq!(hash(&theme_text(&shared.get())), hash_of_csharp, "{name}");
    }
}

#[test]
fn a_theme_leaves_the_users_colours_alone() {
    let own = fixture("interface/changed.json");
    let folder = Folder::with(&[("Interface.json", &own)]);
    let shared = folder.load();
    let colours = Theme::clone(&shared.get());
    select_theme(&shared, "Dark");
    save_changed(&shared).unwrap();
    assert_same(&folder.text("Interface.json"), &own);
    assert_eq!(folder.json("Configuration.json")["Interface_Selected_Theme"], json!("Dark"));

    // The next start has the theme too
    let again = folder.load();
    assert_eq!(*again.get::<Theme>(), *shared.get::<Theme>());
    assert_same(&folder.text("Interface.json"), &own);
    select_theme(&again, "");
    assert_eq!(*again.get::<Theme>(), colours);

    // A colour changed in a theme takes the whole theme along
    shared.update(|theme: &mut Theme| assert!(theme.set_color("ImGui_MainBg", [0.5; 4])));
    save_changed(&shared).unwrap();
    assert_eq!(hash(&folder.text("Interface.json").replace("\r\n", "\n")), hash(&theme_text(&shared.get())));

    // One that is gone: the user's colours
    select_theme(&shared, "No such theme");
    assert_eq!(shared.get::<Theme>().color("ImGui_MainBg"), Some([0.5; 4]));
}

#[test]
fn the_colours_of_a_theme_become_the_users_own_without_a_difference() {
    let own = fixture("interface/changed.json").replacen('{', "{\"Of_A_Newer_Version\": [1, 2],", 1);
    let folder = Folder::with(&[("Interface.json", &own)]);
    let shared = folder.load();
    select_theme(&shared, "Dark");
    save_changed(&shared).unwrap();
    assert_same(&folder.text("Interface.json"), &own);
    let dark: Vec<_> = shared.get::<Theme>().colors().collect();

    // A colour was changed and changed back: these are the user's now, and are those of the theme
    shared.update(|theme: &mut Theme| theme.name.clear());
    shared.update(|settings: &mut Settings| settings.interface.Interface_Selected_Theme.clear());
    save_changed(&shared).unwrap();
    assert_eq!(folder.json("Interface.json")["Of_A_Newer_Version"], json!([1, 2]));
    assert_eq!(folder.load().get::<Theme>().colors().collect::<Vec<_>>(), dark);

    // Once is enough
    let written = folder.text("Interface.json");
    shared.update(|_: &mut Theme| ());
    save_changed(&shared).unwrap();
    assert_same(&folder.text("Interface.json"), &written);
}

#[test]
fn a_theme_name_must_be_a_file_name() {
    let shared = Folder::new().load();
    for name in ["", "a/b", "..", "a:b", "é", "a\nb"] {
        assert_eq!(export_theme(&shared, name, true).unwrap_err().code, ErrorCode::Invalid, "{name:?}");
    }
    let error = export_theme(&shared, "Dark", false).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(error.message, "A theme with this name already exists. Overwrite it?");
}

#[test]
fn the_language_can_be_changed() {
    let folder = Folder::new();
    let shared = folder.load();
    let english = shared.get::<Localization>();
    assert_eq!(english.get("SETTINGS_Unknown_Setting"), "There is no setting \"{0}\".", "the rewrite's own texts");
    let key = "SYS_Config_Backed_Up";
    select_language(&shared, "Chinese");
    let chinese = shared.get::<Localization>();
    assert_eq!(chinese.language, "Chinese");
    assert!(chinese.table().iter().any(|(key, text)| english.has(key) && english.get(key) != text));
    assert!(chinese.has(key));
    save_changed(&shared).unwrap();
    assert_eq!(folder.json("Startup.json")["Program_Language"], json!("Chinese"));
    assert_eq!(folder.load().get::<Localization>().language, "Chinese");
}

#[test]
fn keys_are_named_as_in_csharp() {
    let names: Vec<String> = json::from_str(&fixture("keybinds/keys.json")).unwrap();
    for (number, name) in (0..).zip(names) {
        assert_eq!(keybinds::key_name(number), name);
        if let Some(code) = keybinds::key_code(number) {
            assert_eq!(keybinds::key_from_code(code), Some(number));
        }
    }
    let buttons: BTreeMap<String, String> = json::from_str(&fixture("mousebinds/buttons.json")).unwrap();
    for (number, name) in buttons {
        assert_eq!(keybinds::button_name(number.parse().unwrap()), name);
    }
    assert_eq!(keybinds::key_from_code(""), None);
    assert_eq!(keybinds::key_name(-1), "-1");

    let shared = Folder::new().load();
    let localization = shared.get::<Localization>();
    assert_eq!(shared.get::<Keybinds>().keys.hint(KeybindId::Save, &localization), "Ctrl+S");
}

#[test]
fn the_commands_answer() {
    let folder = Folder::new();
    let shared = folder.load();
    let mut registry = Registry::default();
    sb_settings::register(&mut registry);
    let host = Host::new(shared.clone(), registry);
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    host.subscribe(Arc::new(move |event: &Event| sink.lock().push(event.clone())));
    let call = |name: &str, args: Value| {
        let answer = host.call(Call { name: name.into(), project: None, args })?;
        Ok::<Value, sb_contract::AppError>(serde_json::from_str(&answer.into_json()?).unwrap())
    };

    let all = call("settings/get", json!({})).unwrap();
    assert_eq!(all, folder.json("Configuration.json"));
    let two = call("settings/get", json!({ "keys": ["Mcp_Port", "SavedPosition"] })).unwrap();
    assert_eq!(two, json!({ "Mcp_Port": 22730, "SavedPosition": { "X": 0, "Y": 0, "Z": 0 } }));
    let error = call("settings/get", json!({ "keys": ["Nothing"] })).unwrap_err();
    assert_eq!((error.code, error.message.as_str()), (ErrorCode::Invalid, "There is no setting \"Nothing\"."));

    let values = json!({ "Mcp_Port": 7, "Interface_UI_Scale": 9, "Viewport_Frame_Rate": all["Viewport_Frame_Rate"] });
    call("settings/set", json!({ "values": values })).unwrap();
    assert_eq!(shared.get::<Settings>().interface.Interface_UI_Scale, 4.0);
    match events.lock().as_slice() {
        [Event::SettingsChanged(changed)] => assert_eq!(changed.keys, ["Interface_UI_Scale", "Mcp_Port"]),
        other => panic!("{other:?}"),
    }
    // All or nothing
    for wrong in [json!("x"), json!(1.5), json!(null), json!(1e10)] {
        let args = json!({ "values": { "Mcp_Enable_Server": true, "Mcp_Port": wrong } });
        assert_eq!(call("settings/set", args).unwrap_err().code, ErrorCode::Invalid);
    }
    assert!(call("settings/set", json!({ "values": { "Viewport_Frame_Rate": 1e39 } })).is_err());
    assert!(!shared.get::<Settings>().program.Mcp_Enable_Server);
    assert_eq!(events.lock().len(), 1);

    let table = call("settings/keybinds", json!(null)).unwrap();
    let save = table["keys"].as_array().unwrap().iter().find(|key| key["id"] == "Save").unwrap();
    let binding = json!({ "key": 101, "code": "KeyS", "ctrl": true, "shift": false, "alt": false, "text": "Ctrl+S" });
    assert_eq!((&save["bindings"], &save["defaults"]), (&json!([binding]), &json!([binding])));
    assert_eq!((&save["category"], &save["title"]), (&json!("Common"), &json!("KEY_Save")));
    assert_eq!(table["mouse"].as_array().unwrap().len(), 12);

    let theme = call("settings/theme", json!(null)).unwrap();
    assert_eq!(theme["name"], "");
    assert_eq!(theme["colors"]["ImGui_ButtonActive"], json!([0.2, 0.6, 1.0, 1.0]));
    let texts = call("settings/localization", json!(null)).unwrap();
    assert_eq!((&texts["language"], &texts["texts"]["KEY_Modifier_Ctrl_Plus"]), (&json!("English"), &json!("Ctrl+")));
}

#[test]
fn a_language_only_a_newer_version_has_stays_chosen() {
    let text =
        r#"{ "SetProgramLanguage": true, "Program_Language": "Klingon", "System_Enable_Soapstone_Server": true }"#;
    let folder = Folder::with(&[("Startup.json", text)]);
    let shared = folder.load();
    assert_eq!(shared.get::<Localization>().language, "English");
    save_changed(&shared).unwrap();
    assert_eq!(folder.text("Startup.json"), text);
    select_language(&shared, "Romulan");
    save_changed(&shared).unwrap();
    assert_eq!(folder.json("Startup.json")["Program_Language"], json!("English"));
}

#[test]
fn two_programs_that_save_at_once_leave_a_whole_file() {
    let folder = Folder::new();
    let programs = [folder.load(), folder.load()];
    std::thread::scope(|scope| {
        for (n, shared) in programs.iter().enumerate() {
            scope.spawn(move || {
                for i in 1..=20 {
                    shared.update(|settings: &mut Settings| match n {
                        0 => settings.program.Mcp_Port = i,
                        _ => settings.viewport.Viewport_Frame_Rate = i as f32,
                    });
                    save_changed(shared).unwrap();
                }
            });
        }
    });
    assert_eq!(
        folder.json("Configuration.json").as_object().unwrap().len(),
        json_keys("configuration/default.json"),
        "whole"
    );
    assert_eq!(folder.names().len(), 5, "no temporary file, and none taken for broken: {:?}", folder.names());
}

#[test]
fn staged_writes_are_discarded_or_published_exactly_once() {
    let folder = Folder::new();
    let path = folder.0.join("merged.bin");
    drop(stage_file(&path, b"cancelled").unwrap());
    assert!(folder.names().is_empty());
    let first = stage_file(&path, b"original").unwrap();
    let second = stage_file(&path, b"concurrent").unwrap();
    assert!(!path.exists());
    first.commit(false).unwrap();
    assert_eq!(second.commit(false).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.names(), ["merged.bin"]);
    assert_eq!(folder.text("merged.bin"), "original");
    let interrupted = stage_with(&path, |file| {
        std::io::Write::write_all(file, b"partial audio stream").unwrap();
        Err(sb_contract::AppError::cancelled())
    });
    assert_eq!(interrupted.unwrap_err().code, ErrorCode::Cancelled);
    assert_eq!(folder.names(), ["merged.bin"]);
    let replacement = stage_file(&path, b"replacement").unwrap();
    assert_eq!(folder.text("merged.bin"), "original");
    replacement.commit(true).unwrap();
    assert_eq!(folder.text("merged.bin"), "replacement");
    assert_eq!(folder.names(), ["merged.bin"]);
}
