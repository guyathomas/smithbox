//! Selection-wide transform and property commands use the Map Editor history.
mod support;

use ed_map::session::MapSession;
use sb_fields::Value as Field;
use sb_io::Vector3;
use sb_settings::Settings;
use serde_json::{json, Value};
use support::{World, MAP};

fn world() -> (World, Vec<u32>) {
    let w = World::new();
    w.open(&[MAP]);
    let ids = w
        .host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            Ok(["c1000_9000", "h000100"]
                .into_iter()
                .map(|name| map.entries().find(|(_, _, e)| e.name().starts_with(name)).unwrap().0)
                .collect::<Vec<_>>())
        })
        .unwrap();
    w.call("map/select", json!({"view":0,"objects":ids,"mode":"Replace"}));
    (w, ids)
}

fn field(w: &World, id: u32, name: &str) -> Field {
    w.host.read_project(w.id, |p| p.parts.get::<MapSession>()?.map_of(id)?.value(id, name)).unwrap()
}

fn position(w: &World, id: u32) -> Vector3 {
    let Field::Vector3(point) = field(w, id, "Position") else { panic!("Position") };
    point
}

fn undo(w: &World) {
    w.call("edit/undo", json!({"editor":"map","view":0}));
}

fn change(w: &World, action: Value) {
    assert_eq!(w.call("map/transform/change", json!({"view":0,"action":action})), true);
}

#[test]
fn translation_rotation_scramble_and_raw_reset_keep_selection_grouped() {
    let (w, ids) = world();
    w.host.shared.update::<Settings, _>(|s| {
        let m = &mut s.map_editor;
        m.MapEditor_Selection_Position_IncrementType = 3;
        m.MapEditor_Selection_Position_Increment_3 = 2.5;
        m.Toolbar_Rotate_IncrementType = 0;
        m.Toolbar_Rotate_Increment_0 = 90.;
        m.Toolbar_Rotate_HandleAsSingleObject = true;
        m.Scrambler_RandomisePosition_Z = true;
        m.Scrambler_OffsetMin_Position_Z = 6.;
        m.Scrambler_OffsetMax_Position_Z = 6.;
    });
    let positions = || ids.iter().map(|&id| position(&w, id)).collect::<Vec<_>>();
    let a = positions();
    change(&w, json!({"Translate":{"axis":"X","negative":true}}));
    let b = positions();
    for i in 0..2 {
        assert_eq!(b[i], a[i] - Vector3::UNIT_X * 2.5);
    }
    change(&w, json!({"Rotate":{"axis":"Y","negative":false}}));
    let c = positions();
    assert!((c[0] + c[1] - b[0] - b[1]).length() < 0.001);
    assert!(((c[0] - c[1]).length() - (b[0] - b[1]).length()).abs() < 0.001);
    change(&w, json!("Scramble"));
    assert_eq!(position(&w, ids[0]), c[0] + Vector3::UNIT_Z * 6.);
    assert_eq!(w.call("map/transform/clear", json!({"view":0,"field":"Position"})), true);
    assert_eq!(positions(), [Vector3::ZERO; 2]);
    undo(&w);
    undo(&w);
    assert_eq!(positions(), c);
    undo(&w);
    assert_eq!(positions(), b);
    undo(&w);
    assert_eq!(positions(), a);
    assert!(w.try_call("map/transform/change", json!({"view":0,"action":"Pull"})).is_err());
    assert!(w.try_call("map/transform/snap", json!({"view":0,"preview":false})).is_err());
    assert_eq!(positions(), a);
}

#[test]
fn shared_groups_clear_once_and_one_undo_restores_the_exact_array() {
    let (w, ids) = world();
    let path = "DisplayDataStruct.DrawGroups";
    w.host
        .edit_project(w.id, |p| {
            p.parts.get_mut::<MapSession>()?.edit_map_of(ids[1])?.set(
                ids[1],
                &format!("{path}[0]").parse()?,
                Field::U32(0x8000_0001),
            )?;
            Ok(())
        })
        .unwrap();
    let before = field(&w, ids[1], path);
    let clear = || w.call("map/transform/clear", json!({"view":0,"field":"DrawGroups"}));
    assert_eq!(clear(), true);
    assert_eq!(clear(), false);
    let Field::Array(groups) = field(&w, ids[1], path) else { panic!() };
    assert!(groups.iter().all(|n| n.as_integer() == Some(0)));
    undo(&w);
    assert_eq!(field(&w, ids[1], path), before);
    assert!(w.try_call("map/transform/below", json!(0)).is_err());
}
