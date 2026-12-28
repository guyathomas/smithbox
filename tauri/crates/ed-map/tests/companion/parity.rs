//! Replay the C# map bank commands in `parity-app/Generators/MapCompanionBanks.cs`.
use super::*;
use base64::prelude::{Engine, BASE64_STANDARD};
use ed_map::companion::{
    legacy::{Data, Snapshot},
    mfr, prefab,
    sekiro::{self, Marks},
};
use sb_containers::{dcx, BinderFile, Bnd3, Bnd4, Bxf4, DcxType, ReadOptions};
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::wall::CellType;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    files: BTreeMap<String, String>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    command: String,
    state: Vec<String>,
}

fn nodes(map: &OpenMap) -> Vec<u32> {
    map.files().iter().filter_map(|file| file.node).collect()
}

fn find(map: &OpenMap, node: &str, path: &str) -> u32 {
    let start = nodes(map)[node.parse::<usize>().unwrap()];
    path.split('/').fold(start, |id, index| map.entity(id).unwrap().children()[index.parse::<usize>().unwrap()])
}

fn list(map: &OpenMap) -> Vec<String> {
    let child = |id: &u32| {
        let child = map.entity(*id).unwrap();
        match child.children().len() {
            0 => format!("{:?}", child.kind()),
            count => format!("{:?}({count})", child.kind()),
        }
    };
    nodes(map)
        .into_iter()
        .map(|id| {
            let children: Vec<_> = map.entity(id).unwrap().children().iter().map(child).collect();
            format!("{}: {}", map.name_of(id), children.join(" "))
        })
        .collect()
}

fn three(words: &[&str]) -> Vector3 {
    let [x, y, z] = [words[0], words[1], words[2]].map(|n| n.parse().unwrap());
    Vector3::new(x, y, z)
}

/// The generator manipulates file children directly. A copy is shallow, even for an MSLD area.
fn edit_children(project: &mut Project, map: DocId, words: &[&str]) -> Result<()> {
    let target = project.parts.get::<MapSession>()?.map(map)?;
    let node = nodes(target)[words[1].parse::<usize>().unwrap()];
    match words[0] {
        "set" => {
            let id = find(target, words[1], words[2]);
            let value = match target.value(id, words[3])? {
                Value::Vector3(_) => Value::Vector3(three(&words[4..])),
                Value::I32(_) => Value::I32(words[4].parse().unwrap()),
                Value::String(_) => Value::String(words[4..].join(" ")),
                other => panic!("Unexpected field value {other:?}"),
            };
            project.parts.get_mut::<MapSession>()?.edit(map)?.set(id, &words[3].parse()?, value)?;
        }
        "remove" => {
            let ids = target.below(find(target, words[1], words[2]));
            project.parts.get_mut::<MapSession>()?.edit(map)?.remove(&ids)?;
        }
        "copy" => {
            let source = find(target, words.get(3).unwrap_or(&words[1]), words[2]);
            let from = target.entity(source)?;
            let placed = Placed {
                id: project.new_id(),
                index: target.objects().len(),
                parent: node,
                child_index: target.entity(node)?.children().len(),
                kind: from.kind(),
                data: from.data().clone(),
            };
            project.parts.get_mut::<MapSession>()?.edit(map)?.insert(vec![placed])?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn run(project: &mut Project, map: DocId, command: &str) -> Result<()> {
    let words: Vec<_> = command.split(' ').collect();
    let title = Description::new("Edit");
    match words[0] {
        "set" | "remove" | "copy" => edit_children(project, map, &words)?,
        "wall" | "nojump" | "remap" => {
            let model = words[1];
            let mut marks = Marks::get(project, map, model)?;
            match words[0] {
                "wall" => {
                    let key = words[2].parse().unwrap();
                    let kind = match words[3] {
                        "Wall" => Some(CellType::Wall),
                        "None" => Some(CellType::None),
                        "-" => None,
                        _ => unreachable!(),
                    };
                    marks.set_triangle(key, kind.map(|kind| sekiro::triangle(model, key, kind)).transpose()?);
                }
                "nojump" => marks.set_no_jump(words[2].parse().unwrap(), words[3] == "+"),
                "remap" => {
                    let keys = words[2]
                        .split(',')
                        .map(|pair| {
                            let (old, new) = pair.split_once(':').unwrap();
                            (old.parse().unwrap(), new.parse().unwrap())
                        })
                        .collect();
                    marks = marks.remap(&keys);
                }
                _ => unreachable!(),
            }
            marks.replace(project, map, model, title)?;
        }
        "edge" => {
            let like = if words[2] == "copy" { words[3] } else { words[1] };
            let mut edge = sekiro::edge(project, map, like)?.unwrap().as_ref().clone();
            if words[2] == "pop" {
                edge.edges.pop();
            }
            sekiro::replace_edge(project, map, words[1], (words[2] != "none").then_some(edge), title)?;
        }
        "regions" => {
            let mut regions = mfr::get(project, map)?.unwrap().as_ref().clone();
            match words[1] {
                "pop" => {
                    regions.entries.pop();
                }
                "copy" => regions.entries.push(regions.entries[words[2].parse::<usize>().unwrap()].clone()),
                "move" => regions.entries[words[2].parse::<usize>().unwrap()].center = three(&words[3..]),
                _ => unreachable!(),
            }
            mfr::replace(project, map, regions, title)?;
        }
        "nvm" | "mcp" | "mcg" | "ngp" => {
            let snapshot = Snapshot::capture(project, map)?.unwrap();
            let mut data = snapshot.placed();
            match (&mut data, words[0]) {
                (Data::Nvm(nav), "nvm") => match words[2] {
                    "pop" => {
                        let file = nav.files.get_mut(words[1]).unwrap();
                        file.entities.clear();
                        file.vertices[0] += Vector3::ONE;
                    }
                    "none" => {
                        nav.files.shift_remove(words[1]).unwrap();
                    }
                    "copy" => {
                        nav.files.insert(words[1].into(), nav.files[words[3]].clone());
                    }
                    _ => unreachable!(),
                },
                (Data::Nvm(nav), "mcp") => nav.mcp.as_mut().unwrap().rooms[0].bounding_box_min -= Vector3::ONE,
                (Data::Nvm(nav), "mcg") => nav.mcg.as_mut().unwrap().nodes[0].position += Vector3::ONE,
                (Data::Ngp(nav), "ngp") => {
                    nav.ngp.meshes[words[2].parse::<usize>().unwrap()].vertices[0] = three(&words[3..])
                }
                _ => unreachable!(),
            }
            snapshot.replace(project, data, title)?;
        }
        _ => panic!("{command}"),
    }
    Ok(())
}

/// The generator asks every object bank to serialize, including on the first save. The regular
/// session skips clean documents, so explicitly request that pass here. This also exercises MSLD
/// bounds expansion before the first edge edit.
fn save(world: &World, map: DocId) -> Vec<String> {
    world.edit(|project| {
        let files = project.parts.get::<MapSession>()?.map(map)?.files();
        let docs: Vec<_> = files.iter().filter(|file| file.node.is_some()).map(|file| file.doc).collect();
        for doc in docs {
            project.mark_unsaved(doc);
        }
        Ok(())
    });
    world.save();
    saved(world)
}

/// What the project has on the disk, apart from its maps.
fn saved(world: &World) -> Vec<String> {
    let root = world.folder.join("project");
    let mut lines = Vec::new();
    for path in below(&root) {
        let name = format!("/{path}");
        let data = fs::read(root.join(&path)).unwrap();
        if name.ends_with("bdt")
            || name.ends_with(".prev")
            || name.contains(".msb")
            || name.contains("/.")
            || name.contains("/param/")
        {
            continue;
        }
        lines.push(describe(&name, 0, &data));
        let unpacked = dcx::unwrap_dcx(&data, &ReadOptions::default()).unwrap().0;
        let files = match () {
            () if name.ends_with("bhd") => {
                let contents = fs::read(root.join(path.strip_suffix("bhd").unwrap().to_owned() + "bdt")).unwrap();
                Bxf4::read_with(&data, &contents, &ReadOptions::default()).unwrap().files
            }
            () if name.contains(".aipbnd") => Bnd4::from_bytes(&unpacked).unwrap().files,
            () if name.contains(".nvmbnd") => Bnd3::from_bytes(&unpacked).unwrap().files,
            () => Vec::new(),
        };
        let line = |file: &BinderFile| format!("  {}", describe(file.name.as_deref().unwrap(), file.id, &file.bytes));
        lines.extend(files.iter().map(line));
    }
    lines
}

/// The files in a folder, by their paths from there.
fn below(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            match path.is_dir() {
                true => folders.push(path),
                false => found.push(path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/")),
            }
        }
    }
    found.sort();
    found
}

fn hash(data: &[u8]) -> String {
    format!("{:08x}", data.iter().fold(2_166_136_261_u32, |hash, b| (hash ^ u32::from(*b)).wrapping_mul(16_777_619)))
}

fn describe(name: &str, id: i32, data: &[u8]) -> String {
    let (data, compression) = dcx::unwrap_dcx(data, &ReadOptions::default()).unwrap();
    // What a binder says of its files depends on how well they were compressed
    let hash = if name.ends_with("bhd") { String::new() } else { hash(&data) };
    format!("{name}|{id}|{compression:?}|{hash}")
}

/// Only the spelling of the compression enum differs. Keep paths, member IDs and hashes exact.
fn canonical(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| {
            let mut parts = line.rsplitn(3, '|');
            let hash = parts.next().unwrap();
            let (Some(compression), Some(name_id)) = (parts.next(), parts.next()) else { return line };
            format!("{name_id}|{}|{hash}", compression.replace('_', "").to_ascii_lowercase())
        })
        .collect()
}

fn replay(input: &str) {
    let case: Case = serde_json::from_str(input).unwrap();
    let game = ProjectType::GAMES.into_iter().find(|game| format!("{game:?}") == case.game).unwrap();
    let files = case.files.into_iter().map(|(path, data)| (path, BASE64_STANDARD.decode(data).unwrap())).collect();
    let world = World::new(game, &[MAP], files);
    let map = world.map(MAP, |_, map| map.id());
    for (index, step) in case.steps.into_iter().enumerate() {
        let state = match step.command.as_str() {
            "list" => world.map(MAP, |_, map| list(map)),
            "save" => save(&world, map),
            command => {
                world.edit(|project| run(project, map, command));
                continue;
            }
        };
        assert_eq!(canonical(state), canonical(step.state), "step {index}: {}", step.command);
    }
}

macro_rules! parity_cases {
    ($($case:ident),* $(,)?) => {
        $(
            #[test]
            fn $case() {
                replay(include_str!(concat!("../fixtures/companion_banks/", stringify!($case), ".json")));
            }
        )*
    };
}

parity_cases!(
    aip, btab_bb, btab_ds3, btpb_bb, btpb_ds3, ds2, ds2s, fvb, mfr, mpw, msld, ngp, nvm_des, nvm_ds1, nvm_ds1r, walls,
);

#[test]
fn an_asset_can_be_made_of_others() {
    use sb_msb::db_nt::{models::Model, parts::Part, MapFile as Msb};
    use sb_msb::Entry;
    let mut model = Model::new_of(Model::KINDS.iter().position(|kind| kind.name == "Asset").unwrap());
    model.name = "AEG001_001".into();
    let mut part = Part::new_of(Part::KINDS.iter().position(|kind| kind.name == "Asset").unwrap());
    (part.name, part.model_name) = ("AEG001_001_9000".into(), Some("AEG001_001".into()));
    (part.position, part.scale) = (Vector3::new(1.0, 2.0, 3.0), Vector3::new(2.0, 2.0, 2.0));
    let mut prefab = Msb::default();
    prefab.models.entries.push(model);
    prefab.parts.entries.push(part);
    let file = dcx::compress(&prefab.to_bytes().unwrap(), DcxType::DcxDflt10000_44_9).unwrap();
    let world = World::new(ProjectType::DB_NT, &[], vec![("asset/aep/mapstudio/aep100_001_000.msb.dcx".into(), file)]);
    let members = |asset: &str| {
        world
            .host
            .read_project(world.id, |project| {
                prefab::members(project.parts.get::<ProjectModel>()?, asset, &ReadOptions::default())
            })
            .unwrap()
    };
    let found = members("AEP100_001");
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), found[0].model.as_str()), ("AEG001_001_9000", "AEG001_001"));
    let place = found[0].world;
    assert_eq!((place.m11, place.m41, place.m42, place.m43), (2.0, 1.0, 2.0, 3.0));
    assert!(members("AEP999_001").is_empty() && members("AEG100_001").is_empty());
}
