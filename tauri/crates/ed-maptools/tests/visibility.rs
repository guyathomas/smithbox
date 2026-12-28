//! Visibility in the editor, in the game and in a session are separate.
mod support;

use ed_map::session::MapSession;
use sb_contract::ProjectType;
use sb_fields::Value as Field;
use serde_json::{json, Value};
use support::{World, MAP, OTHER};

fn object(w: &World, map: &str, name: &str) -> u32 {
    w.host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.find(map).unwrap();
            Ok(map.entries().find(|(_, _, e)| e.name() == name).unwrap().0)
        })
        .unwrap()
}

fn show(w: &World, id: u32) {
    w.call("map/select", json!({"view":0,"objects":[id],"mode":"Replace"}));
}
fn value(w: &World, id: u32, path: &str) -> Field {
    w.host.read_project(w.id, |p| p.parts.get::<MapSession>()?.map_of(id)?.value(id, path)).unwrap()
}
fn undo(w: &World) {
    w.call("edit/undo", json!({"editor":"map","view":0}));
}

#[test]
fn transformations_that_affect_the_game_undo_independently_of_hidden_objects_and_focus() {
    let w = World::new();
    assert_eq!(w.call("map/visibility/session-supported", Value::Null), false);
    w.open(&[MAP, OTHER]);
    let id = object(&w, MAP, "c1000_9000");
    show(&w, id);
    let page = || w.call("map/visibility/page", json!(0));
    let edit = |action: Value| w.call("map/visibility/editor", json!({"view":0,"action":action}));
    let game = |action: &str| w.call("map/visibility/game", json!({"view":0,"action":action}));
    assert_eq!(edit(json!({"Selection":"Hide"})), 1);
    assert_eq!(edit(json!("Focus")), 1);
    assert_eq!(page()["focused"], json!([MAP]));
    assert_eq!(game("Absent"), true);
    assert_eq!(value(&w, id, "GameEditionDisable"), Field::U32(1));
    undo(&w);
    assert_eq!(value(&w, id, "GameEditionDisable"), Field::U32(0));
    assert_eq!(page()["hidden"], 1);
    assert_eq!(game("Dummy"), true);
    let class = || {
        w.host
            .read_project(w.id, |p| {
                let m = p.parts.get::<MapSession>()?.map_of(id)?;
                Ok(m.entries().find(|(i, _, _)| *i == id).unwrap().2.kind().name.to_owned())
            })
            .unwrap()
    };
    assert_eq!(class(), "DummyEnemy");
    undo(&w);
    assert_eq!(class(), "Enemy");
    edit(json!({"All":"Flip"}));
    let state = page();
    assert_eq!(state["hidden"].as_u64().unwrap() + 1, state["total"].as_u64().unwrap());
    edit(json!({"All":"Show"}));
    assert_eq!(page()["hidden"], 0);
    assert_eq!(page()["focused"], json!([MAP]));
    w.call("map/unload", json!({"maps":[MAP],"answer":null}));
    assert_eq!(page()["focused"], json!([]));
}

#[test]
fn nightreign_preview_filters_the_original_plus_ten_and_undoes_duplicate_as_variation() {
    let malformed =
        ed_map::placement_rules::variations::Appearance { variation: i32::MAX, also_plus_10: true, random_appear: 0 };
    assert_eq!(malformed.variations("m16_00_00_00").collect::<Vec<_>>(), [i32::MAX]);
    const NAME: &str = "m16_00_00_00";
    let w = World::with_project(ProjectType::NR, |root| {
        std::fs::write(
            root.join(format!("map/mapstudio/{NAME}.msb.dcx")),
            include_bytes!("../../ed-map/tests/fixtures/placement_rules/session.msb.dcx"),
        )
        .unwrap();
    });
    assert_eq!(w.call("map/visibility/session-supported", Value::Null), true);
    w.open(&[NAME]);
    let id = object(&w, NAME, "part 0");
    let info = || w.call("map/visibility/session", json!(0));
    let before = info();
    let row = &before["maps"][0];
    assert_eq!(row["absent"], 0);
    assert!(row["variations"].as_array().unwrap().iter().any(|v| v["value"] == 18));
    let set = |slot: usize| {
        json!({"view":0,"instance":before["instance"],"options":{
            "slot":slot,"enabled":true,"pattern":null,"variations":{(NAME):18}
        }})
    };
    assert!(w.try_call("map/visibility/preview", set(100)).is_err());
    w.call("map/visibility/preview", set(99));
    let absent = || info()["maps"][0]["absent"].as_u64().unwrap();
    assert!(absent() > 0);
    show(&w, id);
    let edit = |duplicate| {
        json!({"view":0,"instance":before["instance"],"objects":[id],
        "action":{"Set":{"value":3,"plus":false,"duplicate":duplicate}}})
    };
    let field = |name| value(&w, id, name).as_integer().unwrap();
    let original = absent();
    assert_eq!(field("EntityData.Variation"), 8);
    assert_eq!(w.call("map/visibility/variation", edit(false)), true);
    assert_eq!(field("EntityData.Variation"), 3);
    assert_eq!(field("EntityData.VariationAlsoPlus10"), 0);
    assert_eq!(absent(), original + 1);
    undo(&w);
    assert_eq!(absent(), original);
    show(&w, id);
    assert_eq!(w.call("map/visibility/variation", edit(true)), true);
    assert_eq!(absent(), original + 1);
    assert_eq!(field("EntityData.Variation"), 8);
    assert!(w.try_call("map/visibility/variation", edit(true)).is_err());
    undo(&w);
    assert_eq!(absent(), original);
    assert_eq!(info()["options"], set(99)["options"]);
}
