//! In-memory DS3 talk scripts exercise the public task and Full Mod Merge services.
mod world;

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-esd/merge", ed_esd::merge::register);
}

use ed_esd::esd_core::{
    bank::{EsdBank, EsdEditor},
    expr_text::compile,
};
use ed_esd::merge::EsdMerger;
use sb_containers::{read_file, BinderFile, Bnd4};
use sb_contract::services::full_mod_merger::{FullModMerger, MergeInput, ModFile};
use sb_contract::{Editor, ErrorCode, SaveScope, TaskContext};
use sb_io::SoulsFile;
use sb_scripts::esd::{CommandCall, Condition, ConditionId, State};
use sb_scripts::Esd;
use serde_json::{json, Value};
use world::{World, SUB};

const MAP: &str = "m30_00_00_00.talkesdbnd";
const TALK: &str = "t300000";

fn code(source: &str) -> Vec<u8> {
    compile(source, None, None).unwrap()
}
fn flag(id: i32) -> CommandCall {
    CommandCall::new(1, 11, vec![code(&id.to_string()), code("1")])
}
fn call(id: i64) -> CommandCall {
    CommandCall::new(6, id as i32, vec![])
}
fn state(ids: &[i32]) -> State {
    State { entry_commands: ids.iter().copied().map(flag).collect(), ..State::default() }
}
fn script(ids: &[i32]) -> Esd {
    let mut result = Esd::new(true, 3);
    result.state_groups.insert(1, [(0, state(ids))].into_iter().collect());
    result
}
fn first(esd: &Esd) -> &State {
    &esd.state_groups[&1][&0]
}
fn first_mut(esd: &mut Esd) -> &mut State {
    &mut esd.state_groups[&1][&0]
}
fn transition(esd: &mut Esd, target: i64, test: &str) -> ConditionId {
    let id = ConditionId(esd.conditions.len());
    esd.conditions.push(Condition { target_state: Some(target), evaluator: code(test), ..Condition::default() });
    id
}
fn binder(folder: &str, entries: &[(&str, &Esd)]) -> (String, Vec<u8>) {
    let mut binder = Bnd4 { version: "17B12F43".to_owned(), ..Bnd4::default() };
    for ((name, esd), id) in entries.iter().zip(1..) {
        let name = Some(format!(r"N:\FDP\data\INTERROOT_win64\script\talk\{name}.esd"));
        binder.files.push(BinderFile { id, name, bytes: esd.to_bytes().unwrap(), ..BinderFile::default() });
    }
    (format!("{folder}/script/talk/{MAP}.dcx"), binder.to_bytes().unwrap())
}
fn world(base: &Esd, mine: &Esd, other: &Esd) -> World {
    World::with_files(vec![
        binder("game", &[(TALK, base)]),
        binder("project", &[(TALK, mine)]),
        binder("mod", &[(TALK, other)]),
    ])
}
fn current(w: &World, name: &str) -> Option<Esd> {
    w.host
        .read_project(w.id, |p| {
            let bank = p.parts.get::<EsdBank>()?;
            let container = bank.find(MAP).unwrap();
            Ok(bank.files_of(container).find(|f| f.name == name).map(|file| file.model().unwrap().to_esd()))
        })
        .unwrap()
}
fn analyse(w: &World) -> Value {
    w.run(
        "esd/merge/analyse",
        json!({
            "from":{"kind":"Folder","path":w.folder.join("mod")}, "view":0, "removals":true, "conflicts":"AskEach"
        }),
    )
    .unwrap();
    w.of_view("esd/merge/state")
}
fn apply(w: &World, plan: &Value) -> Result<Value, String> {
    w.run("esd/merge/apply", json!({"view":0,"run":plan["run"]}))
}
fn request(plan: &Value) -> Value {
    let group = plan["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["label"].as_str().unwrap().contains(TALK))
        .unwrap_or_else(|| panic!("{plan}"));
    json!({"view":0,"run":plan["run"],"group":group["id"],"filter":"All"})
}
fn row(w: &World, plan: &Value, name: &str) -> Value {
    let rows = w.list("esd/merge", request(plan)).1;
    rows.iter()
        .find(|r| r["cells"][2].as_str().unwrap().split(" (").next() == Some(name))
        .unwrap_or_else(|| panic!("{rows:?}"))
        .clone()
}
fn choose(w: &World, plan: &Value, label: &str, choice: &str) {
    let r = row(w, plan, label);
    w.call("esd/merge/choose", json!({"view":0,"run":plan["run"],"items":[r["id"]],"choice":choice}));
}

#[test]
fn independent_state_commands_header_and_whole_scripts_share_one_undo() {
    let base = script(&[1, 2, 3]);
    let mut mine = script(&[11, 2, 3]);
    first_mut(&mut mine).while_commands.push(flag(4));
    let mut other = script(&[1, 2, 33]);
    first_mut(&mut other).exit_commands.push(flag(5));
    other.name = Some("incoming".to_owned());
    let added = script(&[90]);
    let removed = script(&[91]);
    let w = World::with_files(vec![
        binder("game", &[(TALK, &base), ("t300100", &removed)]),
        binder("project", &[(TALK, &mine), ("t300100", &removed)]),
        binder("mod", &[(TALK, &other), ("t300200", &added)]),
    ]);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    apply(&w, &plan).unwrap();
    first_mut(&mut other).entry_commands[0] = flag(11);
    first_mut(&mut other).while_commands.push(flag(4));
    assert_eq!(current(&w, TALK), Some(other.clone()));
    assert_eq!(current(&w, "t300100"), None);
    assert_eq!(current(&w, "t300200"), Some(added.clone()));
    w.undo();
    assert_eq!(current(&w, TALK), Some(mine));
    assert_eq!(current(&w, "t300100"), Some(removed));
    assert_eq!(current(&w, "t300200"), None);
    w.call("edit/redo", json!({"editor":"esd","view":0}));
    assert_eq!(current(&w, TALK), Some(other));
    assert_eq!(current(&w, "t300200"), Some(added));
}

#[test]
fn saving_a_merge_preserves_external_scripts_and_accepts_a_retry_after_restoring_them() {
    let base = script(&[1, 2, 3]);
    let mine = script(&[11, 2, 3]);
    let other = script(&[1, 2, 33]);
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    apply(&w, &plan).unwrap();
    let current_model = current(&w, TALK);
    assert_ne!(current_model, Some(mine.clone()));
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let save = || EsdEditor.save(&cx, SaveScope::All).unwrap();
    let path = w.folder.join(format!("project/script/talk/{MAP}.dcx"));
    let original = std::fs::read(&path).unwrap();
    for external in [binder("project", &[(TALK, &mine), ("t300001", &other)]).1, binder("project", &[(TALK, &other)]).1]
    {
        std::fs::write(&path, &external).unwrap();
        let report = save();
        assert_eq!(std::fs::read(&path).unwrap(), external);
        assert!(report.saved.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(current(&w, TALK), current_model);
    }

    // Non-script files do not belong to the editor. Always take those from the latest binder.
    let mut fresh = read_file::<Bnd4>(&original).unwrap().0;
    fresh.files.push(BinderFile { id: 400, name: Some("readme.txt".into()), bytes: vec![7, 8], ..Default::default() });
    std::fs::write(&path, fresh.to_bytes().unwrap()).unwrap();
    let check = |expected| {
        let report = save();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(!report.saved.is_empty());
        let files = read_file::<Bnd4>(&std::fs::read(&path).unwrap()).unwrap().0.files;
        assert_eq!(files.len(), 2);
        assert_eq!(files.iter().find(|f| f.id == 400).unwrap().bytes, [7, 8]);
        assert_eq!(read_file::<Esd>(&files[0].bytes).unwrap().0, expected);
    };
    check(current_model.unwrap());
    w.undo();
    check(mine);
}

#[test]
fn adding_a_script_in_a_binder_without_ids_then_saving_undo() {
    let base = script(&[1, 2, 3]);
    let extra = script(&[9]);
    let (path, raw) = binder("project", &[(TALK, &base)]);
    let mut project = read_file::<Bnd4>(&raw).unwrap().0;
    project.format = sb_containers::binder::Format::NAMES2;
    let w = World::with_files(vec![
        binder("game", &[(TALK, &base)]),
        (path.clone(), project.to_bytes().unwrap()),
        binder("mod", &[(TALK, &base), ("t300001", &extra)]),
    ]);
    apply(&w, &analyse(&w)).unwrap();
    assert_eq!(current(&w, "t300001"), Some(extra));
    let check_save = |count| {
        let report = EsdEditor.save(&TaskContext::detached(&w.host, Some(w.id)), SaveScope::All).unwrap();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(!report.saved.is_empty());
        let raw = std::fs::read(w.folder.join(&path)).unwrap();
        let entries = read_file::<Bnd4>(&raw).unwrap().0.files;
        assert_eq!(entries.len(), count);
        assert!(entries.iter().all(|entry| entry.id == -1));
    };
    check_save(2);
    w.undo();
    check_save(1);
}

#[test]
fn names_that_collapse_to_the_same_shift_jis_text_are_not_saved() {
    let game = script(&[1]);
    let (path, raw) = binder("project", &[(TALK, &game)]);
    let mut project = read_file::<Bnd4>(&raw).unwrap().0;
    project.unicode = false;
    let before = project.to_bytes().unwrap();
    let w = World::with_files(vec![binder("game", &[(TALK, &game)]), (path.clone(), before.clone())]);
    w.open(MAP);
    w.host
        .edit_project(w.id, |project| {
            let doc = project.parts.get::<EsdBank>()?.find(MAP).unwrap().doc;
            // Both names pass the talk script rule for Unicode decimal digits.
            for name in ["t০", "t১"] {
                ed_esd::esd_core::bank::add_blank_file(project, 0, doc, name)?;
            }
            Ok(())
        })
        .unwrap();
    let report = EsdEditor.save(&TaskContext::detached(&w.host, Some(w.id)), SaveScope::All).unwrap();
    assert_eq!(report.failed.len(), 1);
    assert!(report.saved.is_empty());
    assert_eq!(std::fs::read(w.folder.join(path)).unwrap(), before);
}

#[test]
fn conflicting_hunks_in_one_state_are_separate_choices() {
    let w = world(&script(&[1, 2, 3, 4, 5]), &script(&[11, 2, 33, 4, 5]), &script(&[12, 2, 32, 4, 55]));
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 2, "{plan}");
    assert!(apply(&w, &plan).is_err());
    choose(&w, &plan, "1 → 0", "Mine");
    assert_eq!(w.of_view("esd/merge/state")["unresolved"], 0);
    choose(&w, &plan, "1 → 0 → #2", "Theirs");
    assert_eq!(row(&w, &plan, "1 → 0")["cells"][1], "Theirs");
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, TALK), Some(script(&[11, 2, 32, 4, 55])));
}

#[test]
fn nested_pass_commands_and_subconditions_merge_at_their_own_depth() {
    let mut base = script(&[1]);
    let leaf = transition(&mut base, 0, "1");
    let parent = ConditionId(base.conditions.len());
    base.conditions.push(Condition {
        evaluator: code("f15(31) == 1"),
        pass_commands: vec![flag(1)],
        subconditions: vec![leaf],
        ..Condition::default()
    });
    first_mut(&mut base).conditions.push(parent);
    let mut mine = base.clone();
    let mut other = base.clone();
    mine.conditions[parent.0].pass_commands = vec![flag(2)];
    other.conditions[leaf.0].pass_commands = vec![flag(3)];
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    apply(&w, &plan).unwrap();
    let result = current(&w, TALK).unwrap();
    let merged = &result.conditions[first(&result).conditions[0].0];
    assert_eq!(merged.pass_commands, [flag(2)]);
    assert_eq!(result.conditions[merged.subconditions[0].0].pass_commands, [flag(3)]);
}

#[test]
fn colliding_states_and_submachines_retarget_transitions_and_calls_recursively() {
    let base = script(&[]);
    let mut mine = base.clone();
    let mut other = base.clone();
    for (model, n) in [(&mut mine, 10), (&mut other, 20)] {
        model.state_groups.insert(SUB, [(0, state(&[n]))].into_iter().collect());
        let mut sub = state(&[]);
        sub.entry_commands.push(call(SUB));
        model.state_groups.insert(SUB - 1, [(0, sub)].into_iter().collect());
        let mut new = state(&[]);
        new.entry_commands.push(call(SUB - 1));
        model.state_groups[&1].insert(5, new);
    }
    let test = transition(&mut other, 5, "1");
    first_mut(&mut other).conditions.push(test);
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    for label in ["x0", "x1", "1 → 5"] {
        choose(&w, &plan, label, "Mine")
    }
    assert!(w.of_view("esd/merge/state")["notices"].to_string().contains("1 → 5"));
    choose(&w, &plan, "1 → 0", "Theirs");
    for label in ["x0", "x1", "1 → 5"] {
        assert_eq!(row(&w, &plan, label)["cells"][1], "Theirs")
    }
    apply(&w, &plan).unwrap();
    let result = current(&w, TALK).unwrap();
    assert_eq!(result.conditions[0].target_state, Some(6));
    assert_eq!(result.state_groups[&1][&5].entry_commands, [call(SUB - 1)]);
    assert_eq!(result.state_groups[&1][&6].entry_commands, [call(SUB - 3)]);
    assert_eq!(result.state_groups[&(SUB - 3)][&0].entry_commands, [call(SUB - 2)]);
    assert_eq!(result.state_groups[&(SUB - 2)][&0], state(&[20]));
    assert_eq!(result.state_groups[&SUB][&0], state(&[10]));
}

#[test]
fn uncalled_entry_machines_can_take_a_fresh_non_reserved_id() {
    let base = script(&[1]);
    let mut mine = base.clone();
    let mut other = base.clone();
    mine.state_groups.insert(1000, [(0, state(&[1]))].into_iter().collect());
    other.state_groups.insert(1000, [(0, state(&[2]))].into_iter().collect());
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    let entry = row(&w, &plan, "1000");
    assert_eq!(entry["cells"][7], "");
    let rename =
        |id: &str| w.try_call("esd/merge/new-id", json!({"view":0,"run":plan["run"],"item":entry["id"],"value":id}));
    for id in ["999", "2147483647", "1000", "invalid"] {
        assert!(rename(id).is_err(), "{id}")
    }
    rename("1234").unwrap();
    apply(&w, &plan).unwrap();
    let result = current(&w, TALK).unwrap();
    assert_eq!(result.state_groups[&1000][&0], state(&[1]));
    assert_eq!(result.state_groups[&1234][&0], state(&[2]));
}

#[test]
fn removals_allow_an_isolated_cycle_and_keep_an_externally_referenced_one() {
    let mut base = script(&[1]);
    for (from, to) in [(1, 2), (2, 1), (3, 4), (4, 3)] {
        let id = transition(&mut base, to, "1");
        base.state_groups[&1].insert(from, State { conditions: vec![id], ..State::default() });
    }
    let mut mine = base.clone();
    let kept = transition(&mut mine, 3, "1");
    first_mut(&mut mine).conditions.push(kept);
    let w = world(&base, &mine, &script(&[1]));
    let plan = analyse(&w);
    let result = apply(&w, &plan).unwrap();
    assert!(result["messages"].as_array().unwrap().len() > 1, "{result}");
    assert_eq!(current(&w, TALK).unwrap().state_groups[&1].keys().copied().collect::<Vec<_>>(), [0, 3, 4]);
}

#[test]
fn changed_after_analysis_is_skipped_while_an_independent_edit_applies() {
    let base = script(&[1]);
    let mut other = script(&[2]);
    other.state_groups[&1].insert(1, state(&[5]));
    let w = world(&base, &base, &other);
    w.open(MAP);
    let plan = analyse(&w);
    w.edit(&w.block("0", "Command"), json!({"kind":"SetText","arg":0,"text":"9"}));
    let result = apply(&w, &plan).unwrap();
    assert!(result["messages"].to_string().contains("Stale"), "{result}");
    let merged = current(&w, TALK).unwrap();
    assert_eq!(first(&merged).entry_commands, [flag(9)]);
    assert_eq!(merged.state_groups[&1][&1], state(&[5]));
    w.undo();
    assert_eq!(current(&w, TALK), Some(script(&[9])));
}

#[test]
fn repair_is_opt_in_and_rewrites_only_incoming_talk_slot_tests() {
    let add = |slot: &str, msg: &str| CommandCall::new(1, 19, vec![code(slot), code(msg), code("-1")]);
    let base = script(&[10]);
    let mut mine = base.clone();
    first_mut(&mut mine).entry_commands.insert(0, add("1", "100"));
    let mut other = base.clone();
    first_mut(&mut other).entry_commands.push(add("1", "101"));
    let id = transition(&mut other, 0, "f23() == 1");
    first_mut(&mut other).conditions.push(id);
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    let details = w.call("esd/merge/details", request(&plan));
    let control = &details["controls"][0];
    assert_eq!(control["value"], "false", "{details} {plan}");
    let mut args = request(&plan);
    args["key"] = control["key"].clone();
    args["value"] = json!("true");
    w.call("esd/merge/option", args);
    apply(&w, &plan).unwrap();
    let merged = current(&w, TALK).unwrap();
    assert_eq!(first(&merged).entry_commands, [add("1", "100"), flag(10), add("2", "101")]);
    assert_eq!(merged.conditions[first(&merged).conditions[0].0].evaluator, code("f23() == 2"));
}

#[test]
fn full_mod_uses_resolved_hunks_and_preserves_omissions() {
    let w = World::new();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let mut base = script(&[1, 2, 3]);
    base.state_groups[&1].insert(1, state(&[8]));
    let mut mine = script(&[11, 2, 33]);
    mine.state_groups[&1].insert(1, state(&[8]));
    let mut expected = mine.clone();
    first_mut(&mut expected).entry_commands[2] = flag(32);
    let base = base.to_bytes().unwrap();
    let mine = mine.to_bytes().unwrap();
    let other = script(&[12, 2, 32]).to_bytes().unwrap();
    let mods = [ModFile { name: "M", bytes: &mine }, ModFile { name: "O", bytes: &other }];
    let input = MergeInput { path: "script/talk/t300000.esd", vanilla: Some(&base), mods: &mods };
    let out = EsdMerger.merge_with(&cx, input, &mut |item| item.path.contains("#2")).unwrap();
    assert_eq!(out.conflicts.len(), 2, "{:?}", out.notes);
    assert_eq!(Esd::from_bytes(&out.bytes).unwrap(), expected);
}

#[test]
fn shared_condition_dag_is_bounded_and_falls_back_to_a_whole_state_choice() {
    let mut base = script(&[]);
    let mut root = transition(&mut base, 0, "1");
    base.conditions[0].pass_commands = vec![flag(1)];
    for _ in 0..13 {
        base.conditions.push(Condition {
            evaluator: code("1"),
            subconditions: vec![root, root],
            ..Condition::default()
        });
        root = ConditionId(base.conditions.len() - 1);
    }
    first_mut(&mut base).conditions.push(root);
    let mut mine = base.clone();
    let mut other = base.clone();
    mine.conditions[0].pass_commands = vec![flag(2)];
    other.conditions[0].pass_commands = vec![flag(3)];
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 1, "{plan}");
    assert_eq!(row(&w, &plan, "1 → 0")["cells"][3], "Too_Many_Items");
}

#[test]
fn resolved_hunks_cannot_double_a_preexisting_argument_error() {
    let mut base = script(&[1, 2, 3, 4, 5]);
    let mut mine = script(&[11, 2, 33, 4, 55]);
    let mut other = script(&[12, 2, 32, 4, 52]);
    for (model, n) in [(&mut base, 2), (&mut mine, 0), (&mut other, 4)] {
        first_mut(model).entry_commands[n].arguments.pop();
    }
    let w = world(&base, &mine, &other);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 3, "{plan}");
    choose(&w, &plan, "1 → 0 → #1", "Mine");
    choose(&w, &plan, "1 → 0 → #2", "Mine");
    choose(&w, &plan, "1 → 0 → #3", "Theirs");
    assert!(apply(&w, &plan).unwrap_err().contains("invalid command"));
    assert_eq!(current(&w, TALK), Some(mine));
    choose(&w, &plan, "1 → 0 → #1", "Theirs");
    apply(&w, &plan).unwrap();
    let result = current(&w, TALK).unwrap();
    assert_eq!(first(&result).entry_commands[2], flag(33));
}

#[test]
fn disabling_fine_grained_merging_requires_a_whole_state_choice() {
    let w = world(&script(&[1, 2, 3]), &script(&[11, 2, 3]), &script(&[1, 2, 33]));
    let earlier = analyse(&w);
    assert_eq!(earlier["unresolved"], 0);
    w.host.shared.update::<sb_settings::Settings, _>(|s| s.esd_editor.EsdEditor_Merge_Lists = false);
    let plan = analyse(&w);
    assert_eq!(plan["unresolved"], 1, "{plan}");
    assert!(apply(&w, &earlier).is_err());
    choose(&w, &plan, "1 → 0", "Theirs");
    apply(&w, &plan).unwrap();
    assert_eq!(current(&w, TALK), Some(script(&[1, 2, 33])));
}

#[test]
fn added_binder_is_registered_without_replacing_existing_open_documents() {
    let base = script(&[1]);
    let added = script(&[2]);
    let bytes = binder("mod", &[("t981234", &added)]).1;
    let extra = "script/talk/m98_12_34_56.talkesdbnd.dcx";
    let w = World::with_files(vec![binder("game", &[(TALK, &base)]), (format!("mod/{extra}"), bytes.clone())]);
    w.open(MAP);
    let plan = analyse(&w);
    assert_eq!(plan["extras"].as_array().unwrap().len(), 1);
    w.run("esd/merge/add-files", json!({"view":0,"run":plan["run"],"paths":plan["extras"]})).unwrap();
    assert_eq!(std::fs::read(w.folder.join("project").join(extra)).unwrap(), bytes);
    assert_eq!(current(&w, TALK), Some(base));
    w.open("m98_12_34_56.talkesdbnd");
    assert_eq!(w.of_view("esd/view")["file"]["name"], "t981234");
}

#[test]
fn full_mod_keeps_the_original_demons_souls_container() {
    let w = World::new();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let encode = |ids: &[i32]| sb_fx::esd::from_esd(&script(ids), None).unwrap().to_bytes().unwrap();
    let base = encode(&[1, 2, 3]);
    let mine = encode(&[11, 2, 3]);
    let other = encode(&[1, 2, 33]);
    let mods = [ModFile { name: "A", bytes: &mine }, ModFile { name: "B", bytes: &other }];
    let input = MergeInput { path: "script/talk/t300000.esd", vanilla: Some(&base), mods: &mods };
    let output = EsdMerger.merge(&cx, input).unwrap();
    let dlse = sb_fx::EsdDlse::from_bytes(&output.bytes).unwrap();
    let (result, _) = sb_fx::esd::to_esd(&dlse).unwrap();
    assert_eq!(first(&result).entry_commands, [flag(11), flag(2), flag(33)]);
}
