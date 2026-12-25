//! The views on a project whose files C# was tried with: `tests/fixtures/backend`.

mod world;

use std::fs;
use std::path::Path;

use ed_sound::ui;
use sb_contract::*;
use sb_edit::Edit;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::{json, Value};
use world::{fixture, until, Case, World, HISTORY};

const MAIN: &str = "/cs_main.bnk";
const BOSS: &str = "/cs_c3250.bnk";

#[test]
fn bindings() {
    assert_bindings("ed-sound/ui", ui::register);
}

#[derive(Debug, Clone, Deserialize)]
struct Row {
    id: u32,
    cells: Vec<String>,
    vanilla: String,
}

fn world() -> World {
    World::of(&fixture("er"))
}

impl World {
    fn settings(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update::<Settings, _>(change);
    }

    fn list(&self, list: &str, view: u32) -> Value {
        let list = self.call("list/open", json!({ "source": list, "args": { "view": view } }));
        list["list"].clone()
    }

    fn rows(&self, list: &str, view: u32) -> Vec<Row> {
        let list = self.list(list, view);
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        serde_json::from_value(window["rows"].clone()).unwrap()
    }

    /// One cell of every row.
    fn cells(&self, list: &str, cell: usize) -> Vec<String> {
        self.rows(list, 0).into_iter().map(|row| row.cells[cell.min(row.cells.len() - 1)].clone()).collect()
    }

    fn select(&self, list: &str, view: u32, id: u32) {
        let list = self.list(list, view);
        self.call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": id }, "mode": "Replace" }));
    }

    /// Selects a bank and reads it.
    fn show(&self, path: &str) {
        self.select("sound/banks", 0, self.bank(path));
        let _ = self.try_task("sound/view/read", json!({ "view": 0 }));
    }

    fn view(&self, view: u32) -> Value {
        self.call("sound/view", json!({ "view": view }))
    }

    fn search(&self, list: &str, text: &str) {
        self.call("sound/view/search", json!({ "view": 0, "list": list, "search": { "text": text, "exact": false } }));
    }

    fn follow(&self, link: &str) {
        let parts: Vec<_> = link.split('/').collect();
        self.edit(|project| ed_sound::backend::SoundEditor.navigate(project, &parts));
    }

    fn properties(&self) -> Value {
        self.call("sound/properties", json!({ "view": 0 }))
    }
}

/// `Name: value` of each line.
fn facts(facts: &Value) -> Vec<String> {
    let text = |fact: &Value| format!("{}: {}", fact["name"].as_str().unwrap(), fact["value"].as_str().unwrap());
    facts.as_array().unwrap().iter().map(text).collect()
}

#[test]
fn banks_in_groups() {
    let world = world();
    // Every bank that the game has, also those that aren't in the folder of this example
    let headings = ["aeg (159)", "cs (278)", "init (1)", "s (96)", "vc (73)", "vcmain (1)"];
    let all = world.cells("sound/banks", 0);
    assert_eq!(all.iter().filter(|name| name.contains('(')).collect::<Vec<_>>(), headings.each_ref());
    assert!(all.iter().any(|name| name == "cs_main") && all.iter().any(|name| name == "cs_main [enus]"));
    let boss = || world.rows("sound/banks", 0).into_iter().find(|row| row.cells[0] == "cs_c3250").unwrap();
    until(|| boss().vanilla, |status| status == "Modified");
    let boss = boss();
    assert_eq!(boss.cells[1], "My Boss");
    assert_eq!(boss.cells[2], "/cs_c3250.bnk\nThe project has its own copy of this bank: /sd/cs_c3250.bnk");

    // By name, alias, path and state. A closed group opens for it
    world.call("sound/view/fold", json!({ "view": 0, "row": null, "open": false }));
    assert_eq!(world.cells("sound/banks", 0), headings);
    assert_eq!(world.view(0)["isFolded"], true);
    world.search("Banks", "boss");
    assert_eq!(world.cells("sound/banks", 0), ["cs (1)", "cs_c3250"]);
    world.search("Banks", "/enus/vc80");
    assert_eq!(world.cells("sound/banks", 0), ["vc (2)", "vc800 [enus]", "vc801 [enus]"]);
    world.search("Banks", "modified");
    assert_eq!(world.cells("sound/banks", 0), ["cs (2)", "cs_c3250", "cs_main"]);
    world.search("Banks", "");
    let heading = world.rows("sound/banks", 0)[2].id;
    world.call("sound/view/fold", json!({ "view": 0, "row": heading, "open": true }));
    assert_eq!(
        world.cells("sound/banks", 0),
        ["aeg (159)", "cs (278)", "init (1)", "init", "s (96)", "vc (73)", "vcmain (1)"]
    );
    // A heading can't be selected
    world.select("sound/banks", 0, heading);
    assert_eq!(world.view(0)["bank"], Value::Null);

    world.search("Banks", "vc801");
    world.show("/enus/vc801.bnk");
    let bank = &world.view(0)["bank"];
    assert_eq!(bank["state"], "Failed");
    assert!(!world.rows("sound/banks", 0)[1].cells[4].is_empty());
    assert_eq!(world.properties()["shown"], Value::Null);
}

#[test]
fn sounds_of_a_bank() {
    let world = world();
    assert_eq!(world.properties(), Value::Null);
    assert!(world.rows("sound/sounds", 0).is_empty());
    world.show(BOSS);
    let rows = world.rows("sound/sounds", 0);
    let line = |row: &Row| row.cells[2..8].join("|");
    let expected = [
        "c325008100_01||Loud Roar|~0:00.0|PCM 32 kHz 1 ch|In bank",
        "c325004000_01|||0:00.5|Opus 24 kHz 1 ch|In bank",
        "Aster_Normal|||~0:00.0|PCM 32 kHz 1 ch|Streamed",
        "v348032020_[2021]||||Vorbis|Streamed",
        "555|(empty)|||Vorbis|Streamed",
        "666|(not audio)|||Plug-in data|In bank",
        "441373545||||Vorbis|Streamed",
        "777|(not audio)|||Plug-in data|In bank",
        "888|||0:00.5|Opus 24 kHz 1 ch|In bank",
    ];
    assert_eq!(rows.iter().map(line).collect::<Vec<_>>(), expected);
    assert_eq!(rows[0].cells[9..], [r"cs_c3250\c325008100_01.wav", "325008100", "15243803", "", "1"]);
    assert_eq!(rows[2].cells[12..], ["/wem/10/1003515668.wem", "1"]);
    assert_eq!(rows[5].cells[13], "");

    // By name, alias, sound ID and media ID
    for (text, count) in [("aster", 1), ("loud roar", 1), ("325004", 1), ("15243", 1), ("c325 | 888", 3), ("", 9)] {
        world.search("Sounds", text);
        assert_eq!(world.rows("sound/sounds", 0).len(), count, "{text}");
        assert_eq!(world.call("sound/view/listed", json!({ "view": 0 })).as_array().unwrap().len(), count);
    }

    world.select("sound/sounds", 0, rows[0].id);
    assert_eq!(world.view(0)["toPlay"], rows[0].id);
    let shown = world.properties();
    assert_eq!(
        facts(&shown["bank"]),
        [
            "Path: /cs_c3250.bnk",
            "For: My Boss",
            "Format: Wwise v135",
            "Sounds: 9",
            &format!("Bank ID: {}", sb_sound::WwiseBank::hash("cs_c3250")),
            "Events: 8",
            "Streamed: 4",
            "Generated sounds: 1",
        ]
    );
    assert_eq!(
        facts(&shown["facts"]),
        [
            "Name: c325008100_01",
            "Sound ID: 325008100 (type c)",
            "Media ID: 15243803",
            r"Source file: cs_c3250\c325008100_01.wav",
            "Codec: PCM",
            "Sample rate: 32000 Hz",
            "Channels: 1",
            "Length: ~0:00.0",
            "Source: In bank",
            "Sound objects: 2",
        ]
    );
    assert_eq!(shown["alias"], json!({ "number": "325008100", "name": "Loud Roar" }));
    assert_eq!(shown["links"].as_array().unwrap().len(), 3);
    assert_eq!(shown["links"][0]["text"], "Play_c325008100  (Loud Roar)");
    assert_eq!(shown["decoder"], Value::Null);

    // The decoder knows it better, also for the list
    world.task("sound/view/info", json!({ "view": 0 }));
    let decoder = facts(&world.properties()["decoder"]);
    assert!(decoder.contains(&"Length: - (1016 samples)".to_owned()), "{decoder:?}");
    assert_eq!(world.rows("sound/sounds", 0)[0].cells[5], "-");

    // One that has nothing to hear
    world.select("sound/sounds", 0, rows[4].id);
    assert_eq!(world.view(0)["toPlay"], Value::Null);
    let notes = facts(&world.properties()["facts"]);
    assert!(notes.last().unwrap().starts_with("Note: This sound is streamed, but"), "{notes:?}");
}

#[test]
fn events_and_their_sounds() {
    let world = world();
    world.show(MAIN);
    world.call("sound/view/tab", json!({ "view": 0, "tab": "Events" }));
    let rows = world.rows("sound/events", 0);
    let line = |row: &Row| row.cells[2..].join("|");
    let expected = [
        "Play_c325008100||Loud Roar|Play|1||1|325008100|1679484238",
        "Play_s000806100||roar of a door|Play|1||1|806100|39425960",
        "39425961|Unknown||Play x2|3||3||39425961",
    ];
    assert_eq!(rows.iter().map(line).collect::<Vec<_>>(), expected);
    world.search("Events", "door");
    assert_eq!(world.cells("sound/events", 2), ["Play_s000806100"]);
    world.search("Events", "");

    world.select("sound/events", 0, rows[2].id);
    let view = world.view(0);
    assert_eq!((&view["eventName"], &view["eventSounds"]), (&json!("39425961"), &json!(3)));
    let shown = world.properties();
    assert_eq!(shown["shown"], "Events");
    let expected = ["Name: 39425961", "Event ID: 39425961", "Name from: Unknown (shown by ID)", "Actions: Play x2"];
    assert_eq!(facts(&shown["facts"]), expected);
    let links = shown["links"].as_array().unwrap();
    assert_eq!(links[0]["text"], "900  0:00.0");

    // From one of its sounds to the list of sounds, and back to the event
    let sound = links[0]["id"].clone();
    world.call("sound/view/go", json!({ "view": 0, "id": sound }));
    assert_eq!((&world.view(0)["tab"], &world.view(0)["sound"]), (&json!("Sounds"), &sound));
    let back = world.properties()["links"].as_array().unwrap().iter().find(|link| link["id"] == rows[2].id).cloned();
    world.call("sound/view/go", json!({ "view": 0, "id": back.unwrap()["id"] }));
    assert_eq!(world.view(0)["tab"], "Events");

    // Events that only stop something aren't listed at first
    world.show(BOSS);
    let count = |on: bool| {
        world.call("sound/view/play-only", json!({ "view": 0, "on": on }));
        world.rows("sound/events", 0).len()
    };
    assert!(count(true) < count(false));
}

#[test]
fn fmod_banks() {
    let case = fixture("sdt");
    let world = World::of(&case);
    for (path, opened) in case.opened.iter().filter(|(_, opened)| !opened.failed) {
        world.show(path);
        assert_eq!(world.rows("sound/sounds", 0).len(), opened.sounds.len(), "{path}");
        let shown = facts(&world.properties()["bank"]);
        assert!(shown.contains(&format!("Format: {}", opened.format_info)), "{shown:?}");
        let project = opened.fev_info.as_deref().unwrap_or("No .fev project for this bank");
        assert!(shown.contains(&format!("Event project: {project}")), "{shown:?}");
        let view = world.view(0);
        assert_eq!(view["bank"]["hasEvents"], !opened.events.is_empty());
        if opened.events.is_empty() {
            world.call("sound/view/tab", json!({ "view": 0, "tab": "Events" }));
            assert_eq!(world.view(0)["tab"], "Sounds");
        }
        // Nothing can be changed, so nothing has a colour
        assert!(world.rows("sound/sounds", 0).iter().all(|row| row.vanilla == "None"));
    }
}

#[test]
fn views_are_apart() {
    let world = world();
    world.show(MAIN);
    let close = |view: u32| world.try_call("sound/view/close", json!({ "view": view }));
    assert_eq!(close(0).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(world.call("sound/view/open", Value::Null), 1);
    assert_eq!(world.call("sound/views", Value::Null), json!({ "views": [0, 1], "active": 1 }));
    assert_eq!(world.view(1)["bank"], Value::Null);
    world.select("sound/banks", 1, world.bank(BOSS));
    assert_eq!(world.view(0)["bank"]["name"], "cs_main");
    assert_eq!(world.view(1)["bank"]["name"], "cs_c3250");
    assert_eq!(world.view(1)["bank"]["state"], "NotRead");
    close(1).unwrap();
    assert_eq!(world.try_call("sound/view", json!({ "view": 1 })).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.call("sound/views", Value::Null), json!({ "views": [0], "active": 0 }));
}

#[test]
fn links_open_banks_sounds_and_events() {
    let world = world();
    let read = || world.try_task("sound/view/read", json!({ "view": 0 }));
    // It waits for the bank
    world.follow("event/|cs_main.bnk/play_s000806100/play");
    assert_eq!(world.view(0)["event"], Value::Null);
    read().unwrap();
    let view = world.view(0);
    assert_eq!((&view["tab"], &view["eventName"]), (&json!("Events"), &json!("Play_s000806100")));
    // The first of its sounds that can be heard
    assert_eq!(json!(world.player().sound), view["toPlay"]);
    let playing: Vec<_> = world.cells("sound/events", 1);
    assert_eq!(playing, ["", "1", "1"]);
    world.call("sound/stop", Value::Null);

    // By the media ID, the place and the ID of an event. This bank is read already
    world.follow("select/CS_MAIN/901");
    assert_eq!(world.view(0)["sound"], world.sound(MAIN, 901));
    world.follow("select/cs_main/1");
    assert_eq!(world.view(0)["sound"], world.sound(MAIN, 900));
    world.follow("select/cs_main/1679484238");
    assert_eq!(world.view(0)["eventName"], "Play_c325008100");
    assert_eq!(world.player().state, ed_sound::backend::PlayerState::Stopped);

    let error = world
        .host
        .edit_project(world.id, |project| ed_sound::backend::SoundEditor.navigate(project, &["select", "nothing"]));
    assert_eq!(error.unwrap_err().code, ErrorCode::NotFound);
    world.follow("event/cs_c3250/Play_nothing");
    assert_eq!(read().unwrap_err().code, ErrorCode::NotFound);
    // Only once
    read().unwrap();

    world.follow("find/a/b");
    world.follow("find/a/b");
    assert_eq!(world.view(0)["find"], json!({ "text": "a/b", "number": 2 }));
}

#[test]
fn plays_what_is_selected() {
    let world = world();
    world.show(MAIN);
    let sound = world.sound(MAIN, 900);
    world.select("sound/sounds", 0, sound);
    assert_eq!(world.player().sound, None);
    world.settings(|all| all.sound_editor.SoundEditor_Play_On_Select = true);
    world.select("sound/sounds", 0, world.sound(MAIN, 901));
    assert_eq!(world.player().sound, Some(world.sound(MAIN, 901)));
    // An event whose sounds aren't here is selected as well
    world.show(BOSS);
    world.call("sound/view/play-only", json!({ "view": 0, "on": false }));
    for row in world.rows("sound/events", 0) {
        world.select("sound/events", 0, row.id);
        assert_eq!(world.view(0)["event"], row.id);
    }
}

#[test]
fn a_replacement_until_it_is_saved() {
    let world = world();
    world.show(MAIN);
    let sound = world.sound(MAIN, 15243803);
    world.select("sound/sounds", 0, sound);
    world.revert(MAIN, 15243803);
    world.task("sound/find-edited-banks", Value::Null);
    let row = || world.rows("sound/sounds", 0).remove(0);
    let first = row();
    assert_eq!(first.cells[8], "Reverted to the game's audio, not saved yet.");
    assert!(first.cells[6].starts_with("Vorbis"), "{:?}", first.cells);
    let starred = || {
        let rows = world.rows("sound/banks", 0).into_iter();
        rows.filter(|row| row.cells.get(3).is_some_and(|star| star == "*"))
            .map(|row| row.cells[0].clone())
            .collect::<Vec<_>>()
    };
    // `cs_smain` has the same sound
    assert_eq!(starred(), ["cs_c3250", "cs_main", "cs_smain"]);
    world.edit(|project| project.undo(HISTORY).map(|_| ()));
    assert_eq!(row().cells[8], "");
    world.edit(|project| project.redo(HISTORY).map(|_| ()));
    world.save();

    // The bank is read again and has the same sound selected
    assert_eq!(world.view(0)["bank"]["state"], "NotRead");
    world.task("sound/view/read", json!({ "view": 0 }));
    assert_eq!(world.view(0)["sound"], sound);
    assert_eq!((row().cells[8].as_str(), starred()), ("", Vec::new()));
}

/// What shows a name follows it, also when it was changed on the page of the aliases.
#[test]
fn a_new_name_is_in_every_list() {
    let world = world();
    world.show(BOSS);
    world.select("sound/sounds", 0, world.rows("sound/sounds", 0)[0].id);
    let open = |list: &str| world.call("list/open", json!({ "source": list, "args": { "view": 0 } }));
    let lists = ["sound/banks", "sound/sounds", "sound/events"].map(open);
    world.events.lock().unwrap().clear();
    world.task("sound/set-alias", json!({ "number": "325008100", "name": "Quiet Roar" }));
    assert_eq!(world.rows("sound/sounds", 0)[0].cells[4], "Quiet Roar");
    assert_eq!(world.properties()["alias"], json!({ "number": "325008100", "name": "Quiet Roar" }));
    let events = world.events.lock().unwrap();
    let is_told = |docs: &Value| {
        events.iter().any(|event| match event {
            sb_contract::Event::DocChanged(change) => {
                change.docs.iter().any(|doc| docs.as_array().unwrap().contains(&json!(doc)))
            }
            _ => false,
        })
    };
    assert!(lists.iter().all(|list| is_told(&list["docs"])), "{events:?}");
    assert!(is_told(&world.view(0)["docs"]));
}

/// The project of the browser test `ui/e2e/script-sound-ui.spec.ts`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (path, data) in &fixture::<Case>("er").files {
        let (path, data) = (folder.join(path), world::from_base64(data));
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert_eq!(fs::read(&path).unwrap(), data, "{}", path.display());
    }
}
