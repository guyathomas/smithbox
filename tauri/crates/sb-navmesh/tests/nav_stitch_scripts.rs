//! Compares joining navmeshes with the Navigation tool's (tauri/parity, MaptoolsNavRulesScripts.cs).

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::*;
use sb_navmesh::nav_stitch::Parameters;
use sb_navmesh::nav_stitch::{self, PlanOptions};
use serde_json::{json, Value};

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect()
}

fn check(world: &str) {
    let lines = lines(&format!("nav_stitch/{world}.jsonl"));
    let ids = strings(&lines[0]["Ids"]);
    let pairs = || ids.iter().flat_map(|a| ids.iter().map(move |b| (*a, *b)));
    let offsets = pairs().map(|(a, b)| nav_stitch::tile_offset(a, b).map_or(json!([]), |at| json!([at.x, at.y, at.z])));
    let expected = lines[0]["Offsets"].as_array().unwrap();
    assert_eq!(expected.len(), ids.len() * ids.len());
    for (actual, expected) in offsets.zip(expected) {
        let values = |v: &Value| v.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect::<Vec<_>>();
        assert_eq!(values(&actual), values(expected), "{world}");
    }
    assert_eq!(json!(ids.iter().map(|id| nav_stitch::grid_neighbours(id)).collect::<Vec<_>>()), lines[0]["Neighbours"]);
    assert_eq!(json!(pairs().map(|(a, b)| nav_stitch::nvc_name(a, b)).collect::<Vec<_>>()), lines[0]["Names"]);

    let mut map = common::world(world);
    let mut others = BTreeMap::new();
    for (i, line) in lines.iter().enumerate().skip(1) {
        if line["Op"] == "Reset" {
            map = common::world(world);
            assert_eq!(json!(state(&map)), line["State"]);
            continue;
        }
        line["Changes"].as_array().unwrap().iter().for_each(|change| spoil(&mut map, change));
        let known = strings(&line["Known"]);
        for id in &known {
            others.entry((*id).to_owned()).or_insert_with(|| other(world, id, false));
        }
        let request = PlanOptions {
            parameters: Parameters {
                max_separation: number(&line["MaxSeparation"]),
                max_step_height: number(&line["MaxStepHeight"]),
                min_overlap: number(&line["MinOverlap"]),
                min_alignment: number(&line["MinAlignment"]),
            },
            only_name_id: line["Only"].as_i64().map(|only| only as i32),
            open_edges_only: line["Open"] == true,
            create_nvcs: line["Creates"] == true,
        };
        let plan =
            nav_stitch::plan(&map, set(&line["Set"]), |id| others.get(id).filter(|_| known.contains(&id)), &request)
                .unwrap();

        let mut broken = String::new();
        for (b, gap) in &plan.broken {
            let c = &b.pair;
            writeln!(
                broken,
                "{} {} {} {} {} {} {} {} {} {}",
                b.nvc.map_or(-1, |nvc| nvc as i32),
                c.map_a,
                c.name_a,
                c.map_b,
                c.name_b,
                c.face_a,
                c.edge_a,
                c.face_b,
                c.edge_b,
                gap.to_bits() as i32
            )
            .unwrap();
        }
        let mut added = String::new();
        for p in &plan.added {
            writeln!(
                added,
                "{} {} {} {} {} {} {} {}",
                p.map_a, p.name_a, p.face_a, p.edge_a, p.map_b, p.name_b, p.face_b, p.edge_b
            )
            .unwrap();
        }
        let (in_map, across) = (plan.added_in_map(), plan.added_cross_map());
        let actual = json!({
            "Checked": plan.checked, "Broken": plan.broken.len(), "BrokenHash": Hash::of(broken.as_bytes()),
            "Added": plan.added.len(), "AddedHash": Hash::of(added.as_bytes()), "AddedInMap": in_map,
            "AddedCrossMap": across, "MissingReverse": plan.missing_reverse, "Neighbours": plan.neighbours,
            "NewNvcs": plan.new_nvcs, "IsEmpty": plan.is_empty(),
        });
        assert_eq!(actual, line["Plan"], "{world} {i}: {line}\n{broken}\n{added}");

        for name in &plan.new_nvcs {
            let id = others.keys().find(|id| nav_stitch::nvc_name(&map.map_id, id) == *name).unwrap();
            let file = nav_stitch::new_nvc(name, &map, &others[id]);
            map.nvcs.push(file);
        }
        let result = nav_stitch::apply(&mut map, &plan, line["Removes"] == true, line["Adds"] == true);
        let result = json!({
            "Dropped": result.dropped, "Changed": result.changed, "Nva": result.is_nva_changed, "Nvcs": result.nvcs_changed,
        });
        assert_eq!(result, line["Result"], "{world} {i}: {line}");
        assert_eq!(json!(state(&map)), line["State"], "{world} {i}: {line}");
    }
}

macro_rules! worlds {
    ($($world:ident),*) => { $(#[test] fn $world() { check(stringify!($world)) })* };
}
worlds!(er, er_tile, nr, db_nt, ac6, ds3, bb, sdt);
