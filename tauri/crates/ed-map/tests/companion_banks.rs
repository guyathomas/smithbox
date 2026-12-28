//! `tests/fixtures/companion_banks` is made by `parity-app/Generators/MapCompanionBanks.cs`.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use common::World;
use ed_map::companion_banks::*;
use ed_map::session::*;
use ed_param::bank::ParamBanks;
use sb_containers::binder::FileFlags;
use sb_containers::{dcx, BinderFile, Bnd3, Bnd4, Bxf4, DcxType, ReadOptions};
use sb_contract::*;
use sb_edit::Edit;
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::wall::CellType;
use sb_maps::read::MapFile;
use sb_nav::{Nvc, Nvm};
use sb_navmesh::nav_model::{NavigationMap, NvcFile};
use sb_project::project_model::ProjectModel;
use serde::Deserialize;

const MAP: &str = "m10_00_00_00";
const OTHER: &str = "m10_01_00_00";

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

fn game(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| format!("{game:?}") == name).unwrap()
}

fn msb_path(game: ProjectType, map: &str) -> String {
    match game {
        ProjectType::DES | ProjectType::DS2 | ProjectType::DS2S => format!("map/{map}/{map}.msb"),
        ProjectType::DS1 | ProjectType::DS1R => format!("map/MapStudio/{map}.msb"),
        _ => format!("map/mapstudio/{map}.msb.dcx"),
    }
}

struct Open {
    world: World,
    map: DocId,
}

impl Open {
    fn new(game: ProjectType, files: &[(String, Vec<u8>)]) -> Self {
        let made = MapFile::new(game).unwrap();
        Self::with(game, files, &[(MAP, &made), (OTHER, &made)])
    }

    /// Opens the first of the maps.
    fn with(game: ProjectType, files: &[(String, Vec<u8>)], maps: &[(&str, &MapFile)]) -> Self {
        let mut files = files.to_vec();
        for (map, made) in maps {
            let path = msb_path(game, map);
            let data = made.to_bytes().unwrap();
            let packed = match path.ends_with(".dcx") {
                true => dcx::compress(
                    &dcx::unwrap_dcx(&data, &ReadOptions::default()).unwrap().0,
                    DcxType::DcxDflt10000_44_9,
                )
                .unwrap(),
                false => data,
            };
            files.push((path, packed));
        }
        let world = World::new(game, &files, &[]);
        // Maps of Dark Souls II are only loaded when there are params
        world.host.edit_project(world.id, |project| Ok(project.parts.insert(ParamBanks::default()))).unwrap();
        let map = load(&world, maps[0].0);
        Self { world, map }
    }

    fn of(case: &Case) -> Self {
        let files = case
            .files
            .iter()
            .map(|(path, data)| (path.trim_start_matches('/').to_owned(), BASE64_STANDARD.decode(data).unwrap()));
        Self::new(game(&case.game), &files.collect::<Vec<_>>())
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.world.host.edit_project(self.world.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.world.host.read_project(self.world.id, |project| Ok(read(project))).unwrap()
    }

    fn files<R>(&self, read: impl FnOnce(&CompanionFiles) -> R) -> R {
        self.read(|project| read(project.parts.get::<CompanionFiles>().unwrap()))
    }

    /// The nodes of files with their objects.
    fn nodes(&self) -> Vec<u32> {
        self.read(|project| {
            let map = project.parts.get::<MapSession>().unwrap().map(self.map).unwrap();
            map.files().iter().filter_map(|file| file.node).collect()
        })
    }

    fn children(&self, id: u32) -> Vec<u32> {
        self.read(|project| project.parts.get::<MapSession>().unwrap().entity(id).unwrap().children().to_vec())
    }

    fn find(&self, node: &str, path: &str) -> u32 {
        let node = self.nodes()[node.parse::<usize>().unwrap()];
        path.split('/').fold(node, |id, index| self.children(id)[index.parse::<usize>().unwrap()])
    }

    fn list(&self) -> Vec<String> {
        let nodes = self.nodes();
        self.read(|project| {
            let map = project.parts.get::<MapSession>().unwrap().map(self.map).unwrap();
            let child = |id: &u32| {
                let child = map.entity(*id).unwrap();
                match child.children().len() {
                    0 => format!("{:?}", child.kind()),
                    count => format!("{:?}({count})", child.kind()),
                }
            };
            let line = |id: &u32| {
                let children: Vec<_> = map.entity(*id).unwrap().children().iter().map(child).collect();
                format!("{}: {}", map.name_of(*id), children.join(" "))
            };
            nodes.iter().map(line).collect()
        })
    }

    fn save(&self) {
        let cx = TaskContext::detached(&self.world.host, Some(self.world.id));
        let report = save_maps(&cx, None).unwrap();
        assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
    }

    /// Changes one of the files that are held whole.
    fn change(&self, kind: FileKind, change: impl FnOnce(&mut Companion)) {
        self.edit(|project| {
            let store = project.parts.get::<CompanionFiles>()?;
            let (doc, content) = store.find(self.map, kind).map(|(doc, content)| (doc, content.clone())).unwrap();
            let mut content = content;
            change(&mut content);
            let step = replace_companions(project, self.map, vec![(doc, content)], Description::new("Edit"))?;
            step.unwrap().run(project)
        });
    }

    /// Makes a save write every file but the map's MSB. The objects are changed without actions here.
    fn touch(&self) {
        self.edit(|project| {
            let files = project.parts.get::<MapSession>()?.map(self.map)?.files();
            let docs: Vec<_> = files.iter().filter(|file| file.kind != FileKind::MSB).map(|file| file.doc).collect();
            docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
            Ok(())
        });
    }

    fn undo(&self) {
        assert!(self.edit(|project| project.undo(history(0))).is_some());
    }

    fn redo(&self) {
        assert!(self.edit(|project| project.redo(history(0))).is_some());
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project| project.documents().unsaved(EDITOR).map(|(_, key)| key.name().to_owned()).collect())
    }

    /// Does a command of the generator.
    fn run(&self, command: &str) {
        let words: Vec<_> = command.split(' ').collect();
        let three = |words: &[&str]| {
            let numbers: Vec<f32> = words.iter().map(|word| word.parse().unwrap()).collect();
            Vector3::new(numbers[0], numbers[1], numbers[2])
        };
        match words[0] {
            "set" => {
                let id = self.find(words[1], words[2]);
                self.edit(|project| {
                    let mut edit = project.parts.get_mut::<MapSession>()?.edit(self.map)?;
                    let path = words[3].parse()?;
                    let value = match edit.map().value(id, words[3])? {
                        sb_fields::Value::Vector3(_) => sb_fields::Value::Vector3(three(&words[4..])),
                        sb_fields::Value::I32(_) => sb_fields::Value::I32(words[4].parse().unwrap()),
                        _ => sb_fields::Value::String(words[4..].join(" ")),
                    };
                    edit.set(id, &path, value)
                });
            }
            "remove" => {
                let id = self.find(words[1], words[2]);
                self.edit(|project| {
                    let map = project.parts.get::<MapSession>()?.map(self.map)?;
                    let ids = [vec![id], map.below(id)].concat();
                    let mut ids = ids;
                    ids.dedup();
                    project.parts.get_mut::<MapSession>()?.edit(self.map)?.remove(&ids)
                });
            }
            "copy" => {
                let parent = self.nodes()[words[1].parse::<usize>().unwrap()];
                let source = self.find(words.get(3).unwrap_or(&words[1]), words[2]);
                self.edit(|project| {
                    let map = project.parts.get::<MapSession>()?.map(self.map)?;
                    let (from, child_index) = (map.entity(source)?, map.entity(parent)?.children().len());
                    let (kind, data, index) = (from.kind(), from.data().clone(), map.objects().len());
                    let id = project.new_id();
                    let placed = Placed { id, index, parent, child_index, kind, data };
                    project.parts.get_mut::<MapSession>()?.edit(self.map)?.insert(vec![placed])
                });
            }
            "wall" => self.change(FileKind::Wall, |file| {
                let Companion::Walls(walls) = file else { panic!() };
                let key = words[2].parse().unwrap();
                let kind = match words[3] {
                    "Wall" => Some(CellType::Wall),
                    "None" => Some(CellType::None),
                    _ => None,
                };
                walls.set_triangle(words[1], key, kind.map(|kind| WallMarks::triangle(words[1], key, kind)));
            }),
            "nojump" => self.change(FileKind::Wall, |file| {
                let Companion::Walls(walls) = file else { panic!() };
                walls.set_no_jump(words[1], words[2].parse().unwrap(), words[3] == "+");
            }),
            "remap" => self.change(FileKind::Wall, |file| {
                let Companion::Walls(walls) = file else { panic!() };
                let key = |pair: &str| {
                    let (old, new) = pair.split_once(':').unwrap();
                    (old.parse().unwrap(), new.parse().unwrap())
                };
                let keys: HashMap<u32, u32> = words[2].split(',').map(key).collect();
                walls.set_marks(words[1], walls.marks(words[1]).remapped(&keys));
            }),
            "edge" => self.change(FileKind::Edge, |file| {
                let Companion::Edges(edges) = file else { panic!() };
                let like = if words[2] == "copy" { words[3] } else { words[1] };
                let mut edge = edges.find(MAP, like).unwrap().clone();
                if words[2] == "pop" {
                    Arc::make_mut(&mut edge).edges.pop();
                }
                edges.set(MAP, words[1], (words[2] != "none").then_some(edge));
            }),
            "regions" => self.change(FileKind::MFR, |file| {
                let Companion::Regions(Some(regions)) = file else { panic!() };
                let regions = Arc::make_mut(regions);
                match words[1] {
                    "pop" => drop(regions.entries.pop()),
                    "copy" => regions.entries.push(regions.entries[words[2].parse::<usize>().unwrap()].clone()),
                    _ => regions.entries[words[2].parse::<usize>().unwrap()].center = three(&words[3..]),
                }
            }),
            "nvm" => self.change(FileKind::Navmesh, |file| {
                let Companion::Nvm(files) = file else { panic!() };
                let like = if words[2] == "copy" { words[3] } else { words[1] };
                let mut nvm = Nvm::clone(files.find(like).unwrap());
                if words[2] == "pop" {
                    nvm.entities.clear();
                    nvm.vertices[0] += Vector3::ONE;
                }
                files.files.retain(|(name, _)| name != words[1] || words[2] == "pop");
                match (words[2], files.files.iter_mut().find(|(name, _)| name == words[1])) {
                    ("none", _) => {}
                    (_, Some((_, file))) => *file = Arc::new(nvm),
                    _ => files.files.push((words[1].to_owned(), Arc::new(nvm))),
                }
            }),
            "mcp" => self.change(FileKind::Navmesh, |file| {
                let Companion::Nvm(NvmFiles { mcp: Some(mcp), .. }) = file else { panic!() };
                let room = &mut Arc::make_mut(mcp).rooms[0];
                room.bounding_box_min -= Vector3::ONE;
            }),
            "mcg" => self.change(FileKind::Navmesh, |file| {
                let Companion::Nvm(NvmFiles { mcg: Some(mcg), .. }) = file else { panic!() };
                let node = &mut Arc::make_mut(mcg).nodes[0];
                node.position += Vector3::ONE;
            }),
            "ngp" => self.change(FileKind::Navmesh, |file| {
                let Companion::Ngp(ngp) = file else { panic!() };
                Arc::make_mut(ngp).meshes[words[2].parse::<usize>().unwrap()].vertices[0] = three(&words[3..]);
            }),
            _ => panic!("{command}"),
        }
    }

    /// What the project has on the disk, apart from its maps.
    fn saved(&self) -> Vec<String> {
        let root = self.world.folder.join("project");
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
            let line =
                |file: &BinderFile| format!("  {}", describe(file.name.as_deref().unwrap(), file.id, &file.bytes));
            lines.extend(files.iter().map(line));
        }
        lines
    }
}

fn load(world: &World, name: &str) -> DocId {
    let options = LoadOptions { select: false, at_once: true };
    world.host.edit_project(world.id, |project| load_map(project, 0, name, options)).unwrap();
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
    let find = |project: &Project| Ok(project.parts.get::<MapSession>()?.find(name).unwrap().id());
    world.host.read_project(world.id, find).unwrap()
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

/// Case and underscores in the names of compressions aren't the same in C#.
fn plain(lines: &[String]) -> Vec<String> {
    lines.iter().map(|line| line.replace('_', "").to_ascii_lowercase()).collect()
}

#[test]
fn files_are_shown_edited_and_saved_like_csharp() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/companion_banks");
    let mut failed = Vec::new();
    for file in below(&folder) {
        let case: Case = serde_json::from_slice(&fs::read(folder.join(&file)).unwrap()).unwrap();
        let open = Open::of(&case);
        for (index, step) in case.steps.iter().enumerate() {
            let state = match step.command.as_str() {
                "list" => open.list(),
                "save" => {
                    open.touch();
                    open.save();
                    open.saved()
                }
                command => {
                    open.run(command);
                    continue;
                }
            };
            if plain(&state) != plain(&step.state) {
                failed.push(format!("{file} {index}: {}\n{state:#?}\n{:#?}", step.command, step.state));
                break;
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-map/companion-banks", ed_map::companion_banks::register);
}

/// A file of the tests of another crate.
fn sample(path: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)).unwrap()
}

fn packed(data: &[u8]) -> Vec<u8> {
    dcx::compress(data, DcxType::DcxDflt10000_44_9).unwrap()
}

fn regions_file() -> (String, Vec<u8>) {
    let regions = sample("sb-mapfiles/tests/fixtures/mfr/depth_6.bin");
    (format!("map/m10/{MAP}/{MAP}.mfr.dcx"), packed(&regions))
}

#[test]
fn edits_are_steps_and_only_edited_files_are_written() {
    let (path, data) = regions_file();
    let wall = (format!("map/m10/{MAP}/{MAP}.mpw.dcx"), packed(&sample("sb-mapfiles/tests/fixtures/mpw/full.bin")));
    let open = Open::new(ProjectType::ER, &[(path.clone(), data.clone()), wall.clone()]);
    let on_disk = |path: &str| fs::read(open.world.folder.join("project").join(path)).unwrap();
    let count = || open.files(|files| files.regions(open.map).unwrap().entries.len());
    let before = count();

    // What changes nothing isn't a step
    let same = open.edit(|project| {
        let (doc, content) = project.parts.get::<CompanionFiles>()?.find(open.map, FileKind::MFR).unwrap();
        let contents = vec![(doc, content.clone())];
        Ok(replace_companions(project, open.map, contents, Description::new("Edit"))?.is_none())
    });
    assert!(same && open.unsaved().is_empty());

    open.run("regions pop");
    assert_eq!((count(), open.unsaved().len()), (before - 1, 1));
    open.undo();
    assert_eq!((count(), open.unsaved().len()), (before, 0));
    open.redo();
    assert_eq!(count(), before - 1);
    open.save();
    assert!(open.unsaved().is_empty());
    assert_ne!(on_disk(&path), data);
    assert_eq!(on_disk(&wall.0), wall.1);

    // Undone after a save, it is written again
    open.undo();
    assert_eq!(open.unsaved().len(), 1);
    open.save();
    // The cells that the regions are in are made anew
    let centers = |data: &[u8]| {
        let regions = sb_mapfiles::Mfr::from_bytes(&dcx::decompress(data).unwrap().0).unwrap();
        regions.entries.iter().map(|entry| entry.center).collect::<Vec<_>>()
    };
    assert_eq!(centers(&on_disk(&path)), centers(&data));
}

#[test]
fn a_file_can_be_taken_away() {
    let (path, data) = regions_file();
    let open = Open::new(ProjectType::ER, &[(path.clone(), data)]);
    let file = open.world.folder.join("project").join(&path);
    open.change(FileKind::MFR, |content| *content = Companion::Regions(None));
    assert!(open.files(|files| files.regions(open.map).is_none()));
    open.save();
    assert!(!file.exists());
    // New files get Oodle's compression, which isn't there in every test
    open.undo();
    assert_eq!(open.unsaved().len(), 1);
    assert!(open.files(|files| files.regions(open.map).is_some()));

    let refused = open.world.host.edit_project(open.world.id, |project| {
        let doc = project.parts.get::<CompanionFiles>()?.find(open.map, FileKind::MFR).unwrap().0;
        let walls = Companion::Walls(WallFiles::default());
        replace_companions(project, open.map, vec![(doc, walls)], Description::new("Edit")).map(|step| step.is_some())
    });
    assert_eq!(refused.unwrap_err().code, ErrorCode::Invalid);
}

fn navigation_files(map: &str) -> Vec<(String, Vec<u8>)> {
    let folder = format!("map/m10/{map}/{map}");
    let read = |end: &str| sample(&format!("sb-navmesh/tests/fixtures/maps/er/map/m10/{OTHER}/{OTHER}.{end}"));
    let nvc = packed(&sample("sb-nav/tests/fixtures/nvc/1.bin"));
    let mut files: Vec<_> =
        ["nva.dcx", "nvmhktbnd.dcx"].into_iter().map(|end| (format!("{folder}.{end}"), read(end))).collect();
    files.push((format!("map/nvc/{MAP}-{OTHER}.nvc.dcx"), nvc));
    files
}

fn navigation(open: &Open, map: DocId) -> NavigationMap {
    let cx = TaskContext::detached(&open.world.host, Some(open.world.id));
    navigation_map(&cx, map, None).unwrap().unwrap()
}

#[test]
fn two_maps_have_one_connecting_file() {
    let open = Open::new(ProjectType::ER, &navigation_files(OTHER));
    let other = load(&open.world, OTHER);
    let name = format!("{MAP}-{OTHER}");
    let uid = |map| open.files(|files| files.nvcs(map).into_iter().map(|(name, nvc)| (name, nvc.map_uid)).collect());
    let was: Vec<(String, u32)> = uid(open.map);
    assert_eq!(was.len(), 1);
    assert_eq!(was[0].0, name);

    let edit = |uid| {
        let mut edited = navigation(&open, other);
        edited.nvcs[0].nvc.map_uid = uid;
        assert!(open.edit(|project| replace_navigation(project, other, &edited, Description::new("Edit"))).is_some());
    };
    edit(77);
    assert_eq!((uid(open.map), uid(other)), (vec![(name.clone(), 77)], vec![(name.clone(), 77)]));
    open.save();
    let path = open.world.folder.join(format!("project/map/nvc/{name}.nvc.dcx"));
    let read = || Nvc::from_bytes(&dcx::decompress(&fs::read(&path).unwrap()).unwrap().0).unwrap();
    assert_eq!(read().map_uid, 77);
    assert!(open.unsaved().is_empty());

    open.undo();
    assert_eq!((uid(open.map), uid(other)), (was.clone(), was));
    open.save();
    assert_ne!(read().map_uid, 77);
}

#[test]
fn edits_that_are_given_up_go_from_both_maps() {
    let open = Open::new(ProjectType::ER, &[navigation_files(OTHER), navigation_files(MAP)].concat());
    let uid = |map| open.files(|files| files.nvcs(map)[0].1.map_uid);
    let was = uid(open.map);
    let mut edited = navigation(&open, open.map);
    edited.nvcs[0].nvc.map_uid = 77;
    open.edit(|project| replace_navigation(project, open.map, &edited, Description::new("Edit")));
    // It gets the file as it is now
    let other = load(&open.world, OTHER);
    assert_eq!(uid(other), 77);
    let cx = TaskContext::detached(&open.world.host, Some(open.world.id));
    let done = unload_maps(&cx, &[MAP.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
    assert_eq!(done, Unloaded::Done);
    assert_eq!(uid(other), was);
}

#[test]
fn an_edited_navigation_is_one_step() {
    let empty = MapFile::new(ProjectType::ER).unwrap();
    let open = Open::with(ProjectType::ER, &navigation_files(OTHER), &[(OTHER, &empty), (MAP, &empty)]);
    let state = || {
        let map = navigation(&open, open.map);
        let nvcs: Vec<_> = map.nvcs.iter().map(|file| (file.name.clone(), file.nvc.clone())).collect();
        (map.nva, map.files.keys().cloned().collect::<Vec<_>>(), nvcs)
    };
    let objects = || {
        let map = |project: &Project| {
            let map = project.parts.get::<MapSession>().unwrap().map(open.map).unwrap();
            let node = map.files().iter().find(|file| file.kind == FileKind::NVA).unwrap().node.unwrap();
            map.entity(node).unwrap().children().to_vec()
        };
        open.read(map)
    };
    let (before, objects_before) = (state(), objects());
    let map = navigation(&open, open.map);
    assert!(open.edit(|project| replace_navigation(project, open.map, &map, Description::new("Edit"))).is_none());

    // Fewer entries and files
    let mut fewer = navigation(&open, open.map);
    fewer.nva.navmeshes.as_mut().unwrap().entries.pop();
    fewer.files.shift_remove_index(0);
    fewer.nvcs.clear();
    assert!(open.edit(|project| replace_navigation(project, open.map, &fewer, Description::new("Edit"))).is_some());
    let (after, objects_after) = (state(), objects());
    assert_eq!(objects_after.len(), objects_before.len() - 1);
    assert!(objects_after.iter().all(|id| objects_before.contains(id)));
    assert_eq!((after.1.len(), after.2.len()), (before.1.len() - 1, 0));

    // More of them
    let mut more = navigation(&open, open.map);
    let entries = &mut more.nva.navmeshes.as_mut().unwrap().entries;
    entries.extend(entries.clone());
    for name in [format!("{OTHER}-{MAP}"), before.2[0].0.clone()] {
        more.nvcs.push(NvcFile { name, nvc: before.2[0].1.clone() });
    }
    assert!(open.edit(|project| replace_navigation(project, open.map, &more, Description::new("Edit"))).is_some());
    let (last, objects_last) = (state(), objects());
    let own =
        |state: &(sb_nav::Nva, Vec<String>, Vec<(String, Nvc)>)| state.0.navmeshes.as_ref().unwrap().entries.len();
    assert_eq!(objects_last.len(), objects_after.len() + own(&after));
    assert_eq!((own(&last), last.2.len()), (own(&after) * 2, 2));

    for _ in 0..2 {
        open.undo();
        assert!(state() == after);
        assert_eq!(objects(), objects_after);
        open.undo();
        assert!(state() == before);
        assert_eq!(objects(), objects_before);
        assert!(open.unsaved().is_empty());
        open.redo();
        assert!(state() == after);
        assert_eq!(objects(), objects_after);
        open.redo();
        assert!(state() == last);
        assert_eq!(objects(), objects_last);
    }

    open.save();
    let nvc = |name: String| open.world.folder.join(format!("project/map/nvc/{name}.nvc.dcx")).exists();
    assert_eq!((nvc(format!("{MAP}-{OTHER}")), nvc(format!("{OTHER}-{MAP}"))), (true, true));
    let saved = open.world.folder.join(format!("project/map/m10/{OTHER}/{OTHER}.nva.dcx"));
    assert!(sb_nav::Nva::from_bytes(&dcx::decompress(&fs::read(saved).unwrap()).unwrap().0).unwrap() == last.0);
}

/// A nav mesh of a map in an older game.
fn navmesh_part<T: sb_msb::Entry>(name: &str) -> T {
    let kind = T::KINDS.iter().position(|kind| kind.name == "Navmesh").unwrap();
    let mut part = T::new_of(kind);
    part.set_name(name.into());
    for (field, value) in [("ModelName", name.into()), ("Position", Vector3::new(1.0, 2.0, 3.0).into())] {
        sb_fields::set(&mut part, field, value).unwrap();
    }
    part
}

#[test]
fn older_nav_meshes_have_the_parts_of_the_map() {
    let sample = |path: &str| sample(&format!("sb-nav/tests/fixtures/{path}.bin"));
    let folder = format!("map/{MAP}/{MAP}");
    let nvm = BinderFile::new(FileFlags::FLAG1, 3, Some("n0000B0A10.nvm".into()), sample("nvm/le"));
    let binder = Bnd3 { files: vec![nvm], ..Bnd3::default() }.to_bytes().unwrap();
    let mut ds1 = sb_msb::ds1::MapFile::default();
    ds1.models.entries.push(navmesh_model("n0000B0"));
    ds1.parts.entries.push(navmesh_part("n0000B0"));
    let nvm = [
        (format!("{folder}.nvmbnd"), binder),
        (format!("{folder}.mcp"), sample("mcp/le")),
        (format!("{folder}.mcg"), sample("mcg/le")),
    ];
    let mut ds2 = sb_msb::ds2::MapFile::default();
    ds2.models.entries.push(navmesh_model("n0000"));
    ds2.parts.entries.push(navmesh_part("n0000"));
    let ngp = [(format!("{folder}.ngp"), sample("ngp/Scholar_le"))];

    let with_game = |files: &[(String, Vec<u8>)], game, map: &MapFile| {
        let mut files = files.to_vec();
        files.push((msb_path(game, MAP), map.to_bytes().unwrap()));
        let vanilla: Vec<_> = files.iter().map(|(path, data)| (format!("../game/{path}"), data.clone())).collect();
        files.pop();
        files.extend(vanilla);
        Open::with(game, &files, &[(MAP, map)])
    };
    let open = with_game(&nvm, ProjectType::DS1, &MapFile::DS1(ds1));
    open.read(|project| {
        let map = nvm_map(project, open.map).unwrap().unwrap();
        assert_eq!((map.rooms.len(), map.files.len()), (1, 1));
        let room = format!("{:?}", map.rooms[0]);
        assert!(room.contains("n0000B0"), "{room}");
        assert!(map.mcp.is_some() && map.mcg.is_some());
        let model = project.parts.get::<ProjectModel>().unwrap();
        let info = sb_maps::read::find_map(model, MAP).unwrap();
        let vanilla = vanilla_nvm_map(model, &project.shared.get(), &info).unwrap().unwrap();
        assert_eq!(format!("{:?}", vanilla.rooms), format!("{:?}", map.rooms));
        assert!(vanilla.files[0].nvm == map.files[0].nvm && vanilla.mcp == map.mcp && vanilla.mcg == map.mcg);
        assert!(ngp_map(project, open.map).unwrap().is_none());
    });
    let open = with_game(&ngp, ProjectType::DS2S, &MapFile::DS2(ds2));
    open.read(|project| {
        let map = ngp_map(project, open.map).unwrap().unwrap();
        assert_eq!(map.label(0), "n0000");
        let model = project.parts.get::<ProjectModel>().unwrap();
        let info = sb_maps::read::find_map(model, MAP).unwrap();
        let vanilla = vanilla_ngp_map(model, &project.shared.get(), &info).unwrap().unwrap();
        assert!(vanilla.ngp == map.ngp && vanilla.world == map.world);
        assert_eq!(vanilla.label(0), "n0000");
        assert!(nvm_map(project, open.map).unwrap().is_none());
    });
}

fn navmesh_model<T: sb_msb::Entry>(name: &str) -> T {
    let mut model = T::new_of(T::KINDS.iter().position(|kind| kind.name == "Navmesh").unwrap());
    model.set_name(name.into());
    model
}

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
    let file =
        ("asset/aep/mapstudio/aep100_001_000.msb.dcx".to_owned(), packed(&unpacked_map(&MapFile::DB_NT(prefab))));
    let world = World::new(ProjectType::DB_NT, &[file], &[]);
    let members = |asset: &str| {
        let read =
            |project: &Project| prefab_members(project.parts.get::<ProjectModel>()?, &project.shared.get(), asset);
        world.host.read_project(world.id, read).unwrap()
    };
    let found = members("AEP100_001");
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), found[0].model.as_str()), ("AEG001_001_9000", "AEG001_001"));
    let place = found[0].place;
    assert_eq!((place.m11, place.m41, place.m42, place.m43), (2.0, 1.0, 2.0, 3.0));
    assert!(members("AEP999_001").is_empty() && members("AEG100_001").is_empty());
    assert!(is_prefab_model("aep1") && !is_prefab_model("ae"));
}

fn unpacked_map(map: &MapFile) -> Vec<u8> {
    dcx::unwrap_dcx(&map.to_bytes().unwrap(), &ReadOptions::default()).unwrap().0.into_owned()
}

#[test]
fn marks_follow_triangles_that_get_other_keys() {
    let mut walls = WallFiles::default();
    for key in [1, 2, 3] {
        walls.set_triangle("h000100", key, Some(WallMarks::triangle("h000100", key, CellType::Wall)));
        walls.set_no_jump("h000100", key, true);
    }
    // The first two swap places, and the last one is gone. Two that become one are marked once
    let marks = walls.marks("H000100").remapped(&HashMap::from([(1, 9), (2, 4)]));
    assert_eq!(marks.triangles.iter().map(|triangle| triangle.shape_key).collect::<Vec<_>>(), [4, 9]);
    assert_eq!(marks.no_jump, [4, 9]);
    assert_eq!(walls.marks("h000100").remapped(&HashMap::from([(1, 5), (3, 5)])).no_jump, [5]);
    // A file that has no marks any more stays, empty
    walls.set_marks("h000100", WallMarks::default());
    assert!(walls.wall("h000100").unwrap().triangles.is_empty());
    assert!(walls.no_jump_wall("h000100").unwrap().shape_keys.is_empty());
}
