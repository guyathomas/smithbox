//! Compares with what the C# builders make (tauri/parity, HavokCompressedMeshBuild.cs). The meshes are described by
//! recipes that both sides make the triangles of: keep the two in step.

use std::collections::HashMap;
use std::path::PathBuf;

use sb_havok::{HavokDocument, HavokProfile, ObjectGraph, Record};
use sb_hkgeom::builders::compressed_mesh::{self, Bounds, MeshBuild};
use sb_hkgeom::builders::mesh_shape::{self, Variant2014};
use sb_hkgeom::builders::{materials, primitives};
use sb_hkgeom::collision::{self, BodyRef};
use sb_hkgeom::shapes::CompressedMesh;
use sb_io::Vector3;
use serde_json::Value;

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "compressed_mesh_build", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

fn uint(value: &Value) -> u32 {
    value.as_u64().unwrap_or_else(|| panic!("{value} isn't a number")) as u32
}

fn real(value: &Value) -> f32 {
    value.as_f64().unwrap() as f32
}

fn uints(value: &Value) -> Vec<u32> {
    // Negative ones wrap to more than there are vertices
    value.as_array().unwrap().iter().map(|v| v.as_i64().unwrap() as u32).collect()
}

fn vectors(bits: &Value) -> Vec<Vector3> {
    let values: Vec<f32> = uints(bits).into_iter().map(f32::from_bits).collect();
    values.as_chunks().0.iter().map(|&[x, y, z]| Vector3::new(x, y, z)).collect()
}

struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }

    fn unit(&mut self) -> f32 {
        self.next() as f32 / 16_777_216.0
    }

    fn point(&mut self, range: f32) -> Vector3 {
        let [x, y, z] = [0; 3].map(|_| (self.unit() - 0.5) * range);
        Vector3::new(x, y, z)
    }

    fn loose_triangles(&mut self, count: u32, spacing: f32, relief: f32) -> Vec<Vector3> {
        let mut points = Vec::new();
        for _ in 0..count {
            let centre = self.point(spacing);
            points.extend([0; 3].map(|_| centre + self.point(relief)));
        }
        points
    }
}

fn triangles(indices: &[u32]) -> Vec<[i32; 3]> {
    indices.as_chunks().0.iter().map(|triangle| triangle.map(|index| index as i32)).collect()
}

struct Mesh {
    vertices: Vec<Vector3>,
    triangles: Vec<[i32; 3]>,
    materials: Vec<u32>,
}

impl Mesh {
    fn of(recipe: &Value) -> Self {
        let (width, height) = (uint(&recipe["Width"]), uint(&recipe["Height"]));
        let (spacing, relief) = (real(&recipe["Spacing"]), real(&recipe["Relief"]));
        let mut random = Random(uint(&recipe["Seed"]));
        let (vertices, mut indices) = match recipe["Kind"].as_str().unwrap() {
            "Listed" => (vectors(&recipe["Vertices"]), uints(&recipe["Indices"])),
            "Grid" => {
                let row = width + 1;
                let mut vertices = Vec::new();
                for z in 0..=height {
                    for x in 0..row {
                        vertices.push(Vector3::new(x as f32 * spacing, random.unit() * relief, z as f32 * spacing));
                    }
                }
                let cells = (0..height).flat_map(|z| (0..width).map(move |x| z * row + x));
                (vertices, cells.flat_map(|a| [a, a + 1, a + row, a + 1, a + row + 1, a + row]).collect())
            }
            "Loose" => {
                let vertices = random.loose_triangles(width, spacing, relief);
                let indices = (0..vertices.len() as u32).collect();
                (vertices, indices)
            }
            "Repeated" => {
                let vertices = random.loose_triangles(width, spacing, relief);
                let indices = (0..height).flat_map(|_| 0..vertices.len() as u32).collect();
                (vertices, indices)
            }
            kind => panic!("unknown kind {kind}"),
        };
        if let collapse @ 1.. = uint(&recipe["Collapse"]) as usize {
            for [_, b, c] in indices.as_chunks_mut().0.iter_mut().skip(collapse - 1).step_by(collapse) {
                *c = *b;
            }
        }
        if let limit @ 1.. = uint(&recipe["Limit"]) as usize {
            indices.truncate(limit * 3);
        }
        let kinds = uint(&recipe["MaterialKinds"]);
        let materials = (0..uint(&recipe["Materials"])).map(|_| random.next() % kinds).collect();
        Self { vertices, triangles: triangles(&indices), materials }
    }

    fn build(&self, recipe: &Value) -> sb_io::Result<MeshBuild> {
        let (default, radius) = (uint(&recipe["DefaultMaterial"]), real(&recipe["Radius"]));
        compressed_mesh::build(&self.vertices, &self.triangles, &self.materials, default, radius)
    }
}

/// FNV-1a of 64 bits, over little-endian values. Every NaN counts as the same one.
struct Digest(u64);

impl Digest {
    fn new() -> Self {
        Self(14_695_981_039_346_656_037)
    }

    fn of(bytes: &[u8]) -> String {
        let mut digest = Self::new();
        digest.bytes(bytes);
        digest.text()
    }

    fn text(&self) -> String {
        format!("{:016x}", self.0)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(1_099_511_628_211);
        }
    }

    fn uint(&mut self, value: impl Into<u64>) {
        self.bytes(&value.into().to_le_bytes());
    }

    fn real(&mut self, value: f32) {
        self.uint(if value.is_nan() { 0x7FC0_0000 } else { value.to_bits() });
    }

    fn vector(&mut self, v: Vector3) {
        [v.x, v.y, v.z].into_iter().for_each(|value| self.real(value));
    }

    fn all<T>(&mut self, items: impl ExactSizeIterator<Item = T>, add: impl Fn(&mut Self, T)) {
        self.uint(items.len() as u64);
        items.for_each(|item| add(self, item));
    }

    fn build(&mut self, build: &MeshBuild) {
        self.real(build.convex_radius);
        self.vector(build.domain.min);
        self.vector(build.domain.max);
        self.all(build.sections.iter(), |d, s| {
            s.codec_parms.into_iter().for_each(|value| d.real(value));
            d.uint(s.first_packed_vertex_index);
            d.uint(s.first_shared_vertex_index);
            d.uint(s.first_primitive_index);
            d.uint(s.first_data_run_index);
            d.uint(s.num_packed_vertices);
            d.uint(s.num_primitives);
            d.uint(s.leaf_index);
            d.vector(s.domain.min);
            d.vector(s.domain.max);
            d.all(s.nodes.iter(), |d, n| {
                d.bytes(&n.xyz);
                d.bytes(&[n.data]);
            });
        });
        self.all(build.primitives.iter(), |d, p| d.bytes(p));
        self.all(build.packed_vertices.iter(), |d, &v| d.uint(v));
        self.all(build.shared_vertices.iter(), |d, &v| d.uint(v));
        self.all(build.shared_vertices_index.iter(), |d, &v| d.uint(v));
        self.all(build.tree_nodes.iter(), |d, n| {
            d.bytes(&n.xyz);
            d.bytes(&[n.hi_data, n.lo_data]);
        });
        self.all(build.simd_nodes.iter(), |d, n| {
            d.uint(n.is_leaf);
            n.bounds.iter().for_each(|b| d.vector(b.min));
            n.bounds.iter().for_each(|b| d.vector(b.max));
            n.data.iter().for_each(|&value| d.uint(value));
        });
        self.uint(build.triangle_keys.len() as u64);
        self.uint(build.bits_per_key);
        self.uint(build.max_key_value);
        self.all(build.triangle_keys.iter(), |d, &key| d.uint(key));
        self.all(build.stored_keys().collect::<Vec<_>>().into_iter(), |d, key| d.uint(key));
        self.all(build.material_groups.iter(), |d, g| {
            d.uint(g.material_id);
            d.uint(g.vertex_count);
        });
        self.all(build.triangle_params.iter(), |d, t| {
            [t.material_group_index, t.triangle_index, t.vertex_a, t.vertex_b, t.vertex_c]
                .into_iter()
                .for_each(|value| d.uint(value));
        });
    }
}

/// The game's host file with the mesh as the shape of its body.
fn file_with(profile: &'static HavokProfile, build: &MeshBuild) -> Vec<u8> {
    let host = fixture(&format!("host_{}.hkx", profile.game.to_lowercase()));
    let mut document = HavokDocument::read(&host, profile, None).unwrap();
    let variant = if profile.game == "BB" { Variant2014::BB } else { Variant2014::DS3 };
    let shape = mesh_shape::add_compressed_mesh(&mut document.objects, build, variant.flags).unwrap();
    let (system, _) = document.objects.objects_of("hknpPhysicsSystemData").next().unwrap();
    let body = BodyRef::System { system, index: 0 };
    body.record_mut(&mut document.objects).unwrap().set("shape", shape).unwrap();
    document.write().unwrap()
}

/// Every triangle that went in comes out under its key, within the precision of the vertices.
fn check_triangles(name: &str, mesh: &Mesh, build: &MeshBuild, profile: &HavokProfile) {
    let mut graph = ObjectGraph::new(profile.registry());
    let shape = mesh_shape::add_compressed_mesh(&mut graph, build, Variant2014::DS3.flags).unwrap();
    let read = CompressedMesh::read(&graph, shape).unwrap();
    let found = collision::compressed_triangles(&read).unwrap();
    let triangles = &mesh.triangles;
    assert_eq!(found.len(), triangles.len(), "{name}: the number of triangles");
    let found: HashMap<u32, [Vector3; 3]> = found.into_iter().map(|t| (t.key, t.vertices)).collect();

    let Bounds { min, max } = build.domain;
    let shared_step = (max - min) / Vector3::new(2_097_151.0, 2_097_151.0, 4_194_303.0);
    let rounding = Vector3::splat(4.0 * f32::EPSILON) * min.abs().max(max.abs());
    for ((triangle, stored), key) in triangles.iter().zip(build.stored_keys()).zip(&build.triangle_keys) {
        let [.., x, y, z] = build.sections[(key >> 8) as usize].codec_parms;
        let precision = Vector3::new(x, y, z).max(shared_step) * 0.501 + rounding;
        let vertices = found.get(&stored).unwrap_or_else(|| panic!("{name}: no triangle has the key {stored:#x}"));
        for (&v, &found) in triangle.iter().zip(vertices) {
            let wanted = mesh.vertices[v as usize];
            let off = (found - wanted).abs();
            assert!(
                off.x <= precision.x && off.y <= precision.y && off.z <= precision.z,
                "{name}: {found:?} instead of {wanted:?}"
            );
        }
    }
}

#[test]
fn meshes_match() {
    let cases = json("meshes.json");
    let (mut built, mut failed, mut files) = (0, 0, 0);
    for case in cases.as_array().unwrap() {
        let (recipe, expected) = (&case["Recipe"], &case["Result"]);
        let name = recipe["Name"].as_str().unwrap();
        let mesh = Mesh::of(recipe);
        let result = mesh.build(recipe);
        if let Some(error) = expected.get("Error") {
            assert!(result.is_err(), "{name}: C# throws {error}");
            failed += 1;
            continue;
        }

        let build = result.unwrap_or_else(|e| panic!("{name}: {e}"));
        let counts = [
            ("Sections", build.sections.len()),
            ("Primitives", build.primitives.len()),
            ("PackedVertices", build.packed_vertices.len()),
            ("SharedVertices", build.shared_vertices.len()),
            ("SharedIndices", build.shared_vertices_index.len()),
            ("SimdNodes", build.simd_nodes.len()),
            ("Materials", build.material_groups.len()),
            ("BitsPerKey", build.bits_per_key as usize),
            ("MaxKeyValue", build.max_key_value as usize),
        ];
        for (field, value) in counts {
            assert_eq!(value as u64, expected[field].as_u64().unwrap(), "{name}: {field}");
        }
        let mut digest = Digest::new();
        digest.build(&build);
        assert_eq!(digest.text(), expected["Digest"], "{name}: the build");
        built += 1;

        let Some(expected) = expected["Files"].as_object() else { continue };
        for (game, digest) in expected {
            let profile = HavokProfile::from_game(game).unwrap();
            let data = file_with(profile, &build);
            let whole = path(&format!("{name}_{}.hkx", game.to_lowercase()));
            if whole.exists() {
                let expected = std::fs::read(whole).unwrap();
                let at = data.iter().zip(&expected).position(|(a, b)| a != b);
                assert_eq!((data.len(), at), (expected.len(), None), "{name}: the {game} file");
            }
            assert_eq!(Digest::of(&data), *digest, "{name}: the {game} file");
            // A negative radius leaves vertices outside of the domain, which can't be stored
            if build.convex_radius >= 0.0 {
                check_triangles(name, &mesh, &build, profile);
            }
            files += 1;
        }
    }
    assert_eq!((built, failed, files), (35, 5, 8 * 30));
}

#[test]
fn shapes_need_an_sdk_that_has_them() {
    let build = compressed_mesh::build(&[Vector3::ZERO], &[[0, 0, 0]], &[], 0, 0.0).unwrap();
    for game in ["DES", "DS1", "DS1R", "DS2"] {
        let mut graph = ObjectGraph::new(HavokProfile::from_game(game).unwrap().registry());
        assert!(mesh_shape::add_compressed_mesh(&mut graph, &build, 0).is_err(), "{game}");
        assert!(graph.is_empty(), "{game}");
    }
}

#[test]
fn flags_are_only_used_in_2014() {
    let build = compressed_mesh::build(&[Vector3::ZERO], &[[0, 0, 0]], &[], 0, 0.0).unwrap();
    for (game, flags) in [("DS3", 0x8204), ("BB", 0x8204), ("SDT", 4), ("ER", 4), ("AC6", 4)] {
        let mut graph = ObjectGraph::new(HavokProfile::from_game(game).unwrap().registry());
        let shape = mesh_shape::add_compressed_mesh(&mut graph, &build, 0x8204).unwrap();
        let shape: &Record = &graph[shape];
        assert_eq!(shape.int::<u16>("flags").unwrap(), flags, "{game}");
    }
}

#[test]
fn simple_shapes_match() {
    let cases = json("primitives.json");
    for case in cases.as_array().unwrap() {
        let (size, length) = (real(&case["Size"]), real(&case["Length"]));
        let segments = uint(&case["Segments"]);
        let result = match case["Shape"].as_str().unwrap() {
            "Square" => primitives::square(size, length),
            "Triangle" => primitives::triangle(size),
            "Circle" => primitives::circle(size, segments),
            _ => primitives::semi_circle(size, segments),
        };
        if case["Vertices"].is_null() {
            assert!(result.is_err(), "{case}");
            continue;
        }
        let (vertices, mut turned) = result.unwrap();
        let expected = vectors(&case["Vertices"]);
        assert_eq!(vertices.len(), expected.len());
        for (vertex, expected) in vertices.into_iter().zip(expected) {
            // The sines are the C runtime's
            assert!(vertex.distance(expected) <= size.max(length) * 1e-6, "{vertex:?} instead of {expected:?}");
        }
        assert_eq!(turned, triangles(&uints(&case["Indices"])));
        primitives::flip_winding(&mut turned);
        assert_eq!(turned, triangles(&uints(&case["Flipped"])));
    }
    // More indices than an int counts, which C# fails to make a list for
    assert!(primitives::circle(1.0, 800_000_000).is_err());
    assert!(primitives::semi_circle(1.0, u32::MAX).is_err());
}

#[test]
fn materials_match() {
    let expected = json("materials.json");
    let lists: [(&str, &[(&str, u32)]); 2] = [("Names", &materials::NAMES), ("Properties", &materials::PROPERTIES)];
    for (field, list) in lists {
        let expected = expected[field].as_object().unwrap();
        assert_eq!(list.len(), expected.len(), "{field}");
        for (name, id) in list {
            assert_eq!(expected[*name], *id, "{name}");
        }
    }
    for case in expected["Parsed"].as_array().unwrap() {
        let id = case["Name"].as_str().and_then(materials::parse);
        assert_eq!(id.map(u64::from), case["Id"].as_u64(), "{case}");
    }
}
