//! Compares the reader, BVH order and hit indices, contacts and every step of five walks to
//! MaptoolsCollisionWorld.cs, which links the Map Editor First Person sources.
use sb_collision::world::{
    reader::*, Capsule, CollisionSet, Controller, Input, Kind, Mesh, MoveSettings, TriangleTree, Triangles,
};
use sb_containers::{binder::FileFlags, compress, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, DcxType, ReadOptions};
use sb_havok::HavokProfile;
use sb_io::{Matrix4x4, Result, SoulsFile, Vector3 as V};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

fn reference() -> Value {
    serde_json::from_str(include_str!("fixtures/world/collision.json")).unwrap()
}

fn words(words: impl IntoIterator<Item = u32>) -> String {
    let hash = words
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .fold(0xcbf29ce484222325u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

fn xyz(p: V) -> [u32; 3] {
    [p.x, p.y, p.z].map(f32::to_bits)
}
fn points(points: &[V]) -> String {
    words(points.iter().copied().flat_map(xyz))
}
fn vector(p: &Value) -> V {
    let f = |c: &str| p[c].as_f64().unwrap() as f32;
    V::new(f("X"), f("Y"), f("Z"))
}
fn bytes(name: &str) -> Vec<u8> {
    let folder = if matches!(name, "des" | "ds1" | "ds1r" | "ds2" | "ds2s") {
        "../sb-hkgeom/tests/fixtures/mopp_build"
    } else {
        "tests/fixtures/shapes"
    };
    std::fs::read(format!("{}/{folder}/{name}.hkx", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn collision_documents_and_locations() {
    let mut errors = Vec::new();
    for expected in reference()["meshes"].as_array().unwrap() {
        let game = expected["game"].as_str().unwrap();
        let (container, entry) = map_collision_source(game, "m10_01_02_00", "h0042", 'l').unwrap();
        assert_eq!(container, expected["container"]);
        assert_eq!(entry.as_deref(), expected["entry"].as_str());
        assert_eq!(is_player_hit_filter(game, 100), game.starts_with("DS2"));
        assert_eq!(is_player_hit_filter(game, 8), !game.starts_with("DS2"));
        let data = bytes(&game.to_lowercase());
        let profile = HavokProfile::from_game(game).unwrap();
        let t = read_triangles(&data, profile, None, &ReadOptions::default(), game, &mut errors).unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(t.vertices.len() / 3, expected["Count"], "{game}");
        assert_eq!(points(&t.vertices), expected["Points"], "{game}");
        assert_eq!(words(t.materials), expected["Materials"], "{game}");
    }
    assert_eq!(normalize_name("X:/level\\ABC.hkX.dCx.DCX"), "abc");
    assert_eq!(normalize_name(".HKX"), ".hkx");
    assert!(map_collision_source("ER", "m1", "h0001", 'f').is_none());
    assert!(map_collision_source("DS3", "m10_00_00_00", "", 'h').is_none());
}

fn entry(name: &str, bytes: Vec<u8>) -> BinderFile {
    BinderFile::new(FileFlags::FLAG1, 0, Some(name.into()), bytes)
}

fn dcx(bytes: &[u8]) -> Vec<u8> {
    compress(bytes, DcxType::DcxDflt10000_44_9).unwrap()
}

#[test]
fn split_map_binders_keep_first_and_obey_preferred_layer_order() {
    for game in ["DS1R", "ER"] {
        let options = ReadOptions::default();
        let data = bytes(&game.to_lowercase());
        let files = vec![
            entry("a/h0002.hkx.dcx", dcx(&data)),
            entry("b\\H0002.HKX", Vec::new()),
            entry("h0001.hkx", Vec::new()),
        ];
        let (header, body) = if is_legacy(game) {
            Bxf3 { files, ..Default::default() }.write()
        } else {
            Bxf4 { files, ..Default::default() }.write()
        }
        .unwrap();
        let fs: HashMap<_, Arc<[u8]>> = HashMap::from([("h.hkxbhd", header.into()), ("h.hkxbdt", body.into())]);
        let read = |path: &str| -> Result<_> { Ok(fs.get(path).cloned()) };
        let binder = MapBinder::read_at(read, game, "h.hkxbhd", &options).unwrap().unwrap();
        assert_eq!(binder.names().count(), 2);
        assert!(binder.contains("H0002.HKX"));
        let mut errors = Vec::new();
        let load = |names: &[&str]| read_collision_file(read, game, "h.hkxbhd", names, &options, &mut Vec::new());
        let t = load(&["missing", "h0002", "h0001"]).unwrap().unwrap();
        assert_ne!(t.vertices.len(), 0);
        assert_eq!(binder.read_triangles("h0002", &mut errors).unwrap().unwrap(), t);
        assert!(load(&[]).unwrap().is_none());
        assert!(load(&["h0001", "h0002"]).is_err());
        assert!(errors.is_empty());
    }
}

#[test]
fn loose_and_nested_object_loading_selects_by_entry_name_then_singleton() {
    let data = bytes("ds3");
    let inner = Bnd3 { files: vec![entry("foo\\a1000.hkx", data.clone())], ..Default::default() }.to_bytes().unwrap();
    let wrap = |files| dcx(&Bnd4 { files, ..Default::default() }.to_bytes().unwrap());
    let singleton = wrap(vec![entry("a1000.geombnd.dcx", dcx(&inner))]);
    let many = wrap(vec![entry("a1000.objbnd.dcx", singleton.clone()), entry("a2000.hkx.dcx", vec![0; 8])]);
    let deep = wrap(vec![entry("a1000.objbnd.dcx", many.clone())]);
    let fs: HashMap<_, Arc<[u8]>> = HashMap::from([
        ("loose.hkx.dcx", dcx(&data).into()),
        ("one.objbnd", singleton.into()),
        ("two.objbnd", many.into()),
        ("three.objbnd", deep.into()),
    ]);
    let read = |path: &str| -> Result<_> { Ok(fs.get(path).cloned()) };
    let load = |path: &str, names: &[&str]| {
        read_collision_file(read, "DS3", path, names, &ReadOptions::default(), &mut Vec::new())
    };
    let t = load("loose.hkx.dcx", &[]).unwrap().unwrap();
    assert_eq!(load("one.objbnd", &["unknown"]).unwrap().unwrap(), t);
    assert_eq!(load("two.objbnd", &["a2000", "a1000.HKX.DCX"]).unwrap().unwrap(), t);
    assert!(load("two.objbnd", &[]).unwrap().is_none());
    assert!(load("two.objbnd", &["a2000"]).is_err());
    assert!(load("three.objbnd", &["a1000"]).is_err()); // A2000 is the only HKX at an allowed depth.
    assert!(load("absent.hkx", &[]).unwrap().is_none());
}

fn quad(t: &mut Triangles, a: V, b: V, c: V, d: V, material: u32) {
    t.add([a, b, c], material);
    t.add([a, c, d], material);
}

fn world() -> CollisionSet {
    let mut floor = Triangles::default();
    for i in -6..10 {
        for j in -5..5 {
            let x = i as f32;
            let z = j as f32;
            let y = |n: f32| (n - 4.).clamp(0., 2.) * 0.5;
            quad(
                &mut floor,
                V::new(x, y(x), z),
                V::new(x, y(x), z + 1.),
                V::new(x + 1., y(x + 1.), z + 1.),
                V::new(x + 1., y(x + 1.), z),
                if matches!(i, 4 | 5) && j >= 1 { 452 } else { (20 + j) as u32 },
            );
        }
    }
    quad(&mut floor, V::new(7., 1., -5.), V::new(7., 5., -5.), V::new(7., 5., 2.), V::new(7., 1., 2.), 604);
    floor.add([V::ZERO; 3], 792);
    floor.add([V::splat(f32::NAN), V::ZERO, V::ONE], 9);
    let mut steps = Triangles::default();
    for i in 0..3 {
        let x = i as f32;
        let y = 0.25 * x;
        quad(&mut steps, V::new(x, y, 0.), V::new(x, y, 3.), V::new(x + 1., y, 3.), V::new(x + 1., y, 0.), 283);
        quad(&mut steps, V::new(x, y, 0.), V::new(x, y - 0.25, 0.), V::new(x, y - 0.25, 3.), V::new(x, y, 3.), 174);
    }
    let offset = Matrix4x4::from_translation(V::new(1., 0.25, -2.));
    let mut set = CollisionSet::default();
    for (kind, part, world, mesh) in
        [(Kind::Map, "floor", Matrix4x4::IDENTITY, floor), (Kind::Asset, "steps", offset, steps.place(&offset))]
    {
        set.add(Mesh {
            kind,
            entity: if kind == Kind::Map { 1 } else { 2 },
            part_name: part.into(),
            map_id: "m10_00_00_00".into(),
            source: format!("{part}.hkx"),
            world,
            tree: Arc::new(TriangleTree::new(&mesh)),
        });
    }
    set
}

#[test]
fn bvh_hits_overlap_and_capsule_contacts() {
    let set = world();
    let tree = &set.meshes()[0].tree;
    let expected = reference();
    assert_eq!(tree.triangle_count(), expected["TriangleCount"]);
    assert_eq!(tree.node_count(), expected["NodeCountUsed"]);
    assert_eq!(tree.memory_bytes(), expected["MemoryBytes"]);
    assert_eq!(tree.depth(), expected["Depth"]);
    assert_eq!(points(tree.corners()), expected["Points"]);
    assert_eq!(words((0..tree.triangle_count()).map(|i| tree.material(i))), expected["Materials"]);
    let capsule = Capsule::new(0.3, 1.7);
    for q in expected["queries"].as_array().unwrap() {
        let origin = vector(&q["origin"]);
        let direction = vector(&q["direction"]);
        let hit = set.ray_cast(origin, direction, 24.).unwrap();
        assert_eq!(hit.mesh.part_name, q["PartName"]);
        assert_eq!(hit.triangle, q["Triangle"]);
        assert_eq!(hit.material, q["Material"]);
        assert_eq!(hit.distance, q["Distance"].as_f64().unwrap() as f32);
        assert_eq!(hit.point, vector(&q["Point"]));
        assert_eq!(hit.normal, vector(&q["Normal"]));
        let spot = Controller::find_standing_spot(&set, capsule, MoveSettings::default(), origin, direction, 24.);
        assert_eq!(spot.is_some(), q["found"]);
        if let Some((feet, _)) = spot {
            assert_eq!(feet, vector(&q["feet"]))
        }
        let mut probe = hit.point - V::new(0., 0.125, 0.);
        assert_eq!(capsule.overlaps(&set, probe, 0.02), q["overlaps"]);
        assert_eq!(capsule.penetration(&set, probe), q["deepest"].as_f64().unwrap() as f32);
        assert_eq!(capsule.depenetrate(&set, &mut probe, 0.02, 8), q["resolved"]);
        assert_eq!(probe, vector(&q["probe"]));
        let mut indices = Vec::new();
        tree.overlap(hit.point - V::ONE, hit.point + V::ONE, |i, _| indices.push(i));
        assert_eq!(indices, q["indices"].as_array().unwrap().as_slice());
    }
    let origin = V::new(1.5, 2., -1.);
    assert_eq!(set.project_to_terrain(origin, 4., &[2]).unwrap().mesh.entity, 1);
    assert!(set.project_to_terrain(origin, 4., &[1, 2]).is_none());
    assert!(set.project_to_terrain(origin, 1., &[]).is_none());
    assert_eq!(set.ray_cast_where(origin, -V::UNIT_Y, 4., |m| m.kind == Kind::Map).unwrap().mesh.part_name, "floor");
    assert_eq!(set.ray_cast(origin, -V::UNIT_Y, 4.).unwrap().mesh.part_name, "steps");
    assert!(set.ray_cast(origin, V::ZERO, 4.).is_none());
    assert!(set.ray_cast(origin, -V::UNIT_Y, f32::NAN).is_none());
}

#[test]
fn walks_jumps_slopes_noclip_falls_and_recovery() {
    let set = world();
    let mut state = Vec::new();
    for (i, walk) in reference()["walks"].as_array().unwrap().iter().enumerate() {
        let mut c = Controller::new(Capsule::new(0.3, 1.7), MoveSettings::default());
        c.kill_height = -4.;
        c.reset(V::new(-2., 0.1, i as f32 - 1.));
        for frame in 0..300 {
            if i == 3 && matches!(frame, 80 | 110) {
                c.set_noclip(&set, frame == 80);
            }
            if i == 4 && frame == 170 {
                c.teleport(V::new(9., 2., 3.));
            }
            c.update(
                &set,
                Input {
                    movement: if frame < 190 { V::UNIT_X } else { V::new(-1., 0., -0.3) },
                    run: i == 4 || (frame > 110 && frame < 160),
                    jump: i > 0 && matches!(frame, 55 | 93 | 182),
                    fly: V::UNIT_X,
                    rise: frame < 92,
                },
                if frame == 100 {
                    0.2
                } else if i == 2 {
                    1. / 72.
                } else {
                    1. / 60.
                },
            );
            for v in [c.feet, c.interpolated_feet(), c.velocity, c.ground_normal] {
                state.extend(xyz(v))
            }
            state.extend([
                c.ground_material,
                c.step_count as u32,
                c.step_ups as u32,
                c.grounded as u32 | (c.noclip as u32) << 1 | (c.fell_out as u32) << 2,
            ]);
            if frame % 30 == 29 {
                let sample = &walk[frame / 30];
                assert_eq!(c.feet, vector(&sample["Feet"]), "walk {i} frame {frame}");
                assert_eq!(c.step_ups, sample["StepUps"]);
                assert_eq!(words(state.drain(..)), sample["Hash"], "walk {i} frame {frame}");
            }
        }
    }
}
