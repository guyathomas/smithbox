//! Selecting objects that are alike, selection groups, the grid and the names of Armored Core VI, on made-up maps.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use common::*;
use ed_map::session::{MapSession, MapViews};
use ed_maptools::selection::{snap_position, snap_rotation};
use sb_contract::*;
use sb_fields::Value as Field;
use sb_io::{Quaternion, Vector3};
use sb_maps::read::MapFile;
use sb_settings::settings::{ViewportGridRootAxis, ViewportGridSettings};
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::{json, Value};

const MAP: &str = "m10_00_00_00";
const GROUPS: &str = ".smithbox/MSB/Map Groups.json";

fn text(value: &str) -> Field {
    Field::String(value.to_owned())
}

fn world() -> World {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    add(map.parts_mut(), "Collision", "h000100", vec![("ModelName", text("h000100"))]);
    for (name, model, layer) in [("c1000_9000", "c1000", 1), ("c1000_9001", "c1000", 2), ("c2000_9000", "c2000", 1)] {
        let fields = vec![
            ("ModelName", text(model)),
            ("CollisionPartName", if model == "c2000" { text("h000100") } else { Field::Null }),
            ("MapStudioLayer", Field::U32(layer)),
            ("Position", Vector3::new(1.4, 2.6, -0.6).into()),
        ];
        add(map.parts_mut(), "Enemy", name, fields);
    }
    add(map.parts_mut(), "Asset", "AEG001_001_9000", vec![("ModelName", text("AEG001_001"))]);
    add(map.regions_mut(), "Other", "place", vec![]);
    add(map.events_mut(), "Other", "event", vec![]);
    map.rebuild_models(MAP);
    let params = [("NpcParam", vec![row(10, "", &[])])];
    let world = World::with(ProjectType::ER, &[msb(MAP, &map)], &params, ed_maptools::register);
    world.load(MAP);
    world
}

impl World {
    fn load(&self, map: &str) {
        self.call("map/load-all", json!({ "view": 0, "maps": [map], "preferred": null })).unwrap();
        let find = || self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
        while let Some(task) = find() {
            let _ = self.host.shared.tasks().wait(task.id);
        }
    }

    fn select(&self, names: &[&str]) {
        let read = |project: &Project| {
            let map = &project.parts.get::<MapSession>()?.maps()[0];
            let id = |name: &&str| map.objects().iter().copied().find(|id| map.name_of(*id) == **name).unwrap();
            Ok(names.iter().map(id).collect::<Vec<_>>())
        };
        let objects = self.host.read_project(self.id, read).unwrap();
        self.call("map/select", json!({ "view": 0, "objects": objects, "mode": "Replace" })).unwrap();
    }

    fn selected(&self) -> Vec<String> {
        let read = |project: &Project| {
            let session = project.parts.get::<MapSession>()?;
            let objects = project.parts.get::<MapViews>()?.get(0)?.objects().to_vec();
            Ok(objects.iter().map(|id| session.map_of(*id).unwrap().name_of(*id).into_owned()).collect::<Vec<_>>())
        };
        let mut names = self.host.read_project(self.id, read).unwrap();
        names.sort();
        names
    }

    fn view(&self, name: &str) -> Result<Value> {
        self.call(name, json!({ "view": 0 }))
    }

    fn like(&self, like: &str) -> Result<Value> {
        self.call("map/selection/like", json!({ "view": 0, "like": like }))
    }

    fn matching(&self, inputs: &[&str], any: bool) -> Vec<String> {
        self.call("map/selection/matching", json!({ "view": 0, "inputs": inputs, "any": any })).unwrap();
        self.selected()
    }

    fn group(&self, name: &str, more: Value) -> Result<Value> {
        let group = self.view("map/groups/state").unwrap()["group"]["id"].clone();
        let mut args = json!({ "view": 0, "group": group });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.call(&format!("map/groups/{name}"), args)
    }

    fn saved_groups(&self) -> Value {
        let text = std::fs::read(self.folder.join("project").join(GROUPS)).unwrap();
        serde_json::from_slice::<Value>(&text).unwrap()["List"][MAP]["Groups"].clone()
    }

    fn save_map(&self) {
        let report = self.call("map/save", json!({ "maps": [MAP] })).unwrap();
        assert_eq!(report["failed"], json!([]), "{report}");
    }

    fn position(&self, name: &str) -> Vector3 {
        let read = |project: &Project| {
            let map = &project.parts.get::<MapSession>()?.maps()[0];
            let id = map.objects().iter().copied().find(|id| map.name_of(*id) == name).unwrap();
            map.value(id, "Position")
        };
        match self.host.read_project(self.id, read).unwrap() {
            Field::Vector3(position) => position,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-maptools/selection", ed_maptools::selection::register);
}

#[test]
fn objects_like_the_selected_ones() {
    let world = world();
    assert_eq!(world.like("Type").unwrap_err().code, ErrorCode::Refused);
    world.select(&["c1000_9000"]);
    let about = world.view("map/selection/about").unwrap();
    assert_eq!(about, json!({ "count": 1, "hasModel": true, "hasLayer": true, "partner": "Collision" }));
    assert_eq!(world.like("ModelName").unwrap(), 2);
    assert_eq!(world.selected(), ["c1000_9000", "c1000_9001"]);
    assert_eq!(world.view("map/selection/names").unwrap(), "c1000_9000, c1000_9001");
    assert_eq!(world.like("Type").unwrap(), 3);
    world.select(&["c1000_9000"]);
    world.like("Layer").unwrap();
    assert_eq!(world.selected(), ["c1000_9000", "c2000_9000"]);

    // A region of a type that events have too
    world.select(&["place"]);
    assert_eq!(world.like("ModelName").unwrap_err().code, ErrorCode::Refused);
    world.like("Type").unwrap();
    assert_eq!(world.selected(), ["place"]);
}

#[test]
fn objects_that_fit_conditions() {
    let world = world();
    assert_eq!(world.matching(&["c1000", "prop:MapStudioLayer = 1"], false), ["c1000_9000"]);
    assert_eq!(world.matching(&["c2000", "", "type:Asset"], true), ["AEG001_001_9000", "c2000_9000"]);
    // `!` is only for its own condition
    assert_eq!(world.matching(&["!c1000", "type:Enemy"], false), ["c2000_9000"]);
    assert_eq!(world.matching(&["", ""], true).len(), 7);
    let args = json!({ "view": 0, "inputs": ["prop:Nothing = 1"], "any": false });
    assert_eq!(world.call("map/selection/problems", args).unwrap(), json!([{ "NoProperty": "Nothing" }]));
}

#[test]
fn a_collision_and_what_is_on_it() {
    let world = world();
    world.select(&["h000100"]);
    assert_eq!(world.view("map/selection/about").unwrap()["partner"], "Parts");
    assert_eq!(world.view("map/selection/add-partners").unwrap(), 1);
    assert_eq!(world.selected(), ["c2000_9000", "h000100"]);
    world.select(&["c2000_9000"]);
    assert_eq!(world.view("map/selection/add-partners").unwrap(), 1);
    assert_eq!(world.selected(), ["c2000_9000", "h000100"]);
    world.select(&["c1000_9000"]);
    assert_eq!(world.view("map/selection/add-partners").unwrap(), 0);
}

#[test]
fn groups_are_kept_by_the_project() {
    let world = world();
    assert_eq!(world.view("map/groups/create").unwrap_err().code, ErrorCode::Refused);
    world.select(&["c1000_9000", "place"]);
    world.view("map/groups/create").unwrap();
    world.group("rename", json!({ "name": "Camp" })).unwrap();
    world.select(&["c2000_9000", "place"]);
    world.group("change-objects", json!({ "add": true })).unwrap();
    let state = world.view("map/groups/state").unwrap();
    assert_eq!((&state["count"], &state["hasSelection"]), (&json!(1), &json!(true)));
    assert_eq!(state["group"]["objects"], json!(["c1000_9000", "place", "c2000_9000"]));
    world.group("change-objects", json!({ "add": false })).unwrap();
    assert!(!world.folder.join("project").join(GROUPS).exists());
    world.save_map();
    let saved = world.saved_groups();
    assert_eq!((&saved[0]["Name"], &saved[0]["Objects"]), (&json!("Camp"), &json!(["c1000_9000"])));

    world.group("select", json!({ "add": true })).unwrap();
    assert_eq!(world.selected(), ["c1000_9000", "c2000_9000", "place"]);
    let objects = world.group("select", json!({ "add": false })).unwrap();
    assert_eq!(world.selected(), ["c1000_9000"]);
    world.group("show", json!({ "visible": false })).unwrap();
    let id = objects[0].as_u64().unwrap() as u32;
    let is_hidden = |project: &Project| Ok(ed_map::page::is_hidden(project, id));
    assert!(world.host.read_project(world.id, is_hidden).unwrap());

    // The copied group and the rename stay in map history until the same save.
    let copy = json!({ "objects": objects, "map": null, "node": null, "group": true });
    world.call("map/object/duplicate", copy).unwrap();
    world.group("rename", json!({ "name": "Old camp" })).unwrap();
    assert_eq!(world.view("map/groups/state").unwrap()["count"], 2);
    assert_eq!(world.saved_groups(), saved);
    world.save_map();
    let both = world.saved_groups();
    assert_eq!(both.as_array().unwrap().len(), 2);
    assert_eq!(both[0]["Name"], "Old camp");
    world.group("delete", json!({})).unwrap();
    assert_eq!(world.saved_groups(), both);
    assert_eq!(world.view("map/groups/state").unwrap()["group"], Value::Null);
    world.save_map();
    assert_eq!(world.saved_groups(), json!([both[1]]));
}

#[test]
fn a_click_picks_a_group() {
    let world = world();
    for (name, objects) in [("Camp", "c1000_9000"), ("Gate", "c2000_9000")] {
        world.select(&[objects]);
        world.view("map/groups/create").unwrap();
        world.group("rename", json!({ "name": name })).unwrap();
    }
    let args = json!({ "view": 0, "search": "camp", "exact": false });
    let source = json!({ "source": "map/groups", "args": args });
    let list = world.call("list/open", source).unwrap();
    assert_eq!(list["count"], 1, "{list}");
    let ids = json!({ "list": list["list"], "rows": { "kind": "One", "id": 0 }, "mode": "Replace" });
    world.call("list/select", ids).unwrap();
    assert_eq!(world.view("map/groups/state").unwrap()["group"]["name"], "Camp");
    world.view("map/groups/deselect").unwrap();
    assert_eq!(world.view("map/groups/state").unwrap()["group"], Value::Null);
}

#[test]
fn objects_go_to_the_grid_in_one_step() {
    let world = world();
    let adjust = || world.call("map/selection/adjust-to-grid", json!({ "view": 0, "grid": "Primary" }));
    assert_eq!(adjust().unwrap_err().code, ErrorCode::Refused);
    world.host.shared.update::<Settings, _>(|all| {
        let grid = &mut all.map_editor.MapEditor_Grids.Primary;
        *grid = ViewportGridSettings { SectionSize: 1.0, SnapPosition_Y: false, ..grid.clone() };
        (grid.SnapPosition_X, grid.SnapPosition_Z) = (true, true);
    });
    world.select(&["c1000_9000", "c1000_9001", "event"]);
    adjust().unwrap();
    let position = world.position("c1000_9001");
    assert_eq!((position.x, position.z), (1.0, -1.0));
    assert!((position.y - 2.6).abs() < 1e-5);
    world.call("edit/undo", json!({ "editor": "map", "view": 0 })).unwrap();
    assert_eq!(world.position("c1000_9000"), Vector3::new(1.4, 2.6, -0.6));
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snap {
    at: [u32; 3],
    turned: [u32; 4],
    origin: [u32; 3],
    grid: [u32; 4],
    size: u32,
    root: String,
    snap_position: [bool; 3],
    snap_rotation: [bool; 3],
    position: [u32; 3],
    rotation: [u32; 4],
}

/// The same bits as `AdjustToGridAction`.
#[test]
fn places_on_a_grid_are_those_of_the_original() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/grid/snaps.json");
    let cases: Vec<Snap> = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let vector = |[x, y, z]: [u32; 3]| Vector3::new(f32::from_bits(x), f32::from_bits(y), f32::from_bits(z));
    let turn = |bits: [u32; 4]| {
        let [x, y, z, w] = bits.map(f32::from_bits);
        Quaternion { x, y, z, w }
    };
    assert_eq!(cases.len(), 200);
    for (index, case) in cases.into_iter().enumerate() {
        let ([x, y, z], [rx, ry, rz]) = (case.snap_position, case.snap_rotation);
        let grid = ViewportGridSettings {
            SectionSize: f32::from_bits(case.size),
            RootAxis: match &*case.root {
                "X" => ViewportGridRootAxis::X,
                "Y" => ViewportGridRootAxis::Y,
                _ => ViewportGridRootAxis::Z,
            },
            SnapPosition_X: x,
            SnapPosition_Y: y,
            SnapPosition_Z: z,
            SnapRotation_X: rx,
            SnapRotation_Y: ry,
            SnapRotation_Z: rz,
            ..ViewportGridSettings::default()
        };
        let position = snap_position(vector(case.at), vector(case.origin), turn(case.grid), &grid);
        assert_eq!(position, vector(case.position), "position {index}");
        let rotation = snap_rotation(turn(case.turned), turn(case.grid), &grid);
        assert_eq!(rotation, turn(case.rotation), "rotation {index}");
    }
}

#[test]
fn armored_core_has_names_from_a_list() {
    const MAP: &str = "m00_10_00_00";
    let mut map = MapFile::new(ProjectType::AC6).unwrap();
    for name in ["first", "second"] {
        add(map.regions_mut(), "Other", name, vec![]);
    }
    map.rebuild_models(MAP);
    let params = [("NpcParam", vec![row(1, "", &[])])];
    let world = World::with(ProjectType::AC6, &[msb(MAP, &map)], &params, ed_maptools::register);
    world.load(MAP);
    assert_eq!(world.call("map/names/available", Value::Null).unwrap(), true);
    world.call("map/names/describe", json!({ "view": 0, "language": "English" })).unwrap();
    assert_eq!(
        world.matching(&["type:Other"], false),
        ["first -- Env_Point500", "second -- [Fog under the catwalk]_800073_1001"]
    );
}
