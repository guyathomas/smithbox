//! `tests/fixtures/placement_rules` is made by `parity-app/Generators/MapPlacementRules.cs`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_map::placement_rules::connects::{self, Bounds, Targets};
use ed_map::placement_rules::variations::{self, Appearance, RandomAppear};
use ed_map::placement_rules::*;
use ed_map::session::*;
use ed_param::bank::{Bank, ParamBanks};
use sb_containers::{dcx, ReadOptions};
use sb_contract::*;
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::Vector3;
use sb_maps::read::MapFile;
use sb_msb::er::parts::{Part, PartData};
use sb_params::{Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

const SMALL: &str = "m32_10_00_00";
const TILE: &str = "m60_11_09_02";

#[path = "placement_rules/properties.rs"]
mod properties;

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/placement-rules", ed_map::placement_rules::register);
}

// ---- Files ----

fn file(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/placement_rules");
    fs::read(folder.join(name)).unwrap()
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&file(&format!("{name}.json"))).unwrap()
}

fn msb(name: &str) -> Vec<u8> {
    dcx::decompress(&file(&format!("{name}.msb.dcx"))).unwrap().0
}

/// A row with the values that aren't 0.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    id: i32,
    name: Option<String>,
    values: HashMap<String, f64>,
}

fn param(game: ProjectType, name: &str, rows: &[Row]) -> Param {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/PARAM");
    let xml = fs::read(assets.join(format!("{game:?}/Defs/{name}.xml"))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, u64::MAX).unwrap();
    for (index, row) in rows.iter().enumerate() {
        param.add_row(param.new_row(row.id, row.name.clone())).unwrap();
        for column in param.columns().to_vec() {
            let name = param.field(&column).unwrap().internal_name.clone();
            let number = row.values.get(&name).copied().unwrap_or_default();
            if column.is_byte_array() {
                continue;
            }
            let is_float = matches!(param.value(index, &column).unwrap(), sb_params::Value::F32(_));
            let text = if is_float { format!("{}", number as f32) } else { format!("{}", number as i64) };
            let value = column.parse_value(&text).unwrap();
            param.set_value(index, &column, &value).unwrap();
        }
    }
    param
}

// ---- A project ----

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// A project with these maps and params, and the Map Editor loaded.
    fn new(game: ProjectType, maps: &[(&str, &[u8])], params: &[(&str, &[Row])]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        sb_core::app_host::log::init();
        let name = format!("ed-map-placement-rules-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::create_dir_all(folder.join("project/map/mapstudio")).unwrap();
        for (name, data) in maps {
            fs::write(folder.join(format!("project/map/mapstudio/{name}.msb.dcx")), data).unwrap();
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
        sb_edit::register(&mut registry);
        registry.module("ed-map/session", ed_map::session::register);
        registry.module("ed-map/placement-rules", ed_map::placement_rules::register);
        registry.module("ed-map/properties", ed_map::properties::register);
        let host = Host::new(shared, registry);
        let mut banks = ParamBanks::default();
        banks.primary =
            Bank::of_params(params.iter().map(|(name, rows)| ((*name).to_owned(), param(game, name, rows))));
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            project.parts.insert(banks);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        world.host.shared.editor("map").unwrap().clone().load(&world.cx()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> Result<R>) -> R {
        self.host.read_project(self.id, read).unwrap()
    }

    /// Calls a command as the page does, and waits for a task.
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

    /// Waits until nothing is loading any more.
    fn finish_loads(&self) {
        while let Some(task) = self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file")
        {
            let _ = self.host.shared.tasks().wait(task.id);
        }
    }

    fn open(&self, map: &str) {
        self.call("map/load", json!({ "view": 0, "map": map, "select": false, "atOnce": false })).unwrap();
        self.finish_loads();
    }

    fn close_all(&self) {
        self.call("map/unload-all", json!({ "view": 0, "answer": "Discard" })).unwrap();
    }

    fn map<R>(&self, map: &str, read: impl FnOnce(&OpenMap) -> R) -> R {
        self.read(|project| Ok(read(project.parts.get::<MapSession>()?.find(map).unwrap())))
    }

    fn object(&self, map: &str, name: &str) -> u32 {
        self.map(map, |map| map.objects().iter().copied().find(|id| map.name_of(*id) == name).unwrap())
    }

    /// The place of a whole map.
    fn place(&self, map: &str) -> Place {
        self.map(map, |map| {
            let [position, rotation, scale] =
                ["Position", "Rotation", "Scale"].map(|field| match map.value(map.root(), field).unwrap() {
                    Value::Vector3(vector) => [vector.x, vector.y, vector.z],
                    _ => panic!(),
                });
            Place { position, rotation, scale }
        })
    }

    fn set_place(&self, map: &str, place: &Place) {
        let vector = |[x, y, z]: [f32; 3]| Vector3::new(x, y, z);
        let node = Node {
            name: String::new(),
            position: vector(place.position),
            rotation: vector(place.rotation),
            scale: vector(place.scale),
        };
        let id = self.map(map, OpenMap::id);
        self.edit(|project| project.parts.get_mut::<MapSession>()?.place(id, node));
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Place {
    position: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
}

impl Place {
    /// The same, but for the last bits where the C runtime has other angles than that of the fixtures.
    fn is_as(&self, other: &Self) -> bool {
        let numbers = |place: &Self| [place.position, place.rotation, place.scale].concat();
        let is_near = |(a, b): (f32, f32)| (a - b).abs() <= 1e-6 * b.abs().max(1.0);
        self == other || (cfg!(target_os = "macos") && numbers(self).into_iter().zip(numbers(other)).all(is_near))
    }
}

fn empty(game: ProjectType) -> Vec<u8> {
    MapFile::new(game).unwrap().to_bytes().unwrap()
}

fn logged(text: &str) -> usize {
    sb_core::app_host::log::lines(0).iter().filter(|line| line.text.contains(text)).count()
}

// ---- The world ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WorldCases {
    game: String,
    maps: Vec<String>,
    rows: Vec<Row>,
    cases: Vec<WorldCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WorldCase {
    map: String,
    others: Vec<OtherMap>,
    place: Option<Place>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OtherMap {
    map: String,
    root: Place,
}

#[test]
fn maps_are_where_they_are_in_the_csharp() {
    for cases in fixture::<Vec<WorldCases>>("world") {
        let game = if cases.game == "ER" { ProjectType::ER } else { ProjectType::NR };
        let map = empty(game);
        // The project lists its maps by name, and the C# in the order of the fixture: it matters for equal distances
        let maps: Vec<_> = cases.maps.iter().map(|name| (name.as_str(), map.as_slice())).collect();
        let world = World::new(game, &maps, &[("WorldMapLegacyConvParam", &cases.rows)]);
        let mut placed = 0;
        for case in &cases.cases {
            for other in &case.others {
                world.open(&other.map);
                world.set_place(&other.map, &other.root);
            }
            world.open(&case.map);
            let context = format!(
                "{} {} beside {:?}",
                cases.game,
                case.map,
                case.others.iter().map(|o| &o.map).collect::<Vec<_>>()
            );
            let default = Place { position: [0.0; 3], rotation: [0.0; 3], scale: [1.0; 3] };
            let (place, expected) = (world.place(&case.map), case.place.clone().unwrap_or(default));
            assert!(place.is_as(&expected), "{context}: {place:?} and not {expected:?}");
            placed += usize::from(case.place.is_some());
            assert!(world.read(|project| Ok(project.documents().unsaved("map").next().is_none())));
            world.close_all();
        }
        assert!(placed > 80, "{placed}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RelatedCases {
    maps: Vec<String>,
    related: BTreeMap<String, String>,
}

#[test]
fn tiles_know_those_they_cover() {
    let cases: RelatedCases = fixture("related");
    let map = empty(ProjectType::ER);
    let maps: Vec<_> = cases.maps.iter().map(|name| (name.as_str(), map.as_slice())).collect();
    let world = World::new(ProjectType::ER, &maps, &[]);
    let mut count = 0;
    for (map, expected) in &cases.related {
        let related = world.read(|project| related_maps(project, map));
        let text: Vec<_> = related.iter().map(|other| format!("{}:{:?}", other.map, other.relation)).collect();
        assert_eq!(text.join(" "), *expected, "{map}");
        count += related.len();
    }
    assert!(count > 100, "{count}");

    let (map, related) = cases.related.iter().max_by_key(|(_, related)| related.len()).unwrap();
    let related: Vec<_> = related.split(' ').map(|text| text.split_once(':').unwrap().0).collect();
    world.open(related[0]);
    world.call("map/load-related", json!({ "view": 0, "map": map })).unwrap();
    world.finish_loads();
    let mut open = world.read(|project| {
        Ok(project.parts.get::<MapSession>()?.maps().iter().map(|map| map.name().to_owned()).collect::<Vec<_>>())
    });
    open.sort();
    assert_eq!(open, related);
}

// ---- Connect collisions ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ConnectCases {
    targets: Vec<Target>,
    names: Vec<String>,
    numbers: Vec<Option<MapNumbers>>,
    connects: Vec<ConnectCase>,
    few: Limits,
    created: Vec<Created>,
    many: Limits,
    boxes: Vec<Boxes>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Target {
    map: MapNumbers,
    name: Option<String>,
    exact: Vec<bool>,
    wild: Vec<bool>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ConnectCase {
    name: String,
    target: Option<String>,
    active: bool,
    groups: u32,
    level: u8,
    fits: bool,
    changes: usize,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Limits {
    maps: Vec<String>,
    areas: Vec<u8>,
    problems: Vec<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Created {
    target: String,
    collision: String,
    problem: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Boxes {
    a: [f32; 6],
    b: [f32; 6],
    gap: f32,
    overlap: f32,
}

const CONNECTED: &str = "m60_40_40_00";

fn limits(world: &World, names: &[String]) -> Limits {
    let words = world.host.shared.get::<Localization>();
    world.map(CONNECTED, |map| {
        let Targets { maps, areas } = Targets::of(map, None);
        let mut maps: Vec<_> = maps.into_iter().collect();
        maps.sort();
        let problems = names.iter().map(|name| connects::problem_with(map, name, &words)).collect();
        Limits { maps, areas: areas.into_iter().collect(), problems }
    })
}

#[test]
fn connects_are_what_they_are_in_the_csharp() {
    let cases: ConnectCases = fixture("connects");
    for target in &cases.targets {
        assert_eq!(connects::target_name(target.map), target.name, "{:?}", target.map);
        for (wildcards, expected) in [(false, &target.exact), (true, &target.wild)] {
            let names: Vec<_> =
                cases.names.iter().map(|name| connects::names_map(target.map, name, wildcards)).collect();
            assert_eq!(names, *expected, "{:?} {wildcards} {:?}", target.map, cases.names);
        }
    }
    let numbers: Vec<_> = cases.names.iter().map(|name| connects::numbers_for(name)).collect();
    assert_eq!(numbers, cases.numbers, "{:?}", cases.names);

    let world = World::new(ProjectType::ER, &[(CONNECTED, &msb("connects"))], &[]);
    world.open(CONNECTED);
    let found = world.read(|project| {
        let map = project.parts.get::<MapSession>()?.find(CONNECTED).unwrap();
        let case = |(id, part, connect): (u32, &Part, &sb_msb::er::parts::ConnectCollision)| {
            let of = connect.collision_name.as_deref().unwrap();
            let of = map.objects().iter().copied().find(|id| map.name_of(*id) == of).unwrap();
            let collision = map.entity(of)?.data().downcast_ref::<Part>().unwrap();
            // The step has only the values that change
            let step = connects::fit_to_collision(project, &[id], of)?;
            Ok(ConnectCase {
                name: part.name.clone(),
                target: connects::target_name(connect.map_id),
                active: connects::can_be_active(connect),
                groups: connects::group_count(connect),
                level: connects::load_level(connect),
                fits: connects::fits(part, collision),
                changes: usize::from(step.is_some()),
            })
        };
        connects::connects(map).map(case).collect::<Result<Vec<_>>>()
    });
    let expected: Vec<_> =
        cases.connects.into_iter().map(|case| ConnectCase { changes: case.changes.min(1), ..case }).collect();
    assert_eq!(found, expected);
    assert_eq!(limits(&world, &cases.names), cases.few);

    for created in &cases.created {
        let collision = world.object(CONNECTED, &created.collision);
        let args = json!({ "collision": collision, "target": created.target });
        let problem = world.call("map/connect/problem", args.clone()).unwrap();
        assert_eq!(problem.as_str().map(str::to_owned), created.problem, "{}", created.target);
        let made = world.call("map/connect/create", args);
        assert_eq!(made.err().map(|error| error.message), created.problem, "{}", created.target);
    }
    assert_eq!(limits(&world, &cases.names), cases.many);
    // The same map, with the new connects at its end
    let expected = MapFile::read(ProjectType::ER, &msb("connected"), &ReadOptions::default()).unwrap();
    let MapFile::ER(expected) = expected else { panic!() };
    world.map(CONNECTED, |map| {
        let parts = map.of_kind(EntityKind::Part).map(|(_, entity)| entity.data().downcast_ref::<Part>().unwrap());
        let of = |parts: Vec<&Part>| {
            let connects = parts.into_iter().filter(|part| matches!(part.data, PartData::ConnectCollision(_)));
            connects.cloned().collect::<Vec<_>>()
        };
        let (found, expected) = (of(parts.collect()), of(expected.parts.entries.iter().collect()));
        assert_eq!(found.len(), expected.len());
        for (found, expected) in found.iter().zip(&expected) {
            assert_eq!(found, expected);
        }
    });

    // Those that were moved go back to their collision in one step
    let [of, other] = ["h000000_0000", "h003000_0000"].map(|name| world.object(CONNECTED, name));
    let ids =
        world.map(CONNECTED, |map| connects::connects_of(map, "h000000_0000").map(|(id, ..)| id).collect::<Vec<_>>());
    let fits = |id: &u32| {
        world.map(CONNECTED, |map| {
            let part = |id| map.entity(id).unwrap().data().downcast_ref::<Part>().unwrap();
            connects::fits(part(*id), part(of))
        })
    };
    assert!(!ids.iter().all(fits));
    world.call("map/connect/fit", json!({ "collision": of, "connects": ids })).unwrap();
    assert!(ids.iter().all(fits));
    world.edit(|project| project.undo(history(0)));
    assert!(!ids.iter().all(fits));
    world.call("map/connect/fit", json!({ "collision": of, "connects": [other] })).unwrap_err();
    world.call("map/connect/create", json!({ "collision": ids[0], "target": "m10_00_00_00" })).unwrap_err();
}

#[test]
fn a_collision_nearby_leads_back() {
    let bounds = |[x, y, z, right, up, front]: [f32; 6]| Bounds {
        min: Vector3::new(x, y, z),
        max: Vector3::new(right, up, front),
    };
    let world = World::new(ProjectType::ER, &[(CONNECTED, &msb("connects")), ("m60_41_38_00", &msb("connects"))], &[]);
    world.open(CONNECTED);
    world.open("m60_41_38_00");
    let first = world.object(CONNECTED, "h000000_0000");
    let ways = |from: Bounds, bounds: &dyn Fn(u32) -> Option<Bounds>| {
        world.read(|project| {
            let session = project.parts.get::<MapSession>()?;
            let (source, target) = (session.find("m60_41_38_00").unwrap(), session.find(CONNECTED).unwrap());
            Ok(connects::ways_back(source, from, target, 6, bounds))
        })
    };
    let cases: ConnectCases = fixture("connects");
    let mut near = 0;
    for boxes in &cases.boxes {
        let found = ways(bounds(boxes.a), &|id| (id == first).then_some(bounds(boxes.b)));
        let found: Vec<_> = found.iter().map(|way| (way.collision, way.gap, way.overlap, way.is_linked)).collect();
        // None of the connects leads to the other map
        let expected = (first, boxes.gap, boxes.overlap, false);
        assert_eq!(found, if boxes.gap <= connects::MAX_GAP { vec![expected] } else { vec![] });
        near += found.len();
    }
    assert!(near > 20 && cases.boxes.len() - near > 10, "{near} of {}", cases.boxes.len());

    // The nearest first, and those that touch by how much
    let box_at = |x: f32| bounds([x, 0.0, 0.0, x + 2.0, 1.0, 1.0]);
    let names = ["h000000_0000", "h001000_0000", "h002000_0000", "h003000_0000"];
    let places = names.map(|name| world.object(CONNECTED, name)).into_iter().zip([4.0, 1.5, 0.5, 3.0]);
    let places: HashMap<_, _> = places.collect();
    let found = ways(box_at(0.0), &|id| places.get(&id).copied().map(box_at));
    let found: Vec<_> =
        found.iter().map(|way| world.map(CONNECTED, |map| map.name_of(way.collision).into_owned())).collect();
    assert_eq!(found, [names[2], names[1], names[3], names[0]]);
}

// ---- Sessions ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SessionCases {
    rows: Vec<Row>,
    lots: Vec<Row>,
    lot_counts: Vec<(i32, i32, usize)>,
    maps: Vec<MapCase>,
    table: Vec<TableRow>,
    parts: Vec<PartCase>,
    records: Vec<Record>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapCase {
    map: String,
    varies: bool,
    plus10: bool,
    base: Option<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TableRow {
    row: i32,
    count: i32,
    complement: Option<i32>,
    has: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PartCase {
    name: String,
    known: bool,
    there: Option<String>,
    variations: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Record {
    name: String,
    part_type: String,
    #[serde(rename = "EntityID")]
    entity_id: i64,
    variation: i32,
    also_plus10: bool,
    #[serde(rename = "RandomAppearParamID")]
    random_appear: i32,
    scenario: Option<[i32; 3]>,
}

#[test]
fn a_session_has_the_parts_of_the_csharp() {
    let cases: SessionCases = fixture("sessions");
    for case in &cases.maps {
        let found = (variations::has_variations(&case.map), variations::allows_plus_10(&case.map));
        assert_eq!(found, (case.varies, case.plus10), "{}", case.map);
        assert_eq!(variations::small_base_id(&case.map), case.base, "{}", case.map);
    }
    let maps = ["m16_00_00_00", "m19_00_00_00", "m32_10_00_00"];
    let (session, other) = (msb("session"), empty(ProjectType::NR));
    let world = World::new(
        ProjectType::NR,
        &[(maps[0], &session), (maps[1], &session), (maps[2], &other), ("m10_00_00_00", b"no map")],
        &[("RandomAppearParam", &cases.rows), ("LotResultSmallBaseAndSpot", &cases.lots)],
    );
    let counts = world.read(|project| Ok(variations::lot_counts(project).unwrap()));
    assert_eq!(counts, cases.lot_counts.iter().map(|(base, variation, count)| ((*base, *variation), *count)).collect());
    let table = world.read(|project| Ok(RandomAppear::of(project).unwrap()));
    for row in &cases.table {
        assert_eq!(table.count(row.row).map_or(-1, |count| count as i32), row.count, "{}", row.row);
        assert_eq!(table.complement(row.row), row.complement, "{}", row.row);
        let has: String = (0..=100).map(|slot| if table.is_there(row.row, slot) { '1' } else { '0' }).collect();
        assert_eq!(has, row.has, "{}", row.row);
    }

    world.open(maps[0]);
    world.map(maps[0], |map| {
        let parts: Vec<_> = map.entries().filter(|(_, kind, _)| *kind == EntityKind::Part).collect();
        assert_eq!(parts.len(), cases.parts.len());
        for case in &cases.parts {
            let part = parts.iter().find(|(.., part)| part.name() == case.name).unwrap().2;
            let found = Appearance::of(part);
            assert_eq!(found.is_some(), case.known, "{}", case.name);
            let Some(found) = found else { continue };
            let all = [maps[0], maps[2]].into_iter().flat_map(|map| {
                let table = &table;
                [None, Some(0), Some(1), Some(2), Some(11), Some(12)].map(|variation| {
                    let slots = [None, Some(0), Some(5), Some(50), Some(99)];
                    let there = slots.map(|slot| found.is_there(map, variation, slot, Some(table)));
                    there.map(|there| if there { '1' } else { '0' }).into_iter().collect::<String>()
                })
            });
            assert_eq!(all.collect::<Vec<_>>().join(" "), *case.there.as_ref().unwrap(), "{}", case.name);
            let own: Vec<_> = found.variations(maps[1]).map(|variation| variation.to_string()).collect();
            assert_eq!(own.join(" "), *case.variations.as_ref().unwrap(), "{}", case.name);
        }
    });

    let count =
        |map: &str, variation| world.call("map/session-parts/count", json!({ "map": map, "variation": variation }));
    assert_eq!(count(maps[0], 1).unwrap(), json!(null));
    // One map as it is in the editor, and the others as they are saved
    let changed = world.object(maps[0], &cases.records[0].name);
    world.edit(|project| {
        let path = "EntityData.EntityID".parse()?;
        project.parts.get_mut::<MapSession>()?.edit_map_of(changed)?.set(changed, &path, Value::I64(1234)).map(drop)
    });
    world.call("map/session-parts/scan", json!(null)).unwrap();
    let found = world.read(|project| Ok(SessionParts::of(project)?.unwrap()));
    assert!(found.scanned_at > 1.7e12);
    let mut expected = cases.records;
    for map in [maps[1], maps[0]] {
        if map == maps[0] {
            expected[0].entity_id = 1234;
        }
        let record = |part: &SessionPart| Record {
            name: part.name.clone(),
            part_type: part.class.clone(),
            entity_id: part.entity_id,
            variation: part.appearance.variation,
            also_plus10: part.appearance.also_plus_10,
            random_appear: part.appearance.random_appear,
            scenario: part.scenario,
        };
        let mut records: Vec<_> = found.parts.iter().filter(|part| part.map == map).map(record).collect();
        // A map is saved class by class
        let place = |record: &Record| expected.iter().position(|other| other.name == record.name);
        records.sort_by_key(place);
        assert_eq!(records, expected, "{map}");
    }
    assert!(logged("The parts of m10_00_00_00 aren't listed") > 0);
    let own = found.parts.iter().filter(|part| part.map == maps[1]);
    let expected = own.filter(|part| part.appearance.variations(maps[1]).any(|own| own == 11)).count();
    assert!(expected > 0);
    assert_eq!(count(maps[1], 11).unwrap(), json!(expected));
    assert_eq!((count(maps[2], 1).unwrap(), count("m99_00_00_00", 1).unwrap()), (json!(0), json!(null)));
    for with in [json!({ "randomAppear": 101 }), json!({ "scenario": [4, 1, 1] })] {
        let listed = world.call("map/session-parts", json!({ "with": with })).unwrap();
        assert!(!listed["parts"].as_array().unwrap().is_empty(), "{with}");
    }
}

// ---- Small bases ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BaseCases {
    sites: Vec<Row>,
    points: Vec<Row>,
    names: Vec<Row>,
    infos: Vec<Row>,
    by_region: BTreeMap<u32, Vec<String>>,
    by_base: BTreeMap<String, Vec<String>>,
    by_pattern: BTreeMap<i32, Vec<String>>,
    tiles: Vec<[String; 3]>,
    regions: BTreeMap<u32, Option<String>>,
    placed: Vec<PlacedCase>,
    not_loaded: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PlacedCase {
    region: String,
    error: Option<String>,
    tile: Place,
    base: Place,
    offset: f32,
}

fn world_with_bases(cases: &BaseCases) -> World {
    let base = empty(ProjectType::NR);
    World::new(
        ProjectType::NR,
        &[(SMALL, &base), (TILE, &msb("attach")), ("m30_00_00_00", &base)],
        &[
            (SITES, &cases.sites),
            (ATTACH_POINTS, &cases.points),
            (SMALL_BASES, &cases.names),
            ("MapDefaultInfoParam", &cases.infos),
        ],
    )
}

#[test]
fn patterns_have_the_sites_of_the_csharp() {
    let cases: BaseCases = fixture("small_bases");
    let world = world_with_bases(&cases);
    let text = |of: SitesOf| {
        let sites = world.read(|project| Ok(sites_of(project, &of)?.unwrap()));
        let text = |site: PatternSite| {
            let base = site.base.unwrap_or_default();
            let numbers = format!("{}|{}|{}|{}", site.pattern, site.row, site.attach_row, site.region);
            format!("{numbers}|{base}|{}|{}", site.base_name, site.variation)
        };
        sites.into_iter().map(text).collect::<Vec<_>>()
    };
    for (region, expected) in &cases.by_region {
        assert_eq!(text(SitesOf::Region(*region)), *expected, "{region}");
    }
    for (base, expected) in &cases.by_base {
        assert_eq!(text(SitesOf::Base(base.clone())), *expected, "{base}");
    }
    for (pattern, expected) in &cases.by_pattern {
        assert_eq!(text(SitesOf::Pattern(*pattern)), *expected, "{pattern}");
    }
    let points = param(ProjectType::NR, ATTACH_POINTS, &cases.points);
    for (index, tiles) in cases.tiles.iter().enumerate() {
        assert_eq!(AttachPoint::of(&points, index).unwrap().tiles(), *tiles);
    }
    // Without the params there is nothing to say
    let other = World::new(ProjectType::NR, &[], &[]);
    assert_eq!(other.read(|project| sites_of(project, &SitesOf::Pattern(1))), None);
    assert_eq!(other.read(|project| Ok(variations::lot_counts(project))), None);
}

#[test]
fn attach_points_are_found_in_files_and_open_maps() {
    let cases: BaseCases = fixture("small_bases");
    let world = world_with_bases(&cases);
    let locate = |region: u32| {
        let point = AttachPoint { area: 60, x: 44, z: 36, variant: 0, region };
        point.locate(&world.cx()).unwrap().map(|found| {
            assert_eq!(found.map, TILE);
            found.name
        })
    };
    for is_open in [false, true] {
        if is_open {
            world.open(TILE);
        }
        for (region, expected) in &cases.regions {
            assert_eq!(locate(*region), *expected, "{region}");
        }
    }
    let first = cases.regions[&7000].clone().unwrap();
    let object = world.object(TILE, &first);
    world.edit(|project| {
        let mut edit = project.parts.get_mut::<MapSession>()?.edit_map_of(object)?;
        edit.set(object, &"Name".parse()?, "moved".into()).map(drop)
    });
    assert_eq!((locate(7000).as_deref(), locate(0)), (Some("moved"), None));
    world.close_all();
    assert_eq!(locate(7000), Some(first));
}

#[test]
fn a_small_base_goes_where_the_csharp_puts_it() {
    let cases: BaseCases = fixture("small_bases");
    let world = world_with_bases(&cases);
    // The first one waits for its maps
    let editor = world.host.shared.editor("map").unwrap().clone();
    let link = |region: &str| {
        let command = format!("placebase/{SMALL}/{TILE}/{region}");
        world.host.edit_project(world.id, |project| editor.navigate(project, &command.split('/').collect::<Vec<_>>()))
    };
    link(&cases.placed[1].region).unwrap();
    link(&cases.placed[0].region).unwrap();
    world.finish_loads();
    let placed = || world.read(|project| Ok(placed_bases(project)?.to_vec()));
    assert_eq!(
        placed().iter().map(|placed| placed.region.as_str()).collect::<Vec<_>>(),
        [cases.placed[0].region.as_str()]
    );
    for case in &cases.placed {
        world.set_place(TILE, &case.tile);
        assert_eq!(link(&case.region).err().map(|error| error.message), case.error, "{}", case.region);
        assert_eq!(world.place(SMALL), case.base, "{}", case.region);
        assert_eq!(placed()[0].offset_y, case.offset);
    }
    let missing =
        world.host.edit_project(world.id, |project| place_base(project, "m30_00_00_00", TILE, &cases.placed[0].region));
    assert_eq!(missing.unwrap_err().message, cases.not_loaded);
    assert_eq!(link("").err().map(|error| error.code), Some(ErrorCode::NotFound));
    assert!(world
        .host
        .edit_project(world.id, |project| editor.navigate(project, &["placebase", SMALL, TILE]))
        .is_err());
    assert!(world.read(|project| Ok(project.documents().unsaved("map").next().is_none())));

    // It stays when the map with the region is closed, and is forgotten with its own
    world.call("map/unload", json!({ "maps": [TILE], "answer": null })).unwrap();
    assert_eq!(placed().len(), 1);
    world.call("map/small-base/reset", json!({ "base": SMALL })).unwrap();
    assert_eq!((placed().len(), world.place(SMALL).position), (0, [0.0; 3]));
    world
        .call("map/small-base/show", json!({ "view": 0, "base": SMALL, "map": TILE, "region": cases.placed[2].region }))
        .unwrap();
    world.finish_loads();
    assert_eq!(world.call("map/small-bases", json!(null)).unwrap()[0]["region"], json!(cases.placed[2].region));
    world.call("map/unload", json!({ "maps": [SMALL], "answer": null })).unwrap();
    assert!(placed().is_empty());
}
