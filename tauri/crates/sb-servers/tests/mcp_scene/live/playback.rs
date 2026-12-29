//! The editor owns playback. A detached capture can reuse a generated
//! character binder without starting a webview or enabling editing.
use super::*;
use std::path::Path;

fn copy(w: &World, from: &str, file: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(from);
    let dest = w.folder.0.join(file);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::copy(source, dest).unwrap();
}

#[test]
fn a_time_act_capture_uses_the_selected_animations_clip() {
    use super::super::super::support::wait_until;
    use ed_tae::tae_data::TimeActBanks;
    let w = World::game(ProjectType::ER, |r| {
        sb_render::register(r);
        ed_preview::register(r);
        ed_tae::register(r);
        scripts::register(r);
        scene::register(r);
    });
    for file in [
        "game/chr/c3000_div00.anibnd.dcx",
        "game/chr/c3000_div01.anibnd.dcx",
        "game/chr/c3000.chrbnd.dcx",
        "project/chr/c3000.anibnd.dcx",
    ] {
        copy(&w, &format!("ed-tae/tests/fixtures/playback/ui_project/{file}"), file);
    }
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    wait_until("time act sources are scanned", || {
        w.host.read_project(w.project(), |p| Ok(!p.parts.get::<TimeActBanks>()?.is_scanning())).unwrap()
    });
    let client = w.session();
    assert!(client.tool("render_time_act", json!({})).1);
    client.value("select_time_act_animation", json!({"source":"c3000","animation":"3000"}));
    if !editor::with_card(&w.host) {
        return;
    }
    let shot = capture(&client, "render_time_act", json!({"time":0.025}));
    assert_eq!(shot["source"], "c3000");
    assert!(shot["animation"].as_str().unwrap().contains("3000"));
    assert!((shot["time"].as_f64().unwrap() - 0.025).abs() < 1e-5);
    released(&w, "tae");
}

#[test]
fn behavior_capture_can_request_a_clip_from_another_animations_binder() {
    let w = World::game(ProjectType::ER, |r| {
        sb_render::register(r);
        ed_preview::register(r);
        ed_havok::register(r);
        scripts::register(r);
        scene::register(r);
    });
    copy(&w, "ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx", "project/chr/c2010.chrbnd.dcx");
    for file in ["c2000.anibnd.dcx", "c2000_div00.anibnd.dcx"] {
        copy(
            &w,
            &format!("sb-resources/tests/fixtures/animation_data/anibnds/er/chr/{file}"),
            &format!("game/chr/{file}"),
        );
    }
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    if !editor::with_card(&w.host) {
        return;
    }
    let client = w.session();
    let shot =
        capture(&client, "render_behavior", json!({"character":"c2010","animation":"a000_003000.hkx","time":0.025}));
    assert_eq!(shot["character"], "c2010");
    assert!(shot["animation"].as_str().unwrap().contains("3000"));
    assert!((shot["time"].as_f64().unwrap() - 0.025).abs() < 1e-5);
    released(&w, ed_havok::bank::BEHAVIOR);
}

#[test]
fn lua_capture_uses_the_character_named_by_the_selected_battle_script() {
    use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
    let w = World::with(|r| {
        sb_render::register(r);
        ed_preview::register(r);
        ed_lua::register(r);
        scripts::register(r);
        scene::register(r);
    });
    copy(&w, "ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx", "project/chr/c4300.chrbnd.dcx");
    let script = r#"
Goal.Activate = function(self, ai, goal)
    local w = {}
    local f = {}
    w[1] = 100
    f[1] = REGIST_FUNC(ai, goal, Act01)
    Common_Battle_Activate(ai, goal, w, f, 5)
end
function Act01(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Wait, 1)
end
"#;
    let entry = BinderFile::new(FileFlags::FLAG1, 0, Some("430000_battle.lua".to_owned()), script.as_bytes().to_vec());
    let binder = Bnd4 { files: vec![entry], ..Default::default() };
    let file = w.folder.0.join("game/script/m10_00_00_00.luabnd.dcx");
    fs::write(file, sb_containers::write_file(&binder, DcxType::DcxDflt10000_44_9).unwrap()).unwrap();
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    let client = w.session();
    let missing = client.tool("render_lua", json!({}));
    assert!(missing.1 && missing.0.contains("select_lua_script"), "{missing:?}");
    client.value("select_lua_script", json!({"file":"m10_00_00_00","entry":"430000_battle.lua"}));
    if !editor::with_card(&w.host) {
        return;
    }
    let shot = capture(&client, "render_lua", json!({}));
    assert_eq!(shot["self"], "c4300");
    assert!(shot["script"].as_str().unwrap().contains("430000_battle"));
    released(&w, "lua");
}

#[test]
fn animation_capture_selects_a_ds3_clip_and_clamps_at_the_last_sample() {
    let w = World::game(ProjectType::DS3, |r| {
        sb_render::register(r);
        ed_preview::register(r);
        ed_animation::register(r);
        scene::register(r);
    });
    for file in [
        "game/chr/c2050.anibnd.dcx",
        "game/chr/c2050_a00.anibnd.dcx",
        "game/chr/c2050_b.anibnd.dcx",
        "project/chr/c2050.anibnd.dcx",
        "project/chr/c2050.behbnd.dcx",
        "project/chr/c2050_a00.anibnd.dcx",
        "project/chr/c2050_b.anibnd.dcx",
    ] {
        copy(&w, &format!("ed-animation/tests/fixtures/ui_project/{file}"), file);
    }
    copy(&w, "ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx", "project/chr/c2050.chrbnd.dcx");
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    if !editor::with_card(&w.host) {
        return;
    }
    let client = w.session();
    let shot = capture(&client, "render_animation", json!({"character":"c2050","animation":3000,"frame":999999}));
    assert_eq!(shot["character"], "c2050");
    assert_eq!(shot["animationId"], 3000);
    assert!(shot["frames"].as_i64().unwrap() > 1);
    assert_eq!(shot["frame"].as_i64().unwrap() + 1, shot["frames"]);
    released(&w, "animation");
}
