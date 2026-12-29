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

#[test]
fn ds3_piece_picker_lists_distinct_model_folders_without_requiring_matching_msbs() {
    use sb_project::project_model::{FileKind, ProjectModel};
    use std::collections::BTreeSet;

    // Use folders outside the DS3 dictionary so its own pieces cannot satisfy the assertion.
    // Two pieces share m90, one is in m91 and the only MSB is a submap sharing m90's assets.
    let (target, source) = ("m90_00_00_00", "m91_00_00_00");
    let mut files = files_of("ds3");
    for (path, _) in &mut files {
        *path = path.replace(TARGET, target).replace(SOURCE, source);
    }
    files.push(map_file("m90_00_01_00", &[]));
    let project = World::with(ProjectType::DS3, &files, &[], register);

    // Like C#'s ProjectFileLocator, the locator includes validated game files even without game archives.
    let dictionary = |p: &Project| {
        let model = p.parts.get::<ProjectModel>()?;
        Ok(model
            .locator
            .list(FileKind::MapPieces)
            .iter()
            .filter(|entry| !entry.is_added)
            .map(|entry| entry.folder().strip_prefix("/map/").unwrap().to_owned())
            .collect::<BTreeSet<_>>())
    };
    let mut expected = project.host.read_project(project.id, dictionary).unwrap();
    assert!(expected.insert(target.to_owned()));
    assert!(expected.insert(source.to_owned()));

    let folders = project.call("map/browser/piece-folders", Value::Null).unwrap();
    let names: Vec<_> = folders.as_array().unwrap().iter().map(|item| text(&item["map"])).collect();
    assert_eq!(names, expected.into_iter().collect::<Vec<_>>());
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
fn texture_confirmation_is_scoped_to_the_reviewed_map_and_document_revision() {
    use ed_texture::bank::{self, TextureBank};
    use ed_texture::edit::{self, EditTextures, TextureChange, TextureViews};
    use sb_edit::Edit;

    let world = world();
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let path = VfsPath::new("/map/m30/m30_0000.tpfbhd").unwrap();
    let doc = bank::open(&cx, &path).unwrap();
    let rename = |name: &str| {
        cx.edit(|project| {
            let id = project.parts.get::<TextureBank>()?.container(doc)?.files()[0].id;
            let view = project.parts.get::<TextureViews>()?.active();
            project.execute(
                edit::history(view),
                Box::new(EditTextures::new(
                    view,
                    "Rename",
                    vec![TextureChange::RenameTpf(id, format!("{name}.tpf.dcx").into())],
                )),
            )?;
            Ok(())
        })
        .unwrap()
    };
    let review = || world.ask("map/texture-transfer/review", json!(TARGET));
    let mut add = json!({"map": TARGET, "textures": [
        {"name":"m31_tree_a","source":"/map/m31/m31_0000.tpfbhd"},
        {"name":"m_shared_a","source":"/map/m32/m32_0000.tpfbhd"}
    ]});
    assert_eq!(review()["dirty"], json!([]));
    rename("earlier");
    let first = review();
    assert_eq!(first["dirty"][0]["doc"], json!(doc));
    assert_eq!(first["dirty"][0]["path"], path.as_str());
    assert_eq!(world.call("map/texture-transfer/add", add.clone()).unwrap_err().code, ErrorCode::Conflict);
    add["review"] = first.clone();
    add["review"]["map"] = json!(SOURCE);
    assert_eq!(world.call("map/texture-transfer/add", add.clone()).unwrap_err().code, ErrorCode::Conflict);
    rename("later");
    add["review"] = first.clone();
    assert_eq!(world.call("map/texture-transfer/add", add.clone()).unwrap_err().code, ErrorCode::Conflict);
    let before = world.parts(TARGET);
    let mut parts = json!({"view":0, "source":world.doc(SOURCE), "parts":world.found("", Value::Null),
        "textures":{"kind":"Missing"}, "review":first});
    parts["plan"] = world.ask("map/part-transfer/plan", parts.clone());
    assert_eq!(world.call("map/part-transfer/run", parts).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.parts(TARGET), before);
    let piece = json!({"folder":SOURCE,"piece":"m31_00_00_00_000500","map":TARGET,"number":"123456",
        "textures":{"kind":"Missing"},"review":first});
    assert_eq!(world.call("map/piece-port/run", piece.clone()).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.ask("map/piece-port/plan", piece)["modelName"], "m123456");
    assert!(cx.read(|p| Ok(p.documents().is_unsaved(doc))).unwrap());
    add["review"] = review();
    let added = world.ask("map/texture-transfer/add", add);
    assert!(text(&added["text"]).starts_with("Added 2 textures"), "{added}");
    assert_eq!(review()["dirty"], json!([]));
}

fn tree_texture_transfer(world: &World, search: &str) -> Value {
    let mut args = json!({ "view": 0, "source": world.doc(SOURCE), "parts": world.found(search, Value::Null) });
    args["plan"] = world.ask("map/part-transfer/plan", args.clone());
    args["review"] = world.ask("map/texture-transfer/review", json!(TARGET));
    args["textures"] = json!({
        "kind": "Found", "notFound": 0,
        "textures": [{ "name": "m31_tree_a", "source": "/map/m31/m31_0000.tpfbhd" }]
    });
    args
}

fn tree_missing(world: &World) -> bool {
    let scan = world.ask("map/texture-transfer/scan", json!({ "view": 0 }));
    world.missing(&scan).iter().any(|name| name == "m31_tree_a")
}

#[test]
fn an_empty_part_transfer_preview_cannot_write_textures() {
    let world = world();
    let args = tree_texture_transfer(&world, "odd");
    assert_eq!(args["plan"]["count"], 0);
    assert_eq!(args["plan"]["skipped"], 1);
    assert_eq!(world.call("map/part-transfer/run", args).unwrap_err().code, ErrorCode::Refused);
    assert!(tree_missing(&world));
}

#[test]
fn a_valid_transfer_still_copies_the_requested_textures_when_every_port_fails() {
    let world = world();
    let args = tree_texture_transfer(&world, "m000500");
    assert_eq!(args["plan"]["count"], 2);
    let before = world.parts(TARGET);
    world
        .host
        .read_project(world.id, |project| {
            project.parts.get::<sb_project::vfs::ProjectFiles>()?.before_write(|files| {
                if files.iter().any(|(path, _)| path.as_str().ends_with(".mapbnd.dcx")) {
                    return Err(AppError::refused("Map piece write failed"));
                }
                Ok(())
            });
            Ok(())
        })
        .unwrap();
    let report = world.ask("map/part-transfer/run", args.clone());
    assert!(text(&report["text"]).starts_with("Copied 0 parts"), "{report}");
    assert!(text(&report["text"]).contains("Copied 1 textures"), "{report}");
    assert_eq!(world.parts(TARGET), before);
    let scan = world.ask("map/part-transfer/scan", args);
    assert_eq!(world.missing(&scan), ["m31_tree_n"]);
}

#[test]
fn part_transfer_revalidates_the_source_after_staging_and_keeps_the_target_untouched() {
    verify_stale_transfer(false);
}

#[test]
fn a_stale_transfer_cannot_write_textures_when_every_port_fails() {
    verify_stale_transfer(true);
}

fn verify_stale_transfer(fail_port: bool) {
    use ed_map::session::NewValue;
    use sb_project::vfs::ProjectFiles;

    let world = world();
    let mut args = tree_texture_transfer(&world, "m000500");
    let plan = args["plan"].clone();
    let target = text(&plan["ports"][0]["target"]);
    let path = world.folder.join(format!("project/map/{TARGET}/{target}.mapbnd.dcx"));
    let before = world.parts(TARGET);
    args["plan"]["targetVersion"] = json!(u32::MAX);
    assert_eq!(world.call("map/part-transfer/run", args.clone()).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.parts(TARGET), before);
    assert!(!path.exists());

    let host = std::sync::Arc::downgrade(&world.host);
    let id = world.id;
    let object = serde_json::from_value(args["parts"][0].clone()).unwrap();
    world
        .host
        .read_project(id, |project| {
            project.parts.get::<ProjectFiles>()?.before_write(move |_| {
                host.upgrade().unwrap().edit_project(id, |project| {
                    let change =
                        NewValue { object, path: "ModelName".parse()?, value: Field::String("m000501".to_owned()) };
                    ed_map::actions::set_fields(project, vec![change])?.unwrap().run(project)?;
                    Ok(())
                })?;
                if fail_port {
                    return Err(AppError::refused("Map piece write failed"));
                }
                Ok(())
            });
            Ok(())
        })
        .unwrap();
    args["plan"] = plan;
    assert_eq!(world.call("map/part-transfer/run", args).unwrap_err().code, ErrorCode::Conflict);
    assert!(world.parts(SOURCE).values().any(|model| model == "m000501"));
    assert!(tree_missing(&world));
    assert_eq!(world.parts(TARGET), before);
    assert!(!path.exists());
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
    run["plan"] = plan.clone();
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
fn the_destination_picker_respects_ds2_piece_restrictions_even_when_maps_share_a_folder() {
    let source = "m10_02_00_00";
    let target = "m10_02_01_00";
    for game in [ProjectType::DS2, ProjectType::DS2S, ProjectType::DS3] {
        let ds2 = game != ProjectType::DS3;
        let mut files = if ds2 { files_of("ds2") } else { Vec::new() };
        for name in [source, target] {
            let mut map = MapFile::new(game).unwrap();
            if name == source {
                for (kind, part, model) in [("MapPiece", "wall", "m0001"), ("Object", "box", "o000100")] {
                    add(map.parts_mut(), kind, part, vec![("ModelName", Field::String(model.to_owned()))]);
                }
                map.rebuild_models(name);
            }
            if ds2 {
                files.push((format!("map/{name}/{name}.msb"), map.to_bytes().unwrap()));
            } else {
                files.push(msb(name, &map));
            }
        }
        let world = World::with(game, &files, &[], register);
        if ds2 {
            world
                .host
                .edit_project(world.id, |p| {
                    p.parts.insert(ed_param::bank::ParamBanks::default());
                    Ok(())
                })
                .unwrap();
        }
        world.ask("map/load-all", json!({ "view": 0, "maps": [source, target], "preferred": null }));
        let find = || world.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
        while let Some(task) = find() {
            world.host.shared.tasks().wait(task.id).unwrap();
        }
        let doc = world.doc(source);
        let page = |scan| {
            world.ask(
                "map/transfer/parts",
                json!({
                    "view": 0, "source": doc, "filter": "", "start": 0, "count": 20, "for_texture_scan": scan
                }),
            )
        };
        let objects = page(true)["matching"].clone();
        let ids: Vec<u32> = serde_json::from_value(objects.clone()).unwrap();
        assert_eq!(ids.len(), 2);
        world
            .host
            .edit_project(world.id, |project| ed_map::session::select(project, 0, &ids, list::SelectMode::Replace))
            .unwrap();
        let parts = page(false);
        let expected = if ds2 { 1 } else { 2 };
        assert_eq!(parts["rows"].as_array().unwrap().len(), expected, "{game:?}");
        assert_eq!(parts["matching"], parts["selected"]);
        if ds2 {
            assert_eq!(parts["rows"][0]["name"], "box");
            let scan = page(true);
            assert_eq!(scan["selected"], objects);
            let found = world.ask(
                "map/transfer/scan",
                json!({
                    "view": 0, "target": source, "origin": { "Map": { "doc": doc, "objects": scan["selected_pieces"] } }
                }),
            );
            assert_eq!(found["model_count"], 1, "{found}");
        }
        // Even a direct request for both IDs must not clone an unsupported piece.
        let maps = parts["maps"].as_array().unwrap();
        let find = |name: &str| maps.iter().find(|m| m["name"] == name).unwrap();
        let plan = world.ask(
            "map/transfer/preview",
            json!({
                "view": 0, "source": doc, "source_version": find(source)["version"],
                "target": find(target)["id"], "target_version": find(target)["version"], "objects": objects
            }),
        );
        assert_eq!(plan["transferable"], expected, "{plan}");
        assert_eq!(plan["models"], json!([]));
        let report = world.ask("map/transfer/duplicate", plan);
        assert_eq!(report["parts"].as_array().unwrap().len(), expected, "{report}");
        let copied = world.parts(target);
        assert!(copied.values().any(|name| name == "o000100"));
        assert_eq!(copied.values().any(|name| name == "m0001"), !ds2);
    }
}

#[test]
fn a_ds2_map_header_cannot_be_ported_as_a_single_piece() {
    use ed_maptools::asset_transfer::{names, write, NewPiece, Plan};
    use sb_project::project_model::ProjectModel;
    use sb_settings::Localization;

    let source = "m10_02_00_00";
    let target = "m10_04_00_00";
    let stem = "m10_02_00_00_000500";
    let dest = "/model/map/m10_04_00_00_123456.mapbhd";
    for game in [ProjectType::DS2, ProjectType::DS2S] {
        let world = World::with(game, &files_of("ds2"), &[], register);
        let args = json!({ "folder": source, "piece": stem, "map": target, "number": "123456", "textures": { "kind": "None" } });
        for command in ["map/piece-port/plan", "map/piece-port/scan", "map/piece-port/run"] {
            assert_eq!(world.call(command, args.clone()).unwrap_err().code, ErrorCode::Refused, "{game:?} {command}");
        }

        // A caller can also supply a plan or a prepared file from a different project.
        let plan = Plan {
            source_folder: source.to_owned(),
            source_stem: stem.to_owned(),
            source: VfsPath::new("/model/map/m10_02_00_00.mapbhd").unwrap(),
            name: names::split(ProjectType::DS3, stem).unwrap(),
            target_folder: target.to_owned(),
            number: "123456".to_owned(),
        };
        world
            .host
            .read_project(world.id, |p| {
                assert!(plan.clone().prepare(p.parts.get::<ProjectModel>()?, &p.shared.get::<Localization>()).is_err());
                Ok(())
            })
            .unwrap();
        let piece = NewPiece {
            plan,
            path: VfsPath::new(dest).unwrap(),
            stem: "m10_04_00_00_123456".into(),
            model_name: "m123456".into(),
        };
        let cx = TaskContext::detached(&world.host, Some(world.id));
        assert_eq!(write(&cx, &[piece]).unwrap_err().code, ErrorCode::Unsupported);
        assert!(!world.folder.join("project").join(&dest[1..]).exists());
    }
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
