//! Compares the vertices and indices of random models with what the C# program makes of them.
//! Fixtures: `parity-app/Generators/RendererFlverGeometry.cs`.

use sb_assets::flver::flver2::{self, FaceSet, VertexBuffer};
use sb_assets::flver::{BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Vertex};
use sb_assets::{Flver0, Flver2};
use sb_io::{Reader, SoulsFile, Vector3, Writer};
use sb_render::flver_geometry::{
    fading_materials, from_flver0, from_flver2, FaceRange, GeometryOptions, MeshGeometry, MeshNeeds, ModelFile,
    ModelGeometry, VertexFormat,
};
use sb_render::wgpu::IndexFormat;
use serde::Deserialize;
use std::collections::BTreeMap;

const CASES: &str = include_str!("fixtures/flver_geometry/cases.jsonl");
const DATA: &[u8] = include_bytes!("fixtures/flver_geometry/data.bin");
const LAYOUTS: &str = include_str!("fixtures/flver_geometry/layouts.json");

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    file: Bytes,
    all_face_sets: bool,
    speed_tree: bool,
    /// Whether what belongs together is in different buffers, such as a normal and its tangent
    split: bool,
    needs: Vec<Needs>,
    from_file: Option<Model>,
    from_object: Model,
}

/// The first byte and the length
#[derive(Deserialize, Clone, Copy)]
struct Bytes(usize, usize);

impl Bytes {
    fn get(self) -> &'static [u8] {
        &DATA[self.0..][..self.1]
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Needs {
    layout: String,
    sets: usize,
    third: usize,
    fade: Option<usize>,
    blend: [i32; 2],
    color: bool,
    column: bool,
    laser: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Model {
    triangles: u32,
    area: f32,
    fading: Vec<bool>,
    meshes: Vec<Mesh>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mesh {
    vertices: Bytes,
    indices: Bytes,
    is32: bool,
    face_sets: Vec<(u32, u32, bool, bool, u8, bool)>,
    bounds: [f32; 6],
    local: [f32; 16],
    node: bool,
}

fn format(layout: &str) -> Option<VertexFormat> {
    Some(match layout {
        "LayoutSky" => VertexFormat::Sky,
        "LayoutStandard" => VertexFormat::Standard,
        "LayoutUV2" => VertexFormat::Uv2,
        "LayoutUV3" => VertexFormat::Uv3,
        "LayoutDeform" => VertexFormat::Deform,
        "LayoutCollision" | "LayoutNavmesh" => VertexFormat::Corners,
        "LayoutPositionColor" => VertexFormat::PositionColor,
        "LayoutPositionColorNormal" => VertexFormat::PositionColorNormal,
        // Nothing uses these
        "LayoutMinimal" | "LayoutUV4" => return None,
        _ => panic!("{layout}"),
    })
}

fn cases() -> impl Iterator<Item = (usize, Case)> {
    CASES.lines().map(|line| serde_json::from_str(line).unwrap()).enumerate()
}

fn needs(case: &Case) -> Vec<MeshNeeds> {
    let needs = case.needs.iter().map(|n| MeshNeeds {
        format: format(&n.layout).unwrap(),
        max_uv_sets: n.sets,
        third_uv: n.third,
        fade_uv: n.fade,
        blend_tex_coords: n.blend,
        reads_vertex_color: n.color,
        has_animation_column: n.column,
        is_laser: n.laser,
        reach: 0.0,
    });
    needs.collect()
}

fn options(case: &Case) -> GeometryOptions {
    GeometryOptions { has_speed_tree_vertices: matches!(&*case.game, "ER" | "NR"), all_face_sets: case.all_face_sets }
}

fn read<T: SoulsFile>(file: &[u8]) -> T {
    T::read_from(&mut Reader::new(false, file)).unwrap()
}

fn write(model: &Flver2) -> Vec<u8> {
    let mut writer = Writer::new(false);
    model.write_to(&mut writer).unwrap();
    writer.finish().unwrap()
}

fn numbers(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(1.0)
}

/// The C runtime of macOS has other sines than that of the fixtures, which changes the last bits of what a node moves.
fn is_same(a: f32, b: f32) -> bool {
    a == b || (cfg!(target_os = "macos") && is_near(a, b))
}

/// The position is first, in floats. After it a packed number can be one off.
fn are_same_vertices(a: &[u8], b: &[u8]) -> bool {
    let position = |bytes: &[u8]| [0, 4, 8].map(|at| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()));
    let is_near = || {
        position(a).into_iter().zip(position(b)).all(|(a, b)| is_same(a, b))
            && a[12..].iter().zip(&b[12..]).all(|(a, b)| a.abs_diff(*b) <= 1)
    };
    a == b || (cfg!(target_os = "macos") && is_near())
}

/// Where the formats that have a second UV have it
const SECOND_UV: std::ops::Range<usize> = 32..36;

fn compare_mesh(place: &str, mesh: &MeshGeometry, expected: &Mesh, second_uv: Option<&Mesh>) {
    let size = mesh.format.size();
    let expected_vertices = expected.vertices.get();
    assert_eq!(mesh.vertices.len(), expected_vertices.len(), "{place}: size of the vertices");
    for (i, (vertex, expected)) in mesh.vertices.chunks(size).zip(expected_vertices.chunks(size)).enumerate() {
        let mut expected = expected.to_vec();
        if let Some(other) = second_uv.filter(|_| size >= SECOND_UV.end) {
            expected[SECOND_UV].copy_from_slice(&other.vertices.get()[i * size..][SECOND_UV]);
        }
        let format = mesh.format;
        assert!(are_same_vertices(vertex, &expected), "{place}: vertex {i} as {format:?}: {vertex:?}, {expected:?}");
    }

    // A mesh whose face sets are all empty has no format in C#
    if !expected.face_sets.is_empty() {
        assert_eq!(mesh.index_format == IndexFormat::Uint32, expected.is32, "{place}: index format");
    }
    assert_eq!(mesh.indices, expected.indices.get(), "{place}: indices");
    let face_set =
        |f: &FaceRange| (f.first_index, f.index_count, f.is_triangle_strip, f.culls_backfaces, f.lod, f.is_motion_blur);
    // A strip can have no triangles, and is then left out
    let expected_sets: Vec<_> = expected.face_sets.iter().copied().filter(|face_set| face_set.1 > 0).collect();
    assert_eq!(mesh.face_sets.iter().map(face_set).collect::<Vec<_>>(), expected_sets, "{place}: face sets");

    let bounds = [numbers(mesh.bounds.min), numbers(mesh.bounds.max)];
    let are_same = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(*a, *b));
    assert!(are_same(bounds.as_flattened(), &expected.bounds), "{place}: bounds {bounds:?}, {:?}", expected.bounds);
    let m = &mesh.local_transform;
    let local = [
        m.m11, m.m12, m.m13, m.m14, m.m21, m.m22, m.m23, m.m24, m.m31, m.m32, m.m33, m.m34, m.m41, m.m42, m.m43, m.m44,
    ];
    assert!(are_same(&local, &expected.local), "{place}: transform {local:?}, {:?}", expected.local);
    assert_eq!(mesh.has_node_in_normal, expected.node, "{place}: node in the normal");
}

fn compare(place: &str, model: &ModelGeometry, expected: &Model, second_uv: Option<&Model>) {
    assert_eq!(model.meshes.len(), expected.meshes.len(), "{place}: meshes");
    for (i, (mesh, expected)) in model.meshes.iter().zip(&expected.meshes).enumerate() {
        compare_mesh(&format!("{place}, mesh {i}"), mesh, expected, second_uv.map(|model| &model.meshes[i]));
    }
    assert_eq!(model.triangle_count, expected.triangles, "{place}: triangles");
    // The areas are added in another order
    assert!(is_near(model.surface_area, expected.area), "{place}: {} and not {}", model.surface_area, expected.area);
}

#[test]
fn models_from_files_are_as_in_the_original() {
    for (i, case) in cases() {
        let Some(expected) = &case.from_file else { continue };
        let file = ModelFile::open(case.file.get()).unwrap();
        let model = file.geometry(&needs(&case), options(&case)).unwrap();
        if case.game == "DS3" {
            assert_eq!(file.fading_materials().unwrap(), expected.fading, "case {i}");
        }
        let place = format!("case {i} ({})", case.game);
        if case.split {
            // From one buffer to the next, the original only keeps the normal, the third UV and the alpha of a UV with a model that
            // was read already. It fills the second UV in another way there.
            compare(&place, &model, &case.from_object, Some(expected));
        } else {
            compare(&place, &model, expected, None);
        }
    }
}

#[test]
fn models_that_were_read_are_as_in_the_original() {
    for (i, case) in cases() {
        let place = format!("case {i} ({})", case.game);
        if case.game == "DES" {
            let model = read::<Flver0>(case.file.get());
            compare(&place, &from_flver0(&model, &needs(&case)).unwrap(), &case.from_object, None);
            continue;
        }
        let model = read::<Flver2>(case.file.get());
        if case.game == "DS3" {
            assert_eq!(fading_materials(&model), case.from_object.fading, "{place}");
        }
        compare(&place, &from_flver2(&model, &needs(&case), options(&case)).unwrap(), &case.from_object, None);
    }
}

/// So that the cases have what they are for
#[test]
fn the_cases_have_everything() {
    let cases: Vec<_> = cases().map(|(_, case)| case).collect();
    for has in [
        |case: &Case| case.speed_tree,
        |case: &Case| case.split,
        |case: &Case| case.game == "DS3" && case.from_object.fading.contains(&true),
        |case: &Case| case.from_object.meshes.iter().any(|mesh| mesh.node),
        |case: &Case| case.needs.iter().any(|n| n.laser),
        |case: &Case| case.needs.iter().any(|n| n.column),
        |case: &Case| case.needs.iter().any(|n| n.sets == 3 && n.layout == "LayoutUV2"),
    ] {
        assert!(cases.iter().any(has));
    }
}

#[test]
fn vertex_formats_are_as_in_the_original() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Layout {
        size: usize,
        elements: Vec<String>,
    }
    let layouts: BTreeMap<String, Layout> = serde_json::from_str(LAYOUTS).unwrap();
    let mut seen = Vec::new();
    for (name, expected) in &layouts {
        let Some(format) = format(name) else { continue };
        let layout = format.layout();
        let name_of = |attribute: &sb_render::wgpu::VertexAttribute| {
            use sb_render::wgpu::VertexFormat as Attribute;
            match attribute.format {
                Attribute::Float32x3 => "R32G32B32Sfloat",
                Attribute::Sint16x2 => "R16G16Sint",
                Attribute::Sint8x4 => "R8G8B8A8Sint",
                Attribute::Uint8x4 => "R8G8B8A8Uint",
                Attribute::Unorm8x4 => "R8G8B8A8Unorm",
                Attribute::Float16x4 => "R16G16B16A16Sfloat",
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(layout.attributes.iter().map(name_of).collect::<Vec<_>>(), expected.elements, "{name}");
        assert_eq!((format.size(), layout.stride), (expected.size, expected.size as u64), "{name}");
        seen.push(format);
    }
    assert!(VertexFormat::ALL.iter().all(|format| seen.contains(format)));
}

fn model(vertex_count: usize, indices: Vec<i32>) -> Flver2 {
    let vertex = |i: usize| Vertex { position: Vector3::new(i as f32, (i % 2) as f32, 0.0), ..Vertex::default() };
    let position = LayoutMember::new(LayoutType::Float3, LayoutSemantic::Position, 0);
    let mut model = Flver2::default();
    model.materials.push(flver2::Material::default());
    model.buffer_layouts.push(BufferLayout(vec![position]));
    model.meshes.push(flver2::Mesh {
        vertices: (0..vertex_count).map(vertex).collect(),
        vertex_buffers: vec![VertexBuffer::new(0)],
        face_sets: vec![FaceSet { indices, ..FaceSet::default() }],
        ..flver2::Mesh::default()
    });
    model
}

fn both_ways(model: &Flver2, needs: &[MeshNeeds]) -> ModelGeometry {
    let file = write(model);
    let from_file = ModelFile::open(&file).unwrap().geometry(needs, GeometryOptions::default()).unwrap();
    assert_eq!(from_file, from_flver2(model, needs, GeometryOptions::default()).unwrap());
    from_file
}

#[test]
fn large_meshes_have_long_indices() {
    let last = 0x1_0004;
    let model = both_ways(&model(last as usize + 1, vec![0, 1, last]), &[MeshNeeds::default()]);
    let mesh = &model.meshes[0];
    assert_eq!((mesh.index_format, model.bad_triangles, model.triangle_count), (IndexFormat::Uint32, 0, 1));
    assert_eq!(mesh.indices[8..], last.to_le_bytes());
    assert_eq!((mesh.vertex_count(), mesh.bounds.max.x), (last as usize + 1, last as f32));
}

#[test]
fn bad_triangles_are_counted_and_bounds_get_room() {
    let needs = [MeshNeeds { reach: 2.0, ..MeshNeeds::default() }];
    let model = both_ways(&model(3, vec![0, 1, 2, 0, 1, 3]), &needs);
    assert_eq!((model.bad_triangles, model.triangle_count, model.surface_area), (1, 1, 1.0));
    assert_eq!(model.meshes[0].indices, [0, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!((numbers(model.bounds.min), numbers(model.bounds.max)), ([-2.0; 3], [4.0, 3.0, 2.0]));
}

#[test]
fn damaged_models_are_errors() {
    let good = model(3, vec![0, 1, 2]);
    let needs = [MeshNeeds::default()];
    let load = |file: &[u8]| ModelFile::open(file)?.geometry(&needs, GeometryOptions::default());
    let file = write(&good);
    assert!(load(&file).is_ok());
    for length in 0..file.len() {
        // What is behind the vertices only fills up the file
        let _ = load(&file[..length]);
    }
    assert!(load(&file[..file.len() / 2]).is_err());

    let mut bad = good;
    bad.meshes[0].material_index = 1;
    assert!(load(&write(&bad)).is_err());
    assert!(from_flver2(&bad, &needs, GeometryOptions::default()).is_err());
}

/// The C# program needs a PS3 model for these. Its reader of them is compared in `sb-assets`.
#[test]
fn edge_compressed_models_are_alike_both_ways() {
    let file = include_bytes!("../../sb-assets/tests/fixtures/flver2/edge_with_positions.bin");
    let needs = vec![MeshNeeds { format: VertexFormat::Sky, ..MeshNeeds::default() }; 8];
    let options = GeometryOptions::default();
    let from_file = ModelFile::open(file).unwrap().geometry(&needs, options).unwrap();
    let from_model = from_flver2(&read::<Flver2>(file), &needs, options).unwrap();
    assert!(from_file.triangle_count > 0);
    for (a, b) in from_file.meshes.iter().zip(&from_model.meshes) {
        assert_eq!((&a.indices, &a.face_sets, a.bounds), (&b.indices, &b.face_sets, b.bounds));
    }
}
