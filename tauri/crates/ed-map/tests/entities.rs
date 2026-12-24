//! What is known about the objects of a map. `parity-app/Generators/MapEntities.cs` makes the fixtures with the C#.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

use ed_map::actions;
use ed_map::check_search::{check_maps, MapSearch, ProblemKind, Severity};
use ed_map::entities::{self, *};
use ed_map::session::*;
use ed_param::bank::{ParamBanks, ParamEditor};
use sb_assets::{BtabEntry, Light};
use sb_containers::ReadOptions;
use sb_contract::services::{EntityNames, TextLookup};
use sb_contract::*;
use sb_fields::{Field, FieldType, ObjectValue, TypeDesc, Value};
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_mapfiles::{aip, btpb, fvb, mpw, msld};
use sb_maps::read::{EntityIdField, MapFile, MapInfo, MapObject};
use sb_msb::{Msb, MsbParam, Shape};
use sb_nav::nva;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, VfsPath};
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value as Json};

const MAP: &str = "m24_01_00_00";
const GAMES: [&str; 11] = ["des", "ds1r", "ds2", "ds2s", "bb", "ds3", "sdt", "er", "nr", "ac6", "db_nt"];
/// The C runtime has other sines on other systems, in C# as well.
const HAS_SAME_SINES: bool = cfg!(target_os = "linux");

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/entities/{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn game(name: &str) -> ProjectType {
    (0..100).filter_map(ProjectType::from_number).find(|game| format!("{game:?}") == name).unwrap()
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-map/entities", entities::register);
}

// Random values, as the generator makes them

struct Dice(u64);

impl Dice {
    fn below(&mut self, count: u32) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % u64::from(count)) as u32
    }

    fn distance(&mut self) -> f32 {
        (self.below(2_000_001) as i32 - 1_000_000) as f32 / 1000.0
    }

    fn degrees(&mut self) -> f32 {
        match self.below(4) {
            0 => [0.0, 90.0, -90.0, 180.0, -180.0, 360.0, 45.0, -135.0][self.below(8) as usize],
            _ => (self.below(720_001) as i32 - 360_000) as f32 / 1000.0,
        }
    }

    fn radians(&mut self) -> f32 {
        self.degrees() / 50.0
    }

    fn size(&mut self) -> f32 {
        match self.below(4) {
            0 => self.below(2) as f32,
            _ => self.below(5_001) as f32 / 1000.0,
        }
    }

    fn three(&mut self, next: fn(&mut Self) -> f32) -> Vector3 {
        let (x, y) = (next(self), next(self));
        Vector3::new(x, y, next(self))
    }

    fn transform(&mut self) -> Transform {
        let position = self.three(Self::distance);
        let mut transform = Transform::new(position, self.three(Self::radians));
        transform.scale = self.three(Self::size);
        transform
    }

    fn shape(&mut self) -> Shape {
        match self.below(7) {
            0 => Shape::Point {},
            1 => Shape::Circle { radius: self.size() },
            2 => Shape::Sphere { radius: self.size() },
            3 => Shape::Cylinder { radius: self.size(), height: self.size() },
            4 => Shape::Rectangle { width: self.size(), depth: self.size() },
            5 => Shape::Box { width: self.size(), depth: self.size(), height: self.size() },
            _ => Shape::Composite { children: Default::default() },
        }
    }
}

// Maps

fn open(project: &mut Project, name: &str, file: MapFile) -> DocId {
    let path = VfsPath::new(&format!("/map/{name}.msb.dcx")).unwrap();
    MapSession::open(project, MapInfo { name: name.into(), alias: String::new(), path }, 0, file, Node::default())
        .unwrap()
}

fn new_project() -> Project {
    let mut project = Project::new(ProjectId(1), Shared::default());
    project.parts.insert(MapSession::default());
    project
}

fn msb(game: ProjectType, path: &str) -> MapFile {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../sb-msb/tests/fixtures/{path}.msb"));
    MapFile::read(game, &fs::read(path).unwrap(), &ReadOptions::default()).unwrap()
}

fn map(project: &Project) -> &OpenMap {
    &project.parts.get::<MapSession>().unwrap().maps()[0]
}

fn edit(project: &mut Project) -> MapEdit<'_> {
    let id = map(project).id();
    project.parts.get_mut::<MapSession>().unwrap().edit(id).unwrap()
}

fn set(project: &mut Project, object: u32, path: &str, value: impl Into<Value>) {
    edit(project).set(object, &path.parse().unwrap(), value.into()).unwrap();
}

fn child(kind: EntityKind, object: impl MapObject) -> NewEntity {
    NewEntity { kind, data: EntityData::object(object), children: Vec::new() }
}

/// Opens a file beside the MSB and gives its node.
fn add_file(project: &mut Project, kind: FileKind, node: NewNode) -> u32 {
    let (id, number) = (map(project).id(), map(project).files().len());
    let path = VfsPath::new(&format!("/map/{number}.{kind:?}")).unwrap();
    MapSession::open_file(project, id, NewFile { kind, path, node: Some(node) }).unwrap();
    map(project).files().last().unwrap().node.unwrap()
}

fn add_objects(project: &mut Project, kind: FileKind, children: Vec<NewEntity>) -> u32 {
    let data = EntityData::File(format!("{MAP}_{kind:?}"));
    add_file(project, kind, NewNode { at_root: false, data, kind: EntityKind::Editor, children })
}

/// The other files of the maps that the generator makes.
fn add_files(project: &mut Project, game: ProjectType) {
    let light = |name: &str| child(EntityKind::Light, Light { name: name.into(), ..Light::default() });
    add_objects(project, FileKind::BTL, vec![light("light"), light(""), light("light")]);
    let points = vec![child(EntityKind::AutoInvadePoint, aip::AutoInvadePoint::default()); 2];
    add_objects(project, FileKind::AIP, points);
    let panels = vec![child(EntityKind::MultiPlayerWall, mpw::Panel::default()); 2];
    add_objects(project, FileKind::MPW, panels);
    let fog = fvb::Volume { name: "fog".into(), ..fvb::Volume::default() };
    add_objects(project, FileKind::FVB, vec![child(EntityKind::FogVolume, fog)]);
    let limits = add_objects(project, FileKind::MSLD, Vec::new());
    for collision_number in [1234, 1_234_567] {
        let edges = vec![msld::Edge::default(); 2];
        let area = msld::Area { collision_number, edges, ..msld::Area::default() };
        let of = insert(project, limits, [(EntityKind::MapLimitArea, EntityData::object(area))])[0];
        insert(project, of, inside(EntityKind::MapLimitEdge, of, &["Edges[0]", "Edges[1]"]));
    }
    let entry = |name: &str| BtabEntry { part_name: name.into(), ..BtabEntry::default() };
    let entries = [entry("atlas"), BtabEntry::default()].map(|entry| child(EntityKind::LightAtlas, entry));
    add_objects(project, FileKind::BTAB, entries.into());
    let probes = btpb::Group { name: Some("probes".into()), ..btpb::Group::default() };
    add_objects(project, FileKind::BTPB, vec![child(EntityKind::LightProbeVolume, probes)]);
    add_navmeshes(project, game == ProjectType::DS3);
}

fn add_navmeshes(project: &mut Project, at_root: bool) {
    let mut file = nva::Nva::default();
    let mut navmeshes = nva::Section::new(4);
    navmeshes.entries = vec![nva::Navmesh::default(); 2];
    let mut connectors = nva::Section::new(1);
    connectors.entries = vec![nva::LevelConnector::default()];
    (file.navmeshes, file.level_connectors) = (Some(navmeshes), Some(connectors));
    let node = NewNode { at_root, data: EntityData::object(file), kind: EntityKind::Navmesh, children: Vec::new() };
    let of = add_file(project, FileKind::NVA, node);
    let paths = ["Navmeshes.Items[0]", "Navmeshes.Items[1]", "LevelConnectors.Items[0]"];
    insert(project, of, inside(EntityKind::Navmesh, of, &paths));
}

/// Objects that are parts of what another one holds.
fn inside(kind: EntityKind, of: u32, paths: &[&str]) -> Vec<(EntityKind, EntityData)> {
    paths.iter().map(|path| (kind, EntityData::Inside { of, path: path.parse().unwrap() })).collect()
}

/// Adds objects at the end.
fn insert(project: &mut Project, parent: u32, objects: impl IntoIterator<Item = (EntityKind, EntityData)>) -> Vec<u32> {
    let open = map(project);
    let (count, children) = (open.objects().len(), open.entity(parent).unwrap().children().len());
    let objects = objects.into_iter().enumerate().map(|(index, (kind, data))| Placed {
        id: project.new_id(),
        index: count + index,
        parent,
        child_index: children + index,
        kind,
        data,
    });
    let objects: Vec<_> = objects.collect();
    let ids = objects.iter().map(|object| object.id).collect();
    edit(project).insert(objects).unwrap();
    ids
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapCase {
    game: String,
    map: String,
    transforms: Transforms,
    references: ReferencesOf,
    fields: Fields,
    ids: Ids,
}

impl MapCase {
    /// The map as the generator has it.
    fn open(&self) -> Project {
        let game = game(&self.game);
        let mut project = new_project();
        open(&mut project, MAP, msb(game, &self.map));
        add_files(&mut project, game);
        project
    }
}

fn cases() -> impl Iterator<Item = (&'static str, MapCase)> {
    GAMES.into_iter().map(|name| (name, fixture(&format!("maps/{name}"))))
}

// Where the objects are

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Transforms {
    count: usize,
    /// A hash of all lines for each round of random values.
    rounds: Vec<String>,
    kinds: String,
    /// Some of the lines of the first round.
    samples: BTreeMap<usize, String>,
}

fn hash(lines: &[String]) -> String {
    let step = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3);
    format!("{:016x}", lines.join("\n").bytes().fold(0xCBF2_9CE4_8422_2325, step))
}

fn field_of(ty: &TypeDesc, name: &str, wanted: &FieldType) -> bool {
    ty.field(name).is_some_and(|field| field.ty == *wanted)
}

/// Puts an object somewhere, in all the ways that types have for it.
fn place(project: &mut Project, id: u32, has_composites: bool, dice: &mut Dice) {
    let Some(object) = map(project).fields(id) else { return };
    let ty = object.object_type();
    let is_vector = |name| field_of(&ty, name, &FieldType::Vector3);
    let is_edge = ty.name == "SoulsFormats.MSLD+Edge";
    if is_vector("Position") {
        set(project, id, "Position", dice.three(Dice::distance));
    }
    if is_vector("Rotation") {
        let radians = ty.field("Rotation").unwrap().attribute("RotationRadians").is_some();
        set(project, id, "Rotation", dice.three(if radians { Dice::radians } else { Dice::degrees }));
    }
    if field_of(&ty, "RotationY", &FieldType::F32) {
        set(project, id, "RotationY", dice.degrees());
    }
    if is_vector("Scale") {
        let is_plain = ty.name.ends_with(".MapTransformNode") && dice.below(3) > 0;
        set(project, id, "Scale", if is_plain { Vector3::ONE } else { dice.three(Dice::size) });
    }
    if ty.field("Shape").is_some() {
        let shape = dice.shape();
        let is_refused = matches!(shape, Shape::Composite { .. }) && !has_composites;
        set(project, id, "Shape", if is_refused { Shape::Point {}.get() } else { shape.get() });
    }
    if is_vector("Start") {
        set(project, id, "Start", dice.three(Dice::distance));
    }
    if is_vector("End") {
        let start = (dice.below(4) == 0 && is_edge).then(|| map(project).value(id, "Start").unwrap());
        set(project, id, "End", start.unwrap_or_else(|| dice.three(Dice::distance).into()));
    }
    if is_edge {
        set(project, id, "Height", dice.size());
    }
}

fn bits(numbers: impl IntoIterator<Item = f32>) -> String {
    let bits = |number: f32| if number.is_nan() { 0x7FC0_0000 } else { number.to_bits() };
    numbers.into_iter().fold(String::new(), |mut text, number| {
        write!(text, "{:08X}", bits(number)).unwrap();
        text
    })
}

fn vector_bits(v: Vector3) -> String {
    bits([v.x, v.y, v.z])
}

fn transform_bits(t: &Transform) -> String {
    let q = t.rotation;
    vector_bits(t.position) + &bits([q.x, q.y, q.z, q.w]) + &vector_bits(t.scale)
}

fn matrix_bits(m: &Matrix4x4) -> String {
    bits(m.rows().into_iter().flat_map(|row| [row.x, row.y, row.z, row.w]))
}

fn change_bits(change: NewValue) -> String {
    let value = match change.value {
        Value::Vector3(value) => vector_bits(value),
        Value::F32(value) => bits([value]),
        value => panic!("{}: {value:?}", change.path),
    };
    format!("{}={value}", change.path)
}

/// Everything that is worked out about where an object is, as the generator writes it.
fn whereabouts(places: Places, map: &OpenMap, id: u32, dice: &mut Dice) -> String {
    let (original, current) = (dice.transform(), dice.transform());
    let parents = places.parent_world(id).unwrap();
    let moved = match dice.below(4) {
        0 => parents,
        1 => parents * Matrix4x4::from_translation(dice.three(Dice::distance)),
        _ => dice.transform().matrix(),
    };
    let ty = map.fields(id).map(|object| object.object_type());
    // The C# throws there, see `an_event_with_another_rotation`
    if ty.and_then(|ty| Some(ty.field("Rotation")?.ty != FieldType::Vector3)) == Some(true) {
        return String::new();
    }
    let local = places.local_transform(id).unwrap();
    let gizmo = places.project_gizmo_delta(id, &original, &current).unwrap();
    let mut parts = vec![
        transform_bits(&local),
        vector_bits(local.euler()),
        vector_bits(local.euler_xzy()),
        transform_bits(&places.root_transform(id).unwrap()),
        transform_bits(&places.root_local_transform(id).unwrap()),
        matrix_bits(&places.world_matrix(id).unwrap()),
        matrix_bits(&parents),
        transform_bits(&gizmo),
    ];
    parts.extend(places.transform_changes(id, &gizmo, true).unwrap().into_iter().map(change_bits));
    parts.extend(places.transform_changes(id, &current, false).unwrap().into_iter().map(change_bits));
    parts.push("keep".into());
    parts.extend(places.keep_world(&[(id, moved)]).unwrap().into_iter().map(change_bits));
    parts.join(" ")
}

/// The objects, then the root, the offset and the nodes of files.
fn everything(map: &OpenMap) -> Vec<u32> {
    let nodes = map.entity(map.offset()).unwrap().children().iter().filter(|child| !map.objects().contains(child));
    map.objects().iter().chain([&map.root(), &map.offset()]).chain(nodes).copied().collect()
}

/// The same line, or where sines differ about the same matrices. Angles aren't compared then: 180 degrees can come back
/// as -180.
fn assert_line(context: &str, actual: &str, expected: &str) {
    if HAS_SAME_SINES {
        let parts = actual.split(' ').zip(expected.split(' ')).enumerate();
        let wrong: Vec<_> = parts.filter(|(_, (actual, expected))| actual != expected).collect();
        assert!(actual == expected, "{context}: {wrong:#?}");
        return;
    }
    let numbers = |line: &str| -> Vec<f32> {
        let matrices: String = line.split(' ').skip(5).take(2).collect();
        let number = |at: usize| f32::from_bits(u32::from_str_radix(&matrices[at..at + 8], 16).unwrap());
        (0..matrices.len()).step_by(8).map(number).collect()
    };
    let (actual, expected) = (numbers(actual), numbers(expected));
    let is_near = |(a, b): (&f32, &f32)| (a - b).abs() < 0.01 + b.abs() * 1e-4;
    assert!(actual.len() == expected.len() && actual.iter().zip(&expected).all(is_near), "{context}: {actual:?}");
}

#[test]
fn objects_are_where_they_are_in_csharp() {
    let mut count = 0;
    for (name, case) in cases() {
        let mut project = case.open();
        let expected = &case.transforms;
        let has_composites = matches!(name, "sdt" | "er" | "nr" | "ac6" | "db_nt");
        let all = everything(map(&project));
        assert_eq!(all.len(), expected.count, "{name}");

        let kind = |id: &u32| {
            let kind = map(&project).entity(*id).unwrap().kind();
            format!("{kind:?} {}", if kind.has_transform() { "True" } else { "False" })
        };
        assert_eq!(hash(&all.iter().map(kind).collect::<Vec<_>>()), expected.kinds, "{name}");

        for (round, hashed) in expected.rounds.iter().enumerate() {
            let mut dice = Dice(round as u64);
            for id in &all {
                place(&mut project, *id, has_composites, &mut dice);
            }
            let places = Places::of(&project, map(&project));
            let line = |id: &u32| whereabouts(places, map(&project), *id, &mut dice);
            let lines: Vec<_> = all.iter().map(line).collect();
            for (index, sample) in expected.samples.iter().filter(|_| round == 0) {
                assert_line(&format!("{name} {index}"), &lines[*index], sample);
            }
            assert!(!HAS_SAME_SINES || hash(&lines) == *hashed, "{name}: round {round}");
            count += lines.len();
        }
    }
    assert!(count > 10_000, "{count}");
}

// What the objects are

/// An entry of every kind that the game has.
fn one_of_each(game: ProjectType) -> MapFile {
    fn fill(param: &mut dyn MsbParam) {
        for kind in 0..param.kinds().len() {
            let entry = ObjectValue::new(param.describe_kind(kind).unwrap());
            param.insert(param.len(), &entry).unwrap();
        }
    }
    let mut file = MapFile::new(game).unwrap();
    fill(file.parts_mut());
    fill(file.regions_mut());
    fill(file.events_mut());
    file
}

/// The questions of `EntityHelper` that C# answers with yes.
fn answers(entity: &Entity) -> String {
    let list = match entity.kind() {
        EntityKind::Part => "IsPart",
        EntityKind::Region => "IsRegion",
        EntityKind::Event => "IsEvent",
        kind => panic!("{kind:?}"),
    };
    let Some(role) = entity.role() else { return list.into() };
    let mut answers = vec![list.to_owned()];
    // The C# has a second question for those of the newer games
    if role == Role::Asset {
        answers.push("IsPartAsset".into());
        if entity.entry().unwrap().kind().name == "Asset" {
            answers.push("IsPartPureAsset".into());
        }
    } else {
        answers.push(format!("{list}{role:?}"));
    }
    answers.join(" ")
}

#[test]
fn all_types_are_what_they_are_in_csharp() {
    let expected: BTreeMap<String, Vec<String>> = fixture("kinds");
    let mut expected: HashMap<String, String> = expected
        .into_iter()
        .flat_map(|(answers, types)| types.into_iter().map(move |ty| (ty, answers.clone())))
        .collect();
    let games = ["DES", "DS1", "DS2S", "BB", "DS3", "SDT", "ER", "NR", "AC6", "DB_NT"];
    for name in games.map(game) {
        let mut project = new_project();
        open(&mut project, MAP, one_of_each(name));
        let map = map(&project);
        for id in map.objects() {
            let ty = map.fields(*id).unwrap().object_type().name.to_string();
            assert_eq!(Some(answers(map.entity(*id).unwrap())), expected.remove(&ty), "{ty}");
            assert_eq!(map.type_name(*id).unwrap(), ty.rsplit('+').next().unwrap());
        }
    }
    expected.retain(|_, answers| !answers.is_empty());
    assert!(expected.is_empty(), "{expected:#?}");
}

// Who refers to whom

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReferencesOf {
    /// `index=name` for each object that got another name before.
    renamed: Vec<String>,
    /// `name=index,index` by the index of the object.
    from: BTreeMap<usize, Vec<String>>,
    to: BTreeMap<usize, String>,
    /// `index path index`, the last one that of the object that is meant.
    exact: Vec<String>,
}

fn indexes(map: &OpenMap, ids: &[u32]) -> String {
    ids.iter().map(|id| map.index_of(*id).unwrap().to_string()).collect::<Vec<_>>().join(",")
}

fn use_text(map: &OpenMap, found: &Use) -> String {
    format!("{} {} {}", map.index_of(found.object).unwrap(), found.path, map.index_of(found.target).unwrap())
}

#[test]
fn references_are_those_of_csharp() {
    let (mut shown, mut exact) = (0, 0);
    for (name, case) in cases() {
        let mut project = case.open();
        for renamed in &case.references.renamed {
            let (index, new) = renamed.split_once('=').unwrap();
            let id = map(&project).objects()[index.parse::<usize>().unwrap()];
            set(&mut project, id, "Name", new);
        }
        let map = map(&project);
        let references = References::of(map);
        for (index, id) in map.objects().iter().enumerate() {
            let text = |found: &Reference| format!("{}={}", found.name, indexes(map, &found.targets));
            let from: Vec<_> = references.from(*id).iter().map(text).collect();
            let expected = case.references.from.get(&index).cloned().unwrap_or_default();
            // The C# only knows names as they are
            let is_other = |text: &String| {
                let name = text.split_once('=').unwrap().0;
                !map.objects().iter().any(|id| map.name_of(*id) == name)
            };
            let known: Vec<_> = from.iter().filter(|text| !is_other(text)).cloned().collect();
            assert_eq!(known, expected, "{name}: from {index}");
            shown += expected.len();
            if from.len() == known.len() {
                continue;
            }
            assert!(from.iter().any(|text| text.contains(" {")), "{name}: {from:?}");
        }
        for (index, id) in map.objects().iter().enumerate() {
            let expected = case.references.to.get(&index).map_or("", String::as_str);
            let is_more = |id: &u32| {
                let numbered =
                    |found: &Reference| found.name.ends_with('}') && found.targets.contains(&map.objects()[index]);
                !references.from(*id).iter().any(numbered)
            };
            let to: Vec<_> = references.to(*id).iter().copied().filter(is_more).collect();
            assert_eq!(indexes(map, &to), expected, "{name}: to {index}");
        }

        let all = references_to(map, map.objects());
        let texts: Vec<_> = all.iter().map(|found| use_text(map, found)).collect();
        // The C# doesn't know those inside of other fields, such as the regions of a composite shape and of a patrol in
        // Sekiro. It has the fields of a class before those of what it is based on, which only matters to show them
        let sorted = |mut texts: Vec<String>| {
            texts.sort();
            texts
        };
        let own = texts.iter().filter(|text| !text.contains('.')).cloned().collect();
        assert_eq!(sorted(own), sorted(case.references.exact.clone()), "{name}");
        assert_eq!(references_from(map, map.objects()), all, "{name}");
        exact += texts.len();
    }
    assert!(shown > 200 && exact > 200, "{shown} {exact}");
}

// Fields by their names

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fields {
    names: String,
    found: Vec<Found>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Found {
    /// The paths that lead inside another field.
    inside: String,
    /// `index:count` for each object that has these, with the number of names that are fields of its own.
    objects: String,
}

#[test]
fn names_find_the_fields_that_csharp_finds() {
    let mut count = 0;
    for (name, case) in cases() {
        let mut project = case.open();
        let has_composites = matches!(name, "sdt" | "er" | "nr" | "ac6" | "db_nt");
        let mut dice = Dice(5);
        for id in map(&project).objects().to_vec() {
            place(&mut project, id, has_composites, &mut dice);
        }
        let map = map(&project);
        for found in &case.fields.found {
            for object in found.objects.split(' ') {
                let (index, own) = object.split_once(':').unwrap();
                let fields = map.fields(map.objects()[index.parse::<usize>().unwrap()]).unwrap();
                let mut plain = 0;
                let mut inside = Vec::new();
                for (at, field) in case.fields.names.split(' ').enumerate() {
                    let searched = if at % 2 == 0 { field.to_owned() } else { field.to_uppercase() };
                    let Some(path) = find_field(fields, &searched) else { continue };
                    assert!(path.get(fields).is_ok(), "{name}: {path}");
                    let path = path.to_string();
                    if path == field {
                        plain += 1;
                    } else {
                        inside.push(path);
                    }
                    count += 1;
                }
                let ty = fields.object_type();
                assert_eq!(inside.join(" "), found.inside, "{name}: {}", ty.name);
                assert_eq!(plain.to_string(), own, "{name}: {}", ty.name);
            }
        }
    }
    assert!(count > 5_000, "{count}");
}

// Entity ids

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Ids {
    enemies: String,
    enemies_in_groups: String,
    assets: String,
    regions: String,
    collisions: String,
    unique: BTreeMap<String, String>,
}

#[test]
fn ids_find_the_objects_that_csharp_finds() {
    for (name, case) in cases() {
        let mut project = case.open();
        let mut dice = Dice(9);
        for id in map(&project).objects().to_vec() {
            let number = dice.below(40);
            let fields = map(&project).fields(id).unwrap();
            let field = EntityIdField::of(&fields.object_type());
            let lengths = ["EntityGroupIDs", "EntityGroups"].map(|name| {
                let groups = fields.get_at(fields.object_type().position(name)?)?;
                Some((name, groups.len()?))
            });
            if let Some(field) = field {
                edit(&mut project).set(id, field.path(), field.to_value(number.into())).unwrap();
            }
            for (name, length) in lengths.into_iter().flatten() {
                for index in 0..length {
                    let group = if dice.below(3) == 0 { dice.below(60) } else { 0 };
                    set(&mut project, id, &format!("{name}[{index}]"), i64::from(group));
                }
            }
        }
        let map = map(&project);
        let numbers = (0..62).map(|number: i32| number.to_string());
        let ids: Vec<_> = numbers.chain(["-1", "010", " 1", "", "x"].map(String::from)).collect();
        let search = |find: &dyn Fn(&str) -> Option<u32>| {
            let index = |id: &String| find(id).map_or(-1, |id| map.index_of(id).unwrap() as i32).to_string();
            ids.iter().map(index).collect::<Vec<_>>().join(" ")
        };
        let found = [
            search(&|id| enemy_by_id(map, id, false)),
            search(&|id| enemy_by_id(map, id, true)),
            search(&|id| asset_by_id(map, id)),
            search(&|id| region_by_id(map, id)),
            search(&|id| collision_by_id(map, id)),
        ];
        let case = &case.ids;
        let expected = [&case.enemies, &case.enemies_in_groups, &case.assets, &case.regions, &case.collisions];
        if matches!(name, "ds1r" | "bb" | "ds3" | "sdt" | "er" | "ac6") {
            assert_eq!(found.each_ref(), expected, "{name}");
        } else {
            // The C# doesn't look in the others
            assert!(expected.iter().all(|found| !found.contains(|c: char| c != '-' && c != '1' && c != ' ')), "{name}");
            let has_ids = !matches!(name, "ds2" | "ds2s");
            assert_eq!(found[0].contains(|c: char| c != '-' && c != '1' && c != ' '), has_ids, "{name}: {found:?}");
        }

        let places = Places::of(&project, map);
        for (field, expected) in &case.unique {
            let next = [0, 1, 7, 200, 255].map(|value| places.next_unique(field, value).to_string());
            assert_eq!(next.join(" "), *expected, "{name}: {field}");
        }
    }
}

#[test]
fn a_link_to_an_entity_id_prefers_its_kind() {
    let entries = [
        ("Part", "Asset", "a"),
        ("Part", "DummyEnemy", "b"),
        ("Part", "Enemy", "c"),
        ("Part", "Asset", "d"),
        ("Region", "Other", "e"),
    ];
    // Nightreign has the id inside another field
    for game in [ProjectType::ER, ProjectType::NR] {
        let (mut project, objects) = small_map(game, &entries);
        let [asset, dummy, enemy, other, region] = objects[..] else { panic!() };
        for (object, id) in [(asset, 5), (dummy, 5), (enemy, 5), (other, 6), (region, 5)] {
            let path =
                EntityIdField::of(&map(&project).fields(object).unwrap().object_type()).unwrap().path().to_string();
            set(&mut project, object, &path, id);
        }
        let find = |id, kind| by_entity_id(map(&project), id, kind);
        assert_eq!(["enemy", "region", "asset"].map(|kind| find(5, kind)), [dummy, region, asset].map(Some));
        assert_eq!(["enemy", "region"].map(|kind| find(6, kind)), [Some(other); 2]);
        assert_eq!(find(7, "asset"), None);
    }
    let (mut project, objects) = small_map(ProjectType::DS3, &entries[1..3]);
    set(&mut project, objects[0], "EntityID", 0);
    set(&mut project, objects[1], "EntityID", -1);
    assert_eq!([u32::MAX, 0].map(|id| by_entity_id(map(&project), id, "enemy")), [Some(objects[1]), None]);
}

// What objects are called

/// A project in a folder of its own, with params.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NamesOf<T> {
    game: String,
    /// In base 64.
    files: BTreeMap<String, String>,
    objects: Vec<T>,
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

/// Knows one character.
struct Texts;

impl TextLookup for Texts {
    fn text(&self, _project: &Project, role: &str, id: i32) -> Option<String> {
        (role == "Title_Characters" && id == 107).then(|| "Someone".to_owned())
    }
}

impl World {
    fn new<T>(case: &NamesOf<T>, has_texts: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("map-entities-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in &case.files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), from_base64(data)).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        ed_map::register(&mut registry);
        if has_texts {
            registry.module("test/texts", |r| r.service::<dyn TextLookup>(Arc::new(Texts)));
        }
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game(&case.game),
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            project.parts.insert(MapSession::default());
            project.parts.insert(MapViews::default());
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> R) -> R {
        self.host.edit_project(self.id, |project| Ok(edit(project))).unwrap()
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// The first part or event of a kind.
fn first_of(map: &OpenMap, kind: &str) -> u32 {
    let mut found = map.entries().filter(|(_, list, _)| *list != EntityKind::Region);
    found.find(|(_, _, entry)| entry.kind().name == kind).unwrap().0
}

/// Gives an object the row of a param with this id, in whichever field its type has for that.
fn set_row(project: &mut Project, object: u32, id: i32) {
    let ty = map(project).fields(object).unwrap().object_type();
    for field in ["NPCParamID", "NpcParamId", "ItemLotID", "ItemLot1"] {
        if ty.position(field).is_some() {
            set(project, object, field, id);
        }
    }
    if ty.position("ItemLots").is_some() {
        set(project, object, "ItemLots[0]", id);
    }
}

#[test]
fn objects_are_called_what_csharp_calls_them() {
    let (mut count, mut masked) = (0, 0);
    for name in ["ds1r", "ds3", "sdt", "er", "nr"] {
        let case: NamesOf<String> = fixture(&format!("names/{name}"));
        let world = World::new(&case, false);
        let game = game(&case.game);
        world.edit(|project| {
            open(project, MAP, one_of_each(game));
            for line in &case.objects {
                let [kind, model, id, alias, masks] = line.splitn(5, '|').collect::<Vec<_>>()[..] else {
                    panic!("{line}")
                };
                let object = first_of(map(project), kind);
                if !model.is_empty() {
                    set(project, object, "ModelName", model);
                }
                set_row(project, object, id.parse().unwrap());
                let places = Places::of(project, map(project));
                let actual = places.alias(project, object).unwrap_or_default();
                let is_character = matches!(kind, "Enemy" | "DummyEnemy");
                let is_system = ["c0100", "c0110", "c1000"].contains(&model.to_lowercase().as_str());
                // The field has another name in Nightreign, which the C# doesn't know, so it looks for row 0
                if name == "nr" && is_character && is_system {
                    let expected = match id {
                        "100" => "npc 100",
                        "200" => "npc 200",
                        _ => "",
                    };
                    assert_eq!((actual.as_str(), alias), (expected, ""), "{line}");
                } else {
                    assert_eq!(actual, alias, "{name}: {line}");
                    count += usize::from(!alias.is_empty());
                }
                let digits = |masks: Vec<bool>| masks.into_iter().map(|is_on| if is_on { '1' } else { '0' }).collect();
                let actual: String = places.model_masks(game, object).map(digits).unwrap_or_default();
                // It also takes the maps of Sekiro for those of Dark Souls III, and shows everything
                if masks.is_empty() && is_character && matches!(name, "sdt" | "nr") {
                    let is_there = matches!(id, "100" | "200" | "300");
                    assert_eq!(actual.len(), if is_there { 32 } else { 0 }, "{name}: {line}");
                } else {
                    assert_eq!(actual, masks, "{name}: {line}");
                    masked += usize::from(!masks.is_empty());
                }
            }
        });
    }
    assert!(count > 100 && masked > 50, "{count} {masked}");
}

#[test]
fn a_human_has_the_name_of_the_text() {
    let case: NamesOf<String> = fixture("names/er");
    for has_texts in [true, false] {
        let world = World::new(&case, has_texts);
        world.edit(|project| {
            open(project, MAP, one_of_each(ProjectType::ER));
            let enemy = first_of(map(project), "Enemy");
            set(project, enemy, "ModelName", "C0000");
            set(project, enemy, "Name", "c0000_9000");
            let mut alias = |id| {
                set_row(project, enemy, id);
                Places::of(project, map(project)).alias(project, enemy)
            };
            // The text of the second isn't there, and the third row has no name either
            let expected = if has_texts { "Someone" } else { "npc 100" };
            assert_eq!([alias(100), alias(200), alias(300)], [Some(expected.into()), Some("npc 200".into()), None]);

            set_row(project, enemy, 100);
            let names = project.shared.service::<dyn EntityNames>().unwrap();
            let name = |map: &str, object: &str| names.name(project, map, object);
            assert_eq!(name(MAP, "c0000_9000").as_deref(), Some(expected));
            assert_eq!((name(MAP, "c0000_9001"), name("m10_00_00_00", "c0000_9000")), (None, None));
            // Not that of the first object without a name
            set(project, enemy, "Name", "");
            assert_eq!(names.name(project, MAP, ""), None);

            project
                .shared
                .update::<Settings, _>(|all| all.map_editor.MapEditor_Map_Contents_Display_Character_Aliases = false);
            assert_eq!(Places::of(project, map(project)).alias(project, enemy), None);
        });
    }
}

#[test]
fn objects_without_a_name_have_something_else_to_show() {
    let mut project = new_project();
    open(&mut project, MAP, MapFile::new(ProjectType::AC6).unwrap());
    add_files(&mut project, ProjectType::AC6);
    let map = map(&project);
    let places = Places::new(map, None);
    let shown: Vec<_> = map.objects().iter().map(|id| places.shown_name(*id)).collect();
    let limits = ["h001234", "Edge 0", "Edge 1", "h1234567", "Edge 0", "Edge 1"];
    let expected = ["light", "Entry 1", "light", "Entry 0", "Entry 1", "Entry 0", "Entry 1", "fog"];
    assert_eq!(shown[..8], expected);
    assert_eq!(shown[8..14], limits);
    // Each type has its own numbers
    assert_eq!(shown[14..], ["atlas", "Entry 1", "probes", "m24_01_00_00.nva", "Entry 0", "Entry 1", "Entry 0"]);
    assert_eq!(places.name(map.objects()[1]), "");
    let types: Vec<_> = map.objects().iter().map(|id| map.type_name(*id).unwrap()).collect();
    assert_eq!(types[..3], ["Light"; 3]);
    assert_eq!(types[17..], ["NVA", "Navmesh", "Navmesh", "LevelConnector"]);

    // Lights are counted in each file, others in all of the map. A C# number is negative before its zeros
    let area = map.objects()[8];
    let light = || child(EntityKind::Light, Light::default());
    add_objects(&mut project, FileKind::BTL, vec![light(), light()]);
    add_objects(&mut project, FileKind::AIP, vec![child(EntityKind::AutoInvadePoint, aip::AutoInvadePoint::default())]);
    set(&mut project, area, "CollisionNumber", -5);
    let map = self::map(&project);
    let shown = |id: &u32| Places::new(map, None).shown_name(*id);
    assert_eq!(map.objects()[21..].iter().map(shown).collect::<Vec<_>>(), ["Entry 0", "Entry 1", "Entry 2"]);
    assert_eq!(shown(&area), "h-000005");
}

// Dark Souls II

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RowCase {
    kind: String,
    /// The param and the index of the row, such as `generatorparam 0`.
    row: String,
    location: Option<String>,
    is_placed: bool,
    name: Option<String>,
    r#where: String,
    values: Vec<Option<String>>,
}

#[test]
fn rows_are_where_and_what_they_are_in_csharp() {
    let case: NamesOf<RowCase> = fixture("names/ds2s");
    let world = World::new(&case, false);
    world.edit(|project| {
        open(project, MAP, MapFile::new(ProjectType::DS2S).unwrap());
        let mut dice = Dice(21);
        let (root, offset) = (map(project).root(), map(project).offset());
        for node in [root, offset] {
            place(project, node, false, &mut dice);
        }
        let mut ids = Vec::new();
        for object in &case.objects {
            let row = |name: &str| {
                let (param, index) = name.split_once(' ').unwrap();
                let banks = project.parts.get::<ParamBanks>().unwrap();
                let doc = banks.primary.get(&format!("{param}_{MAP}")).unwrap();
                doc.rows()[index.parse::<usize>().unwrap()]
            };
            let data = EntityData::Rows { row: row(&object.row), location: object.location.as_deref().map(row) };
            let kind: EntityKind = serde_json::from_value(object.kind.as_str().into()).unwrap();
            ids.extend(insert(project, if object.is_placed { offset } else { root }, [(kind, data)]));
        }
        let places = Places::of(project, map(project));
        for (object, id) in case.objects.iter().zip(&ids) {
            let context = format!("{} {:?}", object.row, object.location);
            assert_eq!(places.name(*id), object.name.as_deref().unwrap_or_default(), "{context}");
            assert_line(&context, &whereabouts(places, map(project), *id, &mut dice), &object.r#where);
            let names = ["PositionX", "positionx", "GeneratorRegistParam", "ID", "name", "EnemyId", "None"];
            let text = |name| match places.property(*id, name)? {
                Value::F32(value) => Some(bits([value])),
                Value::String(value) => Some(value),
                value => Some(value.as_integer()?.to_string()),
            };
            assert_eq!(names.map(text).to_vec(), object.values, "{context}");
        }
        let kinds: HashSet<_> = case.objects.iter().map(|object| &object.kind).collect();
        assert_eq!(kinds.len(), 5);
        // Without the params there is nothing to say
        let blind = Places::new(map(project), None);
        assert_eq!(blind.local_transform(ids[0]).unwrap(), Transform::default());
        assert_eq!((blind.name(ids[0]), blind.property(ids[0], "PositionX")), ("".into(), None));
        assert!(blind.transform_changes(ids[0], &Transform::default(), true).unwrap().is_empty());
        assert_eq!(map(project).type_name(ids[0]).unwrap(), "DS2Generator");

        // A save writes each ID once, and a search finds columns by their names
        assert_eq!(check_maps(project, None).unwrap(), []);
        let find = |project: &Project, text: &str| MapSearch::new(text, false).find(project, map(project));
        let is_low = |id: &u32| {
            let value = Places::of(project, map(project)).property(*id, "PositionX");
            value.is_some_and(|value| matches!(value, Value::F32(x) if x < 1.0))
        };
        let low: Vec<_> = ids.iter().copied().filter(is_low).collect();
        assert!(!low.is_empty());
        assert_eq!(find(project, "prop:PositionX < 1"), low);
        let search = MapSearch::new("prop:PositionX < 1 | prop:nowhere = 1", false);
        assert_eq!(search.problems(project, map(project)).len(), 1);
        let first = &case.objects[0];
        let kind: EntityKind = serde_json::from_value(first.kind.as_str().into()).unwrap();
        let data = map(project).entity(ids[0]).unwrap().data().clone();
        let again = insert(project, root, [(kind, data)])[0];
        let problems = check_maps(project, None).unwrap();
        assert_eq!((problems.len(), problems[0].object, problems[0].kind), (1, again, ProblemKind::DS2DuplicateID));
        assert_eq!(problems[0].severity, Severity::Error);
    });
    // A list of rows is made again when one of their params changes
    let map_doc = world.edit(|project| map(project).id());
    let list = world.call("list/open", json!({ "source": "map/entities", "args": { "map": map_doc } })).unwrap();
    let rows = case.objects.iter().flat_map(|object| [Some(&object.row), object.location.as_ref()]).flatten();
    let docs: HashSet<DocId> = world.edit(|project| {
        let banks = project.parts.get::<ParamBanks>().unwrap();
        let doc = |row: &String| banks.primary.get(&format!("{}_{MAP}", row.split(' ').next()?)).map(|doc| doc.id);
        rows.filter_map(doc).chain([map_doc]).collect()
    });
    assert_eq!(docs.len(), 7);
    let listed: HashSet<DocId> = serde_json::from_value(list["docs"].clone()).unwrap();
    assert_eq!(listed, docs);
}

// Cases that no fixture has

/// A map with these parts, regions or events, each a kind and a name.
fn small_map(game: ProjectType, entries: &[(&str, &str, &str)]) -> (Project, Vec<u32>) {
    let mut file = MapFile::new(game).unwrap();
    for (list, kind, name) in entries {
        let param: &mut dyn MsbParam = match *list {
            "Part" => file.parts_mut(),
            "Region" => file.regions_mut(),
            _ => file.events_mut(),
        };
        let kind = param.kinds().iter().position(|known| known.name == *kind).unwrap();
        let index = param.len();
        let entry = ObjectValue::new(param.describe_kind(kind).unwrap());
        param.insert(index, &entry).unwrap();
        param.entry_mut(index).unwrap().set_name((*name).into());
    }
    let mut project = new_project();
    open(&mut project, MAP, file);
    let objects = map(&project).objects().to_vec();
    (project, objects)
}

fn uses(project: &Project, target: u32) -> Vec<String> {
    let map = map(project);
    let text = |found: &Use| format!("{}={}", use_text(map, found), found.name);
    references_to(map, &[target]).iter().map(text).collect()
}

/// Renames objects, with what refers to them.
fn rename(project: &mut Project, names: &[(u32, &str)]) -> Result<()> {
    let names = names.iter().map(|(id, name)| (*id, (*name).to_owned())).collect();
    if let Some(step) = actions::rename(project, names, true)? {
        step.run(project)?;
    }
    Ok(())
}

#[test]
fn references_mean_one_object() {
    let entries = [
        ("Part", "Enemy", "c0000"),
        ("Part", "Enemy", "c0001"),
        ("Part", "Collision", "h000000"),
        ("Region", "Other", "inner"),
        ("Region", "Other", "outer"),
        ("Event", "PatrolInfo", "path"),
        ("Event", "PatrolInfo", "path"),
        ("Event", "Talk", "path"),
        ("Event", "Talk", "ride"),
    ];
    let (mut project, objects) = small_map(ProjectType::SDT, &entries);
    let [first, second, collision, inner, outer, path, other_path, talk, ride] = objects[..] else { panic!() };
    // The game ignores case
    set(&mut project, first, "CollisionPartName", "H000000");
    set(&mut project, first, "WalkRouteName", "path");
    set(&mut project, second, "WalkRouteName", "path {2}");
    set(&mut project, outer, "Shape", Shape::Composite { children: Default::default() }.get());
    set(&mut project, outer, "Shape.Children[3].RegionName", "inner");
    let meant = [collision, inner, path, other_path, talk].map(|id| uses(&project, id));
    let expected = [
        vec!["0 CollisionPartName 2=H000000"],
        vec!["4 Shape.Children[3].RegionName 3=inner"],
        vec!["0 WalkRouteName 5=path"],
        vec!["1 WalkRouteName 6=path {2}"],
        // The numbers are those of one kind
        vec![],
    ];
    assert_eq!(meant, expected);
    let found = References::of(map(&project));
    assert_eq!(found.from(second), [Reference { name: "path {2}".into(), targets: vec![other_path] }]);
    // To show, all that have the name count
    assert_eq!(found.from(first)[1].targets, [path, other_path, talk]);
    assert_eq!((found.to(path), found.to(other_path)), (&[first][..], &[first, second][..]));

    rename(&mut project, &[(collision, "h000001"), (inner, "inside")]).unwrap();
    assert_eq!(uses(&project, collision), ["0 CollisionPartName 2=h000001"]);
    assert_eq!(uses(&project, inner), ["4 Shape.Children[3].RegionName 3=inside"]);
    // The one that had a number is the only one now
    rename(&mut project, &[(path, "way")]).unwrap();
    assert_eq!(
        [uses(&project, path), uses(&project, other_path)],
        [["0 WalkRouteName 5=way"], ["1 WalkRouteName 6=path"]]
    );
    // Without an event of the kind that is meant it is any other with the name, as in the C#
    set(&mut project, first, "WalkRouteName", "ride");
    assert_eq!(uses(&project, ride), ["0 WalkRouteName 8=ride"]);
}

/// What each field means, with the places that the objects have in the saved file.
fn meanings(map: &OpenMap) -> BTreeMap<(usize, String), usize> {
    let kind = |id: &u32| map.entity(*id).map(|entity| (entity.kind(), entity.entry().unwrap().kind_index())).unwrap();
    let mut objects = map.objects().to_vec();
    objects.sort_by_key(kind);
    let place = |id| objects.iter().position(|other| *other == id).unwrap();
    let uses = references_from(map, map.objects());
    uses.into_iter().map(|found| ((place(found.object), found.path.to_string()), place(found.target))).collect()
}

fn to_file(map: &OpenMap) -> MapFile {
    let mut file = map.rest().as_ref().clone();
    map.entries().for_each(|(.., entry)| file.add_entry(entry).unwrap());
    file
}

/// Gives half of the fields with references a name, if the file can be saved with it.
fn refer(project: &mut Project, dice: &mut Dice) {
    let mut fields = Vec::new();
    for (id, _, entry) in map(project).entries() {
        sb_fields::walk(entry, &mut |path, field, _| {
            let ty = field.attribute("MSBReference").and_then(|attribute| attribute.arg("ReferenceType"));
            if ty.is_some_and(|ty| !ty.ends_with("+Model")) {
                fields.push((id, path.to_string()));
            }
        });
    }
    for (id, path) in fields {
        if dice.below(2) == 0 {
            let number = if dice.below(4) == 0 { " {2}" } else { "" };
            set(project, id, &path, format!("n{}{number}", dice.below(5)));
            if !to_file(map(project)).missing_references().unwrap().is_empty() {
                set(project, id, &path, Value::Null);
            }
        }
    }
}

#[test]
fn references_mean_the_same_in_the_saved_file_after_a_rename() {
    let (mut followed, mut refused) = (0, 0);
    // The files of The Duskbloods don't have all names
    for name in ["DES", "DS1", "DS2S", "BB", "DS3", "SDT", "ER", "NR", "AC6"] {
        let game = game(name);
        for seed in 0..25 {
            let mut dice = Dice(seed);
            let mut file = MapFile::new(game).unwrap();
            for number in 0..18 {
                let index = number % 6;
                // Some have the name of another
                let name = format!("n{}", index % 5);
                let list: &mut dyn MsbParam = match number / 6 {
                    0 => file.parts_mut(),
                    1 => file.regions_mut(),
                    _ => file.events_mut(),
                };
                let kind = dice.below(list.kinds().len() as u32) as usize;
                list.insert(index, &ObjectValue::new(list.describe_kind(kind).unwrap())).unwrap();
                list.entry_mut(index).unwrap().set_name(name);
            }
            let mut project = new_project();
            open(&mut project, MAP, file);
            refer(&mut project, &mut dice);
            let before = meanings(map(&project));
            for round in 0..4 {
                let objects = map(&project).objects().to_vec();
                // Few names, so that others have them, also in another case or as one with a number
                let mut one =
                    || (objects[dice.below(18) as usize], ["a", "A", "n0", "n0 {2}", "n1"][dice.below(5) as usize]);
                let names = [one(), one()];
                let names = if names[0].0 == names[1].0 { &names[..1] } else { &names[..] };
                let context = format!("{name} {seed} {round}: {names:?}");
                let result = rename(&mut project, names);
                followed += usize::from(result.is_ok());
                if let Err(error) = result {
                    assert_eq!(error.code, ErrorCode::Refused, "{context}");
                    refused += 1;
                }
                assert_eq!(meanings(map(&project)), before, "{context}");
                let mut saved = new_project();
                let data = to_file(map(&project)).to_bytes().unwrap_or_else(|error| panic!("{context}: {error:?}"));
                open(&mut saved, MAP, MapFile::read(game, &data, &ReadOptions::default()).unwrap());
                assert_eq!(meanings(map(&saved)), before, "{context}");
            }
        }
    }
    assert!(followed > 500 && refused > 20, "{followed} {refused}");
}

#[test]
fn a_name_that_several_have_means_what_it_does_in_the_saved_file() {
    // Those of one kind are saved together, in the order of the kinds
    let entries =
        [("Part", "Asset", "a"), ("Part", "MapPiece", "a"), ("Part", "Enemy", "e"), ("Part", "MapPiece", "a")];
    let (mut project, objects) = small_map(ProjectType::ER, &entries);
    set(&mut project, objects[2], "CollisionPartName", "a");
    assert_eq!(references_from(map(&project), &objects)[0].target, objects[1]);
    // Dark Souls II means the last, and only with the exact name
    let entries = [
        ("Part", "Collision", "a"),
        ("Part", "Collision", "a"),
        ("Part", "Collision", "A"),
        ("Part", "ConnectCollision", "c"),
    ];
    let (mut project, objects) = small_map(ProjectType::DS2S, &entries);
    set(&mut project, objects[3], "CollisionName", "a");
    assert_eq!(references_from(map(&project), &objects)[0].target, objects[1]);
    rename(&mut project, &[(objects[0], "b")]).unwrap();
    assert_eq!(uses(&project, objects[1]), ["3 CollisionName 1=a"]);
    assert_eq!(rename(&mut project, &[(objects[2], "a")]).unwrap_err().code, ErrorCode::Refused);
    rename(&mut project, &[(objects[1], "A")]).unwrap_err();
    rename(&mut project, &[(objects[1], "B")]).unwrap();
    assert_eq!(uses(&project, objects[1]), ["3 CollisionName 1=B"]);
}

#[test]
fn a_reference_that_nothing_could_keep_is_refused() {
    let entries = [
        ("Part", "Collision", "h1"),
        ("Part", "Enemy", "c0000"),
        ("Event", "PatrolInfo", "path"),
        ("Event", "PatrolInfo", "path"),
        ("Event", "PatrolInfo", "way"),
    ];
    let (mut project, objects) = small_map(ProjectType::DS3, &entries);
    let [collision, enemy, path, other_path, way] = objects[..] else { panic!() };
    set(&mut project, enemy, "CollisionName", "h1");
    set(&mut project, enemy, "WalkRouteName", "path {2}");
    let refused = |project: &mut Project, id: u32, new: &str, name: &str| {
        let before = map(project).name_of(id).into_owned();
        let error = rename(project, &[(id, new)]).unwrap_err();
        assert_eq!(error.code, ErrorCode::Refused);
        assert!(error.message.contains("c0000") && error.message.contains(name), "{}", error.message);
        assert_eq!(map(project).name_of(id), before);
    };
    // Parts have no numbers, and need a name
    refused(&mut project, collision, "", "\"\"");
    // The number of the second would be the name of the third
    refused(&mut project, way, "path {2}", "path");
    assert_eq!(uses(&project, other_path), ["1 WalkRouteName 3=path {2}"]);
    // An event without a name still has a number
    rename(&mut project, &[(other_path, "")]).unwrap();
    assert_eq!(uses(&project, other_path), ["1 WalkRouteName 3= {1}"]);
    assert!(uses(&project, path).is_empty());

    // The events of newer games have no numbers, so only the first with a name can be meant
    let entries = [("Part", "Enemy", "c0000"), ("Event", "PatrolInfo", "path"), ("Event", "PatrolInfo", "path")];
    let (mut project, objects) = small_map(ProjectType::ER, &entries);
    set(&mut project, objects[0], "WalkRouteName", "path");
    let step = actions::reorder(&project, &objects[2..], actions::Direction::Up).unwrap().unwrap();
    assert_eq!(step.run(&mut project).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(map(&project).objects(), objects);
    assert_eq!(uses(&project, objects[1]), ["0 WalkRouteName 1=path"]);
}

#[test]
fn references_are_kept_until_the_map_changes() {
    let entries = [("Part", "Collision", "h1"), ("Part", "Enemy", "c1"), ("Part", "Enemy", "c2")];
    let (mut project, objects) = small_map(ProjectType::ER, &entries);
    let before = References::of(map(&project));
    assert!(Arc::ptr_eq(&before, &References::of(map(&project))) && before.to(objects[0]).is_empty());
    for enemy in &objects[1..] {
        set(&mut project, *enemy, "CollisionPartName", "h1");
    }
    assert_eq!(References::of(map(&project)).to(objects[0]), &objects[1..]);
    edit(&mut project).remove(&objects[1..2]).unwrap();
    let after = References::of(map(&project));
    assert_eq!((after.to(objects[0]), after.from(objects[1])), (&objects[2..], &[][..]));
}

/// Turned around one axis after another, for row vectors.
fn turned(axes: [(Vector3, f32); 3]) -> Matrix4x4 {
    let turn = |(axis, angle)| Matrix4x4::from_quaternion(Quaternion::from_axis_angle(axis, angle));
    let [first, second, third] = axes.map(turn);
    first * second * third
}

fn assert_near(actual: Matrix4x4, expected: Matrix4x4) {
    for (a, b) in actual.rows().into_iter().zip(expected.rows()) {
        assert!((a - b).length() < 1e-5, "{actual:?} {expected:?}");
    }
}

/// An object as no file of a map has one, but a model.
fn turned_object(attributes: &[&'static str]) -> ObjectValue {
    let field = |name: &'static str, attributes: &[&'static str]| sb_fields::FieldDesc {
        name: name.into(),
        ty: FieldType::Vector3,
        default: Vector3::ZERO.into(),
        attributes: attributes
            .iter()
            .map(|name| sb_fields::Attribute { name: (*name).into(), args: Vec::new().into() })
            .collect(),
        access: sb_fields::Access::ReadWrite,
    };
    let ty = TypeDesc {
        name: "Turned".into(),
        variant_of: None,
        fields: vec![field("Position", &[]), field("Rotation", attributes)],
    };
    ObjectValue::new(sb_fields::TypeRef::Shared(Arc::new(ty)))
}

#[test]
fn angles_are_those_that_a_field_has() {
    let (x, y, z) = (Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z);
    let degrees = 180.0 / std::f32::consts::PI;
    let cases: [(&[&str], f32); 4] = [
        (&[], degrees),
        (&["RotationRadians"], 1.0),
        (&["RotationXZY"], degrees),
        (&["RotationRadians", "RotationXZY"], 1.0),
    ];
    let mut project = new_project();
    open(&mut project, MAP, MapFile::new(ProjectType::ER).unwrap());
    let root = map(&project).root();
    for (attributes, unit) in cases {
        let object = (EntityKind::Light, EntityData::object(turned_object(attributes)));
        let id = insert(&mut project, root, [object])[0];
        for angles in [Vector3::new(0.3, -1.2, 0.9), Vector3::new(-1.1, 2.9, -0.4), Vector3::new(0.0, 1.0, 0.0)] {
            set(&mut project, id, "Rotation", angles * unit);
            let places = Places::new(map(&project), None);
            let local = places.local_transform(id).unwrap();
            let expected = turned([(x, angles.x), (z, angles.z), (y, angles.y)]);
            assert_near(local.matrix(), expected);
            let changes = places.transform_changes(id, &local, true).unwrap();
            let [position, rotation] = &changes[..] else { panic!("{changes:?}") };
            assert_eq!((position.path.to_string(), &position.value), ("Position".into(), &Vector3::ZERO.into()));
            let Value::Vector3(written) = rotation.value else { panic!("{rotation:?}") };
            assert!((written - angles * unit).length() < 1e-3, "{attributes:?}: {written:?} {angles:?}");
        }
    }
}

#[test]
fn an_event_with_another_rotation() {
    // A single angle, which the C# takes for three and fails. The position isn't one of the object
    let (mut project, objects) = small_map(ProjectType::AC6, &[("Event", "MapOffset", "offset")]);
    set(&mut project, objects[0], "Translation", Vector3::new(1.0, 2.0, 3.0));
    set(&mut project, objects[0], "Rotation", 90.0_f32);
    let places = Places::new(map(&project), None);
    assert_eq!(places.local_transform(objects[0]).unwrap(), Transform::default());
    assert!(places.transform_changes(objects[0], &Transform::default(), true).unwrap().is_empty());
}

#[test]
fn a_parent_that_hardly_moves_changes_nothing() {
    let (project, objects) = small_map(ProjectType::ER, &[("Part", "Asset", "AEG1")]);
    let places = Places::new(map(&project), None);
    let moved = |by: f32| {
        let new = Matrix4x4::from_translation(Vector3::new(by, 0.0, 0.0));
        places.stay_in_world(objects[0], &Matrix4x4::IDENTITY, &new).unwrap().pop().map(|change| change.value)
    };
    assert_eq!(moved(0.000_09), None);
    assert_eq!(moved(0.000_11), Some(Vector3::new(-0.000_11, 0.0, 0.0).into()));
}

#[test]
fn objects_that_are_gone() {
    let (mut project, objects) = small_map(ProjectType::ER, &[("Part", "Asset", "AEG1"), ("Part", "Asset", "AEG2")]);
    edit(&mut project).remove(&objects[..1]).unwrap();
    let map = map(&project);
    let places = Places::new(map, None);
    let gone = objects[0];
    let errors = [
        places.local_transform(gone).unwrap_err(),
        places.world_matrix(gone).unwrap_err(),
        places.project_gizmo_delta(gone, &Transform::default(), &Transform::default()).unwrap_err(),
        places.transform_changes(gone, &Transform::default(), true).unwrap_err(),
        places.keep_world(&[(gone, Matrix4x4::IDENTITY)]).unwrap_err(),
        map.type_name(gone).unwrap_err(),
    ];
    assert!(errors.iter().all(|error| error.code == ErrorCode::NotFound), "{errors:?}");
    assert_eq!((places.name(gone), places.property(gone, "Name")), ("".into(), None));
    assert!(references_to(map, &[gone]).is_empty() && references_from(map, &[gone]).is_empty());
    assert_eq!(asset_by_id(map, "0"), Some(objects[1]));
}

#[test]
fn a_large_map() {
    const COUNT: usize = 20_000;
    let mut file = MapFile::new(ProjectType::ER).unwrap();
    let parts = file.parts_mut();
    let kinds: &[&str] = &["Asset", "Enemy", "Collision", "MapPiece"];
    let kinds = kinds.iter().map(|name| parts.kinds().iter().position(|kind| kind.name == *name).unwrap());
    let new: Vec<_> = kinds.map(|kind| ObjectValue::new(parts.describe_kind(kind).unwrap())).collect();
    for index in 0..COUNT {
        parts.insert(index, &new[index % new.len()]).unwrap();
        parts.entry_mut(index).unwrap().set_name(format!("part_{index:05}"));
    }
    let mut project = new_project();
    open(&mut project, MAP, file);
    let objects = map(&project).objects().to_vec();
    for index in (1..COUNT).step_by(4) {
        set(&mut project, objects[index], "CollisionPartName", format!("part_{:05}", index + 1));
    }
    let map = map(&project);
    let time = |what: &str, run: &mut dyn FnMut()| {
        let start = Instant::now();
        run();
        println!("{what}: {:?}", start.elapsed());
        // Only a release build says something about the time
        assert!(cfg!(debug_assertions) || start.elapsed().as_millis() < 50, "{what}");
    };
    time("references", &mut || drop(References::of(map)));
    time("uses of one", &mut || assert_eq!(references_to(map, &objects[2..3]).len(), 1));
    time("uses of all", &mut || assert_eq!(references_to(map, &objects).len(), COUNT / 4));
    time("transforms", &mut || {
        let places = Places::new(map, None);
        assert!(objects.iter().all(|id| places.world_matrix(*id).unwrap() == Matrix4x4::IDENTITY));
    });
    time("shown names", &mut || {
        let places = Places::new(map, None);
        assert_eq!(objects.iter().map(|id| places.shown_name(*id).len()).sum::<usize>(), COUNT * 10);
    });
    assert_eq!(References::of(map).to(objects[2]), [objects[1]]);
}

// What the page asks for

fn names_in(rows: &Json) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|row| row["cells"][0].as_str().unwrap_or("gone")).collect()
}

#[test]
fn the_page_gets_objects_and_their_references() {
    let world = World::new(&fixture::<NamesOf<String>>("names/er"), false);
    let (doc, ids) = world.edit(|project| {
        open(project, MAP, one_of_each(ProjectType::ER));
        let ids = ["Enemy", "Collision", "Treasure"].map(|kind| first_of(map(project), kind));
        for (id, name) in ids.iter().zip(["c9990_9000", "h000000", ""]) {
            set(project, *id, "Name", name);
        }
        set(project, ids[0], "ModelName", "c9990");
        set(project, ids[0], "CollisionPartName", "h000000");
        set(project, ids[0], "Position", Vector3::new(1.0, 2.0, 3.0));
        set(project, ids[0], "Rotation", Vector3::new(0.0, 45.0, 0.0));
        set_row(project, ids[2], 200);
        (map(project).id(), ids)
    });
    let [enemy, collision, treasure] = ids;

    let info = world.call("map/entities/info", json!({ "objects": [enemy, 9_999_999, treasure] })).unwrap();
    assert_eq!(info.as_array().unwrap().len(), 2);
    let root = world.edit(|project| map(project).root());
    let expected = json!({
        "id": enemy, "kind": "Part", "typeName": "Enemy", "role": "Enemy", "name": "c9990_9000",
        "shownName": "c9990_9000", "alias": "Characters 名", "parent": root,
    });
    assert_eq!(info[0], expected);
    assert_eq!((&info[1]["alias"], &info[1]["name"]), (&json!("lot 200 名"), &json!("")));
    assert_eq!(info[1]["shownName"], "Entry 0");

    let transform = world.call("map/entities/transform", json!({ "object": enemy })).unwrap();
    assert_eq!((&transform["position"], &transform["scale"]), (&json!([1.0, 2.0, 3.0]), &json!([1.0, 1.0, 1.0])));
    assert!((transform["rotation"][1].as_f64().unwrap() - 45.0).abs() < 1e-4, "{transform}");
    assert_eq!((&transform["world"][3], &transform["isPlaced"]), (&json!([1.0, 2.0, 3.0, 1.0]), &json!(true)));
    let transform = world.call("map/entities/transform", json!({ "object": treasure })).unwrap();
    assert_eq!(transform["isPlaced"], false);

    let references = |object| world.call("map/entities/references", json!({ "object": object })).unwrap();
    let from = references(enemy);
    assert_eq!((&from["from"][0]["name"], &from["to"]), (&json!("h000000"), &json!([])));
    assert_eq!(from["from"][0]["objects"][0]["id"], collision);
    assert_eq!(references(collision)["to"][0]["shownName"], "c9990_9000");
    let uses = world.call("map/entities/uses", json!({ "object": collision })).unwrap();
    let expected = json!({ "object": enemy, "path": "CollisionPartName", "name": "h000000", "target": collision });
    assert_eq!(uses, json!({ "from": [], "to": [expected] }));
    let gone = world.call("map/entities/uses", json!({ "object": 9_999_999 })).unwrap_err();
    assert_eq!(gone.code, ErrorCode::NotFound);

    let list = |args: Json| world.call("list/open", json!({ "source": "map/entities", "args": args }));
    let count = |args| list(args).unwrap()["count"].as_u64().unwrap() as usize;
    let objects = world.edit(|project| map(project).objects().to_vec());
    assert_eq!(count(json!({ "map": doc })), objects.len());
    assert_eq!(count(json!({ "map": doc, "kinds": [] })), 0);
    assert!(list(json!({ "map": 9_999_999 })).is_err() && list(json!({})).is_err());
    let parts = list(json!({ "map": doc, "kinds": ["Part"] })).unwrap();
    // Names and aliases come from these params
    let params = world.edit(|project| {
        let banks = project.parts.get::<ParamBanks>().unwrap();
        ["NpcParam", "ItemLotParam_map"].map(|name| banks.primary.get(name).unwrap().id)
    });
    assert_eq!(parts["docs"], json!([doc, params[0], params[1]]));

    let window = || world.call("list/window", json!({ "list": parts["list"], "first": 0, "count": 100 })).unwrap();
    let row = |rows: &Json, id: u32| rows.as_array().unwrap().iter().find(|row| row["id"] == id).unwrap().clone();
    let rows = window()["rows"].clone();
    let expected = json!(["c9990_9000", "Characters 名", "Enemy", "c9990_9000"]);
    assert_eq!((&row(&rows, enemy)["cells"], &row(&rows, enemy)["selected"]), (&expected, &json!(false)));
    let one = json!({ "list": parts["list"], "rows": { "kind": "One", "id": enemy }, "mode": "Replace" });
    world.call("list/select", one).unwrap();
    assert_eq!(row(&window()["rows"], enemy)["selected"], true);
    let selected = |project: &mut Project| project.parts.get::<MapViews>().unwrap().get(0).unwrap().objects().to_vec();
    assert_eq!(world.edit(selected), [enemy]);

    world.edit(|project| drop(edit(project).remove(&[enemy]).unwrap()));
    assert!(names_in(&window()["rows"]).contains(&"gone"));
}
