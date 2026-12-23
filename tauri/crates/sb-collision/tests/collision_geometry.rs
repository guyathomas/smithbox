//! Compares with what the C# application makes (tauri/parity-app, MaptoolsCollisionGeometry.cs).

use std::path::PathBuf;

use sb_assets::Flver2;
use sb_collision::naming::Naming;
use sb_collision::weld::WeldedMesh;
use sb_collision::{flver, plane, simplify, subtract};
use sb_containers::{Game, ReadOptions};
use sb_hkgeom::builders::materials;
use sb_io::{Matrix4x4, SoulsFile, Vector3, Vector4};
use serde_json::Value;

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "collision_geometry", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

/// The values a fixture lists, in order.
struct Values<'a>(&'a [u8]);

impl Values<'_> {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let (&bytes, rest) = self.0.split_first_chunk().expect("the fixture is too short");
        self.0 = rest;
        bytes
    }

    fn int(&mut self) -> i32 {
        i32::from_le_bytes(self.bytes())
    }

    fn count(&mut self) -> usize {
        self.int().try_into().unwrap()
    }

    fn float(&mut self) -> f32 {
        f32::from_le_bytes(self.bytes())
    }

    fn bool(&mut self) -> bool {
        self.bytes() == [1]
    }

    fn vector(&mut self) -> Vector3 {
        let [x, y, z] = [0; 3].map(|_| self.float());
        Vector3::new(x, y, z)
    }

    fn string(&mut self) -> String {
        let [length] = self.bytes();
        String::from_utf8((0..length).map(|_| self.bytes::<1>()[0]).collect()).unwrap()
    }
}

struct Mesh {
    name: String,
    vertices: Vec<Vector3>,
    triangles: Vec<[i32; 3]>,
    materials: Vec<u32>,
}

/// Plateaus with steps between them, too large to store.
fn lattice(name: String, columns: i32, rows: i32) -> Mesh {
    let point = |x: i32, z: i32| {
        let height = (x / 9 * 3 + z / 7) % 4;
        Vector3::new(x as f32 * 0.5 - 30.0, height as f32 * 0.25, z as f32 * 0.5 - 30.0)
    };
    let cells = (0..rows).flat_map(|z| (0..columns).map(move |x| z * (columns + 1) + x));
    let triangles: Vec<_> = cells
        .flat_map(|a| {
            let b = a + columns + 1;
            [[a, b, a + 1], [a + 1, b, b + 1]]
        })
        .collect();
    Mesh {
        name,
        vertices: (0..=rows).flat_map(|z| (0..=columns).map(move |x| point(x, z))).collect(),
        materials: (0..triangles.len() as u32).map(|t| t / 7200).collect(),
        triangles,
    }
}

fn meshes() -> Vec<Mesh> {
    let data = fixture("meshes.bin");
    let mut values = Values(&data);
    let mesh_count = values.count();
    let read = |_| {
        let name = values.string();
        let (columns, rows) = (values.int(), values.int());
        if columns > 0 {
            return lattice(name, columns, rows);
        }
        let vertices = (0..values.count()).map(|_| values.vector()).collect();
        let count = values.count();
        let triangles = (0..count).map(|_| [0; 3].map(|_| i16::from_le_bytes(values.bytes()).into())).collect();
        let materials = (0..count).map(|_| u32::from(values.bytes::<1>()[0])).collect();
        Mesh { name, vertices, triangles, materials }
    };
    (0..mesh_count).map(read).collect()
}

/// The numbers of vertices and triangles of a mesh, and the FNV-1a hash of all of it.
fn summary(vertices: &[Vector3], triangles: &[[i32; 3]], values: &[&[u32]]) -> (usize, usize, u64) {
    // The sign and payload of NaN aren't the same on every processor
    let bits = |value: f32| if value.is_nan() { 0x7FC0_0000 } else { value.to_bits() };
    let positions = vertices.iter().flat_map(|v| [v.x, v.y, v.z]).map(bits);
    let indices = triangles.iter().flatten().map(|&index| index as u32);
    let all = positions.chain(indices).chain(values.iter().copied().flatten().copied());
    let hash = all
        .flat_map(u32::to_le_bytes)
        .fold(0xCBF2_9CE4_8422_2325, |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3));
    (vertices.len(), triangles.len(), hash)
}

fn expected_summary(values: &mut Values, vertex_count: i32) -> (usize, usize, u64) {
    (vertex_count.try_into().unwrap(), values.count(), u64::from_le_bytes(values.bytes()))
}

#[test]
fn boxes_are_cut_out_alike() {
    let meshes = meshes();
    let data = fixture("subtractions.bin");
    let mut values = Values(&data);
    let mut count = 0;
    while let Ok(index) = usize::try_from(values.int()) {
        let mesh = &meshes[index];
        let rows = [0; 4].map(|_| [0; 4].map(|_| values.float())).map(|[x, y, z, w]| Vector4::new(x, y, z, w));
        let to_box = Matrix4x4::from_rows(rows);
        let context = format!("case {count}, {}, {to_box:?}", mesh.name);
        count += 1;

        let keys: Vec<u32> = (1000..).take(mesh.triangles.len()).collect();
        let counted = subtract::count(&mesh.vertices, &mesh.triangles, &to_box);
        let result = subtract::subtract(&mesh.vertices, &mesh.triangles, &mesh.materials, &keys, &to_box);
        let Ok(removed) = usize::try_from(values.int()) else {
            assert!(counted.is_err() && result.is_err(), "{context} fails");
            continue;
        };
        assert_eq!(counted.unwrap(), (removed, values.count()), "{context}: counted");
        let result = result.unwrap();
        assert_eq!((result.removed, result.cut), (values.count(), values.count()), "{context}: removed and cut");
        assert_eq!(result.is_changed(), result.removed + result.cut > 0);
        let actual = summary(&result.vertices, &result.triangles, &[&result.materials, &result.keys]);
        let vertex_count = values.int();
        assert_eq!(actual, expected_summary(&mut values, vertex_count), "{context}");
    }
    assert!(values.0.is_empty() && count > 800, "{count} cases");
}

#[test]
fn a_subtraction_needs_a_material_and_a_key_for_each_triangle() {
    let vertices = [Vector3::ZERO, Vector3::ONE, Vector3::new(1.0, 0.0, 0.0)];
    let subtract = |materials: &[u32], keys: &[u32]| {
        subtract::subtract(&vertices, &[[0, 1, 2]], materials, keys, &Matrix4x4::IDENTITY)
    };
    assert!(subtract(&[1], &[1]).is_ok() && subtract(&[], &[1]).is_err() && subtract(&[1], &[]).is_err());
}

#[test]
fn meshes_are_simplified_alike() {
    let meshes = meshes();
    let data = fixture("simplifications.bin");
    let mut values = Values(&data);
    let mut count = 0;
    while let Ok(index) = usize::try_from(values.int()) {
        let mesh = &meshes[index];
        let settings =
            simplify::Settings { target_ratio: values.float(), max_error: values.float(), lock_borders: values.bool() };
        let context = format!("case {count}, {}, {settings:?}", mesh.name);
        count += 1;

        let result = simplify::simplify(&mesh.vertices, &mesh.triangles, &mesh.materials, &settings);
        let vertex_count = values.int();
        if vertex_count < 0 {
            assert!(result.is_err(), "{context} fails");
            continue;
        }
        let result = result.unwrap_or_else(|e| panic!("{context}: {e}"));
        let actual = summary(&result.vertices, &result.triangles, &[&result.materials]);
        assert_eq!(actual, expected_summary(&mut values, vertex_count), "{context}");
    }
    assert!(values.0.is_empty() && count > 700, "{count} cases");
}

#[test]
fn models_are_welded_alike() {
    let data = fixture("welds.bin");
    let mut values = Values(&data);
    let mut count = 0;
    while let Ok(mesh_count) = usize::try_from(values.int()) {
        let mut mesh = WeldedMesh::default();
        for _ in 0..mesh_count {
            let material = materials::parse(&values.string()).unwrap_or(7);
            let corners: Vec<_> = (0..values.count()).map(|_| values.vector()).collect();
            mesh.add(&corners, None, material);
        }
        let actual = summary(&mesh.vertices, &mesh.triangles, &[&mesh.materials]);
        let vertex_count = values.int();
        assert_eq!(actual, expected_summary(&mut values, vertex_count), "case {count}");
        count += 1;
    }
    assert!(values.0.is_empty() && count > 40, "{count} cases");
}

#[test]
fn mirrored_models_keep_facing_out() {
    let corners = [Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0)];
    let mut mesh = WeldedMesh::default();
    mesh.add(&corners, Some(&Matrix4x4::from_scale(Vector3::new(2.0, 2.0, 2.0))), 1);
    mesh.add(&corners, Some(&Matrix4x4::from_scale(Vector3::new(-2.0, 2.0, 2.0))), 2);
    let [right, left, front] = [2.0, -2.0, 0.0].map(|x| Vector3::new(x, 0.0, if x == 0.0 { 2.0 } else { 0.0 }));
    assert_eq!(mesh.vertices, [Vector3::ZERO, right, front, left]);
    assert_eq!((mesh.triangles, mesh.materials), (vec![[0, 1, 2], [0, 2, 3]], vec![1, 2]));
}

#[test]
fn planes_fit_alike() {
    let data = fixture("planes.bin");
    let mut values = Values(&data);
    let mut fitted = 0;
    while let Ok(count) = usize::try_from(values.int()) {
        let points: Vec<_> = (0..count).map(|_| (values.vector(), values.float())).collect();
        let expected = values.bool().then(|| [values.vector(), values.vector()]);
        let actual = plane::fit_plane(&points).map(|(center, normal)| [center, normal]);
        let summary = |plane: Option<[Vector3; 2]>| plane.map(|plane| summary(&plane, &[], &[]));
        assert_eq!(summary(actual), summary(expected), "{points:?}: {actual:?}, {expected:?} in C#");
        fitted += usize::from(actual.is_some());
    }
    assert!(values.0.is_empty() && fitted > 60, "{fitted} planes");
}

fn strings(value: &Value) -> Vec<String> {
    serde_json::from_value(value.clone()).unwrap()
}

#[test]
fn names_match() {
    let names = json("names.json");
    let or_null = |id: Option<String>| id.unwrap_or("(null)".to_owned());
    let or_error = |name: sb_io::Result<String>| name.unwrap_or("(error)".to_owned());
    let ids = strings(&names["Ids"]);
    let files = strings(&names["Files"]);
    let models = strings(&names["Models"]);
    let taken = strings(&names["Names"]);
    let mut used: Vec<Vec<String>> = strings(&names["Used"])
        .iter()
        .map(|ids| ids.split(',').filter(|id| !id.is_empty()).map(str::to_owned).collect())
        .collect();
    used.push((0..9000).map(|n| format!("{n:04}B7")).collect());
    used.push((0..10000).map(|n| format!("05_{n:04}")).collect());
    used.push((0..10000).map(|n| format!("{n:04}B7")).collect());

    for expected in names["Games"].as_array().unwrap() {
        let game: Game = serde_json::from_value(expected["Game"].clone()).unwrap();
        let naming = Naming::new(game);
        assert_eq!(naming.example(), expected["Example"], "{game:?}");
        assert_eq!(naming.max_length(), expected["MaxLength"], "{game:?}");
        assert_eq!(naming.no_entity_id(), expected["NoEntityId"], "{game:?}");

        let of_id = |id: &String| {
            let is_valid = if naming.is_valid(id) { "True" } else { "False" };
            let file = |layer, map| or_error(naming.file_name(layer, map, id));
            let (normalized, model, body) = (naming.normalize(id), naming.model_name(id), naming.body_name("l", id));
            let files = [file("h", "m10_01_00_00"), file("f", "m"), file("f", "")].join(" ");
            format!("{is_valid} {normalized} {model} {body} {files}")
        };
        let actual: Vec<_> = ids.iter().filter(|id| id.is_ascii()).map(of_id).collect();
        assert_eq!(actual, strings(&expected["Ids"]), "{game:?}: IDs");
        let actual: Vec<_> = files.iter().map(|file| or_null(naming.id_from_file(file))).collect();
        assert_eq!(actual, strings(&expected["Files"]), "{game:?}: files");
        let actual: Vec<_> = models.iter().map(|model| or_null(naming.id_from_model(model))).collect();
        assert_eq!(actual, strings(&expected["Models"]), "{game:?}: models");
        let suggest = |used: &Vec<String>| or_error(naming.suggest(used.iter().map(String::as_str)));
        let actual: Vec<_> = used.iter().map(suggest).collect();
        assert_eq!(actual, strings(&expected["Suggested"]), "{game:?}: suggested");
        let part_name = |model: &str| {
            let (name, instance) = naming.part_name(model, |name| taken.iter().any(|t| t.eq_ignore_ascii_case(name)));
            format!("{name} {instance}")
        };
        let actual = ["h001234", "h1000B1", "h1000B2", ""].map(part_name).to_vec();
        assert_eq!(actual, strings(&expected["PartNames"]), "{game:?}: parts");
    }

    let des = Naming::new(Game::Des);
    let accepted = |accepts: &dyn Fn(char) -> bool| ('\0'..='\u{FFFF}').filter(|&c| accepts(c)).collect::<String>();
    assert_eq!(accepted(&|c| Naming::new(Game::Er).is_valid(&format!("12345{c}"))), names["Digits"]);
    assert_eq!(accepted(&|c| des.is_valid(&format!("1234{c}0"))), names["B"]);
    assert_eq!(accepted(&|c| des.id_from_file(&format!("{c}1234B0.hkx")).is_some()), names["H"]);
    assert_eq!(accepted(&|c| des.id_from_file(&format!("h1234B0{c}10.hkx")).is_some()), names["A"]);
    assert_eq!(accepted(&|c| des.id_from_file(&format!("h1234B0.h{c}x")).is_some()), names["K"]);
    assert_eq!(accepted(&|c| des.id_from_file(&format!("h1234B0.hk{c}")).is_some()), names["X"]);
}

/// The models' files are in the folder `models`. Those with rotated nodes depend on the C runtime's sines, which differ
/// between platforms.
#[test]
fn models_are_read_alike() {
    let cases = json("models.json");
    let read_file = |name: &str| match std::fs::read(path("models").join(name)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        result => Ok(Some(result?)),
    };
    let mut corner_count = 0;
    for case in cases.as_array().unwrap() {
        let (container, asset) = (case["Container"].as_str().unwrap(), case["Asset"].as_str().unwrap_or_default());
        let context = format!("{container}, {asset:?}, {}", case["ColorNormalIsNode"]);
        let color_normal_is_node = case["ColorNormalIsNode"].as_bool().unwrap();
        let actual = flver::read(read_file, container, asset, color_normal_is_node, &ReadOptions::default());
        let expected = &case["Result"];
        if expected.is_string() {
            assert!(actual.is_err(), "{context}: {expected} in C#");
            continue;
        }
        let actual = actual.unwrap_or_else(|e| panic!("{context}: {e}"));
        assert_eq!(actual.is_some(), !expected.is_null(), "{context}: found");
        let (actual, expected) = (actual.unwrap_or_default(), expected.as_array().map_or(&[][..], Vec::as_slice));
        assert_eq!(actual.len(), expected.len(), "{context}: number of meshes");
        for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
            assert_eq!(actual.material, expected["Material"], "{context}: material {i}");
            let digits = expected["Corners"].as_str().unwrap();
            let expected: Vec<u8> =
                (0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap()).collect();
            assert_eq!(actual.corners.len() * 12, expected.len(), "{context}: number of corners of mesh {i}");
            let mut expected = Values(&expected);
            for &corner in &actual.corners {
                let expected = expected.vector();
                let is_same = summary(&[corner], &[], &[]) == summary(&[expected], &[], &[]);
                let is_close = case["IsRotated"] == true && corner.distance(expected) < 1e-3;
                assert!(is_same || is_close, "{context}: mesh {i} has {corner:?}, {expected:?} in C#");
                corner_count += 1;
            }
        }
    }
    assert!(corner_count > 1000, "{corner_count} corners");
}

/// A model being edited can have what no file has.
#[test]
fn unknown_layouts_and_high_bits_of_nodes_are_passed_over() {
    let data = std::fs::read(path("models").join("flver2_20014_le.flver")).unwrap();
    let mut model = Flver2::from_bytes(&data).unwrap();
    let expected = flver::from_flver2(&model, true).unwrap();
    model.meshes.iter_mut().flat_map(|mesh| &mut mesh.vertices).for_each(|vertex| vertex.normal_w |= 0x700);
    assert_eq!(flver::from_flver2(&model, true).unwrap(), expected);

    for (i, buffer) in model.meshes.iter_mut().flat_map(|mesh| &mut mesh.vertex_buffers).enumerate() {
        buffer.layout_index = if i % 2 == 0 { -1 } else { 99 };
    }
    let unknown = flver::from_flver2(&model, true).unwrap();
    model.meshes.iter_mut().for_each(|mesh| mesh.vertex_buffers.clear());
    assert_eq!(unknown, flver::from_flver2(&model, true).unwrap());
}
