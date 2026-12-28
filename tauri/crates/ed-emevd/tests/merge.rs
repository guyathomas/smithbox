//! A tiny DS3 mod. The samples exercise the real task registry, list rows, documents and history.
mod world;

use ed_emevd::emevd_core::{EmevdData, EventEdit};
use ed_emevd::merge::EmevdMerger;
use sb_contract::services::full_mod_merger::{FullModMerger, MergeInput, ModFile};
use sb_contract::{HistoryId, ProjectType, TaskContext};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_scripts::emevd::{Emevd, Event, Game, Instruction, Parameter, RestBehaviorType};
use serde_json::{json, Value};

use world::World;

const MAP: &str = "m10_00_00_00";
const COMMON: &str = "common_func";

fn script(events: Vec<Event>) -> Emevd {
    Emevd { events, ..Emevd::new(Game::DarkSouls3) }
}

fn event(id: i64, lines: Vec<Instruction>) -> Event {
    Event { instructions: lines, ..Event::new(id, RestBehaviorType::Default) }
}

fn call(id: i32) -> Instruction {
    Instruction::new(2000, 0, [0, id, 0i32].into_iter().flat_map(i32::to_le_bytes).collect())
}

fn flag(id: i32) -> Instruction {
    Instruction::new(1003, 2, [&[0, 1, 0, 0][..], &id.to_le_bytes()].concat())
}

fn flags(id: i64, values: &[i32]) -> Event {
    event(id, values.iter().copied().map(flag).collect())
}

fn file(folder: &str, name: &str, file: Emevd) -> (String, Vec<u8>) {
    let suffix = if name == COMMON { ".dcx" } else { "" };
    (format!("{folder}/event/{name}.emevd{suffix}"), file.to_bytes().unwrap())
}

fn world(base: Emevd, mine: Emevd, other: Emevd, extra: Vec<(String, Vec<u8>)>) -> World {
    let mut files = vec![file("game", MAP, base), file("project", MAP, mine), file("mod", MAP, other)];
    files.extend(extra);
    World::of(ProjectType::DS3, &files)
}

fn analyse(w: &World) -> Value {
    w.run(
        "emevd/merge/analyse",
        json!({
            "from":{"kind":"Folder","path":w.folder.join("mod/event")}, "view":0, "removals":true, "conflicts":"AskEach"
        }),
    )
    .unwrap();
    w.of_view("emevd/merge/state")
}

fn apply(w: &World, plan: &Value) -> Result<Value, String> {
    w.run("emevd/merge/apply", json!({"view":0,"run":plan["run"]}))
}

fn rows(w: &World, plan: &Value, name: &str) -> Vec<Value> {
    let group = plan["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["label"].as_str().unwrap().starts_with(name))
        .unwrap_or_else(|| panic!("{plan}"));
    let args = json!({"view":0,"run":plan["run"],"group":group["id"],"filter":"All"});
    let list = w.call("list/open", json!({"source":"emevd/merge","args":args}));
    w.call("list/window", json!({"list":list["list"],"first":0,"count":100}))["rows"].as_array().unwrap().clone()
}

fn row(w: &World, plan: &Value, name: &str, label: &str) -> Value {
    let rows = rows(w, plan, name);
    rows.iter().find(|row| row["cells"][2] == label).unwrap_or_else(|| panic!("{rows:?}")).clone()
}

fn choose(w: &World, plan: &Value, item: &Value, choice: &str) {
    w.call("emevd/merge/choose", json!({"view":0,"run":plan["run"],"items":[item["id"]],"choice":choice}));
}

fn current(w: &World, name: &str) -> Emevd {
    w.host
        .read_project(w.id, |p| {
            let file = EmevdData::of(p)?.file_named(name).unwrap().read()?;
            let mut result = file.head().clone();
            result.events = file.events().iter().map(|doc| doc.event().clone()).collect();
            Ok(result)
        })
        .unwrap()
}

fn edit_id(w: &World, name: &str, id: i64, new: i64) {
    w.host
        .edit_project(w.id, |p| {
            let mut edit = EventEdit::new(p)?;
            let uid = edit.data().file_named(name).unwrap().with_id(id).unwrap().uid;
            edit.set_id(uid, new)?;
            let step = edit.finish("Rename").unwrap();
            p.execute(HistoryId { editor: "emevd", view: 0 }, Box::new(step))
        })
        .unwrap();
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-emevd/merge", ed_emevd::merge::register);
}

#[test]
fn independent_lines_and_header_properties_added_and_removed_events_share_one_undo() {
    let base = script(vec![flags(1, &[1, 2, 3]), flags(3, &[3]), flags(4, &[4])]);
    let mine = script(vec![flags(1, &[11, 2, 3]), flags(3, &[3]), flags(4, &[44])]);
    let mut other = script(vec![flags(1, &[1, 2, 33]), flags(2, &[2])]);
    other.events[0].rest_behavior = RestBehaviorType::Restart;
    other.string_data = vec![0, 0, 0, 0];
    other.linked_file_offsets = vec![0];
    let w = world(base, mine.clone(), other.clone(), vec![]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    assert_eq!(row(&w, &plan, MAP, "4")["cells"][1], "Mine");
    apply(&w, &plan).unwrap();
    let mut expected = other;
    expected.events[0].instructions[0] = flag(11);
    expected.events.push(flags(4, &[44]));
    assert_eq!(current(&w, MAP), expected);
    w.undo();
    assert_eq!(current(&w, MAP), mine);
    w.call("edit/redo", json!({"editor":"emevd","view":0}));
    assert_eq!(current(&w, MAP), expected);
}

#[test]
fn saving_a_merge_requires_the_loaded_script_and_tracks_undo_after_save() {
    let before = script(vec![flags(1, &[1])]);
    let after = script(vec![flags(1, &[2])]);
    let w = world(before.clone(), before.clone(), after.clone(), vec![]);
    apply(&w, &analyse(&w)).unwrap();
    let target = w.folder.join(format!("project/event/{MAP}.emevd"));
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let save = || sb_edit::save(&cx, |p| ed_emevd::emevd_core::pending_files(p, sb_contract::SaveScope::All)).unwrap();
    let competing = script(vec![flags(1, &[3])]).to_bytes().unwrap();
    std::fs::write(&target, &competing).unwrap();
    let rejected = save();
    assert_eq!(rejected.failed[0].error.code, sb_contract::ErrorCode::Conflict);
    assert!(rejected.saved.is_empty());
    assert_eq!(std::fs::read(&target).unwrap(), competing);
    assert_eq!(current(&w, MAP), after);

    std::fs::write(&target, before.to_bytes().unwrap()).unwrap();
    assert_eq!(save().saved.len(), 1);
    let stored = || sb_containers::read_file::<Emevd>(&std::fs::read(&target).unwrap()).unwrap().0;
    assert_eq!(stored(), after);
    w.undo();
    assert_eq!(save().saved.len(), 1);
    assert_eq!(stored(), before);
    w.call("edit/redo", json!({"editor":"emevd","view":0}));
    assert_eq!(save().saved.len(), 1);
    assert_eq!(stored(), after);
}

#[test]
fn overlapping_hunks_are_independent_and_disabling_line_merging_offers_a_body_conflict() {
    let base = script(vec![flags(1, &[1, 2, 3, 4, 5])]);
    let mine = script(vec![flags(1, &[11, 2, 33, 4, 5])]);
    let other = script(vec![flags(1, &[12, 2, 32, 4, 55])]);
    let w = world(base, mine, other, vec![]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 2, "{plan}");
    assert!(apply(&w, &plan).is_err());
    let all = row(&w, &plan, MAP, "1 → merge lines");
    choose(&w, &plan, &all, "Mine");
    assert_eq!(w.of_view("emevd/merge/state")["unresolved"], 0);
    let first = row(&w, &plan, MAP, "1 → lines #1");
    choose(&w, &plan, &first, "Theirs");
    assert_eq!(row(&w, &plan, MAP, "1 → merge lines")["cells"][1], "Theirs");
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, MAP).events[0], flags(1, &[12, 2, 33, 4, 55]));
    w.undo();
    w.host.shared.update::<sb_settings::Settings, _>(|s| s.emevd_editor.EmevdEditor_Merge_Lines = false);
    let new = analyse(&w);
    assert_eq!(new["unresolved"], 1);
    assert_eq!(row(&w, &new, MAP, "1 → body")["cells"][0], "Conflict");
    assert!(apply(&w, &plan).is_err());
}

#[test]
fn simultaneous_insertions_repair_skip_counts_parameters_and_preserve_layers() {
    let skip = |n| Instruction::new(1000, 3, vec![n, 0, 0, 0]);
    let param = |i| Parameter { instruction_index: i, target_start_byte: 4, byte_count: 4, ..Default::default() };
    let base = event(1, vec![skip(1), flag(10), flag(99)]);
    let mut mine = event(1, vec![skip(2), flag(11), flag(10), flag(99)]);
    mine.instructions[1].layer = Some(8);
    let mut other = event(1, vec![skip(2), flag(12), flag(10), flag(99)]);
    other.parameters = vec![param(1)];
    let w = world(script(vec![base]), script(vec![mine.clone()]), script(vec![other]), vec![]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 0, "{:?}", rows(&w, &plan, MAP));
    apply(&w, &plan).unwrap();
    let result = &current(&w, MAP).events[0];
    assert_eq!(result.instructions, vec![skip(3), mine.instructions[1].clone(), flag(12), flag(10), flag(99)]);
    assert_eq!(result.parameters, vec![param(2)]);
}

#[test]
fn a_changed_event_is_stale_but_other_edits_are_still_applied() {
    let base = script(vec![flags(1, &[1]), flags(2, &[2])]);
    let other = script(vec![flags(1, &[11]), flags(2, &[22])]);
    let w = world(base.clone(), base, other, vec![]);
    w.open(MAP);
    let plan = analyse(&w);
    edit_id(&w, MAP, 1, 3);
    let result = apply(&w, &plan).unwrap();
    assert!(result.to_string().contains("Stale"), "{result}");
    assert_eq!(current(&w, MAP), script(vec![flags(3, &[1]), flags(2, &[22])]));
    w.undo();
    assert_eq!(current(&w, MAP), script(vec![flags(3, &[1]), flags(2, &[2])]));
}

fn shared_world() -> World {
    let base = script(vec![flags(0, &[1])]);
    let mine = script(vec![event(0, vec![call(100), flag(1)]), flags(101, &[1])]);
    let other = script(vec![event(0, vec![flag(1), call(100)]), event(50, vec![call(100), call(200)])]);
    world(
        base,
        mine,
        other,
        vec![
            file("game", COMMON, script(vec![])),
            file("project", COMMON, script(vec![flags(100, &[1])])),
            file("mod", COMMON, script(vec![flags(100, &[2]), event(200, vec![call(201)]), flags(201, &[3])])),
        ],
    )
}

#[test]
fn shared_event_ids_redirect_only_incoming_calls_and_dependencies_follow_transitively() {
    let w = shared_world();
    let plan = analyse(&w);
    let conflict = row(&w, &plan, COMMON, "100");
    let rename = |id: &str| {
        w.try_call("emevd/merge/new-id", json!({"view":0,"run":plan["run"],"item":conflict["id"],"value":id}))
    };
    assert!(conflict["cells"][3].as_str().unwrap().contains("102"), "{plan}");
    for bad in ["101", "200", "4294967296", "-1", "other"] {
        assert!(rename(bad).is_err(), "{bad}");
    }
    rename("102").unwrap();
    assert_eq!(row(&w, &plan, COMMON, "100")["cells"][7], "102");
    for target in ["200", "201"] {
        choose(&w, &plan, &row(&w, &plan, COMMON, target), "Mine");
    }
    assert!(w.of_view("emevd/merge/state")["notices"].to_string().contains("200"));
    choose(&w, &plan, &row(&w, &plan, MAP, "50"), "Theirs");
    for target in ["200", "201"] {
        assert_eq!(row(&w, &plan, COMMON, target)["cells"][1], "Theirs");
    }
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, MAP).events[0].instructions, vec![call(100), flag(1), call(102)]);
    assert_eq!(current(&w, MAP).events[1].instructions, vec![call(102), call(200)]);
    let shared = current(&w, COMMON);
    assert!(shared.events.contains(&flags(100, &[1])));
    assert!(shared.events.contains(&flags(102, &[2])));
    w.undo();
    assert_eq!(current(&w, COMMON).events, vec![flags(100, &[1])]);
    assert_eq!(current(&w, MAP).events.len(), 2);
}

#[test]
fn a_renumbering_that_became_unsafe_refuses_the_entire_edit() {
    let w = shared_world();
    w.open(MAP);
    let plan = analyse(&w);
    let conflict = row(&w, &plan, COMMON, "100");
    w.call("emevd/merge/new-id", json!({"view":0,"run":plan["run"],"item":conflict["id"],"value":"102"}));
    edit_id(&w, MAP, 101, 102);
    assert!(apply(&w, &plan).is_err());
    assert_eq!(current(&w, COMMON).events, vec![flags(100, &[1])]);
    assert_eq!(current(&w, MAP).events.len(), 2);
}

#[test]
fn loose_files_are_added_only_with_a_known_destination_and_duplicate_events_are_never_removed() {
    let base = script(vec![flags(9, &[1])]);
    let other = script(vec![flags(9, &[2]), flags(9, &[3]), flags(10, &[4])]);
    let extra = file("mod", "new", script(vec![flags(11, &[3])]));
    let w = world(base.clone(), base, other, vec![extra.clone()]);
    let plan = analyse(&w);
    assert!(plan["notices"].to_string().contains("Duplicate_Event"));
    assert_eq!(plan["extras"], json!(["/event/new.emevd"]));
    let add = json!({"view":0,"run":plan["run"],"paths":plan["extras"]});
    w.run("emevd/merge/add-files", add).unwrap();
    assert_eq!(std::fs::read(w.folder.join("project/event/new.emevd")).unwrap(), extra.1);
    assert!(w.names("files").iter().any(|name| name == "new"));
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, MAP).events, vec![flags(10, &[4]), flags(9, &[1])]);
}

#[test]
fn full_mod_preserves_omitted_events_and_resolves_line_conflicts_per_hunk() {
    let w = shared_world();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let merger = EmevdMerger;
    assert!(merger.takes("/event/map.emevd.dcx"));
    assert!(merger.takes("EVENT\\MAP.EMEVD"));
    assert!(!merger.takes("/other/map.emevd"));
    let base = script(vec![flags(1, &[1, 2, 3]), flags(2, &[9])]).to_bytes().unwrap();
    let mine = script(vec![flags(1, &[11, 2, 33]), flags(2, &[9])]).to_bytes().unwrap();
    let other = script(vec![flags(1, &[21, 2, 23])]).to_bytes().unwrap();
    let mods = [ModFile { name: "M", bytes: &mine }, ModFile { name: "O", bytes: &other }];
    let input = MergeInput { path: "event/map.emevd", vanilla: Some(&base), mods: &mods };
    let out = merger.merge_with(&cx, input, &mut |item| item.path.ends_with("#2")).unwrap();
    assert_eq!(out.conflicts.len(), 2);
    assert_eq!(Emevd::from_bytes(&out.bytes).unwrap().events, vec![flags(1, &[11, 2, 23]), flags(2, &[9])]);
}

#[test]
fn duplicate_labels_in_disjoint_insertions_renumber_the_incoming_goto_only() {
    let goto = |n| Instruction::new(1000, 103, vec![n, 0, 0, 0]);
    let label = |n| Instruction::new(1014, n, vec![]);
    let base = flags(1, &[1, 2, 3]);
    let mine = event(1, vec![goto(5), flag(1), label(5), flag(2), flag(3)]);
    let other = event(1, vec![flag(1), flag(2), goto(5), flag(3), label(5)]);
    let w = world(script(vec![base]), script(vec![mine]), script(vec![other]), vec![]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 0, "{:?}", rows(&w, &plan, MAP));
    apply(&w, &plan).unwrap();
    let expected = vec![goto(5), flag(1), label(5), flag(2), goto(0), flag(3), label(0)];
    assert_eq!(current(&w, MAP).events[0].instructions, expected);
}

#[test]
fn a_parameterized_skip_requires_a_whole_body_decision() {
    let body = |a, b| Event {
        parameters: vec![Parameter { instruction_index: 0, target_start_byte: 0, byte_count: 1, ..Default::default() }],
        ..event(1, vec![Instruction::new(1000, 3, vec![1, 0, 0, 0]), flag(a), flag(2), flag(b)])
    };
    let w = world(script(vec![body(1, 3)]), script(vec![body(11, 3)]), script(vec![body(1, 33)]), vec![]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 1);
    let conflict = row(&w, &plan, MAP, "1 → body");
    assert_eq!(conflict["cells"][3], "Parameter_Skip");
}

#[test]
fn incoming_duplicate_labels_with_a_dynamic_goto_remain_a_body_conflict() {
    let goto = Instruction::new(1000, 103, vec![5, 0, 0, 0]);
    let label = Instruction::new(1014, 5, vec![]);
    let base = flags(1, &[1, 2, 3]);
    let mine = event(1, vec![flag(1), label.clone(), flag(2), flag(3)]);
    let mut other = event(1, vec![flag(1), flag(2), goto, flag(3), label]);
    other.parameters.push(Parameter {
        instruction_index: 2,
        target_start_byte: 0,
        byte_count: 1,
        ..Default::default()
    });
    let w = world(script(vec![base]), script(vec![mine]), script(vec![other]), vec![]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 1);
    let conflict = row(&w, &plan, MAP, "1 → body");
    assert_eq!(conflict["cells"][3], "Label_Clash");
}
