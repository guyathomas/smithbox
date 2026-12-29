//! The tools Search and Mass Edit on made-up maps. What the engine finds and makes of a value is compared with the C# in
//! `sb-maps`.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use common::*;
use ed_map::session::{load_map, LoadOptions, MapWriteClaim};
use sb_contract::*;
use sb_fields::Value as Field;
use sb_maps::read::MapFile;
use serde_json::{json, Value};

const OPEN: &str = "m10_00_00_00";
const CLOSED: &str = "m10_01_00_00";

fn text(value: &str) -> Field {
    Field::String(value.to_owned())
}

fn map(name: &str, enemies: &[(&str, i32)]) -> (String, Vec<u8>) {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    for (name, npc) in enemies {
        let fields = vec![("ModelName", text("c1000")), ("NPCParamID", Field::I32(*npc))];
        add(map.parts_mut(), "Enemy", name, fields);
    }
    let treasure = vec![("TreasurePartName", text(enemies[0].0))];
    add(map.events_mut(), "Treasure", "treasure", treasure);
    add(map.regions_mut(), "Other", "place", vec![]);
    map.rebuild_models(name);
    msb(name, &map)
}

fn world() -> World {
    let files = [
        map(OPEN, &[("c1000_9000", 10), ("c1000_9001", 20), ("c1000_9002", 30)]),
        map(CLOSED, &[("c1000_9000", 10), ("c1000_9005", 50)]),
    ];
    let world = World::with(ProjectType::ER, &files, &[("NpcParam", vec![row(10, "", &[])])], ed_maptools::register);
    world.load(OPEN);
    world
}

fn comparison(field: &str, comparison: &str, value: &str) -> Value {
    json!({ "field": field, "comparison": comparison, "value": value, "value2": "" })
}

fn step(field: &str, operator: &str, value: &str) -> Value {
    json!({ "field": field, "operator": operator, "value": value, "value2": "" })
}

impl World {
    fn load(&self, map: &str) {
        self.call("map/load-all", json!({ "view": 0, "maps": [map], "preferred": null })).unwrap();
        self.wait();
    }

    fn wait(&self) {
        let find = || self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
        while let Some(task) = find() {
            let _ = self.host.shared.tasks().wait(task.id);
        }
    }

    fn list(&self, source: &str, args: Value) -> (Value, Vec<Value>) {
        let list = self.call("list/open", json!({ "source": source, "args": args })).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        (list, window["rows"].as_array().unwrap().clone())
    }

    fn click(&self, list: &Value, row: &Value) {
        let args = json!({ "list": list, "rows": { "kind": "One", "id": row["id"] }, "mode": "Replace" });
        self.call("list/select", args).unwrap();
    }

    fn search(&self, mode: &str, scope: &str, query: Value) -> Value {
        self.call("map/search/run", json!({ "view": 0, "mode": mode, "scope": scope, "query": query })).unwrap()
    }

    fn results(&self, mode: &str, run: &Value, search: &str) -> (Value, Vec<Value>) {
        self.list("map/search", json!({ "view": 0, "mode": mode, "run": run, "search": search, "exact": false }))
    }

    fn find(&self, scope: &str, filter: Value) -> Result<Value> {
        self.call("map/mass-edit/find", json!({ "view": 0, "scope": scope, "filter": filter }))
    }

    fn plan(&self, steps: &[Value]) -> Value {
        self.call("map/mass-edit/plan", json!({ "view": 0, "steps": steps })).unwrap()["plan"].clone()
    }

    fn rows(&self, source: &str, id: &Value) -> Vec<String> {
        texts(&self.list(source, json!({ "view": 0, "id": id })).1)
    }

    fn state(&self) -> Value {
        self.call("map/mass-edit/state", json!({ "view": 0 })).unwrap()
    }

    fn selected(&self) -> Vec<String> {
        let read = |project: &Project| {
            let view = project.parts.get::<ed_map::session::MapViews>()?.get(0)?;
            let session = project.parts.get::<ed_map::session::MapSession>()?;
            let name = |id: &u32| {
                let map = session.map_of(*id).unwrap();
                format!("{} {}", map.name(), map.name_of(*id))
            };
            Ok(view.objects().iter().map(name).collect())
        };
        self.host.read_project(self.id, read).unwrap()
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "map", "view": 0 })).unwrap();
    }

    /// The names and params of the enemies of a map, in the file or as it is loaded.
    fn enemies(&self, of: &str) -> Vec<String> {
        let mode = if of == CLOSED { "Global" } else { "Local" };
        let query = json!({ "map": of, "field": "NPCParamID", "exact": true });
        let run = self.search(mode, "SelectedMap", query)["run"].clone();
        let rows = self.results(mode, &run, "").1;
        let short = |text: String| {
            let name = text.split("  ").find(|part| part.starts_with('c')).unwrap().to_owned();
            format!("{} {}", name.split(' ').next().unwrap(), text.rsplit(' ').next().unwrap())
        };
        texts(&rows).into_iter().map(short).collect()
    }
}

fn texts(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-maptools/query", ed_maptools::query::register);
}

#[test]
fn a_search_finds_entries_and_fields_of_the_shown_map() {
    let world = world();
    let found = world.search("Local", "SelectedMap", json!({ "type": "Enemy" }));
    assert_eq!((&found["listed"], &found["more"]), (&json!(3), &json!(false)));
    let (_, rows) = world.results("Local", &found["run"], "");
    assert!(texts(&rows)[0].starts_with("c1000_9000"), "{rows:?}");
    // The search of the list, and its text for the clipboard
    let (_, rows) = world.results("Local", &found["run"], "9001");
    assert_eq!(rows.len(), 1);
    let args = json!({ "view": 0, "mode": "Local", "run": found["run"], "search": "9001|9002", "exact": false });
    assert_eq!(world.call("map/search/shown", args.clone()).unwrap(), 2);
    assert_eq!(world.call("map/search/text", args).unwrap().as_str().unwrap().lines().count(), 2);

    let query = json!({ "field": "NPCParamID", "comparison": "GreaterOrEqual", "value": "20" });
    let found = world.search("Local", "LoadedMaps", query);
    let (list, rows) = world.results("Local", &found["run"], "");
    // With several maps each row names its own
    assert!(texts(&rows)[1].starts_with("m10_00_00_00  c1000_9002"), "{rows:?}");
    assert!(texts(&rows)[1].ends_with("NPCParamID = 30"), "{rows:?}");
    world.click(&list, &rows[1]);
    assert_eq!(world.selected(), ["m10_00_00_00 c1000_9002"]);
    let (_, rows) = world.results("Local", &found["run"], "");
    assert_eq!(rows[1]["selected"], true);

    // Nothing is asked for
    assert_eq!(world.search("Local", "SelectedMap", json!({ "map": "m10" })), Value::Null);
    world.call("map/search/clear", json!({ "view": 0, "mode": "Local" })).unwrap();
    assert_eq!(world.call("map/search/state", json!({ "view": 0, "mode": "Local" })).unwrap(), Value::Null);
}

#[test]
fn open_map_queries_reveal_and_frame_the_exact_duplicate_name() {
    let world = world();
    // File loading makes names unique. Give two live enemies the same name, keeping their different NPC IDs.
    let second = world
        .host
        .edit_project(world.id, |project| {
            let maps = project.parts.get_mut::<ed_map::session::MapSession>()?;
            let map = maps.find(OPEN).unwrap();
            let second = map.objects().iter().copied().find(|id| map.name_of(*id) == "c1000_9001").unwrap();
            maps.edit_map_of(second)?.set(second, &"Name".parse().unwrap(), text("c1000_9000"))?;
            Ok(second)
        })
        .unwrap();
    let jump = || {
        let selected = world.call("map/selection", json!({ "view": 0 })).unwrap();
        assert_eq!(selected["objects"], json!([second]));
        assert_eq!(selected["jump"]["object"], second);
        selected["jump"]["request"].as_u64().unwrap()
    };
    let needle = json!({ "field": "NPCParamID", "comparison": "GreaterOrEqual", "value": "10" });
    let run = world.search("Local", "SelectedMap", needle);
    let results = || world.results("Local", &run["run"], "");
    let (list, rows) = results();
    assert!(texts(&rows)[0].starts_with("c1000_9000"));
    assert!(texts(&rows)[1].starts_with("c1000_9000"));
    world.click(&list, &rows[1]);
    let first = jump();
    let (_, rows) = results();
    assert_eq!(rows[0]["selected"], false);
    assert_eq!(rows[1]["selected"], true);

    let found = world.find("SelectedMap", json!({ "type": "Enemy" })).unwrap();
    let matches = || world.list("map/mass-edit/matches", json!({ "view": 0, "id": found["found"]["id"] }));
    let (list, rows) = matches();
    world.click(&list, &rows[1]);
    let again = jump();
    assert_ne!(first, again);
    let (_, rows) = matches();
    assert_eq!(rows[0]["selected"], false);
    assert_eq!(rows[1]["selected"], true);

    world
        .host
        .edit_project(world.id, |project| {
            ed_map::session::navigate(project, &["propsearch", "NPCParamID", "20", "selectFirstResult"])
        })
        .unwrap();
    assert_ne!(jump(), again);
}

#[test]
fn a_result_in_a_map_that_is_not_loaded_loads_it() {
    let world = world();
    let found = world.search("Global", "SelectedMap", json!({ "name": "c1000_9005" }));
    assert_eq!((&found["scope"], &found["listed"]), (&json!("AllMaps"), &json!(1)));
    let (list, rows) = world.results("Global", &found["run"], "");
    assert!(texts(&rows)[0].starts_with("m10_01_00_00  c1000_9005"), "{rows:?}");
    world.click(&list, &rows[0]);
    world.wait();
    assert_eq!(world.selected(), ["m10_01_00_00 c1000_9005"]);
    let selected = world.call("map/selection", json!({ "view": 0 })).unwrap();
    assert_eq!(selected["jump"]["object"], selected["objects"][0]);
    // The row knows the object that was loaded for it
    assert_eq!(world.results("Global", &found["run"], "").1[0]["selected"], true);
}

#[test]
fn results_in_one_map_are_gone_with_it() {
    let world = world();
    world.load(CLOSED);
    let show = |map: &str| {
        let found = world.search("Global", "AllMaps", json!({ "map": map, "name": "place" }));
        let (list, rows) = world.results("Global", &found["run"], "");
        world.click(&list, &rows[0]);
    };
    show(OPEN);
    let found = world.search("Local", "SelectedMap", json!({ "type": "Enemy" }));
    assert_eq!(found["listed"], 3);
    show(CLOSED);
    let state = || world.call("map/search/state", json!({ "view": 0, "mode": "Local" })).unwrap();
    assert_eq!(state(), Value::Null);
    show(OPEN);
    assert_eq!(state()["run"], found["run"]);
}

#[test]
fn an_edit_is_one_step_of_the_loaded_maps_and_is_written_to_the_others() {
    let world = world();
    let filter = json!({ "type": "Enemy", "conditions": [comparison("NPCParamID", "Less", "40")] });
    let found = world.find("AllMaps", filter).unwrap()["found"].clone();
    assert_eq!((&found["matches"], &found["maps"], &found["unloaded"]), (&json!(4), &json!(2), &json!([CLOSED])));
    let field = found["fields"].as_array().unwrap().iter().find(|field| field["path"] == "NPCParamID").unwrap();
    assert_eq!((&field["count"], &field["kind"], &field["typeName"]), (&json!(4), &json!("Number"), &json!("Int32")));

    let steps = [step("NPCParamID", "Subtract", "10"), step("NPCParamID", "MultiplyBy", "3")];
    let plan = world.plan(&steps);
    let counts = ["changes", "objects", "maps", "unchanged"].map(|key| plan[key].as_u64().unwrap());
    assert_eq!(counts, [4, 4, 2, 0]);
    assert_eq!(plan["unloaded"], json!([CLOSED]));
    let changes = world.rows("map/mass-edit/changes", &plan["id"]);
    assert!(changes[2].starts_with("m10_00_00_00  c1000_9002"), "{changes:?}");
    assert!(changes[2].ends_with("NPCParamID: 30 -> 60"), "{changes:?}");

    // Another plan than the one that the user sees isn't carried out
    let apply =
        |plan: &Value| world.call("map/mass-edit/apply", json!({ "view": 0, "plan": plan, "unloaded": [CLOSED] }));
    let old = plan["id"].clone();
    let plan = world.plan(&steps);
    assert_eq!(apply(&old).unwrap_err().code, ErrorCode::Refused);
    let applied = apply(&plan["id"]).unwrap()["applied"].clone();
    assert_eq!((&applied["count"], &applied["written"], &applied["unsaved"]), (&json!(4), &json!(1), &json!(true)));
    assert_eq!(world.enemies(OPEN), ["c1000_9000 0", "c1000_9001 30", "c1000_9002 60"]);
    assert_eq!(world.enemies(CLOSED), ["c1000_9000 0", "c1000_9005 50"]);
    assert_eq!(world.state()["plan"], Value::Null);
    assert_eq!(apply(&plan["id"]).unwrap_err().code, ErrorCode::Refused);

    world.undo();
    assert_eq!(world.enemies(OPEN), ["c1000_9000 10", "c1000_9001 20", "c1000_9002 30"]);
    assert_eq!(world.enemies(CLOSED), ["c1000_9000 0", "c1000_9005 50"]);
}

#[test]
fn a_closed_map_is_never_written_without_the_reviewed_list() {
    for delete in [false, true] {
        let world = world();
        let found = world.find("LoadedMaps", json!({ "name": "c1000_9001" })).unwrap()["found"].clone();
        let plan = world.plan(&[step("NPCParamID", "Set", "777")]);
        assert_eq!(found["unloaded"], json!([]));
        assert_eq!(plan["unloaded"], json!([]));
        world.call("map/unload", json!({ "maps": [OPEN], "answer": null })).unwrap();
        let result = if delete {
            world.call("map/mass-edit/delete", json!({ "view": 0, "found": found["id"], "unloaded": [] }))
        } else {
            world.call("map/mass-edit/apply", json!({ "view": 0, "plan": plan["id"], "unloaded": [] }))
        };
        world.load(OPEN);
        assert_eq!(world.enemies(OPEN), ["c1000_9000 10", "c1000_9001 20", "c1000_9002 30"]);
        assert_eq!(result.unwrap_err().code, ErrorCode::Refused);
    }
}

#[test]
fn closing_a_map_while_the_task_writes_another_does_not_expand_the_write_list() {
    let world = world();
    // OPEN sorts before CLOSED. Make the first one the disk write and the second one live.
    world.load(CLOSED);
    world.call("map/unload", json!({ "maps": [OPEN], "answer": null })).unwrap();
    let found = world.find("AllMaps", json!({ "name": "c1000_9001|c1000_9005" })).unwrap()["found"].clone();
    assert_eq!(found["unloaded"], json!([OPEN]));
    let host = std::sync::Arc::downgrade(&world.host);
    let id = world.id;
    world
        .host
        .read_project(id, |project| {
            project.parts.get::<sb_project::vfs::ProjectFiles>()?.before_write(move |files| {
                if files.iter().any(|(path, _)| path.as_str().contains(OPEN)) {
                    let cx = TaskContext::detached(&host.upgrade().unwrap(), Some(id));
                    let outcome = ed_map::session::unload_maps(&cx, &[CLOSED.to_owned()], None)?;
                    assert_eq!(outcome, ed_map::session::Unloaded::Done);
                }
                Ok(())
            });
            Ok(())
        })
        .unwrap();
    let args = json!({ "view": 0, "found": found["id"], "unloaded": found["unloaded"] });
    let applied = world.call("map/mass-edit/delete", args).unwrap()["applied"].clone();
    assert_eq!((&applied["written"], &applied["count"], &applied["otherView"]), (&json!(1), &json!(1), &json!(1)));
    assert_eq!(world.enemies(CLOSED), ["c1000_9000 10", "c1000_9005 50"]);
}

#[test]
fn a_change_during_another_maps_write_invalidates_the_live_target() {
    for (delete, change_field) in [(false, false), (true, false), (true, true)] {
        let world = world();
        let found = world.find("AllMaps", json!({ "name": "c1000_9001|c1000_9005" })).unwrap()["found"].clone();
        let plan = world.plan(&[step("NPCParamID", "Set", "777")]);
        // The engine has already read OPEN when it reaches the writer for CLOSED.
        let host = std::sync::Arc::downgrade(&world.host);
        let id = world.id;
        world
            .host
            .read_project(id, |project| {
                let map = project.parts.get::<ed_map::session::MapSession>()?.find(OPEN).unwrap();
                let target = map.of_kind(ed_map::session::EntityKind::Part).nth(1).unwrap().0;
                project.parts.get::<sb_project::vfs::ProjectFiles>()?.before_write(move |_| {
                    host.upgrade().unwrap().edit_project(id, |project| {
                        let step = if change_field {
                            let value = ed_map::session::NewValue {
                                object: target,
                                path: "NPCParamID".parse()?,
                                value: Field::I32(80),
                            };
                            ed_map::actions::set_fields(project, vec![value])?
                        } else {
                            ed_map::actions::rename(project, vec![(target, "c1000_9800".into())], false)?
                        };
                        step.unwrap().run(project)?;
                        Ok(())
                    })
                });
                Ok(())
            })
            .unwrap();
        let result = if delete {
            world.call("map/mass-edit/delete", json!({ "view": 0, "found": found["id"], "unloaded": [CLOSED] }))
        } else {
            world.call("map/mass-edit/apply", json!({ "view": 0, "plan": plan["id"], "unloaded": [CLOSED] }))
        };
        let applied = result.unwrap()["applied"].clone();
        assert_eq!(applied["written"], 1, "{applied}");
        let changed = if change_field { "c1000_9001 80" } else { "c1000_9800 20" };
        assert_eq!(world.enemies(OPEN), ["c1000_9000 10", changed, "c1000_9002 30"]);
        assert_eq!((&applied["count"], &applied["stale"], &applied["unsaved"]), (&json!(1), &json!(1), &json!(false)));
        world.undo();
        assert_eq!(world.enemies(OPEN)[1], "c1000_9001 20");
    }
}

#[test]
fn a_map_is_not_loaded_while_it_is_written() {
    let world = world();
    let closed = [CLOSED.to_owned()];
    let held = world.host.edit_project(world.id, |project| MapWriteClaim::acquire(project, &closed)).unwrap();
    let load = |project: &mut Project| load_map(project, 0, CLOSED, LoadOptions::default());
    assert_eq!(world.host.edit_project(world.id, load).unwrap_err().code, ErrorCode::Conflict);
    drop(held);
    // Nor written while it is loaded
    let refused = world.host.edit_project(world.id, |project| {
        load(project).map(|()| MapWriteClaim::acquire(project, &closed).err().unwrap())
    });
    assert_eq!(refused.unwrap().code, ErrorCode::Conflict);
    world.wait();
    assert_eq!(world.enemies(CLOSED), ["c1000_9000 10", "c1000_9005 50"]);
}

#[test]
fn what_cannot_be_edited_or_changed_since_is_left_alone() {
    let world = world();
    world.find("SelectedMap", json!({})).unwrap();
    let plan = world.plan(&[step("NPCParamID", "Set", "20")]);
    assert_eq!((&plan["objects"], &plan["unchanged"]), (&json!(2), &json!(1)));
    let skips = plan["skips"].as_array().unwrap();
    assert_eq!(skips.iter().map(|skip| skip["count"].as_u64().unwrap()).collect::<Vec<_>>(), [2]);
    let args = json!({ "view": 0, "id": plan["id"], "reason": 0 });
    let skipped = texts(&world.list("map/mass-edit/skips", args).1);
    assert!(skipped[0].starts_with("place"), "{skipped:?}");

    let first = |project: &Project| {
        let map = project.parts.get::<ed_map::session::MapSession>()?.find(OPEN).unwrap();
        Ok((map.id(), map.of_kind(ed_map::session::EntityKind::Part).next().unwrap().0))
    };
    let (map, first) = world.host.read_project(world.id, first).unwrap();
    let set = json!({
        "view": 0, "map": map, "objects": [first], "path": "NPCParamID", "text": "11",
    });
    let changed = world.call("map/data/set", set).unwrap();
    assert_eq!(changed["docs"], json!([map]));
    assert_eq!(changed["ids"]["These"], json!([first]));
    let applied = world.call("map/mass-edit/apply", json!({ "view": 0, "plan": plan["id"] })).unwrap();
    assert_eq!((&applied["applied"]["count"], &applied["applied"]["stale"]), (&json!(1), &json!(1)));
    assert_eq!(world.enemies(OPEN), ["c1000_9000 11", "c1000_9001 20", "c1000_9002 20"]);
}

#[test]
fn only_the_selected_objects_are_looked_through() {
    let world = world();
    assert_eq!(world.find("SelectedObjects", json!({})).unwrap_err().code, ErrorCode::Refused);
    let of = json!({ "view": 0, "scope": "SelectedObjects" });
    assert!(world.call("map/query/unavailable", of.clone()).unwrap().is_string());
    assert_eq!(world.call("map/query/fields", json!({ "view": 0 })).unwrap(), Value::Null);

    let found = world.search("Local", "SelectedMap", json!({ "name": "c1000_9001|place" }));
    let (list, rows) = world.results("Local", &found["run"], "");
    world.click(&list, &rows[0]);
    assert_eq!(world.call("map/query/unavailable", of).unwrap(), Value::Null);
    let fields = world.call("map/query/fields", json!({ "view": 0 })).unwrap();
    assert_eq!((&fields["object"], &fields["typeName"]), (&json!("c1000_9001"), &json!("Enemy")));
    let of_npc = |field: &&Value| field["path"] == "NPCParamID";
    assert_eq!(fields["fields"].as_array().unwrap().iter().find(of_npc).unwrap()["value"], "20");

    let found = world.find("SelectedObjects", json!({ "map": "nothing" })).unwrap()["found"].clone();
    assert_eq!((&found["matches"], &found["stale"]), (&json!(1), &json!(false)));
    let plan = world.plan(&[step("NPCParamID", "Add", "1")]);
    world.click(&list, &rows[1]);
    assert_eq!(world.state()["found"]["stale"], true);
    let apply = world.call("map/mass-edit/apply", json!({ "view": 0, "plan": plan["id"] }));
    assert_eq!(apply.unwrap_err().code, ErrorCode::Refused);
}

#[test]
fn what_was_found_is_deleted_in_one_step() {
    let world = world();
    let found = world.find("AllMaps", json!({ "name": "c1000_9001|c1000_9005" })).unwrap()["found"].clone();
    let delete =
        |found: &Value| world.call("map/mass-edit/delete", json!({ "view": 0, "found": found, "unloaded": [CLOSED] }));
    assert_eq!(delete(&json!(1_000_000)).unwrap_err().code, ErrorCode::Refused);
    let applied = delete(&found["id"]).unwrap()["applied"].clone();
    assert_eq!((&applied["action"], &applied["count"]), (&json!("Delete"), &json!(2)));
    assert_eq!(applied["written"], 1);
    assert_eq!(world.enemies(OPEN), ["c1000_9000 10", "c1000_9002 30"]);
    assert_eq!(world.enemies(CLOSED), ["c1000_9000 10"]);
    world.undo();
    assert_eq!(world.enemies(OPEN).len(), 3);

    // Something else in the map needs it, so its file stays as it is
    let found = world.find("AllMaps", json!({ "map": CLOSED, "name": "c1000_9000" })).unwrap()["found"].clone();
    let applied = delete(&found["id"]).unwrap()["applied"].clone();
    assert_eq!((&applied["count"], &applied["written"], &applied["unsaved"]), (&json!(0), &json!(0), &json!(false)));
    assert_eq!(applied["failed"][0]["map"], CLOSED);
    assert_eq!(world.enemies(CLOSED), ["c1000_9000 10"]);
}

#[test]
fn a_closed_view_leaves_nothing_to_the_next() {
    let world = world();
    let view = world.call("map/open-view", Value::Null).unwrap();
    let args = json!({ "view": view, "mode": "Global", "scope": "AllMaps", "query": { "type": "Enemy" } });
    assert_eq!(world.call("map/search/run", args).unwrap()["listed"], 5);
    // The map of another view is left alone
    let find = json!({ "view": view, "scope": "AllMaps", "filter": { "type": "Enemy" } });
    world.call("map/mass-edit/find", find).unwrap();
    let steps = json!({ "view": view, "steps": [step("NPCParamID", "Set", "7")] });
    let plan = world.call("map/mass-edit/plan", steps).unwrap()["plan"].clone();
    let args = json!({ "view": view, "plan": plan["id"], "unloaded": plan["unloaded"] });
    let applied = world.call("map/mass-edit/apply", args).unwrap();
    assert_eq!((&applied["applied"]["otherView"], &applied["applied"]["count"]), (&json!(3), &json!(2)));

    let of = json!({ "view": view, "mode": "Global" });
    assert_ne!(world.call("map/search/state", of.clone()).unwrap(), Value::Null);
    world.call("map/close-view", json!({ "view": view, "answer": null })).unwrap();
    assert_eq!(world.call("map/search/state", of.clone()).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.call("map/open-view", Value::Null).unwrap(), view);
    assert_eq!(world.call("map/search/state", of).unwrap(), Value::Null);
}
