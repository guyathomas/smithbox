//! Map pieces, objects and textures from one map into another: single steps beside those of C#, and whole transfers in a made-up
//! project.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ed_map::session::MapSession;
use ed_maptools::asset_transfer::{rename, scan, Model, NewNames, ScanInput};
use ed_material::containers::Containers;
use sb_contract::*;
use sb_fields::Value as Field;
use sb_maps::read::MapFile;
use sb_project::vfs::{english, VfsPath};
use sb_settings::Settings;
use serde_json::{json, Value};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/asset_transfer");
const TARGET: &str = "m30_00_00_00";
const SOURCE: &str = "m31_00_00_00";

/// The files that the C# code read, with their paths in the game.
fn files_of(game: &str) -> Vec<(String, Vec<u8>)> {
    fn add(folder: &Path, root: &Path, files: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                add(&path, root, files);
            } else {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                files.push((name, fs::read(&path).unwrap()));
            }
        }
    }
    let (root, mut files) = (PathBuf::from(FIXTURES).join(game), Vec::new());
    add(&root, &root, &mut files);
    files
}

fn json_of(name: &str) -> Value {
    serde_json::from_slice(&fs::read(Path::new(FIXTURES).join(name)).unwrap()).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

#[test]
fn a_scan_finds_what_that_of_c_sharp_does() {
    for (name, game, map) in [("ds3", ProjectType::DS3, TARGET), ("ds2", ProjectType::DS2S, "m10_02_00_00")] {
        let world = World::with(game, &files_of(name), &[], register);
        let expected = json_of(&format!("{name}.json"));
        let model = |model: &Value| Model {
            name: text(&model["ModelName"]).to_owned(),
            container: model["ContainerPath"].as_str().map(|path| VfsPath::new(path).unwrap()),
            inner: text(&model["InnerName"]).to_owned(),
            parts: model["Parts"].as_u64().unwrap() as usize,
        };
        let models = expected["Models"].as_array().unwrap().iter().map(model).collect();
        let input = world.host.read_project(world.id, |project| ScanInput::new(project, map, models)).unwrap();
        let found = scan(&TaskContext::detached(&world.host, Some(world.id)), &input).unwrap();

        assert_eq!(found.key, text(&expected["TargetKey"]));
        // The files that the game has besides these aren't there
        for problem in expected["Problems"].as_array().unwrap() {
            assert!(found.problems.iter().any(|ours| ours == text(problem)), "{problem} {:?}", found.problems);
        }
        for path in expected["TargetBinders"].as_array().unwrap() {
            assert!(found.targets.iter().any(|ours| ours == text(path)), "{path}");
        }
        let counts = [("ModelCount", found.models), ("UsedCount", found.used), ("PresentCount", found.present)];
        for (count, ours) in counts.into_iter().chain([("OwnTpfCount", found.own)]) {
            assert_eq!(expected[count], json!(ours), "{name} {count}");
        }
        let missing = found.missing.iter().map(|texture| {
            json!({ "Name": texture.name, "Sources": texture.sources, "TexturePaths": texture.texture_paths,
                "UsedBy": texture.used_by })
        });
        assert_eq!(expected["Missing"], Value::Array(missing.collect()), "{name}");
        let not_found = found.not_found.iter().map(
            |texture| json!({ "Name": texture.name, "TexturePath": texture.texture_path, "UsedBy": texture.used_by }),
        );
        assert_eq!(expected["NotFound"], Value::Array(not_found.collect()), "{name}");
    }
}

#[test]
fn a_map_piece_gets_the_names_that_c_sharp_gives_it() {
    let containers = Containers::new(ProjectType::DS3, &Settings::default()).unwrap();
    for name in ["loose", "flver", "bnd4", "bnd3"] {
        let read = |name: String| fs::read(Path::new(FIXTURES).join("rename").join(name)).unwrap();
        let data = read(format!("{name}.bin"));
        for (what, to) in [("same", "m31_00_00_00_ABCDEF"), ("longer", "m31_00_00_00_00000500")] {
            let names = NewNames { stem: ("m30_00_00_00_000500", to), map: (TARGET, SOURCE) };
            let renamed = rename(&data, &names, &containers, &english()).unwrap();
            assert_eq!(sb_containers::is_dcx(&renamed), sb_containers::is_dcx(&data));
            let plain = sb_containers::unwrap_dcx(&renamed, &containers.options).unwrap().0;
            assert!(plain == read(format!("{name}.{what}.bin")), "{name} {what}");
        }
    }
}

fn register(r: &mut Registry) {
    ed_maptools::register(r);
    ed_texture::register(r);
}

fn map_file(name: &str, parts: &[(&str, &str, &str)]) -> (String, Vec<u8>) {
    let mut map = MapFile::new(ProjectType::DS3).unwrap();
    for (kind, model, name) in parts {
        add(map.parts_mut(), kind, name, vec![("ModelName", Field::String((*model).to_owned()))]);
    }
    map.rebuild_models(name);
    msb(name, &map)
}

fn files() -> Vec<(String, Vec<u8>)> {
    let mut files = files_of("ds3");
    files.push(map_file(
        TARGET,
        &[
            ("MapPiece", "m000500", "m000500_0000"),
            ("MapPiece", "m000501", "m000501_0000"),
            ("Object", "o000100", "box"),
        ],
    ));
    files.push(map_file(
        SOURCE,
        &[
            ("MapPiece", "m000500", "wall_a"),
            ("MapPiece", "m000500", "wall_b"),
            ("MapPiece", "m0005", "odd"),
            ("Object", "o000100", "box"),
            ("DummyObject", "o000100", "ghost"),
            ("Enemy", "c1000", "enemy"),
        ],
    ));
    files
}

fn world() -> World {
    let world = World::with(ProjectType::DS3, &files(), &[], register);
    let cx = TaskContext::detached(&world.host, Some(world.id));
    world.host.shared.editor("texture").unwrap().clone().load(&cx).unwrap();
    world.call("map/load-all", json!({ "view": 0, "maps": [SOURCE, TARGET], "preferred": null })).unwrap();
    let find = || world.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
    while let Some(task) = find() {
        let _ = world.host.shared.tasks().wait(task.id);
    }
    world.show_target();
    world
}

impl World {
    fn show_target(&self) {
        let show = |project: &mut Project| {
            let root = project.parts.get::<MapSession>()?.find(TARGET).unwrap().root();
            ed_map::session::select(project, 0, &[root], list::SelectMode::Replace)
        };
        self.host.edit_project(self.id, show).unwrap();
    }

    fn ask(&self, name: &str, args: Value) -> Value {
        self.call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn doc(&self, map: &str) -> Value {
        self.host
            .read_project(self.id, |project| Ok(json!(project.parts.get::<MapSession>()?.find(map).unwrap().id())))
            .unwrap()
    }

    /// Name and model of all parts.
    fn parts(&self, map: &str) -> HashMap<String, String> {
        let parts = |project: &Project| {
            let map = project.parts.get::<MapSession>()?.find(map).unwrap();
            let part = |id: &u32| match map.value(*id, "ModelName") {
                Ok(Field::String(model)) => Some((map.name_of(*id).into_owned(), model)),
                _ => None,
            };
            Ok(map.objects().iter().filter_map(part).collect())
        };
        self.host.read_project(self.id, parts).unwrap()
    }

    fn found(&self, search: &str, selected: Value) -> Value {
        let source = self.doc(SOURCE);
        let args = json!({ "source": source, "search": search, "exact": false, "selected": selected });
        self.ask("map/part-transfer/find", args)
    }

    fn missing(&self, scan: &Value) -> Vec<String> {
        scan["missing"].as_array().unwrap().iter().map(|texture| text(&texture["name"]).to_owned()).collect()
    }
}

#[test]
fn missing_textures_are_copied_into_the_binders_of_the_map() {
    let world = world();
    let state = world.ask("map/texture-transfer/state", json!({ "view": 0 }));
    assert_eq!(state["isSupported"], json!(true));
    assert_eq!((text(&state["map"]["name"]), text(&state["map"]["key"])), (TARGET, "m30"));
    assert_eq!(state["map"]["binders"].as_array().unwrap().len(), 4);
    assert_eq!(state["map"]["hasUnsaved"], json!(false));

    let scan = world.ask("map/texture-transfer/scan", json!({ "view": 0 }));
    assert_eq!(world.missing(&scan), ["m31_tree_a", "m32_z_a", "m_shared_a"]);
    let find = json!({ "names": world.missing(&scan), "search": "m31|shared", "exact": false });
    assert_eq!(world.ask("map/texture-transfer/find", find), json!(["m31_tree_a", "m_shared_a"]));
    let textures = json!([
        { "name": "m31_tree_a", "source": "/map/m31/m31_0000.tpfbhd" },
        { "name": "m_shared_a", "source": "/map/m32/m32_0000.tpfbhd" },
        { "name": "m30_wall_a", "source": "/map/m32/m32_0000.tpfbhd" },
        { "name": "m_nothing", "source": "/map/m32/m32_0000.tpfbhd" },
        { "name": "m32_z_a", "source": "/map/m39/m39_0000.tpfbhd" },
    ]);
    let added = world.ask("map/texture-transfer/add", json!({ "map": TARGET, "textures": textures }));
    // The file m30_0003 isn't there
    let lines: Vec<_> = text(&added["text"]).lines().collect();
    assert_eq!(lines[0], "Added 2 textures and 2 low detail versions, and wrote 3 binders.", "{added}");
    assert_eq!(lines[1], "1 were already in the binders.");
    assert_eq!(added["errors"].as_array().unwrap().len(), 3, "{added}");
    let scan = world.ask("map/texture-transfer/scan", json!({ "view": 0 }));
    assert_eq!(world.missing(&scan), ["m32_z_a"]);

    // The names are spelled as in the source, and nothing else changed
    let names = |project: &Project| {
        let bank = project.parts.get::<ed_texture::bank::TextureBank>()?;
        let files = bank.containers().iter().flat_map(|container| container.files());
        Ok(files.map(|file| file.name.to_string()).collect::<Vec<_>>())
    };
    let mut names = world.host.read_project(world.id, names).unwrap();
    names.sort();
    let expected = [
        "m30_roof_a.tpf.dcx",
        "m30_wall_a.tpf.dcx",
        "m30_wall_n.tpf.dcx",
        "m31_Tree_a.tpf.dcx",
        "m31_Tree_a_l.tpf.dcx",
        "m_shared_a.tpf.dcx",
        "m_shared_a_l.tpf.dcx",
    ];
    assert_eq!(names, expected);

    // Only what is selected
    world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapEditor_TextureTransfer_SelectionOnly = true;
    });
    let error = world.call("map/texture-transfer/scan", json!({ "view": 0 })).unwrap_err();
    assert_eq!(error.message, "No map pieces or objects to check.");
}

#[test]
fn parts_come_with_their_models_and_textures() {
    let world = world();
    let source = world.doc(SOURCE);
    let all = world.found("", Value::Null);
    assert_eq!(all.as_array().unwrap().len(), 5);
    assert_eq!(world.found("m000500", Value::Null).as_array().unwrap().len(), 2);
    assert_eq!(world.found("", json!(0)), json!([]));
    let args = json!({ "view": 0, "source": source, "parts": all });
    let state = world.ask("map/part-transfer/state", args.clone());
    assert_eq!(text(&state["target"]["name"]), TARGET);
    assert_eq!((&state["pieces"], &state["checkedObjects"]), (&json!(3), &json!(2)));
    assert_eq!((&state["textures"], &state["sameFolder"]), (&json!("Copy"), &Value::Null));
    let plan = world.ask("map/part-transfer/plan", args.clone());
    // The folder of the target has others with the number and the next ones
    let port = &plan["ports"][0];
    assert_eq!((text(&port["source"]), &port["parts"]), ("m31_00_00_00_000500", &json!(2)));
    let target = text(&port["target"]).to_owned();
    assert!(target.starts_with("m30_00_00_00_0005") && target != "m30_00_00_00_000500", "{target}");
    assert_eq!((&plan["count"], &plan["skipped"]), (&json!(4), &json!(1)));
    let problem = "m0005: m31_00_00_00_0005 isn't named like a map piece of this game, so it can't be given a new ID.";
    assert_eq!(plan["problems"], json!([problem]));

    let scan = world.ask("map/part-transfer/scan", args.clone());
    assert_eq!(world.missing(&scan), ["m31_tree_a", "m31_tree_n"]);
    let mut run = args.clone();
    run["textures"] = json!({ "kind": "Missing" });
    let report = world.ask("map/part-transfer/run", run);
    let lines: Vec<_> = text(&report["text"]).lines().collect();
    assert_eq!(lines[0], "Copied 4 parts into m30_00_00_00, with 1 ported map piece models.", "{report}");
    assert!(lines[2].starts_with("Copied 2 textures and 1 low detail twins into "), "{report}");
    let model = format!("m{}", &target[13..]);
    let parts = world.parts(TARGET);
    assert_eq!(parts.len(), 7, "{parts:?}");
    assert_eq!(parts[&format!("{model}_0000")], model);
    assert_eq!(parts[&format!("{model}_0001")], model);
    let path = world.folder.join(format!("project/map/{TARGET}/{target}.mapbnd.dcx"));
    let (binder, _) = sb_containers::read_file::<sb_containers::Bnd4>(&fs::read(path).unwrap()).unwrap();
    assert!(binder.files[0].name.as_deref().unwrap().ends_with(&format!("{TARGET}\\{target}\\{target}.flver")));

    // It is one step
    world.ask("edit/undo", json!({ "editor": "map", "view": 0 }));
    assert_eq!(world.parts(TARGET).len(), 3);
    // The originals are selected again, which are in the other map
    world.show_target();
    // The next one doesn't get the number of the new file
    let plan = world.ask("map/part-transfer/plan", args);
    assert_ne!(text(&plan["ports"][0]["target"]), target);
}

#[test]
fn one_map_piece_gets_the_number_that_was_typed() {
    let world = world();
    let args =
        |number: Value| json!({ "folder": SOURCE, "piece": "m31_00_00_00_000500", "map": TARGET, "number": number });
    let plan = |number: &str| world.ask("map/piece-port/plan", args(json!(number)));
    assert_eq!(text(&plan("12")["problem"]), "Enter a number of 6 digits.");
    assert_eq!(text(&plan("000501")["problem"]), "m30_00_00_00_000501 already exists in the target map.");
    let chosen = plan("123456");
    assert_eq!((text(&chosen["file"]), text(&chosen["modelName"])), ("m30_00_00_00_123456", "m123456"));
    assert_eq!(world.missing(&world.ask("map/piece-port/scan", args(Value::Null))), ["m31_tree_a", "m31_tree_n"]);
    let mut run = args(json!("123456"));
    run["textures"] = json!({ "kind": "None" });
    let report = world.ask("map/piece-port/run", run);
    assert_eq!(text(&report["modelName"]), "m123456");
    assert!(text(&report["text"]).starts_with("Ported m31_00_00_00_000500 as m30_00_00_00_123456 ("), "{report}");
    assert_eq!(text(&plan("123456")["problem"]), "m30_00_00_00_123456 already exists in the target map.");
}

#[test]
fn the_page_has_a_project_to_test_with() {
    // Written with UPDATE_FIXTURES=1, for the test of the page in a browser
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/asset_transfer_project/project");
    for (path, data) in files() {
        let file = folder.join(&path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, &data).unwrap();
        }
        assert!(fs::read(&file).unwrap() == data, "{path} is old: UPDATE_FIXTURES=1");
    }
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-maptools/asset_transfer", ed_maptools::asset_transfer::register);
}
