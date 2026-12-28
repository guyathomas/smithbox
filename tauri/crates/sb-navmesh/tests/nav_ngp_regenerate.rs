//! Whole-map DS2 and Scholar edits from part groups and current face flags.

mod common;

use common::*;
use sb_io::{SoulsFile, Vector3};
use sb_nav::Ngp;
use sb_navmesh::nav_generate::ngp::*;
use sb_navmesh::nav_model::{EditError, NavFaceShape};
use serde_json::{json, Value};

fn ngp(game: &str) -> Ngp {
    let mut ngp = Ngp::from_bytes(&std::fs::read(path(&format!("nav_ngp/{game}.ngp"))).unwrap()).unwrap();
    for mesh in &mut ngp.meshes {
        for (f, flags) in mesh.face_flags.iter_mut().enumerate() {
            *flags = 0x80
                | ((f % 4) as u32 + 4)
                | if f % 3 == 0 {
                    0x18
                } else if f % 2 == 0 {
                    0x58
                } else {
                    0
                }
        }
    }
    ngp
}

fn input(mode: usize) -> Input {
    let mut input = Input {
        seed_from_current: mode == 0,
        keep_meshes: mode == 0,
        keep_flags: mode != 2,
        steep_slope: 13.,
        mesh_groups: vec![1, 2, 2, 4, 5],
        ..Default::default()
    };
    if mode == 3 {
        input.parameters = input.parameters.with_shape(NavFaceShape::Triangles);
        input.parameters.triangle_edge = 2.5;
        input.parameters.simplify = false;
    }
    if matches!(mode, 1 | 2) {
        input.seeds.push(Vector3::new(3., 1., 3.))
    }
    if matches!(mode, 2 | 3) {
        input.seeds.push(Vector3::new(17., 1., 3.))
    }
    if mode == 5 {
        return input;
    }
    for x in 0..20 {
        if matches!(x, 12 | 13) {
            continue;
        }
        for z in 0..10 {
            let v = |u: i32, w: i32| {
                let y = if x < 12 { u as f32 * 0.125 + w as f32 * 0.25 } else { 0.5 };
                Vector3::new(u as f32, y, w as f32)
            };
            let group = match x {
                0..=2 => 1,
                5..=11 => 2,
                _ => -1,
            };
            input.add(
                &[v(x, z), v(x, z + 1), v(x + 1, z + 1), v(x, z), v(x + 1, z + 1), v(x + 1, z)],
                group,
                mode == 3 && x < 3,
            );
        }
    }
    input
}

#[test]
fn placement_seed_flood_flag_transfer_and_ladders_match_ngp_bytes() {
    let cases: Vec<Value> = serde_json::from_str(&text("nav_generate/ngp.json")).unwrap();
    for c in cases {
        let game = c["game"].as_str().unwrap();
        let mode = c["mode"].as_u64().unwrap() as usize;
        let current = ngp(game);
        let input = input(mode);
        let before = hash_file(&current);
        let generated = run(&current, &input);
        assert_eq!(before, hash_file(&current));
        let (ngp, r) = match generated {
            Ok(v) => v,
            Err(EditError::Refused(reason)) => {
                assert_eq!(c["Error"], reason);
                continue;
            }
            Err(e) => panic!("{game} {mode}: {e:?}"),
        };
        let value = hash_file(&ngp);
        let (added, counts) =
            with_ladders(ngp, [(Vector3::new(5., 2., 5.), Vector3::UNIT_Z, 6.), (Vector3::ZERO, Vector3::UNIT_Y, 4.)]);
        let actual = json!({
            "game":game,"mode":mode,"Generated":r.generated,"Kept":r.kept,"Seeds":r.seeds,"SeedsPlaced":r.seeds_placed,
            "ByCurrent":r.by_current,"ByCollision":r.by_collision,"BySpread":r.by_spread,"ByNearest":r.by_nearest,
            "Dropped":r.dropped,"SeededByCollision":r.seeded_by_collision,"ContourUsed":r.contour_used,
            "FlagsKept":r.flags_kept,"Steep":r.steep,"MeshFaces":r.mesh_faces.iter().map(|f|f.map_or(-1,|n|n as i32)).collect::<Vec<_>>(),
            "KeptAsBefore":r.kept_as_before(),"Value":value,"Ladders":hash_file(&added),
            "Both":counts.both,"One":counts.one,"Failed":counts.failed,
        });
        // JSON readers store fractional values as doubles. Compare the original single precision value.
        for (key, value) in actual.as_object().unwrap() {
            if key == "ContourUsed" {
                assert_eq!(c[key].as_f64().unwrap() as f32, r.contour_used);
            } else {
                assert_eq!(c[key], *value, "{game} {mode} {key}")
            }
        }
    }
}

#[test]
fn invalid_face_and_group_data_are_rejected_before_replacing_meshes() {
    let mut current = ngp("DS2S");
    let mut input = input(0);
    input.groups.pop();
    assert!(run(&current, &input).is_err());
    input.groups.push(-1);
    current.meshes[0].face_flags.clear();
    assert!(run(&current, &input).is_err());
}
