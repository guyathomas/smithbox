//! Ladder patches, bridges and one-way drops on adjoining, overlapping and separated platforms.
mod common;

use common::*;
use sb_io::Vector3;
use sb_nav::{ngp::ids, Ngp};
use sb_navmesh::nav_model::{EditError, EditResult};
use sb_navmesh::nav_ngp::{from_polygons, rebuild, strips::*};
use serde_json::{json, Value};

fn platforms(same: bool, shift: f32) -> Ngp {
    let floor = |side: i32| {
        let mut cells = Vec::new();
        let v = |x: i32, z: i32| {
            Vector3::new(
                (x - 3) as f32 * 0.75,
                side as f32 * 5.,
                (z + if side == 0 { -5 } else { 0 }) as f32 * 0.75 + if side == 0 { -shift } else { shift },
            )
        };
        for z in 0..5 {
            for x in 0..6 {
                cells.push(vec![v(x, z), v(x + 1, z), v(x + 1, z + 1), v(x, z + 1)])
            }
        }
        cells
    };
    let mut ngp = Ngp { map_id: ids::map(13), ..Default::default() };
    let mut bottom = floor(0);
    if same {
        bottom.extend(floor(1))
    }
    ngp.meshes.push(from_polygons(&bottom, 9348).unwrap());
    if !same {
        ngp.meshes.push(from_polygons(&floor(1), 256).unwrap())
    }
    for mesh in &mut ngp.meshes {
        for (i, flags) in mesh.face_flags.iter_mut().enumerate() {
            *flags = 0x80 | ((i % 3 + 5) as u32)
        }
    }
    rebuild(&ngp, &(0..ngp.meshes.len()).collect::<Vec<_>>(), false).unwrap()
}

fn compare(result: EditResult<(Ngp, Strip)>, expected: &Value, label: &str) {
    let (ngp, s) = match result {
        Ok(data) => data,
        Err(EditError::Refused(message)) => {
            assert_eq!(expected, message, "{label}");
            return;
        }
        Err(e) => panic!("{label}: {e:?}"),
    };
    let index = |i: Option<usize>| i.map_or(-1, |i| i as i32);
    let actual = json!({
        "Mesh":s.mesh,"Changed":s.changed,"BottomJoined":s.bottom_joined,"TopJoined":s.top_joined,
        "BottomMesh":index(s.bottom_mesh),"TopMesh":index(s.top_mesh),"Bottom":s.bottom,"Top":s.top,
        "StripFaces":s.strip_faces,"LandingFaces":s.landing_faces,"MinSlope":s.min_slope,"Notes":s.notes,
        "Facing":s.facing,"BottomPoints":s.bottom_points,"Hash":hash_file(&ngp)
    });
    for key in [
        "Mesh",
        "Changed",
        "BottomJoined",
        "TopJoined",
        "BottomMesh",
        "TopMesh",
        "StripFaces",
        "LandingFaces",
        "Notes",
        "Facing",
        "BottomPoints",
        "Hash",
    ] {
        assert_eq!(expected[key], actual[key], "{label}: {key}, expected {expected}, got {actual}");
    }
    for key in ["Bottom", "Top", "MinSlope"] {
        let a = expected[key].as_f64().unwrap() as f32;
        let b = actual[key].as_f64().unwrap() as f32;
        assert!((a - b).abs() <= 1e-5, "{label}: {key} {a} != {b}");
    }
}

#[test]
fn strips_recover_boundary_edges_repack_vertices_and_update_gate_ids() {
    let cases: Vec<Value> = serde_json::from_str(&text("nav_ngp/strips.json")).unwrap();
    for c in cases {
        let same = c["same"].as_bool().unwrap();
        let shift = c["shift"].as_f64().unwrap() as f32;
        let ngp = platforms(same, shift);
        assert_eq!(c["Initial"], hash_file(&ngp));
        let ladders = [
            (Vector3::ZERO, Vector3::UNIT_Z, 5., None),
            (Vector3::new(0.33, 0.1, 0.09), Vector3::new(0.25, 0.3, 1.), 4.9, None),
            (Vector3::new(0.91, -0.15, 0.02), Vector3::new(-0.07, 0., 1.), 5.1, None),
            (Vector3::new(12., 0., 0.), Vector3::UNIT_Z, 7.6, Some(0)),
            (Vector3::new(12., 0., 0.), Vector3::UNIT_Z, 7.6, None),
            (Vector3::ZERO, Vector3::UNIT_Y, 4., None),
            (Vector3::ZERO, Vector3::UNIT_Z, 0.5, None),
        ];
        for (i, (foot, forward, top, fallback)) in ladders.into_iter().enumerate() {
            compare(
                with_ladder(&ngp, foot, forward, top, fallback),
                &c["ladders"][i],
                &format!("same={same}, shift={shift}, ladder {i}"),
            );
        }
        let upper = usize::from(!same);
        let (a, b) = nearest_open_edge(&ngp, upper, Vector3::new(0.7, 5., shift), 3.).unwrap();
        assert_eq!(c["a"], a);
        assert_eq!(c["b"], b);
        let drops = [
            (a, b, DropParameters::default()),
            (b, a, DropParameters { run: 0.9, ..Default::default() }),
            (a, b, DropParameters { max_drop: 1., ..Default::default() }),
            (usize::MAX, b, DropParameters::default()),
        ];
        for (i, (p, q, parameters)) in drops.into_iter().enumerate() {
            compare(
                with_drop(&ngp, upper, p, q, parameters),
                &c["drops"][i],
                &format!("same={same}, shift={shift}, drop {i}"),
            );
        }
        assert_eq!(c["Initial"], hash_file(&ngp));
    }
}

#[test]
fn nonfinite_or_unrepresentable_ladders_never_allocate_rows() {
    let ngp = platforms(true, 0.);
    assert!(with_ladder(&ngp, Vector3::ZERO, Vector3::UNIT_X, f32::NAN, None).is_err());
    assert!(with_ladder(&ngp, Vector3::ZERO, Vector3::UNIT_X, 1e20, None).is_err());
}

#[test]
fn invalid_faces_do_not_disappear_during_landing_repack() {
    let mut ngp = platforms(false, 0.);
    let (a, b) = nearest_open_edge(&ngp, 1, Vector3::new(0.7, 5., 0.), 3.).unwrap();
    ngp.meshes[0].faces[0].v1 = -1;
    let before = ngp.clone();
    assert!(with_ladder(&ngp, Vector3::ZERO, Vector3::UNIT_Z, 5., None).is_err());
    assert!(with_drop(&ngp, 1, a, b, DropParameters::default()).is_err());
    assert_eq!(ngp, before);
}
