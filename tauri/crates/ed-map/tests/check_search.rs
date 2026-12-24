//! `tests/fixtures/check_search` is made by `parity-app/Generators/MapCheckSearch.cs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_map::check_search::*;
use ed_map::session::*;
use ed_param::bank::{Bank, ParamBanks};
use sb_containers::{dcx, ReadOptions};
use sb_contract::*;
use sb_edit::Edit;
use sb_fields::{FieldPath, Value};
use sb_io::Vector3;
use sb_maps::read::{MapFile, MapInfo};
use sb_params::{Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

const CASES: [&str; 13] =
    ["des", "ds1r", "ds2s", "bb", "ds3", "sdt", "er", "er_connects", "nr", "nr_session", "nr_fixed", "ac6", "db_nt"];
const KNOWN_MAPS: [&str; 6] =
    ["m10_00_00_00", "m12_10_00_00", "m60_30_38_00", "m60_31_38_00", "m60_40_40_00", "m60_44_38_00"];
/// Where the game has the map, whatever its real folder is.
const MAP_FILE: &str = "/map/mapstudio/checked.msb.dcx";

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/check-search", ed_map::check_search::register);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    file: String,
    map: String,
    edits: Vec<Change>,
    issues: Vec<String>,
    statuses: BTreeMap<usize, String>,
    differences: BTreeMap<usize, Vec<String>>,
    removed: Vec<String>,
    searches: Vec<Search>,
}

impl Case {
    /// Such an object can have the name of one of another type in the game. The C# then only compares what the base class
    /// of both has, and here everything counts that both have by name.
    fn is_renamed(&self, object: usize) -> bool {
        self.edits.iter().any(|edit| edit.object == object && edit.path.as_deref() == Some("Name"))
    }
}

/// Of an object by its place in the unchanged map. Without a path it is removed.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Change {
    object: usize,
    path: Option<String>,
    value: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Search {
    text: String,
    exact: bool,
    found: Vec<usize>,
    problems: Vec<String>,
}

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = crates().join(format!("ed-map/tests/fixtures/check_search/{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn game(name: &str) -> ProjectType {
    (0..100).filter_map(ProjectType::from_number).find(|game| format!("{game:?}") == name).unwrap()
}

/// Rows of which the one with the ID 101 has no slot. The other params are asked for their IDs only.
fn param() -> Param {
    let defs = crates().join("../../src/Smithbox.Data/Assets/PARAM/NR/Defs/RandomAppearParam.xml");
    let def = ParamDef::from_xml(&fs::read(defs).unwrap(), true).unwrap();
    let mut param = Param::from_paramdef(Arc::new(def), false, u64::MAX).unwrap();
    for (index, id) in [0, 1, 2, 1000, 1001, 61001, 100, 101, 102].into_iter().enumerate() {
        param.add_row(param.new_row(id, None)).unwrap();
        let slot = *param.column("slot3").unwrap();
        let value = slot.parse_value(if id == 101 { "0" } else { "1" }).unwrap();
        param.set_value(index, &slot, &value).unwrap();
    }
    param
}

/// A project with one map open, which the game has as well.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    map: DocId,
    /// As the map was opened.
    objects: Vec<u32>,
}

impl World {
    fn new(game: ProjectType, name: &str, file: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = format!("ed-map-check-search-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(folder);
        let data = fs::read(crates().join(file)).unwrap();
        fs::create_dir_all(folder.join("project")).unwrap();
        fs::create_dir_all(folder.join("game/map/mapstudio")).unwrap();
        fs::write(folder.join("game").join(MAP_FILE.trim_start_matches('/')), &data).unwrap();
        for map in KNOWN_MAPS.iter().filter(|_| game == ProjectType::ER) {
            fs::write(folder.join(format!("game/map/mapstudio/{map}.msb.dcx")), "").unwrap();
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_map::register(&mut registry);
        let host = Host::new(shared, registry);
        let mut banks = ParamBanks::default();
        let params =
            ["NpcThinkParam", "NpcParam", "CharaInitParam", "MapMimicryEstablishmentParam", "RandomAppearParam"];
        banks.primary = Bank::of_params(params.map(|name| (name.to_owned(), param())));
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            project.parts.insert(banks);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        host.shared.editor("map").unwrap().clone().load(&TaskContext::detached(&host, Some(id))).unwrap();
        let bytes = dcx::decompress(&data).map_or(data, |(bytes, _)| bytes);
        let file = MapFile::read(game, &bytes, &ReadOptions::default()).unwrap();
        let info = MapInfo { name: name.to_owned(), alias: String::new(), path: VfsPath::new(MAP_FILE).unwrap() };
        let open = |project: &mut Project| MapSession::open(project, info, 0, file, Node::default());
        let map = host.edit_project(id, open).unwrap();
        let mut world = Self { host, id, folder, map, objects: Vec::new() };
        world.objects = world.map(|_, map| map.objects().to_vec());
        world
    }

    fn of(case: &Case) -> Self {
        let world = Self::new(game(&case.game), &case.map, &case.file);
        world.change(&case.edits);
        world
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn map<R>(&self, read: impl FnOnce(&Project, &OpenMap) -> R) -> R {
        let read = |project: &Project| Ok(read(project, project.parts.get::<MapSession>()?.map(self.map)?));
        self.host.read_project(self.id, read).unwrap()
    }

    fn change(&self, changes: &[Change]) {
        self.edit(|project| {
            let mut edit = project.parts.get_mut::<MapSession>()?.edit(self.map)?;
            for change in changes {
                let object = self.objects[change.object];
                let Some(path) = &change.path else {
                    edit.remove(&[object])?;
                    continue;
                };
                let path: FieldPath = path.parse()?;
                let value = parsed(&path.get(edit.map().fields(object).unwrap())?, change.value.as_deref().unwrap());
                edit.set(object, &path, value)?;
            }
            Ok(())
        });
    }

    fn call(&self, name: &str, args: serde_json::Value) -> Result<serde_json::Value> {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        if kind == CommandKind::Task {
            let Answer::Json(id) = answer else { panic!() };
            answer = self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap())?;
        }
        let Answer::Json(answer) = answer else { panic!() };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// The place of an object in the unchanged map.
    fn at(&self, object: u32) -> usize {
        self.objects.iter().position(|known| *known == object).unwrap()
    }

    fn read_vanilla(&self) {
        assert_eq!(self.call("map/vanilla/read", json!({ "map": self.map })).unwrap(), json!(true));
    }

    fn statuses(&self) -> BTreeMap<usize, String> {
        let status = |project: &Project, map: &OpenMap, id: u32| format!("{:?}", vanilla_status(project, map, id));
        self.map(|project, map| map.objects().iter().map(|id| (self.at(*id), status(project, map, *id))).collect())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn parsed(old: &Value, text: &str) -> Value {
    match old {
        Value::Bool(_) => Value::Bool(text == "True"),
        Value::F32(_) => Value::F32(text.parse().unwrap()),
        Value::Vector3(_) => {
            let parts: Vec<f32> = text.split(',').map(|part| part.parse().unwrap()).collect();
            Value::Vector3(Vector3::new(parts[0], parts[1], parts[2]))
        }
        Value::String(_) | Value::Null => Value::String(text.to_owned()),
        _ => Value::I64(text.parse().unwrap()),
    }
}

// ---- Against the C# ----

#[test]
fn problems_are_those_of_the_csharp() {
    let mut kinds = BTreeMap::<String, usize>::new();
    for name in CASES {
        let case: Case = fixture(name);
        let world = World::of(&case);
        let problems = world.map(|project, _| check_maps(project, None).unwrap());
        // The C# overlooks references inside of shapes, and those to an event of a type that a save doesn't look in
        let is_left_out = |problem: &Problem| {
            let is_inside = |path: &String| path.contains('.') || path == "PatrolInfoName";
            problem.kind == ProblemKind::BrokenReference && problem.path.as_ref().is_some_and(is_inside)
        };
        let line = |problem: &Problem| {
            format!("{} {:?} {:?} {}", world.at(problem.object), problem.kind, problem.severity, problem.message)
        };
        let found: Vec<_> = problems.iter().filter(|problem| !is_left_out(problem)).map(line).collect();
        assert_eq!(found, case.issues, "{name}");
        for problem in problems {
            *kinds.entry(format!("{:?}", problem.kind)).or_default() += 1;
        }
    }
    println!("{kinds:?}");
    assert!(kinds.len() == 6 && kinds.values().all(|count| *count > 2), "{kinds:?}");
}

#[test]
fn objects_compare_with_the_game_as_in_the_csharp() {
    for name in CASES {
        let case: Case = fixture(name);
        let world = World::of(&case);
        assert!(world.statuses().values().all(|status| status == "None"), "{name}");
        world.read_vanilla();
        let mut statuses = world.statuses();
        statuses.retain(|at, _| !case.is_renamed(*at));
        let expected = case.statuses.iter().filter(|(at, _)| !case.is_renamed(**at));
        assert_eq!(statuses, expected.map(|(at, status)| (*at, status.clone())).collect(), "{name}");
        for (at, expected) in &case.differences {
            let found = world.call("map/vanilla/compare", json!({ "object": world.objects[*at] })).unwrap();
            assert_eq!(found["status"], json!("Modified"));
            let text = |field: &serde_json::Value| {
                let text = |name: &str| field[name].as_str().unwrap().to_owned();
                let can_revert = if field["canRevert"] == json!(true) { "True" } else { "False" };
                format!("{}|{}|{}|{can_revert}", text("path"), text("current"), text("vanilla"))
            };
            let mut found: Vec<_> = found["fields"].as_array().unwrap().iter().map(text).collect();
            // .NET writes a color as `Color [A=4, R=1, G=2, B=3]`
            let mut expected: Vec<_> = expected.iter().map(|line| plain_colors(line)).collect();
            // Reflection gives the fields of a class before those of what it is based on
            found.sort();
            expected.sort();
            found.retain(|line| expected.contains(line) || !case.is_renamed(*at));
            assert_eq!(found, expected, "{name} {at}");
        }
        let removed = world.call("map/vanilla/removed", json!({ "map": world.map })).unwrap();
        let text = |removed: &serde_json::Value| {
            format!("{} {}", removed["typeName"].as_str().unwrap(), removed["name"].as_str().unwrap())
        };
        assert_eq!(removed.as_array().unwrap().iter().map(text).collect::<Vec<_>>(), case.removed, "{name}");
    }
}

/// Colors as `1, 2, 3, 4`.
fn plain_colors(line: &str) -> String {
    let mut parts = line.split("Color [A=");
    let mut plain = parts.next().unwrap().to_owned();
    for part in parts {
        let (color, rest) = part.split_once(']').unwrap();
        let (alpha, others) = color.split_once(", R=").unwrap();
        plain += &format!("{}, {alpha}{rest}", others.replace("G=", "").replace("B=", ""));
    }
    plain
}

/// The first line of the text that the C# has.
fn described(problem: &SearchProblem) -> String {
    match problem {
        SearchProblem::Incomplete(term) => format!("\"{term}\" isn't a complete property command."),
        SearchProblem::NoProperty(name) => format!("No object in this map has a property named \"{name}\"."),
        SearchProblem::NotANumber { value, comparator } => {
            format!("\"{value}\" isn't a number, so {comparator} can't compare with it.")
        }
    }
}

#[test]
fn searches_find_what_the_csharp_finds() {
    let mut count = 0;
    for name in CASES {
        let case: Case = fixture(name);
        let world = World::of(&case);
        world.read_vanilla();
        // The C# was run without aliases
        for expected in &case.searches {
            let search = MapSearch::new(&expected.text, expected.exact);
            let (found, problems) =
                world.map(|project, map| (search.find(project, map), search.problems(project, map)));
            let is_status = search.needs_vanilla();
            let is_same = |at: &usize| !(is_status && case.is_renamed(*at));
            let found: Vec<_> = found.into_iter().map(|object| world.at(object)).filter(is_same).collect();
            let expected_objects: Vec<_> = expected.found.iter().copied().filter(is_same).collect();
            assert_eq!(found, expected_objects, "{name} {:?} {}", expected.text, expected.exact);
            assert_eq!(
                problems.iter().map(described).collect::<Vec<_>>(),
                expected.problems,
                "{name} {}",
                expected.text
            );
            count += usize::from(!found.is_empty() && found.len() < case.statuses.len());
        }
    }
    assert!(count > 300, "{count}");
}

#[test]
fn numbers_are_shown_as_in_the_csharp() {
    for line in fixture::<Vec<String>>("texts") {
        let (bits, expected) = line.split_once('=').unwrap();
        assert_eq!(short_text(&Value::F32(f32::from_bits(bits.parse().unwrap()))), expected, "{bits}");
    }
}

// ---- Steps ----

#[test]
fn everything_can_be_as_in_the_game_again() {
    for name in ["ds1r", "ds3", "er", "nr", "ac6"] {
        let case: Case = fixture(name);
        let world = World::of(&case);
        world.read_vanilla();
        let before = world.map(|_, map| format!("{:?}", map.state()));
        let one = *case.differences.keys().next().unwrap();
        let compared = world.call("map/vanilla/compare", json!({ "object": world.objects[one] })).unwrap();
        let paths: Vec<_> = compared["fields"].as_array().unwrap().iter().map(|field| field["path"].clone()).collect();
        let first = json!({ "objects": [world.objects[one]], "paths": [paths[0]] });
        world.call("map/vanilla/revert", first).unwrap();
        let count = world.map(|project, _| vanilla_differences(project, world.objects[one]).unwrap().len());
        assert_eq!(count, paths.len() - 1, "{name}");
        world.edit(|project| project.undo(history(0)));

        let objects = world.map(|_, map| map.objects().to_vec());
        world.call("map/vanilla/revert", json!({ "objects": objects, "paths": null })).unwrap();
        let left: Vec<_> = objects
            .iter()
            .map(|id| (id, world.map(|project, _| vanilla_differences(project, *id).unwrap())))
            .filter(|(_, left)| !left.is_empty())
            .collect();
        assert!(left.is_empty(), "{name} {left:?}");
        assert!(world.statuses().values().all(|status| status != "Modified"), "{name}");
        let again = world.call("map/vanilla/revert", json!({ "objects": objects, "paths": null })).unwrap();
        assert_eq!(again, json!(null));
        world.edit(|project| project.undo(history(0)));
        assert_eq!(world.map(|_, map| format!("{:?}", map.state())), before, "{name}");

        let places = world.map(|project, _| removed_entries(project, world.map).unwrap());
        let places: Vec<_> = places.into_iter().map(|(place, _)| place).collect();
        assert!(!places.is_empty());
        world.call("map/vanilla/restore", json!({ "map": world.map, "places": places })).unwrap();
        assert!(world.map(|project, _| removed_entries(project, world.map).unwrap().is_empty()), "{name}");
        // They are the game's own, and changing one changes nothing of the game's map
        let new = world.map(|_, map| *map.objects().iter().find(|id| !world.objects.contains(id)).unwrap());
        assert_eq!(world.map(|project, map| vanilla_status(project, map, new)), VanillaStatus::Unchanged);
        world.edit(|project| {
            let id = sb_maps::read::EntityIdField::of(
                &project.parts.get::<MapSession>()?.map(world.map)?.fields(new).unwrap().object_type(),
            );
            let path = id.map_or("Name".parse()?, |id| id.path().clone());
            let mut edit = project.parts.get_mut::<MapSession>()?.edit(world.map)?;
            edit.set(new, &path, if id.is_some() { Value::I64(77) } else { "x".into() }).map(drop)
        });
        assert_ne!(world.map(|project, map| vanilla_status(project, map, new)), VanillaStatus::Unchanged, "{name}");
        world.call("map/vanilla/restore", json!({ "map": world.map, "places": places })).unwrap_err();
    }
}

#[test]
fn a_map_that_the_game_lacks_is_compared_with_nothing() {
    let case: Case = fixture("er");
    let world = World::of(&case);
    let search = json!({ "map": world.map, "text": "modified", "exact": false });
    let found = world.call("map/search", search.clone()).unwrap();
    assert_eq!((&found["needsVanilla"], &found["objects"]), (&json!(true), &json!([])));
    fs::remove_file(world.folder.join("game").join(MAP_FILE.trim_start_matches('/'))).unwrap();
    assert_eq!(world.call("map/vanilla/read", json!({ "map": world.map })).unwrap(), json!(false));
    assert_eq!(world.call("map/search", search).unwrap()["needsVanilla"], json!(false));
    let statuses = world.statuses();
    assert!(statuses.values().any(|status| status == "NoVanilla"));
    assert!(!statuses.values().any(|status| status == "Added" || status == "Modified"));
}

#[test]
fn lists_can_be_searched_and_show_what_changed() {
    let case: Case = fixture("nr_session");
    let world = World::of(&case);
    world.read_vanilla();
    let args = json!({ "map": world.map, "search": { "text": "modified + type:Enemy" } });
    let list = world.call("list/open", json!({ "source": "map/entities", "args": args })).unwrap();
    let window = json!({ "list": list["list"], "first": 0, "count": 1000 });
    let window = world.call("list/window", window).unwrap();
    let rows = window["rows"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() < world.objects.len());
    let is_found = |row: &serde_json::Value| {
        row["vanilla"] == json!("Modified") && row["cells"][2].as_str().unwrap().contains("Enemy")
    };
    assert!(rows.iter().all(is_found), "{rows:?}");
}

#[test]
fn settings_say_what_stops_a_save() {
    let case: Case = fixture("nr_session");
    let world = World::of(&case);
    let checked = world.call("map/check", json!({ "maps": [case.map] })).unwrap();
    let has_error = checked["problems"].as_array().unwrap().iter().any(|problem| problem["severity"] == json!("Error"));
    assert_eq!(checked["stopsSave"], json!(has_error));
    let warning = Problem {
        map: case.map.clone(),
        object: 1,
        kind: ProblemKind::DuplicateName,
        severity: Severity::Warning,
        path: None,
        message: String::new(),
    };
    let stops = |problems: &[Problem]| world.map(|project, _| stops_save(project, problems));
    assert!(!stops(std::slice::from_ref(&warning)));
    world.host.shared.update(|settings: &mut Settings| {
        settings.map_editor.MapEditor_SaveCheck_Stop_On_Warnings = true;
    });
    assert_eq!((stops(&[warning]), stops(&[])), (true, false));
    assert_eq!(world.call("map/check", json!({ "maps": ["m99_00_00_00"] })).unwrap()["problems"], json!([]));
}
