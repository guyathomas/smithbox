//! The same real regulation as the C# playback fixture. Run the virtual
//! list, property source and a presenter through their public APIs.
#[path = "../../../sb-render/tests/common/editor.rs"]
mod gpu;

use super::*;
use sb_contract::list::{ListSelection, SelectMode};
use sb_render::presenter::ViewportId;

#[test]
fn the_active_bullet_anchors_ranges_and_the_filtered_successor_is_selected_after_delete() {
    let w = World::loaded();
    w.navigate(&["select", "Bullet", "100"]).unwrap();
    let uid = w.row("Bullet", 100).unwrap();
    let doc = w.shown()["row"]["doc"].clone();
    let args = json!({"param":doc,"text":"","exact":false});
    let source = w.host.shared.list_source("projectile/rows").unwrap().clone();
    let found = w.read(|p| source.build(p, &args)).rows;
    let index = found.iter().position(|row| *row == uid).unwrap();
    let select = |ids: Vec<u32>, mode| {
        w.edit(|project| source.select(project, &args, ListSelection { active: ids.last().copied(), ids, mode }))
    };
    let selected = || w.call("projectile/rows/selection", json!({"param":doc})).unwrap();
    let other = found[index + 1];
    let next = found[index + 2];
    select(vec![uid, other], SelectMode::Replace);
    assert_eq!(selected()["rows"], json!([uid, other]));
    assert_eq!(selected()["active"], uid);
    select(vec![uid], SelectMode::Toggle);
    assert_eq!(selected()["rows"], json!([other]));
    assert_eq!(selected()["active"], uid);
    select(vec![uid], SelectMode::Toggle);
    let exact = json!({"param":doc,"text":"100","exact":true});
    assert_eq!(w.read(|p| source.build(p, &exact)).rows, w.rows("Bullet", 100));
    w.call("projectile/rows/delete", args).unwrap();
    assert_eq!(selected()["rows"], json!([next]));
    assert_eq!(w.shown()["row"]["row"], next);
    w.edit(|project| project.undo(HISTORY));
    assert_eq!(w.rows("Bullet", 100).first(), Some(&uid));
}

#[test]
fn spell_children_attack_preference_and_editable_param_fields_are_shared() {
    let w = World::loaded();
    w.navigate(&["select", "Magic", "10"]).unwrap();
    let properties = || w.call("projectile/properties", Json::Null).unwrap();
    let links = properties();
    let bullet = w.row("Bullet", 100).unwrap();
    assert_eq!(links["links"][0]["uid"], bullet);
    assert_eq!(links["links"][0]["param"], "Bullet");
    w.call("projectile/select", json!({"row":bullet})).unwrap();
    for enemies in [false, true] {
        w.set("ProjectileEditor_UseEnemyAttacks", &json!(enemies));
        let props = properties();
        let first = if enemies { "AtkParam_Npc" } else { "AtkParam_Pc" };
        let primary = w.row(first, 1000);
        let target = primary.or_else(|| w.row("AtkParam_Pc", 1000)).unwrap();
        assert_eq!(props["attacks"][0]["uid"], target);
        assert_eq!(props["attack"], 1000);
    }
    let fields = w.host.shared.provider("projectile/fields").unwrap();
    let target = Target { source: "projectile/fields".into(), objects: vec![bullet], view: None };
    let listed = || w.read(|project| fields.rows(project, &target, &[]));
    assert!(listed().len() > 5);
    w.call("projectile/search-fields", json!({"text":"atkId_Bullet","exact":true})).unwrap();
    let rows = listed();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, "atkId_Bullet");
    let edit = PropertyEdit::Set { path: rows[0].path.clone(), text: vec![Some("0".to_owned())] };
    w.act(|project| Ok(fields.action(project, &target, &edit)?.unwrap()));
    assert_eq!(properties()["attacks"], json!([]));
    w.edit(|project| project.undo(HISTORY));
    assert_eq!(properties()["attack"], 1000);
}

#[test]
fn a_presented_frame_tracks_scrubbed_bullets_and_a_new_selection() {
    let w = World::loaded();
    if !gpu::with_card(&w.host) {
        return;
    }
    let run = |name: &str, args| {
        let id = serde_json::from_value(w.call(name, args).unwrap()).unwrap();
        serde_json::from_str::<Json>(&w.host.shared.tasks().wait(id).unwrap().into_json().unwrap()).unwrap()
    };
    let id: ViewportId = serde_json::from_value(run("projectile/viewport/open", Json::Null)).unwrap();
    let sync = || run("projectile/viewport/sync", json!({"viewport":id,"reload":false}));
    let status = || w.call("projectile/viewport/status", json!(id)).unwrap();
    w.navigate(&["select", "Bullet", "100"]).unwrap();
    w.call("projectile/play", json!({"kind":"Seek","time":0.25})).unwrap();
    assert_eq!(sync()["simulation"], w.shown()["simulation"]);
    w.call("projectile/viewport/frame", json!(id)).unwrap();
    gpu::draw(&w.host, id);
    let first = status();
    assert!(first["error"].is_null(), "{first}");
    assert_eq!(first["playing"], false);
    assert_eq!(first["time"], 0.25);
    w.navigate(&["select", "Magic", "10"]).unwrap();
    w.call("projectile/play", json!({"kind":"Stop"})).unwrap();
    let second = sync();
    assert_ne!(first["simulation"], second["simulation"]);
    gpu::draw(&w.host, id);
    assert_eq!(status()["simulation"], second["simulation"]);
    assert_eq!(status()["time"], 0.);
    gpu::release(&w.host, id, || w.edit(|p| sb_render::editor::release(p, id)));
    assert!(w.call("projectile/viewport/status", json!(id)).is_err());
}
