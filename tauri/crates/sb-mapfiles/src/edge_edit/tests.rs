use super::*;
use sb_io::SoulsFile;
use serde_json::{json, Value};
use std::path::Path;

fn reference() -> Value {
    serde_json::from_slice(include_bytes!("../../tests/fixtures/edge_edit/edits.json")).unwrap()
}

fn pick(edge: &Edge, entry: usize, point: u8, kind: HandleKind) -> Handle {
    find(&handles(edge), kind, PointRef { entry, point }).unwrap().clone()
}

#[test]
fn exact_edge_snapshots_handle_order_and_repairs() {
    use HandleKind::*;
    let data = reference();
    let mut states = data["States"].as_array().unwrap().iter();
    let mut assert_file = |name: &str, file: Edge| {
        let expected = states.next().unwrap();
        assert_eq!(expected["Name"], name);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/edge_edit");
        let bytes = std::fs::read(root.join(format!("{name}.edge"))).unwrap();
        assert_eq!(file, Edge::from_bytes(&bytes).unwrap(), "{name}");
        assert_eq!(file.to_bytes().unwrap(), bytes, "{name}");
        let points:Vec<_>=handles(&file).iter().map(|h|{
            let p=h.position;
            let refs:Vec<_>=h.points.iter().map(|r|json!({"Entry":r.entry,"Point":r.point})).collect();
            json!({"Kind":h.kind,"Position":[p.x,p.y,p.z],"Points":refs,"End":h.end().map_or_else(||"None".to_string(),|end|format!("{end:?}"))})
        }).collect();
        let mut expected_points = expected["Handles"].clone();
        for h in expected_points.as_array_mut().unwrap() {
            let coords: [f32; 3] = serde_json::from_value(h["Position"].clone()).unwrap();
            h["Position"] = json!(coords);
        }
        assert_eq!(json!(points), expected_points, "handles of {name}");
        let issues: Vec<_> =
            check(&file).iter().map(|i| json!({"Kind":i.kind,"Entry":i.entry,"Detail":i.detail})).collect();
        assert_eq!(json!(issues), expected["Issues"], "issues of {name}");
        file
    };
    let (x, y, z) = (Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z);
    let mut e = create_file("h000123").unwrap();
    e = assert_file("hang", add_chain(&e, EdgeType::Hang, x, y, None).unwrap().0);
    e = assert_file("wall", add_chain(&e, EdgeType::Hug, x, y, None).unwrap().0);
    e = assert_file("grapple", add_grapple(&e, x + z, Vector3::new(2., 3., -1.), None).unwrap().0);
    e = assert_file("pull", set_pull_point(&e, 0, true, y));
    e = assert_file("move", move_handle(&e, &pick(&e, 0, 1, Grapple), Vector3::new(1., 2., 3.)));
    e = assert_file("remove_pull", delete_point(&e, &pick(&e, 0, 3, Pull)));
    e = assert_file("extend", extend(&e, &pick(&e, 1, 2, Vertex), y + z).unwrap().0);
    e = assert_file("extend_head", extend(&e, &pick(&e, 1, 1, Vertex), x + y).unwrap().0);
    e = assert_file("shared", move_handle(&e, &pick(&e, 2, 2, Vertex), y * 2.));
    e = assert_file("split", split(&e, 2, 2.));
    e = assert_file("remove_point", delete_point(&e, &pick(&e, 2, 2, Vertex)));
    let (after, start) = add_chain(&e, EdgeType::Hang, z * 4., x * 4., Some(7)).unwrap();
    e = assert_file("chain", after);
    e = assert_file("join", join(&e, &pick(&e, start, 2, Vertex), &pick(&e, 1, 1, Vertex)).unwrap().0);
    let chain = chain_of(&e, 2);
    e = assert_file(
        "loop",
        join(&e, &pick(&e, *chain.last().unwrap(), 2, Vertex), &pick(&e, chain[0], 1, Vertex)).unwrap().0,
    );
    e = assert_file("remove_chain", delete_chain(&e, 2));
    e = assert_file("object", add_grapple(&e, x, -z, Some(object_variation(EdgeType::Grapple))).unwrap().0);
    e.edges[0].v2 = e.edges[0].v1;
    e.edges[0].unk2c = 1.;
    e.edges[1].v3 = y;
    e.edges[2].v3 = x;
    e.edges[2].unk36 = 6;
    e.edges.push(e.edges[2]);
    for (v1, v2, unk30) in [(z, z, 8), (x, y, 7), (y, x + z * 0.021, 7)] {
        e.edges.push(EdgeEntry { r#type: EdgeType::Hang, v1, v2, unk30, ..Default::default() });
    }
    e = assert_file("broken", e);
    let (after, count) = fix_all(&e, y);
    assert_eq!(data["Count"], count);
    let fixed = assert_file("fixed", after);
    assert!(states.next().is_none());
    assert!(check(&fixed).is_empty());
    assert_eq!(fix_all(&fixed, y), (fixed, 0));
}

#[test]
fn ray_depth_and_misses_follow_csharp() {
    for case in reference()["Rays"].as_array().unwrap() {
        let v = |key: &str| {
            let [x, y, z]: [f32; 3] = serde_json::from_value(case[key].clone()).unwrap();
            Vector3::new(x, y, z)
        };
        let (o, d, a, b, r) = (v("O"), v("D"), v("A"), v("B"), case["R"].as_f64().unwrap() as f32);
        for (key, result) in [("Sphere", ray_sphere(o, d, a, r)), ("Segment", ray_segment(o, d, a, b, r))] {
            if let Some(v) = case[key].as_f64() {
                assert!((result.unwrap() - v as f32).abs() < 1e-6, "{case}");
            } else {
                assert_eq!(result, None, "{case}");
            }
        }
    }
}

#[test]
fn malformed_or_stale_handles_cannot_index_past_the_file() {
    let mut edge = Edge::default();
    assert!(create_file("bad").is_none());
    assert_eq!(object_file_name("o100"), "e000100.edge");
    assert_eq!(object_file_name("x?"), "");
    assert!(add_grapple(&edge, Vector3::ZERO, Vector3::ZERO, None).is_none());
    assert!(add_chain(&edge, EdgeType::Hug, Vector3::ZERO, Vector3::ZERO, None).is_none());
    let (next, _) = add_chain(&edge, EdgeType::Hang, Vector3::ZERO, Vector3::UNIT_Y, None).unwrap();
    let old = handles(&next).pop().unwrap();
    assert!(extend(&edge, &old, Vector3::UNIT_X).is_none());
    assert_eq!(delete_point(&edge, &old), edge);
    edge = next;
    assert_eq!(move_handle(&edge, &old, Vector3::splat(f32::NAN)), edge);
    assert!(extend(&edge, &old, old.position).is_none());
    assert_eq!(delete_entries(&edge, &[usize::MAX]), edge);
}
