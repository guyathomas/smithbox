use super::build::*;
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::grass::Grass;

fn input() -> Vec<Triangle> {
    let point = |x: i32, z: i32| Vector3::new(x as f32, (x * z % 7) as f32 * 0.25, z as f32);
    let mut faces = Vec::new();
    for z in 0..9 {
        for x in 0..11 {
            let (a, b, c, d) = (point(x, z), point(x + 1, z), point(x, z + 1), point(x + 1, z + 1));
            faces.push([a, b, c]);
            faces.push(if x % 3 == 0 { [b, c, d] } else { [b, d, c] });
        }
    }
    faces.push([Vector3::ZERO, Vector3::ZERO, Vector3::UNIT_Y]);
    faces.push([Vector3::ZERO, Vector3::UNIT_Y, Vector3::UNIT_Z]);
    faces
}

#[test]
fn csharp_bytes_cover_winding_angle_weld_hierarchy_and_density_masks() {
    let source = input();
    for (angle, bytes) in [
        (40., include_bytes!("../../tests/fixtures/grass/40.grass").as_slice()),
        (180., include_bytes!("../../tests/fixtures/grass/180.grass").as_slice()),
    ] {
        let result = build(source.iter().copied(), angle, [1., 0., 0.25, 0., 2., 0.], || Ok(())).unwrap();
        check(&result).unwrap();
        assert_eq!(result.faces.len(), count(&source, angle));
        let expected = Grass::from_bytes(bytes).unwrap();
        assert_eq!(result.bounding_volume_hierarchy, expected.bounding_volume_hierarchy);
        assert_eq!(result.vertices, expected.vertices);
        for (a, b) in result.faces.iter().zip(&expected.faces) {
            assert_eq!(a, b);
        }
        assert_eq!(result.to_bytes().unwrap().as_slice(), bytes);
    }
}

#[test]
fn validation_detects_cycles_invalid_indices_and_inconsistent_masks() {
    let mut source = build(input(), 180., [1.; 6], || Ok(())).unwrap();
    for vertex in &mut source.vertices {
        vertex.grass_densities = [0., 1., 0., 0., 1., 0.];
        vertex.position.y += 2.;
    }
    assert!(check(&source).is_err());
    refresh(&mut source).unwrap();
    assert_eq!(source.bounding_volume_hierarchy[0].unk10, 18);
    check(&source).unwrap();
    let mut bad = source.clone();
    bad.bounding_volume_hierarchy[0].start_child_index = -1;
    assert!(check(&bad).is_err());
    let mut bad = source.clone();
    bad.bounding_volume_hierarchy[1].start_child_index = 1;
    assert!(check(&bad).is_err());
    source.faces[0].vertex_index_c = -1;
    let original = source.clone();
    assert!(check(&source).is_err());
    assert!(refresh(&mut source).is_err());
    assert_eq!(source, original);
}

#[test]
fn unsplittable_centers_and_signed_zero_are_stable() {
    let a = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Z];
    let b = [-Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Z];
    let repeated = [a, b].into_iter().cycle().take(67);
    let file = build(repeated, 0., [1.; 6], || Ok(())).unwrap();
    assert_eq!((file.vertices.len(), file.faces.len(), file.bounding_volume_hierarchy.len()), (3, 67, 1));
    check(&file).unwrap();
}
