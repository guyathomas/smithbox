//! `tests/fixtures/bank` is made by `parity-app/Generators/HavokBankFiles.cs`: a small project of Sekiro, and what C# saves
//! after lists of commands.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_havok::bank::{
    binder_status, export, load_original, open_binder, open_file, refresh_statuses, set_object_name, Category,
    Clipboard, FileChange, From, HavokBank, HavokEditor, Source, BEHAVIOR, HAVOK,
};
use ed_havok::doc_model::{Draft, HavokAction, HavokDocs, Place};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, Bxf4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_havok::{profile, HavokDocument, Value};
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, ProjectFiles, VfsPath};
use sb_settings::Settings;
use serde::Deserialize;

/// Where the changes of the lists go, and those of the files: C# has no history for what the test does to the files.
const LIST: HistoryId = HistoryId { editor: HAVOK, view: 0 };
const FILE: HistoryId = HistoryId { editor: HAVOK, view: 1 };

const BEHAVIORS: &str = "/chr/c0000.behbnd.dcx";
const CHARACTERS: &str = "/chr/c0000.chrbnd.dcx";
const COLLISIONS: &str = "/map/m10/m10.hkxbhd";
const LOOSE: &str = "/map/m10/h0000.hkx";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    files: BTreeMap<String, String>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    binder: String,
    commands: Vec<String>,
    states: Vec<Vec<String>>,
    statuses: BTreeMap<String, String>,
}

fn fixture() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bank/cases.json");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn path(text: &str) -> VfsPath {
    VfsPath::new(text).unwrap()
}

fn category(binder: &str) -> Category {
    if binder.starts_with("/map") {
        Category::Map_Collision
    } else {
        Category::Character
    }
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("havok-bank-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_havok::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::SDT,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        HavokEditor::Havok.load(&world.cx()).unwrap();
        world
    }

    /// The project of the fixture.
    fn of_fixture() -> Self {
        Self::new(&fixture().files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect())
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &HavokBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<HavokBank>()?))).unwrap()
    }

    fn open(&self, binder: &str) {
        open_binder(&self.cx(), Some(LIST), category(binder), &path(binder)).unwrap();
    }

    /// The first file with that name.
    fn uid(&self, binder: &str, file: &str) -> u32 {
        self.read(|_, bank| bank.binder(&path(binder)).unwrap().find(file).unwrap_or_else(|| panic!("{file}")).uid)
    }

    fn read_files(&self) -> ProjectFiles {
        self.host.read_project(self.id, |project| project.parts.get::<ProjectFiles>().cloned()).unwrap()
    }

    fn names(&self, binder: &str) -> Vec<String> {
        self.read(|_, bank| {
            let binder = bank.binder(&path(binder)).unwrap();
            binder.files(binder.category).map(|entry| entry.name.to_string()).collect()
        })
    }

    /// Opens a file and gives its first variant another name.
    fn rename_variant(&self, uid: u32, name: &str) -> DocId {
        let doc = open_file(&self.cx(), None, uid).unwrap();
        self.edit(|project| {
            let shared = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
            let mut draft = Draft::new(&shared);
            let variant = first_variant(&shared);
            draft.set_field(&variant, "name", name)?;
            let action = HavokAction::new(Description::new("edit"), doc, draft.finish()?);
            project.execute(FILE, Box::new(action)).map(drop)
        });
        doc
    }

    fn change(&self, binder: &str, change: FileChange) -> Result<Vec<u32>> {
        change.execute(&self.cx(), LIST, &path(binder))
    }

    fn save(&self, scope: SaveScope) -> SaveReport {
        HavokEditor::Havok.save(&self.cx(), scope).unwrap()
    }

    fn undo(&self) {
        self.edit(|project| project.undo(LIST).map(drop));
    }

    fn redo(&self) {
        self.edit(|project| project.redo(LIST).map(drop));
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| HavokEditor::Havok.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// The files of a binder of the project on the disk.
    fn saved(&self, binder: &str) -> Vec<BinderFile> {
        let on_disk = |path: &str| fs::read(self.folder.join(format!("project{path}"))).unwrap();
        if binder.ends_with("bhd") {
            let data = binder.replace(".hkxbhd", ".hkxbdt");
            return Bxf4::read(&on_disk(binder), &on_disk(&data)).unwrap().files;
        }
        if binder.contains(".hkx") {
            return vec![BinderFile::new(FileFlags::FLAG1, 0, None, on_disk(binder))];
        }
        let data = on_disk(binder);
        let plain = sb_containers::unwrap_dcx(&data, &Default::default()).unwrap().0;
        Bnd4::from_bytes(&plain).unwrap().files
    }

    /// How the saved files compare with those of the game.
    fn statuses(&self, binder: &str) -> BTreeMap<String, String> {
        let binder = path(binder);
        for _ in 0..2000 {
            let files = self.read_files();
            if self.read(|_, bank| bank.needs_statuses(&files, &binder)) {
                refresh_statuses(&self.cx(), &binder).unwrap();
            }
            let statuses: BTreeMap<_, _> = self.read(|_, bank| {
                let binder = bank.binder(&binder).unwrap();
                let entries = binder.files(binder.category);
                entries.map(|entry| (entry.name.to_string(), bank.status_of(&files, entry.uid))).collect()
            });
            if !statuses.values().any(|status| *status == VanillaStatus::None) {
                return statuses.into_iter().map(|(name, status)| (name, format!("{status:?}"))).collect();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("{binder}: no statuses");
    }

    fn described(&self, binder: &str) -> Vec<String> {
        self.saved(binder).iter().map(describe).collect()
    }

    /// Runs a command of the fixture. The answer is what the generator notes.
    fn run(&self, binder: &str, command: &str, edits: &mut u32) -> Vec<String> {
        let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
        let uids = |names: &str| names.split('|').map(|name| self.uid(binder, name)).collect::<Vec<_>>();
        let change = match verb {
            "edit" => {
                self.rename_variant(self.uid(binder, rest), &format!("edit {edits}"));
                *edits += 1;
                None
            }
            "paste" => {
                let (names, from) = rest.split_once(" from ").unwrap_or((rest, binder));
                open_binder(&self.cx(), None, category(from), &path(from)).unwrap();
                let uids: Vec<_> = names
                    .split('|')
                    .filter_map(|name| self.read(|_, bank| Some(bank.binder(&path(from))?.find(name)?.uid)))
                    .collect();
                // C# also "pastes" names that aren't in the binder, without effect
                (!uids.is_empty())
                    .then(|| FileChange::Paste(self.read(|_, bank| Clipboard::copy(bank, &uids)).unwrap()))
            }
            "delete" => Some(FileChange::Delete(uids(rest))),
            "rename" => {
                let (file, name) = rest.split_once(" to ").unwrap();
                Some(FileChange::Rename { file: self.uid(binder, file), name: name.to_owned() })
            }
            "insert" => Some(FileChange::Insert(rest.split('|').map(|name| (name.to_owned(), vanilla())).collect())),
            "compress" => Some(FileChange::Compress(uids(rest))),
            "recompress" => {
                let (names, kind) = rest.split_once(' ').unwrap();
                Some(FileChange::Recompress(uids(names), serde_json::from_value(kind.into()).unwrap()))
            }
            "undo" => {
                self.undo();
                None
            }
            "redo" => {
                self.redo();
                None
            }
            "save" => {
                let report = self.save(SaveScope::All);
                assert!(report.warnings.is_empty(), "{:?}", report.warnings);
                assert!(self.unsaved().is_empty(), "{:?}", self.unsaved());
                return self.described(binder);
            }
            _ => panic!("{command}"),
        };
        if let Some(change) = change {
            self.change(binder, change).unwrap();
        }
        // C# has one entry for each name
        let mut names = self.names(binder);
        let mut seen = std::collections::HashSet::new();
        names.retain(|name| seen.insert(name.clone()));
        names
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// What the page hears.
#[derive(Default)]
struct Events(parking_lot::Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

impl Events {
    fn of(world: &World) -> Arc<Self> {
        let events = Arc::new(Self::default());
        world.host.subscribe(events.clone());
        events
    }

    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.0.lock())
    }
}

fn first_variant(document: &HavokDocument) -> Place {
    Place::parse(document, document.root, "namedVariants[0]").unwrap()
}

/// The file that the generator inserts.
fn vanilla() -> Vec<u8> {
    let files = fixture().files;
    let binder = sb_containers::decompress(&from_base64(&files[&format!("game{BEHAVIORS}")])).unwrap().0;
    Bnd4::from_bytes(&binder).unwrap().files.swap_remove(0).bytes
}

fn hash(data: &[u8]) -> u32 {
    data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619))
}

fn describe(file: &BinderFile) -> String {
    let (plain, compression) = match sb_containers::is_dcx(&file.bytes) {
        true => sb_containers::decompress(&file.bytes).unwrap(),
        false => (file.bytes.clone(), DcxType::None),
    };
    let name_of = |kind| serde_json::to_value::<DcxType>(kind).unwrap().as_str().unwrap().to_owned();
    let (kind, compression) = (name_of(file.compression_type), name_of(compression));
    let name = file.name.as_deref().unwrap_or_default();
    format!("{name}|{}|{}|{kind}|{compression}|{:08x}", file.id, file.flags.bits(), hash(&plain))
}

#[test]
fn as_csharp() {
    let fixture = fixture();
    let files: BTreeMap<_, _> = fixture.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    let check = |case: &Case| {
        let world = World::new(&files);
        world.open(&case.binder);
        let mut edits = 0;
        for (number, (command, expected)) in case.commands.iter().zip(&case.states).enumerate() {
            let state = world.run(&case.binder, command, &mut edits);
            assert_eq!(state, *expected, "{}, {number}: {command}\n{:#?}", case.name, case.commands);
        }
        assert_eq!(world.statuses(&case.binder), case.statuses, "{}", case.name);
    };
    std::thread::scope(|scope| {
        for cases in fixture.cases.chunks(fixture.cases.len().div_ceil(4)) {
            scope.spawn(move || cases.iter().for_each(check));
        }
    });
}

fn havok_fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-havok/tests/fixtures/tagfile").join(name)).unwrap()
}

/// A binder of the project with these files, uncompressed.
fn binder(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let file = |(id, (name, data)): (usize, &(&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id as i32, Some((*name).to_owned()), data.clone())
    };
    Bnd4 { files: files.iter().enumerate().map(file).collect(), ..Bnd4::default() }.to_bytes().unwrap()
}

/// The name of the first variant in the saved file.
fn saved_name(world: &World, binder: &str, file: &str) -> String {
    let found = world.saved(binder).into_iter().find(|saved| saved.name.as_deref() == Some(file)).unwrap();
    let plain = sb_containers::unwrap_dcx(&found.bytes, &Default::default()).unwrap().0.into_owned();
    name_in(&HavokDocument::read(&plain, &profile::SDT, None).unwrap())
}

fn name_in(document: &HavokDocument) -> String {
    let name = first_variant(document).field(document, "name").unwrap().value(document);
    match name {
        Some(Value::String(text)) => text.unwrap_or_default().to_string(),
        other => panic!("{other:?}"),
    }
}

/// Sets up a binder with paths as they are in the games.
const PLAYER: &str = "/chr/c0000.behbnd.dcx";
const GRAPH: &str = r"N:\NTC\data\Target\INTERROOT_win64\action\c0000\Export\Behaviors\c0000.hkx";
const SCRIPT: &str = r"N:\NTC\data\Target\INTERROOT_win64\action\c0000\Export\Characters\c0000.hkx";

fn player() -> World {
    let names = [GRAPH, SCRIPT, "events.txt"];
    let files = names.map(|name| (name, if name.ends_with("txt") { b"events".to_vec() } else { vanilla() }));
    World::new(&[(format!("project{PLAYER}"), binder(&files)), (format!("game{PLAYER}"), binder(&files))].into())
}

#[test]
fn names_with_folders() {
    let world = player();
    world.open(PLAYER);
    let copied = [GRAPH, SCRIPT, "events.txt"].map(|name| world.uid(PLAYER, name));
    let clipboard = world.read(|_, bank| Clipboard::copy(bank, &copied)).unwrap();
    let pasted = world.change(PLAYER, FileChange::Paste(clipboard)).unwrap();
    let inserted = FileChange::Insert(vec![(r"C:\Temp\c0000.hkx".to_owned(), vanilla())]);
    world.change(PLAYER, inserted).unwrap();
    world.change(PLAYER, FileChange::Rename { file: pasted[0], name: " c9999 ".to_owned() }).unwrap();
    world.save(SaveScope::All);

    let folder = |file: &str, name: &str| file.replace("c0000.hkx", name);
    let expected = [
        GRAPH.to_owned(),
        SCRIPT.to_owned(),
        "events.txt".to_owned(),
        folder(GRAPH, "c9999.hkx"),
        folder(SCRIPT, "c0000_1.hkx"),
        "events_1.txt".to_owned(),
        "c0000.hkx".to_owned(),
    ];
    let saved = world.saved(PLAYER);
    assert_eq!(saved.iter().map(|file| file.name.clone().unwrap()).collect::<Vec<_>>(), expected);
    assert_eq!(saved.iter().map(|file| file.id).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6]);
}

#[test]
fn recovery_can_keep_a_renamed_edit_but_cannot_delete_a_newer_unopened_member() {
    for deleting in [false, true] {
        let path = format!("project{CHARACTERS}");
        let initial = binder(&[("a.hkx", vanilla()), ("notes", b"text".to_vec())]);
        let world = World::new(&[(path.clone(), initial)].into());
        let target = world.folder.join(path);
        world.open(CHARACTERS);
        let id = world.uid(CHARACTERS, "a.hkx");
        let action = if deleting {
            FileChange::Delete(vec![id])
        } else {
            world.rename_variant(id, "pending");
            FileChange::Rename { file: id, name: "renamed".to_owned() }
        };
        world.change(CHARACTERS, action).unwrap();
        let outside = binder(&[("a.hkx", b"newer".to_vec()), ("notes", b"text".to_vec())]);
        fs::write(&target, &outside).unwrap();
        assert_eq!(world.save(SaveScope::All).failed[0].error.code, ErrorCode::Conflict);
        let folder = world.folder.join("recovered");
        world.read_files().redirect_writes(&folder).unwrap();
        let report = world.save(SaveScope::All);
        assert_eq!(fs::read(&target).unwrap(), outside);
        let copy = folder.join(CHARACTERS.trim_start_matches('/'));
        if deleting {
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert!(!copy.exists());
        } else {
            assert_eq!((report.saved.len(), report.failed.len()), (1, 0), "{report:?}");
            let recovered = Bnd4::from_bytes(&fs::read(copy).unwrap()).unwrap();
            assert_eq!(recovered.files[0].name.as_deref(), Some("renamed.hkx"));
            let saved = HavokDocument::read(&recovered.files[0].bytes, &profile::SDT, None).unwrap();
            assert_eq!(name_in(&saved), "pending");
        }
    }
}

#[test]
fn a_completed_compression_does_not_make_that_member_part_of_an_unrelated_rename() {
    let path = format!("project{CHARACTERS}");
    let data = binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())]);
    let world = World::new(&[(path.clone(), data)].into());
    let target = world.folder.join(path);
    world.open(CHARACTERS);
    let [a, b] = ["a.hkx", "b.hkx"].map(|name| world.uid(CHARACTERS, name));
    world.change(CHARACTERS, FileChange::Compress(vec![a])).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    world.change(CHARACTERS, FileChange::Rename { file: b, name: "renamed".to_owned() }).unwrap();
    let mut outside = Bnd4::from_bytes(&fs::read(&target).unwrap()).unwrap();
    let compression = sb_containers::decompress(&outside.files[0].bytes).unwrap().1;
    let newer = sb_containers::compress(b"newer", compression).unwrap();
    outside.files[0].bytes.clone_from(&newer);
    fs::write(&target, outside.to_bytes().unwrap()).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len()), (1, 0), "{report:?}");
    let saved = world.saved(CHARACTERS);
    assert_eq!(saved[0].bytes, newer);
    assert_eq!(saved[1].name.as_deref(), Some("renamed.hkx"));
}

#[test]
fn a_later_list_action_cannot_adopt_a_competing_file_while_a_rename_is_pending() {
    let path = format!("project{CHARACTERS}");
    let original = binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())]);
    let world = World::new(&[(path.clone(), original.clone())].into());
    let target = world.folder.join(path);
    world.open(CHARACTERS);
    let id = world.uid(CHARACTERS, "a.hkx");
    world.change(CHARACTERS, FileChange::Rename { file: id, name: "renamed".to_owned() }).unwrap();
    let outside = binder(&[("a.hkx", b"replacement".to_vec()), ("b.hkx", vanilla())]);
    fs::write(&target, &outside).unwrap();
    world.change(CHARACTERS, FileChange::Delete(vec![id])).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), outside);
    fs::write(&target, original).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!(world.saved(CHARACTERS).len(), 1);
}

#[test]
fn a_changed_unopened_member_is_never_deleted_renamed_or_recompressed() {
    let original = vanilla();
    for kind in ["delete", "rename", "compress"] {
        let files = |member: &[u8], other: &[u8]| binder(&[("a.hkx", member.to_vec()), ("notes", other.to_vec())]);
        let path = format!("project{CHARACTERS}");
        let world = World::new(&[(path.clone(), files(&original, b"old"))].into());
        let target = world.folder.join(path);
        world.open(CHARACTERS);
        let id = world.uid(CHARACTERS, "a.hkx");
        let action = match kind {
            "delete" => FileChange::Delete(vec![id]),
            "rename" => FileChange::Rename { file: id, name: "b".to_owned() },
            _ => FileChange::Compress(vec![id]),
        };
        world.change(CHARACTERS, action).unwrap();
        let mut replacement = original.clone();
        replacement[0] ^= 1;
        let conflict = || {
            let outside = files(&replacement, b"new");
            fs::write(&target, &outside).unwrap();
            let report = world.save(SaveScope::All);
            assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{kind}: {report:?}");
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert_eq!(fs::read(&target).unwrap(), outside);
            assert_eq!(world.unsaved().len(), 1);
        };
        conflict();
        fs::write(&target, files(&original, b"new")).unwrap();
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        assert_eq!(world.saved(CHARACTERS).last().unwrap().bytes, b"new");
        world.undo();
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        let restored = world.saved(CHARACTERS);
        assert_eq!(restored[0].name.as_deref(), Some("a.hkx"));
        assert_eq!(restored[0].bytes, original);
        world.redo();
        conflict();
    }
}

#[test]
fn undo_of_a_saved_insert_cannot_delete_a_newer_unopened_file() {
    let path = format!("project{CHARACTERS}");
    let world = World::new(&[(path.clone(), binder(&[("a.hkx", vanilla())]))].into());
    let target = world.folder.join(path);
    world.open(CHARACTERS);
    world.change(CHARACTERS, FileChange::Insert(vec![("added.hkx".to_owned(), vanilla())])).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    let original = fs::read(&target).unwrap();
    world.undo();
    let outside = binder(&[("a.hkx", vanilla()), ("added.hkx", b"replacement".to_vec())]);
    fs::write(&target, &outside).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), outside);
    fs::write(&target, original).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!(world.saved(CHARACTERS).len(), 1);
}

#[test]
fn an_unopened_file_cannot_be_deleted_or_renamed_through_a_new_duplicate() {
    for deleting in [true, false] {
        let path = format!("project{CHARACTERS}");
        let original = binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())]);
        let world = World::new(&[(path.clone(), original.clone())].into());
        world.open(CHARACTERS);
        let id = world.uid(CHARACTERS, "a.hkx");
        let change = if deleting {
            FileChange::Delete(vec![id])
        } else {
            FileChange::Rename { file: id, name: "renamed".to_owned() }
        };
        world.change(CHARACTERS, change).unwrap();
        let target = world.folder.join(path);
        let mut current = Bnd4::from_bytes(&original).unwrap();
        let added = BinderFile::new(FileFlags::FLAG1, 9, Some("a.hkx".to_owned()), b"outside".to_vec());
        current.files.insert(0, added);
        let outside = current.to_bytes().unwrap();
        fs::write(&target, &outside).unwrap();
        let report = world.save(SaveScope::All);
        assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&target).unwrap(), outside);
        assert_eq!(world.unsaved().len(), 1);

        fs::write(&target, original).unwrap();
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        world.undo();
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        let restored = world.saved(CHARACTERS);
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].name.as_deref(), Some("a.hkx"));
        assert_eq!(restored[0].bytes, vanilla());
    }
}

#[test]
fn a_pending_insert_respects_an_existing_members_new_id_and_flags() {
    let path = format!("project{CHARACTERS}");
    let original = binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())]);
    let world = World::new(&[(path.clone(), original.clone())].into());
    world.open(CHARACTERS);
    world.change(CHARACTERS, FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())])).unwrap();
    let target = world.folder.join(path);
    let mut current = Bnd4::from_bytes(&original).unwrap();
    current.files[0].id = 2;
    current.files[0].flags = FileFlags::FLAG2;
    let outside = current.to_bytes().unwrap();
    fs::write(&target, &outside).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), outside);

    current.files[0].id = 9;
    fs::write(&target, current.to_bytes().unwrap()).unwrap();
    for step in 0..3 {
        match step {
            1 => world.undo(),
            2 => world.redo(),
            _ => {}
        }
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        let saved = world.saved(CHARACTERS);
        assert_eq!(saved[0].id, 9);
        assert_eq!(saved[0].flags, FileFlags::FLAG2);
    }
    world.change(CHARACTERS, FileChange::Insert(vec![("next.hkx".to_owned(), vanilla())])).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!(world.saved(CHARACTERS).last().unwrap().id, 10);
}

#[test]
fn an_external_addition_cannot_take_a_pending_insert_id_or_name() {
    let mut initial = Bnd4::from_bytes(&binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())])).unwrap();
    // Duplicate IDs already in the binder should remain as they are.
    initial.files[1].id = 0;
    let path = format!("project{CHARACTERS}");
    let world = World::new(&[(path.clone(), initial.to_bytes().unwrap())].into());
    let path = world.folder.join(path);
    world.open(CHARACTERS);
    world.change(CHARACTERS, FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())])).unwrap();
    let outside = |id, name: &str| {
        let mut changed = initial.clone();
        changed.files.push(BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), b"outside".to_vec()));
        let data = changed.to_bytes().unwrap();
        fs::write(&path, &data).unwrap();
        data
    };
    for (id, name) in [(1, "other.hkx"), (99, "NEW.hkx")] {
        let before = outside(id, name);
        let report = world.save(SaveScope::All);
        assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(world.unsaved().len(), 1);
    }

    outside(99, "other.hkx");
    for step in 0..3 {
        match step {
            1 => world.undo(),
            2 => world.redo(),
            _ => {}
        }
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        let saved = world.saved(CHARACTERS);
        let ids: Vec<_> = saved.iter().map(|file| file.id).collect();
        assert_eq!(ids, if step == 1 { vec![0, 0, 99] } else { vec![0, 0, 1, 99] });
        assert_eq!(saved.last().unwrap().bytes, b"outside");
    }
}

#[test]
fn a_rename_cannot_shadow_an_entry_added_after_the_edit() {
    let path = format!("project{CHARACTERS}");
    let world = World::new(&[(path.clone(), binder(&[("a.hkx", vanilla())]))].into());
    world.open(CHARACTERS);
    let file = world.uid(CHARACTERS, "a.hkx");
    world.change(CHARACTERS, FileChange::Rename { file, name: "new".to_owned() }).unwrap();
    let target = world.folder.join(path);
    let outside = binder(&[("a.hkx", vanilla()), ("NEW.hkx", b"outside".to_vec())]);
    fs::write(&target, &outside).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), outside);
    world.undo();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    let saved = world.saved(CHARACTERS);
    assert_eq!(saved[0].name.as_deref(), Some("a.hkx"));
    assert_eq!(saved[1].bytes, b"outside");
}

#[test]
fn an_insert_cannot_reuse_the_maximum_id_when_the_next_id_would_overflow() {
    let mut initial = Bnd4::from_bytes(&binder(&[("a.hkx", vanilla())])).unwrap();
    initial.files[0].id = i32::MAX;
    let world = World::new(&[(format!("project{CHARACTERS}"), initial.to_bytes().unwrap())].into());
    world.open(CHARACTERS);
    let insert = FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())]);
    assert_eq!(world.change(CHARACTERS, insert).unwrap_err().code, ErrorCode::Refused);
    assert!(world.unsaved().is_empty());
    assert_eq!(world.names(CHARACTERS), ["a.hkx"]);
}

#[test]
fn restoring_a_file_in_a_names_only_binder_keeps_an_unrelated_addition() {
    let mut initial = Bnd4::from_bytes(&binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())])).unwrap();
    initial.format = sb_containers::binder::Format::NAMES2;
    let path = format!("project{CHARACTERS}");
    let world = World::new(&[(path.clone(), initial.to_bytes().unwrap())].into());
    world.open(CHARACTERS);
    let first = world.uid(CHARACTERS, "a.hkx");
    world.change(CHARACTERS, FileChange::Delete(vec![first])).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    let path = world.folder.join(path);
    let mut outside = Bnd4::from_bytes(&fs::read(&path).unwrap()).unwrap();
    outside.files.push(BinderFile::new(FileFlags::FLAG1, -1, Some("notes".to_owned()), b"outside".to_vec()));
    fs::write(&path, outside.to_bytes().unwrap()).unwrap();
    world.undo();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    let saved = world.saved(CHARACTERS);
    assert_eq!(saved.len(), 3);
    assert!(saved.iter().all(|file| file.id == -1));
    assert_eq!(saved[0].name.as_deref(), Some("a.hkx"));
    assert_eq!(saved[2].bytes, b"outside");
}

/// All files with the name of a chosen one are changed with it, except by a deletion.
#[test]
fn files_with_the_same_name() {
    let files = [("x.hkx", vanilla()), ("a.hkx", vanilla()), ("x.hkx", b"second".to_vec())];
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&files))].into());
    world.open(CHARACTERS);
    let x = world.uid(CHARACTERS, "x.hkx");
    let all_names = || -> Vec<String> {
        world.read(|_, bank| {
            let entries = bank.binder(&path(CHARACTERS)).unwrap().all_files();
            entries.map(|entry| entry.name.to_string()).collect()
        })
    };
    let clipboard = world.read(|_, bank| Clipboard::copy(bank, &[x])).unwrap();
    world.change(CHARACTERS, FileChange::Rename { file: x, name: "z".to_owned() }).unwrap();
    assert_eq!(all_names(), ["z.hkx", "a.hkx", "z.hkx"]);
    world.change(CHARACTERS, FileChange::Compress(vec![x])).unwrap();
    assert_eq!(all_names(), ["z.hkx.dcx", "a.hkx", "z.hkx.dcx"]);
    world.change(CHARACTERS, FileChange::Recompress(vec![x], DcxType::DcxDflt11000_44_9)).unwrap();
    world.change(CHARACTERS, FileChange::Paste(clipboard)).unwrap();
    assert_eq!(all_names(), ["z.hkx.dcx", "a.hkx", "z.hkx.dcx", "z_1.hkx.dcx", "z_2.hkx.dcx"]);
    world.save(SaveScope::All);
    let saved = world.saved(CHARACTERS);
    let plain = |file: &BinderFile| sb_containers::decompress(&file.bytes).unwrap();
    for (first, second) in [(0, 2), (3, 4)] {
        assert_eq!(plain(&saved[first]), (vanilla(), DcxType::DcxDflt11000_44_9));
        assert_eq!(plain(&saved[second]).0, b"second");
    }
    world.change(CHARACTERS, FileChange::Delete(vec![x])).unwrap();
    assert_eq!(all_names(), ["a.hkx", "z.hkx.dcx", "z_1.hkx.dcx", "z_2.hkx.dcx"]);
}

#[test]
fn compressed_again_after_an_undo() {
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&[("x.hkx", vanilla())]))].into());
    world.open(CHARACTERS);
    let x = world.uid(CHARACTERS, "x.hkx");
    world.change(CHARACTERS, FileChange::Compress(vec![x])).unwrap();
    world.save(SaveScope::All);
    world.undo();
    assert_eq!(world.names(CHARACTERS), ["x.hkx"]);
    assert_eq!(world.change(CHARACTERS, FileChange::Compress(vec![x])).unwrap(), [x]);
    world.save(SaveScope::All);
    let saved = world.saved(CHARACTERS).swap_remove(0);
    assert_eq!(saved.name.as_deref(), Some("x.hkx.dcx"));
    assert_eq!(sb_containers::decompress(&saved.bytes).unwrap().0, vanilla());
}

/// A step changes a file only in what it is about, also after a save and after a step of another view.
#[test]
fn undo_of_a_compressed_file() {
    let compressed = |world: &World| -> Vec<(String, bool)> {
        let is_dcx = |file: BinderFile| (file.name.unwrap(), sb_containers::is_dcx(&file.bytes));
        world.saved(CHARACTERS).into_iter().map(is_dcx).collect()
    };
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&[("a.hkx", vanilla())]))].into());
    world.open(CHARACTERS);
    let a = world.uid(CHARACTERS, "a.hkx");
    let rename = || FileChange::Rename { file: a, name: "x".to_owned() };
    world.change(CHARACTERS, rename()).unwrap();
    world.change(CHARACTERS, FileChange::Compress(vec![a])).unwrap();
    world.save(SaveScope::All);
    assert_eq!(compressed(&world), [("x.hkx.dcx".to_owned(), true)]);
    world.undo();
    world.undo();
    world.save(SaveScope::All);
    assert_eq!(compressed(&world), [("a.hkx".to_owned(), false)]);

    let other = HistoryId { editor: HAVOK, view: 7 };
    world.change(CHARACTERS, FileChange::Compress(vec![a])).unwrap();
    rename().execute(&world.cx(), other, &path(CHARACTERS)).unwrap();
    world.save(SaveScope::All);
    world.undo();
    assert_eq!(world.names(CHARACTERS), ["x.hkx"]);
    world.edit(|project| project.undo(other).map(drop));
    world.save(SaveScope::All);
    assert_eq!(compressed(&world), [("a.hkx".to_owned(), false)]);
}

/// Two files change names, and one of them is opened, copied or exported while that is saved.
#[test]
fn reads_during_a_save() {
    let named = |name: &str| {
        let mut document = HavokDocument::read(&vanilla(), &profile::SDT, None).unwrap();
        let mut draft = Draft::new(&document);
        draft.set_field(&first_variant(&document), "name", name).unwrap();
        let edits = draft.finish().unwrap();
        edits.apply_to(&mut document).unwrap();
        document.write().unwrap()
    };
    let mut files = vec![("a.hkx".to_owned(), named("A")), ("b.hkx".to_owned(), named("B"))];
    files.extend((0..40).map(|number| (format!("{number}.bin"), vec![number; 200_000])));
    let files: Vec<_> = files.iter().map(|(name, data)| (&**name, data.clone())).collect();
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&files))].into());
    world.open(CHARACTERS);
    let [mut a, mut b] = ["a.hkx", "b.hkx"].map(|name| world.uid(CHARACTERS, name));
    let folder = world.folder.join("exported");
    fs::create_dir_all(&folder).unwrap();
    for round in 0..12 {
        for (file, name) in [(a, "c"), (b, "a"), (a, "b")] {
            world.change(CHARACTERS, FileChange::Rename { file, name: name.to_owned() }).unwrap();
        }
        (a, b) = (b, a);
        // The file with the name a.hkx
        let expected = if round % 2 == 0 { "B" } else { "A" };
        std::thread::scope(|scope| {
            let save = scope.spawn(|| world.save(SaveScope::All));
            std::thread::sleep(std::time::Duration::from_millis(round % 6));
            match round % 3 {
                0 => {
                    let doc = open_file(&world.cx(), None, a).unwrap();
                    let name = world.read(|project, _| {
                        name_in(project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap().document())
                    });
                    assert_eq!(name, expected);
                }
                1 => {
                    let written = export(&world.cx(), &[a], &folder).unwrap();
                    let data = fs::read(&written[0]).unwrap();
                    assert_eq!(name_in(&HavokDocument::read(&data, &profile::SDT, None).unwrap()), expected);
                }
                _ => {
                    let clipboard = world.read(|_, bank| Clipboard::copy(bank, &[a])).unwrap();
                    let pasted = world.change(CHARACTERS, FileChange::Paste(clipboard)).unwrap()[0];
                    save.join().unwrap();
                    world.save(SaveScope::All);
                    let name = world.read(|_, bank| bank.file(pasted).unwrap().1.name.to_string());
                    assert_eq!(saved_name(&world, CHARACTERS, &name), expected);
                }
            }
        });
        world.save(SaveScope::All);
        // Closes the documents again
        world.edit(|project| {
            project.forget(LIST)?;
            project.forget(FILE)
        });
        world.open(CHARACTERS);
    }
}

/// The page hears of unsaved files, also when binders are opened and closed around them.
#[test]
fn unsaved_files_stay_known() {
    let world = World::of_fixture();
    let events = Events::of(&world);
    let last = || {
        let mut last = None;
        for event in events.take() {
            if let Event::FilesChanged(files) = event {
                last = Some(files.unsaved.len());
            }
        }
        last
    };
    world.open(BEHAVIORS);
    world.rename_variant(world.uid(BEHAVIORS, "c0000.hkx"), "x");
    assert_eq!(last(), Some(1));
    world.open(CHARACTERS);
    world.open(COLLISIONS);
    assert!(last().is_none_or(|count| count == 1));
    assert_eq!(world.unsaved().len(), 1);
}

/// What the binder on the disk doesn't have any more, or can't have.
#[test]
fn lists_that_differ_from_the_disk() {
    let files = [("a.hkx", vanilla()), ("b.hkx", vanilla()), ("c.hkx", vanilla())];
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&files))].into());
    let write = |change: &dyn Fn(&mut Bnd4)| {
        let mut binder = Bnd4 { files: world.saved(CHARACTERS), ..Bnd4::default() };
        change(&mut binder);
        fs::write(world.folder.join(format!("project{CHARACTERS}")), binder.to_bytes().unwrap()).unwrap();
    };
    let on_disk = || -> Vec<String> { world.saved(CHARACTERS).into_iter().map(|file| file.name.unwrap()).collect() };
    world.open(CHARACTERS);
    let [a, b, c] = ["a.hkx", "b.hkx", "c.hkx"].map(|name| world.uid(CHARACTERS, name));

    // Another program takes away a file with changes and one without, while the list has changed here
    world.rename_variant(a, "changed");
    world.change(CHARACTERS, FileChange::Rename { file: c, name: "d".to_owned() }).unwrap();
    write(&|binder| drop(binder.files.drain(..2)));
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.warnings.len()), (1, 1), "{report:?}");
    assert_eq!(on_disk(), ["a.hkx", "d.hkx"]);
    assert_eq!(world.names(CHARACTERS), ["a.hkx", "d.hkx"]);
    assert_eq!(saved_name(&world, CHARACTERS, "a.hkx"), "changed");
    assert!(world.unsaved().is_empty());
    assert!(open_file(&world.cx(), None, b).is_err());
    world.undo();
    world.save(SaveScope::All);
    assert_eq!(on_disk(), ["a.hkx", "c.hkx"]);

    // A deleted file with unsaved changes doesn't hold the list
    world.rename_variant(a, "never saved");
    world.change(CHARACTERS, FileChange::Delete(vec![a])).unwrap();
    world.save(SaveScope::All);
    write(&|binder| binder.files.push(BinderFile::new(FileFlags::FLAG1, 9, Some("late.hkx".to_owned()), vanilla())));
    world.open(CHARACTERS);
    assert_eq!(world.names(CHARACTERS), ["c.hkx"], "an undo can bring it back");
    world.edit(|project| {
        project.forget(LIST)?;
        project.forget(FILE)
    });
    let events = Events::of(&world);
    let list = world.read(|_, bank| bank.binder(&path(CHARACTERS)).unwrap().id);
    world.open(CHARACTERS);
    assert_eq!(world.names(CHARACTERS), ["c.hkx", "late.hkx"]);
    let is_told = |event: &Event| matches!(event, Event::DocChanged(changed) if changed.docs.contains(&list));
    assert!(events.take().iter().any(is_told), "other views don't know of the new list");
    assert!(world.unsaved().is_empty());

    // A name that Shift-JIS doesn't have
    write(&|binder| binder.unicode = false);
    world.change(CHARACTERS, FileChange::Rename { file: c, name: "é😀".to_owned() }).unwrap();
    world.save(SaveScope::All);
    assert_eq!(on_disk(), ["e??.hkx", "late.hkx"]);
    open_file(&world.cx(), None, c).unwrap();
    world.change(CHARACTERS, FileChange::Compress(vec![c])).unwrap();
    world.save(SaveScope::All);
    assert_eq!(on_disk(), ["e??.hkx.dcx", "late.hkx"]);
}

/// A compressed name that is taken.
#[test]
fn compressed_names_that_are_taken() {
    let files = [("a.hkx", vanilla()), ("a.hkx.dcx", vanilla())];
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&files))].into());
    world.open(CHARACTERS);
    let error = world.change(CHARACTERS, FileChange::Compress(vec![world.uid(CHARACTERS, "a.hkx")])).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
}

/// A file that can't be read is left alone, and the binder can still be saved.
#[test]
fn damaged_files_are_not_compressed_anew() {
    let good = sb_containers::compress(&vanilla(), DcxType::DcxDflt10000_44_9).unwrap();
    let mut bad = good.clone();
    bad[90..150].fill(0xff);
    let files = [("bad.hkx.dcx", bad.clone()), ("good.hkx.dcx", good)];
    let world = World::new(&[(format!("project{CHARACTERS}"), binder(&files))].into());
    world.open(CHARACTERS);
    let [bad_file, good_file] = ["bad.hkx.dcx", "good.hkx.dcx"].map(|name| world.uid(CHARACTERS, name));
    let recompress = |files: &[u32]| FileChange::Recompress(files.to_vec(), DcxType::DcxDflt11000_44_9);
    let error = world.change(CHARACTERS, recompress(&[bad_file])).unwrap_err();
    assert!(error.message.contains("bad.hkx"), "{error:?}");
    assert!(world.unsaved().is_empty());
    assert_eq!(world.change(CHARACTERS, recompress(&[bad_file, good_file])).unwrap(), [good_file]);
    world.save(SaveScope::All);
    let saved = world.saved(CHARACTERS);
    assert_eq!(saved[0].bytes, bad);
    assert_eq!(sb_containers::decompress(&saved[1].bytes).unwrap(), (vanilla(), DcxType::DcxDflt11000_44_9));
}

#[test]
fn refused_changes() {
    let mut files: BTreeMap<_, _> = fixture().files.into_iter().map(|(p, data)| (p, from_base64(&data))).collect();
    files.insert("project/chr/c1000.behbnd.dcx".to_owned(), binder(&[]));
    let world = World::new(&files);
    world.open(CHARACTERS);
    let refused = |binder: &str, change: FileChange| {
        let error = world.change(binder, change).unwrap_err();
        assert!(world.unsaved().is_empty());
        error
    };
    let file = world.uid(CHARACTERS, "a.hkx");
    // It isn't compressed
    assert!(world.change(CHARACTERS, FileChange::Recompress(vec![file], DcxType::DcxKrak)).unwrap().is_empty());
    for name in ["", "  ", "a/b", r"a\b", "a:b", "B"] {
        let error = refused(CHARACTERS, FileChange::Rename { file, name: name.to_owned() });
        assert_eq!(error.code, ErrorCode::Refused, "{name}: {error:?}");
    }
    // Oodle isn't here
    world.open(BEHAVIORS);
    let compressed = world.uid(BEHAVIORS, "Behaviors/c0001.hkx.dcx");
    let error = refused(BEHAVIORS, FileChange::Recompress(vec![compressed], DcxType::DcxKrak));
    assert!(error.message.contains("c0001.hkx"), "{error:?}");
    world.open(CHARACTERS);
    let file = world.uid(CHARACTERS, "a.hkx");
    assert_eq!(refused(CHARACTERS, FileChange::Delete(vec![9999])).code, ErrorCode::NotFound);
    assert!(world.change(CHARACTERS, FileChange::Rename { file, name: "a".to_owned() }).unwrap().is_empty());
    assert!(world.read(|project, _| project.docs_in_history().is_empty()));

    world.open(LOOSE);
    assert_eq!(refused(LOOSE, FileChange::Insert(vec![("a.hkx".to_owned(), vanilla())])).code, ErrorCode::Refused);
    world.open("/chr/c1000.behbnd.dcx");
    let insert = FileChange::Insert(vec![("a.hkx".to_owned(), vanilla())]);
    assert_eq!(refused("/chr/c1000.behbnd.dcx", insert).code, ErrorCode::Refused);
    let missing = open_binder(&world.cx(), Some(LIST), Category::Character, &path("/chr/c2000.behbnd.dcx"));
    assert_eq!(missing.unwrap_err().code, ErrorCode::NotFound);
}

/// Other editors and programs save into the same binders.
#[test]
fn what_others_saved_stays() {
    let world = player();
    world.open(PLAYER);
    let file =
        |name: &str, id: i32, data: &[u8]| BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), data.to_vec());
    let save_elsewhere = |change: &dyn Fn(&mut Vec<BinderFile>)| {
        let mut files = world.saved(PLAYER);
        change(&mut files);
        let data = Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap();
        fs::write(world.folder.join(format!("project{PLAYER}")), data).unwrap();
    };
    let contents = || -> Vec<(String, usize)> {
        let short = |name: &str| name.rsplit('\\').next().unwrap().to_owned();
        world.saved(PLAYER).iter().map(|file| (short(file.name.as_deref().unwrap()), file.bytes.len())).collect()
    };
    let havok = vanilla().len();

    // Only a file changed here
    world.rename_variant(world.uid(PLAYER, GRAPH), "vanillA");
    save_elsewhere(&|files| {
        files[2].bytes = b"other events".to_vec();
        files.insert(0, file("first.txt", 9, b"1"));
    });
    world.save(SaveScope::All);
    let expected = [("first.txt", 1), ("c0000.hkx", havok), ("c0000.hkx", havok), ("events.txt", 12)];
    assert_eq!(contents(), expected.map(|(name, size)| (name.to_owned(), size)));
    assert_eq!(saved_name(&world, PLAYER, GRAPH), "vanillA");
    assert_eq!(saved_name(&world, PLAYER, SCRIPT), "vanilla");

    // The list too
    world.change(PLAYER, FileChange::Delete(vec![world.uid(PLAYER, SCRIPT)])).unwrap();
    save_elsewhere(&|files| {
        files[0].bytes = b"22".to_vec();
        files.push(file("last.txt", 10, b"333"));
    });
    world.save(SaveScope::All);
    let expected = [("c0000.hkx", havok), ("events.txt", 12), ("first.txt", 2), ("last.txt", 3)];
    assert_eq!(contents(), expected.map(|(name, size)| (name.to_owned(), size)));
    world.undo();
    world.save(SaveScope::All);
    let expected = [("c0000.hkx", havok), ("c0000.hkx", havok), ("events.txt", 12), ("first.txt", 2), ("last.txt", 3)];
    assert_eq!(contents(), expected.map(|(name, size)| (name.to_owned(), size)));
}

/// Two views of one binder have a history each.
#[test]
fn steps_of_two_views() {
    let world = World::of_fixture();
    world.open(CHARACTERS);
    let other = HistoryId { editor: HAVOK, view: 7 };
    let [a, b, c] = ["a.hkx", "b.hkx", "sub/c.hkx"].map(|name| world.uid(CHARACTERS, name));
    let rename = |file: u32, name: &str| FileChange::Rename { file, name: name.to_owned() };
    let in_other = |change: FileChange| change.execute(&world.cx(), other, &path(CHARACTERS)).unwrap();
    let is = |expected: &[&str]| assert_eq!(world.names(CHARACTERS), expected);

    world.change(CHARACTERS, rename(a, "x")).unwrap();
    in_other(FileChange::Delete(vec![b]));
    let insert = FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())]);
    world.change(CHARACTERS, insert).unwrap();
    in_other(rename(c, "y"));
    is(&["x.hkx", "sub/y.hkx", "sub/new.hkx"]);
    world.undo();
    is(&["x.hkx", "sub/y.hkx"]);
    world.undo();
    is(&["a.hkx", "sub/y.hkx"]);
    world.save(SaveScope::All);
    world.edit(|project| project.undo(other).map(drop));
    world.edit(|project| project.undo(other).map(drop));
    is(&["a.hkx", "b.hkx", "sub/c.hkx"]);
    world.redo();
    world.redo();
    is(&["x.hkx", "b.hkx", "sub/c.hkx", "sub/new.hkx"]);
    world.save(SaveScope::All);
    let names: Vec<_> = world.saved(CHARACTERS).into_iter().map(|file| file.name.unwrap()).collect();
    assert_eq!(names, ["x.hkx", "b.hkx", "sub/c.hkx", "sub/new.hkx"]);
}

#[test]
fn undone_steps_of_two_views() {
    let world = World::of_fixture();
    world.open(CHARACTERS);
    let other = HistoryId { editor: HAVOK, view: 7 };
    let [a, b] = ["a.hkx", "b.hkx"].map(|name| world.uid(CHARACTERS, name));
    let rename = |file: u32, name: &str| FileChange::Rename { file, name: name.to_owned() };
    let in_other = |change: FileChange| change.execute(&world.cx(), other, &path(CHARACTERS)).unwrap();
    let undo_other = || world.edit(|project| project.undo(other).map(drop));
    let is = |expected: &[&str]| assert_eq!(world.names(CHARACTERS), expected);
    let refused = |step: fn(&mut Project) -> Result<Option<Changes>>| {
        let error = world.host.edit_project(world.id, step).unwrap_err();
        assert_eq!(error.code, ErrorCode::Refused, "{error:?}");
    };

    // The name of a deleted file was given to another one. C# puts back the old list, without the new name
    world.change(CHARACTERS, FileChange::Delete(vec![b])).unwrap();
    in_other(rename(a, "B"));
    is(&["B.hkx", "sub/c.hkx"]);
    refused(|project| project.undo(LIST));
    is(&["B.hkx", "sub/c.hkx"]);
    undo_other();
    world.undo();
    is(&["a.hkx", "b.hkx", "sub/c.hkx"]);
    // The same with a new name, when it is done again
    world.change(CHARACTERS, rename(a, "x")).unwrap();
    world.undo();
    in_other(rename(b, "x"));
    refused(|project| project.redo(LIST));
    undo_other();
    world.redo();
    world.undo();

    // A file that was added stays away when the undo of that comes before the undo of its deletion
    let insert = FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())]);
    let new = world.change(CHARACTERS, insert).unwrap();
    in_other(FileChange::Delete(new));
    world.undo();
    undo_other();
    is(&["a.hkx", "b.hkx", "sub/c.hkx"]);
    world.redo();
    is(&["a.hkx", "b.hkx", "sub/c.hkx", "sub/new.hkx"]);
    world.edit(|project| project.redo(other).map(drop));
    is(&["a.hkx", "b.hkx", "sub/c.hkx"]);
    undo_other();
    world.save(SaveScope::All);
    let names: Vec<_> = world.saved(CHARACTERS).into_iter().map(|file| file.name.unwrap()).collect();
    assert_eq!(names, ["a.hkx", "b.hkx", "sub/c.hkx", "sub/new.hkx"]);
}

#[test]
fn closes_what_nothing_needs() {
    let world = World::of_fixture();
    let is_open = |binder: &str| world.read(|_, bank| bank.binder(&path(binder)).is_some());
    let documents = || world.read(|project, _| project.parts.get::<HavokDocs>().map_or(0, |docs| docs.iter().len()));
    world.open(CHARACTERS);
    open_file(&world.cx(), Some(LIST), world.uid(CHARACTERS, "a.hkx")).unwrap();
    open_file(&world.cx(), Some(LIST), world.uid(CHARACTERS, "b.hkx")).unwrap();
    world.open(CHARACTERS);
    assert_eq!(documents(), 1, "only the file that the view shows");
    world.open(BEHAVIORS);
    assert!(is_open(BEHAVIORS) && !is_open(CHARACTERS));
    assert_eq!(documents(), 0);

    // One with an unsaved change stays, and with one that can be undone
    world.rename_variant(world.uid(BEHAVIORS, "c0000.hkx"), "x");
    world.open(CHARACTERS);
    assert!(is_open(BEHAVIORS));
    world.save(SaveScope::All);
    world.open(CHARACTERS);
    assert!(is_open(BEHAVIORS) && documents() == 1);

    // One that another view shows stays
    let other = HistoryId { editor: HAVOK, view: 3 };
    open_binder(&world.cx(), Some(other), Category::Map_Collision, &path(COLLISIONS)).unwrap();
    world.open(LOOSE);
    assert!(is_open(COLLISIONS) && is_open(LOOSE) && !is_open(CHARACTERS));
    world.edit(|project| {
        project.parts.get_mut::<HavokBank>()?.show(other, None);
        Ok(())
    });
    world.open(LOOSE);
    assert!(!is_open(COLLISIONS));

    HavokEditor::Havok.load(&world.cx()).unwrap();
    assert_eq!((world.read(|_, bank| bank.binders().len()), documents()), (0, 0));
    assert!(world.unsaved().is_empty());
}

#[test]
fn opening_a_surviving_duplicate_during_deletion_keeps_it_editable() {
    let data = binder(&[("a.hkx", vanilla()), ("a.hkx", vanilla())]);
    let world = World::new(&[(format!("project{CHARACTERS}"), data)].into());
    world.open(CHARACTERS);
    let first = world.uid(CHARACTERS, "a.hkx");
    world.change(CHARACTERS, FileChange::Delete(vec![first])).unwrap();
    let survivor = world.uid(CHARACTERS, "a.hkx");
    assert_ne!(first, survivor);
    let files = world.read_files();
    let cx = world.cx();
    files.before_write(move |_| open_file(&cx, None, survivor).map(drop));
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    files.before_write(|_| Ok(()));
    world.rename_variant(survivor, "survivor");
    let next = world.save(SaveScope::All);
    assert_eq!(next.saved.len(), 1, "{next:?}");
    assert_eq!(saved_name(&world, CHARACTERS, "a.hkx"), "survivor");
}

#[test]
fn opening_a_file_during_insertion_or_compression_keeps_it_editable() {
    for insert in [true, false] {
        let data = binder(&[("a.hkx", vanilla())]);
        let world = World::new(&[(format!("project{CHARACTERS}"), data)].into());
        world.open(CHARACTERS);
        let uid = if insert {
            world.change(CHARACTERS, FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())])).unwrap()[0]
        } else {
            let uid = world.uid(CHARACTERS, "a.hkx");
            world.change(CHARACTERS, FileChange::Compress(vec![uid])).unwrap();
            uid
        };
        let files = world.read_files();
        let cx = world.cx();
        files.before_write(move |_| open_file(&cx, None, uid).map(drop));
        let first = world.save(SaveScope::All);
        assert_eq!(first.saved.len(), 1, "{first:?}");
        files.before_write(|_| Ok(()));
        world.rename_variant(uid, "changed");
        let next = world.save(SaveScope::All);
        assert_eq!(next.saved.len(), 1, "insert={insert}: {next:?}");
        let name = if insert { "new.hkx" } else { "a.hkx.dcx" };
        assert_eq!(saved_name(&world, CHARACTERS, name), "changed");
    }
}

#[test]
fn a_changed_game_member_cannot_redirect_the_first_project_save() {
    let source = format!("game{CHARACTERS}");
    let data = binder(&[("a.hkx", vanilla())]);
    let world = World::new(&[(source.clone(), data)].into());
    world.open(CHARACTERS);
    world.rename_variant(world.uid(CHARACTERS, "a.hkx"), "changed");
    fs::write(world.folder.join(source), binder(&[("a.hkx", b"replacement".to_vec())])).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1), "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert!(!world.folder.join(format!("project{CHARACTERS}")).exists());
}

#[test]
fn recovery_keeps_the_newer_clean_file_beside_the_dirty_one_even_with_forced_save() {
    let initial = binder(&[("a.hkx", vanilla()), ("b.hkx", vanilla())]);
    let world = World::new(&[(format!("project{CHARACTERS}"), initial)].into());
    world.open(CHARACTERS);
    world.rename_variant(world.uid(CHARACTERS, "b.hkx"), "pending");
    open_file(&world.cx(), Some(LIST), world.uid(CHARACTERS, "a.hkx")).unwrap();
    world.host.shared.update::<Settings, _>(|all| all.havok_editor.HavokEditor_Allow_Unmodified_Save = true);
    let live = world.folder.join(format!("project{CHARACTERS}"));
    let outside = binder(&[("a.hkx", b"newer".to_vec()), ("b.hkx", vanilla())]);
    fs::write(&live, &outside).unwrap();
    let copy = world.folder.join("recovered");
    world.read_files().redirect_writes(&copy).unwrap();
    let report = world.save(SaveScope::Current { view: LIST.view });
    assert_eq!((report.saved.len(), report.failed.len()), (1, 0), "{report:?}");
    assert_eq!(fs::read(live).unwrap(), outside);
    let recovered = Bnd4::from_bytes(&fs::read(copy.join(CHARACTERS.trim_start_matches('/'))).unwrap()).unwrap();
    assert_eq!(recovered.files[0].bytes, b"newer");
    let saved = HavokDocument::read(&recovered.files[1].bytes, &profile::SDT, None).unwrap();
    assert_eq!(name_in(&saved), "pending");
}

#[test]
fn saves_of_a_view() {
    let world = World::of_fixture();
    let current = SaveScope::Current { view: LIST.view };
    let error = HavokEditor::Havok.save(&world.cx(), current).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    sb_edit::automatic_save(|| HavokEditor::Havok.save(&world.cx(), current)).unwrap();

    world.open(CHARACTERS);
    world.rename_variant(world.uid(CHARACTERS, "a.hkx"), "x");
    world.open(BEHAVIORS);
    world.rename_variant(world.uid(BEHAVIORS, "c0000.hkx"), "y");
    let titles = [format!("{BEHAVIORS} : c0000.hkx"), format!("{CHARACTERS} : a.hkx")];
    assert_eq!(world.unsaved(), titles);
    world.save(current);
    assert_eq!(world.unsaved(), titles[1..]);
    assert_eq!(saved_name(&world, BEHAVIORS, "c0000.hkx"), "y");
    // Nothing else is unsaved in this binder
    assert!(HavokEditor::Havok.save(&world.cx(), current).is_err(), "no file is selected");
    open_file(&world.cx(), Some(LIST), world.uid(BEHAVIORS, "c0000.hkx")).unwrap();
    let on_disk = world.folder.join(format!("project{BEHAVIORS}"));
    fs::remove_file(&on_disk).unwrap();
    world.save(current);
    assert!(!on_disk.exists(), "an unmodified file was saved");

    // Unless the user wants that
    world.host.shared.update::<Settings, _>(|all| all.havok_editor.HavokEditor_Allow_Unmodified_Save = true);
    world.save(current);
    assert!(on_disk.exists());
    assert_eq!(saved_name(&world, BEHAVIORS, "c0000.hkx"), "y");
    world.edit(|project| {
        HavokEditor::Havok.mark_unsaved(project);
        Ok(())
    });
    assert_eq!(world.unsaved(), titles);
    world.save(SaveScope::All);
    assert!(world.unsaved().is_empty());
}

/// A class that a tagfile of the game can't hold, since its hash isn't known.
fn unwritable(draft: &Draft) -> sb_havok::Record {
    let types = profile::SDT.registry().types();
    let known = |ty: &sb_havok::reflection::Type| {
        ty.kind() == sb_havok::reflection::TypeKind::Record && ty.hash.is_none() && ty.is_a("hkReferencedObject")
    };
    let mut records = types.filter(known).filter_map(|ty| draft.record(&ty.identity).ok());
    records.next().expect("a class without a hash")
}

#[test]
fn a_file_that_cannot_be_written() {
    let world = World::of_fixture();
    world.open(CHARACTERS);
    let [a, b] = ["a.hkx", "b.hkx"].map(|name| world.uid(CHARACTERS, name));
    let doc = open_file(&world.cx(), None, a).unwrap();
    world.edit(|project| {
        let shared = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
        let mut draft = Draft::new(&shared);
        let record = unwritable(&draft);
        let object = draft.add(record);
        draft.set_field(&first_variant(&shared), "variant", Value::Pointer(Some(object)))?;
        let action = HavokAction::new(Description::new("edit"), doc, draft.finish()?);
        project.execute(FILE, Box::new(action)).map(drop)
    });
    let title = format!("{CHARACTERS} : a.hkx");
    let before = world.described(CHARACTERS);
    let result = HavokEditor::Havok.save(&world.cx(), SaveScope::All);
    assert!(result.map_or(true, |report| !report.warnings.is_empty()));
    assert_eq!((world.unsaved(), world.described(CHARACTERS)), (vec![title.clone()], before.clone()));

    // The others are saved, and so is the list
    world.rename_variant(b, "saved");
    world.change(CHARACTERS, FileChange::Insert(vec![("new.hkx".to_owned(), vanilla())])).unwrap();
    let report = world.save(SaveScope::All);
    assert!(report.warnings.iter().any(|warning| warning.contains("a.hkx")), "{:?}", report.warnings);
    assert_eq!(world.unsaved(), [title]);
    assert_eq!(saved_name(&world, CHARACTERS, "b.hkx"), "saved");
    let after = world.described(CHARACTERS);
    assert_eq!((after.len(), &after[0]), (4, &before[0]));

    world.edit(|project| project.undo(FILE).map(drop));
    world.edit(|project| project.undo(FILE).map(drop));
    world.save(SaveScope::All);
    assert!(world.unsaved().is_empty());
}

#[test]
fn compared_with_the_game() {
    let world = World::of_fixture();
    world.open(BEHAVIORS);
    let uid = world.uid(BEHAVIORS, "c0000.hkx");
    let doc = open_file(&world.cx(), None, uid).unwrap();
    let status = || {
        world.read(|project, bank| {
            let document = project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap().document();
            Some(bank.comparison(project, uid)?.status(document, &first_variant(document)))
        })
    };
    assert_eq!(status(), None);
    load_original(&world.cx(), uid).unwrap();
    assert_eq!(status(), Some(VanillaStatus::Unchanged));
    world.rename_variant(uid, "x");
    assert_eq!(status(), Some(VanillaStatus::Modified));
    world.edit(|project| project.undo(FILE).map(drop));
    assert_eq!(status(), Some(VanillaStatus::Unchanged));

    // The game has no such file
    let added = world.uid(BEHAVIORS, "Characters/c0000.hkx");
    let doc = open_file(&world.cx(), None, added).unwrap();
    load_original(&world.cx(), added).unwrap();
    let status = world.read(|project, bank| {
        let document = project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap().document();
        bank.comparison(project, added).unwrap().status(document, &first_variant(document))
    });
    assert_eq!(status, VanillaStatus::Added);
}

#[test]
fn names_of_objects() {
    let world = player();
    world.open(PLAYER);
    let uid = world.uid(PLAYER, GRAPH);
    let set = |object: &str, name: &str| set_object_name(&world.cx(), Category::Character, uid, object, name).unwrap();
    set("Root", "Wurzel <ä>");
    set("Idle", "Stand");
    set("Idle", "Stand still");
    let name = |object: &str| world.read(|_, bank| bank.names.name(GRAPH, object).map(str::to_owned));
    let expected = [Some("Wurzel <ä>".to_owned()), Some("Stand still".to_owned()), None];
    assert_eq!(["Root", "Idle", "Walk"].map(name), expected);
    let file = world.folder.join("project/.smithbox/Project/HAVOK/Aliases/Character-c0000-c0000.json");
    assert!(fs::read_to_string(&file).unwrap().contains("Wurzel <ä>"));
    HavokEditor::Havok.load(&world.cx()).unwrap();
    assert_eq!(["Root", "Idle", "Walk"].map(name), expected);
}

#[test]
fn files_outside_of_the_editors() {
    let world = player();
    world.open(PLAYER);
    let files = [GRAPH, "events.txt"].map(|name| world.uid(PLAYER, name));
    world.rename_variant(files[0], "exported");
    let folder = world.folder.join("exported");
    fs::create_dir_all(&folder).unwrap();
    let written = export(&world.cx(), &files, &folder).unwrap();
    assert_eq!(written, ["c0000.hkx", "events.txt"].map(|name| folder.join(name)));
    assert_eq!(fs::read(&written[1]).unwrap(), b"events");
    let source = world.read(|project, _| Source::of(project)).unwrap();
    let exported = source.read_external(&written[0], "", None).unwrap().unwrap();
    assert_eq!(name_in(&exported), "exported");
    assert_eq!(source.external_behaviors(&written[0]).unwrap(), ["c0000.hkx"]);

    // The saved files
    let binder = path(PLAYER);
    assert_eq!(source.file_names(From::Project, &binder).unwrap(), [GRAPH, SCRIPT, "events.txt"]);
    let read = |from, file: &str| source.read(from, &binder, file).unwrap().map(|document| name_in(&document));
    assert_eq!(read(From::Project, GRAPH).as_deref(), Some("vanilla"));
    assert_eq!(read(From::Game, "C0000.HKX").as_deref(), Some("vanilla"));
    assert_eq!(read(From::Game, "c0001.hkx"), None);
    assert_eq!(source.read(From::Game, &path("/chr/c0001.behbnd.dcx"), GRAPH).unwrap().map(drop), None);
    let outside = world.folder.join(format!("game{PLAYER}"));
    assert_eq!(source.external_behaviors(&outside).unwrap(), [GRAPH]);
    assert!(source.external_behaviors(&world.folder.join("none")).is_err());

    // One after another
    let visited = |only_changed: bool| {
        let mut names = Vec::new();
        let visit = |name: &str, document: HavokDocument| {
            names.push((name.to_owned(), name_in(&document)));
            Ok(())
        };
        let failed = source.visit_behaviors(&binder, only_changed, |_| true, visit).unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        names
    };
    assert_eq!(visited(false), [(GRAPH.to_owned(), "vanilla".to_owned())]);
    assert_eq!(visited(true), []);
    world.save(SaveScope::All);
    assert_eq!(visited(true), [(GRAPH.to_owned(), "exported".to_owned())]);
}

/// Files without types of their own refer to those of a file beside them, also after a save.
#[test]
fn types_beside_the_file() {
    let user = havok_fixture("sdt_uses_compendium.hkx");
    let types = havok_fixture("sdt_compendium.hkx");
    let binder_path = "/chr/c1000.anibnd.dcx";
    let files = [(r"hkxa000.hkx", user.clone()), ("c1000.compendium", types)];
    let world = World::new(&[(format!("project{binder_path}"), binder(&files))].into());
    open_binder(&world.cx(), Some(LIST), Category::Animation, &path(binder_path)).unwrap();
    let uid = world.uid(binder_path, r"hkxa000.hkx");
    let doc = open_file(&world.cx(), Some(LIST), uid).unwrap();
    world.edit(|project| {
        project.mark_unsaved(doc);
        Ok(())
    });
    world.save(SaveScope::All);
    let saved = world.saved(binder_path);
    assert!(sb_havok::HavokFileInfo::read(&saved[0].bytes).uses_compendium);
    assert_eq!(saved[0].bytes, user);
}

/// Behaviors belong to the Behavior Editor, with a history and a save of their own.
#[test]
fn two_editors() {
    let world = player();
    HavokEditor::Behavior.load(&world.cx()).unwrap();
    let view = HistoryId { editor: BEHAVIOR, view: 0 };
    open_binder(&world.cx(), Some(view), Category::Behavior, &path(PLAYER)).unwrap();
    world.rename_variant(world.uid(PLAYER, GRAPH), "x");
    assert!(world.unsaved().is_empty());
    let unsaved = world.read(|project, _| HavokEditor::Behavior.unsaved(project));
    assert_eq!(unsaved.len(), 1);
    assert_eq!((&*unsaved[0].editor, &*unsaved[0].name), (BEHAVIOR, &*format!("{PLAYER} : {GRAPH}")));
    world.save(SaveScope::All);
    assert_eq!(saved_name(&world, PLAYER, GRAPH), "vanilla");
    HavokEditor::Behavior.save(&world.cx(), SaveScope::Current { view: 0 }).unwrap();
    assert_eq!(saved_name(&world, PLAYER, GRAPH), "x");
    HavokEditor::Havok.load(&world.cx()).unwrap();
    assert!(world.read(|_, bank| bank.binder(&path(PLAYER)).is_some()));
}

/// Bloodborne has the animations and the behaviors of a character in one binder, which both editors list.
#[test]
fn a_binder_of_both_editors() {
    let world = player();
    let views = [HAVOK, BEHAVIOR].map(|editor| HistoryId { editor, view: 0 });
    let open = |view: HistoryId, category| open_binder(&world.cx(), Some(view), category, &path(PLAYER)).unwrap();
    let unsaved = |editor: HavokEditor| world.read(|project, _| editor.unsaved(project).len());
    open(views[0], Category::Animation);
    open(views[1], Category::Behavior);
    for (name, editor) in [("x", HavokEditor::Behavior), ("y", HavokEditor::Havok)] {
        world.rename_variant(world.uid(PLAYER, GRAPH), name);
        assert_eq!([HavokEditor::Behavior, HavokEditor::Havok].map(unsaved), [1, 1]);
        editor.save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!(saved_name(&world, PLAYER, GRAPH), name);
        assert_eq!([HavokEditor::Behavior, HavokEditor::Havok].map(unsaved), [0, 0]);
    }

    world.rename_variant(world.uid(PLAYER, GRAPH), "z");
    HavokEditor::Havok.load(&world.cx()).unwrap();
    assert_eq!([HavokEditor::Behavior, HavokEditor::Havok].map(unsaved), [1, 0]);
    HavokEditor::Behavior.load(&world.cx()).unwrap();
    assert_eq!(world.read(|_, bank| bank.binders().len()), 0);
}

/// The Behavior Editor lists the files of binders that aren't open.
#[test]
fn statuses_of_closed_binders() {
    let game = [("a.hkx", vanilla())];
    let ours = [("a.hkx", vanilla()), ("c.hkx", vanilla())];
    let mut files: BTreeMap<_, _> = [(format!("project{PLAYER}"), binder(&ours))].into();
    files.insert(format!("game{PLAYER}"), binder(&game));
    files.insert(format!("project{CHARACTERS}"), binder(&ours));
    files.insert(format!("game{CHARACTERS}"), b"no binder".to_vec());
    let world = World::new(&files);
    let statuses = |binder: &str| {
        let binder = path(binder);
        let mut asked = 0;
        for _ in 0..400 {
            let files = world.read_files();
            if world.read(|_, bank| bank.needs_statuses(&files, &binder)) {
                asked += 1;
                refresh_statuses(&world.cx(), &binder).unwrap();
            }
            let found = world.read(|_, bank| ["A.hkx", "c.hkx"].map(|name| bank.status(&files, &binder, name)));
            if asked > 0 {
                assert!(!world.read(|_, bank| bank.needs_statuses(&files, &binder)));
                return found;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("{binder} was never compared");
    };
    assert_eq!(statuses(PLAYER), [VanillaStatus::Unchanged, VanillaStatus::Added]);
    assert_eq!(statuses(CHARACTERS), [VanillaStatus::None; 2], "the game's can't be read, which is asked once");
    assert_eq!(world.read(|_, bank| bank.binders().len()), 0);
}

#[test]
fn statuses_of_binders() {
    let world = World::of_fixture();
    let status = |binder: &str| {
        let files = world.read_files();
        (0..2000)
            .find_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(5));
                Some(binder_status(&files, &path(binder))).filter(|status| *status != VanillaStatus::None)
            })
            .unwrap()
    };
    assert_eq!(status(BEHAVIORS), VanillaStatus::Modified);
    assert_eq!(status(CHARACTERS), VanillaStatus::Unchanged);
    // Only the data of the pair differs
    let data = world.folder.join("project/map/m10/m10.hkxbdt");
    let mut changed = fs::read(&data).unwrap();
    *changed.last_mut().unwrap() ^= 1;
    fs::write(data, changed).unwrap();
    assert_eq!(status(COLLISIONS), VanillaStatus::Modified);
}
