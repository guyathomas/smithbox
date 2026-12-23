//! Compares with fixtures written by the C# library (tauri/parity).

#![recursion_limit = "256"]

use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::fmt::Debug;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json_fixture(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn normalize(key: &str) -> String {
    key.replace('_', "").to_lowercase()
}

/// Lists the differences between two JSON values. Names only differ in case and underscores, and C# leaves out nulls.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for (key, value) in expected {
                // sb-containers handles this
                if key == "Compression" {
                    continue;
                }
                match actual.iter().find(|(k, _)| normalize(k) == normalize(key)) {
                    Some((_, actual)) => compare(value, actual, &format!("{path}.{key}"), differences),
                    None => differences.push(format!("{path}.{key}: only in C#")),
                }
            }
            for (key, value) in actual {
                if !value.is_null() && !expected.keys().any(|k| normalize(k) == normalize(key)) {
                    differences.push(format!("{path}.{key}: not in C#"));
                }
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            // By their bits, to tell 0 and -0 apart
            if a.as_f64().map(|v| (v as f32).to_bits()) != b.as_f64().map(|v| (v as f32).to_bits()) {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

fn assert_same(name: &str, expected: &Value, actual: impl Serialize) {
    let mut differences = Vec::new();
    compare(expected, &serde_json::to_value(actual).unwrap(), "", &mut differences);
    assert!(differences.is_empty(), "{name}: {} differ: {differences:#?}", differences.len());
}

/// Reads every file of a folder and compares its values and what is written with C#'s.
fn check_files<T>(folder: &str, count: usize, extra: impl Fn(&T) -> Value)
where
    T: SoulsFile + Serialize + DeserializeOwned + PartialEq + Debug,
{
    let mut names: Vec<String> = std::fs::read_dir(path(folder))
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().unwrap().strip_suffix(".bin").map(String::from))
        .collect();
    names.sort();
    assert_eq!(names.len(), count);
    for name in names {
        let name = format!("{folder}/{name}");
        let expected = json_fixture(&format!("{name}.json"));
        let data = fixture(&format!("{name}.bin"));

        let file = T::from_bytes(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_same(&name, &expected["value"], &file);
        assert_same(&name, expected.get("extra").unwrap_or(&Value::Null), extra(&file));
        assert_eq!(T::is(&data), expected["matches"], "{name}");
        assert_eq!(serde_json::from_value::<T>(serde_json::to_value(&file).unwrap()).unwrap(), file, "{name}");

        let out = path(&format!("{name}.written"));
        let expected = if out.exists() { std::fs::read(out).unwrap() } else { data };
        let written = file.to_bytes().unwrap_or_else(|e| panic!("{name}: {e}"));
        let first = expected.iter().zip(&written).position(|(a, b)| a != b);
        assert!(
            expected == written,
            "{name}: {} bytes in C#, {} here; first difference at {first:X?}",
            expected.len(),
            written.len()
        );
    }
}

fn no_extra<T>(_: &T) -> Value {
    Value::Null
}

#[test]
fn btpb() {
    check_files::<Btpb>("btpb", 8, no_extra);
}

#[test]
fn fvb() {
    check_files::<Fvb>("fvb", 4, no_extra);
}

#[test]
fn ivinfo() {
    check_files::<IvInfo>("ivinfo", 3, no_extra);
}

#[test]
fn grass() {
    check_files::<Grass>("grass", 2, no_extra);
}

#[test]
fn acb() {
    check_files::<Acb>("acb", 6, no_extra);
}

#[test]
fn aip() {
    check_files::<Aip>("aip", 2, no_extra);
}

#[test]
fn mpw() {
    check_files::<Mpw>("mpw", 2, no_extra);
}

#[test]
fn msld() {
    check_files::<Msld>("msld", 4, |file| {
        let expand = |area: &sb_mapfiles::msld::Area| {
            let mut area = area.clone();
            area.expand_bounds_to_edges(0.01);
            json!({ "bounds_min": area.bounds_min, "bounds_max": area.bounds_max })
        };
        file.areas.iter().map(expand).collect()
    });
}

#[test]
fn mfr() {
    check_files::<Mfr>("mfr", 9, |file| {
        let mut updated = file.clone();
        updated.update_cells();
        let entries = file.entries.iter().zip(&updated.entries);
        entries
            .map(|(entry, updated)| {
                assert_eq!(updated.cell, file.compute_cell(entry));
                let mut moved = sb_mapfiles::mfr::Entry::default();
                moved.set_transform(entry.transform());
                assert_eq!(moved.transform(), entry.transform());
                json!({ "cell": updated.cell, "transform": entry.transform() })
            })
            .collect()
    });
}

#[test]
fn wall() {
    check_files::<Wall>("wall", 6, no_extra);
}

#[test]
fn nojumpwall() {
    check_files::<NoJumpWall>("nojumpwall", 2, no_extra);
}

#[test]
fn edge() {
    check_files::<Edge>("edge", 2, no_extra);
}

#[test]
fn aith() {
    check_files::<Aith>("aith", 4, |file| {
        let describe = |entry: &sb_mapfiles::aith::Entry| {
            let mut changed = *entry;
            changed.set_index(-2i32 as u32);
            let index = changed.selector;
            changed.set_block_index(0xA5);
            let block = changed.selector;
            changed.set_type(0xF6);
            json!({
                "index": entry.index(),
                "block_index": entry.block_index(),
                "type": entry.r#type(),
                "map_name": entry.map_name(),
                "changed": [index, block, changed.selector],
            })
        };
        file.entries.iter().map(describe).collect()
    });
}

#[test]
fn breakobj() {
    check_files::<BreakObj>("breakobj", 15, no_extra);
}

#[test]
fn breakobj2() {
    check_files::<BreakObj2>("breakobj2", 2, no_extra);
}

#[test]
fn breakgeom() {
    check_files::<BreakGeom>("breakgeom", 2, no_extra);
}

#[test]
fn clm2() {
    check_files::<Clm2>("clm2", 3, no_extra);
}

#[test]
fn hkxpwv() {
    check_files::<Hkxpwv>("hkxpwv", 23, no_extra);
}

#[test]
fn defaults() {
    let expected = json_fixture("defaults.json");
    let actual = json!({
        "btpb": Btpb::default(),
        "btpb_group": btpb::Group::default(),
        "btpb_probe": btpb::Probe::default(),
        "fvb": Fvb::default(),
        "fvb_volume": fvb::Volume::default(),
        "fvb_property": fvb::Property::default(),
        "ivinfo": IvInfo::default(),
        "grass": Grass::default(),
        "grass_volume": grass::Volume::default(),
        "grass_vertex": grass::Vertex::default(),
        "grass_face": grass::Face::default(),
        "acb_model": acb::Model::default(),
        "acb_member": acb::Member::default(),
        "aip_point": aip::AutoInvadePoint::default(),
        "mpw": Mpw::default(),
        "mpw_panel": mpw::Panel::default(),
        "msld": Msld::default(),
        "msld_area": msld::Area::default(),
        "msld_edge": msld::Edge::default(),
        "mfr": Mfr::default(),
        "mfr_entry": mfr::Entry::default(),
        "wall": Wall::default(),
        "wall_cell": wall::Cell::default(),
        "wall_triangle": wall::Triangle::default(),
        "nojumpwall": NoJumpWall::default(),
        "edge": Edge::default(),
        "edge_entry": edge::EdgeEntry::default(),
        "aith": Aith::default(),
        "aith_entry": aith::Entry::default(),
        "break_pieces": BreakPieces::default(),
        "breakobj": BreakObj::default(),
        "breakobj2": BreakObj2::default(),
        "breakobj2_entry": breakobj2::Entry::default(),
        "breakgeom": BreakGeom::default(),
        "breakgeom_entry": breakgeom::Entry::default(),
        "clm2": Clm2::default(),
        "clm2_mesh": clm2::Mesh::default(),
        "clm2_entry": clm2::Entry::default(),
        "hkxpwv": Hkxpwv::default(),
        "hkxpwv_bone_map": hkxpwv::BoneMapEntry::default(),
        "hkxpwv_anim_bone": hkxpwv::AnimBoneEntry::default(),
        "hkxpwv_ragdoll_bone": hkxpwv::RagdollBoneEntry::default(),
    });
    assert_same("defaults", &expected, actual);
}

#[test]
fn map_ids() {
    let mut file = BreakGeom::default();
    file.set_map_id("m60_45_36_10").unwrap();
    assert_eq!(file.map_id, [60, 45, 36, 0x10]);
    file.set_map_id("m10_00_00_fF").unwrap();
    assert_eq!(file.map_id, [10, 0, 0, 0xFF]);
    for name in
        ["", "m10", "m10_00_00", "m10_00_00_00_00", "m1a_00_00_00", "m256_00_00_00", "m10_00__00", "m+1_00_00_00"]
    {
        assert!(file.set_map_id(name).is_err(), "{name}");
    }
    assert_eq!(file.map_id, [10, 0, 0, 0xFF]);
}

/// What the formats have no room for fails rather than making a broken file.
#[test]
fn values_that_do_not_fit() {
    let group = btpb::Group { flags08: 1, ..Default::default() };
    assert!(Btpb { groups: vec![group], ..Default::default() }.to_bytes().is_err());

    let with_pieces = |r#type: u8, count: usize| BreakObj {
        objects: vec![Some(BreakPieces { r#type, pieces: vec![0; count] })],
        ..Default::default()
    };
    assert!(with_pieces(7, BreakPieces::MAX_PIECES).to_bytes().is_ok());
    assert!(with_pieces(7, BreakPieces::MAX_PIECES + 1).to_bytes().is_err());
    assert!(with_pieces(8, 0).to_bytes().is_err());

    let children = vec![wall::Cell::default(); 256];
    let triangle = wall::Triangle { cell: wall::Cell { children, ..Default::default() }, shape_key: 0 };
    assert!(Wall { triangles: vec![triangle], ..Default::default() }.to_bytes().is_err());

    let items = vec![acb::Member::default(); 0x8000];
    let model = acb::Model { members: Some(acb::MemberList { unk00: 0, items }), ..Default::default() };
    let kind = acb::AssetKind::Model(Box::new(model));
    let asset = acb::Asset { absolute_path: String::new(), relative_path: String::new(), kind };
    assert!(Acb { big_endian: false, assets: vec![asset] }.to_bytes().is_err());

    let des = Hkxpwv { game: hkxpwv::GameType::Des, des_group_counts: [1; 6], ..Default::default() };
    assert!(des.to_bytes().is_err());
}

/// Values that are cut or dropped, so that reading a fixture can't give them.
#[test]
fn values_that_are_not_saved() {
    fn check(name: &str, file: impl SoulsFile) {
        assert_eq!(file.to_bytes().unwrap(), fixture(&format!("unsaved/{name}.dat")), "{name}");
    }

    let entry = breakgeom::Entry { instance_id: -2, unk00: -3, model_id: 4, ..Default::default() };
    check("breakgeom", BreakGeom { entries: vec![entry], ..Default::default() });

    let group = btpb::Group {
        name: Some("a".to_owned()),
        unk48: 1.0,
        unk94: 2,
        probes: vec![btpb::Probe { position: Vector3::new(1.0, 1.0, 1.0), ..Default::default() }],
        ..Default::default()
    };
    check("btpb", Btpb { version: btpb::BtpbVersion::DarkSouls2LE, groups: vec![group], ..Default::default() });

    let volume = fvb::Volume {
        name: "a".to_owned(),
        color_map_name: Some("b".to_owned()),
        texture_name3: Some("c".to_owned()),
        ..Default::default()
    };
    check("fvb", Fvb { volumes: vec![volume], ..Default::default() });

    let panel = mpw::Panel { rotation: Vector3::new(1.0, 2.0, 3.0), ..Default::default() };
    check("mpw", Mpw { panels: vec![panel], ..Default::default() });

    check("wall", Wall { triangles: vec![Default::default()], has_tree: false, ..Default::default() });

    use hkxpwv::GameType::*;
    for (name, game) in [("DS1", Ds1), ("BB", Bb), ("DS3", Ds3), ("DES", Des)] {
        let ragdoll_bone = hkxpwv::RagdollBoneEntry {
            ragdoll_param_id: 0x23456,
            unknown_bb: 5,
            unk0c: 6,
            unk10: 7,
            unk_db: 8,
            ..Default::default()
        };
        let file = Hkxpwv {
            game,
            unk_c: 3,
            des_group_counts: [0, 0, 1, 0, 0, 0],
            bone_map_entries: vec![hkxpwv::BoneMapEntry { unknown_value_a: 0x12345, unknown_value_b: -0x12345 }],
            anim_bone_entries: vec![Default::default()],
            ragdoll_bone_entries: vec![ragdoll_bone],
            ..Default::default()
        };
        check(&format!("hkxpwv_{name}"), file);
    }
}
