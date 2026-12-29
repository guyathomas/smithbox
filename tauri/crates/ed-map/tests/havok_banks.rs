//! `tests/fixtures/havok_banks` is made by `parity-app/Generators/MapHavokBanks.cs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_map::check_search::check_maps;
use ed_map::havok_banks::*;
use ed_map::session::*;
use ed_param::bank::ParamBanks;
use sb_containers::{dcx, Binder, BinderFile, Bnd4, Bxf3, Bxf4, DcxType, ReadOptions};
use sb_contract::*;
use sb_edit::Edit;
use sb_fields::{ObjectValue, Value};
use sb_havok::value::Record;
use sb_havok::HavokDocument;
use sb_io::SoulsFile;
use sb_maps::read::MapFile;
use sb_nav::Nva;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::json;

#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;

const GAMES: [&str; 11] = ["des", "ds1", "ds1r", "ds2", "bb", "ds3", "sdt", "er", "nr", "ac6", "db_nt"];
const MAP: &str = "m10_00_00_00";

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/havok-banks", ed_map::havok_banks::register);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    tracks_edits: bool,
    files: BTreeMap<String, String>,
    collision: Vec<Step>,
    navmeshes: Option<Vec<Step>>,
}

impl Case {
    /// Names of nav meshes as the games have them. On Linux, C# can't split those.
    fn use_backslashes(&mut self) {
        let Some(data) = self.files.iter_mut().find(|(path, _)| path.contains(".nvmhktbnd")).map(|(_, data)| data)
        else {
            return;
        };
        let (packed, compression) = dcx::decompress(&BASE64_STANDARD.decode(&*data).unwrap()).unwrap();
        let mut binder = Bnd4::from_bytes(&packed).unwrap();
        binder.files.iter_mut().for_each(|file| file.name = file.name.as_ref().map(|name| name.replace('/', "\\")));
        *data = BASE64_STANDARD.encode(dcx::compress(&binder.to_bytes().unwrap(), compression).unwrap());
    }

    fn files(&self) -> Vec<(String, Vec<u8>)> {
        self.files.iter().map(|(path, data)| (in_project(path), BASE64_STANDARD.decode(data).unwrap())).collect()
    }
}

/// The binder with nav meshes is only found in the list of files that the game has, or in the project.
fn in_project(path: &str) -> String {
    match path.contains(".nvmhktbnd") {
        true => path.replacen("game", "project", 1),
        false => path.to_owned(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    command: String,
    state: Vec<String>,
}

fn case(name: &str) -> Case {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/havok_banks/{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn game(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| format!("{game:?}") == name).unwrap()
}

/// In the project, as not every game is known to have the map.
fn map_path(game: ProjectType) -> String {
    match game {
        ProjectType::DES | ProjectType::DS2 => format!("project/map/{MAP}/{MAP}.msb"),
        ProjectType::DS1 | ProjectType::DS1R => format!("project/map/MapStudio/{MAP}.msb"),
        _ => format!("project/map/mapstudio/{MAP}.msb.dcx"),
    }
}

fn hash(data: &[u8]) -> String {
    format!("{:08x}", data.iter().fold(2_166_136_261_u32, |hash, b| (hash ^ u32::from(*b)).wrapping_mul(16_777_619)))
}

fn describe(file: &BinderFile) -> String {
    let unpacked = dcx::decompress(&file.bytes);
    let (data, compression) = unpacked.unwrap_or_else(|_| (file.bytes.clone(), DcxType::None));
    let (name, flags) = (file.name.as_deref().unwrap_or_default(), file.flags.bits());
    format!("{name}|{}|{flags}|{compression:?}|{}", file.id, hash(&data))
}

/// Case and underscores in the names of compressions aren't the same in C#.
fn plain(line: &str) -> String {
    line.replace('_', "").to_ascii_lowercase()
}

fn assert_lines(actual: &[String], expected: &[String], context: &str) {
    let plain = |lines: &[String]| lines.iter().map(|line| plain(line)).collect::<Vec<_>>();
    assert_eq!(plain(actual), plain(expected), "{context}");
}

/// A project with one map open.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    map: DocId,
    edits: u32,
}

impl World {
    fn new(game: ProjectType, files: &[(String, Vec<u8>)], settings: impl FnOnce(&mut Settings)) -> Self {
        let msb = MapFile::new(game).unwrap();
        Self::with_map(game, &msb.to_bytes().unwrap(), files, settings)
    }

    fn with_map(
        game: ProjectType,
        msb: &[u8],
        files: &[(String, Vec<u8>)],
        change: impl FnOnce(&mut Settings),
    ) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        sb_core::app_host::log::init();
        let name = format!("ed-map-havok-banks-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("game")).unwrap();
        for (path, data) in files.iter().chain([&(map_path(game), msb.to_vec())]) {
            let file = folder.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap();
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        shared.update::<Settings, _>(|settings| {
            settings.map_editor.MapEditor_ModelLoad_Collisions = true;
            change(settings);
        });
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_map::register(&mut registry);
        let host = Host::new(shared, registry);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            project.parts.insert(ParamBanks::default());
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        host.shared.editor("map").unwrap().clone().load(&TaskContext::detached(&host, Some(id))).unwrap();
        let mut world = Self { host, id, folder, map: DocId(0), edits: 0 };
        world.open();
        world
    }

    fn of(case: &Case) -> Self {
        Self::new(game(&case.game), &case.files(), |_| {})
    }

    fn open(&mut self) {
        let options = LoadOptions { select: false, at_once: true };
        self.edit(|project| load_map(project, 0, MAP, options));
        let tasks = self.host.shared.tasks();
        while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
            tasks.wait(task.id).unwrap();
        }
        self.map = self.read(|project| project.parts.get::<MapSession>().unwrap().find(MAP).unwrap().id());
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn call(&self, name: &str, args: serde_json::Value) -> serde_json::Value {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args }).unwrap();
        if kind == CommandKind::Task {
            let Answer::Json(id) = answer else { panic!() };
            answer = self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap()).unwrap();
        }
        let Answer::Json(answer) = answer else { panic!() };
        serde_json::from_str(&answer).unwrap()
    }

    fn names(&self, kind: FileKind) -> Vec<String> {
        let names = |project: &Project| {
            let files = project.parts.get::<HavokFiles>().unwrap();
            files.of(self.map, kind).map(|file| file.name().to_owned()).collect::<Vec<_>>()
        };
        let mut names = self.read(names);
        names.sort();
        names
    }

    fn document(&self, kind: FileKind, name: &str) -> Arc<HavokDocument> {
        let names = [name.to_owned()];
        let mut found = read_files(&self.cx(), self.map, kind, Some(&names)).unwrap();
        assert_eq!(found.len(), 1, "{name}");
        found.remove(0).1
    }

    /// A document like another, with a name of its own in it.
    fn edited(&mut self, kind: FileKind, like: &str) -> Arc<HavokDocument> {
        let mut document = HavokDocument::clone(&self.document(kind, like));
        let root = document.root;
        let variants = document.objects.get_mut(root).unwrap().list_mut::<Record>("namedVariants").unwrap();
        variants[0].set("name", format!("edit {}", self.edits).as_str()).unwrap();
        self.edits += 1;
        Arc::new(document)
    }

    fn put(&self, kind: FileKind, name: &str, document: Option<Arc<HavokDocument>>) {
        self.edit(|project| {
            let files = vec![NewContent { name: name.to_owned(), document }];
            let step = replace_files(project, self.map, kind, files, describe_collision(project))?;
            step.unwrap().run(project)
        });
    }

    fn save(&self) {
        let report = save_maps(&self.cx(), None).unwrap();
        assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
    }

    fn undo(&self) -> bool {
        self.edit(|project| project.undo(history(0))).is_some()
    }

    fn redo(&self) -> bool {
        self.edit(|project| project.redo(history(0))).is_some()
    }

    /// Does a command of the generator, and tells what is on the disk after a save.
    fn run(&mut self, kind: FileKind, command: &str) -> Option<Vec<String>> {
        let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
        match verb {
            "edit" => {
                let document = self.edited(kind, rest);
                self.put(kind, rest, Some(document));
            }
            "add" => {
                let (name, like) = rest.split_once(" from ").unwrap();
                // It can be there already, and an undo needs what it has
                read_files(&self.cx(), self.map, kind, Some(&[name.to_owned()])).unwrap();
                let document = self.edited(kind, like);
                self.put(kind, name, Some(document));
            }
            "remove" if kind == FileKind::Collision => {
                let names: Vec<_> = rest.split('|').map(str::to_owned).collect();
                remove_collisions(&self.cx(), self.map, &names).unwrap();
            }
            "remove" => {
                read_files(&self.cx(), self.map, kind, None).unwrap();
                rest.split('|').for_each(|name| self.put(kind, name, None));
            }
            "save" => {
                self.save();
                return Some(self.saved(kind));
            }
            _ => assert_eq!(verb, "list"),
        }
        None
    }

    fn saved(&self, kind: FileKind) -> Vec<String> {
        self.binders(kind, "project").iter().flat_map(|path| binder_files(path)).map(|file| describe(&file)).collect()
    }

    /// The files of the kind in the project or the game, or the loose ones as binders of one file each.
    fn binders(&self, kind: FileKind, part: &str) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![self.folder.join(part)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().map(|entry| entry.unwrap().path()) {
                if entry.is_dir() && !entry.ends_with(".backup") {
                    folders.push(entry);
                    continue;
                }
                let name = entry.file_name().unwrap().to_str().unwrap();
                let ends = match kind {
                    FileKind::Navmesh => &[".nvmhktbnd.dcx"][..],
                    _ => &[".hkxbhd", ".hkx"],
                };
                if ends.iter().any(|end| name.ends_with(end)) {
                    found.push(entry);
                }
            }
        }
        let layer = |path: &PathBuf| Layer::of(path.file_name().unwrap().to_str().unwrap());
        found.sort_by_key(|path| (layer(path), path.clone()));
        found
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn binder_files(path: &Path) -> Vec<BinderFile> {
    let data = fs::read(path).unwrap();
    let name = path.file_name().unwrap().to_str().unwrap();
    if name.ends_with(".hkx") {
        return vec![BinderFile::new(Default::default(), 0, Some(name.to_owned()), data)];
    }
    if name.ends_with(".dcx") {
        return Bnd4::from_bytes(&dcx::decompress(&data).unwrap().0).unwrap().files().to_vec();
    }
    let contents = fs::read(path.with_extension("hkxbdt")).unwrap();
    let options = ReadOptions::default();
    match Bxf3::is_bhd(&data, &options) {
        true => Bxf3::read_with(&data, &contents, &options).unwrap().files().to_vec(),
        false => Bxf4::read_with(&data, &contents, &options).unwrap().files().to_vec(),
    }
}

/// The lines for loose files in the fixtures have the name and the hash.
fn of_loose(lines: Vec<String>) -> Vec<String> {
    let short = |line: String| format!("{}|{}", line.split('|').next().unwrap(), line.rsplit('|').next().unwrap());
    lines.into_iter().map(short).collect()
}

#[test]
fn files_are_listed_edited_and_saved_like_csharp() {
    for name in GAMES {
        let case = case(name);
        let is_loose = matches!(name, "des" | "ds1");
        // C# counted them for both kinds together
        let mut edits = 0;
        for (kind, steps) in
            [(FileKind::Collision, Some(&case.collision)), (FileKind::Navmesh, case.navmeshes.as_ref())]
        {
            let Some(steps) = steps else { continue };
            let mut world = World::of(&case);
            world.edits = edits;
            for (index, step) in steps.iter().enumerate() {
                let context = format!("{name}, {kind:?} {index}: {}", step.command);
                if let Some(mut saved) = world.run(kind, &step.command) {
                    if is_loose {
                        saved = of_loose(saved);
                    }
                    assert_lines(&saved, &step.state, &context);
                    continue;
                }
                let expected: Vec<_> =
                    step.state.iter().map(|line| line.split('|').next().unwrap().to_owned()).collect();
                assert_eq!(world.names(kind), expected, "{context}");
                for line in step.state.iter().filter(|_| kind == FileKind::Collision) {
                    let (file_name, is_changed) = line.split_once('|').unwrap();
                    let (actual, is_unsaved) = world.read(|project| {
                        let files = project.parts.get::<HavokFiles>().unwrap();
                        let file = files.find(world.map, kind, file_name).unwrap();
                        (file.is_added_or_changed(), file.is_unsaved())
                    });
                    // C# doesn't follow edits in every game, and only knows what is new in Sekiro and loose files until they are saved
                    let is_known = match (is_loose, name) {
                        (true, _) | (_, "sdt") => is_unsaved,
                        _ => case.tracks_edits || !is_unsaved,
                    };
                    if is_known {
                        assert_eq!(actual, is_changed == "True", "{context}: {file_name}");
                    }
                }
            }
            edits = world.edits;
        }
    }
}

/// The lines of files that the disk has, in no order, from the project if it has them.
fn on_disk(world: &World, kind: FileKind) -> Vec<String> {
    let mut lines = BTreeMap::new();
    for part in ["game", "project"] {
        for path in world.binders(kind, part) {
            let mut files: Vec<_> = binder_files(&path).iter().map(describe).collect();
            files.sort();
            lines.insert(path.strip_prefix(world.folder.join(part)).unwrap().to_owned(), files);
        }
    }
    lines.into_values().flatten().collect()
}

#[test]
fn undone_edits_are_saved_as_they_were() {
    for name in GAMES {
        let mut case = case(name);
        case.use_backslashes();
        for (kind, steps) in
            [(FileKind::Collision, Some(&case.collision)), (FileKind::Navmesh, case.navmeshes.as_ref())]
        {
            let Some(steps) = steps else { continue };
            let mut world = World::of(&case);
            let (first, first_names) = (on_disk(&world, kind), world.names(kind));
            for step in steps {
                world.run(kind, &step.command);
            }
            let (last, last_names) = (on_disk(&world, kind), world.names(kind));
            while world.undo() {}
            assert_eq!(world.names(kind), first_names, "{name}");
            world.save();
            assert_eq!(on_disk(&world, kind), first, "{name}, {kind:?} undone");
            while world.redo() {}
            assert_eq!(world.names(kind), last_names, "{name}");
            world.save();
            assert_eq!(on_disk(&world, kind), last, "{name}, {kind:?} redone");
            // Nothing is left to save
            let unsaved = world.read(|project| {
                let files = project.parts.get::<HavokFiles>().unwrap();
                files.of(world.map, kind).filter(|file| file.is_unsaved()).count()
            });
            assert_eq!(unsaved, 0);
        }
    }
}

const TAIL: &str = "10_00_00_00";

fn collision(layer: char, number: u32) -> String {
    format!("{layer}{TAIL}_{number:06}.hkx.dcx")
}

/// Changes a file of the high collision of the game.
fn with_high_files(case: &mut Case, change: impl FnOnce(&mut Bxf4)) {
    let path = case.files.keys().find(|path| path.ends_with(&format!("h{TAIL}.hkxbhd"))).unwrap().clone();
    let data_path = path.replace("bhd", "bdt");
    let bytes = |path: &str| BASE64_STANDARD.decode(&case.files[path]).unwrap();
    let mut binder = Bxf4::read_with(&bytes(&path), &bytes(&data_path), &ReadOptions::default()).unwrap();
    change(&mut binder);
    let (header, data) = binder.write().unwrap();
    case.files.insert(path, BASE64_STANDARD.encode(header));
    case.files.insert(data_path, BASE64_STANDARD.encode(data));
}

#[test]
fn a_collision_save_must_match_the_edited_member_but_keeps_other_disk_changes() {
    let mut fixture = case("er");
    let mut world = World::of(&fixture);
    let name = collision('h', 200);
    let doc = world.edited(FileKind::Collision, &name);
    world.put(FileKind::Collision, &name, Some(doc));
    let header = format!("game/map/m10/{MAP}/h{TAIL}.hkxbhd");
    let data = header.replace("bhd", "bdt");
    let project = world.folder.join("project");
    let target = |path: &str| project.join(path.strip_prefix("game/").unwrap());
    let install = |fixture: &Case| {
        for path in [&header, &data] {
            fs::write(target(path), BASE64_STANDARD.decode(&fixture.files[path]).unwrap()).unwrap();
        }
    };
    let mut original = Vec::new();
    with_high_files(&mut fixture, |binder| {
        original = std::mem::replace(&mut binder.files_mut()[0].bytes, b"changed by another writer".to_vec());
        binder.files_mut()[1].bytes = b"keep this member".to_vec();
    });
    install(&fixture);
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    for path in [&header, &data] {
        assert_eq!(fs::read(target(path)).unwrap(), BASE64_STANDARD.decode(&fixture.files[path]).unwrap());
    }
    with_high_files(&mut fixture, |binder| binder.files_mut()[0].bytes = original.clone());
    install(&fixture);
    world.save();
    let saved = binder_files(&target(&header));
    assert_ne!(saved[0].bytes, original);
    assert_eq!(saved[1].bytes, b"keep this member");
}

#[test]
fn a_broken_file_doesnt_stop_the_others() {
    let mut case = case("er");
    with_high_files(&mut case, |binder| binder.files_mut()[0].bytes = b"broken".to_vec());
    let mut world = World::of(&case);
    let (broken, good) = (collision('h', 200), collision('h', 100));
    let read = read_files(&world.cx(), world.map, FileKind::Collision, None).unwrap();
    assert!(read.iter().any(|(name, _)| *name == good) && read.iter().all(|(name, _)| *name != broken));
    let rows = world.call("map/havok/files", json!({ "map": world.map, "kind": "Collision" }));
    let row = |name: &str| rows.as_array().unwrap().iter().find(|row| row["name"] == name).unwrap().clone();
    assert_eq!(row(&broken), json!({ "name": broken, "state": "Broken", "isUnsaved": false, "isAdded": false }));
    assert_eq!(row(&good), json!({ "name": good, "state": "Read", "isUnsaved": false, "isAdded": false }));
    assert_eq!(row(&collision('l', 900))["isAdded"], true);

    let first = on_disk(&world, FileKind::Collision);
    let removal = world.call("map/collision/remove", json!({ "map": world.map, "names": [broken] }));
    assert_eq!((&removal["removed"], &removal["kept"]), (&json!([broken]), &json!([])));
    world.save();
    assert!(!on_disk(&world, FileKind::Collision).iter().any(|line| line.contains("h10_00_00_00_000200")));
    // It comes back as it was, though nobody can read it
    assert!(world.undo());
    world.save();
    assert_eq!(on_disk(&world, FileKind::Collision), first);
    // And one can take its place
    let document = world.edited(FileKind::Collision, &good);
    world.put(FileKind::Collision, &broken, Some(document));
    world.save();
    assert_ne!(on_disk(&world, FileKind::Collision), first);
}

#[test]
fn removals_that_cant_be_are_refused() {
    let world = World::of(&case("er"));
    let names = [100, 200].map(|number| collision('h', number));
    let removal = remove_collisions(&world.cx(), world.map, &names).unwrap();
    assert_eq!((removal.removed.len(), removal.kept.len()), (1, 1));
    let none = remove_collisions(&world.cx(), world.map, &removal.kept).unwrap();
    assert_eq!((none.removed.len(), none.kept, none.changes.is_none()), (0, removal.kept, true));

    // The game's own loose files, but not new ones
    let mut world = World::of(&case("des"));
    let document = world.edited(FileKind::Collision, "h0000B0A10.hkx");
    world.put(FileKind::Collision, "h0005B0A10.hkx", Some(document));
    let names = ["h0000B0A10.hkx", "h0005B0A10.hkx"].map(str::to_owned);
    assert_eq!(remove_collisions(&world.cx(), world.map, &names).unwrap().removed, names[1..]);
}

#[test]
fn files_have_to_fit_the_map() {
    let world = World::of(&case("ds3"));
    let document = Some(world.document(FileKind::Collision, &collision('h', 100)));
    let put = |kind, name: String, document| {
        let files = vec![NewContent { name, document }];
        world.host.edit_project(world.id, |project| {
            replace_files(project, world.map, kind, files, describe_collision(project)).map(drop)
        })
    };
    // Dark Souls III has no fall protection, and nobody read the low files
    assert!(put(FileKind::Collision, collision('f', 1), document.clone()).is_err());
    assert!(put(FileKind::Collision, collision('l', 100), document.clone()).is_err());
    assert!(put(FileKind::Collision, collision('l', 101), document.clone()).is_ok());
    let first = world.saved(FileKind::Navmesh);
    // A nav mesh with a name that the game doesn't know can't be saved
    world.put(FileKind::Navmesh, "x10_00_00_00_000100", document);
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(world.saved(FileKind::Navmesh), first);
}

#[test]
fn a_new_collision_in_a_binder_must_be_visible_after_a_reload() {
    check_new_collision(
        "sdt",
        "l10_00_00_00_000100.hkx.dcx",
        "l10_00_00_00_000501.hkx.dcx",
        &[
            "l10_00_00_00_000501",
            "l10_00_00_00_000501.hkx",
            "l10_00_00_00_000501.hkx.dcx.bak",
            "l10_00_00_00\\extra.hkx.dcx",
            "l10_00_00_00/extra.hkx.dcx",
        ],
    );
}

#[test]
fn undo_after_a_partial_loose_save_removes_only_the_file_that_succeeded() {
    let world = World::of(&case("des"));
    let names = ["h0005B0A10.hkx", "h0006B0A10.hkx"];
    let document = world.document(FileKind::Collision, "h0000B0A10.hkx");
    world.edit(|project| {
        let files =
            names.into_iter().map(|name| NewContent { name: name.into(), document: Some(document.clone()) }).collect();
        replace_files(project, world.map, FileKind::Collision, files, describe_collision(project))?
            .unwrap()
            .run(project)
    });
    let [own, other] = names.map(|name| world.folder.join("project/map").join(MAP).join(name));
    fs::write(&other, b"competing file").unwrap();
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&own).unwrap(), document.write().unwrap());
    assert_eq!(fs::read(&other).unwrap(), b"competing file");
    assert!(world.undo());
    world.save();
    assert!(!own.exists());
    assert_eq!(fs::read(other).unwrap(), b"competing file");
}

#[test]
fn undo_of_a_new_loose_collision_refuses_a_replaced_file_and_can_be_retried() {
    let world = World::of(&case("des"));
    let name = "h0005B0A10.hkx";
    let document = world.document(FileKind::Collision, "h0000B0A10.hkx");
    world.put(FileKind::Collision, name, Some(document));
    world.save();
    let target = world.folder.join("project/map").join(MAP).join(name);
    let own = fs::read(&target).unwrap();
    assert!(world.undo());
    fs::write(&target, b"keep this file").unwrap();
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), b"keep this file");
    fs::write(&target, &own).unwrap();
    world.save();
    assert!(!target.exists());
    assert!(world.redo());
    world.save();
    assert_eq!(fs::read(target).unwrap(), own);
}

#[test]
fn a_new_loose_collision_must_be_visible_after_a_reload() {
    check_new_collision(
        "des",
        "h0000B0A10.hkx",
        "h0005B0A10.hkx",
        &["h0005B0A10", "h0005B0A10.hkx.dcx", "f0005B0A10.hkx", "h/f.hkx", "h\\f.hkx"],
    );
}

fn check_new_collision(game: &str, like: &str, valid: &str, invalid: &[&str]) {
    let mut world = World::of(&case(game));
    let document = world.document(FileKind::Collision, like);
    let names = world.names(FileKind::Collision);
    for name in invalid {
        let attempted = world.read(|project| {
            let files = vec![NewContent { name: (*name).to_owned(), document: Some(document.clone()) }];
            replace_files(project, world.map, FileKind::Collision, files, describe_collision(project))
        });
        assert!(attempted.is_err(), "Accepted {name}");
    }
    assert_eq!(world.names(FileKind::Collision), names);
    world.put(FileKind::Collision, valid, Some(document.clone()));
    world.save();
    unload_maps(&world.cx(), &[MAP.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
    world.open();
    let saved = world.document(FileKind::Collision, valid);
    assert_eq!(saved.write().unwrap(), document.write().unwrap());
}

#[test]
fn a_template_is_what_the_disk_has() {
    let mut world = World::of(&case("er"));
    let first = world.document(FileKind::Collision, &collision('h', 200));
    let edited = world.edited(FileKind::Collision, &collision('h', 200));
    world.put(FileKind::Collision, &collision('h', 200), Some(edited));
    let template = read_template(&world.cx(), world.map, Layer::High, |_| true).unwrap().unwrap();
    assert_eq!(template.write().unwrap(), first.write().unwrap());
    assert!(template.compendium.is_some());
    assert!(read_template(&world.cx(), world.map, Layer::High, |_| false).unwrap().is_none());
}

#[test]
fn collision_is_only_listed_when_it_is_shown() {
    let case = case("er");
    let files = case.files();
    let hide = |settings: &mut Settings| settings.map_editor.MapEditor_ModelLoad_Collisions = false;
    let world = World::new(ProjectType::ER, &files, hide);
    assert_eq!(world.names(FileKind::Collision), [""; 0]);
    assert_eq!(world.names(FileKind::Navmesh).len(), 3);

    // And nothing stays of a map that is closed
    let world = World::of(&case);
    assert!(!world.names(FileKind::Collision).is_empty());
    let map = world.map;
    unload_maps(&world.cx(), &[MAP.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
    let count = |kind| world.read(|project| project.parts.get::<HavokFiles>().unwrap().of(map, kind).count());
    assert_eq!((count(FileKind::Collision), count(FileKind::Navmesh)), (0, 0));
}

fn nva_file(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../sb-nav/tests/fixtures/nva/{name}.bin"))).unwrap()
}

fn flight_volume() -> Vec<u8> {
    use sb_havok::{profile, HavokSource, ObjectGraph};
    use sb_io::Vector4;

    let profile = &profile::AC6;
    let mut objects = ObjectGraph::new(profile.registry());
    let mut cell = objects.new_record("hkaiNavVolume::Cell").unwrap();
    *cell.list_mut::<u16>("min").unwrap() = vec![0, 0, 0];
    *cell.list_mut::<u16>("max").unwrap() = vec![1, 1, 1];
    let volume = objects.create("hkaiNavVolume").unwrap();
    objects[volume].set("cells", vec![cell]).unwrap();
    *objects[volume].list_mut::<i32>("res").unwrap() = vec![1, 1, 1];
    objects[volume].set("quantizationScale", Vector4::new(2., 3., 4., 0.)).unwrap();
    objects[volume].set("quantizationOffset", Vector4::new(2., 30., 0., 0.)).unwrap();
    let mut variant = objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("className", "hkaiNavVolume").unwrap();
    variant.set("variant", volume).unwrap();
    let root = objects.create("hkRootLevelContainer").unwrap();
    objects[root].set("namedVariants", vec![variant]).unwrap();
    let document = HavokDocument {
        profile,
        info: Default::default(),
        objects,
        root,
        compendium: None,
        source: HavokSource::Tagfile(None),
    };
    let file = BinderFile {
        id: 0,
        name: Some("n10_00_00_00_navivolume.hkx".into()),
        bytes: document.write().unwrap(),
        ..Default::default()
    };
    Bnd4 { files: vec![file], ..Default::default() }.to_bytes().unwrap()
}

#[test]
fn flight_volumes_load_through_their_own_archive_and_slice_without_editing_the_map() {
    let prefix = format!("project/map/m10/{MAP}/{MAP}");
    let files = [
        (format!("{prefix}.nvva.dcx"), nva_file("ArmoredCore6NavVolume_2")),
        (format!("{prefix}.nvvhktbnd.dcx"), flight_volume()),
    ];
    let world = World::new(ProjectType::AC6, &files, |settings| {
        settings.map_editor.MapEditor_ModelLoad_Navmeshes = true;
        settings.map_editor.MapEditor_BasicFilter_NavVolume = true;
        settings.map_editor.MapEditor_BasicFilter_Navmesh = false;
    });
    if !editor::with_card(&world.host) {
        return;
    }
    let id: sb_render::presenter::ViewportId =
        serde_json::from_value(world.call("map/viewport/open", json!({"view":0}))).unwrap();
    let picture = world.call("map/viewport/sync", json!({"viewport":id,"reload":false}));
    let status = || world.call("map/viewport/volume", json!(0));
    let slice = |action| world.call("map/viewport/slice", json!({"view":0,"action":action}));
    let initial = status();
    assert!(picture["meshes"].as_u64().is_some_and(|n| n > 0), "{picture}");
    assert_eq!(initial["plane"]["enabled"], false);
    let [low, high]: [f32; 2] = serde_json::from_value(initial["range"].clone()).unwrap();
    assert!(low < high);
    slice(json!({"Height":high+10.}));
    slice(json!({"Enabled":true}));
    let height = || serde_json::from_value::<f32>(status()["plane"]["height"].clone()).unwrap();
    assert_eq!(status()["plane"]["enabled"], true);
    assert_eq!(status()["plane"]["cross"], true);
    assert_eq!(height(), low.midpoint(high));
    slice(json!({"Cross":false}));
    assert_eq!(status()["plane"]["cross"], false);
    let _ = editor::draw(&world.host, id);
    slice(json!("Camera"));
    let y = world.read(|p| ed_map::scene::stage(p, 0).unwrap().viewport.camera().transform.position.y);
    assert_eq!(height(), y);
    slice(json!({"Enabled":false}));
    assert_eq!(status()["plane"]["enabled"], false);
    editor::release(&world.host, id, || world.host.edit_project(world.id, |p| sb_render::editor::release(p, id)))
        .unwrap();
    for (name, bytes) in files {
        assert_eq!(fs::read(world.folder.join(name)).unwrap(), bytes);
    }
}

#[test]
fn nva_files_are_objects_of_the_map() {
    let nva = |folder: &str, game: &str| (format!("project/map/{folder}/{MAP}.nva.dcx"), nva_file(game));
    let (own, in_area) = (MAP.to_owned(), format!("m10/{MAP}"));
    let volume = (format!("project/map/{in_area}/{MAP}.nvva.dcx"), nva_file("ArmoredCore6NavVolume_2"));
    for (game, files) in [
        (ProjectType::DS3, vec![nva(&own, "DarkSouls3_3")]),
        (ProjectType::ER, vec![nva(&in_area, "EldenRing_3")]),
        (ProjectType::AC6, vec![nva(&in_area, "ArmoredCore6_4"), volume]),
    ] {
        let world = World::new(game, &files, |_| {});
        let kinds: Vec<_> = [FileKind::NVA, FileKind::NVVA].into_iter().take(files.len()).collect();
        for (kind, (path, data)) in kinds.iter().zip(&files) {
            let expected = Nva::from_bytes(data).unwrap();
            let count = expected.navmeshes.as_ref().unwrap().entries.len()
                + expected.level_connectors.as_ref().unwrap().entries.len();
            let saved = world.folder.join(path);
            let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
            fs::File::options().write(true).open(&saved).unwrap().set_modified(long_ago).unwrap();
            let node = world.read(|project| {
                let map = project.parts.get::<MapSession>().unwrap().map(world.map).unwrap();
                let file = map.files().iter().find(|file| file.kind == *kind).unwrap();
                let node = map.entity(file.node.unwrap()).unwrap();
                assert_eq!(node.children().len(), count, "{game:?} {kind:?}");
                let is_at_root = node.parent() == Some(map.root());
                assert_eq!(is_at_root, game == ProjectType::DS3);
                file.node.unwrap()
            });
            if *kind == FileKind::NVA {
                let meshes = world.read(|project| nav_mesh_files(project, world.map)).unwrap();
                assert_eq!(meshes.len(), expected.navmeshes.as_ref().unwrap().entries.len());
                let model = expected.navmeshes.as_ref().unwrap().entries[0].model_id;
                assert!(meshes[0].1.contains(&format!("_{model:06}")), "{meshes:?}");
            }
            // Unchanged, it isn't written
            let mark = |project: &mut Project| {
                let files = project.parts.get::<MapSession>()?.map(world.map)?.files();
                let docs: Vec<_> = files.iter().map(|file| file.doc).collect();
                docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
                Ok(())
            };
            world.edit(mark);
            world.save();
            assert_eq!(fs::metadata(&saved).unwrap().modified().unwrap(), long_ago);
            world.edit(|project| {
                let mut edit = project.parts.get_mut::<MapSession>()?.edit(world.map)?;
                edit.set(node, &"Navmeshes.Items[0].ModelID".parse()?, Value::I64(1))?;
                Ok(())
            });
            world.edit(mark);
            let mut external = data.clone();
            external.push(42);
            fs::write(&saved, &external).unwrap();
            let report = save_maps(&world.cx(), None).unwrap();
            assert_eq!(report.failed.len(), 1, "{report:?}");
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert_eq!(fs::read(&saved).unwrap(), external);
            fs::write(&saved, data).unwrap();
            world.save();
            let written = Nva::from_bytes(&fs::read(&saved).unwrap()).unwrap();
            assert_eq!(written.navmeshes.unwrap().entries[0].model_id, 1);
        }
    }
}

#[test]
fn a_connect_without_a_collision_file_is_a_warning() {
    let mut msb = MapFile::new(ProjectType::ER).unwrap();
    let parts = msb.parts_mut();
    for (index, model) in ["h000100", "h000999"].into_iter().enumerate() {
        let kind = parts.kinds().iter().position(|kind| kind.name == "ConnectCollision").unwrap();
        let mut part = ObjectValue::new(parts.describe_kind(kind).unwrap());
        sb_fields::set(&mut part, "Name", Value::String(format!("{model}_0000"))).unwrap();
        sb_fields::set(&mut part, "ModelName", Value::String(model.to_owned())).unwrap();
        parts.insert(index, &part).unwrap();
    }
    msb.rebuild_models(MAP);
    let case = case("er");
    let files = case.files();
    for is_shown in [true, false] {
        let world = World::with_map(ProjectType::ER, &msb.to_bytes().unwrap(), &files, |settings| {
            settings.map_editor.MapEditor_ModelLoad_Collisions = is_shown;
        });
        let problems = world.read(|project| check_maps(project, None)).unwrap();
        let found: Vec<_> = problems.iter().filter(|problem| problem.message.contains("no collision file")).collect();
        assert_eq!(found.len(), usize::from(is_shown), "{problems:?}");
        for problem in found {
            assert!(problem.message.contains("h000999") && problem.message.contains("h10_00_00_00"), "{problem:?}");
        }
    }
}
