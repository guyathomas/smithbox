//! Edits, undo, redo and saves in several views in an order made by chance. After every step each file that counts as
//! unmodified is on the disk as it is shown, an undo changes nothing but what its step changed, and no view is stuck.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::Arc;

use common::{content, World};
use ed_material::bank::Content;
use ed_material::material::key_of;
use parking_lot::Mutex;
use sb_assets::{matbin, Matbin};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use serde_json::{json, Value as Json};

const MATBINS: &str = "project/material/allmaterial.matbinbnd.dcx";
const FOLDER: &str = r"N:\GR\data\INTERROOT_win64\material\matbin\";
const VIEWS: u32 = 3;

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % end.max(1)
    }
}

/// Every value by where it is: the file and the name of the param or field.
type State = BTreeMap<(u32, String), String>;

fn state(world: &World) -> State {
    world.read(|_, bank| {
        let mut state = State::new();
        for file in bank.binders().iter().flat_map(|binder| binder.files()) {
            state.insert((file.id, "key".to_owned()), file.key.to_string());
            let Some(material) = file.material() else { continue };
            state.insert((file.id, "shader".to_owned()), material.shader_path().to_owned());
            for (_, _, entry) in material.entries() {
                state.insert((file.id, format!("param {}", entry.name())), entry.value().unwrap().text());
            }
        }
        state
    })
}

/// The places whose values differ.
fn difference(a: &State, b: &State) -> BTreeSet<(u32, String)> {
    a.keys().chain(b.keys()).filter(|key| a.get(*key) != b.get(*key)).cloned().collect()
}

/// The names and bytes of the files in the binder on the disk.
fn on_disk(world: &World) -> Vec<(String, Vec<u8>)> {
    let data = fs::read(world.folder.join(MATBINS)).unwrap();
    let files = Bnd4::from_bytes(&content(&data).1).unwrap().files;
    files.into_iter().map(|file| (file.name.unwrap(), file.bytes)).collect()
}

/// The names and contents of the files that are shown, and whether they count as modified.
fn shown(world: &World) -> Vec<(String, Option<Vec<u8>>, bool)> {
    world.read(|_, bank| {
        let files = bank.binders()[0].files().iter();
        let bytes = |content: &Content| match content {
            Content::Material(material) => Some(material.write().unwrap()),
            _ => None,
        };
        files.map(|file| (file.key.to_string(), bytes(file.content()), file.is_modified())).collect()
    })
}

fn written_again(bytes: &[u8]) -> Vec<u8> {
    Matbin::from_bytes(bytes).unwrap().to_bytes().unwrap()
}

fn world() -> World {
    let file = |id: i32| {
        let param = |index: i32| {
            let name = format!("p{index}");
            matbin::Param { key: key_of(&name), name, value: matbin::ParamValue::Int(id * 10 + index) }
        };
        let material =
            Matbin { shader_path: format!("shader {id}"), params: (0..4).map(param).collect(), ..Matbin::default() };
        // Bytes that this program doesn't write itself
        let bytes = [material.to_bytes().unwrap(), vec![0; 16]].concat();
        BinderFile::new(FileFlags::FLAG1, id, Some(format!("{FOLDER}m{id}.matbin")), bytes)
    };
    let mut files: Vec<_> = (0..5).map(file).collect();
    files.insert(2, BinderFile::new(FileFlags::FLAG1, 0, Some(format!("{FOLDER}readme.txt")), b"text".to_vec()));
    let binder = Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap();
    let data = sb_containers::compress(&binder, DcxType::DcxDflt10000_44_9).unwrap();
    World::new(ProjectType::ER, &BTreeMap::from([(MATBINS.to_owned(), data)]))
}

/// An edit made by chance. `None` when it was refused or did nothing.
fn edit(host: &Arc<Host>, id: ProjectId, random: &mut Random, view: u32, count: &mut usize) -> Option<&'static str> {
    let call = |name: &str, args: Json| -> Result<Json> {
        let answer = host.call(Call { name: name.to_owned(), project: Some(id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    };
    let files: Vec<_> = host
        .read_project(id, |project| {
            let bank = project.parts.get::<ed_material::bank::MaterialBank>()?;
            let files = bank.binders()[0].files().iter();
            Ok(files.filter_map(|file| Some((file.id, file.material()?.entries().count()))).collect())
        })
        .unwrap();
    let (file, params) = files[random.below(files.len())];
    *count += 1;
    let param = random.below(params);
    let property = |edit: Json| {
        let target = json!({ "source": "material/parameters", "objects": [file], "view": view });
        let history = json!({ "editor": "material", "view": view });
        call("props/edit", json!({ "target": target, "history": history, "edit": edit }))
    };
    let name = format!("m{}", random.below(9));
    let (kind, result) = match random.below(10) {
        0 => ("shader", property(json!({ "kind": "Set", "path": "ShaderPath", "text": [format!("s{count}")] }))),
        1..=3 => {
            let path = format!("Params[{param}].Value");
            ("value", property(json!({ "kind": "Set", "path": path, "text": [count.to_string()] })))
        }
        4 | 5 => ("remove", property(json!({ "kind": "Remove", "path": "Params", "index": param }))),
        6 => {
            let entry = json!({
                "Format": "Smithbox Material Entry", "Kind": "MATBIN", "List": "Params",
                "Param": { "Name": format!("new{count}"), "Type": "Int", "Ints": [*count] },
            });
            let args = json!({
                "view": view, "file": file, "list": "Params", "index": param, "over": random.below(3) == 0,
                "text": entry.to_string(),
            });
            ("paste", call("material/entry/paste", args))
        }
        7 => ("file", call("material/file/rename", json!({ "view": view, "file": file, "name": name }))),
        8 => ("file", call("material/file/duplicate", json!({ "view": view, "file": file, "name": name }))),
        _ if files.len() > 2 => ("file", call("material/file/delete", json!({ "view": view, "file": file }))),
        _ => return None,
    };
    match result {
        Ok(changes) => (!changes.is_null()).then_some(kind),
        Err(error) => {
            assert_ne!(error.code, ErrorCode::Internal, "{error}");
            None
        }
    }
}

/// What a step changed, with the values from before it. Those of an entry that another view had removed when the step was
/// done again aren't known.
struct Step {
    kind: &'static str,
    changed: BTreeSet<(u32, String)>,
    before: State,
    unknown: BTreeSet<(u32, String)>,
}

fn run(seed: u64) {
    let world = world();
    for _ in 1..VIEWS {
        world.get("material/view/open", json!(null));
    }
    let mut random = Random(seed);
    let mut count = 0;
    let mut steps: Vec<Vec<Step>> = (0..VIEWS).map(|_| Vec::new()).collect();
    let mut undone: Vec<Vec<Step>> = (0..VIEWS).map(|_| Vec::new()).collect();
    let is_edited = Arc::new(Mutex::new(Vec::new()));
    for turn in 0..250 {
        let view = random.below(VIEWS as usize) as u32;
        let of = view as usize;
        let before = state(&world);
        match random.below(10) {
            0..=4 => {
                if let Some(kind) = edit(&world.host, world.id, &mut random, view, &mut count) {
                    let changed = difference(&before, &state(&world));
                    steps[of].push(Step { kind, changed, before, unknown: BTreeSet::new() });
                    undone[of].clear();
                }
            }
            5..=7 => {
                let args = json!({ "editor": "material", "view": view });
                let is_undo = random.below(3) > 0;
                let result = world.call(if is_undo { "edit/undo" } else { "edit/redo" }, args);
                let after = state(&world);
                match result {
                    // Another view took away what it is for
                    Err(error) => {
                        assert_eq!(error.code, ErrorCode::NotFound, "{error}");
                        assert_eq!(before, after);
                    }
                    Ok(changes) if changes.is_null() => {
                        assert!(if is_undo { &steps } else { &undone }[of].is_empty(), "{seed} {turn}");
                    }
                    Ok(_) if is_undo => {
                        let step = steps[of].pop().unwrap();
                        let changed = difference(&before, &after);
                        if step.kind == "file" {
                            let files = |changed: &BTreeSet<(u32, String)>| {
                                changed.iter().map(|(file, _)| *file).collect::<BTreeSet<_>>()
                            };
                            assert!(files(&changed).is_subset(&files(&step.changed)), "{seed} {turn}");
                        } else {
                            assert!(changed.is_subset(&step.changed), "{seed} {turn} {} {changed:?}", step.kind);
                            for place in step.changed.difference(&step.unknown) {
                                let is_file_gone = !before.contains_key(&(place.0, "key".to_owned()));
                                let is_gone = is_file_gone || step.kind != "remove" && !before.contains_key(place);
                                // It comes back as the other views have left it
                                let comes_back =
                                    matches!(step.kind, "remove" | "paste") && step.before.contains_key(place);
                                let is_right = match comes_back {
                                    true => after.contains_key(place),
                                    false => after.get(place) == step.before.get(place),
                                };
                                assert!(
                                    is_right || is_gone && !after.contains_key(place),
                                    "{seed} {turn} {}",
                                    step.kind
                                );
                            }
                        }
                        undone[of].push(step);
                    }
                    Ok(_) => {
                        let step = undone[of].pop().unwrap();
                        let mut changed = step.changed;
                        let is_unknown =
                            |place: &&(u32, String)| !before.contains_key(*place) && !after.contains_key(*place);
                        let unknown = changed.iter().filter(is_unknown).cloned().collect();
                        changed.extend(difference(&before, &after));
                        steps[of].push(Step { changed, before, unknown, ..step });
                    }
                }
            }
            _ => {
                let expected: Vec<_> = shown(&world).into_iter().map(|(name, bytes, _)| (name, bytes)).collect();
                // Sometimes there is an edit while the files are written
                let during = (random.below(3) == 0).then(|| (random.below(1000) as u64, count));
                let during = Mutex::new(during);
                let (host, id, edited) = (Arc::downgrade(&world.host), world.id, is_edited.clone());
                world.read(|project, _| {
                    project.parts.get::<ProjectFiles>().unwrap().before_write(move |_| {
                        let next = during.lock().take();
                        if let Some((seed, mut count)) = next {
                            let host = host.upgrade().unwrap();
                            let kind = edit(&host, id, &mut Random(seed), view, &mut count);
                            edited.lock().push((kind, count));
                        }
                        Ok(())
                    });
                });
                let report = world.save();
                assert!(report.failed.is_empty(), "{report:?}");
                let edit = is_edited.lock().pop();
                if let Some((kind, new_count)) = edit {
                    count = new_count;
                    if let Some(kind) = kind {
                        let changed = difference(&before, &state(&world));
                        steps[of].push(Step { kind, changed, before, unknown: BTreeSet::new() });
                        undone[of].clear();
                    }
                } else {
                    assert!(world.unsaved().is_empty());
                    assert!(shown(&world).iter().all(|(.., is_modified)| !is_modified));
                }
                if !report.saved.is_empty() {
                    let disk = on_disk(&world);
                    let names = |files: &[(String, Option<Vec<u8>>)]| {
                        files.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>()
                    };
                    assert_eq!(names(&expected), disk.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>());
                    for ((name, expected), (_, bytes)) in expected.iter().zip(&disk) {
                        match expected {
                            Some(expected) => assert_eq!(*expected, written_again(bytes), "{seed} {turn} {name}"),
                            None => assert_eq!(*bytes, b"text"),
                        }
                    }
                }
            }
        }
        // What counts as unmodified is what the disk has
        let mut disk = BTreeMap::new();
        for (name, bytes) in on_disk(&world) {
            disk.entry(name).or_insert(Vec::new()).push(bytes);
        }
        let mut are_modified = false;
        for (name, bytes, is_modified) in shown(&world) {
            are_modified |= is_modified;
            let is_there = |bytes: &Vec<u8>| disk[&name].iter().any(|other| written_again(other) == *bytes);
            assert!(is_modified || bytes.is_none_or(|bytes| is_there(&bytes)), "{seed} {turn} {name}");
        }
        assert!(!are_modified || !world.unsaved().is_empty(), "{seed} {turn}");
    }

    // Back to the beginning, whatever order that takes
    for _ in 0..2000 {
        let view = random.below(VIEWS as usize);
        let _ = world.call("edit/undo", json!({ "editor": "material", "view": view }));
    }
    let left: usize = world.read(|project, _| {
        use sb_edit::Edit;
        (0..VIEWS).map(|view| project.steps(ed_material::edit::history(view)).undo.len()).sum()
    });
    assert_eq!(left, 0, "{seed}: no view waits for another one for ever");
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world).len(), shown(&world).len());
}

#[test]
fn edits_and_saves_in_any_order() {
    let seeds = std::env::var("SEEDS").ok().and_then(|seeds| seeds.parse().ok()).unwrap_or(8);
    (0..seeds).for_each(run);
}
