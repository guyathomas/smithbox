//! Compares with `HavokBankCheck.cs` over many games. CHECK_DIR: the folder of its files.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use ed_havok::bank::{
    open_binder, open_file, refresh_statuses, Category, Clipboard, FileChange, HavokBank, HavokEditor, HAVOK,
};
use ed_havok::doc_model::{Draft, HavokAction, HavokDocs, Place};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_havok::HavokDocument;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, ProjectFiles, VfsPath};
use sb_settings::Settings;
use serde::Deserialize;

const LIST: HistoryId = HistoryId { editor: HAVOK, view: 0 };
const FILE: HistoryId = HistoryId { editor: HAVOK, view: 1 };

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    game: String,
    vanilla: String,
    packed: String,
    files: BTreeMap<String, String>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    binder: String,
    unmodified: bool,
    commands: Vec<String>,
    states: Vec<Vec<String>>,
    logs: Vec<Vec<String>>,
    statuses: BTreeMap<String, String>,
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut table = [0u32; 256];
    for (index, letter) in letters.iter().enumerate() {
        table[*letter as usize] = index as u32;
    }
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | table[*letter as usize]) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn path(text: &str) -> VfsPath {
    VfsPath::new(text).unwrap()
}

fn category(binder: &str) -> Category {
    if binder.contains("/map/") {
        Category::Map_Collision
    } else {
        Category::Character
    }
}

struct Lines;
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl tracing::Subscriber for Lines {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() <= tracing::Level::INFO
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => "Error",
            tracing::Level::WARN => "Warning",
            _ => "Information",
        };
        LINES.lock().unwrap().push(format!("{level}: {}", message.0));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    others: Mutex<Vec<String>>,
    vanilla: Vec<u8>,
    packed: Vec<u8>,
}

impl World {
    fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>, vanilla: Vec<u8>, packed: Vec<u8>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("havok-bank-check-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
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
        registry.module("ed-havok/bank", ed_havok::bank::register);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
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
        let world = Self { host, id, folder, others: Mutex::default(), vanilla, packed };
        HavokEditor::Havok.load(&world.cx()).unwrap();
        world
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
        let mut others = self.others.lock().unwrap();
        if !others.iter().any(|other| other == binder) {
            others.push(binder.to_owned());
        }
        let view = (others[0] == binder).then_some(LIST);
        open_binder(&self.cx(), view, category(binder), &path(binder)).unwrap();
    }

    fn uid(&self, binder: &str, file: &str) -> u32 {
        self.read(|_, bank| bank.binder(&path(binder)).unwrap().find(file).unwrap_or_else(|| panic!("{file}")).uid)
    }

    fn names(&self, binder: &str) -> Vec<String> {
        self.read(|_, bank| {
            let binder = bank.binder(&path(binder)).unwrap();
            binder.files(binder.category).map(|entry| entry.name.to_string()).collect()
        })
    }

    fn rename_variant(&self, uid: u32, name: &str) -> Result<DocId> {
        let doc = open_file(&self.cx(), None, uid)?;
        self.edit(|project| {
            let shared = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
            let mut draft = Draft::new(&shared);
            let variant = first_variant(&shared);
            draft.set_field(&variant, "name", name)?;
            let action = HavokAction::new(Description::new("edit"), doc, draft.finish()?);
            project.execute(FILE, Box::new(action)).map(drop)
        });
        Ok(doc)
    }

    fn unsaved(&self) -> Vec<String> {
        let mut names: Vec<_> = self.read(|project, _| {
            HavokEditor::Havok.unsaved(project).into_iter().map(|file| format!("* {}", file.name)).collect()
        });
        names.sort();
        names
    }

    fn statuses(&self, binder: &str) -> BTreeMap<String, String> {
        let binder = path(binder);
        for _ in 0..2000 {
            let files: ProjectFiles =
                self.host.read_project(self.id, |project| project.parts.get::<ProjectFiles>().cloned()).unwrap();
            if self.read(|_, bank| bank.binder(&binder).unwrap().needs_statuses(&files)) {
                refresh_statuses(&self.cx(), &binder).unwrap();
            }
            let statuses: BTreeMap<_, _> = self.read(|_, bank| {
                let binder = bank.binder(&binder).unwrap();
                let entries = binder.files(binder.category);
                entries.map(|entry| (entry.name.to_string(), binder.status(&files, entry.uid))).collect()
            });
            if !statuses.values().any(|status| *status == VanillaStatus::None) {
                return statuses.into_iter().map(|(name, status)| (name, format!("{status:?}"))).collect();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        BTreeMap::from([("none".to_owned(), String::new())])
    }

    fn described(&self) -> Vec<String> {
        let mut all = self.unsaved();
        for binder in self.others.lock().unwrap().iter() {
            all.extend(self.describe(binder));
        }
        all
    }

    fn describe(&self, binder: &str) -> Vec<String> {
        let on_disk = |path: &str| fs::read(self.folder.join(format!("project{path}"))).unwrap();
        let data = on_disk(binder);
        if binder.contains(".hkx") && !binder.ends_with("bhd") {
            return vec![binder.to_owned(), describe(&BinderFile::new(FileFlags::FLAG1, 0, None, data))];
        }
        let (plain, kind) = match sb_containers::is_dcx(&data) {
            true => sb_containers::decompress(&data).unwrap(),
            false => (data, DcxType::None),
        };
        let (files, rest) = if binder.ends_with("bhd") {
            let contents = on_disk(&format!("{}bdt", &binder[..binder.len() - 3]));
            let rest = format!("{:08x}", hash(&contents));
            match Bxf3::read(&plain, &contents) {
                Ok(pair) => (pair.files, rest),
                Err(_) => (Bxf4::read(&plain, &contents).unwrap().files, rest),
            }
        } else if Bnd3::is(&plain) {
            (Bnd3::from_bytes(&plain).unwrap().files, String::new())
        } else {
            (Bnd4::from_bytes(&plain).unwrap().files, String::new())
        };
        let mut lines = vec![format!("{binder} {} {:08x} {rest}", name_of(kind), hash(&plain))];
        lines.extend(files.iter().map(describe));
        lines
    }

    fn run(&self, binder: &str, command: &str, edits: &mut u32) -> Vec<String> {
        let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
        let uids = |names: &str| names.split('|').map(|name| self.uid(binder, name)).collect::<Vec<_>>();
        let change = match verb {
            "reopen" => {
                self.open(binder);
                None
            }
            "edit" => {
                let (file, from) = rest.split_once(" in ").unwrap_or((rest, binder));
                if from != binder {
                    self.open(from);
                }
                if self.rename_variant(self.uid(from, file), &format!("edit {edits}")).is_err() {
                    return vec!["!failed".to_owned()];
                }
                *edits += 1;
                None
            }
            "paste" => {
                let (names, from) = rest.split_once(" from ").unwrap_or((rest, binder));
                if from != binder {
                    self.open(from);
                }
                let uids: Vec<_> = names.split('|').map(|name| self.uid(from, name)).collect();
                Some(FileChange::Paste(self.read(|_, bank| Clipboard::copy(bank, &uids)).unwrap()))
            }
            "delete" => Some(FileChange::Delete(uids(rest))),
            "rename" => {
                let (file, name) = rest.split_once(" to ").unwrap();
                Some(FileChange::Rename { file: self.uid(binder, file), name: name.to_owned() })
            }
            "insert" => {
                let data = |name: &str| match name.ends_with(".dcx") {
                    true => self.packed.clone(),
                    false => self.vanilla.clone(),
                };
                Some(FileChange::Insert(rest.split('|').map(|name| (name.to_owned(), data(name))).collect()))
            }
            "compress" => Some(FileChange::Compress(uids(rest))),
            "recompress" => {
                let (names, kind) = rest.split_once(' ').unwrap();
                Some(FileChange::Recompress(uids(names), serde_json::from_value(kind.into()).unwrap()))
            }
            "undo" => {
                self.edit(|project| project.undo(LIST).map(drop));
                None
            }
            "redo" => {
                self.edit(|project| project.redo(LIST).map(drop));
                None
            }
            "save" => {
                let report = HavokEditor::Havok.save(&self.cx(), SaveScope::All).unwrap();
                assert!(report.warnings.is_empty(), "{:?}", report.warnings);
                return self.described();
            }
            "savefile" => {
                if open_file(&self.cx(), Some(LIST), self.uid(binder, rest)).is_err() {
                    return vec!["!failed".to_owned()];
                }
                if let Err(error) = HavokEditor::Havok.save(&self.cx(), SaveScope::Current { view: 0 }) {
                    return vec![format!("!{error}")];
                }
                return self.described();
            }
            _ => panic!("{command}"),
        };
        if let Some(change) = change {
            if let Err(error) = change.execute(&self.cx(), LIST, &path(binder)) {
                return vec![format!("!{error}")];
            }
        }
        let mut names = self.names(binder);
        names.extend(self.unsaved());
        names
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn first_variant(document: &HavokDocument) -> Place {
    Place::parse(document, document.root, "namedVariants[0]").unwrap()
}

fn hash(data: &[u8]) -> u32 {
    data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619))
}

fn name_of(kind: DcxType) -> String {
    serde_json::to_value::<DcxType>(kind).unwrap().as_str().unwrap().to_owned()
}

fn describe(file: &BinderFile) -> String {
    let (plain, compression) = match sb_containers::is_dcx(&file.bytes) {
        true => sb_containers::decompress(&file.bytes).unwrap(),
        false => (file.bytes.clone(), DcxType::None),
    };
    let (kind, compression) = (name_of(file.compression_type), name_of(compression));
    let name = file.name.as_deref().unwrap_or_default();
    format!("{name}|{}|{}|{kind}|{compression}|{:08x}", file.id, file.flags.bits(), hash(&plain))
}

/// C# marks open files too when their compression is undone. The list is unsaved then.
fn without_marks(lines: &[String]) -> Vec<String> {
    let lists: Vec<_> = lines.iter().filter_map(|line| line.strip_suffix("unsaved file actions (paste, delete, rename, insert or compression)")).collect();
    let is_file = |line: &str| line.starts_with("* ") && !line.contains("unsaved file actions") && lists.iter().any(|list| line.starts_with(list));
    lines.iter().filter(|line| !is_file(line)).cloned().collect()
}

fn relevant(lines: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = lines.iter().filter(|line| !line.contains("compendium with Id")).cloned().collect(); lines.sort(); lines
}

#[test]
fn as_csharp() {
    let _ = tracing::subscriber::set_global_default(Lines);
    let folder = PathBuf::from(std::env::var("CHECK_DIR").expect("CHECK_DIR"));
    let only = std::env::var("CHECK_ONLY").unwrap_or_default();
    let with_logs = std::env::var("CHECK_LOGS").is_ok();
    let mut paths: Vec<_> = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let mut total = 0;
    for file in paths.into_iter().filter(|file| file.extension().is_some_and(|e| e == "json")) {
        let fixture: Fixture = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let game: ProjectType = fixture.game.parse().unwrap();
        let files: BTreeMap<_, _> = fixture.files.iter().map(|(p, data)| (p.clone(), from_base64(data))).collect();
        let (vanilla, packed) = (from_base64(&fixture.vanilla), from_base64(&fixture.packed));
        let (mut bad, mut steps) = (0, 0);
        for case in fixture.cases.iter().filter(|case| case.name.contains(&only)) {
            let world = World::new(game, &files, vanilla.clone(), packed.clone());
            world.host.shared.update::<Settings, _>(|all| {
                all.havok_editor.HavokEditor_Allow_Unmodified_Save = case.unmodified
            });
            world.open(&case.binder);
            let mut edits = 0;
            let mut is_bad = false;
            for (number, (command, expected)) in case.commands.iter().zip(&case.states).enumerate() {
                LINES.lock().unwrap().clear();
                steps += 1;
                let state = world.run(&case.binder, command, &mut edits);
                if without_marks(&state) != without_marks(expected) {
                    println!("## {} step {number}: {command}\n   before: {:?}", case.name, &case.commands[..number]);
                    for line in expected.iter().filter(|line| !state.contains(line)) {
                        println!("   C#   {line}");
                    }
                    for line in state.iter().filter(|line| !expected.contains(line)) {
                        println!("   Rust {line}");
                    }
                    is_bad = true;
                    break;
                }
                let lines = LINES.lock().unwrap().clone();
                if with_logs && relevant(&lines) != relevant(&case.logs[number]) {
                    println!("## {} step {number}: {command}\n   C# log {:?}\n   Rust   {:?}", case.name, relevant(&case.logs[number]), relevant(&lines));
                }
            }
            if !is_bad {
                let statuses = world.statuses(&case.binder);
                if statuses != case.statuses {
                    println!("## {} statuses\n   C#   {:?}\n   Rust {:?}", case.name, case.statuses, statuses);
                    is_bad = true;
                }
            }
            bad += u32::from(is_bad);
        }
        println!("{game}: {bad} of {} cases differ, {steps} steps", fixture.cases.len());
        total += bad;
    }
    assert_eq!(total, 0);
}

#[allow(dead_code)]
fn unused(_: &Path) {}

#[test]
fn edited_with_compendium() {
    use sb_havok::{HavokProfile, HavokDocument};
    let folder = PathBuf::from(std::env::var("CHECK_DIR").expect("CHECK_DIR"));
    let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-havok/tests/fixtures/tagfile");
    for game in ["DS1R", "SDT", "ER", "NR", "DB_NT", "AC6"] {
        let lower = game.to_lowercase();
        let profile = HavokProfile::from_game(game).unwrap();
        let types = fs::read(made.join(format!("{lower}_compendium.hkx"))).unwrap();
        let types = Arc::new(sb_havok::file::read_compendium(&types, profile).unwrap());
        let user = fs::read(made.join(format!("{lower}_uses_compendium.hkx"))).unwrap();
        let document = HavokDocument::read(&user, profile, Some(&types)).unwrap();
        let plain = document.write().unwrap();
        let mut draft = Draft::new(&document);
        draft.set_field(&first_variant(&document), "name", "edit 0").unwrap();
        let mut edited = document.clone();
        draft.finish().unwrap().apply_to(&mut edited).unwrap();
        let edited = edited.write().unwrap();
        for (name, ours) in [("plain", plain), ("edited", edited)] {
            let theirs = fs::read(folder.join(format!("{game}_{name}.bin"))).unwrap();
            fs::write(folder.join(format!("{game}_{name}_rust.bin")), &ours).unwrap();
            println!("{game} {name}: {} C# {} Rust {}", ours == theirs, theirs.len(), ours.len());
        }
    }
}

#[test]
fn show_compendium_types() {
    use sb_havok::HavokProfile;
    let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-havok/tests/fixtures/tagfile");
    let profile = HavokProfile::from_game("SDT").unwrap();
    let types = fs::read(made.join("sdt_compendium.hkx")).unwrap();
    let types = sb_havok::file::read_compendium(&types, profile).unwrap();
    for index in [0xd6, 0xde] {
        let ty = types.types[index].unwrap();
        println!("{index:x} {} {}", ty.name, ty.identity);
        let _ = 0;
    }
    let user = fs::read(made.join("sdt_uses_compendium.hkx")).unwrap();
    let document = sb_havok::HavokDocument::read(&user, profile, Some(&Arc::new(types))).unwrap();
    for (id, record) in document.objects.iter() { println!("OBJ {} {}", id.0, record.ty().name); let mut r = record.clone(); let mut n = 0; r.visit_pointers_mut(&mut |p| { n += 1; println!("    pointer {n} {:?}", p); }); if record.ty().name.contains("Mapper") { println!("{record:?}") } }
}

const BEHAVIOR: HistoryId = HistoryId { editor: ed_havok::bank::BEHAVIOR, view: 0 };

fn small_world(files: &[(&str, &[&str])]) -> (World, Vec<u8>) {
    let folder = PathBuf::from(std::env::var("CHECK_DIR").expect("CHECK_DIR"));
    let fixture: Fixture = serde_json::from_slice(&fs::read(folder.join("BB.json")).unwrap()).unwrap();
    let vanilla = from_base64(&fixture.vanilla);
    let mut on_disk = BTreeMap::new();
    for (path, inner) in files {
        let mut binder = Bnd4::default();
        for (index, name) in inner.iter().enumerate() {
            binder.files.push(BinderFile::new(FileFlags::FLAG1, index as i32, Some((*name).to_owned()), vanilla.clone()));
        }
        on_disk.insert((*path).to_owned(), binder.to_bytes().unwrap());
    }
    (World::new(ProjectType::BB, &on_disk, vanilla.clone(), Vec::new()), vanilla)
}

fn unsaved_of(world: &World, editor: HavokEditor) -> Vec<String> {
    world.read(|project, _| editor.unsaved(project).into_iter().map(|file| file.name).collect())
}

#[test]
fn shared_binder() {
    let names: &[&str] = &["Animations/a00_0000.hkx", "Behaviors/c1000.hkx"];
    let binder = "/chr/c1000.anibnd.dcx";
    for first in [None, Some(Category::Animation)] {
        let (world, _) = small_world(&[("project/chr/c1000.anibnd.dcx", names)]);
        HavokEditor::Behavior.load(&world.cx()).unwrap();
        println!("### opened first by {first:?}");
        if let Some(category) = first {
            open_binder(&world.cx(), Some(LIST), category, &path(binder)).unwrap();
        }
        open_binder(&world.cx(), Some(BEHAVIOR), Category::Behavior, &path(binder)).unwrap();
        let before = fs::read(world.folder.join("project/chr/c1000.anibnd.dcx")).unwrap();
        let uid = world.uid(binder, "Behaviors/c1000.hkx");
        let doc = open_file(&world.cx(), Some(BEHAVIOR), uid).unwrap();
        let edit = |name: &str| {
            world.edit(|project| {
                let shared = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
                let mut draft = Draft::new(&shared);
                let variant = first_variant(&shared);
                draft.set_field(&variant, "name", name)?;
                let action = HavokAction::new(Description::new("edit"), doc, draft.finish()?);
                project.execute(BEHAVIOR, Box::new(action)).map(drop)
            })
        };
        edit("in the behavior editor");
        println!("unsaved: behavior {:?}, havok {:?}", unsaved_of(&world, HavokEditor::Behavior), unsaved_of(&world, HavokEditor::Havok));
        let report = HavokEditor::Behavior.save(&world.cx(), SaveScope::All).unwrap();
        println!("behavior editor saves all: saved {:?}, changed on disk {}", report.saved.len(), before != fs::read(world.folder.join("project/chr/c1000.anibnd.dcx")).unwrap());
        edit("again");
        HavokEditor::Havok.load(&world.cx()).unwrap();
        println!("after a reload of the Havok Editor: open {}, unsaved behavior {:?} havok {:?}", world.read(|_, bank| bank.binder(&path(binder)).is_some()), unsaved_of(&world, HavokEditor::Behavior), unsaved_of(&world, HavokEditor::Havok));
    }
}

#[test]
fn compress_after_saved_undo() {
    let binder = "/chr/c1000.chrbnd.dcx";
    let (world, _) = small_world(&[("project/chr/c1000.chrbnd.dcx", &["a.hkx", "b.hkx"])]);
    let _ = tracing::subscriber::set_global_default(Lines);
    world.open(binder);
    for command in ["compress a.hkx", "save", "undo", "compress a.hkx", "save"] {
        LINES.lock().unwrap().clear();
        println!("{command}: {:?}\n     log {:?}", world.run(binder, command, &mut 0), LINES.lock().unwrap());
    }
}

#[test]
fn unopened_binder() {
    let (world, vanilla) = small_world(&[("game/chr/c1000.chrbnd.dcx", &["a.hkx", "b.hkx"]), ("project/chr/c1000.chrbnd.dcx", &["a.hkx", "b.hkx", "c.hkx"])]);
    let _ = vanilla;
    let binder = path("/chr/c1000.chrbnd.dcx");
    refresh_statuses(&world.cx(), &binder).unwrap();
    println!("open after a refresh: {}", world.read(|_, bank| bank.binder(&binder).is_some()));
}

#[test]
fn same_names() {
    let binder = "/chr/c1000.chrbnd.dcx";
    for command in ["rename a.hkx to z.hkx", "delete a.hkx", "compress a.hkx", "recompress b.hkx.dcx DCX_DFLT_10000_24_9"] {
        let (world, _) = small_world(&[("project/chr/c1000.chrbnd.dcx", &["a.hkx", "b.hkx", "a.hkx"])]);
        world.open(binder);
        println!("{command}");
        if command.starts_with("recompress") { world.run(binder, "compress b.hkx", &mut 0); }
        println!("   list {:?}", world.run(binder, command, &mut 0));
        println!("   saved {:?}", world.run(binder, "save", &mut 0));
    }
}

#[test]
fn damaged_game_binder() {
    let binder = path("/chr/c1000.chrbnd.dcx");
    let (world, _) = small_world(&[("game/chr/c1000.chrbnd.dcx", &["a.hkx"]), ("project/chr/c1000.chrbnd.dcx", &["a.hkx", "b.hkx"])]);
    fs::write(world.folder.join("game/chr/c1000.chrbnd.dcx"), b"not a binder at all, but some text").unwrap();
    world.open(binder.as_str());
    let files: ProjectFiles = world.host.read_project(world.id, |project| project.parts.get::<ProjectFiles>().cloned()).unwrap();
    for _ in 0..3 {
        for _ in 0..200 {
            if world.read(|_, bank| bank.binder(&binder).unwrap().needs_statuses(&files)) { break; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        println!("needs statuses {}, refresh {:?}", world.read(|_, bank| bank.binder(&binder).unwrap().needs_statuses(&files)), refresh_statuses(&world.cx(), &binder).err().map(|e| e.to_string()));
    }
}

#[test]
fn damaged_dcx() {
    let binder = "/chr/c1000.chrbnd.dcx";
    for command in ["recompress y.b.hkx.dcx|bad.hkx.dcx DCX_DFLT_11000_44_9", "recompress y.b.hkx.dcx DCX_KRAK", "edit bad.hkx.dcx"] {
        let (world, vanilla) = small_world(&[("project/chr/c1000.chrbnd.dcx", &["x.hkx"])]);
        let _ = tracing::subscriber::set_global_default(Lines);
        let packed = sb_containers::compress(&vanilla, DcxType::DcxDflt10000_44_9).unwrap();
        let mut bad = packed.clone();
        let middle = bad.len() / 2;
        bad[middle..middle + 200].fill(0x55);
        let mut files = Bnd4::default();
        for (index, (name, data)) in [("x.hkx", vanilla), ("y.b.hkx.dcx", packed), ("bad.hkx.dcx", bad)].into_iter().enumerate() {
            files.files.push(BinderFile::new(FileFlags::FLAG1, index as i32, Some(name.to_owned()), data));
        }
        fs::write(world.folder.join("project/chr/c1000.chrbnd.dcx"), files.to_bytes().unwrap()).unwrap();
        world.open(binder);
        LINES.lock().unwrap().clear();
        println!("{command}: {:?}\n   log {:?}", world.run(binder, command, &mut 0), LINES.lock().unwrap());
        LINES.lock().unwrap().clear();
        let saved = HavokEditor::Havok.save(&world.cx(), SaveScope::All);
        println!("   save {:?}\n   log {:?}\n   unsaved {:?}", saved.map(|r| (r.saved.len(), r.warnings)).map_err(|e| e.to_string()), LINES.lock().unwrap(), world.unsaved());
    }
}
