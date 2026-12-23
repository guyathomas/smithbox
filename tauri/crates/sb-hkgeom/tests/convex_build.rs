//! Makes the hulls and convex shapes that the C# library makes (tauri/parity, HavokConvexBuild.cs).

use std::path::PathBuf;

use sb_havok::{profile, HavokDocument, HavokProfile, ObjectId, Record};
use sb_hkgeom::builders::convex::{build_box, build_convex, set_mass_properties};
use sb_hkgeom::builders::mass::pack_vector3;
use sb_hkgeom::builders::polytope::Connectivity;
use sb_hkgeom::hull::{self, Face, Hull, OrientedBox};
use sb_io::{Vector3, Vector4};
use serde_json::Value;

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "convex_build", name].iter().collect();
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

    fn bool(&mut self) -> bool {
        self.bytes() == [1]
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.bytes())
    }

    fn count(&mut self) -> usize {
        i32::from_le_bytes(self.bytes()) as usize
    }

    fn float(&mut self) -> f32 {
        f32::from_le_bytes(self.bytes())
    }

    fn vector(&mut self) -> Vector3 {
        Vector3::new(self.float(), self.float(), self.float())
    }

    fn vector4(&mut self) -> Vector4 {
        self.vector().extend(self.float())
    }

    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..self.count()).map(|_| read(self)).collect()
    }
}

/// Bytes to compare with those C# wrote, or with their hash.
#[derive(Default)]
struct Output(Vec<u8>);

impl Output {
    fn floats(&mut self, values: impl IntoIterator<Item = f32>) {
        self.0.extend(values.into_iter().flat_map(f32::to_le_bytes));
    }

    fn vector(&mut self, v: Vector3) {
        self.floats([v.x, v.y, v.z]);
    }

    fn vector4(&mut self, v: Vector4) {
        self.floats([v.x, v.y, v.z, v.w]);
    }

    /// FNV-1a
    fn hash(&self) -> String {
        let hash = self
            .0
            .iter()
            .fold(0xCBF2_9CE4_8422_2325_u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3));
        format!("{hash:016x}")
    }
}

const GAMES: [(&str, &HavokProfile, &str); 7] = [
    ("ds3", &profile::DS3, "host_2014.hkx"),
    ("bb", &profile::BB, "host_2014.hkx"),
    ("sdt", &profile::SDT, "host_2016.hkx"),
    ("er", &profile::ER, "host_2018.hkx"),
    ("nr", &profile::NR, "host_2018.hkx"),
    ("db_nt", &profile::DB_NT, "host_2018.hkx"),
    ("ac6", &profile::AC6, "host_2019.hkx"),
];

/// Those `HavokConvexBuild.cs` gives where there is a caller that gives any.
const OTHER_FLAGS: u16 = 0x8000 | 0x100 | 0x80 | 0x3;

struct Case {
    name: String,
    mass: f32,
    hull: Option<Hull>,
}

fn read_case(input: &mut Values) -> Case {
    let [length] = input.bytes();
    let name = String::from_utf8((0..length).map(|_| input.bytes::<1>()[0]).collect()).unwrap();
    let mass = input.float();
    let is_points = input.bool();
    let points = input.list(Values::vector);
    if is_points {
        let hull = Hull::build(&points).unwrap_or_else(|e| panic!("{name}: {e}"));
        return Case { name, mass, hull };
    }
    let faces = input.list(|input| {
        let plane = input.vector4();
        Face { normal: plane.xyz(), d: plane.w, corners: input.list(|input| input.u16().into()) }
    });
    Case { name, mass, hull: Some(Hull { vertices: points, faces }) }
}

fn hull_hash(hull: &Hull) -> String {
    let mut output = Output::default();
    hull.vertices.iter().for_each(|&vertex| output.vector(vertex));
    for face in &hull.faces {
        output.vector4(face.normal.extend(face.d));
        output.0.extend(face.corners.iter().flat_map(|&corner| (corner as u16).to_le_bytes()));
    }
    output.hash()
}

/// The box C# makes of a hull, with its name for how.
fn box_of(hull: &Hull) -> (&'static str, Option<OrientedBox>) {
    if let Some(bounds) = hull.as_box() {
        return ("exact", Some(bounds));
    }
    match hull.fit_box() {
        Ok(Some(bounds)) => ("fitted", Some(bounds)),
        Ok(None) => ("none", None),
        Err(_) => ("fails", None),
    }
}

/// The host file with the shapes of a hull in it. Those that can't be made are left out, and named.
fn write_shapes(host: &[u8], game: &'static HavokProfile, case: &Case, hull: &Hull) -> (Vec<u8>, Vec<&'static str>) {
    let mut document = HavokDocument::read(host, game, None).unwrap();
    let graph = &mut document.objects;
    let has_flags = ["SDT", "ER", "NR", "DB_NT"].contains(&game.game);
    let shapes = [
        ("convex", Some(build_convex(graph, hull, case.mass, None))),
        ("other flags", Some(build_convex(graph, hull, case.mass, has_flags.then_some(OTHER_FLAGS)))),
        ("box", box_of(hull).1.map(|bounds| build_box(graph, &bounds, case.mass))),
    ];
    let mut failed = Vec::new();
    let variants = graph[document.root].list_mut::<Record>("namedVariants").unwrap();
    for (variant, (name, shape)) in variants.iter_mut().zip(shapes) {
        match shape {
            Some(Ok(shape)) => variant.set("variant", shape).unwrap(),
            Some(Err(_)) => failed.push(name),
            None => {}
        }
    }
    (document.write().unwrap(), failed)
}

#[track_caller]
fn assert_same(context: &str, written: &[u8], expected: &[u8]) {
    let first = written.iter().zip(expected).position(|(a, b)| a != b);
    assert_eq!((first, written.len()), (None, expected.len()), "{context}: first different byte, and length");
}

#[test]
fn hulls_and_shapes_match() {
    let data = fixture("cases.bin");
    let mut input = Values(&data);
    let results: Vec<Value> = serde_json::from_slice(&fixture("cases.json")).unwrap();
    let hosts = GAMES.map(|(.., host)| fixture(host));
    for expected in &results {
        let case = read_case(&mut input);
        let name = &case.name;
        assert_eq!(expected["Name"], **name);
        let Some(hull) = &case.hull else {
            assert!(expected["Hull"].is_null(), "{name}: C# has {}", expected["Hull"]);
            continue;
        };

        let state = if hull.is_closed() { "closed" } else { "open" };
        let summary = format!("{} vertices, {} faces, {state}", hull.vertices.len(), hull.faces.len());
        assert_eq!(expected["Hull"], *summary, "{name}");
        assert_eq!(expected["HullHash"], *hull_hash(hull), "{name}");
        let half_angles = Output(hull.faces.iter().map(|face| hull.min_half_angle(face)).collect());
        assert_eq!(expected["HalfAngles"], *half_angles.hash(), "{name}: {:?}", half_angles.0);

        let (kind, bounds) = box_of(hull);
        let expected_kind = expected["Box"].as_str().unwrap();
        assert_eq!(if expected_kind.ends_with("Exception") { "fails" } else { expected_kind }, kind, "{name}");
        let bounds_hash = bounds.map(|OrientedBox { centre, axes, half: [x, y, z] }| {
            let mut output = Output::default();
            for v in [centre, axes[0], axes[1], axes[2], Vector3::new(x, y, z)] {
                output.vector(v);
            }
            output.hash()
        });
        assert_eq!(expected["BoxHash"].as_str(), bounds_hash.as_deref(), "{name}");

        let shapes = expected["Shapes"].as_str().unwrap();
        let mut failures = if shapes.starts_with("made") { vec![] } else { vec!["convex", "other flags"] };
        failures.extend(shapes.contains("box: ").then_some("box"));
        let hashes = expected["Files"].as_str().unwrap().split(' ');
        for (((game, profile, _), host), hash) in GAMES.iter().zip(&hosts).zip(hashes) {
            let (written, failed) = write_shapes(host, profile, &case, hull);
            assert_eq!(failed, failures, "{name}, {game}: shapes that fail");
            if name == "cloud of 9" && !["nr", "db_nt"].contains(game) {
                assert_same(game, &written, &fixture(&format!("{game}_built.hkx")));
            }
            assert_eq!(Output(written).hash(), hash, "{name}, {game}: the file");
        }
    }
    assert!(input.0.is_empty(), "there are more cases than results");
    assert_eq!(results.len(), 132);
}

#[test]
fn mass_properties_match() {
    for (game, profile) in [("sdt", &profile::SDT), ("er", &profile::ER)] {
        let mut document = HavokDocument::read(&fixture(&format!("{game}_shapes.hkx")), profile, None).unwrap();
        let graph = &mut document.objects;
        let shapes = graph[document.root].list::<Record>("namedVariants").unwrap().iter();
        let shapes: Vec<_> = shapes.map(|v| v.pointer("variant").unwrap().unwrap()).collect();
        let failed: Vec<_> =
            (0..shapes.len()).filter(|&i| set_mass_properties(graph, shapes[i], 2.5).is_err()).collect();
        assert_eq!(failed, [10, 11], "{game}: shapes that fail");
        assert_same(game, &document.write().unwrap(), &fixture(&format!("{game}_masses.hkx")));
    }
}

/// A box as stored gives the mass properties it was made with, in every SDK.
#[test]
fn mass_properties_of_a_stored_box_are_the_same() {
    for (game, profile, _) in GAMES.iter().filter(|(game, ..)| !["nr", "db_nt"].contains(game)) {
        let expected = fixture(&format!("{game}_built.hkx"));
        let mut document = HavokDocument::read(&expected, profile, None).unwrap();
        let shape = document.root().list::<Record>("namedVariants").unwrap()[2].pointer("variant").unwrap().unwrap();
        let before = document.objects[shape].pointer("properties").unwrap();
        document.objects[shape].set("properties", None::<ObjectId>).unwrap();
        set_mass_properties(&mut document.objects, shape, 7.0).unwrap();
        assert_ne!(document.objects[shape].pointer("properties").unwrap(), before, "{game}");
        assert_same(game, &document.write().unwrap(), &expected);
    }
}

/// Reads whether C# gave a result, and if so checks that it is this one.
#[track_caller]
fn assert_result(context: &str, input: &mut Values, actual: Option<Vec<u8>>) {
    assert_eq!(actual.is_some(), input.bool(), "{context}: whether there is a result");
    let actual = actual.unwrap_or_default();
    let (expected, rest) = input.0.split_at(actual.len());
    assert_eq!(actual, expected, "{context}");
    input.0 = rest;
}

#[test]
fn smaller_functions_match() {
    let data = fixture("values.bin");
    let input = &mut Values(&data);

    for test in 0..input.count() {
        let vertices = input.list(Values::vector);
        let indices = input.list(|input| input.bytes::<1>()[0]);
        let faces = input.list(|input| (input.u16(), input.bytes::<1>()[0]));
        let connectivity = Connectivity::new(&faces, &indices, &vertices).ok().map(|connectivity| {
            let edges = connectivity.vertex_edges.iter().chain(&connectivity.face_links);
            edges.flat_map(|edge| [edge.face as u8, (edge.face >> 8) as u8, edge.edge]).collect()
        });
        assert_result(&format!("connectivity {test}"), input, connectivity);
    }

    for _ in 0..input.count() {
        let vector = input.vector();
        let mut values = [0; 4].map(|_| input.u16() as i16);
        pack_vector3(&mut values, vector);
        assert_eq!(values, [0; 4].map(|_| input.u16() as i16), "{vector:?} packed");
    }

    let bits = |v: &Vector3| [v.x, v.y, v.z].map(f32::to_bits);
    for test in 0..input.count() {
        let points = input.list(Values::vector);
        let picked = hull::spread(&points, input.count()).unwrap();
        let expected = input.list(Values::vector);
        assert!(picked.iter().map(bits).eq(expected.iter().map(bits)), "spread {test}: {picked:?}, not {expected:?}");
    }

    for test in 0..input.count() {
        let (vertices, planes) = (input.list(Values::vector), input.list(Values::vector4));
        let penetration = hull::max_allowed_penetration(&vertices, &planes, input.float());
        let expected = input.float();
        let is_same = penetration.to_bits() == expected.to_bits() || (penetration.is_nan() && expected.is_nan());
        assert!(is_same, "penetration {test}: {penetration}, not {expected}");
    }

    for _ in 0..input.count() {
        let plane = input.vector4();
        assert_eq!(hull::unit_plane(plane), input.vector4(), "{plane:?} with a unit normal");
    }

    for test in 0..input.count() {
        let tensor = [[0.0; 3]; 3].map(|row| row.map(|_: f64| f64::from_le_bytes(input.bytes())));
        let principal = hull::principal_axes(&tensor).ok().map(|(moments, axes)| {
            let mut output = Output::default();
            output.vector(moments);
            output.vector4(axes.into());
            output.0
        });
        assert_result(&format!("moments {test}"), input, principal);
    }
    assert!(input.0.is_empty(), "the fixture has more than was compared");
}

/// C# counts through two billion scales for this one, so it isn't in the fixtures.
#[test]
fn the_smallest_vectors_are_packed() {
    let mut values = [0; 4];
    pack_vector3(&mut values, Vector3::new(f32::from_bits(71), 0.0, -f32::from_bits(3)));
    assert_eq!(values, [71, 0, -3, (-149 - 16 + 127) << 7]);
}

#[test]
fn a_box_has_twelve_triangles_that_face_out() {
    let axes = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z];
    let hull = OrientedBox { centre: Vector3::ONE, axes, half: [0.5, 2.0, 3.0] }.to_hull();
    let triangles: Vec<_> = hull.triangles().collect();
    assert_eq!(triangles.len(), 12);
    let is_outward = |[a, b, c]: &[Vector3; 3]| (*b - *a).cross(*c - *a).dot(*a - Vector3::ONE) > 0.0;
    assert!(triangles.iter().all(is_outward));
    assert_eq!(hull.solid(1.0).unwrap().volume, 24.0);
}

#[test]
fn bad_input_is_an_error() {
    assert!(hull::spread(&[], 3).is_err());
    assert!(Hull::from_polytope(vec![Vector3::ZERO; 3], &[], [(1, 3)], &[0, 1, 2]).is_err());
    // Where a face without corners starts doesn't matter in C# either
    assert_eq!(Hull::from_polytope(vec![], &[], [(9, 0)], &[]).unwrap().faces, [Face::default()]);

    // A game without these classes, and an object that isn't in the file
    let mut graph = sb_havok::ObjectGraph::new(profile::DS1.registry());
    let points = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z];
    let hull = Hull::build(&points).unwrap().unwrap();
    assert!(build_convex(&mut graph, &hull, 1.0, None).is_err());
    assert!(build_box(&mut graph, &hull.fit_box().unwrap().unwrap(), 1.0).is_err());
    assert!(set_mass_properties(&mut graph, ObjectId(5), 1.0).is_err());
}

/// Damaged files give errors or other mass properties, but never a panic or an endless loop.
#[test]
fn damaged_files_are_survived() {
    let mut state = 1u64;
    let mut random = |below: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    let mut set = 0;
    for (name, game) in [("er_shapes", &profile::ER), ("ds3_built", &profile::DS3), ("ac6_built", &profile::AC6)] {
        let data = fixture(&format!("{name}.hkx"));
        for _ in 0..300 {
            let mut damaged = data.clone();
            for _ in 0..1 + random(6) {
                let at = random(data.len());
                damaged[at] = [0, 1, 0x7F, 0x80, 0xFF, damaged[at] ^ 1 << random(8)][random(6)];
            }
            let Ok(mut document) = HavokDocument::read(&damaged, game, None) else { continue };
            let shapes: Vec<_> = document.objects.objects_of("hknpShape").map(|(id, _)| id).collect();
            for shape in shapes {
                set += usize::from(set_mass_properties(&mut document.objects, shape, 1.0).is_ok());
            }
        }
    }
    assert!(set > 300, "only {set} shapes could be read");
}
