//! The graph and the properties of the Time Act Editor.

mod common;

use std::fs;
use std::sync::Arc;

use common::*;
use ed_param::bank::{Bank, ParamBanks};
use ed_tae::tae_edit::history;
use ed_tae::ui::{ANIMATION, EVENT, TIME_ACT};
use sb_contract::{ErrorCode, ProjectType, Result};
use sb_edit::Edit;
use sb_params::{Param, ParamDef};
use sb_settings::Assets;
use serde_json::{json, Value};

/// Elden Ring with an animation selected in view 0. All sources are read.
fn showing(source: &str, name: &str) -> World {
    let world = World::new(ProjectType::ER, &files_of(&fixture("tae_data/er")));
    world.load();
    world.open_all();
    let source = world.source(source);
    world.call("tae/view/select-source", json!({ "view": 0, "source": source })).unwrap();
    let animation = world.animation(name);
    world.call("tae/view/select-animation", json!({ "view": 0, "animation": animation })).unwrap();
    world
}

impl World {
    /// Of the source that the view shows.
    fn animation(&self, name: &str) -> u32 {
        self.read(|project, banks| {
            let view = project.parts.get::<ed_tae::tae_edit::TimeActViews>().unwrap().get(0).unwrap();
            let source = banks.source(view.source().unwrap()).unwrap();
            let entries = source.entries().iter().filter_map(|entry| Some((entry, entry.time_act.as_ref()?)));
            let mut all = entries.flat_map(|(entry, time_act)| time_act.animations.iter().map(move |one| (entry, one)));
            all.find(|(entry, one)| source.animation_name(entry, one) == name).unwrap().1.uid
        })
    }

    fn graph(&self) -> Value {
        self.call("tae/graph", json!({ "view": 0 })).unwrap()
    }

    /// Type, row, first and last frame of the bars.
    fn bars(&self) -> Vec<(i32, u32, f64, Option<f64>)> {
        let graph = self.graph();
        let bar = |bar: &Value| {
            let row = bar["row"].as_u64().unwrap();
            let event_type = graph["tracks"][row as usize]["eventType"].as_i64().unwrap();
            let round = |at: &Value| at.as_f64().map(f64::round);
            (event_type as i32, row as u32, round(&bar["start"]).unwrap(), round(&bar["end"]))
        };
        graph["bars"].as_array().unwrap().iter().map(bar).collect()
    }

    fn event(&self, bar: usize) -> u32 {
        self.graph()["bars"][bar]["id"].as_u64().unwrap() as u32
    }

    fn pick(&self, pick: Value) {
        self.call("tae/graph/pick", json!({ "view": 0, "pick": pick })).unwrap();
    }

    fn selected(&self) -> Vec<u32> {
        serde_json::from_value(self.graph()["selected"].clone()).unwrap()
    }

    fn drag(&self, drag: Value) -> Value {
        let animation = self.graph()["animation"].clone();
        self.call("tae/graph/drag", json!({ "view": 0, "animation": animation, "drag": drag })).unwrap()
    }

    fn tracks(&self, change: Value) {
        self.call("tae/graph/tracks", json!({ "view": 0, "change": change })).unwrap();
    }

    fn undo(&self) {
        self.edit(|project| project.undo(history(0))).unwrap();
    }

    fn properties(&self, source: &str, objects: &[u32]) -> Vec<Value> {
        let target = json!({ "source": source, "objects": objects, "view": 0 });
        let rows = self.call("props/rows", json!({ "target": target, "open": [] })).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    /// Path and value of the rows.
    fn values(&self, source: &str, objects: &[u32]) -> Vec<String> {
        let row = |row: &Value| {
            format!("{} = {}", row["path"].as_str().unwrap(), row["cells"][0]["text"][0].as_str().unwrap())
        };
        self.properties(source, objects).iter().map(row).collect()
    }

    fn set(&self, source: &str, objects: &[u32], path: &str, text: &str) -> Result<Value> {
        let target = json!({ "source": source, "objects": objects, "view": 0 });
        let edit = json!({ "kind": "Set", "path": path, "text": [text] });
        self.call("props/edit", json!({ "target": target, "history": history(0), "edit": edit }))
    }
}

const NAMES: [&str; 2] = ["a001_003000", "a001_003001"];

#[test]
fn the_graph_has_a_row_for_each_type() {
    let world = showing("c3000", NAMES[0]);
    let graph = world.graph();
    let labels: Vec<_> = graph["rows"].as_array().unwrap().iter().map(|row| row["label"].clone()).collect();
    assert_eq!(labels, ["[0] ChrActionFlag", "[5] CommonBehavior", "", "[129] Wwise_PlaySound_BySlot"]);
    // The two of type 5 overlap
    assert_eq!(
        world.bars(),
        [(0, 0, 30.0, Some(90.0)), (5, 1, 0.0, Some(90.0)), (5, 2, 30.0, Some(90.0)), (129, 3, 15.0, Some(120.0))]
    );
    assert_eq!((&graph["extent"], &graph["length"]), (&json!([-10.0, 130.0]), &json!(120.0)));

    world.pick(json!({ "kind": "box", "rows": [1, 2], "span": { "start": 0, "end": 10 }, "add": false }));
    assert_eq!(world.selected(), [world.event(1)]);
    world.pick(json!({ "kind": "box", "rows": [0, 3], "span": { "start": 100, "end": 110 }, "add": true }));
    assert_eq!(world.selected(), [world.event(1), world.event(3)]);
    world.pick(json!({ "kind": "toggle", "id": world.event(1) }));
    assert_eq!(world.selected(), [world.event(3)]);
    world.call("tae/graph/select-all", json!({ "view": 0 })).unwrap();
    assert_eq!(world.selected().len(), 4);
    assert_eq!(world.graph()["bars"][0]["primary"], true);
    world.pick(json!({ "kind": "none" }));
    assert!(world.selected().is_empty());
}

#[test]
fn events_are_dragged_added_and_copied() {
    let world = showing("c3000", NAMES[0]);
    let id = world.event(0);
    assert_eq!(world.drag(json!({ "kind": "move", "id": id, "by": 5.0, "copy": false })), Value::Null);
    world.pick(json!({ "kind": "only", "id": id }));
    world.pick(json!({ "kind": "add", "id": world.event(1) }));
    // The second begins at 0, and the graph at -10
    world.drag(json!({ "kind": "move", "id": id, "by": -20.0, "copy": false }));
    assert_eq!(world.bars()[..2], [(0, 0, 20.0, Some(80.0)), (5, 1, -10.0, Some(80.0))]);
    world.undo();
    world.drag(json!({ "kind": "end", "id": id, "by": -200.0 }));
    assert_eq!(world.bars()[..2], [(0, 0, 30.0, Some(31.0)), (5, 1, 0.0, Some(1.0))]);
    world.undo();

    world.call("tae/graph/copy", json!({ "view": 0 })).unwrap();
    assert_eq!(world.graph()["copied"], 2);
    world.call("tae/graph/paste", json!({ "view": 0, "frame": 200.0 })).unwrap();
    let pasted: Vec<_> = world.bars().into_iter().filter(|bar| bar.2 >= 200.0).collect();
    assert_eq!(pasted, [(0, 0, 230.0, Some(290.0)), (5, 1, 200.0, Some(290.0))]);
    assert_eq!(world.selected().len(), 2);
    world.undo();
    world.call("tae/graph/duplicate", json!({ "view": 0 })).unwrap();
    assert_eq!(world.bars().len(), if world.selected().is_empty() { 4 } else { 6 });
    world.pick(json!({ "kind": "none" }));

    let count = world.bars().len();
    world.call("tae/graph/create", json!({ "view": 0, "eventType": 1, "frame": 12.0 })).unwrap();
    assert_eq!((world.bars().len(), world.selected().len()), (count + 1, 1));
    assert!(world.bars().contains(&(
        1,
        world.graph()["bars"].as_array().unwrap().iter().find(|bar| bar["selected"] == true).unwrap()["row"]
            .as_u64()
            .unwrap() as u32,
        12.0,
        Some(22.0)
    )));
    let types = world.call("tae/graph/event-types", json!({ "view": 0 })).unwrap();
    assert_eq!(types[1], json!({ "eventType": 1, "name": "[1] AttackBehavior" }));
}

#[test]
fn hidden_types_leave_the_selection() {
    let world = showing("c3000", NAMES[0]);
    world.tracks(json!({ "kind": "Select", "eventType": 5 }));
    assert_eq!(world.selected().len(), 2);
    world.tracks(json!({ "kind": "Collapse", "eventType": 5, "collapsed": true }));
    let graph = world.graph();
    assert_eq!(graph["rows"].as_array().unwrap().len(), 3);
    assert_eq!(graph["rows"][1]["label"], "[5] CommonBehavior (collapsed)");
    world.tracks(json!({ "kind": "Hide", "eventType": 5 }));
    assert_eq!((world.selected().len(), world.bars().len()), (0, 2));
    world.tracks(json!({ "kind": "Only", "eventType": 129 }));
    let graph = world.graph();
    assert_eq!((world.bars().len(), &graph["only"], &graph["hiddenTypes"]), (1, &json!(129), &json!(1)));
    // It holds for the other animations too
    let other = world.animation(NAMES[1]);
    world.call("tae/view/select-animation", json!({ "view": 0, "animation": other })).unwrap();
    assert_eq!(world.bars(), []);
    world.tracks(json!({ "kind": "ShowAll" }));
    assert_eq!(world.bars().len(), 4);
}

#[test]
fn imported_events_can_only_be_looked_at() {
    let world = showing("c0000", "a033_003002");
    let graph = world.graph();
    assert_eq!(graph["import"]["originTimeAct"], "a033");
    assert_eq!(graph["import"]["origin"], world.animation("a033_003000"));
    assert!(graph["bars"].as_array().unwrap().iter().all(|bar| bar["locked"] == true));
    world.pick(json!({ "kind": "only", "id": world.event(0) }));
    world.call("tae/graph/select-all", json!({ "view": 0 })).unwrap();
    assert!(world.selected().is_empty());
    let animation = graph["animation"].as_u64().unwrap() as u32;
    world.set(ANIMATION, &[animation], "ImportFromAnimID", "5").unwrap();
    assert_eq!(world.graph()["import"]["origin"], Value::Null);
    assert_eq!(world.bars(), []);
    world.set(ANIMATION, &[animation], "MiniHeaderType", "Standard").unwrap();
    assert_eq!(world.bars().len(), 4);
}

/// The widget and the menu of a row, by its path.
fn row<'a>(rows: &'a [Value], path: &str) -> &'a Value {
    rows.iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("no {path}"))
}

#[test]
fn events_of_one_type_are_edited_together() {
    let world = showing("c3000", NAMES[0]);
    world.tracks(json!({ "kind": "Select", "eventType": 5 }));
    let info = world.call("tae/properties", json!({ "view": 0 })).unwrap();
    assert_eq!((&info["selected"], &info["sameType"], &info["noLayout"]), (&json!(2), &json!(true), &Value::Null));
    assert_eq!((&info["timeActName"], &info["animationName"]), (&json!("a001"), &json!(NAMES[0])));
    let events: Vec<u32> = serde_json::from_value(info["events"].clone()).unwrap();
    let other = [events[1]];
    assert_eq!(
        world.values(EVENT, &events)[1..],
        [
            "StartTime = 0 (0f)",
            "EndTime = 3 (90f)",
            "Unk04 = 0",
            "Group = Type 5, data 0 (1 event(s))",
            "Parameters/AttackIndex (0-8) = 0",
            "Parameters/BehaviorJudgeID = 0",
            "Parameters/Unk08 = False",
        ]
    );
    // Each keeps its own start
    world.set(EVENT, &events, "EndTime", "60f").unwrap();
    assert_eq!(world.values(EVENT, &other)[1..3], ["StartTime = 1 (30f)", "EndTime = 2 (60f)"]);
    world.undo();
    assert_eq!(world.values(EVENT, &other)[2], "EndTime = 3 (90f)");
    world.set(EVENT, &events, "Parameters/BehaviorJudgeID", "12").unwrap();
    world.set(EVENT, &events, "Parameters/Unk08", "True").unwrap();
    assert_eq!(world.values(EVENT, &other)[6..], ["Parameters/BehaviorJudgeID = 12", "Parameters/Unk08 = True"]);
    assert_eq!(world.set(EVENT, &events, "Unk04", "0").unwrap(), Value::Null);
    let refusals = [("StartTime", "x"), ("Unk04", "1.5"), ("Parameters/BehaviorJudgeID", "12a")];
    let refusals = refusals.map(|(path, text)| world.set(EVENT, &events, path, text).unwrap_err().message);
    assert_eq!(refusals[0], "'x' isn't a valid time for Start Time. Type seconds (0.5) or frames (15f).");
    assert_eq!(refusals[2], "'12a' isn't a valid s32 value.");

    // One of another type: only the first is edited
    world.pick(json!({ "kind": "add", "id": world.event(0) }));
    let info = world.call("tae/properties", json!({ "view": 0 })).unwrap();
    assert_eq!(
        (&info["selected"], &info["sameType"], &info["events"]),
        (&json!(3), &json!(false), &json!([events[0]]))
    );

    let filter = |text: &str| world.call("tae/properties/filter", json!({ "view": 0, "text": text, "exact": false }));
    filter("judge").unwrap();
    let left = world.values(EVENT, &events);
    // The times are always there
    assert_eq!(left, ["StartTime = 0 (0f)", "EndTime = 3 (90f)", "Parameters/BehaviorJudgeID = 12"]);
}

#[test]
fn an_enum_is_chosen_by_name() {
    let world = showing("c3000", NAMES[0]);
    let event = [world.event(0)];
    let rows = world.properties(EVENT, &event);
    let chosen = rows.iter().find(|row| row["widget"]["kind"] == "Enum").unwrap();
    let path = chosen["path"].as_str().unwrap();
    let name = &chosen["widget"]["options"]["Named"];
    assert_eq!(
        world.call("props/options", json!({ "source": EVENT, "name": "c3000/0/x" })).unwrap_err().code,
        ErrorCode::NotFound
    );
    let options = world.call("props/options", json!({ "source": EVENT, "name": name })).unwrap();
    let option = options[3]["value"].as_str().unwrap();
    world.set(EVENT, &event, path, option).unwrap();
    assert!(world.values(EVENT, &event).contains(&format!("{path} = {option}")));
}

/// c3000 is new. c0000 is also in the game, with some events changed.
#[test]
fn a_changed_event_says_what_the_game_has() {
    let world = showing("c0000", "a000_003000");
    let event = world.event(0);
    let mark = |event: u32| row(&world.properties(EVENT, &[event]), "Vanilla").clone();
    assert_eq!(mark(event)["widget"]["data"], json!({ "status": "Unchanged", "canRevert": false }));
    assert_eq!(world.graph()["bars"][0].get("corner"), None);

    world.pick(json!({ "kind": "only", "id": event }));
    world.set(EVENT, &[event], "Unk04", "7").unwrap();
    world.set(EVENT, &[event], "EndTime", "100").unwrap();
    let changed = mark(event);
    assert_eq!(changed["widget"]["data"], json!({ "status": "Modified", "canRevert": true }));
    let help = changed["help"].as_str().unwrap();
    assert!(help.ends_with("\n\nEnd Time, game: 4 (120f)\nUnk04, game: 0"), "{help}");
    let graph = world.graph();
    let bar = graph["bars"].as_array().unwrap().iter().find(|bar| bar["id"] == event).unwrap();
    assert_eq!((&bar["corner"], &bar["end"]), (&json!("var(--ImGui_Vanilla_Modified_Text)"), &Value::Null));
    assert_eq!(graph["revertible"], 1);
    let animation = graph["animation"].as_u64().unwrap() as u32;
    let rows = world.properties(ANIMATION, &[animation]);
    assert!(row(&rows, "Vanilla")["help"].as_str().unwrap().ends_with("1 event(s) changed"));
    let (time_act, name) = world.read(|_, banks| {
        let entry = banks.find_animation(animation).unwrap().1;
        (entry.uid, entry.file.name.clone())
    });
    let rows = world.properties(TIME_ACT, &[time_act]);
    assert!(row(&rows, "Vanilla")["help"].as_str().unwrap().contains("animation(s) changed"), "{name}");
    world.call("tae/event/revert", json!({ "view": 0, "events": null })).unwrap();
    assert_eq!(mark(event)["widget"]["data"]["status"], "Unchanged");
}

#[test]
fn an_event_without_a_layout_is_edited_as_bytes() {
    let world = showing("c3000", NAMES[0]);
    world.tracks(json!({ "kind": "Select", "eventType": 5 }));
    let events = world.selected();
    // Longer than the layout, with something after its end
    world.edit(|project| {
        let mut bytes = vec![0; 24];
        (bytes[0], bytes[4], bytes[20]) = (1, 2, 3);
        let bytes: Vec<_> = events.iter().map(|event| (*event, bytes.clone())).collect();
        let action = ed_tae::tae_edit::actions::EditEvents::bytes(project, 0, &bytes)?.unwrap();
        project.execute(history(0), Box::new(action))
    });
    let info = world.call("tae/properties", json!({ "view": 0 })).unwrap();
    let forced = &info["noLayout"]["forced"];
    assert_eq!((&forced["count"], &forced["dropped"]), (&json!(1), &json!(1)));
    let change = json!({ "offset": "+14", "field": "(past the template, dropped)", "old": "03", "new": "--" });
    assert_eq!(forced["changes"][0], change);
    assert!(info["noLayout"]["reason"].as_str().unwrap().contains("CommonBehavior"));

    let rows = world.properties(EVENT, &events);
    let first = row(&rows, "Bytes/0");
    assert_eq!((&first["label"], &first["widget"]["kind"]), (&json!("+00"), &json!("Bytes")));
    assert!(first["help"].as_str().unwrap().contains("\n+04: u32 2  s32 2  f32 3E-45\n"), "{first}");
    assert_eq!(
        world.set(EVENT, &events, "Bytes/16", "00").unwrap_err().message.split(',').next(),
        Some("'00' isn't 8 bytes of hex")
    );
    world.set(EVENT, &events, "Bytes/16", "0000000000000009").unwrap();
    assert!(world.values(EVENT, &events[1..]).contains(&"Bytes/16 = 00 00 00 00 00 00 00 09".to_owned()));

    world.call("tae/event/force-layout", json!({ "view": 0, "event": events[0] })).unwrap();
    assert!(world.values(EVENT, &events).contains(&"Parameters/BehaviorJudgeID = 2".to_owned()));
}

#[test]
fn what_shares_an_animation_is_listed() {
    let world = showing("c3000", NAMES[0]);
    let links = |name: &str, args: Value| world.call(&format!("tae/properties/{name}"), args).unwrap();
    let imported = links("imported-by", json!({ "animation": world.animation(NAMES[0]) }));
    assert_eq!(imported["text"], "3 animation(s) import this one, 0 of them with its events.");
    let first = &imported["links"][0];
    assert_eq!((&first["label"], &first["timeActName"]), (&json!("a000_003005  (motion)"), &json!("a000")));
    let event = world.event(1);
    let same = links("identical-events", json!({ "event": event, "sameTimes": false }));
    assert_eq!(same["text"], "8 identical event(s) in 6 animation(s).");
    let same = links("identical-events", json!({ "event": event, "sameTimes": true }));
    assert_eq!(same["links"][0]["label"], "a002_003000  0 (0f) - 3 (90f)");
    let none = links("imported-by", json!({ "animation": world.animation("a000_003005") }));
    assert_eq!(none, json!({ "text": "No animation of this source imports this one.", "links": [] }));
}

/// ID, name and fields.
type ParamRow<'a> = (i32, &'a str, &'a [(&'a str, i32)]);

fn param(name: &str, rows: &[ParamRow]) -> Param {
    let def = fs::read(Assets::path(&format!("PARAM/ER/Defs/{name}.xml"))).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&def, true).unwrap()), false, u64::MAX).unwrap();
    for (index, (id, name, fields)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, Some((*name).to_owned()))).unwrap();
        for (field, value) in *fields {
            let column = *param.column(field).unwrap();
            let value = column.parse_value(&value.to_string()).unwrap();
            param.set_value(index, &column, &value).unwrap();
        }
    }
    param
}

/// The rows of BehaviorParam that the judge ID of an event leads to.
#[test]
fn a_judge_id_leads_to_the_behavior_of_the_character() {
    let world = showing("c3000", NAMES[1]);
    let npcs = [
        (30_000_010, "", &[("behaviorVariationId", 30_000)][..]),
        (30_000_011, "", &[("behaviorVariationId", 30_000)]),
        (30_000_020, "", &[("behaviorVariationId", 30_010)]),
        (30_010_000, "", &[("behaviorVariationId", 5)]),
    ];
    let behaviors = [(230_000_007, "Swing", &[][..]), (230_010_007, "", &[]), (200_005_007, "Another's", &[])];
    let params = [("NpcParam", param("NpcParam", &npcs)), ("BehaviorParam", param("BehaviorParam", &behaviors))];
    world.edit(|project| {
        let primary = Bank::of_params(params.map(|(name, param)| (name.to_owned(), param)));
        let mut banks = ParamBanks::default();
        banks.primary = primary;
        project.parts.insert(banks);
        Ok(())
    });
    let event = [world.event(0)];
    world.set(EVENT, &event, "Parameters/BehaviorJudgeID", "7").unwrap();
    let references = || {
        let rows = world.properties(EVENT, &event);
        let decorations = row(&rows, "Parameters/BehaviorJudgeID")["decorations"].as_array().unwrap().clone();
        let shown = decorations.into_iter().filter(|item| item["kind"] == "Reference");
        shown.map(|item| (item["text"].as_str().unwrap().to_owned(), item["command"].clone())).collect::<Vec<_>>()
    };
    let expected = [
        ("230000007: Swing".to_owned(), json!("param/select/-1/BehaviorParam/230000007")),
        ("230010007: Unnamed Row".to_owned(), json!("param/select/-1/BehaviorParam/230010007")),
    ];
    assert_eq!(references(), expected);
    world.set(EVENT, &event, "Parameters/BehaviorJudgeID", "8").unwrap();
    assert_eq!(references(), [("---".to_owned(), Value::Null)]);
}
