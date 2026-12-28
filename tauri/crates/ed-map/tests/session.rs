//! `tests/fixtures/session` is made by `parity-app/Generators/MapSession.cs`, from the maps of `sb-maps`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_map::actions::rename;
use ed_map::session::*;
use ed_param::bank::ParamBanks;
use parking_lot::{Condvar, Mutex};
use sb_containers::{dcx, Bxf4, ReadOptions};
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::services::OpenMaps;
use sb_contract::*;
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_fields::{ObjectValue, Value};
use sb_io::Vector3;
use sb_maps::meta::{MapData, MapGroupEntry, MapGroupsList, MapObjectNames};
use sb_maps::query_core::{Category, EditorMaps, OpenState};
use sb_maps::read::MapFile;
use sb_msb::ds2;
use sb_project::project_model::{FileData, FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::settings::MapEditorSettings;
use sb_settings::Settings;
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::json;

const MAP: &str = "m24_01_00_00";

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/session", ed_map::session::register);
}

// ---- Files ----

/// They are compressed only to be small.
fn unpacked(path: PathBuf) -> Vec<u8> {
    dcx::decompress(&fs::read(path).unwrap()).unwrap().0
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/session").join(name)
}

/// The map that a project has before it is loaded.
fn original(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-maps/tests/fixtures/read");
    unpacked(folder.join(format!("{name}_original.msb.dcx")))
}

fn read_map(game: ProjectType, data: &[u8]) -> MapFile {
    MapFile::read(game, data, &ReadOptions::default()).unwrap()
}

fn game<'de, D: Deserializer<'de>>(from: D) -> Result<ProjectType, D::Error> {
    let name = String::deserialize(from)?;
    let mut games = ProjectType::GAMES.into_iter();
    games.find(|game| format!("{game:?}") == name).ok_or_else(|| D::Error::custom(name))
}

/// Where a project has the file of a map.
fn map_path(game: ProjectType, name: &str) -> String {
    match game {
        ProjectType::DES | ProjectType::DS2 | ProjectType::DS2S => format!("map/{name}/{name}.msb"),
        ProjectType::DS1 => format!("map/MapStudio/{name}.msb"),
        _ => format!("map/mapstudio/{name}.msb.dcx"),
    }
}

/// A map of Elden Ring with an enemy, assets, regions and an event that refers to one of them.
fn small_map() -> Vec<u8> {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let mut add = |list: &str, kind: &str, name: &str, id: u32| {
        let param = match list {
            "Parts" => map.parts_mut(),
            "Regions" => map.regions_mut(),
            _ => map.events_mut(),
        };
        let kind = param.kinds().iter().position(|k| k.name == kind).unwrap();
        let mut value = ObjectValue::new(param.describe_kind(kind).unwrap());
        sb_fields::set(&mut value, "Name", Value::String(name.to_owned())).unwrap();
        if list == "Parts" {
            sb_fields::set(&mut value, "ModelName", Value::String(name[..name.len() - 5].to_owned())).unwrap();
        }
        assert!(sb_maps::read::set_entity_id(&mut value, id.into()) || id == 0);
        param.insert(param.len(), &value).unwrap();
    };
    add("Parts", "Asset", "AEG001_001_9000", 0);
    add("Parts", "Asset", "AEG001_001_9001", 700);
    add("Parts", "Enemy", "c0000_9000", 700);
    add("Regions", "Other", "first", 800);
    add("Regions", "Other", "second", 700);
    add("Events", "Treasure", "treasure", 0);
    let last = map.events().len() - 1;
    let event = map.events_mut().entry_mut(last).unwrap();
    sb_fields::set(event, "TreasurePartName", Value::String("AEG001_001_9001".into())).unwrap();
    map.rebuild_models(MAP);
    map.to_bytes().unwrap()
}

// ---- A project ----

/// Stops the loads until the test lets them go on, and has a file of its own for each map.
#[derive(Default)]
struct Gate {
    loads: Mutex<Waiting>,
    changed: Condvar,
    /// What the banks did.
    done: Mutex<Vec<String>>,
    /// Maps whose file can't be read, shown or saved, and how.
    broken: Mutex<BTreeMap<String, Broken>>,
}

#[derive(Default)]
struct Waiting {
    /// The maps that wait at the gate until they are let through.
    held: BTreeSet<String>,
    arrived: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Broken {
    Read,
    ReadPanics,
    Publish,
    Prepare,
    Write,
    WithMsb,
}

impl Gate {
    fn hold(&self, maps: &[&str]) {
        self.loads.lock().held.extend(maps.iter().map(|map| (*map).to_owned()));
    }

    fn release(&self, map: &str) {
        self.loads.lock().held.remove(map);
        self.changed.notify_all();
    }

    fn wait(&self, map: &str) {
        let mut loads = self.loads.lock();
        loads.arrived.push(map.to_owned());
        self.changed.notify_all();
        self.changed.wait_while(&mut loads, |loads| loads.held.contains(map));
    }

    /// Until the task of a map is being read.
    fn wait_for(&self, map: &str) {
        self.changed.wait_while(&mut self.loads.lock(), |loads| !loads.arrived.iter().any(|name| name == map));
    }

    fn is(&self, map: &str, broken: Broken) -> bool {
        self.broken.lock().get(map) == Some(&broken)
    }

    fn note(&self, text: String) {
        self.done.lock().push(text);
    }
}

/// Has a file with one object for each map, as text.
struct TestBank {
    kind: FileKind,
    gate: Arc<Gate>,
}

fn bank_path(kind: FileKind, map: &str) -> VfsPath {
    VfsPath::new(&format!("/other/{map}.{kind:?}")).unwrap()
}

impl MapBank for TestBank {
    fn kind(&self) -> FileKind {
        self.kind
    }

    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let (kind, map) = (self.kind, source.map.name.clone());
        self.gate.note(format!("read {kind:?} {map}"));
        if kind == FileKind::AIP {
            self.gate.wait(&map);
            if self.gate.is(&map, Broken::Read) {
                return Err(AppError::invalid("the file is damaged"));
            }
            assert!(!self.gate.is(&map, Broken::ReadPanics), "told to panic");
        }
        let is_broken = kind == FileKind::AIP && self.gate.is(&map, Broken::Publish);
        Ok(Some(Box::new(move |project, doc| {
            if is_broken {
                return Err(AppError::invalid("nothing to show"));
            }
            if kind == FileKind::MSB {
                return Ok(());
            }
            let light = NewEntity {
                kind: EntityKind::Light,
                data: EntityData::object(Node { name: "light".into(), ..Node::default() }),
                children: Vec::new(),
            };
            let data = EntityData::File(format!("{map} {kind:?}"));
            let node = NewNode { at_root: false, data, kind: EntityKind::Editor, children: vec![light] };
            let file = NewFile { kind, path: bank_path(kind, &map), node: Some(node) };
            MapSession::open_file(project, doc, file).map(drop)
        })))
    }

    fn save(&self, _: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let (kind, name) = (self.kind, map.name().to_owned());
        self.gate.note(format!("save {kind:?} {name}"));
        if self.gate.is(&name, Broken::Prepare) {
            return Err(AppError::invalid("nothing to save"));
        }
        let (path, is_broken) = (bank_path(kind, &name), self.gate.is(&name, Broken::Write));
        let gate = self.gate.clone();
        let write = move |files: &SaveFiles| match is_broken {
            true => Err(AppError::invalid("the disk is full")),
            false => files.write(&path, b"saved"),
        };
        let file = PendingFile::new(format!("{kind:?}"), due.to_vec(), vec![bank_path(kind, &name)], write);
        Ok(vec![file.on_saved(move |_| gate.note(format!("saved {kind:?} {name}")))])
    }

    fn save_with_msb(&self, project: &Project, map: &OpenMap) -> Result<Option<WithMsb>> {
        if self.kind != FileKind::MSB {
            return Ok(None);
        }
        let name = map.name().to_owned();
        if self.gate.is(&name, Broken::Prepare) {
            return Err(AppError::invalid("two generators have the same id"));
        }
        let is_broken = self.gate.is(&name, Broken::WithMsb);
        let msb = map.info().path.clone();
        let is_new = project.parts.get::<ProjectModel>()?.files.project().try_read(&msb)?;
        let (path, gate) = (bank_path(FileKind::MSB, &name), self.gate.clone());
        let write = move |files: &SaveFiles| {
            // The MSB comes first
            gate.note(format!("write with {name}: {}", files.files().project().try_read(&msb)? != is_new));
            gate.wait(&name);
            if is_broken {
                return Err(AppError::invalid("the disk is full"));
            }
            files.write(&path, b"generators")
        };
        Ok(Some(WithMsb {
            docs: Vec::new(),
            paths: vec![bank_path(FileKind::MSB, map.name())],
            write: Box::new(write),
        }))
    }

    fn unload(&self, _: &mut Project, map: DocId) {
        self.gate.note(format!("unload {:?} {}", self.kind, map.0));
    }
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    gate: Arc<Gate>,
    events: Arc<Mutex<Vec<Event>>>,
}

impl World {
    /// A project with these maps, and the Map Editor loaded. The banks are registered in the wrong order.
    fn new(game: ProjectType, maps: &[(&str, &[u8])], banks: &[FileKind]) -> Self {
        let files: Vec<_> = maps.iter().map(|(name, data)| (map_path(game, name), data.to_vec())).collect();
        Self::with_files(game, &files, banks)
    }

    fn with_files(game: ProjectType, files: &[(String, Vec<u8>)], banks: &[FileKind]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        sb_core::app_host::log::init();
        let name = format!("ed-map-session-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            let file = folder.join("project").join(path.trim_start_matches('/'));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap();
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;

        let gate = Arc::new(Gate::default());
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-map/session", ed_map::session::register);
        registry.module("ed-map/properties", ed_map::properties::register);
        for kind in banks {
            registry.service::<dyn MapBank>(Arc::new(TestBank { kind: *kind, gate: gate.clone() }));
        }
        let host = Host::new(shared, registry);
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let sent = events.clone();
        host.subscribe(Arc::new(move |event: &Event| sent.lock().push(event.clone())));
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder, gate, events };
        world.editor().load(&world.cx()).unwrap();
        world
    }

    /// Three small maps of Elden Ring, with lights that can be held up.
    fn small() -> Self {
        let map = small_map();
        Self::new(ProjectType::ER, &[A, B, C].map(|name| (name, map.as_slice())), &[FileKind::AIP])
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn editor(&self) -> Arc<dyn Editor> {
        self.host.shared.editor("map").unwrap().clone()
    }

    fn settings(&self, change: impl FnOnce(&mut MapEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.map_editor));
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn try_edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    /// Calls a command as the page does, and waits for a task.
    fn call(&self, name: &str, args: serde_json::Value) -> Result<serde_json::Value> {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        if kind == CommandKind::Task {
            let Answer::Json(id) = answer else { panic!() };
            answer = self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap())?;
        }
        let Answer::Json(answer) = answer else { panic!() };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// Waits until nothing is loading any more.
    fn finish_loads(&self) {
        while let Some(task) = self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file")
        {
            let _ = self.host.shared.tasks().wait(task.id);
        }
    }

    fn request(&self, view: u32, map: &str, select: bool) {
        self.call("map/load", json!({ "view": view, "map": map, "select": select, "atOnce": false })).unwrap();
    }

    /// Loads a map and gives its document.
    fn open(&self, map: &str) -> DocId {
        self.request(0, map, false);
        self.finish_loads();
        self.doc(map)
    }

    fn open_all(&self, maps: &[&str]) {
        for map in maps {
            self.open(map);
        }
    }

    fn doc(&self, map: &str) -> DocId {
        self.read(|project| project.parts.get::<MapSession>().unwrap().find(map).unwrap().id())
    }

    fn map<R>(&self, map: &str, read: impl FnOnce(&OpenMap) -> R) -> R {
        self.read(|project| read(project.parts.get::<MapSession>().unwrap().find(map).unwrap()))
    }

    fn is_open(&self, map: &str) -> bool {
        self.read(|project| project.parts.get::<MapSession>().unwrap().find(map).is_some())
    }

    fn object(&self, map: &str, name: &str) -> u32 {
        self.map(map, |map| map.objects().iter().copied().find(|id| map.name_of(*id) == name).unwrap())
    }

    fn picked(&self, view: u32) -> Option<String> {
        self.read(|project| project.parts.get::<MapViews>().unwrap().get(view).unwrap().map().map(str::to_owned))
    }

    fn selected(&self, view: u32) -> Vec<u32> {
        self.read(|project| project.parts.get::<MapViews>().unwrap().get(view).unwrap().objects().to_vec())
    }

    /// `A Open 0, B Loading 0`: those that aren't closed.
    fn states(&self, view: u32) -> String {
        let items = self.read(|project| map_items(project, view)).unwrap();
        let shown = items.iter().filter(|item| item.state != MapState::Closed);
        let shown = shown.map(|item| format!("{} {:?} {}", &item.name[..3], item.state, item.view.unwrap()));
        shown.collect::<Vec<_>>().join(", ")
    }

    fn progress(&self, view: u32) -> (u32, u32) {
        let progress = self.read(|project| project.parts.get::<MapLoads>().unwrap().progress(&project.shared, view));
        (progress.done, progress.total)
    }

    fn is_unsaved(&self, doc: DocId) -> bool {
        self.read(|project| project.documents().is_unsaved(doc))
    }

    /// Changes an object, as a step of the view of its map.
    fn rename(&self, map: &str, name: &str, to: &str) {
        let object = self.object(map, name);
        self.edit(|project| project.execute(history(0), Set::text(object, "Name", to)));
    }

    fn written(&self, game: ProjectType, map: &str) -> Vec<u8> {
        let data = fs::read(self.folder.join("project").join(map_path(game, map))).unwrap();
        if dcx::is_dcx(&data) {
            dcx::decompress(&data).unwrap().0
        } else {
            data
        }
    }

    fn save_error(&self, map: &str) -> Option<SaveError> {
        self.read(|project| {
            let session = project.parts.get::<MapSession>().unwrap();
            session.save_error(session.find(map).unwrap().id()).cloned()
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.gate.loads.lock().held.clear();
        self.gate.changed.notify_all();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn logged(text: &str) -> usize {
    sb_core::app_host::log::lines(0).iter().filter(|line| line.text.contains(text)).count()
}

/// Sets a field of an object.
struct Set {
    object: u32,
    field: &'static str,
    value: Value,
}

impl Set {
    fn text(object: u32, field: &'static str, text: &str) -> Box<dyn Action> {
        Box::new(Self { object, field, value: Value::String(text.to_owned()) })
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let mut map = project.parts.get_mut::<MapSession>()?.edit_map_of(self.object)?;
        self.value = map.set(self.object, &self.field.parse()?, self.value.clone())?;
        map.map().changes_of(&[self.object])
    }
}

impl Action for Set {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.swap(project)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }
    fn describe(&self) -> Description {
        Description::new("set")
    }
}

const A: &str = "m10_00_00_00";
const B: &str = "m11_00_00_00";
const C: &str = "m12_00_00_00";

// ---- Compared with the C# ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapCase {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    name: String,
    objects: Tree,
    edits: Vec<ListEdit>,
}

/// Objects are `kind|type|name`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Tree {
    objects: Vec<String>,
    models: Vec<String>,
    root: String,
    children: String,
    grandchildren: usize,
    offset: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListEdit {
    kind: String,
    index: usize,
    to: usize,
    name: String,
}

fn cases() -> Vec<MapCase> {
    let cases: Vec<MapCase> = serde_json::from_slice(&fs::read(fixture("maps.json")).unwrap()).unwrap();
    assert_eq!(cases.len(), 10);
    cases
}

/// The C# writes every map of Dark Souls II for Scholar of the First Sin, every one of Dark Souls for the PC, and the
/// events of Nightreign in the layout of an older version.
fn as_the_reference(mut map: MapFile) -> Vec<u8> {
    match &mut map {
        MapFile::DS1(msb) => msb.big_endian = false,
        MapFile::NR(msb) => msb.events.version = 78,
        MapFile::DS2(msb) => msb.format = ds2::MapFormat::DarkSouls2Scholar,
        _ => {}
    }
    map.to_bytes().unwrap()
}

/// Dark Souls II needs the params to be loaded.
fn world_of(case: &MapCase) -> World {
    let world = World::new(case.game, &[(MAP, &original(&case.name))], &[]);
    world.edit(|project| {
        project.parts.insert(ParamBanks::default());
        Ok(())
    });
    world.open(MAP);
    world
}

#[test]
fn a_map_has_the_objects_and_the_tree_of_the_reference() {
    for case in cases() {
        let world = world_of(&case);
        world.map(MAP, |map| {
            let describe = |id: &u32| {
                let ty = map.fields(*id).unwrap().object_type().name.to_string();
                let kind = map.entity(*id).unwrap().kind();
                match kind {
                    EntityKind::MapRoot | EntityKind::Editor => format!("{kind:?}|{}", map.name_of(*id)),
                    _ => format!("{kind:?}|{ty}|{}", map.name_of(*id)),
                }
            };
            let all = |ids: &[u32]| ids.iter().map(describe).collect::<Vec<_>>();
            assert_eq!(all(map.objects()), case.objects.objects, "{}", case.name);
            assert_eq!(all(map.models()), case.objects.models, "{}", case.name);
            assert_eq!([map.root(), map.offset()].map(|id| describe(&id)), [case.objects.root, case.objects.offset]);

            let place = |id: &u32| match map.index_of(*id) {
                Ok(index) => index.to_string(),
                Err(_) => "-1".to_owned(),
            };
            let children = map.entity(map.root()).unwrap().children();
            assert_eq!(children.iter().map(place).collect::<Vec<_>>().join(" "), case.objects.children);
            let below = children.iter().map(|id| map.entity(*id).unwrap().children().len()).sum::<usize>();
            assert_eq!(below, case.objects.grandchildren);
        });
    }
}

/// What the generator did to the list of objects.
fn do_edits(world: &World, edits: &[ListEdit]) {
    world.edit(|project| {
        let ids = project.ids(edits.len() as u32);
        let session = project.parts.get_mut::<MapSession>()?;
        let id = session.find(MAP).unwrap().id();
        let mut map = session.edit(id)?;
        for (edit, new) in edits.iter().zip(ids) {
            let object = map.map().objects()[edit.index];
            match edit.kind.as_str() {
                "Remove" => drop(map.remove(&[object])?),
                "Move" => {
                    let mut order = map.map().objects().to_vec();
                    order.remove(edit.index);
                    order.insert(edit.to, object);
                    map.reorder(order)?;
                }
                _ => {
                    let entity = map.map().entity(object)?.clone();
                    let root = map.map().root();
                    let child_index = map.map().entity(root)?.children().len();
                    let (kind, data) = (entity.kind(), entity.data().clone());
                    map.insert(vec![Placed { id: new, index: edit.to, parent: root, child_index, kind, data }])?;
                    map.set(new, &"Name".parse()?, Value::String(edit.name.clone()))?;
                }
            }
        }
        project.mark_unsaved(id);
        Ok(())
    });
}

#[test]
fn a_map_is_saved_as_the_reference_saves_it() {
    let mut count = 0;
    for case in cases() {
        let MapCase { game, name, edits, .. } = &case;
        let world = world_of(&case);
        let snapshot = |world: &World| world.read(|project| sb_maps::read::open_map(project, MAP)).unwrap();
        // The program that compresses the maps of AC6 can't be distributed
        let save = |expected: &str| {
            let bytes = if *game == ProjectType::AC6 {
                snapshot(&world).bytes.clone()
            } else {
                let report = world.call("map/save", json!({ "maps": [MAP] })).unwrap();
                assert_eq!(report, json!({ "saved": [MAP], "failed": [], "warnings": [] }), "{name}");
                assert!(snapshot(&world).bytes == world.written(*game, MAP), "{name}");
                world.written(*game, MAP)
            };
            let expected = unpacked(fixture(&format!("{name}_{expected}.msb.dcx")));
            assert!(as_the_reference(read_map(*game, &bytes)) == expected, "{name}");
            bytes
        };
        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
        // As one that is written without the editor
        let mut direct = read_map(*game, &original(name));
        direct.rebuild_models(MAP);
        assert!(save("unchanged") == direct.to_bytes().unwrap(), "{name}");

        assert!(edits.len() > 8, "{name}: {edits:?}");
        count += edits.len();
        do_edits(&world, edits);
        save("edited");
    }
    assert!(count > 150, "{count}");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OffsetCase {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    position: [f32; 3],
    scale: [f32; 3],
    angles: Vec<serde_json::Value>,
    rotations: Vec<Vec<serde_json::Value>>,
}

#[test]
fn the_offset_of_a_map_is_that_of_the_reference() {
    let cases: Vec<OffsetCase> = serde_json::from_slice(&fs::read(fixture("offsets.json")).unwrap()).unwrap();
    assert_eq!(cases.len(), 5);
    let number = |value: &serde_json::Value| value.as_f64().unwrap_or(f64::NAN) as f32;
    for case in cases {
        let maps: Vec<_> = case.angles.iter().map(|angle| offset_map(&case, number(angle))).collect();
        let names: Vec<_> = (0..maps.len()).map(|index| format!("m30_{index:02}_00_00")).collect();
        let maps: Vec<_> = names.iter().map(String::as_str).zip(maps.iter().map(Vec::as_slice)).collect();
        let world = World::new(case.game, &maps, &[]);
        world.edit(|project| {
            project.parts.insert(ParamBanks::default());
            Ok(())
        });
        world.call("map/load-all", json!({ "view": 0, "maps": names, "preferred": null })).unwrap();
        world.finish_loads();
        for (name, rotation) in names.iter().zip(&case.rotations) {
            world.map(name, |map| {
                let offset = |field| match map.value(map.offset(), field) {
                    Ok(Value::Vector3(Vector3 { x, y, z })) => [x, y, z],
                    other => panic!("{other:?}"),
                };
                assert_eq!((offset("Position"), offset("Scale")), (case.position, case.scale));
                let (found, expected) = (offset("Rotation")[1], number(&rotation[1]));
                // The sines come from the C library of the system
                let is_same = (found - expected).abs() <= expected.abs() * 1e-6 || found.is_nan() && expected.is_nan();
                assert!(is_same, "{:?} {name}: {found} instead of {expected}", case.game);
            });
        }
    }
}

/// A map with two offsets, of which the first doesn't count.
fn offset_map(case: &OffsetCase, angle: f32) -> Vec<u8> {
    let mut map = MapFile::new(case.game).unwrap();
    let events = map.events_mut();
    let kind = events.kinds().iter().position(|kind| kind.name == "MapOffset").unwrap();
    for (at, angle) in [([1.0; 3], 17.0), (case.position, angle)] {
        let mut value = ObjectValue::new(events.describe_kind(kind).unwrap());
        sb_fields::set(&mut value, "Name", Value::String(format!("offset {angle}"))).unwrap();
        let [x, y, z] = at;
        for field in ["Position", "Translation"] {
            let _ = sb_fields::set(&mut value, field, Value::Vector3(Vector3 { x, y, z }));
        }
        for field in ["RotationY", "Rotation"] {
            let _ = sb_fields::set(&mut value, field, Value::F32(angle));
        }
        events.insert(events.len(), &value).unwrap();
    }
    map.to_bytes().unwrap()
}

// ---- Loading ----

#[test]
fn maps_load_one_after_the_other() {
    let world = World::small();
    world.gate.hold(&[A, B]);
    world.request(0, A, false);
    world.gate.wait_for(A);
    world.request(0, B, false);
    world.request(0, C, false);
    // Again does nothing, whether it loads or waits
    world.request(0, A, false);
    world.request(0, C, false);
    assert_eq!(world.states(0), "m10 Loading 0, m11 Queued 0, m12 Queued 0");
    assert_eq!(world.progress(0), (0, 3));
    let progress = world.call("map/load-progress", json!({ "view": 0 })).unwrap();
    assert_eq!(progress, json!({ "done": 0, "total": 3, "loading": [A], "queued": [B, C] }));

    world.gate.release(A);
    world.gate.wait_for(B);
    assert_eq!(world.states(0), "m10 Open 0, m11 Loading 0, m12 Queued 0");
    assert_eq!(world.progress(0), (1, 3));
    // One that is open is no error while another loads, but is one afterwards
    world.request(0, A, false);
    world.gate.release(B);
    world.finish_loads();
    assert_eq!(world.states(0), "m10 Open 0, m11 Open 0, m12 Open 0");
    assert_eq!(world.progress(0), (0, 0));
    assert_eq!(*world.gate.loads.lock().arrived, [A, B, C]);
    let error = world.try_edit(|project| load_map(project, 0, A, LoadOptions::default())).unwrap_err();
    assert_eq!((error.code, error.message.as_str()), (ErrorCode::Conflict, "The map is already loaded: m10_00_00_00"));
    // Nothing was asked to be selected
    assert_eq!((world.picked(0), world.selected(0)), (None, vec![]));

    let titles = |events: &[Event]| {
        let tasks = events.iter().filter_map(|event| match event {
            Event::Task(task) if !task.title.is_empty() => Some(task.title.clone()),
            _ => None,
        });
        tasks.collect::<BTreeSet<_>>()
    };
    let events = world.events.lock();
    assert!(titles(&events).contains(&format!("Loading {A}")), "{:?}", titles(&events));
    let loading = events.iter().filter(|event| matches!(event, Event::ViewChanged(change) if change.view == 0));
    assert!(loading.count() >= 6);
}

#[test]
fn a_map_that_is_asked_for_at_once_does_not_wait() {
    let world = World::small();
    world.gate.hold(&[A, B, C]);
    world.request(0, A, false);
    world.request(0, B, false);
    let at_once = LoadOptions { select: false, at_once: true };
    world.edit(|project| load_map(project, 0, C, at_once));
    world.gate.wait_for(C);
    assert_eq!(world.states(0), "m10 Loading 0, m11 Queued 0, m12 Loading 0");
    // One that waits doesn't have to any more
    world.edit(|project| load_map(project, 0, B, at_once));
    world.gate.wait_for(B);
    assert_eq!((world.states(0).matches("Loading").count(), world.progress(0)), (3, (0, 3)));
    [C, B, A].iter().for_each(|map| world.gate.release(map));
    world.finish_loads();
    assert_eq!(world.states(0).matches("Open").count(), 3);
}

#[test]
fn a_map_is_loaded_in_one_view_only() {
    let world = World::small();
    let second = world.call("map/open-view", json!(null)).unwrap().as_u64().unwrap() as u32;
    world.gate.hold(&[A]);
    world.request(0, A, false);
    world.gate.wait_for(A);
    let other = |world: &World| world.try_edit(|project| load_map(project, second, A, LoadOptions::default()));
    assert_eq!(other(&world).unwrap_err().code, ErrorCode::Refused);
    // The other view has a queue of its own
    world.request(second, B, false);
    world.gate.wait_for(B);
    world.gate.release(A);
    world.finish_loads();
    assert_eq!(other(&world).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.states(0), "m10 Open 0, m11 OpenElsewhere 1");
    assert_eq!(world.states(second), "m10 OpenElsewhere 0, m11 Open 1");
}

#[test]
fn the_last_request_decides_which_map_is_picked() {
    let world = World::small();
    world.gate.hold(&[A, B, C]);
    world.request(0, A, true);
    world.request(0, B, true);
    world.request(0, C, false);
    world.gate.wait_for(A);
    world.gate.release(A);
    world.gate.wait_for(B);
    assert_eq!((world.picked(0), world.selected(0)), (None, vec![]));
    world.gate.release(B);
    world.gate.wait_for(C);
    // Its root is selected as soon as it is there, which also picks it
    let root = world.map(B, OpenMap::root);
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(B), vec![root]));
    world.gate.release(C);
    world.finish_loads();
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(B), vec![root]));
}

#[test]
fn what_the_user_did_since_the_request_stays() {
    let world = World::small();
    world.open(A);
    let object = world.object(A, "first");
    let select = |objects: &[u32]| {
        world.call("map/select", json!({ "view": 0, "objects": objects, "mode": "Replace" })).unwrap();
    };
    select(&[object]);
    assert_eq!(world.picked(0).as_deref(), Some(A));

    world.gate.hold(&[B]);
    world.request(0, B, true);
    world.gate.wait_for(B);
    // The request takes the selection away, so what is selected now is new
    assert!(world.selected(0).is_empty());
    select(&[object]);
    world.gate.release(B);
    world.finish_loads();
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(B), vec![object]));

    world.gate.hold(&[C]);
    world.request(0, C, true);
    world.gate.wait_for(C);
    world.call("map/pick", json!({ "view": 0, "map": A })).unwrap();
    select(&[object]);
    world.gate.release(C);
    world.finish_loads();
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(A), vec![object]));
}

#[test]
fn a_list_of_maps_starts_with_the_preferred_one() {
    let world = World::small();
    world.open(A);
    world.gate.loads.lock().arrived.clear();
    world.call("map/load-all", json!({ "view": 0, "maps": [A, B, C], "preferred": C })).unwrap();
    world.finish_loads();
    assert_eq!(*world.gate.loads.lock().arrived, [C, B]);
    assert_eq!(world.picked(0).as_deref(), Some(C));
    // All are open
    world.call("map/load-all", json!({ "view": 0, "maps": [A, B, C], "preferred": null })).unwrap();
    assert_eq!(world.progress(0), (0, 0));
}

#[test]
fn a_map_of_a_list_that_cannot_be_loaded_does_not_stop_the_others() {
    let world = World::small();
    let second = world.edit(MapViews::open);
    world.gate.hold(&[A]);
    world.request(second, A, false);
    world.gate.wait_for(A);
    let maps = json!({ "view": 0, "maps": [A, "m99_00_00_00", B, C], "preferred": null });
    let error = world.call("map/load-all", maps).unwrap_err();
    // The first is loading in another view
    assert_eq!(error.code, ErrorCode::Refused);
    assert!(logged("m99_00_00_00 wasn't loaded") > 0);
    world.gate.release(A);
    world.finish_loads();
    assert_eq!(world.states(0), "m10 OpenElsewhere 1, m11 Open 0, m12 Open 0");
}

#[test]
fn a_map_that_fails_does_not_stop_the_others() {
    let small = small_map();
    let maps: [(&str, &[u8]); 3] = [(A, b"not a map"), (B, &small), (C, &small)];
    let world = World::new(ProjectType::ER, &maps, &[FileKind::AIP]);
    world.gate.hold(&[A]);
    let error = world.try_edit(|project| load_map(project, 0, "m99_99_99_99", LoadOptions::default())).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    world.request(0, A, true);
    world.request(0, B, false);
    let task = |world: &World| {
        let tasks = world.host.shared.tasks();
        let task = tasks.list().into_iter().find(|task| task.command == "map/load-file").unwrap();
        tasks.wait(task.id).unwrap_err()
    };
    let error = task(&world);
    assert!(error.message.starts_with(&format!("{A} wasn't loaded")), "{error}");
    let details = error.details.unwrap();
    assert!(details.starts_with("Failed to read MSB file: /map/mapstudio/m10"), "{details}");
    world.finish_loads();
    assert_eq!((world.states(0).as_str(), world.picked(0)), ("m11 Open 0", None));
    assert!(logged(&format!("{A} wasn't loaded")) > 0);

    // Without the bank that fails, as with a damaged file beside the map
    world.gate.broken.lock().extend([(C.to_owned(), Broken::ReadPanics)]);
    world.open(C);
    assert_eq!(world.map(C, |map| (map.files().len(), map.objects().len())), (0, 6));
    for broken in [Broken::Read, Broken::Publish] {
        world.call("map/unload", json!({ "maps": [C], "answer": null })).unwrap();
        world.gate.broken.lock().insert(C.to_owned(), broken);
        world.open(C);
        assert_eq!(world.map(C, |map| map.files().len()), 0, "{broken:?}");
    }
}

#[test]
fn a_load_shows_nothing_once_its_editor_or_project_is_closed() {
    let world = World::small();
    world.gate.hold(&[A]);
    world.request(0, A, true);
    world.gate.wait_for(A);
    let task = world.host.shared.tasks().list()[0].id;
    // The project is loaded again meanwhile, and the same map too
    world.editor().load(&world.cx()).unwrap();
    assert!(!world.is_open(A));
    world.request(0, A, false);
    world.gate.release(A);
    assert_eq!(world.host.shared.tasks().wait(task).map(drop).unwrap_err().code, ErrorCode::Cancelled);
    world.finish_loads();
    assert_eq!((world.states(0).as_str(), world.picked(0)), ("m10 Open 0", None));
    assert_eq!(world.map(A, |map| map.files().len()), 1);

    world.gate.hold(&[B]);
    world.request(0, B, true);
    world.gate.wait_for(B);
    let task = world.host.shared.tasks().list()[0].id;
    let editor = world.editor();
    world
        .host
        .close_project(world.id, |project| {
            editor.unload(project);
            Ok(())
        })
        .unwrap();
    world.gate.release(B);
    assert_eq!(world.host.shared.tasks().wait(task).map(drop).unwrap_err().code, ErrorCode::Cancelled);
}

#[test]
fn a_load_that_is_cancelled_is_over() {
    // One more than run at once
    let limit = std::thread::available_parallelism().unwrap().get().max(2);
    let names: Vec<_> = (0..=limit).map(|index| format!("m40_{index:02}_00_00")).collect();
    let map = small_map();
    let mut maps: Vec<_> = names.iter().map(|name| (name.as_str(), map.as_slice())).collect();
    maps.push((B, map.as_slice()));
    let world = World::new(ProjectType::ER, &maps, &[FileKind::AIP]);
    world.gate.hold(&names.iter().map(String::as_str).collect::<Vec<_>>());
    for name in &names {
        world.edit(|project| load_map(project, 0, name, LoadOptions { select: false, at_once: true }));
    }
    world.gate.changed.wait_while(&mut world.gate.loads.lock(), |loads| loads.arrived.len() < limit);
    let tasks = world.host.shared.tasks();
    let waiting = tasks.list().into_iter().find(|task| task.state == TaskState::Waiting).unwrap();
    // B waits in the editor's queue, behind a load in the host's queue.
    world.request(0, B, true);
    tasks.cancel(waiting.id).unwrap();
    let is_missing = |name: &&String| !world.gate.loads.lock().arrived.contains(name);
    let cancelled = names.iter().find(is_missing).unwrap();
    names.iter().for_each(|name| world.gate.release(name));
    world.finish_loads();

    // The cancelled task never read a map. B proceeded and selected its
    // root on its own, without another load request to prompt it.
    let refused = world.read(|project| world.editor().refuse(project, history(0)));
    assert_eq!((refused, world.progress(0)), (None, (0, 0)));
    assert_eq!(world.picked(0).as_deref(), Some(B));
    assert_eq!(world.states(0).matches("Open").count(), limit + 1);
    assert!(!world.gate.loads.lock().arrived.contains(cancelled));
    assert!(!world.states(0).contains("Loading"));
    world.open(cancelled);
    assert_eq!(world.progress(0), (0, 0));
}

#[test]
fn nothing_is_edited_while_a_map_loads() {
    let world = World::small();
    world.open(A);
    let object = world.object(A, "first");
    let rename = || world.try_edit(|project| project.execute(history(0), Set::text(object, "Name", "x")));
    world.gate.hold(&[B]);
    world.request(0, B, false);
    world.gate.wait_for(B);
    world.request(0, C, false);
    let refused = rename().unwrap_err();
    assert_eq!(refused.code, ErrorCode::Refused);
    assert!(refused.message.starts_with("Maps are loading"), "{refused}");
    let task = world.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file").unwrap();
    world.host.shared.tasks().cancel(task.id).unwrap();
    world.gate.release(B);
    world.finish_loads();
    // It was cancelled while it read, and the queue went on
    assert_eq!(world.states(0), "m10 Open 0, m12 Open 0");
    rename().unwrap();
}

#[test]
fn dark_souls_2_needs_the_params() {
    let world = World::new(ProjectType::DS2S, &[(MAP, &original("ds2s"))], &[]);
    let load = || world.try_edit(|project| load_map(project, 0, MAP, LoadOptions { select: true, at_once: false }));
    let error = load().unwrap_err();
    assert_eq!(
        (error.code, error.message.as_str()),
        (ErrorCode::Refused, "Can't load DS2 maps until the params are loaded.")
    );
    assert_eq!(world.states(0), "");
    world.edit(|project| {
        project.parts.insert(ParamBanks::default());
        Ok(())
    });
    load().unwrap();
    world.finish_loads();
    assert_eq!((world.states(0).as_str(), world.picked(0).as_deref()), ("m24 Open 0", Some(MAP)));
}

#[test]
fn regions_with_the_same_id_are_in_the_log() {
    // Only regions count, and no other log line has these numbers
    let mut map = read_map(ProjectType::ER, &small_map());
    for (index, (name, id)) in
        [("one", 91_234), ("two", 91_234), ("three", 91_234), ("four", 3_000_000_000)].iter().enumerate()
    {
        let kind = map.regions().describe_kind(0).unwrap();
        let mut value = ObjectValue::new(kind);
        sb_fields::set(&mut value, "Name", Value::String((*name).to_owned())).unwrap();
        assert!(sb_maps::read::set_entity_id(&mut value, *id));
        map.regions_mut().insert(index, &value).unwrap();
    }
    let world = World::new(ProjectType::ER, &[(A, &map.to_bytes().unwrap())], &[]);
    world.open(A);
    let hit =
        |id: i64, name: &str| logged(&format!("Duplicate EntityID: {id} is used by multiple regions, {name} and one."));
    assert_eq!((hit(91_234, "two"), hit(91_234, "three")), (1, 1));
    assert_eq!((logged("3000000000"), logged("-1294967296")), (0, 0));
    // A save tells it again
    world.rename(A, "first", "renamed");
    world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!((hit(91_234, "two"), hit(91_234, "three")), (2, 2));
}

// ---- Banks ----

#[test]
fn banks_take_part_in_the_order_of_their_files() {
    let kinds = [FileKind::MSB, FileKind::NVA, FileKind::AIP, FileKind::Collision];
    let world = World::new(ProjectType::ER, &[(A, &small_map())], &kinds);
    let doc = world.open(A);
    let done = || std::mem::take(&mut *world.gate.done.lock());
    assert_eq!(done(), ["AIP", "NVA", "Collision", "MSB"].map(|kind| format!("read {kind} {A}")));
    let files: Vec<_> = world.map(A, |map| map.files().iter().map(|file| (file.kind, file.doc)).collect());
    assert_eq!(
        files.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
        [FileKind::AIP, FileKind::NVA, FileKind::Collision]
    );

    // Only what is unsaved is written
    let light = world.map(A, |map| map.objects()[6]);
    world.edit(|project| project.execute(history(0), Set::text(light, "Name", "lamp")));
    assert_eq!((world.is_unsaved(doc), world.is_unsaved(files[0].1)), (false, true));
    let names = |world: &World| world.read(|project| world.editor().unsaved(project)).into_iter().map(|file| file.name);
    assert_eq!(names(&world).collect::<Vec<_>>(), [format!("/other/{A}.AIP")]);
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.saved, ["AIP"]);
    assert_eq!(done(), ["save AIP", "saved AIP"].map(|text| format!("{text} {A}")));
    assert_eq!(names(&world).count(), 0);

    // All of them, with the MSB and what belongs to it last. What was unsaved is in the log
    world.edit(|project| {
        project.mark_unsaved(files[1].1);
        Ok(())
    });
    world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.saved, ["AIP", "NVA", "Collision", A]);
    let text = ["save AIP", "save NVA", "save Collision", "write with", "saved AIP", "saved NVA", "saved Collision"];
    assert_eq!(
        done(),
        text.map(|text| if text == "write with" { format!("{text} {A}: true") } else { format!("{text} {A}") })
    );
    assert_eq!(fs::read(world.folder.join(format!("project/other/{A}.MSB"))).unwrap(), b"generators");

    world.call("map/unload", json!({ "maps": [A], "answer": null })).unwrap();
    assert_eq!(done(), ["AIP", "NVA", "Collision", "MSB"].map(|kind| format!("unload {kind} {}", doc.0)));
}

#[test]
fn a_bank_that_cannot_save_leaves_its_file_unsaved() {
    let world = World::new(ProjectType::ER, &[(A, &small_map())], &[FileKind::AIP]);
    let doc = world.open(A);
    let light = world.map(A, |map| map.objects()[6]);
    world.edit(|project| project.execute(history(0), Set::text(light, "Name", "lamp")));
    world.rename(A, "first", "renamed");
    let file = world.map(A, |map| map.files()[0].doc);
    for broken in [Broken::Prepare, Broken::Write] {
        world.gate.broken.lock().insert(A.to_owned(), broken);
        world.edit(|project| {
            project.mark_unsaved(doc);
            Ok(())
        });
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!((report.saved.as_slice(), report.failed.len()), (&[A.to_owned()][..], 1), "{broken:?}");
        assert_eq!((world.is_unsaved(doc), world.is_unsaved(file)), (false, true), "{broken:?}");
        // Only the MSB marks the map in the list
        assert_eq!(world.save_error(A), None);
    }

    // What belongs to the MSB keeps it unsaved, and out of the project if it can be told before
    for (broken, message) in
        [(Broken::Prepare, "two generators have the same id"), (Broken::WithMsb, "the disk is full")]
    {
        let world = World::new(ProjectType::ER, &[(A, &small_map())], &[FileKind::MSB]);
        let doc = world.open(A);
        let before = world.written(ProjectType::ER, A);
        world.rename(A, "first", "renamed");
        world.gate.broken.lock().insert(A.to_owned(), broken);
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!((report.saved.len(), report.failed.len(), world.is_unsaved(doc)), (0, 1, true));
        let error = world.save_error(A).map(|error| (error.message, error.missing));
        assert_eq!(error, Some((message.to_owned(), None)));
        // The user is told about each save once, and not about automatic ones
        let attempt = || world.save_error(A).unwrap().attempt;
        let first = attempt();
        assert!(first.is_some());
        world.settings(|settings| settings.MapEditor_Allow_Automatic_Save = true);
        sb_edit::automatic_save(|| world.editor().save(&world.cx(), SaveScope::All)).unwrap();
        assert_eq!(attempt(), None);
        world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert!(attempt().is_some() && attempt() != first);
        assert_eq!(world.written(ProjectType::ER, A) == before, broken == Broken::Prepare);
    }
}

// ---- Saving ----

#[path = "session/msb_save.rs"]
mod msb_save;

#[test]
fn recovery_copies_only_the_modified_map_even_when_a_normal_save_forces_every_file() {
    let world = World::small();
    world.open(A);
    world.open(B);
    let before = world.written(ProjectType::ER, A);
    world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
    world.rename(A, "first", "recovered");
    let folder = world.folder.join("recovery");
    world.read(|project| {
        project.parts.get::<sb_project::vfs::ProjectFiles>().unwrap().redirect_writes(&folder).unwrap();
    });
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert!(report.failed.is_empty());
    assert_eq!(report.saved, [A]);
    assert_eq!(world.written(ProjectType::ER, A), before);
    assert!(!folder.join(map_path(ProjectType::ER, B)).exists());
    let data = fs::read(folder.join(map_path(ProjectType::ER, A))).unwrap();
    let data = if dcx::is_dcx(&data) { dcx::decompress(&data).unwrap().0 } else { data };
    let saved = read_map(ProjectType::ER, &data);
    let names: Vec<_> = sb_maps::read::entries(saved.regions()).map(|entry| entry.name().to_owned()).collect();
    assert_eq!(names, ["recovered", "second"]);
}

#[test]
fn a_save_writes_what_is_unsaved() {
    let world = World::small();
    let (first, second) = (world.open(A), world.open(B));
    let before = world.written(ProjectType::ER, B);
    world.rename(A, "first", "renamed");
    assert_eq!((world.is_unsaved(first), world.is_unsaved(second)), (true, false));
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.saved, [A]);
    assert!(!world.is_unsaved(first));
    let saved = read_map(ProjectType::ER, &world.written(ProjectType::ER, A));
    let names: Vec<_> = sb_maps::read::entries(saved.regions()).map(|entry| entry.name().to_owned()).collect();
    assert_eq!(names, ["renamed", "second"]);
    assert!(world.written(ProjectType::ER, B) == before);
    assert!(logged(&format!("Skipped saving an unmodified file: {B}")) > 0 && logged(&format!("Saved map: {A}")) > 0);

    // An undo is a change of the saved map
    world.edit(|project| project.undo(history(0)));
    assert!(world.is_unsaved(first));
    // Maps that aren't open are left out
    let report = world.call("map/save", json!({ "maps": [B, C, "nothing"] })).unwrap();
    assert_eq!(report["saved"], json!([]));
    world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
    let report = world.call("map/save", json!({ "maps": [C, B, A] })).unwrap();
    // Each with its lights, in the order of the list of files
    assert_eq!(report["saved"], json!(["AIP", A, "AIP", B]));
}

#[test]
fn a_save_has_every_open_map() {
    let world = World::small();
    let docs = [world.open(A), world.open(B)];
    let unsaved = || docs.map(|doc| world.is_unsaved(doc));
    let mark = || {
        world.edit(|project| {
            docs.iter().for_each(|doc| project.mark_unsaved(*doc));
            Ok(())
        });
    };
    let current = SaveScope::Current { view: 0 };
    // Like the shortcut in the C#, whichever map is picked
    mark();
    world.call("map/pick", json!({ "view": 0, "map": B })).unwrap();
    let report = world.editor().save(&world.cx(), current).unwrap();
    assert_eq!((report.saved, unsaved()), (vec![A.to_owned(), B.to_owned()], [false, false]));

    // The automatic save too, unless it is off
    mark();
    let automatic = || sb_edit::automatic_save(|| world.editor().save(&world.cx(), current)).unwrap().saved;
    world.settings(|settings| settings.MapEditor_Allow_Automatic_Save = false);
    assert_eq!((automatic().len(), unsaved()), (0, [true, true]));
    world.settings(|settings| settings.MapEditor_Allow_Automatic_Save = true);
    assert_eq!((automatic(), unsaved()), (vec![A.to_owned(), B.to_owned()], [false, false]));
}

#[test]
fn an_automatic_save_does_not_wait_for_another_one() {
    let world = World::small();
    let doc = world.open(A);
    world.rename(A, "first", "renamed");
    let cx = world.cx();
    let prepare = |_: &Project| {
        let editor = world.editor();
        let cx = world.cx();
        // It is asked while this one writes
        Ok(vec![PendingFile::new("other", vec![], vec![], move |_| {
            assert_eq!(sb_edit::automatic_save(|| editor.save(&cx, SaveScope::All)), Ok(SaveReport::default()));
            Ok(())
        })])
    };
    assert_eq!(sb_edit::save(&cx, prepare).unwrap().saved, ["other"]);
    assert!(world.is_unsaved(doc));
}

#[test]
fn an_edit_during_a_save_leaves_the_map_unsaved() {
    let world = World::new(ProjectType::ER, &[(A, &small_map())], &[FileKind::MSB]);
    let doc = world.open(A);
    world.rename(A, "first", "renamed");
    let object = world.object(A, "second");
    // When the map is written as it was, and before the save is over
    world.gate.hold(&[A]);
    let (host, id) = (world.host.clone(), world.id);
    let gate = world.gate.clone();
    let edit = std::thread::spawn(move || {
        while !gate.done.lock().iter().any(|line| line.starts_with("write with")) {
            std::thread::yield_now();
        }
        host.edit_project(id, |project| project.execute(history(0), Set::text(object, "Name", "during"))).unwrap();
        gate.release(A);
    });
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    edit.join().unwrap();
    assert_eq!(report.saved, [A]);
    assert!(world.is_unsaved(doc));
    let saved = read_map(ProjectType::ER, &world.written(ProjectType::ER, A));
    let names: Vec<_> = sb_maps::read::entries(saved.regions()).map(|entry| entry.name().to_owned()).collect();
    assert_eq!(names, ["renamed", "second"]);
    world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert!(!world.is_unsaved(doc));
}

#[test]
fn a_missing_reference_is_kept_until_the_map_is_saved() {
    for (game, name, object, field) in [
        (ProjectType::ER, "", "treasure", "TreasurePartName"),
        (ProjectType::DS3, "ds3", "Treasures a", "TreasurePartName"),
        (ProjectType::DS2S, "ds2s", "", ""),
    ] {
        let data = if name.is_empty() { small_map() } else { original(name) };
        let world = World::new(game, &[(MAP, &data)], &[]);
        world.edit(|project| {
            project.parts.insert(ParamBanks::default());
            Ok(())
        });
        let doc = world.open(MAP);
        let (object, field) = if object.is_empty() { a_reference(&world) } else { (world.object(MAP, object), field) };
        let before = world.written(game, MAP);
        world.edit(|project| project.execute(history(0), Set::text(object, field, "gone")));
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!((report.saved.len(), report.failed.len(), world.is_unsaved(doc)), (0, 1, true), "{game:?}");
        assert!(world.written(game, MAP) == before);
        let error = world.save_error(MAP).unwrap();
        assert!(error.message.contains("\"gone\", which does not exist"), "{}", error.message);
        assert_eq!(error.missing, Some(MissingName { object, fields: vec![field.to_owned()], name: "gone".into() }));
        let items = world.call("map/maps", json!({ "view": 0 })).unwrap();
        let item = items.as_array().unwrap().iter().find(|item| item["name"] == MAP).unwrap();
        assert_eq!(
            (&item["open"]["saveError"]["missing"]["name"], &item["open"]["unsaved"]),
            (&json!("gone"), &json!([doc.0]))
        );

        // Whoever only reads the map gets it without the reference
        let read = world.read(|project| sb_maps::read::open_map(project, MAP)).unwrap();
        assert!(!read_map(game, &read.bytes).parts().is_empty());

        world.settings(|settings| settings.MapEditor_IgnoreSaveExceptions = true);
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!((report.failed.len(), report.warnings.len(), world.is_unsaved(doc)), (0, 1, true));
        assert!(world.save_error(MAP).is_some());
        world.edit(|project| project.undo(history(0)));
        world.edit(|project| {
            project.mark_unsaved(doc);
            Ok(())
        });
        world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!(world.save_error(MAP), None, "{game:?}");
    }
}

/// An object with a reference to another one in a field of its own.
fn a_reference(world: &World) -> (u32, &'static str) {
    world.map(MAP, |map| {
        let mut found = Vec::new();
        for (id, _, entry) in map.entries() {
            sb_fields::walk(entry, &mut |path, field, value| {
                if field.attribute("MSBReference").is_some() && value.as_str().is_some_and(|name| !name.is_empty()) {
                    found.push((id, path.to_string()));
                }
            });
        }
        let (id, field) = found.swap_remove(0);
        (id, &*field.leak())
    })
}

#[test]
fn everything_open_is_unsaved_after_a_fault() {
    let world = World::small();
    world.open(A);
    world.edit(|project| {
        world.editor().mark_unsaved(project);
        Ok(())
    });
    let unsaved = world.read(|project| world.editor().unsaved(project));
    assert_eq!(unsaved.iter().map(|file| file.name.as_str()).collect::<Vec<_>>().len(), 2);
    assert_eq!(unsaved.iter().filter(|file| file.name == A).count(), 1);
}

// ---- Lights ----

#[path = "session/lights_save.rs"]
mod lights_save;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LightCase {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    name: String,
    nodes: Vec<LightNode>,
    files: Vec<String>,
    /// Without their folders.
    written: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LightNode {
    name: String,
    is_under_offset: bool,
    lights: Vec<String>,
    /// Among all objects of the map.
    places: Vec<usize>,
}

fn light_cases() -> Vec<LightCase> {
    serde_json::from_slice(&fs::read(fixture("lights.json")).unwrap()).unwrap()
}

/// A file with lights as the C# had it. Of a binder the header, and then the data.
fn light_file(case: &LightCase, path: &str, state: &str) -> Vec<(String, Vec<u8>)> {
    let read = |path: &str| {
        let (name, extension) = path.rsplit('/').next().unwrap().split_once('.').unwrap();
        let data = fs::read(fixture(&format!("lights/{}_{name}_{state}.{extension}", case.name))).unwrap();
        (path.to_owned(), data)
    };
    let data = path.ends_with(".gibhd").then(|| read(&path.replace(".gibhd", ".gibdt")));
    [read(path)].into_iter().chain(data).collect()
}

/// A project with the map and its lights, which is open.
fn world_with_lights(case: &LightCase, change: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> World {
    let mut files: Vec<_> = case.files.iter().flat_map(|path| light_file(case, path, "original")).collect();
    files.push((map_path(case.game, MAP), original(&case.name)));
    change(&mut files);
    let world = World::with_files(case.game, &files, &[]);
    world.edit(|project| {
        project.parts.insert(ParamBanks::default());
        Ok(())
    });
    world.open(MAP);
    world
}

/// Does with the lights of the first file what the C# did: changes one, takes one out and puts a copy in.
fn edit_lights(world: &World) -> DocId {
    let (map, file) = world.map(MAP, |map| (map.id(), map.files()[0].clone()));
    world.edit(|project| {
        let new = project.new_id();
        let mut map = project.parts.get_mut::<MapSession>()?.edit(map)?;
        let node = file.node.unwrap();
        let lights = map.map().entity(node)?.children().to_vec();
        for (field, value) in [
            ("Name", Value::String("edited".into())),
            ("Radius", Value::F32(12.5)),
            ("Position", Value::Vector3(Vector3 { x: 1.0, y: -2.0, z: 0.1 })),
        ] {
            map.set(lights[1], &field.parse()?, value)?;
        }
        map.remove(&[lights[2]])?;
        let (kind, data) = (EntityKind::Light, map.map().entity(lights[0])?.data().clone());
        let index = map.map().index_of(lights[1])?;
        map.insert(vec![Placed { id: new, index, parent: node, child_index: 1, kind, data }])?;
        map.set(new, &"Name".parse()?, Value::String("copy".into()))?;
        project.mark_unsaved(file.doc);
        Ok(())
    });
    file.doc
}

/// What is in a file with lights, apart from how it was compressed.
fn light_contents(files: &[(String, Vec<u8>)]) -> impl PartialEq + std::fmt::Debug {
    let unpacked = |data: &[u8]| dcx::decompress(data).unwrap();
    match files {
        [(_, header), (_, data)] => {
            let mut binder = Bxf4::read(header, data).unwrap();
            let (lights, compression) = unpacked(&std::mem::take(&mut binder.files[1].bytes));
            (lights, compression, Some(binder))
        }
        [(_, data)] => {
            let (lights, compression) = unpacked(data);
            (lights, compression, None)
        }
        _ => panic!("{} files", files.len()),
    }
}

#[test]
fn lights_are_those_of_the_reference() {
    let cases = light_cases();
    assert_eq!(cases.len(), 5);
    for case in cases {
        let name = &case.name;
        let world = world_with_lights(&case, |_| ());
        let nodes = |map: &OpenMap| {
            let node = |file: &OpenFile| {
                let node = map.entity(file.node.unwrap()).unwrap();
                let lights = node.children().iter();
                assert!(lights.clone().all(|id| map.entity(*id).unwrap().kind() == EntityKind::Light));
                LightNode {
                    name: map.name_of(file.node.unwrap()).into_owned(),
                    is_under_offset: node.parent() == Some(map.offset()),
                    lights: lights.clone().map(|id| map.name_of(*id).into_owned()).collect(),
                    places: lights.map(|id| map.index_of(*id).unwrap()).collect(),
                }
            };
            map.files().iter().map(node).collect::<Vec<_>>()
        };
        assert_eq!(world.map(MAP, nodes), case.nodes, "{name}");

        let on_disk = |path: &str| -> Vec<(String, Vec<u8>)> {
            let files = light_file(&case, path, "original").into_iter().map(|(path, _)| path);
            files.map(|path| (path.clone(), fs::read(world.folder.join(format!("project{path}"))).unwrap())).collect()
        };
        let times = || {
            let files: Vec<_> = case.files.iter().flat_map(|path| on_disk(path)).map(|(path, _)| path).collect();
            let time = |path: &String| fs::metadata(world.folder.join(format!("project{path}"))).unwrap().modified();
            files.iter().map(|path| (path.clone(), time(path).unwrap())).collect::<Vec<_>>()
        };
        let before = times();
        let save = || world.call("map/save", json!({ "maps": [MAP] })).unwrap();
        // Without an edit nothing is written, although the user wants every file to be saved
        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
        let report = save();
        assert!(report["saved"].as_array().unwrap().len() >= case.nodes.len(), "{name}: {report}");
        assert_eq!(times(), before, "{name}");
        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = false);

        let doc = edit_lights(&world);
        let shown = if name == "ds2s" { format!("{} (BTL)", case.files[0]) } else { case.files[0].clone() };
        let unsaved = world.read(|project| world.editor().unsaved(project));
        assert_eq!(unsaved.iter().map(|file| (&file.name, file.doc)).collect::<Vec<_>>(), [(&shown, Some(doc))]);
        assert_eq!(save(), json!({ "saved": [shown], "failed": [], "warnings": [] }), "{name}");
        assert!(!world.is_unsaved(doc), "{name}");
        let expected = light_file(&case, &case.files[0], "edited");
        assert_eq!(light_contents(&on_disk(&case.files[0])), light_contents(&expected), "{name}");
        let mut written: Vec<_> = times().into_iter().zip(before).filter(|(new, old)| new != old).collect();
        written.sort();
        let written = written.iter().map(|((path, _), _)| path.rsplit('/').next().unwrap());
        assert_eq!(written.collect::<Vec<_>>(), case.written, "{name}");
        assert!(logged(&format!("Saved map BTL file: {}", case.files[0])) > 0, "{name}");
    }
}

#[test]
fn lights_that_cannot_be_read_are_left_out() {
    let cases = light_cases();
    let case = |name: &str| cases.iter().find(|case| case.name == name).unwrap();
    // The others of the map are there
    let damaged = |files: &mut Vec<(String, Vec<u8>)>| files[0].1 = b"not lights".to_vec();
    let world = world_with_lights(case("er"), damaged);
    let names = |world: &World| world.map(MAP, |map| map.files().iter().map(|file| file.path.to_string()).collect());
    let expected: Vec<String> = vec![case("er").files[1].clone()];
    assert_eq!(names(&world), expected);
    assert!(logged(&format!("Failed to read BTL file: {}", case("er").files[0])) > 0);

    // The binder of Dark Souls II without its data, with a damaged header, and without lights
    let path = &case("ds2s").files[0];
    let no_lights = Bxf4::default().write().unwrap();
    let none: Vec<String> = Vec::new();
    for (change, message) in [
        (Box::new(|files: &mut Vec<_>| drop(files.remove(1))) as Box<dyn Fn(&mut Vec<(String, Vec<u8>)>)>, "find GI"),
        (Box::new(damaged), "read GI"),
        (Box::new(move |files| (files[0].1, files[1].1) = no_lights.clone()), "find light.btl.dcx"),
    ] {
        let message = format!("Failed to {message} file: {path}");
        let before = logged(&message);
        let world = world_with_lights(case("ds2s"), change);
        assert_eq!((names(&world), logged(&message) - before), (none.clone(), 1), "{message}");
    }
}

#[test]
fn lights_in_several_archives_are_loaded_once() {
    let case = light_cases().into_iter().find(|case| case.name == "er").unwrap();
    let world = World::new(case.game, &[(MAP, &original(&case.name))], &[]);
    let paths = &case.files[..2];
    for (path, data) in paths.iter().flat_map(|path| light_file(&case, path, "original")) {
        let file = world.folder.join(format!("project{path}"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data).unwrap();
    }
    let entry = |file: usize, archive: &str| {
        let (path, name) = (VfsPath::new(&paths[file]).unwrap(), format!("{MAP}_{file:04}"));
        FileEntry::from(FileData { path, name, extension: "btl".into(), archive: archive.into(), is_added: false })
    };
    world.edit(|project| {
        let locator = &mut project.parts.get_mut::<ProjectModel>()?.locator;
        assert_eq!(locator.add(vec![entry(0, "data1"), entry(0, "data2"), entry(1, "data1")]), 3);
        Ok(())
    });
    world.open(MAP);
    let names = world.map(MAP, |map| map.files().iter().map(|file| file.path.to_string()).collect::<Vec<_>>());
    assert_eq!(names, paths);
}

#[test]
fn lights_that_cannot_be_saved_stay_unsaved() {
    let case = light_cases().into_iter().find(|case| case.name == "ds3").unwrap();
    let world = world_with_lights(&case, |_| ());
    let doc = edit_lights(&world);
    let file = world.folder.join(format!("project{}", case.files[0]));
    let save = |reason: &str| {
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        let error = &report.failed[0].error;
        assert_eq!((report.saved.len(), report.failed.len(), world.is_unsaved(doc)), (0, 1, true));
        assert_eq!(error.message, format!("Failed to save map BTL file: {}", case.files[0]));
        assert!(error.details.as_ref().unwrap().contains(reason), "{error:?}");
    };
    // The file is read again for the save
    let original = fs::read(&file).unwrap();
    fs::write(&file, b"not lights").unwrap();
    save("Failed to read BTL file");
    assert_eq!(fs::read(&file).unwrap(), b"not lights");
    fs::write(&file, &original).unwrap();

    // Something else came among the lights
    let node = world.map(MAP, |map| map.files()[0].node.unwrap());
    let other = world.edit(|project| {
        let id = project.new_id();
        let data = EntityData::object(Node { name: "a node".into(), ..Node::default() });
        let mut map = project.parts.get_mut::<MapSession>()?.edit_map_of(node)?;
        map.insert(vec![Placed { id, index: 0, parent: node, child_index: 0, kind: EntityKind::Light, data }])?;
        Ok(id)
    });
    save("a node is not a BTL Light");
    assert!(fs::read(&file).unwrap() == original);
    world.edit(|project| project.parts.get_mut::<MapSession>()?.edit_map_of(other)?.remove(&[other]));
    world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert!(!world.is_unsaved(doc));
}

// ---- Unloading ----

fn unload(world: &World, maps: &[&str], answer: Option<&str>) -> Result<serde_json::Value> {
    world.call("map/unload", json!({ "maps": maps, "answer": answer }))
}

fn done() -> serde_json::Value {
    json!({ "kind": "Done" })
}

#[test]
fn unloading_asks_about_what_is_unsaved() {
    let world = World::small();
    world.open_all(&[A, B]);
    let before = world.written(ProjectType::ER, A);
    world.rename(A, "first", "renamed");
    let asked = unload(&world, &[A, B, C], None).unwrap();
    assert_eq!((&asked["kind"], &asked["title"], &asked["unsaved"]), (&json!("Ask"), &json!("Confirm"), &json!([A])));
    let text = asked["text"].as_str().unwrap();
    assert!(text.starts_with(&format!("These maps have unsaved changes: {A}.\n")), "{text}");
    assert_eq!(world.states(0), "m10 Open 0, m11 Open 0");
    assert_eq!(unload(&world, &[A, B, C], Some("Discard")).unwrap(), done());
    assert_eq!(world.states(0), "");
    assert!(world.written(ProjectType::ER, A) == before);

    // What the file has is loaded again
    world.open(A);
    world.rename(A, "first", "renamed");
    // The lights alone are asked about too
    world.open(B);
    let light = world.map(B, |map| map.objects()[6]);
    world.edit(|project| project.execute(history(0), Set::text(light, "Name", "lamp")));
    assert_eq!(unload(&world, &[B, A], None).unwrap()["unsaved"], json!([B, A]));
    assert_eq!(unload(&world, &[B, A, B], Some("Save")).unwrap(), done());
    assert_eq!(world.states(0), "");
    let saved = read_map(ProjectType::ER, &world.written(ProjectType::ER, A));
    assert!(sb_maps::read::entries(saved.regions()).any(|entry| entry.name() == "renamed"));
    assert!(world.folder.join(format!("project/other/{B}.AIP")).exists());
    // Nothing to ask about
    assert_eq!(unload(&world, &[A, "nothing"], None).unwrap(), done());
}

#[test]
fn a_map_that_cannot_be_saved_stays_open() {
    let world = World::small();
    world.open_all(&[A, B]);
    for map in [A, B] {
        world.rename(map, "first", "renamed");
    }
    let treasure = world.object(A, "treasure");
    world.edit(|project| project.execute(history(0), Set::text(treasure, "TreasurePartName", "gone")));
    for ignores in [false, true] {
        world.settings(|settings| settings.MapEditor_IgnoreSaveExceptions = ignores);
        let error = unload(&world, &[A, B], Some("Save")).unwrap_err();
        assert!(error.message.starts_with(&format!("{A} still has unsaved changes after saving")), "{error}");
        assert_eq!(error.details.is_some_and(|details| details.contains("\"gone\"")), !ignores);
        assert_eq!(world.states(0), "m10 Open 0, m11 Open 0");
    }
    // The other one was saved, and only the edits of the first are lost
    assert_eq!(unload(&world, &[A, B], None).unwrap()["unsaved"], json!([A]));

    // It is the map that stays, whichever of its files can't be written
    world.edit(|project| project.undo(history(0)));
    let light = world.map(A, |map| map.objects()[6]);
    world.edit(|project| project.execute(history(0), Set::text(light, "Name", "lamp")));
    world.gate.broken.lock().insert(A.to_owned(), Broken::Write);
    world.settings(|settings| settings.MapEditor_IgnoreSaveExceptions = false);
    let error = unload(&world, &[A, B], Some("Save")).unwrap_err();
    assert!(error.message.starts_with(&format!("{A} still has unsaved changes after saving")), "{error}");
    assert_eq!(error.details.as_deref(), Some("the disk is full"));
    assert_eq!(unload(&world, &[A, B], Some("Discard")).unwrap(), done());
}

#[test]
fn nothing_of_an_unloaded_map_is_left() {
    let world = World::small();
    world.open_all(&[A, B]);
    let objects = [(A, "first"), (B, "first")].map(|(map, name)| world.object(map, name));
    let model = world.map(A, |map| map.models()[0]);
    world.edit(|project| select(project, 0, &[objects[0], model, objects[1]], SelectMode::Replace));
    assert_eq!((world.picked(0).as_deref(), world.selected(0).len()), (Some(A), 3));
    world.rename(A, "first", "a1");
    world.rename(B, "first", "b1");
    world.rename(A, "a1", "a2");
    let steps = || world.read(|project| project.steps(history(0)).undo.len());
    assert_eq!(steps(), 3);
    let dropped = format!("Unloading {A} removed the 2 steps");
    let before = logged(&dropped);
    unload(&world, &[A], Some("Discard")).unwrap();
    // The map of what is still selected is shown now
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(B), vec![objects[1]]));
    assert_eq!((steps(), logged(&dropped) - before), (1, 1));
    world.edit(|project| project.undo(history(0)));
    assert_eq!(world.object(B, "first"), objects[1]);
    assert!(world.read(|project| project.parts.get::<MapSession>().unwrap().map_of(objects[0]).is_err()));
    // A map that is picked stays so when another one goes
    world.edit(|project| MapViews::update(project, 0, |view| view.show_map(Some(C))));
    unload(&world, &[B], None).unwrap();
    assert_eq!(world.picked(0).as_deref(), Some(C));
}

#[test]
fn a_map_that_is_loading_is_not_unloaded() {
    let world = World::small();
    world.gate.hold(&[A]);
    [A, B, C].iter().for_each(|map| world.request(0, map, false));
    world.gate.wait_for(A);
    // One that waits is taken out of the queue, and the page hears of it
    world.events.lock().clear();
    assert_eq!(unload(&world, &[B], None).unwrap(), done());
    assert_eq!(world.states(0), "m10 Loading 0, m12 Queued 0");
    let queue_changed = ViewChanged { project: world.id, editor: "map".into(), view: 0, change: ViewChange::Active };
    assert!(world.events.lock().contains(&Event::ViewChanged(queue_changed)));
    let error = unload(&world, &[A, C], None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    assert!(error.message.starts_with(&format!("{A} is still loading")), "{error}");
    assert_eq!(world.states(0), "m10 Loading 0, m12 Queued 0");
    world.gate.release(A);
    world.finish_loads();
    assert_eq!(world.states(0), "m10 Open 0, m12 Open 0");
}

#[test]
fn unloading_waits_for_a_save() {
    let world = World::new(ProjectType::ER, &[(A, &small_map())], &[FileKind::MSB]);
    world.open(A);
    world.rename(A, "first", "renamed");
    world.gate.hold(&[A]);
    std::thread::scope(|scope| {
        let save = scope.spawn(|| world.editor().save(&world.cx(), SaveScope::All).unwrap());
        while !world.gate.done.lock().iter().any(|line| line.starts_with("write with")) {
            std::thread::yield_now();
        }
        let unloading = scope.spawn(|| unload(&world, &[A], None).unwrap());
        // Long enough for it to go wrong
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(world.is_open(A) && !unloading.is_finished());
        world.gate.release(A);
        assert_eq!(save.join().unwrap().saved, [A]);
        // Saved now, so there is nothing to ask
        assert_eq!(unloading.join().unwrap(), done());
    });
    assert!(!world.is_open(A));
}

#[test]
fn all_maps_are_unloaded_when_the_user_agrees() {
    let world = World::small();
    let unload_all =
        |answer: Option<&str>| world.call("map/unload-all", json!({ "view": 0, "answer": answer })).unwrap();
    assert_eq!(unload_all(None), done());
    let second = world.edit(MapViews::open);
    world.request(second, B, false);
    world.open(A);
    assert_eq!(
        unload_all(None),
        json!({ "kind": "Ask", "title": "Confirm", "text": "Unload all maps?", "unsaved": [] })
    );
    world.rename(A, "first", "renamed");
    assert_eq!(unload_all(None)["unsaved"], json!([A]));

    // What loads goes on, and what waits in this view doesn't
    world.gate.hold(&[C]);
    world.request(0, C, false);
    world.gate.wait_for(C);
    world.edit(|project| MapViews::update(project, 0, |view| view.show_map(Some(A))));
    assert_eq!(unload_all(Some("Discard")), done());
    assert_eq!((world.states(0).as_str(), world.picked(0)), ("m12 Loading 0", None));
    world.gate.hold(&[B]);
    world.request(0, A, false);
    world.request(second, B, false);
    world.gate.wait_for(B);
    assert_eq!(unload_all(None), done());
    world.gate.release(B);
    world.gate.release(C);
    world.finish_loads();
    assert_eq!(world.states(0), "m11 OpenElsewhere 1, m12 Open 0");
}

#[test]
fn a_view_is_closed_with_its_maps() {
    let world = World::small();
    world.open(A);
    let close =
        |view: u32, answer: Option<&str>| world.call("map/close-view", json!({ "view": view, "answer": answer }));
    world.rename(A, "first", "renamed");
    // Before a question about what is unsaved
    assert_eq!(close(0, None).unwrap_err().code, ErrorCode::Refused);
    assert!(world.is_open(A));
    let second = world.call("map/open-view", json!(null)).unwrap().as_u64().unwrap() as u32;
    world.gate.hold(&[B]);
    world.request(second, B, true);
    world.gate.wait_for(B);
    // Any load stops it, also that of another view
    world.call("map/open-view", json!(null)).unwrap();
    for view in [second, 2] {
        let error = close(view, None).unwrap_err();
        assert_eq!(error.code, ErrorCode::Refused);
        assert!(error.message.starts_with("This view is still loading maps"), "{error}");
    }
    world.gate.release(B);
    world.finish_loads();

    assert_eq!(close(2, None).unwrap(), done());

    let object = world.object(B, "first");
    world.edit(|project| project.execute(history(second), Set::text(object, "Name", "renamed")));
    let asked = close(second, None).unwrap();
    assert_eq!(asked["unsaved"], json!([B]));
    assert!(asked["text"].as_str().unwrap().starts_with("This view has maps with unsaved changes: m11_00_00_00.\n"));
    let root = world.map(B, OpenMap::root);
    let views = || world.call("map/views", json!(null)).unwrap();
    let first = json!({ "view": 0, "isActive": false, "map": null, "objects": [] });
    let shown = json!({ "view": second, "isActive": true, "map": B, "objects": [root] });
    assert_eq!(views(), json!([first, shown]));
    world.call("map/activate-view", json!({ "view": 0 })).unwrap();
    assert_eq!(close(second, Some("Discard")).unwrap(), done());
    assert_eq!(views(), json!([{ "view": 0, "isActive": true, "map": null, "objects": [] }]));
    assert_eq!(world.states(0), "m10 Open 0");
    assert_eq!(world.read(|project| project.steps(history(second)).undo.len()), 0);
    assert_eq!(close(second, None).unwrap_err().code, ErrorCode::NotFound);
    // The number is free again, and nothing of the old view is in the new one
    assert_eq!(world.edit(MapViews::open), second);
    assert_eq!((world.picked(second), world.selected(second)), (None, vec![]));
}

// ---- What others read and change ----

#[test]
fn a_snapshot_is_made_once_for_a_version() {
    let world = World::small();
    let open_maps = world.host.shared.service::<dyn OpenMaps>().unwrap().clone();
    let read = |map: &str| world.read(|project| open_maps.read(project, map));
    assert!(read(A).is_none());
    let doc = world.open(A);
    let version = || world.read(|project| project.documents().version(doc).unwrap());
    let first = read(A).unwrap();
    assert!(Arc::ptr_eq(&first, &read(A).unwrap()));
    assert_eq!((first.map.as_str(), first.version), (A, version()));
    let names = |data: &[u8]| {
        let map = read_map(ProjectType::ER, data);
        sb_maps::read::entries(map.regions()).map(|entry| entry.name().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(names(&first.bytes), ["first", "second"]);
    world.rename(A, "first", "renamed");
    let second = read(A).unwrap();
    assert_eq!(
        (names(&second.bytes).as_slice(), second.version),
        (&["renamed".into(), "second".into()][..], version())
    );
    assert!(second.version > first.version);
    // What a save writes
    world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert!(read(A).unwrap().bytes == world.written(ProjectType::ER, A));
    unload(&world, &[A], None).unwrap();
    assert!(read(A).is_none());
}

#[test]
fn searches_get_the_entries_of_open_maps() {
    let world = World::small();
    let second = world.edit(MapViews::open);
    world.open(A);
    world.request(second, B, false);
    world.finish_loads();
    world.rename(A, "second", "renamed");

    let check = |maps: &dyn EditorMaps, here: &[&str], states: [OpenState; 3]| {
        assert_eq!(maps.open_maps().iter().map(|map| map.name.as_str()).collect::<Vec<_>>(), here);
        assert_eq!([A, B, C].map(|map| maps.state(map)), states);
        let mut found = Vec::new();
        let was_read = maps.with_entries(A, &mut |entries| {
            for entry in entries {
                found.push((entry.category, entry.id, entry.object.name().to_owned()));
            }
        });
        assert_eq!(was_read, here.contains(&A));
        assert!(!maps.with_entries(C, &mut |_| panic!("it is closed")));
        found
    };
    use OpenState::{Closed, Elsewhere, Here};
    let mut all = Vec::new();
    for (view, here, states) in [
        (Some(0), &[A][..], [Here, Elsewhere, Closed]),
        (Some(second), &[B], [Elsewhere, Here, Closed]),
        (None, &[A, B], [Here, Here, Closed]),
    ] {
        let held = world.read(|project| check(&HeldMaps::new(project.parts.get().unwrap(), view), here, states));
        assert_eq!(held, check(&TaskMaps::new(&world.cx(), view), here, states));
        all.push(held);
    }
    assert_eq!((all[1].len(), &all[0]), (0, &all[2]));
    let expected = [
        (Category::Part, "c0000_9000"),
        (Category::Part, "AEG001_001_9000"),
        (Category::Part, "AEG001_001_9001"),
        (Category::Region, "first"),
        (Category::Region, "renamed"),
        (Category::Event, "treasure"),
    ];
    // The lights of the bank are no entries
    assert_eq!(all[0], expected.map(|(category, name)| (category, world.object(A, name), name.to_owned())));

    // A task that outlives the editor finds nothing
    let maps = TaskMaps::new(&world.cx(), None);
    world.edit(|project| {
        world.editor().unload(project);
        Ok(())
    });
    assert_eq!((maps.state(A), maps.open_maps().len(), maps.with_entries(A, &mut |_| ())), (Closed, 0, false));
}

#[test]
fn a_map_is_placed_without_a_change_of_its_files() {
    let world = World::small();
    let doc = world.open(A);
    let place = |map: DocId, x: f32| {
        let (position, rotation) = (Vector3 { x, y: 2.0, z: 3.0 }, Vector3 { x: 0.0, y: 90.0, z: 0.0 });
        let node = Node { name: "other".into(), position, rotation, ..Node::default() };
        world.try_edit(|project| project.parts.get_mut::<MapSession>()?.place(map, node))
    };
    let before = world.map(A, OpenMap::changes);
    place(doc, 1.0).unwrap();
    let field = |name: &str| {
        world.map(A, |map| sb_fields::get(map.fields(map.root()).unwrap(), name).map(|value| value.to_owned())).unwrap()
    };
    assert_eq!(field("Position"), Value::Vector3(Vector3 { x: 1.0, y: 2.0, z: 3.0 }));
    assert_eq!(
        (field("Rotation"), field("Name")),
        (Value::Vector3(Vector3 { x: 0.0, y: 90.0, z: 0.0 }), Value::String(A.into()))
    );
    // Those who draw the map see that it is another
    assert!(world.map(A, OpenMap::changes) > before);
    assert_eq!((world.is_unsaved(doc), world.read(|project| project.steps(history(0)).undo.len())), (false, 0));
    unload(&world, &[A], None).unwrap();
    assert_eq!(place(doc, 5.0).unwrap_err().code, ErrorCode::NotFound);
}

// ---- Links ----

#[test]
fn links_load_maps_and_select_objects() {
    // The first object that has the id is neither an enemy nor a region
    let mut map = read_map(ProjectType::ER, &small_map());
    let kind = map.parts().kinds().iter().position(|kind| kind.name == "MapPiece").unwrap();
    let mut piece = ObjectValue::new(map.parts().describe_kind(kind).unwrap());
    for (field, name) in [("Name", "m000000_0000"), ("ModelName", "m000000")] {
        sb_fields::set(&mut piece, field, Value::String(name.to_owned())).unwrap();
    }
    assert!(sb_maps::read::set_entity_id(&mut piece, 700));
    map.parts_mut().insert(0, &piece).unwrap();
    let named = "m000000_0000/bridge/Region";
    sb_fields::set(&mut piece, "Name", Value::String(named.to_owned())).unwrap();
    map.parts_mut().insert(1, &piece).unwrap();
    map.rebuild_models(A);
    let world = World::new(ProjectType::ER, &[(A, &map.to_bytes().unwrap())], &[]);
    let go = |command: &str| {
        let command: Vec<_> = command.split('/').collect();
        world.try_edit(|project| world.editor().navigate(project, &command))
    };
    let selected = |name: &str| assert_eq!(world.selected(0), [world.object(A, name)], "{name}");
    // Without the map there is no root to select
    go(&format!("select/{A}")).unwrap();
    assert_eq!(world.states(0), "");
    go(&format!("load/{A}")).unwrap();
    world.finish_loads();
    let root = world.map(A, OpenMap::root);
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(A), vec![root]));

    go(&format!("select/{A}/second")).unwrap();
    selected("second");
    go(&format!("load/{A}")).unwrap();
    assert_eq!(world.selected(0), [root]);
    go(&format!("select/{A}/first/Region")).unwrap();
    selected("first");
    go(&format!("select/{A}/{named}/Part")).unwrap();
    selected(named);
    assert_eq!(go(&format!("select/{A}/{named}/Region")).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(go(&format!("select/{A}/first/Part")).unwrap_err().code, ErrorCode::NotFound);
    // Not a kind, so any will do
    go(&format!("select/{A}/treasure/Something")).unwrap();
    selected("treasure");
    // Several objects have this id
    for (kind, name) in [("region", "second"), ("enemy", "c0000_9000"), ("asset", "m000000_0000")] {
        go(&format!("idselect/{kind}/{A}/700")).unwrap();
        selected(name);
    }
    // No enemy has it, but something else does
    go(&format!("idselect/enemy/{A}/800")).unwrap();
    selected("first");
    let error = go(&format!("idselect/enemy/{A}/801")).unwrap_err();
    assert_eq!(error.message, format!("Could not find entity ID 801 in {A}."));
    selected("first");

    for wrong in ["load", "load/", "idselect", "idselect/enemy", "idselect/enemy/m10_00_00_00/x", "placebase"] {
        assert_eq!(go(wrong).unwrap_err().code, ErrorCode::Invalid, "{wrong}");
    }
    assert_eq!(go(&format!("idselect/enemy/{A}/0")).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(go("propsearch").unwrap_err().code, ErrorCode::Unsupported);
    assert_eq!(go("select/m99_00_00_00/first").unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_link_waits_until_nothing_loads() {
    let world = World::small();
    let go = |command: &str| {
        let command: Vec<_> = command.split('/').collect();
        world.edit(|project| world.editor().navigate(project, &command));
    };
    world.gate.hold(&[A, B]);
    go(&format!("select/{A}/c0000_9000"));
    world.gate.wait_for(A);
    // Another map is loading, so the link loads its own later. Only the last link counts
    go(&format!("idselect/region/{B}/700"));
    assert_eq!(world.states(0), "m10 Loading 0");
    world.gate.release(A);
    world.gate.wait_for(B);
    assert_eq!((world.picked(0), world.selected(0)), (None, vec![]));
    world.gate.release(B);
    world.finish_loads();
    assert_eq!((world.picked(0).as_deref(), world.selected(0)), (Some(B), vec![world.object(B, "second")]));

    // Links go to the view that has the map, and else to the active one
    let second = world.edit(MapViews::open);
    go(&format!("select/{A}/first"));
    assert_eq!((world.selected(0), world.selected(second)), (vec![world.object(A, "first")], vec![]));
    assert_eq!(world.read(|p| p.parts.get::<MapViews>().unwrap().active()), 0);
    world.edit(|p| MapViews::activate(p, second));
    go(&format!("select/{C}/first"));
    world.finish_loads();
    assert_eq!(world.selected(second), [world.object(C, "first")]);

    // It isn't loaded again and again when it can't be found
    unload(&world, &[C], None).unwrap();
    let missing = format!("Could not find \"nobody\" in {C}.");
    let before = logged(&missing);
    go(&format!("select/{C}/nobody"));
    world.finish_loads();
    assert_eq!((logged(&missing) - before, world.states(second).contains("m12 Open 1")), (1, true));
}

#[test]
fn restoring_a_saved_slot_preserves_an_incoming_map_jump() {
    let world = World::small();
    world.gate.hold(&[A, B]);
    let active = || world.read(|p| p.parts.get::<MapViews>().unwrap().active());
    world.edit(|p| navigate(p, &["select", A, "first"]));
    world.gate.wait_for(A);
    let restored = world.call("map/restore-view", json!(null)).unwrap();
    world.gate.release(A);
    world.finish_loads();
    assert_eq!(restored, 1);
    assert_eq!(active(), 0);
    let first = world.object(A, "first");
    assert_eq!(world.selected(0), [first]);
    assert!(world.selected(1).is_empty());

    // A view added by hand still takes focus and supersedes the pending jump.
    world.edit(|p| navigate(p, &["idselect", "region", B, "700"]));
    world.gate.wait_for(B);
    let opened = world.call("map/open-view", json!(null)).unwrap();
    world.gate.release(B);
    world.finish_loads();
    assert_eq!(opened, 2);
    assert_eq!(active(), 2);
    assert_eq!(world.selected(0), [first]);
}

#[test]
fn a_queued_jump_survives_an_automatic_load_but_yields_to_a_new_selection() {
    let world = World::small();
    world.gate.hold(&[A, B]);
    world.request(0, A, true);
    world.gate.wait_for(A);
    world.edit(|p| navigate(p, &["select", A, "first"]));
    world.gate.release(A);
    world.finish_loads();
    assert_eq!(world.selected(0), [world.object(A, "first")]);

    world.edit(|p| navigate(p, &["idselect", "region", B, "700"]));
    world.gate.wait_for(B);
    let chosen = world.object(A, "second");
    world.call("map/select", json!({"view":0, "objects":[chosen], "mode":"Replace"})).unwrap();
    world.gate.release(B);
    world.finish_loads();
    assert_eq!(world.selected(0), [chosen]);
    assert_eq!(world.picked(0).as_deref(), Some(A));
    assert!(world.states(0).contains("m11 Open 0"));

    let clear = || world.call("map/select", json!({"view":0, "objects":[], "mode":"Replace"})).unwrap();
    clear();
    world.gate.hold(&[C]);
    world.edit(|p| navigate(p, &["select", C, "first"]));
    world.gate.wait_for(C);
    clear();
    world.gate.release(C);
    world.finish_loads();
    assert!(world.selected(0).is_empty());
}

#[test]
fn objects_are_revealed_in_the_view_of_their_map() {
    let world = World::small();
    let second = world.edit(MapViews::open);
    world.open_all(&[A, B]);
    let [a, b] = [A, B].map(|map| world.object(map, "first"));
    let reveal = |view: u32, objects: &[u32]| {
        world.edit(|project| {
            world.editor().reveal(project, view, objects);
            Ok(())
        });
    };
    reveal(0, &[b, a]);
    assert_eq!((world.selected(0), world.picked(0).as_deref()), (vec![b, a], Some(B)));
    // An undo of the view that shows them doesn't select them in another one, and gone ones are left out
    reveal(second, &[a]);
    reveal(7, &[a]);
    assert!(world.selected(second).is_empty());
    unload(&world, &[B], None).unwrap();
    reveal(0, &[b, a]);
    assert_eq!((world.selected(0), world.picked(0).as_deref()), (vec![a], Some(A)));
}

#[test]
fn the_editor_is_there_for_every_game_unless_it_is_off() {
    let world = World::small();
    let mut descriptor = world.read(|project| project.parts.get::<ProjectModel>().unwrap().descriptor.clone());
    for game in ProjectType::GAMES {
        descriptor.project_type = game;
        assert_eq!(world.editor().available(&descriptor), Availability::Available, "{game:?}");
    }
    descriptor.enable_map_editor = false;
    assert_eq!(world.editor().available(&descriptor), Availability::Off);
}

// ---- Community names and groups ----

/// Both maps have a named light and a named asset, which is in a group.
fn world_with_lists() -> World {
    let map = small_map();
    let world =
        World::new(ProjectType::ER, &[A, B].map(|name| (name, map.as_slice())), &[FileKind::AIP, FileKind::MSB]);
    let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
    let mut data = MapData::load(ProjectType::ER, &files, &sb_project::vfs::english()).0;
    for map in [A, B] {
        data.object_names.set(map, "AEG001_001_9000", "Barrel");
        data.object_names.set(map, "light", "Lamp");
        let objects = vec!["AEG001_001_9000".to_owned()];
        data.groups.add(map, MapGroupEntry { guid: map.into(), objects, ..MapGroupEntry::default() });
    }
    world.edit(|project| {
        project.parts.insert(data);
        Ok(())
    });
    world.open_all(&[A, B]);
    world
}

impl World {
    /// As the user renames an object, with all that follows.
    fn rename_with_lists(&self, map: &str, name: &str, to: &str) {
        let object = self.object(map, name);
        self.edit(|project| rename(project, vec![(object, to.to_owned())], true)?.unwrap().run(project).map(drop));
    }

    fn community_name(&self, map: &str, key: &str, name: &str) -> Result<()> {
        let object = self.object(map, key);
        self.call("map/properties/community-name", json!({ "object": object, "name": name })).map(drop)
    }

    fn set_group_member(&self, map: &str, object: &str) {
        self.edit(|project| {
            ed_map::actions::change_groups(project, |groups| {
                groups.maps.get_mut(map).unwrap().groups[0].objects = vec![object.to_owned()];
            })
        });
    }

    /// The names of the objects in the group of each map, as they are now and in the file.
    fn groups(&self) -> [Option<[String; 2]>; 2] {
        let of = |groups: &MapGroupsList| [A, B].map(|map| groups.of(map)[0].objects.join(" "));
        let now = self.read(|project| of(&project.parts.get::<MapData>().unwrap().groups));
        let file = fs::read(self.folder.join("project/.smithbox/MSB/Map Groups.json")).ok();
        [Some(now), file.map(|data| of(&serde_json::from_slice(&data).unwrap()))]
    }

    fn name_lists(&self, map: &str) -> [Option<MapObjectNames>; 2] {
        let names = self.read(|project| project.parts.get::<MapData>().unwrap().object_names.of(map).cloned()).unwrap();
        let file = fs::read(self.folder.join("project").join(names.path().unwrap().as_str().trim_start_matches('/')));
        [Some(names), file.ok().map(|data| serde_json::from_slice(&data).unwrap())]
    }

    /// The object that has a community name, as it is now and in the file.
    fn named(&self, map: &str, name: &str) -> [Option<String>; 2] {
        let of = |names: &MapObjectNames| {
            names.entries.iter().find(|entry| entry.name == name).map(|entry| entry.id.clone()).unwrap_or_default()
        };
        self.name_lists(map).map(|names| names.as_ref().map(of))
    }
}

fn both(first: &str, second: &str) -> Option<[String; 2]> {
    Some([first.to_owned(), second.to_owned()])
}

#[test]
fn names_and_groups_are_saved_with_their_map() {
    let world = world_with_lists();
    let old = "AEG001_001_9000";
    world.rename_with_lists(A, old, "first_a");
    world.rename_with_lists(B, old, "first_b");
    assert_eq!(world.groups(), [both("first_a", "first_b"), None]);
    assert_eq!(world.named(A, "Barrel"), [Some("first_a".into()), None]);

    // The file of the groups is that of all maps, and has the other as it was
    let report = world.call("map/save", json!({ "maps": [A] })).unwrap();
    assert_eq!(report, json!({ "saved": [A], "failed": [], "warnings": [] }));
    assert_eq!(world.groups(), [both("first_a", "first_b"), both("first_a", old)]);
    assert_eq!(world.named(A, "Barrel"), [Some("first_a".into()), Some("first_a".into())]);
    assert_eq!(world.named(B, "Barrel"), [Some("first_b".into()), None]);

    // Closed without saving, a map has the names of its file again. What is saved stays
    unload(&world, &[A, B], Some("Discard")).unwrap();
    assert_eq!(world.groups(), [both("first_a", old), both("first_a", old)]);
    assert_eq!(world.named(B, "Barrel"), [Some(old.into()), None]);
    assert_eq!(world.named(A, "Barrel")[0], Some("first_a".into()));

    // An undo after a save is a change again
    world.open(B);
    world.rename_with_lists(B, old, "second");
    world.call("map/save", json!({ "maps": [B] })).unwrap();
    world.edit(|project| project.undo(history(0)));
    assert_eq!(world.groups(), [both("first_a", old), both("first_a", "second")]);
    world.call("map/save", json!({ "maps": [B] })).unwrap();
    assert_eq!(world.groups(), [both("first_a", old), both("first_a", old)]);
    assert_eq!(world.named(B, "Barrel"), [Some(old.into()), Some(old.into())]);
}

#[test]
fn direct_community_names_survive_discard_without_publishing_unrelated_renames() {
    let world = world_with_lists();
    let old = "AEG001_001_9000";
    let mut original = world.edit(|project| {
        let names = &mut project.parts.get_mut::<MapData>()?.object_names;
        let mut file = names.of(A).unwrap().clone();
        let mut duplicate = file.entries[0].clone();
        duplicate.name = "Older label".into();
        duplicate.unknown.insert("Future".into(), json!({"keep":true}));
        file.entries.insert(0, duplicate);
        names.restore(file.clone());
        Ok(file)
    });
    world.rename_with_lists(A, old, "moved");
    world.community_name(A, "first", "Garden").unwrap();
    original.set("first", "Garden");
    assert_eq!(world.name_lists(A)[1].as_ref(), Some(&original));
    assert_eq!(world.named(A, "Barrel"), [Some("moved".into()), Some(old.into())]);
    assert_eq!(world.named(A, "Garden"), [Some("first".into()), Some("first".into())]);
    assert_eq!(world.named(B, "Barrel"), [Some(old.into()), None]);
    assert!(world.is_unsaved(world.doc(A)));
    assert!(world.groups()[1].is_none());

    unload(&world, &[A], Some("Discard")).unwrap();
    assert_eq!(world.name_lists(A), [Some(original.clone()), Some(original)]);
    assert_eq!(world.named(A, "Barrel"), [Some(old.into()), Some(old.into())]);
    assert_eq!(world.named(A, "Garden"), [Some("first".into()), Some("first".into())]);
    world.open(A);
    world.community_name(A, "first", "").unwrap();
    assert_eq!(world.named(A, "Garden"), [Some(String::new()), Some(String::new())]);
    assert!(!world.is_unsaved(world.doc(A)));
}

#[test]
fn direct_community_names_follow_a_pending_rename_through_undo_and_save() {
    let world = world_with_lists();
    let old = "AEG001_001_9000";
    world.rename_with_lists(A, old, "moved");
    world.community_name(A, "moved", "Cask").unwrap();
    assert_eq!(world.named(A, "Cask"), [Some("moved".into()), None]);
    world.edit(|project| project.undo(history(0)));
    assert_eq!(world.named(A, "Barrel"), [Some("moved".into()), None]);
    world.edit(|project| project.redo(history(0)));
    world.call("map/save", json!({ "maps": [A] })).unwrap();
    assert_eq!(world.named(A, "Cask"), [Some("moved".into()), Some("moved".into())]);
    assert!(!world.is_unsaved(world.doc(A)));
}

#[test]
fn discarding_a_concurrent_rename_returns_to_the_alias_file_just_saved() {
    let world = world_with_lists();
    world.rename_with_lists(A, "AEG001_001_9000", "saved");
    world.gate.loads.lock().arrived.clear();
    world.gate.hold(&[A]);
    std::thread::scope(|scope| {
        let save = scope.spawn(|| world.editor().save(&world.cx(), SaveScope::All).unwrap());
        world.gate.wait_for(A);
        world.rename_with_lists(A, "saved", "later");
        world.gate.release(A);
        assert_eq!(save.join().unwrap().saved, [A]);
    });
    assert_eq!(world.named(A, "Barrel"), [Some("later".into()), Some("saved".into())]);
    world.community_name(A, "first", "Garden").unwrap();
    unload(&world, &[A], Some("Discard")).unwrap();
    assert_eq!(world.named(A, "Barrel"), [Some("saved".into()), Some("saved".into())]);
    assert_eq!(world.named(A, "Garden"), [Some("first".into()), Some("first".into())]);
    let [live, disk] = world.name_lists(A);
    assert_eq!(live, disk);
}

#[test]
fn first_community_name_waits_for_an_unsaved_key() {
    let world = world_with_lists();
    world.rename_with_lists(A, "first", "east");
    world.community_name(A, "east", "Garden").unwrap();
    assert_eq!(world.named(A, "Garden"), [Some("east".into()), None]);
    unload(&world, &[A], Some("Discard")).unwrap();
    assert_eq!(world.named(A, "Garden"), [Some(String::new()), None]);

    world.open(A);
    world.rename_with_lists(A, "first", "west");
    world.call("map/save", json!({ "maps": [A] })).unwrap();
    world.community_name(A, "west", "Park").unwrap();
    assert_eq!(world.named(A, "Park"), [Some("west".into()), Some("west".into())]);
    assert!(!world.is_unsaved(world.doc(A)));
}

#[test]
fn direct_community_names_allow_unrelated_edits_while_writing() {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    let world = world_with_lists();
    let old = "AEG001_001_9000";
    let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
    let (started, writing) = channel();
    let (finish, released) = channel();
    let released = Mutex::new(released);
    let timeout = Duration::from_secs(10);
    files.before_write(move |_| {
        started.send(()).unwrap();
        released.lock().recv_timeout(timeout).map_err(|_| AppError::invalid("Project locked during write"))
    });
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| world.community_name(A, "first", "Garden"));
        writing.recv_timeout(timeout).unwrap();
        let id = world.object(A, "first");
        let blocked =
            world.try_edit(|project| rename(project, vec![(id, "east".to_owned())], true)?.unwrap().run(project));
        world.rename_with_lists(A, old, "moved");
        finish.send(()).unwrap();
        writer.join().unwrap().unwrap();
        assert!(blocked.is_err());
    });
    assert_eq!(world.named(A, "Barrel"), [Some("moved".into()), Some(old.into())]);
    assert_eq!(world.named(A, "Garden"), [Some("first".into()), Some("first".into())]);
    world.rename_with_lists(A, "first", "east");
    assert_eq!(world.named(A, "Garden"), [Some("east".into()), Some("first".into())]);
}

#[test]
fn direct_community_names_are_published_only_after_a_successful_write() {
    let world = world_with_lists();
    let old = "AEG001_001_9000";
    let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
    files.before_write(|_| Err(AppError::invalid("Names file is locked")));
    assert!(world.community_name(A, old, "Cask").is_err());
    assert_eq!(world.named(A, "Barrel"), [Some(old.into()), None]);
    files.before_write(|_| Ok(()));
    world.community_name(A, old, "Cask").unwrap();
    assert_eq!(world.named(A, "Cask"), [Some(old.into()), Some(old.into())]);
    assert!(!world.is_unsaved(world.doc(A)));
}

#[test]
fn save_all_keeps_selection_groups_from_every_map() {
    let world = world_with_lists();
    world.set_group_member(A, "first");
    world.rename_with_lists(B, "AEG001_001_9000", "renamed_b");
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert!(report.failed.is_empty());
    assert_eq!(report.saved, [A, B]);
    assert_eq!(world.groups(), [both("first", "renamed_b"), both("first", "renamed_b")]);
    assert!(!world.is_unsaved(world.doc(A)) && !world.is_unsaved(world.doc(B)));
}

#[test]
fn save_all_keeps_selection_groups_from_successful_writes_through_failure_and_retry() {
    for failed in [0, 1] {
        let world = world_with_lists();
        let old = "AEG001_001_9000";
        world.set_group_member(A, "first");
        world.set_group_member(B, "light");
        let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
        let writes = AtomicU32::new(0);
        files.before_write(move |files| {
            if files.iter().any(|(path, _)| path.file_name() == "Map Groups.json")
                && writes.fetch_add(1, Relaxed) == failed
            {
                return Err(AppError::invalid("Groups file is locked"));
            }
            Ok(())
        });
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        let (retry, saved, on_disk) = if failed == 0 { (A, B, both(old, "light")) } else { (B, A, both("first", old)) };
        assert_eq!(report.saved, [saved]);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].name, retry);
        assert_eq!(world.groups(), [both("first", "light"), on_disk]);
        assert!(world.is_unsaved(world.doc(retry)) && !world.is_unsaved(world.doc(saved)));

        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!(report.saved, [retry]);
        assert!(report.failed.is_empty());
        assert_eq!(world.groups(), [both("first", "light"), both("first", "light")]);
        assert!(!world.is_unsaved(world.doc(A)) && !world.is_unsaved(world.doc(B)));
    }
}

#[test]
fn save_all_keeps_selection_groups_at_the_reviewed_revision_during_a_concurrent_edit() {
    let world = world_with_lists();
    world.set_group_member(A, "first");
    world.set_group_member(B, "light");
    world.gate.loads.lock().arrived.clear();
    world.gate.hold(&[B]);
    std::thread::scope(|scope| {
        let save = scope.spawn(|| world.editor().save(&world.cx(), SaveScope::All).unwrap());
        world.gate.wait_for(B);
        // A has already written its snapshot, and B has yet to update the shared file.
        world.set_group_member(A, "light");
        world.gate.release(B);
        assert_eq!(save.join().unwrap().saved, [A, B]);
    });
    assert_eq!(world.groups(), [both("light", "light"), both("first", "light")]);
    assert!(world.is_unsaved(world.doc(A)) && !world.is_unsaved(world.doc(B)));
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.saved, [A]);
    assert_eq!(world.groups(), [both("light", "light"), both("light", "light")]);
}

#[test]
fn a_save_that_fails_leaves_the_names_for_the_next_one() {
    let world = world_with_lists();
    let old = "AEG001_001_9000";
    world.rename_with_lists(A, old, "first_a");
    world.gate.broken.lock().insert(A.into(), Broken::WithMsb);
    let report = world.call("map/save", json!({ "maps": [A] })).unwrap();
    assert_eq!(report["failed"].as_array().unwrap().len(), 1);
    assert_eq!(world.groups(), [both("first_a", old), None]);
    assert!(world.is_unsaved(world.doc(A)));
    world.gate.broken.lock().clear();

    // A file that can't be written keeps the map unsaved
    let folder = world.folder.join("project/.smithbox/MSB/Map Groups.json");
    fs::create_dir_all(&folder).unwrap();
    let report = world.call("map/save", json!({ "maps": [A] })).unwrap();
    assert_eq!(report["failed"].as_array().unwrap().len(), 1, "{report}");
    assert!(world.is_unsaved(world.doc(A)));
    fs::remove_dir(&folder).unwrap();

    world.call("map/save", json!({ "maps": [A] })).unwrap();
    assert_eq!(world.groups(), [both("first_a", old), both("first_a", old)]);
    assert!(!world.is_unsaved(world.doc(A)));
}

#[test]
fn the_name_of_a_light_is_saved_without_the_msb() {
    let world = world_with_lists();
    let before = world.written(ProjectType::ER, A);
    world.rename_with_lists(A, "light", "torch");
    assert!(!world.is_unsaved(world.doc(A)));
    let report = world.call("map/save", json!({ "maps": [A] })).unwrap();
    assert_eq!(report["failed"], json!([]));
    assert_eq!(world.named(A, "Lamp"), [Some("torch".into()), Some("torch".into())]);
    assert_eq!(world.groups()[1], None);
    assert!(world.written(ProjectType::ER, A) == before);
    assert!(world.read(|project| project.documents().unsaved("map").next().is_none()));
}
