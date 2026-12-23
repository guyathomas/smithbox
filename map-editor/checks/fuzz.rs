use sb_contract::{Project, ProjectId, ProjectType, Shared};
use sb_fields::Value;
use sb_maps::read::{MapFile, MapInfo};
use sb_msb::{ds2, Msb};
use sb_project::vfs::VfsPath;
use serde::Deserialize;

use super::snapshot::{references_to, Contents};
use super::*;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edit {
    kind: String,
    index: usize,
    to: usize,
    name: Option<String>,
    field: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    edits: Vec<Edit>,
    result: String,
}

const OUT: &str = "/home/user/setup/scratch/session-check";

fn hash(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(14695981039346656037u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(1099511628211));
    format!("ok|{}|{hash:x}", bytes.len())
}

#[test]
fn fuzz() {
    use ProjectType::*;
    let games = [
        ("des", DES), ("ds1", DS1), ("ds2s", DS2S), ("bb", BB), ("ds3", DS3), ("sdt", SDT), ("er", ER), ("nr", NR),
        ("ac6", AC6), ("db_nt", DB_NT),
    ];
    let mut bad = 0;
    for (name, game) in games {
        let file = format!("{}/../sb-maps/tests/fixtures/read/{name}_original.msb.dcx", env!("CARGO_MANIFEST_DIR"));
        let original = MapFile::read(game, &std::fs::read(file).unwrap(), &Default::default()).unwrap();
        let cases: Vec<Vec<Step>> =
            serde_json::from_slice(&std::fs::read(format!("{OUT}/{name}.json")).unwrap()).unwrap();
        let (mut steps, mut undone) = (0, 0);
        let mut kinds = std::collections::BTreeMap::<String, usize>::new();
        for (seed, case) in cases.iter().enumerate() {
            let mut project = Project::new(ProjectId(1), Shared::default());
            project.parts.insert(MapSession::default());
            let path = VfsPath::new("/map/m24_01_00_00.msb").unwrap();
            let info = MapInfo { name: "m24_01_00_00".into(), alias: String::new(), path };
            let id = MapSession::open(&mut project, info, 0, original.clone(), Node::default()).unwrap();
            let _ = undone;
            undone += 1;
            for (at, step) in case.iter().enumerate() {
                steps += 1;
                let ids = project.ids(step.edits.len() as u32);
                let session = project.parts.get_mut::<MapSession>().unwrap();
                let mut map = session.edit(id).unwrap();
                for (edit, new) in step.edits.iter().zip(ids) {
                    let object = map.map().objects()[edit.index];
                    let value = edit.name.clone().map_or(Value::Null, Value::String);
                    match edit.kind.as_str() {
                        "Remove" => drop(map.remove(&[object]).unwrap()),
                        "Move" => {
                            let mut order = map.map().objects().to_vec();
                            order.remove(edit.index);
                            order.insert(edit.to, object);
                            map.reorder(order).unwrap();
                        }
                        "Copy" => {
                            let entity = map.map().entity(object).unwrap().clone();
                            let root = map.map().root();
                            let child_index = map.map().entity(root).unwrap().children().len();
                            let (kind, data) = (entity.kind(), entity.data().clone());
                            map.insert(vec![Placed { id: new, index: edit.to, parent: root, child_index, kind, data }])
                                .unwrap();
                            map.set(new, &"Name".parse().unwrap(), value).unwrap();
                        }
                        _ => {
                            if let Err(error) = map.set(object, &edit.field.parse().unwrap(), value) {
                                panic!("{name}/{seed}/{at}: {} {error}", edit.field)
                            }
                        }
                    }
                }
                let contents = Contents::new(session.map(id).unwrap());
                let mut file = contents.to_file().unwrap();
                match &mut file {
                    MapFile::DS1(msb) => msb.big_endian = false,
                    MapFile::NR(msb) => msb.events.version = 78,
                    MapFile::DS2(msb) => {
                        msb.format = ds2::MapFormat::DarkSouls2Scholar;
                        msb.bone_names.names.clear();
                    }
                    MapFile::DS3(msb) => msb.bone_names.names.clear(),
                    _ => {}
                }
                let found = match file.to_bytes() {
                    Ok(bytes) => {
                        if std::env::var("FUZZ_DUMP").is_ok_and(|d| d == format!("{name}/{seed}/{at}")) {
                            std::fs::write(format!("{OUT}/dump-rust.msb"), &bytes).unwrap();
                        }
                        assert!(contents.to_readable_bytes().unwrap() == contents.to_file().unwrap().to_bytes().unwrap());
                        hash(&bytes)
                    }
                    Err(error) => match file.missing_references().unwrap().first() {
                        Some(missing) => {
                            contents.to_readable_bytes().unwrap_or_else(|e| panic!("{name}/{seed}/{at}: {e:?}"));
                            let (place, _, entry) = contents.referrer(missing).unwrap();
                            assert!(error.to_string().contains(&missing.to_string()), "{error}");
                            let mut fields: Vec<_> = references_to(entry.as_ref(), &missing.name).iter().map(ToString::to_string).collect();
                            if let Some(next) = case.get(at + 1).filter(|next| step.result.split('|').nth(2) == Some(&missing.name) && next.edits[0].field != "ModelName") {
                                let mut expected: Vec<_> = next.edits.iter().map(|e| e.field.clone()).collect();
                                fields.retain(|f| !f.contains("].") );fields.sort();
                                expected.sort();
                                assert_eq!(fields, expected, "{name}/{seed}/{at}");
                            }
                            format!("missing|{place}|{}|{missing}", missing.name)
                        }
                        None => format!("error|{error}"),
                    },
                };
                *kinds.entry(step.result.split('|').next().unwrap().to_owned()).or_default() += 1;
                let same = found == step.result || step.result.strip_prefix("KeyNotFoundException|Name not found: ").is_some_and(|n| found.split('|').nth(2) == Some(n) || found.split('|').nth(2) == Some(n.trim()));
                if step.result.starts_with("ArgumentOut") {
                    break;
                }
                if !same {
                    bad += 1;
                    if bad < 60 {
                        println!("{name}/{seed}/{at}:\n   C#   {}\n   Rust {found}", step.result);
                    }
                    break;
                }
            }
        }
        println!("{name}: {steps} steps {kinds:?}");
    }
    println!("{bad} differ");
}

#[test]
fn angles() {
    let mut worst = 0.0f32;
    let mut different = 0;
    let text = std::fs::read_to_string(format!("{OUT}/angles.txt")).unwrap();
    for line in text.lines() {
        let v: Vec<f32> = line.split(' ').map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap())).collect();
        let found = super::offset::turned(v[0]);
        if found.to_bits() != v[2].to_bits() && !(found.is_nan() && v[2].is_nan()) {
            different += 1; if different < 12 { println!("{:e} -> C# {:e} Rust {found:e}", v[0], v[2]); }
            let off = (found - v[2]).abs() / v[2].abs().max(f32::MIN_POSITIVE);
            if off > worst || off.is_nan() {
                worst = off;
                println!("{} -> C# {} Rust {found} ({off})", v[0], v[2]);
            }
        }
        if (v[1] != 0.0 || v[3] != 0.0) && !v[1].is_nan() {
            println!("{}: x {} z {}", v[0], v[1], v[3]);
        }
    }
    println!("{different} of {} differ, worst {worst}", text.lines().count());
}
