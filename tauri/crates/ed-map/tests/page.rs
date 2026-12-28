//! The lists of the Map Editor's page. The C# draws and decides in one go, so there is nothing to compare with: the cases are
//! its rules (`MapListView`, `MapContentView`, `MapEntityTypeCache`, `PinnedMapStore`, `MapListFilterTool`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_map::page::is_hidden;
use ed_map::session::*;
use sb_containers::ReadOptions;
use sb_contract::*;
use sb_fields::ObjectValue;
use sb_maps::meta::MapData;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::settings::MapEditorSettings;
use sb_settings::{MapObjectNameDisplayType, Settings};
use serde_json::{json, Value};

const DUNGEON: &str = "m10_00_00_00";
const TILE: &str = "m60_44_50_00";
const NORTH: &str = "m60_44_51_00";

#[path = "page/property_links.rs"]
mod property_links;

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/page", ed_map::page::register);
}

// ---- A project ----

fn add(list: &mut dyn MsbParam, kind: &str, name: &str, values: &[(&str, &str)]) {
    let kind = list.kinds().iter().position(|known| known.name == kind).unwrap();
    let mut entry = ObjectValue::new(list.describe_kind(kind).unwrap());
    for (field, value) in [("Name", name)].iter().chain(values) {
        sb_fields::set(&mut entry, field, sb_fields::Value::String((*value).to_owned())).unwrap();
    }
    list.insert(list.len(), &entry).unwrap();
}

fn map_with(game: ProjectType, region: &str) -> Vec<u8> {
    let mut map = MapFile::new(game).unwrap();
    for number in ["9000", "9001"] {
        let asset = if game == ProjectType::BB { ("Object", "o000100") } else { ("Asset", "AEG001_001") };
        add(map.parts_mut(), asset.0, &format!("{}_{number}", asset.1), &[("ModelName", asset.1)]);
    }
    add(map.parts_mut(), "Enemy", "c0000_9000", &[("ModelName", "c0000")]);
    add(map.regions_mut(), region, "first", &[]);
    map.rebuild_models(DUNGEON);
    map.to_bytes().unwrap()
}

struct World {
    /// The maps of the project. The list has those that the game's dictionary names too.
    maps: Vec<String>,
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(game: ProjectType, maps: &[&str], region: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-map-page-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::create_dir_all(folder.join("project/map/mapstudio")).unwrap();
        let data = map_with(game, region);
        for map in maps {
            fs::write(folder.join(format!("project/map/mapstudio/{map}.msb.dcx")), &data).unwrap();
        }
        let maps = maps.iter().map(|map| (*map).to_owned()).collect();
        let world = Self { maps, host: Host::new(Shared::default(), Registry::default()), id: ProjectId(0), folder };
        world.opened(game)
    }

    fn elden_ring() -> Self {
        let maps = [NORTH, TILE, DUNGEON, "m60_45_50_00", "m61_10_10_00", "m60_44_50_10"];
        Self::new(ProjectType::ER, &maps, "Other")
    }

    /// Opens the project as it is in its folder.
    fn opened(mut self, game: ProjectType) -> Self {
        let shared = Shared::default();
        sb_settings::load_from(&shared, &self.folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: self.folder.join("project").display().to_string(),
            data_path: self.folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        sb_contract::register(&mut registry);
        ed_map::register(&mut registry);
        self.host = Host::new(shared, registry);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            project.parts.insert(MapData::default());
            Ok(())
        };
        self.id = self.host.add_project(fill).unwrap();
        let cx = TaskContext::detached(&self.host, Some(self.id));
        self.host.shared.editor("map").unwrap().clone().load(&cx).unwrap();
        self
    }

    fn settings(&self, change: impl FnOnce(&mut MapEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.map_editor));
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.try_call(name, args).unwrap()
    }

    /// Calls a command as the page does, and waits for a task.
    fn try_call(&self, name: &str, args: Value) -> Result<Value> {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        if kind == CommandKind::Task {
            let Answer::Json(id) = answer else { panic!() };
            answer = self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap())?;
        }
        let Answer::Json(answer) = answer else { panic!() };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    fn open(&self, maps: &[&str]) {
        self.call("map/load-all", json!({ "view": 0, "maps": maps, "preferred": null }));
        self.finish_loads();
    }

    fn finish_loads(&self) {
        let find = || self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
        while let Some(task) = find() {
            let _ = self.host.shared.tasks().wait(task.id);
        }
    }

    fn list(&self, source: &str, args: &Value) -> List<'_> {
        let info = self.call("list/open", json!({ "source": source, "args": args }));
        let list = info["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        List { world: self, list, rows: window["rows"].as_array().unwrap().clone() }
    }

    fn maps(&self, change: Value) -> List<'_> {
        let mut list = self.list("map/list", &of_maps(change));
        list.rows.retain(|row| self.maps.iter().any(|map| row["cells"][0] == **map));
        list
    }

    fn contents(&self, change: Value) -> List<'_> {
        self.list("map/contents", &of_contents(change))
    }

    fn picked(&self) -> Option<String> {
        self.read(|project| project.parts.get::<MapViews>().unwrap().get(0).unwrap().map().map(str::to_owned))
    }

    fn doc(&self, map: &str) -> DocId {
        self.read(|project| project.parts.get::<MapSession>().unwrap().find(map).unwrap().id())
    }

    fn object(&self, map: &str, name: &str) -> u32 {
        self.read(|project| {
            let map = project.parts.get::<MapSession>().unwrap().find(map).unwrap();
            map.objects().iter().copied().find(|id| map.name_of(*id) == name).unwrap()
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn with(mut args: Value, change: Value) -> Value {
    args.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
    args
}

fn of_maps(change: Value) -> Value {
    let args = json!({
        "view": 0, "text": "", "exact": false, "filter": null, "hiddenVariations": [], "onlyVariations": false,
    });
    with(args, change)
}

fn of_contents(change: Value) -> Value {
    with(json!({ "view": 0, "text": "", "exact": false, "flat": false }), change)
}

struct List<'a> {
    world: &'a World,
    list: Value,
    rows: Vec<Value>,
}

impl List<'_> {
    fn cells(&self, cell: usize) -> Vec<&str> {
        self.rows.iter().map(|row| row["cells"][cell].as_str().unwrap()).collect()
    }

    /// The first cells, with two blanks for each level.
    fn tree(&self) -> Vec<String> {
        let line = |row: &Value| {
            let depth = row["depth"].as_u64().unwrap() as usize;
            format!("{}{}", "  ".repeat(depth), row["cells"][0].as_str().unwrap())
        };
        self.rows.iter().map(line).collect()
    }

    fn row(&self, text: &str) -> &Value {
        self.rows.iter().find(|row| row["cells"][0] == text).unwrap()
    }

    fn id(&self, text: &str) -> &Value {
        &self.row(text)["id"]
    }

    fn select(&self, text: &str, mode: &str) {
        let rows = json!({ "kind": "One", "id": self.id(text) });
        self.world.call("list/select", json!({ "list": self.list, "rows": rows, "mode": mode }));
    }

    fn selected(&self) -> Vec<&str> {
        let selected = self.rows.iter().filter(|row| row["selected"] == true);
        selected.map(|row| row["cells"][0].as_str().unwrap()).collect()
    }
}

// ---- The list of maps ----

#[test]
fn open_and_pinned_maps_are_first_and_are_never_filtered() {
    let world = World::elden_ring();
    let all = [DUNGEON, TILE, "m60_44_50_10", NORTH, "m60_45_50_00", "m61_10_10_00"];
    assert_eq!(world.maps(json!({})).cells(0), all);
    world.open(&[NORTH]);
    world.call("map/list/pin", json!({ "maps": ["m61_10_10_00", DUNGEON], "pinned": true }));
    // The digits stand for the parts between the underscores
    let found = world.maps(json!({ "text": "4550" }));
    assert_eq!(found.cells(0), [NORTH, DUNGEON, "m61_10_10_00", "m60_45_50_00"]);
    assert_eq!(found.cells(5), ["open", "pinned", "pinned", "closed"]);
    assert_eq!(found.cells(6), ["1", "", "1", ""]);
    let info = |text: &str| {
        let info = world.call("map/list/info", of_maps(json!({ "text": text })));
        let count = |key: &str| info[key].as_u64().unwrap();
        (count("shown"), count("total"), info["isNarrowed"] == true)
    };
    let (shown, total, is_narrowed) = info("m60_45_50_00");
    assert!(shown == 1 && total > 3 && is_narrowed);
    assert_eq!(info(""), (total, total, false));

    // They are in a file of the project
    let file = fs::read_to_string(world.folder.join("project/.smithbox/MSB/Pinned Maps.json")).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&file).unwrap(), json!({ "Maps": [DUNGEON, "m61_10_10_00"] }));
    let world = world.opened(ProjectType::ER);
    assert_eq!(world.maps(json!({})).cells(0)[..3], [DUNGEON, "m61_10_10_00", TILE]);
    world.call("map/list/clear-pins", Value::Null);
    assert!(world.maps(json!({})).cells(5).iter().all(|kind| *kind == "closed"));
}

#[test]
fn a_filter_of_the_user_has_patterns() {
    let world = World::elden_ring();
    let save = |id: Value, needs_all: bool, patterns: &[&str]| {
        world.call(
            "map/list/save-filter",
            json!({ "id": id, "name": "Mine", "needsAll": needs_all, "patterns": patterns }),
        )
    };
    let shown = |id: &Value| {
        let list = world.maps(json!({ "filter": id }));
        list.cells(0).into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let id = save(Value::Null, false, &["^M10", "_10$", ""]);
    assert_eq!(shown(&id), [DUNGEON, "m60_44_50_10"]);
    assert_eq!(save(id.clone(), true, &["^m60", "_44_"]), id);
    assert_eq!(shown(&id), [TILE, "m60_44_50_10", NORTH]);
    save(id.clone(), false, &["(", "^m61"]);
    assert_eq!(shown(&id), ["m61_10_10_00"]);
    let info = world.call("map/list/info", of_maps(json!({ "filter": id })));
    assert_eq!(info["badPatterns"], json!(["("]));

    let path = world.folder.join("project/.smithbox/MSB/Map List Filters.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(file, json!({ "Entries": [{ "ID": id, "Type": 1, "Name": "Mine", "Entries": ["(", "^m61"] }] }));
    let world = world.opened(ProjectType::ER);
    assert_eq!(world.call("map/list/filters", Value::Null)[0]["name"], "Mine");
    world.call("map/list/delete-filter", json!({ "id": id }));
    assert_eq!(world.call("map/list/filters", Value::Null), json!([]));
    // One that is gone filters nothing
    assert_eq!(world.maps(json!({ "filter": id })).rows.len(), 6);
    let gone = json!({ "id": id, "name": "", "needsAll": true, "patterns": [] });
    assert_eq!(world.try_call("map/list/save-filter", gone).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_file_that_cannot_be_read_is_not_an_error() {
    let world = World::elden_ring();
    let folder = world.folder.join("project/.smithbox/MSB");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Pinned Maps.json"), "{ \"Maps\": [null, \"\", \"m10_00_00_00\"] }").unwrap();
    fs::write(folder.join("Map List Filters.json"), "nothing").unwrap();
    let world = world.opened(ProjectType::ER);
    assert_eq!(world.maps(json!({})).cells(5).iter().filter(|kind| **kind == "pinned").count(), 1);
    assert_eq!(world.call("map/list/filters", Value::Null), json!([]));
}

#[test]
fn nightreign_has_variations() {
    let world = World::new(ProjectType::NR, &[DUNGEON, TILE, "m60_44_50_10", "m60_44_50_99"], "Other");
    let shown = |change| world.maps(change).cells(0).into_iter().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(shown(json!({ "hiddenVariations": [0] })), [DUNGEON, "m60_44_50_10", "m60_44_50_99"]);
    assert_eq!(shown(json!({ "onlyVariations": true })), [TILE, "m60_44_50_10"]);
}

#[test]
fn the_selection_of_the_list_follows_the_map_that_is_shown() {
    let world = World::elden_ring();
    let list = world.maps(json!({}));
    list.select(TILE, "Replace");
    list.select("m61_10_10_00", "Add");
    assert_eq!(world.maps(json!({})).selected(), [TILE, "m61_10_10_00"]);
    // A closed one isn't shown
    assert_eq!(world.picked(), None);
    // The one that was clicked is loaded first and shown
    world.call("map/list/load", with(of_maps(json!({})), json!({ "row": list.id("m61_10_10_00") })));
    world.finish_loads();
    assert_eq!(world.picked().as_deref(), Some("m61_10_10_00"));
    assert_eq!(world.maps(json!({})).selected(), [TILE, "m61_10_10_00"]);
    list.select(TILE, "Add");
    assert_eq!(world.picked().as_deref(), Some(TILE));
    list.select(TILE, "Toggle");
    assert_eq!((world.maps(json!({})).selected(), world.picked().as_deref()), (vec!["m61_10_10_00"], Some(TILE)));
    list.select(DUNGEON, "Replace");
    world.call("map/pick", json!({ "view": 0, "map": TILE }));
    assert_eq!(world.maps(json!({})).selected(), [TILE]);
}

#[test]
fn the_menu_knows_about_all_chosen_maps() {
    let world = World::elden_ring();
    world.open(&[TILE]);
    let list = world.maps(json!({}));
    list.select(TILE, "Replace");
    list.select("m61_10_10_00", "Add");
    // An edit in the first
    let object = world.object(TILE, "first");
    world.call("map/object/rename", json!({ "objects": [object], "name": "other" }));
    world.call("map/list/pin", json!({ "maps": [TILE], "pinned": true }));
    let chosen = world.call("map/list/chosen", with(of_maps(json!({})), json!({ "row": list.id(TILE) })));
    let maps = chosen["maps"].as_array().unwrap();
    assert_eq!(maps.iter().map(|map| map["name"].as_str().unwrap()).collect::<Vec<_>>(), [TILE, "m61_10_10_00"]);
    assert_eq!((&maps[0]["doc"], &maps[1]["doc"]), (&json!(world.doc(TILE)), &Value::Null));
    assert_eq!((&maps[0]["isPinned"], &maps[1]["isPinned"]), (&json!(true), &json!(false)));
    assert_eq!((&chosen["droppedSteps"], &chosen["pins"]), (&json!(1), &json!(1)));
    assert_eq!(chosen["related"], json!([TILE, "m61_10_10_00"]));
    let adjacent = chosen["adjacent"].as_array().unwrap();
    assert_eq!((&adjacent[0], &adjacent[2]), (&json!([NORTH]), &json!(["m60_45_50_00"])));
    assert_eq!(adjacent[1], json!(["m60_45_51_00"]));
    assert_eq!(world.maps(json!({})).row(TILE)["cells"][3], "1");
    assert_eq!(world.call("map/to-save", Value::Null), json!([TILE]));

    let of = with(of_maps(json!({})), json!({ "row": list.id(DUNGEON) }));
    list.select(DUNGEON, "Replace");
    assert_eq!(world.call("map/list/chosen", of)["adjacent"], Value::Null);
    world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
    world.open(&[DUNGEON]);
    assert_eq!(world.call("map/to-save", Value::Null).as_array().unwrap().len(), 2);
}

// ---- The contents of a map ----

#[test]
fn a_map_is_a_tree_of_categories_and_types() {
    let world = World::elden_ring();
    assert!(world.contents(json!({})).rows.is_empty());
    assert_eq!(world.call("map/contents/info", of_contents(json!({}))), Value::Null);
    world.settings(|settings| settings.MapEditor_MapContentList_Auto_Open_Tree = false);
    world.open(&[TILE]);
    let categories = [
        TILE,
        "  AutoInvadePoint",
        "  Event",
        "  FogVolume",
        "  Light",
        "  MultiPlayerWall",
        "  Navmesh",
        "  Part",
        "  Region",
    ];
    let list = world.contents(json!({}));
    assert_eq!(list.tree(), categories);
    assert_eq!((&list.row("Event")["open"], &list.row("Part")["open"]), (&Value::Null, &json!(false)));
    let fold = |row: &Value, open: bool| {
        world.call("map/contents/fold", with(of_contents(json!({})), json!({ "row": row, "open": open })))
    };
    fold(list.id("Part"), true);
    let list = world.contents(json!({}));
    assert_eq!(list.tree()[7..10], ["  Part", "    Asset", "    Enemy"]);
    fold(list.id("Asset"), true);
    let list = world.contents(json!({}));
    assert_eq!(list.tree()[8..11], ["    Asset", "      AEG001_001_9000", "      AEG001_001_9001"]);
    assert_eq!((&list.row("Asset")["cells"][6], &list.row("Asset")["heading"]), (&json!("2"), &json!(true)));
    fold(&json!(list.id(TILE)), false);
    assert_eq!(world.contents(json!({})).tree(), [TILE]);
    // Without the tree, in the order of the file
    fold(list.id(TILE), true);
    let flat = world.contents(json!({ "flat": true }));
    let objects = ["  c0000_9000", "  AEG001_001_9000", "  AEG001_001_9001", "  first"];
    assert_eq!(flat.tree()[1..], objects);

    world.settings(|settings| settings.MapEditor_MapContentList_Auto_Open_Tree = true);
    fold(list.id("Asset"), false);
    assert_eq!(world.contents(json!({})).rows.len(), 1 + 8 + 3 + 2);
}

#[test]
fn a_search_opens_what_it_finds() {
    let world = World::elden_ring();
    world.settings(|settings| settings.MapEditor_MapContentList_Auto_Open_Tree = false);
    world.open(&[TILE]);
    let list = world.contents(json!({ "text": "9000" }));
    let found = [TILE, "  Part (2)", "    Asset (1)", "      AEG001_001_9000", "    Enemy (1)", "      c0000_9000"];
    assert_eq!(list.tree(), found);
    // What is closed there is closed for this search
    let row = list.id("Asset (1)");
    world.call("map/contents/fold", with(of_contents(json!({ "text": "9000" })), json!({ "row": row, "open": false })));
    assert_eq!(world.contents(json!({ "text": "9000" })).rows.len(), 5);
    assert_eq!(world.contents(json!({ "text": "900" })).rows.len(), 7);
    assert_eq!(world.contents(json!({})).rows.len(), 9);

    let group = |text: &str| {
        let row = world.contents(json!({ "text": text })).rows[1]["id"].clone();
        world.call("map/contents/group", with(of_contents(json!({ "text": text })), json!({ "row": row })))
    };
    let enemy = world.object(TILE, "c0000_9000");
    assert_eq!(group("c0000"), json!({ "objects": [enemy], "deletable": [enemy] }));
    // After an edit it finds others
    world.call("map/object/rename", json!({ "objects": [enemy], "name": "nobody" }));
    assert_eq!(world.contents(json!({ "text": "nobody" })).rows.len(), 4);
    let info = world.call("map/contents/info", of_contents(json!({ "text": "prop:Nothing = 1 + modified" })));
    assert_eq!((&info["problems"], &info["needsVanilla"]), (&json!([{ "NoProperty": "Nothing" }]), &json!(true)));
}

#[test]
fn objects_are_named_as_the_user_wants() {
    let world = World::elden_ring();
    world.open(&[TILE]);
    world.edit(|project| {
        project.parts.get_mut::<MapData>()?.object_names.set(TILE, "first", "The first one");
        Ok(())
    });
    let named = |how: MapObjectNameDisplayType| {
        world.settings(|settings| settings.MapEditor_MapObjectName_DisplayType = how);
        let list = world.contents(json!({ "flat": true }));
        let last = &list.rows.last().unwrap()["cells"];
        [last[0].as_str().unwrap().to_owned(), last[1].as_str().unwrap().to_owned()]
    };
    assert_eq!(named(MapObjectNameDisplayType::Internal), ["first", ""]);
    assert_eq!(named(MapObjectNameDisplayType::Community), ["The first one", ""]);
    assert_eq!(named(MapObjectNameDisplayType::Internal_Community), ["first", "The first one"]);
    assert_eq!(named(MapObjectNameDisplayType::Internal_FMG), ["first", ""]);
    assert_eq!(named(MapObjectNameDisplayType::Internal_Community_FMG), ["first", "The first one"]);
}

#[test]
fn an_object_is_shown_where_it_is_listed() {
    let world = World::elden_ring();
    world.settings(|settings| settings.MapEditor_MapContentList_Auto_Open_Tree = false);
    world.open(&[TILE, DUNGEON]);
    assert_eq!(world.picked().as_deref(), Some(TILE));
    let object = world.object(DUNGEON, "c0000_9000");
    let reveal =
        |object: Value| world.call("map/contents/reveal", with(of_contents(json!({})), json!({ "object": object })));
    // A map that is loaded is selected
    let root = world.call("map/contents/info", of_contents(json!({})))["root"].clone();
    assert_eq!(reveal(Value::Null), root);
    assert_eq!(reveal(json!(object)), json!(object));
    // Its map is shown for that
    assert_eq!(world.picked().as_deref(), Some(DUNGEON));
    let list = world.contents(json!({}));
    assert_eq!(list.tree()[7..10], ["  Part", "    Asset", "    Enemy"]);
    list.select("c0000_9000", "Replace");
    assert_eq!(world.contents(json!({})).selected(), ["c0000_9000"]);
    // Categories are no objects
    list.select("Part", "Add");
    assert_eq!(world.contents(json!({})).selected(), ["c0000_9000"]);
    list.select(DUNGEON, "Add");
    assert_eq!(world.contents(json!({})).selected(), [DUNGEON, "c0000_9000"]);
}

#[test]
fn objects_can_be_hidden_with_all_of_their_type() {
    let world = World::elden_ring();
    world.open(&[TILE]);
    let hidden = || {
        let list = world.contents(json!({ "flat": true }));
        let hidden = list.rows.iter().filter(|row| row["cells"][4] == "1");
        hidden.map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let show = |object: Value, same_type: bool, visible: bool| {
        let args = json!({ "view": 0, "object": object, "sameType": same_type, "visible": visible });
        world.call("map/contents/set-visible", args)
    };
    let asset = world.object(TILE, "AEG001_001_9001");
    show(json!(asset), false, false);
    assert_eq!(hidden(), ["AEG001_001_9001"]);
    assert!(world.read(|project| is_hidden(project, asset)));
    show(json!(asset), true, false);
    assert_eq!(hidden().len(), 2);
    show(Value::Null, false, false);
    assert_eq!(hidden().len(), 4);
    show(Value::Null, false, true);
    assert!(hidden().is_empty());
}

#[test]
fn types_that_can_be_added_say_if_the_map_has_them() {
    let world = World::elden_ring();
    world.open(&[TILE]);
    let info = world.call("map/contents/info", of_contents(json!({})));
    let creatable = info["creatable"].as_array().unwrap();
    let find = |class: &str| creatable.iter().find(|one| one["class"] == class).unwrap()["isThere"].clone();
    assert_eq!((find("Enemy"), find("Player"), find("Treasure")), (json!(true), json!(false), json!(false)));
}

#[test]
fn a_jump_reveals_only_its_own_current_selection() {
    let world = World::elden_ring();
    world.open(&[TILE, DUNGEON]);
    let first = world.object(TILE, "first");
    let other = world.object(DUNGEON, "first");
    let second = world.edit(MapViews::open);
    let jump = || {
        world.edit(|p| navigate(p, &["select", TILE, "first"]));
        let selected = world.call("map/selection", json!({"view": 0}));
        assert_eq!(selected["jump"]["object"], first);
        assert_eq!(world.call("map/selection", json!({"view": second}))["jump"], Value::Null);
        selected["jump"]["request"].as_u64().unwrap()
    };
    let reveal = |request| world.call("map/contents/reveal", of_contents(json!({"object": first, "request": request})));
    let original = jump();
    assert_eq!(reveal(original), first);
    let again = jump();
    assert_ne!(original, again);
    assert_eq!(reveal(original), Value::Null);
    assert_eq!(reveal(again), first);
    world.call("map/select", json!({"view":0, "objects":[other], "mode":"Replace"}));
    assert_eq!(reveal(again), Value::Null);
    assert_eq!(world.call("map/contents/info", of_contents(json!({})))["name"], DUNGEON);
}

#[test]
fn the_page_knows_what_is_selected_and_which_maps_an_edit_changed() {
    let world = World::elden_ring();
    world.open(&[TILE, DUNGEON]);
    let selection = || world.call("map/selection", json!({ "view": 0 }));
    // Only the map
    assert_eq!(selection(), json!({ "objects": [], "hasLights": false, "hasOrder": false }));
    let (first, second) = (world.object(TILE, "first"), world.object(DUNGEON, "first"));
    world.call("map/select", json!({ "view": 0, "objects": [first, second], "mode": "Replace" }));
    assert_eq!(selection(), json!({ "objects": [first, second], "hasLights": false, "hasOrder": true }));

    let maps = || {
        let steps = world.call("map/history/maps", json!({ "view": 0 }));
        steps.as_array().unwrap().iter().map(|step| step["maps"].clone()).collect::<Vec<_>>()
    };
    assert!(maps().is_empty());
    world.call("map/object/delete", json!({ "objects": [first, second], "clearReferences": false }));
    world.call("map/object/rename", json!({ "objects": [world.object(TILE, "c0000_9000")], "name": "other" }));
    assert_eq!(maps(), [json!([DUNGEON, TILE]), json!([TILE])]);
    let steps = world.call("edit/steps", json!({ "editor": "map", "view": 0 }));
    let answer = world.call("map/history/maps", json!({ "view": 0 }));
    assert_eq!(steps["undo"][0]["id"], answer[1]["step"]);
    world.call("edit/undo", json!({ "editor": "map", "view": 0 }));
    assert_eq!(maps().len(), 2);
}

/// Lights are under their files, and the regions of the older games have one type.
#[test]
fn files_and_old_regions_have_their_own_levels() {
    let world = World::new(ProjectType::BB, &[DUNGEON], "Region");
    world.open(&[DUNGEON]);
    let doc = world.doc(DUNGEON);
    let light = |name: &str| {
        let light = sb_assets::Light { name: name.to_owned(), ..Default::default() };
        NewEntity { kind: EntityKind::Light, data: EntityData::object(light), children: Vec::new() }
    };
    world.edit(|project| {
        for (file, lights) in [("m10_0000", vec![light("a"), light("b")]), ("m10_0001", Vec::new())] {
            let data = EntityData::File(file.to_owned());
            let node = NewNode { at_root: false, data, kind: EntityKind::Editor, children: lights };
            let path = VfsPath::new(&format!("/map/{file}.btl"))?;
            MapSession::open_file(project, doc, NewFile { kind: FileKind::BTL, path, node: Some(node) })?;
        }
        Ok(())
    });
    world.settings(|settings| settings.MapEditor_MapContentList_Auto_Open_Tree = true);
    let files = world.call("map/light-files", json!({ "map": doc }));
    let names = files.as_array().unwrap().iter().map(|file| file["name"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(names, ["m10_0000", "m10_0001"]);
    let list = world.contents(json!({}));
    let lights = ["  Light", "    Light m10_0000", "      a", "      b", "    m10_0001"];
    let at = list.tree().iter().position(|row| row == "  Light").unwrap();
    assert_eq!(list.tree()[at..at + 5], lights);
    assert_eq!((&list.row("m10_0001")["open"], &list.row("Light")["cells"][6]), (&Value::Null, &json!("2")));
    assert_eq!(list.tree().last().unwrap(), "    first");
    let found = world.contents(json!({ "text": "name:a", "exact": true }));
    assert_eq!(found.tree()[1..], ["  Light (1)", "    Light m10_0000 (1)", "      a"]);
}

// ---- The project of the browser test ----

/// An enemy that stands on a collision.
fn map_with_references() -> Vec<u8> {
    let mut map = MapFile::read(ProjectType::ER, &map_with(ProjectType::ER, "Other"), &ReadOptions::default()).unwrap();
    add(map.parts_mut(), "Collision", "h000100", &[("ModelName", "h000100")]);
    add(map.parts_mut(), "Enemy", "c1000_9000", &[("ModelName", "c1000"), ("CollisionPartName", "h000100")]);
    map.rebuild_models(DUNGEON);
    map.to_bytes().unwrap()
}

/// It needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/page_project/project/map/mapstudio");
    let plain = map_with(ProjectType::ER, "Other");
    for (map, data) in [(DUNGEON, &map_with_references()), (TILE, &plain), (NORTH, &plain)] {
        let file = folder.join(format!("{map}.msb.dcx"));
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&file, data).unwrap();
        }
        assert!(fs::read(&file).unwrap() == *data, "{map} is old: UPDATE_FIXTURES=1");
    }
}

#[test]
fn property_bindings() {
    sb_contract::bindings::assert_bindings("ed-map/properties", ed_map::properties::register);
}

fn target(ids: &[u32]) -> Value {
    json!({ "source": "map/entity", "view": 0, "objects": ids })
}

fn property_args(ids: &[u32], path: &str, text: &[&str]) -> Value {
    json!({ "target": target(ids), "history": { "editor": "map", "view": 0 },
        "edit": { "kind": "Set", "path": path, "text": text } })
}

#[test]
fn rename_preview_counts_the_references_in_each_selected_map() {
    let world = World::elden_ring();
    for map in [DUNGEON, TILE] {
        fs::write(world.folder.join(format!("project/map/mapstudio/{map}.msb.dcx")), map_with_references()).unwrap();
    }
    world.open(&[DUNGEON, TILE]);
    let select = |ids: &[u32]| {
        world.call("map/select", json!({"view": 0, "mode": "Replace", "objects": ids}));
        world.call("map/properties/info", json!({"view": 0}))["rename"].clone()
    };
    let collision = world.object(DUNGEON, "h000100");
    let other = world.object(TILE, "h000100");
    let enemy = world.object(DUNGEON, "c1000_9000");
    let one = select(&[collision]);
    assert_eq!(one["references"], 1);
    assert_eq!(one["referrers"], 1);
    let tip = one["named"][0].as_str().unwrap();
    assert!(tip.contains("c1000_9000") && tip.contains("CollisionPartName") && tip.contains("h000100"), "{tip}");
    let both = select(&[collision, other]);
    assert_eq!(both["references"], 2);
    assert_eq!(both["referrers"], 2);
    // A cached preview must follow edits and undo even when the selected IDs do not change.
    world.call("map/object/rename", json!({"objects": [collision], "name": "h000200"}));
    assert_eq!(select(&[collision, other])["references"], 1);
    world.call("edit/undo", json!({"editor": "map", "view": 0}));
    assert_eq!(select(&[collision, other]), both);
    assert_eq!(select(&[enemy])["references"], 0);
    let mixed = select(&[enemy, collision]);
    assert_eq!(mixed["references"], 1);
    assert_eq!(mixed["hasModels"], true);
}

#[test]
fn property_grid_filters_rejects_mixed_types_and_edits_same_type_as_one_step() {
    let world = World::elden_ring();
    world.open(&[DUNGEON]);
    let asset = world.object(DUNGEON, "AEG001_001_9000");
    let other = world.object(DUNGEON, "AEG001_001_9001");
    let enemy = world.object(DUNGEON, "c0000_9000");
    let select = |ids: &[u32]| world.call("map/select", json!({"view": 0, "mode": "Replace", "objects": ids}));
    let info = || world.call("map/properties/info", json!({"view":0}));
    let grid = |ids: &[u32]| world.call("props/rows", json!({"target":target(ids), "open":[]}));
    let rows = |ids: &[u32]| grid(ids)["rows"].as_array().unwrap().clone();
    let search = |text: &str| world.call("map/properties/search", json!({"view":0,"text":text,"exact":true}));
    select(&[asset, enemy]);
    assert_eq!(info()["mixed"], true);
    assert!(info()["rename"].is_object());
    assert!(world.try_call("props/edit", property_args(&[asset, enemy], "Position", &["1", "2", "3"])).is_err());
    select(&[enemy]);
    let fields = rows(&[enemy]);
    assert!(!fields.iter().any(|r| r["path"] == "Name"));
    assert!(fields.iter().any(|r| r["path"] == "Scale" && r["readOnly"] == true));
    assert!(world.try_call("props/edit", property_args(&[enemy], "Scale", &["2", "3", "4"])).is_err());
    assert!(world.try_call("props/edit", property_args(&[enemy], "Scale.X", &["2"])).is_err());
    assert!(world.try_call("props/edit", property_args(&[asset], "Name", &["c0000_9000"])).is_err());
    select(&[asset, other]);
    assert_eq!(info()["mixed"], false);
    assert_eq!(info()["docs"], json!([world.doc(DUNGEON)]));
    search("Position");
    assert_eq!(rows(&[asset, other]).len(), 1);
    let before = rows(&[asset, other])[0]["cells"][0].clone();
    world.call("props/edit", property_args(&[asset], "Position", &["1", "2", "3"]));
    assert_eq!(rows(&[asset, other])[0]["cells"][0]["mixed"], true);
    world.call("props/edit", property_args(&[asset, other], "Position", &["4", "5", "6"]));
    assert_eq!(rows(&[asset, other])[0]["cells"][0]["mixed"], false);
    assert_eq!(rows(&[other])[0]["cells"][0]["text"], json!(["4", "5", "6"]));
    world.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(rows(&[asset, other])[0]["cells"][0]["mixed"], true);
    world.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(rows(&[asset, other])[0]["cells"][0], before);
    search("val:AEG001_001");
    assert_eq!(rows(&[asset])[0]["path"], "ModelName");
    search("");
    assert!(rows(&[asset]).len() > 1);
}

#[test]
fn property_summary_changes_shape_with_undo_and_persists_a_community_name() {
    let world = World::elden_ring();
    world.open(&[DUNGEON]);
    let first = world.object(DUNGEON, "first");
    world.call("map/select", json!({"view": 0, "mode": "Replace", "objects": [first]}));
    let info = || world.call("map/properties/info", json!({"view":0}));
    let before = info()["shape"].clone();
    assert_eq!(before, "Point");
    let shape = |name: &str| json!({"object":first, "shape":name});
    assert!(world.try_call("map/properties/shape", shape("Unknown")).is_err());
    world.call("map/properties/shape", shape("Box"));
    assert_eq!(info()["shape"], "Box");
    world.call("props/edit", property_args(&[first], "Shape.Width", &["6.25"]));
    world.call("map/properties/shape", shape("Sphere"));
    world.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(info()["shape"], "Box");
    let fields = world.call("props/rows", json!({"target":target(&[first]), "open":[]}));
    let width = fields["rows"].as_array().unwrap().iter().find(|r| r["path"] == "Shape.Width").unwrap();
    assert_eq!(width["cells"][0]["text"][0], "6.25");
    world.call("map/properties/community-name", json!({"object":first,"name":"The chapel"}));
    assert_eq!(info()["community"], "The chapel");
    world.read(|p| {
        let model = p.parts.get::<ProjectModel>().unwrap();
        let (data, _) = MapData::load(ProjectType::ER, &model.files, &sb_project::vfs::english());
        assert_eq!(data.object_names.get(DUNGEON, "first"), Some("The chapel"));
    });
}

#[test]
fn property_grid_offers_only_shapes_the_format_can_save() {
    let world = World::new(ProjectType::BB, &[DUNGEON], "Region");
    world.open(&[DUNGEON]);
    let first = world.object(DUNGEON, "first");
    world.call("map/select", json!({"view": 0, "mode": "Replace", "objects": [first]}));
    let info = world.call("map/properties/info", json!({"view":0}));
    assert_eq!(info["shapes"], json!(["Point", "Circle", "Sphere", "Cylinder", "Rectangle", "Box"]));
    assert!(world.try_call("map/properties/shape", json!({"object":first,"shape":"Composite"})).is_err());
}

#[test]
fn data_bindings() {
    sb_contract::assert_bindings("ed-map/data", ed_map::data::register);
}

#[test]
fn data_table_columns_sort_filter_and_multi_edit_use_the_live_entries() {
    let world = World::elden_ring();
    world.open(&[DUNGEON]);
    let map = world.doc(DUNGEON);
    let one = world.object(DUNGEON, "AEG001_001_9000");
    let two = world.object(DUNGEON, "AEG001_001_9001");
    let enemy = world.object(DUNGEON, "c0000_9000");
    let table = |patch: Value| {
        let mut args = json!({"view":0,"map":map,"class":{"kind":"Part","name":"Asset"},
            "text":"","exact":false,"changed":false,"issues":false,"sort":"","descending":false,"start":0,"count":50,"follow":null});
        args.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        world.call("map/data/table", args)
    };
    let info = world.call("map/data/info", json!({"view":0}));
    assert_eq!(info["name"], DUNGEON);
    let parts = info["groups"].as_array().unwrap().iter().find(|g| g["kind"] == "Part").unwrap();
    assert_eq!(parts["count"], 3);
    let data = table(json!({}));
    assert_eq!(data["total"], 2);
    assert_eq!(data["key"], "SoulsFormats.MSBE+Part+Asset");
    assert_eq!(data["columns"][0], "ModelName");
    assert_eq!(data["rows"][0]["object"], one);
    let key = data["key"].as_str().unwrap().to_owned();
    world.settings(|s| {
        s.MapDataEditor_EntryView_Columns.insert(key, vec!["EntityID".into(), "Position".into()]);
    });
    let args =
        |objects: &[u32], path: &str, text: &str| json!({"view":0,"map":map,"objects":objects,"path":path,"text":text});
    world.call("map/data/set", args(&[one], "EntityID", "100"));
    world.call("map/data/set", args(&[two], "EntityID", "20"));
    let sorted = table(json!({"sort":"EntityID","count":1}));
    assert_eq!(sorted["rows"][0]["object"], two);
    assert_eq!(sorted["rows"][0]["index"], 1);
    assert_eq!(sorted["rows"][0]["cells"][0]["value"], "20");
    assert_eq!(sorted["custom"], true);
    assert_eq!(table(json!({"text":"100","exact":true}))["total"], 1);
    assert_eq!(table(json!({"count":1,"follow":two}))["start"], 1);
    assert!(world.try_call("map/data/set", args(&[one, enemy], "EntityID", "200")).is_err());
    assert!(world.try_call("map/data/set", args(&[one], "EntityID", "999999999999")).is_err());
    assert!(world.try_call("map/data/set", args(&[one], "Name", "duplicate")).is_err());
    world.call("map/data/set", args(&[one, two], "EntityID", "300"));
    assert_eq!(table(json!({"issues":true}))["total"], 2);
    let overview = world.call("map/data/overview", json!({"map":map,"view":0}));
    assert_eq!(overview["uniqueIds"], 1);
    assert_eq!(overview["minimum"], "300");
    assert_eq!(overview["issues"].as_array().unwrap().iter().filter(|p| p["kind"] == "DuplicateEntityID").count(), 2);
    world.call("edit/undo", json!({"editor":"map","view":0}));
    let restored = table(json!({"sort":"EntityID"}));
    assert_eq!(restored["rows"][0]["cells"][0]["value"], "20");
    assert_eq!(restored["rows"][1]["cells"][0]["value"], "100");
}
