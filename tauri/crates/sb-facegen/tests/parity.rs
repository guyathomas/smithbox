//! Compares with fixtures written by the C# library (tauri/parity).

use sb_facegen::ctl::{LinearControl, RACE_NAMES};
use sb_facegen::f2tr::{Entry, Group, Point};
use sb_facegen::{Ctl, Egm, Egt, F2tr, Tri};
use sb_io::{SoulsFile, Vector2, Vector3};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::fmt::Debug;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Lists the differences between two JSON values. Floats are compared by their bits, with the 32 that C# has.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) if expected.len() == actual.len() => {
            for (key, value) in expected {
                match actual.get(key) {
                    Some(actual) => compare(value, actual, &format!("{path}.{key}"), differences),
                    None => differences.push(format!("{path}.{key} is missing")),
                }
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            if a.as_f64().map(|v| (v as f32).to_bits()) != b.as_f64().map(|v| (v as f32).to_bits()) {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        // The bytes that are written tell which of them it is
        (Value::String(a), Value::Null) if ["NaN", "Infinity", "-Infinity"].contains(&a.as_str()) => (),
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

fn assert_same(name: &str, expected: &Value, actual: &Value) {
    let mut differences = Vec::new();
    compare(expected, actual, "", &mut differences);
    assert!(
        differences.is_empty(),
        "{name}: {} differ: {:#?}",
        differences.len(),
        &differences[..differences.len().min(20)]
    );
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let first = expected.iter().zip(actual).position(|(a, b)| a != b);
        panic!("{name}: {} bytes in C#, {} here; first difference at {first:X?}", expected.len(), actual.len());
    }
}

/// Reads every file of a folder, and compares its values and what is written with C#'s.
fn check_files<T>(folder: &str, at_least: usize, extra: impl Fn(&T, &Value) -> Value)
where
    T: SoulsFile + Serialize + DeserializeOwned + PartialEq + Debug,
{
    let files = std::fs::read_dir(path(folder)).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = files.filter_map(|file| file.strip_suffix(".json").map(String::from)).collect();
    names.sort();
    assert!(names.len() >= at_least, "only {} files", names.len());
    for name in names {
        let name = format!("{folder}/{name}");
        let expected: Value = serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap();
        let data = fixture(&format!("{name}.bin"));
        assert_eq!(T::is(&data), expected["matches"], "{name}");

        let file = T::from_bytes_with(&data, expected["lenient"] == true);
        if expected["value"].is_null() {
            assert!(file.is_err(), "{name} can't be read in C#");
            continue;
        }
        let file = file.unwrap_or_else(|e| panic!("{name}: {e}"));
        let value = serde_json::to_value(&file).unwrap();
        assert_same(&name, &expected["value"], &value);
        assert_same(&name, &expected["extra"], &extra(&file, &expected["extra"]));
        if name != "egm/special_floats" {
            assert_eq!(serde_json::from_value::<T>(value).unwrap(), file, "{name}");
        }

        let written = file.to_bytes();
        if expected["can_write"] == true {
            let other = path(&format!("{name}.written"));
            let expected = if other.exists() { std::fs::read(other).unwrap() } else { data };
            assert_bytes(&name, &expected, &written.unwrap_or_else(|e| panic!("{name}: {e}")));
        } else {
            assert!(written.is_err(), "{name} can't be written in C#");
        }
    }
}

fn bits(vectors: &[Vector3]) -> Vec<u32> {
    vectors.iter().flat_map(|v| [v.x, v.y, v.z]).map(f32::to_bits).collect()
}

fn floats(values: &Value) -> Vec<f32> {
    values.as_array().into_iter().flatten().map(|v| v.as_f64().unwrap() as f32).collect()
}

/// Applies the coefficients C# had to the same positions.
fn applied(egm: &Egm, expected: &Value) -> Value {
    let Some(cases) = expected.get("apply") else { return Value::Null };
    let apply = |case: &Value| {
        let before: Vec<f32> =
            case["before"].as_array().unwrap().iter().map(|v| f32::from_bits(v.as_u64().unwrap() as u32)).collect();
        let mut positions: Vec<_> = before.as_chunks().0.iter().map(|&[x, y, z]| Vector3::new(x, y, z)).collect();
        egm.apply(&mut positions, &floats(&case["symmetric"]), &floats(&case["asymmetric"]));
        let mut case = case.clone();
        case["after"] = json!(bits(&positions));
        case
    };
    let last = (egm.vertex_count > 0).then(|| {
        let modes = egm.symmetric_modes.iter().chain(&egm.asymmetric_modes);
        modes.map(|mode| bits(&[mode.delta(egm.vertex_count as usize - 1).unwrap()])).collect::<Vec<_>>()
    });
    json!({ "apply": cases.as_array().unwrap().iter().map(apply).collect::<Vec<_>>(), "delta": last })
}

#[test]
fn egm_files_match() {
    check_files("egm", 24, applied);
}

#[test]
fn egt_files_match() {
    check_files("egt", 17, |_: &Egt, _| Value::Null);
}

#[test]
fn ctl_files_match() {
    check_files("ctl", 16, |ctl: &Ctl, expected| {
        if expected.is_null() {
            return Value::Null;
        }
        json!({ "first": ctl.all_races().unwrap().name, "names": RACE_NAMES })
    });
}

#[test]
fn tri_files_match() {
    check_files("tri", 30, |tri: &Tri, _| {
        let count = tri.mesh_vertex_count();
        let last = |morph: &sb_facegen::tri::DifferenceMorph| bits(&[morph.delta(count as usize - 1).unwrap()]);
        let deltas = (count > 0).then(|| tri.difference_morphs.iter().map(last).collect::<Vec<_>>());
        json!({ "mesh_vertex_count": count, "deltas": deltas })
    });
}

#[test]
fn f2tr_files_match() {
    check_files("f2tr", 38, |_: &F2tr, _| Value::Null);
}

/// C# can't write 21 entries or more in version 4, as it mixes up its names for their offsets.
#[test]
fn f2tr_can_have_many_entries() {
    let entry = |i: i32| Entry {
        name: format!("{i}.tri"),
        indices: vec![i as i16; 3],
        extra_data: (i % 2 == 0).then(|| vec![i; 3]),
        extra_data2: (i % 3 == 0).then(|| vec![-i; 3]),
    };
    let f2tr = F2tr { version: 4, entries: (0..300).map(entry).collect(), ..F2tr::default() };
    assert_eq!(F2tr::from_bytes(&f2tr.to_bytes().unwrap()).unwrap(), f2tr);
}

#[test]
fn f2tr_drops_what_version_1_has_no_place_for() {
    let mut f2tr = F2tr::from_bytes(&fixture("f2tr/4_full_be.bin")).unwrap();
    f2tr.version = 1;
    let read = F2tr::from_bytes(&f2tr.to_bytes().unwrap()).unwrap();
    f2tr.groups.clear();
    for entry in &mut f2tr.entries {
        (entry.extra_data, entry.extra_data2) = (None, None);
    }
    assert_eq!(read, f2tr);
}

/// Checks that a file can't be written after a change.
fn assert_unwritable<T: SoulsFile>(name: &str, change: impl Fn(&mut T)) {
    let mut file = T::from_bytes(&fixture(name)).unwrap();
    file.to_bytes().unwrap();
    change(&mut file);
    assert!(file.to_bytes().is_err());
}

#[test]
fn lists_of_the_wrong_size_fail() {
    assert_unwritable("egm/full_le.bin", |egm: &mut Egm| egm.vertex_count += 1);
    assert_unwritable("egm/full_le.bin", |egm: &mut Egm| egm.asymmetric_modes[0].deltas.push(0));
    assert_unwritable("egt/full_le.bin", |egt: &mut Egt| egt.width = i32::MAX);
    assert_unwritable("egt/full_le.bin", |egt: &mut Egt| egt.symmetric_modes[1].blue.clear());
    assert_unwritable("ctl/full_le.bin", |ctl: &mut Ctl| ctl.races.truncate(4));
    assert_unwritable("ctl/full_le.bin", |ctl: &mut Ctl| ctl.races[2].morphs.truncate(3));
    assert_unwritable("ctl/full_le.bin", |ctl: &mut Ctl| ctl.races[4].combined_density.push(0.0));
    assert_unwritable("ctl/full_le.bin", |ctl: &mut Ctl| {
        ctl.geometry_symmetric_controls.push(LinearControl::default());
    });
    assert_unwritable("ctl/full_le.bin", |ctl: &mut Ctl| ctl.geometry_symmetric_modes = i32::MAX);
    assert_unwritable("tri/full_vertex_le.bin", |tri: &mut Tri| tri.uvs.push(Vector2::default()));
    assert_unwritable("tri/full_vertex_le.bin", |tri: &mut Tri| tri.stat_morph_vertex_count -= 1);
    assert_unwritable("tri/full_face_le.bin", |tri: &mut Tri| tri.triangles.push([0; 3]));
    assert_unwritable("tri/full_face_le.bin", |tri: &mut Tri| tri.uv_quads = None);
    assert_unwritable("tri/full_face_le.bin", |tri: &mut Tri| tri.uvs.clear());
    assert_unwritable("tri/morphs_le.bin", |tri: &mut Tri| tri.difference_morphs[0].deltas.clear());
    assert_unwritable("f2tr/4_full_le.bin", |f2tr: &mut F2tr| f2tr.entries[1].indices.push(0));
    assert_unwritable("f2tr/1_full_le.bin", |f2tr: &mut F2tr| f2tr.entries[0].indices = vec![0; 0x8000]);
    assert_unwritable("f2tr/1_full_le.bin", |f2tr: &mut F2tr| f2tr.entries = vec![Entry::default(); 0x8000]);
    let group = Group { points: vec![Point::default(); 0x8000], ..Group::default() };
    assert_unwritable("f2tr/4_full_le.bin", |f2tr: &mut F2tr| f2tr.groups.push(group.clone()));
}

#[test]
fn sizes_of_a_file_match() {
    fn check<T: SoulsFile>(expected: &Value, start: &str) {
        let expected: Vec<bool> = serde_json::from_value(expected.clone()).unwrap();
        let mut data = start.as_bytes().to_vec();
        data.resize(expected.len(), 0);
        let actual: Vec<_> = (0..expected.len()).map(|length| T::is(&data[..length])).collect();
        assert_eq!(actual, expected, "{start}");
    }
    let expected: Value = serde_json::from_slice(&fixture("matches.json")).unwrap();
    check::<Egm>(&expected["egm"], "FREGM002");
    check::<Egt>(&expected["egt"], "FREGT003");
    check::<Ctl>(&expected["ctl"], "FRCTL001");
    check::<Tri>(&expected["tri"], "FRTRI003");
    check::<F2tr>(&expected["f2tr"], "F2TR");
}

/// As in C#, a weight of 0 doesn't touch the positions, which would turn -0 into 0.
#[test]
fn modes_without_weight_change_nothing() {
    let egm = Egm::from_bytes(&fixture("egm/full_le.bin")).unwrap();
    let mut positions = [Vector3::new(-0.0, -0.0, -0.0)];
    egm.apply(&mut positions, &[0.0; 5], &[0.0; 3]);
    assert_eq!(bits(&positions), [1 << 31; 3]);
}

/// C# cuts the count to its lower half, and would lose the indices when it is saved.
#[test]
fn f2tr_counts_beyond_32_bits_fail() {
    let mut data = fixture("f2tr/4_entries_le.bin");
    F2tr::from_bytes(&data).unwrap();
    data[0x18 + 36] = 1;
    assert!(F2tr::from_bytes(&data).unwrap_err().to_string().contains("outside the data"));
}
