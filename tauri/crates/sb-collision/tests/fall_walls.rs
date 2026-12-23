//! Compares fall protection walls with those of the C# application (tauri/parity-app, CollisionFallWalls.cs).

use std::path::PathBuf;

use sb_collision::fall_shapes::{is_template, make_bodies, system, NO_MOTION_PROPERTIES};
use sb_collision::fall_walls::{build_walls, Direction, DropFilter, Ground, WallBody};
use sb_havok::{profile, HavokDocument, Record};
use sb_io::{Matrix4x4, Vector3};

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/fall_walls", name].iter().collect();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The values a fixture lists, in order.
struct Values<'a>(&'a [u8]);

impl Values<'_> {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let (&bytes, rest) = self.0.split_first_chunk().expect("the fixture is too short");
        self.0 = rest;
        bytes
    }

    fn count(&mut self) -> usize {
        i32::from_le_bytes(self.bytes()) as usize
    }

    fn float(&mut self) -> f32 {
        f32::from_le_bytes(self.bytes())
    }

    fn vector(&mut self) -> Vector3 {
        let [x, y, z] = [0; 3].map(|_| self.float());
        Vector3::new(x, y, z)
    }

    fn vectors(&mut self) -> Vec<Vector3> {
        (0..self.count()).map(|_| self.vector()).collect()
    }

    fn wall(&mut self) -> WallBody {
        let vertices = self.vectors();
        WallBody { vertices, triangles: (0..self.count() / 3).map(|_| [0; 3].map(|_| self.count() as i32)).collect() }
    }
}

fn bits(points: &[Vector3]) -> Vec<[u32; 3]> {
    points.iter().map(|p| [p.x, p.y, p.z].map(f32::to_bits)).collect()
}

#[test]
fn walls_match() {
    let data = fixture("walls.bin");
    let mut values = Values(&data);
    let mut case = 0;
    while !values.0.is_empty() {
        let meshes: Vec<_> = (0..values.count()).map(|_| values.vectors()).collect();
        let world = [0; 4].map(|_| {
            let [x, y, z, w] = [0; 4].map(|_| values.float());
            sb_io::Vector4::new(x, y, z, w)
        });
        let world = Matrix4x4::from_rows(world);
        let directions = [Direction::All, Direction::North, Direction::East, Direction::South, Direction::West];
        let direction = directions[values.count()];
        let height = values.float();

        let mut ground = Ground::default();
        let mut drop = None;
        if values.bytes() == [1] {
            let other = values.vectors();
            meshes.iter().chain([&other]).for_each(|mesh| ground.add(mesh, &world));
            let (min_drop, min_normal_y) = (values.float(), values.float());
            assert_eq!(ground.triangle_count(), values.count(), "case {case}: ground");
            for _ in 0..values.count() {
                let point = values.vector();
                let (actual, expected) = (ground.highest_below(point).unwrap_or(f32::NAN), values.float());
                let is_same = actual.to_bits() == expected.to_bits() || actual.is_nan() && expected.is_nan();
                assert!(is_same, "case {case}: ground at {expected} in C#, {actual} here, below {point:?}");
            }
            drop = Some(DropFilter { min_normal_y, ..DropFilter::new(&ground, min_drop) });
        }

        let walls = build_walls(&meshes, &world, direction, height, drop.as_ref());
        let counts = [walls.outer_edges, walls.facing_edges, walls.kept_edges, walls.triangle_count()];
        assert_eq!(counts, [0; 4].map(|_| values.count()), "case {case}: outer, facing and kept edges, triangles");
        assert_eq!(walls.bodies.len(), values.count(), "case {case}: bodies");
        for (i, body) in walls.bodies.iter().enumerate() {
            let expected = values.wall();
            assert_eq!(bits(&body.vertices), bits(&expected.vertices), "case {case}: body {i}");
            assert_eq!(body.triangles, expected.triangles, "case {case}: body {i}");
        }
        case += 1;
    }
    assert_eq!(case, 57);
}

#[test]
fn bodies_match() {
    for (name, game) in [("er", &profile::ER), ("ac6", &profile::AC6)] {
        let data = fixture(&format!("{name}.bin"));
        let mut values = Values(&data);
        for i in 0..4 {
            let walls: Vec<_> = (0..values.count()).map(|_| values.wall()).collect();
            let mut document = HavokDocument::read(&fixture(&format!("{name}.hkx")), game, None).unwrap();
            assert!(is_template(&document).unwrap(), "{name}");
            let system = system(&document).unwrap().unwrap();
            let bodies =
                make_bodies(&mut document.objects, &walls, i, if i == 1 { 0 } else { NO_MOTION_PROPERTIES }).unwrap();
            document.objects[system].set("bodyCinfos", bodies).unwrap();

            let (written, expected) = (document.write().unwrap(), fixture(&format!("{name}_{i}.hkx")));
            let first = written.iter().zip(&expected).position(|(a, b)| a != b);
            assert_eq!((first, written.len()), (None, expected.len()), "{name}_{i}: first different byte, and length");
        }
    }
}

#[test]
fn only_physics_scenes_with_one_system_are_templates() {
    let mut document = HavokDocument::read(&fixture("er.hkx"), &profile::ER, None).unwrap();
    let scene = document.root().list::<Record>("namedVariants").unwrap()[0].pointer("variant").unwrap().unwrap();
    let system = system(&document).unwrap();
    for systems in [vec![], vec![None], vec![system, system]] {
        let systems: Vec<_> = systems.into_iter().map(sb_havok::Value::Pointer).collect();
        document.objects[scene].set("systemDatas", systems).unwrap();
        assert!(!is_template(&document).unwrap());
    }
}

/// Triangles that C# can't take: enormous ones, which it never finishes, and corners that don't exist.
#[test]
fn odd_triangles_are_survived() {
    let far = 1e9;
    let mut ground = Ground::default();
    let floor = [Vector3::new(-far, 1.0, -far), Vector3::new(0.0, 1.0, far), Vector3::new(far, 1.0, -far)];
    ground.add(&floor, &Matrix4x4::IDENTITY);
    ground.add(&floor.map(|p| p * f32::NAN), &Matrix4x4::IDENTITY);
    assert_eq!(ground.highest_below(Vector3::new(5.0, 3.0, 5.0)), Some(1.0));
    assert_eq!(ground.highest_below(Vector3::new(5.0, 0.0, 5.0)), None);

    let mut document = HavokDocument::read(&fixture("er.hkx"), &profile::ER, None).unwrap();
    let wall = WallBody { vertices: floor.to_vec(), triangles: vec![[0, 1, 3]] };
    assert!(make_bodies(&mut document.objects, &[wall], 0, 0).is_err());
}
