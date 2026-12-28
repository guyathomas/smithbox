//! Compare every stage from collision to a reloaded game file with the reference implementation.
mod common;
use common::*;
use sb_havok::HavokDocument;
use sb_io::Vector3;
use sb_navmesh::nav_generate::*;
use sb_navmesh::nav_model::{EditError, NavFaceShape, NavGenParameters};
use sb_navmesh::nav_rules::{user_edges::MeshState, NavBlocker};
use serde_json::{json, Value};

fn terrain() -> Vec<Vector3> {
    let mut vertices = Vec::new();
    for floor in 0..3 {
        let v = |x: i32, z: i32| {
            let y = match floor {
                0 => (3 - (x - 4).abs().max((z - 5).abs())).max(0) as f32 * 0.375,
                1 => 1.25 + z as f32 * 0.0625,
                _ => -4.,
            };
            Vector3::new((x - 13) as f32 + 9.25 * floor as f32, y, (z - 5) as f32)
        };
        for x in 0..8 {
            for z in 0..10 {
                if floor == 2 && x >= 5 && z < 4 {
                    continue;
                }
                vertices.extend([v(x, z), v(x, z + 1), v(x + 1, z + 1), v(x, z), v(x + 1, z + 1), v(x + 1, z)]);
            }
        }
    }
    vertices
}

fn case(id: usize) -> (NavGenParameters, Vec<NavBlocker>) {
    let v = Vector3::new;
    let blocks = vec![
        NavBlocker { origin: v(-9., -1., 1.), axes: [v(2., 0., 1.), v(0., 4., 0.), v(-1., 0., 2.)] },
        NavBlocker { origin: v(-1., 0., -4.), axes: [v(1., 0., 0.), v(0., 5., 0.), v(0., 0., 3.)] },
    ];
    let p = NavGenParameters::default_n();
    let tri = p.clone().with_shape(NavFaceShape::Triangles);
    match id {
        0 => (p, vec![]),
        1 => (NavGenParameters { face_size: 0., snap_to_collision: false, ..p }, vec![]),
        2 => (NavGenParameters { links: true, spill: 0.25, ..p }, blocks),
        3 => (NavGenParameters { triangle_edge: 2.5, contour_error: 0.06, links: true, ..tri }, vec![]),
        4 => (NavGenParameters { triangle_edge: 0., spill: 0.6, simplify: true, links: true, ..tri }, blocks),
        5 => (NavGenParameters { links: true, triangles_only: true, ..NavGenParameters::default_o() }, vec![]),
        6 => (
            NavGenParameters { face_size: 1.75, simplify: true, simplify_error: 0.11, contour_error: 0.05, ..p },
            vec![],
        ),
        7 => (
            NavGenParameters {
                borders: vec![
                    (v(-13., 0., 5.), v(-13., 0., -5.)),
                    (v(-5., 0., -5.), v(-5., 0., 5.)),
                    (Vector3::ZERO, Vector3::UNIT_Y),
                ],
                ..p
            },
            vec![],
        ),
        8 => (NavGenParameters { spill: 1.5, links: true, triangles_only: true, ..p }, blocks),
        9 => (NavGenParameters { simplify: true, snap_to_collision: false, spill: 0.125, face_size: 0., ..p }, vec![]),
        10 => (NavGenParameters { triangle_edge: 3.5, snap_to_collision: false, ..tri }, blocks),
        _ => unreachable!(),
    }
}

#[test]
fn polygons_mesh_and_reloaded_file_match_each_generator_stage() {
    let fixture: Value = serde_json::from_str(&text("nav_generate/generate.json")).unwrap();
    let collision = terrain();
    assert_eq!(fixture["Input"], points(collision.iter().copied()));
    for world_case in fixture["Worlds"].as_array().unwrap() {
        let name = world_case["Name"].as_str().unwrap();
        let map = world(name);
        let doc = find_template(&map).unwrap();
        assert!(std::ptr::eq(doc, map.files[world_case["File"].as_str().unwrap()].document.as_ref()));
        let cached;
        let doc = if name == "er" {
            cached =
                HavokDocument::read(&std::fs::read(path("nav_rules/cached.hkx")).unwrap(), havok_profile("ER"), None)
                    .unwrap();
            &cached
        } else {
            doc
        };
        let template = MeshState::read(doc).unwrap().mesh;
        let before = document_hash(doc);
        for expected in world_case["Cases"].as_array().unwrap() {
            let id = expected["id"].as_u64().unwrap() as usize;
            let (p, blocks) = case(id);
            let a = generate_polygons(&collision, &p, &blocks).unwrap();
            let GeneratedMesh { mesh, stats: s } = generate(&collision, &p, Some(&template), &blocks).unwrap();
            let document = build_file(doc, &mesh).unwrap().unwrap();
            let actual = json!({
                "id":id,"InputTriangles":s.input_triangles,"SnappedVertices":s.snapped_vertices,
                "SpilledVertices":s.spilled_vertices,"BorderVertices":s.border_vertices,
                "ClippedFaces":s.clipped_faces,"ContouredFaces":s.contoured_faces,"SimplifiedVertices":s.simplified_vertices,
                "FlippedEdges":s.flipped_edges,"RefinedEdges":s.refined_edges,"InsideCut":s.inside_cut,"DroppedFaces":s.dropped_faces,
                "JumpLinks":s.jump_links,"FallLinks":s.fall_links,
                "Polygons":a.polygons.len(),"Corners":points(a.polygons.into_iter().flatten()),
                "Vertices":points(mesh.vertices.iter().map(|v|v.xyz())),"Faces":mesh.faces.len(),"Edges":mesh.edges.len(),
                "Hash":document_hash(&document),
            });
            assert_eq!(expected, &actual, "{name}, case {id}");
            assert!(MeshState::read(&document).unwrap().caches.is_empty());
        }
        assert_eq!(before, document_hash(doc));
    }
}

#[test]
fn missing_or_degenerate_collision_uses_the_editor_error_key() {
    let fixture: Value = serde_json::from_str(&text("nav_generate/generate.json")).unwrap();
    let z = Vector3::ZERO;
    for (key, collision) in [
        ("None", vec![]),
        ("Line", vec![z, Vector3::UNIT_X, Vector3::UNIT_Y]),
        ("Small", vec![z, Vector3::UNIT_Z, Vector3::UNIT_X]),
    ] {
        let e = generate_polygons(&collision, &NavGenParameters::default_n(), &[]).unwrap_err();
        let EditError::Refused(message) = e else { panic!("{e:?}") };
        assert_eq!(fixture[key], message, "{key}");
    }
}

#[test]
fn nonfinite_geometry_and_invalid_heightfields_are_rejected() {
    let p = NavGenParameters::default_n();
    let mut collision = terrain();
    for cell_size in [0., -1., f32::NAN, f32::MIN_POSITIVE] {
        assert!(generate_polygons(&collision, &NavGenParameters { cell_size, ..p.clone() }, &[]).is_err())
    }
    collision[0].z = f32::INFINITY;
    assert!(generate_polygons(&collision, &p, &[]).is_err());
    assert_eq!(links::fall_data(0.09999), 0x104);
    assert_eq!(links::fall_data(26.), 0xff04);
}
