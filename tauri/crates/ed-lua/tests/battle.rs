//! The viewer from binder selection through situation edits and a live scene.
#[path = "../../sb-render/tests/common/editor.rs"]
mod gpu;
mod world;

use ed_lua::viewport;
use sb_contract::{bindings::assert_bindings, TaskContext};
use sb_project::{
    project_model::{FileData, FileEntry, ProjectModel},
    vfs::VfsPath,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
use world::World;

const GOAL: &str = r#"
Goal.Activate = function(self, ai, goal)
    local w = {}
    local f = {}
    local distance = ai:GetDist(TARGET_ENE_0)
    if distance < 4 then
        w[1] = 75
        w[2] = 25
    else
        w[1] = 0
        w[2] = 7
    end
    f[1] = REGIST_FUNC(ai, goal, Act01)
    f[2] = REGIST_FUNC(ai, goal, Act02)
    Common_Battle_Activate(ai, goal, w, f, 5)
end
function Act01(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Attack, 3, 0, TARGET_ENE_0, 2)
end
function Act02(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Wait, 1)
end
Goal.Interrupt = function(self, ai, goal)
    if ai:IsInterupt(INTERUPT_Damaged) then
        goal:ClearSubGoal()
        goal:AddSubGoal(GOAL_COMMON_Wait, 1)
        return true
    end
    return false
end
"#;

#[test]
fn bindings() {
    assert_bindings("ed-lua/battle", ed_lua::battle::register);
}

fn world() -> World {
    let world = World::new();
    world
        .host
        .edit_project(world.id, |p| {
            p.parts.insert(ed_preview::composition::CharacterFiles::default());
            let model = p.parts.get_mut::<ProjectModel>()?;
            let mut files = vec![];
            for (name, extension) in
                [("c4300", "chrbnd"), ("c4301", "chrbnd"), ("c5000", "chrbnd"), ("c5000", "anibnd")]
            {
                files.push(FileEntry::from(FileData {
                    path: VfsPath::new(&format!("/chr/{name}.{extension}.dcx")).unwrap(),
                    name: name.into(),
                    extension: extension.into(),
                    archive: "data1".into(),
                    is_added: false,
                }));
            }
            model.locator.add(files);
            Ok(())
        })
        .unwrap();
    let script = world.show("430000_battle");
    world.apply(&script, GOAL);
    world
}

fn state(world: &World) -> Value {
    world.call("lua/battle/state", Value::Null)
}
fn sync(world: &World) -> Value {
    let stamp = world.run("lua/battle/sync", json!({"viewport":null,"reload":false})).unwrap();
    let report = state(world);
    assert_eq!(report["stale"], false);
    assert_eq!(report["stamp"], stamp);
    assert!(report["goal"].is_object(), "{}", report["why"]);
    report
}
fn control(world: &World, stamp: &Value, action: Value) -> Value {
    world.call("lua/battle/do", json!({"viewport":null,"stamp":stamp,"action":action}))
}
fn input(state: &Value) -> Value {
    state["goal"]["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["detail"].as_str().unwrap().contains("GetDist"))
        .unwrap()
        .clone()
}

#[test]
fn input_changes_weights_and_survives_script_edits_but_old_commands_do_not() {
    let w = world();
    let state0 = sync(&w);
    let changed = json!({"kind":"Number","key":input(&state0)["key"],"value":6.});
    let stamp = control(&w, &state0["stamp"], changed.clone());
    let result = state(&w);
    assert_eq!(result["goal"]["acts"][0]["percent"], 0.);
    assert_eq!(result["goal"]["acts"][1]["percent"], 100.);
    assert_eq!(result["goal"]["acts"][1]["steps"][0]["goal"], "GOAL_COMMON_Wait");
    w.apply(&state0["script"], &GOAL.replace("w[2] = 7", "w[2] = 9"));
    assert_eq!(state(&w)["stale"], true);
    let old = json!({"viewport":null,"stamp":stamp,"action":changed});
    assert!(w.try_call("lua/battle/do", old.clone()).is_err());
    let updated = sync(&w);
    assert_ne!(stamp, updated["stamp"]);
    assert_eq!(input(&updated)["value"]["value"], 6.);
    assert_eq!(updated["goal"]["acts"][1]["weight"], 9.);
    assert!(w.try_call("lua/battle/do", old).is_err());
    let stamp = control(&w, &updated["stamp"], json!({"kind":"ResetInputs"}));
    assert_ne!(input(&state(&w))["value"]["value"], 6.);
    control(&w, &stamp, json!({"kind":"Number","key":input(&updated)["key"],"value":1.5}));
    let result = state(&w);
    assert_eq!(result["goal"]["acts"][0]["percent"], 75.);
    assert_eq!(result["goal"]["acts"][1]["percent"], 25.);
    assert!(w.try_call("lua/battle/do",json!({"viewport":null,"stamp":stamp,"action":{"kind":"Boolean","key":input(&updated)["key"],"value":false}})).is_err());
    assert_eq!(input(&state(&w))["value"]["value"], 1.5);
}

#[test]
fn remembers_character_and_think_row_with_values_from_real_param_columns() {
    let w = world();
    let report = sync(&w);
    let cast = &report["cast"];
    assert_eq!(cast["actor"], "c4300");
    assert_eq!(cast["npc"]["label"], "43000000");
    assert_eq!(cast["npc"]["offsets"][0][0], 2000000);
    assert_eq!(cast["automatic"], true);
    let choices = |kind: &str, limit: bool| {
        w.call("lua/battle/choices", json!({"stamp":report["stamp"],"kind":kind,"limit":limit,"filter":"","offset":0}))
    };
    let rows = choices("Npc", true);
    assert!(rows["items"].as_array().unwrap().iter().all(|r| r["character"].as_str().unwrap().starts_with("c430")));
    let think = choices("Think", false);
    let manual = &think["items"][0]["row"];
    let stamp = control(&w, &report["stamp"], json!({"kind":"Think","row":manual}));
    assert_eq!(state(&w)["cast"]["automatic"], false);
    let stamp = control(&w, &stamp, json!({"kind":"Target","name":"c5000"}));
    let stamp = control(&w, &stamp, json!({"kind":"Npc","row":rows["items"][1]["row"]}));
    let before = state(&w)["cast"].clone();
    assert_eq!(before["think"][0], *manual);
    assert_eq!(before["target"], "c5000");
    for action in [
        json!({"kind":"Npc","row":4294967294u32}),
        json!({"kind":"Target","name":"../bad"}),
        json!({"kind":"Position","distance":-1.,"bearing":10.}),
    ] {
        assert!(w.try_call("lua/battle/do", json!({"viewport":null,"stamp":stamp,"action":action})).is_err());
    }
    assert_eq!(state(&w)["cast"], before);
    w.show("430000_logic");
    w.run("lua/battle/sync", json!({"viewport":null,"reload":false})).unwrap();
    assert!(state(&w)["goal"].is_null());
    w.show("430000_battle");
    assert_eq!(sync(&w)["cast"], before);
}

#[test]
fn a_script_model_in_the_project_folder_is_discovered_without_npc_params() {
    let w = World::new();
    let chr = w.folder.join("project/chr");
    fs::create_dir_all(&chr).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (source, dest) in [
        ("../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx", "c4300.chrbnd.dcx"),
        ("../sb-resources/tests/fixtures/animation_data/anibnds/ds3/chr/c5000.anibnd.dcx", "c4300.anibnd.dcx"),
    ] {
        fs::copy(root.join(source), chr.join(dest)).unwrap();
    }
    w.host
        .edit_project(w.id, |p| {
            p.parts.remove::<ed_param::bank::ParamBanks>();
            p.parts.insert(ed_preview::composition::CharacterFiles::default());
            let settings = p.shared.get::<sb_settings::Settings>();
            let model = p.parts.get_mut::<ProjectModel>()?;
            let (added, _) = model.locator.find_new(&model.files, &settings.project, &sb_project::vfs::english());
            model.locator.add(added);
            Ok(())
        })
        .unwrap();
    let script = w.show("430000_battle");
    w.apply(&script, GOAL);
    let report = sync(&w);
    assert_eq!(report["cast"]["actor"], "c4300", "{report}");
    assert!(report["cast"]["npc"].is_null());
    if !gpu::with_card(&w.host) {
        return;
    }
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let id = viewport::open_capture(&cx, 0).unwrap();
    assert!(viewport::synchronize(&cx, 0).unwrap().is_some());
    let report = state(&w);
    assert_eq!(report["cast"]["loaded"], true, "{}", report["problem"]);
    assert_eq!(report["cast"]["animations"], true, "{report}");
    let _picture = gpu::draw(&w.host, id);
    let paused = cx.read(|p| viewport::pause(p, 0)).unwrap();
    assert!(viewport::open_capture(&cx, 0).is_err());
    assert!(cx.read(|p| Ok(paused.current(p))).unwrap());
    assert_eq!(w.shown()["script"], script);
    w.apply(&script, &format!("{GOAL}\n-- changed during capture"));
    assert!(!cx.read(|p| Ok(paused.current(p))).unwrap());
    cx.read(|p| paused.restore(p)).unwrap();
    gpu::release(&w.host, id, || cx.edit(|p| sb_render::editor::release(p, id)).unwrap());
}

#[test]
fn real_lease_draws_two_animated_actors_runs_an_interrupt_and_restores_a_capture() {
    let w = world();
    if !gpu::with_card(&w.host) {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let chr = w.folder.join("game/chr");
    fs::create_dir_all(&chr).unwrap();
    for (source, dest) in [
        ("../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx", "c5000.chrbnd.dcx"),
        ("../sb-resources/tests/fixtures/animation_data/anibnds/ds3/chr/c5000.anibnd.dcx", "c5000.anibnd.dcx"),
    ] {
        fs::copy(root.join(source), chr.join(dest)).unwrap();
    }
    let report = sync(&w);
    let stamp = control(&w, &report["stamp"], json!({"kind":"Character","name":"c5000"}));
    let stamp = control(&w, &stamp, json!({"kind":"Target","name":"c5000"}));
    let cx = TaskContext::detached(&w.host, Some(w.id));
    assert!(viewport::open_capture(&cx, 1).is_err());
    let id = viewport::open_capture(&cx, 0).unwrap();
    let bounds = viewport::synchronize(&cx, 0).unwrap();
    let report = state(&w);
    assert_eq!(report["cast"]["loaded"], true, "{}", report["problem"]);
    assert_eq!(report["cast"]["animations"], true);
    assert_eq!(report["cast"]["target_loaded"], true);
    assert!(bounds.is_some());
    let send = |action| w.call("lua/battle/do", json!({"stamp":stamp,"viewport":id,"action":action}));
    send(json!({"kind":"Run","playing":true}));
    let _picture = gpu::draw(&w.host, id);
    assert_eq!(state(&w)["running"], true);
    send(json!({"kind":"Fire","interrupt":"Damaged","effect":null}));
    assert_eq!(state(&w)["history"][0]["handled"], true);
    let previous = cx.read(|p| viewport::pause(p, 0)).unwrap();
    assert_eq!(previous.actor.as_deref(), Some("c5000"));
    assert_eq!(previous.actor, previous.target);
    assert!(previous.bounds.is_some());
    assert!(cx.read(|p| Ok(previous.current(p))).unwrap());
    assert!(cx.read(|p| viewport::pause(p, 0)).is_err());
    assert!(viewport::synchronize(&cx, 0).is_err());
    cx.read(|p| previous.restore(p)).unwrap();
    assert!(viewport::synchronize(&cx, 0).unwrap().is_some());
    send(json!({"kind":"Run","playing":false}));
    send(json!({"kind":"Walk","active":true}));
    assert!(state(&w)["walk"].is_object());
    send(json!({"kind":"Walk","active":false}));
    assert!(state(&w)["walk"].is_null());
    gpu::release(&w.host, id, || cx.edit(|p| sb_render::editor::release(p, id)).unwrap());
    assert!(cx.read(|p| viewport::pause(p, 0)).is_err());
}
