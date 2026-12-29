//! `tests/fixtures/collision_world` is made by `parity-app/Generators/MaptoolsCollisionWorld.cs`.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use common::{add, msb};
use ed_map::havok_banks::{read_files, replace_files, NewContent};
use ed_map::session::{history, load_map, FileKind, LoadOptions, MapSession};
use ed_maptools::collision_world::reader::*;
use ed_maptools::collision_world::*;
use sb_containers::binder::FileFlags;
use sb_containers::{compress, BinderFile, Bnd4, Bxf4, DcxType, ReadOptions};
use sb_contract::*;
use sb_edit::Edit;
use sb_fields::Value as Field;
use sb_io::{Matrix4x4, SoulsFile, Vector3};
use sb_maps::read::MapFile;
use sb_settings::settings::HavokCollisionType;
use sb_settings::Settings;
use serde::Deserialize;

/// As in the generator.
struct Hash(u32);

impl Hash {
    fn new() -> Self {
        Self(2_166_136_261)
    }

    fn int(&mut self, value: u32) -> &mut Self {
        self.0 = value.to_le_bytes().iter().fold(self.0, |hash, b| (hash ^ u32::from(*b)).wrapping_mul(16_777_619));
        self
    }

    fn bool(&mut self, value: bool) -> &mut Self {
        self.int(value.into())
    }

    fn float(&mut self, value: f32) -> &mut Self {
        self.int(if value == 0.0 { 0 } else { value.to_bits() })
    }

    fn point(&mut self, value: Vector3) -> &mut Self {
        self.float(value.x).float(value.y).float(value.z)
    }

    fn hit(&mut self, set: &CollisionSet, hit: &Hit) -> &mut Self {
        let mesh = set.meshes().iter().position(|mesh| Arc::ptr_eq(mesh, &hit.mesh)).unwrap();
        self.int(mesh as u32).int(hit.triangle as u32).float(hit.distance);
        self.point(hit.point).point(hit.normal).int(hit.material)
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct World {
    meshes: Vec<Mesh>,
    trees: Vec<String>,
    rays: Results,
    contacts: Results,
    spots: Results,
    walks: Vec<Results>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mesh {
    points: String,
    materials: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Results {
    input: String,
    results: String,
}

impl Results {
    /// Compares what `make` gives for each `N` floats of the input.
    fn check<const N: usize>(&self, name: &str, skip: usize, mut make: impl FnMut(usize, &[f32; N]) -> String) {
        let input = floats(&self.input);
        let made: Vec<_> = input[skip..].as_chunks::<N>().0.iter().enumerate().map(|(i, x)| make(i, x)).collect();
        let expected: Vec<_> = self.results.split(' ').collect();
        assert_eq!(made.len(), expected.len(), "{name}");
        let wrong: Vec<_> = (0..made.len()).filter(|i| made[*i] != expected[*i]).collect();
        assert!(wrong.is_empty(), "{name}: {} of {} differ, from {:?}", wrong.len(), made.len(), &wrong[..1]);
    }
}

fn floats(text: &str) -> Vec<f32> {
    BASE64_STANDARD.decode(text).unwrap().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

fn points(text: &str) -> Vec<Vector3> {
    floats(text).as_chunks::<3>().0.iter().map(|[x, y, z]| Vector3::new(*x, *y, *z)).collect()
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/collision_world")
}

fn load<T: for<'a> Deserialize<'a>>(name: &str) -> T {
    serde_json::from_slice(&fs::read(folder().join(name)).unwrap()).unwrap()
}

fn mesh(triangles: &Triangles) -> Arc<CollisionMesh> {
    Arc::new(CollisionMesh {
        kind: MeshKind::Map,
        map: DocId(1),
        part: 1,
        part_name: String::new(),
        source: String::new(),
        world: Matrix4x4::IDENTITY,
        tree: TriangleTree::new(triangles),
    })
}

fn worlds() -> Vec<(World, CollisionSet)> {
    let world = |i| {
        let world: World = load(&format!("world_{i}.json"));
        let triangles = |mesh: &Mesh| Triangles {
            points: points(&mesh.points),
            materials: mesh.materials.split(' ').map(|m| m.parse::<i32>().unwrap() as u32).collect(),
        };
        let set = world.meshes.iter().map(|part| mesh(&triangles(part))).collect();
        (world, set)
    };
    (0..6).map(world).collect()
}

fn settings() -> [MoveSettings; 3] {
    let default = MoveSettings::default();
    [
        default,
        MoveSettings { slides_are_steep: false, max_slope: 1.2_f32.cos(), step_height: 0.6, ..default },
        MoveSettings {
            run_speed: 20.0,
            gravity: 9.8,
            jump_height: 3.0,
            max_fall_speed: 12.0,
            air_acceleration: 40.0,
            ..default
        },
    ]
}

#[test]
fn rays_and_contacts_are_those_of_csharp() {
    for (i, (world, set)) in worlds().iter().enumerate() {
        for (mesh, expected) in set.meshes().iter().zip(&world.trees) {
            let tree = &mesh.tree;
            let mut hash = Hash::new();
            let (min, max) = tree.bounds();
            hash.int(tree.len() as u32).int(tree.node_count() as u32).point(min).point(max);
            for corner in (0..tree.len()).flat_map(|t| tree.triangle(t)) {
                hash.point(corner);
            }
            for t in 0..tree.len() {
                hash.int(tree.material(t)).point(tree.normal(t));
            }
            assert_eq!(hash.to_string(), *expected, "world {i}");
        }
        world.rays.check::<9>(&format!("rays of world {i}"), 0, |_, [x, y, z, a, b, c, reach, ..]| {
            let hit = set.ray_cast(Vector3::new(*x, *y, *z), Vector3::new(*a, *b, *c), *reach);
            hit.map(|hit| Hash::new().hit(set, &hit).to_string()).unwrap_or_default()
        });
        world.contacts.check::<6>(&format!("contacts of world {i}"), 0, |i, [radius, height, x, y, z, slope]| {
            let capsule = Capsule::new(*radius, *height);
            let feet = Vector3::new(*x, *y, *z);
            let mut hash = Hash::new();
            hash.bool(capsule.overlaps(set, feet, 0.02));
            let (pushed, is_free) = capsule.depenetrate(set, feet, 0.02, 1 + i % 8);
            hash.bool(is_free).point(pushed);
            let ground = |without_slides| Contacts::Ground { slope: *slope, without_slides };
            for contacts in [Contacts::All, ground(false), ground(true)] {
                let contact = capsule.deepest(set, feet, 0.02, contacts);
                hash.bool(contact.is_some());
                if let Some(Contact { depth, normal, face, point, material }) = contact {
                    hash.float(depth).point(normal).point(face).point(point).int(material);
                }
            }
            hash.to_string()
        });
        world.spots.check::<6>(&format!("spots of world {i}"), 0, |i, [x, y, z, a, b, c]| {
            let (eye, direction) = (Vector3::new(*x, *y, *z), Vector3::new(*a, *b, *c));
            let spot = find_standing_spot(set, &Capsule::new(0.35, 1.7), &settings()[i % 3], eye, direction, 100.0);
            let mut hash = Hash::new();
            hash.bool(spot.is_some());
            if let Some(StandingSpot { target, feet }) = spot {
                hash.hit(set, &target).bool(feet.is_some());
                if let Some(feet) = feet {
                    hash.point(feet);
                }
            }
            hash.to_string()
        });
    }
}

#[test]
fn walks_are_those_of_csharp() {
    for (w, (world, set)) in worlds().iter().enumerate() {
        for (i, walk) in world.walks.iter().enumerate() {
            let start = floats(&walk.input);
            let start = Vector3::new(start[0], start[1], start[2]);
            let mut player = Controller::new(Capsule::new(if i == 4 { 0.15 } else { 0.35 }, 1.7), settings()[i % 3]);
            player.kill_height = -30.0;
            player.place(start);
            walk.check::<7>(&format!("walk {i} of world {w}"), 3, |_, [mx, mz, fx, fy, fz, flags, frame]| {
                let mut hash = Hash::new();
                let has = |flag| *flags as u32 & flag != 0;
                if has(8) {
                    let is_flying = !player.is_flying();
                    hash.bool(player.set_flying(set, is_flying));
                }
                for step in 0..20 {
                    let input = Input {
                        walk: Vector3::new(*mx, 0.0, *mz),
                        fly: Vector3::new(*fx, *fy, *fz),
                        run: has(1),
                        jump: has(2) && step % 7 == 0,
                        rise: has(4),
                    };
                    match *frame {
                        0.0 => player.step(set, input),
                        frame => player.update(set, input, frame),
                    }
                    hash.point(player.feet()).point(player.velocity());
                    hash.bool(player.ground().is_some()).point(player.shown_feet());
                    if let Some(ground) = player.ground() {
                        hash.point(ground.normal).int(ground.material);
                    }
                }
                hash.int(player.steps_up() as u32).bool(player.has_fallen_out()).bool(player.is_flying());
                if player.has_fallen_out() {
                    player.place(start);
                }
                hash.to_string()
            });
        }
    }
}

#[test]
fn a_player_that_stops_flying_has_to_land_before_a_jump() {
    let ground = Triangles {
        points: vec![Vector3::new(-9.0, 0.0, -9.0), Vector3::new(0.0, 0.0, 9.0), Vector3::new(9.0, 0.0, -9.0)],
        materials: vec![0],
    };
    let set: CollisionSet = [mesh(&ground)].into_iter().collect();
    let mut player = Controller::new(Capsule::new(0.35, 1.7), MoveSettings::default());
    player.place(Vector3::new(0.0, 3.0, 0.0));
    assert!(player.set_flying(&set, true) && player.set_flying(&set, false));
    let jump = Input { jump: true, ..Input::default() };
    player.step(&set, jump);
    assert!(player.velocity().y < 0.0);

    for _ in 0..90 {
        player.step(&set, Input::default());
    }
    assert!(player.ground().is_some());
    player.step(&set, jump);
    assert!(player.velocity().y > 0.0);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Files {
    files: BTreeMap<String, String>,
    sources: Vec<String>,
    names: BTreeMap<String, String>,
    slides: Vec<u32>,
}

fn collision_file(name: &str) -> Vec<u8> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sb-collision/tests/fixtures/shapes");
    fs::read(folder.join(format!("{name}.hkx"))).unwrap()
}

fn game(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| format!("{game:?}").eq_ignore_ascii_case(name)).unwrap()
}

#[test]
fn files_have_the_triangles_of_csharp() {
    let expected: Files = load("files.json");
    for (name, expected) in &expected.files {
        let read = |_: &str| Some(collision_file(name));
        let mut errors = 0;
        let game = game(name.split('_').next().unwrap());
        let triangles = read_loose(&read, game, "a.hkx", &ReadOptions::default(), &mut |_| errors += 1).unwrap();
        let mut hash = Hash::new();
        for point in &triangles.points {
            hash.point(*point);
        }
        for material in &triangles.materials {
            hash.int(*material);
        }
        let mut materials = triangles.materials.clone();
        materials.sort_unstable();
        materials.dedup();
        assert_eq!(format!("{} {} {errors} {hash}", triangles.len(), materials.len()), *expected, "{name}");
    }
    for expected in &expected.sources {
        let game = game(expected.split(' ').next().unwrap());
        let source = map_source(game, "m31_05_00_01", "h001234", 'l').unwrap();
        let entry = source.entry.map(|entry| format!(" {entry}")).unwrap_or_default();
        assert_eq!(format!("{game:?} {}{entry}", source.path), *expected);
    }
    for (name, expected) in &expected.names {
        assert_eq!(normalize_name(name), *expected, "{name}");
    }
    let slides = [0, 100, 401, 512, 1450, 2500, NO_MATERIAL].into_iter().filter(|material| is_slide(*material));
    assert_eq!(slides.collect::<Vec<_>>(), expected.slides);
}

const MAP: &str = "m10_00_00_00";

fn binder(files: &[(&str, Vec<u8>)]) -> Vec<BinderFile> {
    let file = |(id, (name, data)): (i32, &(&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id, Some((*name).to_owned()), data.clone())
    };
    (0..).zip(files).map(file).collect()
}

/// A map with four collision parts and three assets, of which some have collision.
struct Open {
    world: common::World,
    map: DocId,
}

impl Open {
    fn new() -> Self {
        let mut map = MapFile::new(ProjectType::ER).unwrap();
        let text = |value: &str| Field::String(value.to_owned());
        let place = |x: f32| ("Position", Vector3::new(x, 0.0, 0.0).into());
        for (model, filter, x) in
            [("h000100", 8, 0.0), ("h000200", 9, 0.0), ("h000300", 8, 1000.0), ("h000400", 8, 0.0)]
        {
            let fields = vec![("ModelName", text(model)), ("HitFilterID", Field::U8(filter)), place(x)];
            add(map.parts_mut(), "Collision", model, fields);
        }
        for (kind, name, x) in [
            ("Asset", "AEG001_001_9000", 2000.0),
            ("Asset", "AEG001_001_9001", 3000.0),
            ("Asset", "AEG001_002_9000", 0.0),
            ("DummyAsset", "AEG001_001_9002", 4000.0),
        ] {
            add(map.parts_mut(), kind, name, vec![("ModelName", text(&name[..10])), place(x)]);
        }
        map.rebuild_models(MAP);

        let layer = |letter: char, numbers: &[&str]| {
            // MapHavokBanks.cs uses a single folder and keeps both suffixes in the editable file name.
            let names: Vec<_> = numbers.iter().map(|n| format!("{MAP}\\{letter}10_00_00_00_{n}.hkx.dcx")).collect();
            let mode = if letter == 'l' { DcxType::DcxDflt11000_44_9 } else { DcxType::DcxDflt10000_24_9 };
            let packed = compress(&collision_file("er"), mode).unwrap();
            let files: Vec<_> = names.iter().map(|name| (name.as_str(), packed.clone())).collect();
            let (header, data) = Bxf4 { files: binder(&files), ..Bxf4::default() }.write().unwrap();
            let path = format!("map/m10/{MAP}/{letter}10_00_00_00.hkx");
            [(format!("{path}bhd"), header), (format!("{path}bdt"), data)]
        };
        let asset =
            Bnd4 { files: binder(&[("N:\\GR\\AEG001_001_L.hkx", collision_file("er_new"))]), ..Bnd4::default() };
        let mut files = vec![
            msb(MAP, &map),
            ("asset/aeg/aeg001/aeg001_001_l.geomhkxbnd.dcx".to_owned(), asset.to_bytes().unwrap()),
        ];
        files.extend(layer('l', &["000100", "000200"]));
        files.extend(layer('h', &["000100", "000300"]));
        files.extend(layer('f', &["000100"]));
        let world = common::World::with(ProjectType::ER, &files, &[], ed_maptools::register);
        world.host.shared.update::<Settings, _>(|settings| settings.map_editor.MapEditor_ModelLoad_Collisions = true);
        let options = LoadOptions { select: false, at_once: true };
        world.host.edit_project(world.id, |project| load_map(project, 0, MAP, options)).unwrap();
        let tasks = world.host.shared.tasks();
        while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
            tasks.wait(task.id).unwrap();
        }
        let map = |project: &Project| Ok(project.parts.get::<MapSession>()?.find(MAP).unwrap().id());
        let map = world.host.read_project(world.id, map).unwrap();
        Self { world, map }
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.world.host, Some(self.world.id))
    }

    fn build(&self) -> (Arc<CollisionSet>, BuildStatus) {
        let set = build(&self.cx()).unwrap();
        let read = |project: &Project| {
            let world = project.parts.get::<CollisionWorld>()?;
            assert!(Arc::ptr_eq(world.current(), &set) && !is_out_of_date(project)?);
            Ok(world.status().clone())
        };
        let status = self.world.host.read_project(self.world.id, read).unwrap();
        (set, status)
    }

    fn is_out_of_date(&self) -> bool {
        self.world.host.read_project(self.world.id, is_out_of_date).unwrap()
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) {
        self.world.host.shared.update::<Settings, _>(change);
    }
}

fn parts(set: &CollisionSet) -> Vec<(&str, &str)> {
    set.meshes().iter().map(|mesh| (mesh.part_name.as_str(), mesh.source.rsplit('/').next().unwrap())).collect()
}

#[test]
fn an_open_map_has_the_collision_of_its_parts() {
    let open = Open::new();
    assert!(open.is_out_of_date());
    let (set, status) = open.build();
    let asset = "aeg001_001_l.geomhkxbnd.dcx";
    let expected = [
        ("h000100", "l10_00_00_00_000100"),
        // Only the other layer has it
        ("h000300", "h10_00_00_00_000300"),
        ("AEG001_001_9000", asset),
        ("AEG001_001_9001", asset),
    ];
    assert_eq!(parts(&set), expected);
    assert_eq!(status.errors, Vec::<String>::new());
    let counts = [status.maps, status.map_parts, status.map_parts_of_other_layer, status.map_parts_without_collision];
    assert_eq!(counts, [1, 2, 1, 1]);
    assert_eq!((status.map_parts_not_for_player, status.asset_placements), (1, 2));
    assert_eq!((status.asset_models, status.asset_models_without_collision), (1, 0));
    assert_eq!(status.map_triangles + status.asset_triangles, set.triangle_count());
    // Each is where its part is
    for (index, x) in [(0, 0.0), (1, 1000.0), (2, 2000.0), (3, 3000.0)] {
        let (min, max) = set.meshes()[index].tree.bounds();
        assert!(min.x > x - 500.0 && max.x < x + 500.0, "{index}: {min:?} {max:?}");
    }

    open.set(|settings| {
        let map = &mut settings.map_editor;
        map.MapEditor_FirstPerson_Layer = HavokCollisionType::High;
        map.MapEditor_FirstPerson_Fall_Protection = true;
        map.MapEditor_FirstPerson_Dummy_Assets = true;
    });
    assert!(open.is_out_of_date());
    let (set, status) = open.build();
    let expected = [
        ("h000100", "h10_00_00_00_000100"),
        ("h000100", "f10_00_00_00_000100"),
        ("h000300", "h10_00_00_00_000300"),
        // There is no high one of it
        ("AEG001_001_9000", asset),
        ("AEG001_001_9001", asset),
        ("AEG001_001_9002", asset),
    ];
    let mut made = parts(&set);
    made.sort_by_key(|(name, _)| (name.starts_with('A'), *name));
    assert_eq!(made, expected);
    assert_eq!((status.map_parts_of_other_layer, status.map_parts_without_collision), (0, 3));

    open.set(|settings| settings.map_editor.MapEditor_FirstPerson_Assets = false);
    assert_eq!(open.build().1.asset_placements, 0);
    open.set(|settings| settings.map_editor.MapEditor_ModelLoad_Collisions = false);
    assert_eq!(build(&open.cx()).unwrap_err().code, ErrorCode::Refused);
}

#[test]
fn only_what_changed_is_made_again() {
    let open = Open::new();
    let (before, _) = open.build();
    let same = |a: &CollisionSet, b: &CollisionSet| {
        let same = a.meshes().iter().zip(b.meshes()).map(|(a, b)| Arc::ptr_eq(a, b));
        same.collect::<Vec<_>>()
    };
    assert_eq!(same(&before, &open.build().0), [true; 4]);

    // A part that was moved
    let edit = |edit: &dyn Fn(&mut Project) -> Result<()>| open.world.host.edit_project(open.world.id, edit).unwrap();
    edit(&|project| {
        let mut map = project.parts.get_mut::<MapSession>()?.edit(open.map)?;
        let part = before.meshes()[2].part;
        map.set(part, &"Position".parse()?, Vector3::new(2500.0, 0.0, 0.0).into())?;
        Ok(())
    });
    let (moved, _) = open.build();
    assert_eq!(same(&before, &moved), [true, true, false, true]);
    assert_eq!(moved.meshes()[2].world.translation().x, 2500.0);

    // An edit of a collision that isn't saved, and its undo
    let name = "l10_00_00_00_000100.hkx.dcx";
    let loaded = read_files(&open.cx(), open.map, FileKind::Collision, None).unwrap();
    assert!(loaded.iter().any(|(file, _)| file == name));
    let (read, _) = open.build();
    edit(&|project| {
        let other = sb_havok::HavokDocument::read(&collision_file("er_edited"), &sb_havok::profile::ER, None)?;
        let new = NewContent { name: name.into(), document: Some(Arc::new(other)) };
        let step = replace_files(project, open.map, FileKind::Collision, vec![new], Description::new("Edit"))?;
        project.execute(history(0), Box::new(step.unwrap())).map(drop)
    });
    assert!(open.is_out_of_date());
    let (edited, _) = open.build();
    assert_eq!(same(&read, &edited), [false, true, true, true]);
    assert_ne!(edited.meshes()[0].tree.bounds(), read.meshes()[0].tree.bounds());
    edit(&|project| project.undo(history(0)).map(drop));
    assert!(open.is_out_of_date());
    assert_eq!(open.build().0.meshes()[0].tree.bounds(), read.meshes()[0].tree.bounds());
}

#[test]
fn an_asset_has_the_collision_with_its_name() {
    let asset = |files: &[(&str, Vec<u8>)]| Bnd4 { files: binder(files), ..Bnd4::default() }.to_bytes().unwrap();
    let hkx = || collision_file("ds3");
    let count = |data: Vec<u8>, names: &[&str]| {
        let mut errors = 0;
        let read = |_: &str| Some(data.clone());
        let found = read_asset(&read, ProjectType::DS3, "o1.bnd", names, &ReadOptions::default(), &mut |_| errors += 1);
        (found.map(|triangles| !triangles.is_empty()), errors)
    };
    let inner = asset(&[("o000001.hkx", hkx())]);
    assert_eq!(
        count(asset(&[("a/o000001.hkxbnd", inner.clone()), ("skeleton.hkx", hkx())]), &["O000001"]),
        (Some(true), 0)
    );
    assert_eq!(count(asset(&[("a.hkx", hkx()), ("b.hkx", hkx())]), &["o000001"]), (None, 0));
    assert_eq!(count(asset(&[("a.hkx", hkx())]), &["o000001"]), (Some(true), 0));
    assert_eq!(count(asset(&[("o000001.hkx", vec![1, 2, 3])]), &["o000001"]), (None, 1));
    assert_eq!(count(vec![1, 2, 3], &["o000001"]), (None, 1));
    // Not deeper than two binders in the asset's own
    let nested = |depth| (0..depth).fold(inner.clone(), |data, _| asset(&[("x.bnd", data)]));
    assert_eq!((count(nested(2), &["o000001"]).0, count(nested(3), &["o000001"]).0), (Some(true), None));
}
