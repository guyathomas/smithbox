//! Point edits via the same revisioned commands used by both tools.
mod support;
use ed_maptools::point_shape::{snapshot, Owner};
use sb_io::Vector3;
use serde_json::{json, Value};
use support::{World, MAP};

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/point-shape", ed_maptools::point_shape::register);
}

fn request(w: &World, owner: &str, action: Value) -> Value {
    let target = json!({"view":0,"owner":owner});
    let page = w.call("map/point-shape/page", target.clone());
    json!({"target":target,"version":page["version"].as_u64().unwrap_or(0),"action":action})
}
fn action(w: &World, owner: &str, action: Value) -> Value {
    w.call("map/point-shape/action", request(w, owner, action))
}
fn show(mode: &str, up: bool) -> Value {
    json!({"kind":"Show","options":{"mode":mode,"up":up,"height":3.,"closed":false,"flip":false,"pointSize":0.2,"preview":true,"gizmo":true,"spacing":2.}})
}
fn add(w: &World, owner: &str, point: [f32; 3]) -> Value {
    let result = action(w, owner, json!({"kind":"Add"}));
    action(w, owner, json!({"kind":"Move","index":result["selected"],"point":point}))
}

#[test]
fn points_remain_local_to_each_tool_and_stale_edits_fail() {
    let w = World::new();
    w.open(&[MAP]);
    let collision = |action_| action(&w, "Collision", action_);
    let shell = |action_| action(&w, "LightShell", action_);
    let get = |owner| w.host.read_project(w.id, |p| snapshot(p, 0, owner)).unwrap();
    let modify = "map/point-shape/action";
    collision(show("Line", true));
    add(&w, "Collision", [1., -1., 1.]);
    let stale = request(&w, "Collision", json!({"kind":"Remove","index":0}));
    let before = get(Owner::Collision);
    let page = collision(json!({"kind":"Add"}));
    assert_eq!(page["points"][1], json!([3., -1., 1.]));
    assert!(w.try_call(modify, stale).is_err());
    assert!(w.host.read_project(w.id, |p| before.verify(p)).is_err());
    let (v, t) = get(Owner::Collision).geometry().unwrap();
    assert_eq!(v[1], Vector3::new(1., 2., 1.));
    assert_eq!(t, [[0, 2, 3], [0, 3, 1]]);
    collision(show("Plane", false));
    add(&w, "Collision", [3., 2., 3.]);
    let (v, t) = get(Owner::Collision).geometry().unwrap();
    let [a, b, c] = t[0].map(|i| v[i as usize]);
    assert!((b - a).cross(c - a).y < 0.);
    // LightShell must remain a box, even for stale settings from the other owner.
    shell(show("Line", false));
    assert!(w.host.read_project(w.id, |p| snapshot(p, 0, Owner::Collision)).is_err());
    add(&w, "LightShell", [-1., 6., 5.]);
    let flat = add(&w, "LightShell", [0., 10., 5.]);
    assert!(flat["problem"].is_string());
    shell(json!({"kind":"Move","index":1,"point":[0.,10.,8.]}));
    let (v, t) = get(Owner::LightShell).geometry().unwrap();
    assert_eq!((v.len(), t.len()), (8, 12));
    assert!(v[..4].iter().all(|p| p.y == 6.));
    assert!(v[4..].iter().all(|p| p.y == 13.));
    let [a, b, c] = t[1].map(|i| v[i as usize]);
    assert!((b - a).cross(c - a).y > 0.);
    let prior = collision(show("Plane", true));
    assert_eq!(prior["points"].as_array().unwrap().len(), 3);
    let select = collision(json!({"kind":"Select","index":0}));
    assert_eq!(select["selected"], 0);
    let middle = collision(json!({"kind":"Add"}));
    assert_eq!(middle["selected"], 1);
    assert!(w.try_call(modify, request(&w, "Collision", json!({"kind":"Remove","index":99}))).is_err());
    let removed = collision(json!({"kind":"Remove","index":1}));
    assert!(removed["selected"].is_null());
    assert_eq!(removed["points"], prior["points"]);
    let cleared = collision(json!({"kind":"Clear"}));
    assert_eq!(cleared["points"], json!([]));
    let again = shell(show("Box", true));
    assert_eq!(again["points"].as_array().unwrap().len(), 2);
    w.call("map/point-shape/hide", json!({"owner":"LightShell","view":0}));
    assert!(w.host.read_project(w.id, |p| snapshot(p, 0, Owner::LightShell)).is_err());
}
