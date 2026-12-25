//! `tests/fixtures/behavior_scan` is made by `parity-app/Generators/HavokBehaviorScan.cs`: what the C# app finds in small
//! projects. Their binders are made here from the same recipe, with the behavior files of `tests/fixtures/behavior`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

use ed_havok::bank::{open_binder, open_file, Category, FileChange, HavokBank, HavokEditor, BEHAVIOR, HAVOK};
use ed_havok::behavior_core::{
    behavior_binders, category_size, find_behavior_binder, format_animation_name, parse_animation_name, Animations,
    Behavior, BehaviorFiles, Bookmark, Bookmarks, CharacterAnimations, Found, IndexProgress, KeptTarget, Locators,
    ObjectLocator, Scan, ScanResult, ScanScope, ScanState, Search, SearchMode, Sink, Symbols, Target, MAX_RESULTS,
};
use ed_havok::doc_model::{Draft, HavokAction, HavokDoc, HavokDocs, HavokMeta, Place};
use parking_lot::Mutex;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_havok::{profile, HavokDocument, ObjectId};
use sb_io::SoulsFile;
use sb_project::project_model::{GameProfile, ProjectModel};
use sb_project::vfs::{english, OpenOptions, ProjectFiles, VfsPath};
use sb_settings::{Assets, Localization, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;

const VIEW: HistoryId = HistoryId { editor: BEHAVIOR, view: 0 };
const OTHER_VIEW: HistoryId = HistoryId { editor: BEHAVIOR, view: 1 };

fn shared_file(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior").join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// One of the shared behavior files.
fn read(name: &str) -> HavokDocument {
    let profile = match name.split(['.', '_']).next() {
        Some("er") => &profile::ER,
        Some("ds3") => &profile::DS3,
        _ => &profile::SDT,
    };
    HavokDocument::read(&shared_file(name), profile, None).unwrap()
}

fn answers<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior_scan").join(name);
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

type Job = Box<dyn FnOnce(TaskContext) + Send>;

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    /// What the next task does.
    job: Arc<Mutex<Option<Job>>>,
}

impl World {
    /// `files` are those in the folders `game` and `project`.
    fn new(game: ProjectType, files: &[(String, Vec<u8>)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("havok-behavior-scan-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let put = |path: String, data: &[u8]| {
            fs::create_dir_all(folder.join(&path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        };
        for part in ["game", "project", "names/project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            put(path.clone(), data);
            put(format!("names/project{}", &path[path.find('/').unwrap()..]), b"");
        }

        let job: Arc<Mutex<Option<Job>>> = Arc::default();
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-havok/bank", ed_havok::bank::register);
        let next = job.clone();
        registry.module("ed-havok/test", move |r| {
            r.task("test/run", move |cx, (): ()| {
                let job = next.lock().take().unwrap();
                job(cx);
                Ok(())
            });
        });
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let fill = |project: &mut Project| {
            // The lists of a real game have thousands of binders that aren't here. Those of this one are empty, so it lists
            // what is in the folder
            let descriptor = |project_type, project_path: &str| Descriptor {
                project_type,
                project_path: folder.join(project_path).display().to_string(),
                data_path: folder.join("game").display().to_string(),
                ..Descriptor::default()
            };
            let settings = project.shared.get::<Settings>();
            // Only Bloodborne has behaviors in binders of animations
            let names = match game {
                ProjectType::BB => descriptor(game, "project"),
                _ => descriptor(ProjectType::DB, "names/project"),
            };
            let (model, _) = ProjectModel::open(&names, &settings, &english(), |_| Ok(()))?;
            let descriptor = descriptor(game, "project");
            let options =
                OpenOptions { prefer_loose: false, dictionaries: Assets::path("UXM Dictionaries"), text: english() };
            let (files, _) = ProjectFiles::open(&descriptor, &options, |_, _| Ok(()))?;
            project.parts.insert(files.clone());
            project.parts.insert(ProjectModel { descriptor, files, profile: GameProfile::of(game), ..model });
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder, job };
        HavokEditor::Behavior.load(&world.cx()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn words(&self) -> Arc<Localization> {
        self.host.shared.get::<Localization>()
    }

    /// Runs something as a task, which can cancel itself.
    fn start(&self, job: impl FnOnce(TaskContext) + Send + 'static) -> TaskId {
        *self.job.lock() = Some(Box::new(job));
        let call = Call { name: "test/run".to_owned(), project: Some(self.id), args: serde_json::Value::Null };
        match self.host.call(call).unwrap() {
            Answer::Json(id) => TaskId(id.parse().unwrap()),
            answer => panic!("{answer:?}"),
        }
    }

    fn wait(&self, task: TaskId) {
        self.host.shared.tasks().wait(task).unwrap();
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn put(&self, name: &str, data: &[u8]) {
        let file = self.folder.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data).unwrap();
    }

    fn open_binder(&self, view: HistoryId, binder: &str) {
        open_binder(&self.cx(), Some(view), Category::Behavior, &path(binder)).unwrap();
    }

    fn uid(&self, binder: &str, file: &str) -> u32 {
        self.read(|project| {
            let bank = project.parts.get::<HavokBank>().unwrap();
            bank.binder(&path(binder)).unwrap().find(file).unwrap_or_else(|| panic!("{file}")).uid
        })
    }

    fn open(&self, view: HistoryId, binder: &str, file: &str) -> DocId {
        self.open_binder(view, binder);
        open_file(&self.cx(), Some(view), self.uid(binder, file)).unwrap()
    }

    fn with_doc<R>(&self, doc: DocId, read: impl FnOnce(&HavokDoc) -> R) -> R {
        self.read(|project| read(project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap()))
    }

    /// The first object with a name.
    fn named(&self, doc: DocId, name: &str) -> Place {
        self.with_doc(doc, |doc| {
            let symbols = Symbols::of(doc).unwrap();
            find(&Behavior::new(doc.document(), &symbols), name)
        })
    }

    fn change(&self, doc: DocId, change: impl FnOnce(&mut Draft) -> Result<()>) {
        self.edit(|project| {
            let shared = project.parts.get::<HavokDocs>()?.get(doc)?.shared();
            let mut draft = Draft::new(&shared);
            change(&mut draft)?;
            let action = HavokAction::new(Description::new("edit"), doc, draft.finish()?);
            project.execute(VIEW, Box::new(action)).map(drop)
        });
    }

    fn rename(&self, doc: DocId, from: &str, to: &str) {
        let place = self.named(doc, from);
        self.change(doc, |draft| draft.set_field(&place, "name", to));
    }

    fn undo(&self) {
        self.edit(|project| project.undo(VIEW).map(drop));
    }

    fn redo(&self) {
        self.edit(|project| project.redo(VIEW).map(drop));
    }

    fn save(&self) {
        let report = HavokEditor::Behavior.save(&self.cx(), SaveScope::All).unwrap();
        assert!(report.failed.is_empty(), "{report:?}");
    }

    fn names(&self, binder: &str) -> Option<Vec<String>> {
        let names = self.read(|project| BehaviorFiles::names(project, &path(binder)));
        names.map(|names| names.iter().map(|name| name.to_string()).collect())
    }

    /// Searches for states, in the scope that the first view has.
    fn find_states(&self, scope: ScanScope, text: &str) -> Vec<String> {
        let scan = Scan::default();
        self.search(&scan, VIEW, scope, &search(SearchMode::State, text)).unwrap();
        self.lines(&scan)
    }

    fn search(&self, scan: &Scan<Found>, view: HistoryId, scope: ScanScope, search: &Search) -> Result<()> {
        let meta = HavokMeta::of(&self.host.shared);
        scan.run(&self.cx(), view, scope, |behavior, sink| search.find(behavior, &meta, sink))
    }

    fn lines(&self, scan: &Scan<Found>) -> Vec<String> {
        let words = self.words();
        scan.read(|scanned| scanned.results.iter().map(|result| line(result, &words)).collect())
    }

    /// Where the results lead in a file: the names of objects.
    fn targets<T>(&self, scan: &Scan<T>, doc: DocId) -> Vec<Option<String>> {
        let target = |doc: &HavokDoc, result: &ScanResult<T>| match result.target.as_ref()?.find(doc)? {
            Target::Object(place) => {
                let symbols = Symbols::of(doc).unwrap();
                Some(Behavior::new(doc.document(), &symbols).text(&place, "name").to_owned())
            }
            Target::Event(index) => Some(format!("event {index}")),
            Target::Variable(index) => Some(format!("variable {index}")),
        };
        self.with_doc(doc, |doc| scan.read(|scanned| scanned.results.iter().map(|r| target(doc, r)).collect()))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn find(behavior: &Behavior, name: &str) -> Place {
    let is_it = |object: &&Place| behavior.text(object, "name") == name;
    behavior.symbols.objects().iter().find(is_it).unwrap_or_else(|| panic!("{name}")).clone()
}

fn search(mode: SearchMode, text: &str) -> Search {
    Search { mode, text: text.to_owned(), exact: false }
}

/// A result as the generator writes it.
fn line(result: &ScanResult<Found>, words: &Localization) -> String {
    let (target, jump) = match result.target.as_ref().unwrap() {
        KeptTarget::Object { locator, .. } => (locator_line(locator), "Outline -1".to_owned()),
        KeptTarget::Event(index) => ("-".to_owned(), format!("Event {index}")),
        KeptTarget::Variable(index) => ("-".to_owned(), format!("Variable {index}")),
    };
    format!("{}|{target}|{jump}|{}", result.file.label(), result.found.text(words))
}

fn locator_line(ObjectLocator { class, name, ordinal }: &ObjectLocator) -> String {
    format!("{class} {ordinal} {name}")
}

fn binder(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let file = |(id, (name, data)): (i32, &(&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id, Some((*name).to_owned()), data.clone())
    };
    let bnd = Bnd4 { files: (0..).zip(files).map(file).collect(), version: "07D7R6".to_owned(), ..Bnd4::default() };
    sb_containers::compress(&bnd.to_bytes().unwrap(), DcxType::DcxDflt10000_44_9).unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    name: String,
    from: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Recipe {
    path: String,
    files: Vec<Item>,
}

impl Recipe {
    fn make(&self) -> Vec<u8> {
        if self.files.is_empty() {
            return b"This is no binder".to_vec();
        }
        let data = |from: &str| match from {
            "broken" => shared_file("er.hkx")[..100].to_vec(),
            from => shared_file(from),
        };
        binder(&self.files.iter().map(|file| (&*file.name, data(&file.from))).collect::<Vec<_>>())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Listed {
    binder: String,
    files: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ScanCase {
    scope: ScanScope,
    mode: SearchMode,
    text: String,
    exact: bool,
    unsaved: Option<String>,
    shown: String,
    results: Vec<String>,
    failed: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Answers {
    game: Vec<Recipe>,
    project: Vec<Recipe>,
    index: Vec<Listed>,
    failed: usize,
    scans: Vec<ScanCase>,
    /// After the selector `Shared` was put in the place of the state machine that everything was in.
    alone: ScanCase,
    locators: BTreeMap<String, String>,
}

impl Answers {
    fn world(&self, game: ProjectType) -> World {
        let made = |folder: &str, recipes: &[Recipe]| {
            recipes.iter().map(|recipe| (format!("{folder}{}", recipe.path), recipe.make())).collect::<Vec<_>>()
        };
        World::new(game, &[made("game", &self.game), made("project", &self.project)].concat())
    }

    fn all() -> impl Iterator<Item = (ProjectType, Self)> {
        let games = [("er", ProjectType::ER), ("ds3", ProjectType::DS3), ("sdt", ProjectType::SDT)];
        games.into_iter().map(|(name, game)| (game, answers(&format!("{name}.json"))))
    }

    /// Those of Elden Ring.
    fn first() -> (World, Self) {
        let answers: Self = answers("er.json");
        (answers.world(ProjectType::ER), answers)
    }
}

const PLAYER: &str = "/chr/c0000.behbnd.dcx";
const PLAYER_FILE: &str = r"N:\GR\data\Behaviors\c0000.hkx";
const ENEMY: &str = "/chr/c4000.behbnd.dcx";
const ENEMY_FILE: &str = "Behaviors/c4000.hkx";

#[test]
fn names_of_animations() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Parsed {
        name: Option<String>,
        size: i64,
        id: Option<i64>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Formatted {
        category: i64,
        id: i64,
        size: i64,
        name: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Names {
        parsed: Vec<Parsed>,
        formatted: Vec<Formatted>,
    }
    let names: Names = answers("names.json");
    for Parsed { name, size, id } in &names.parsed {
        assert_eq!(parse_animation_name(name.as_deref().unwrap_or_default(), *size), *id, "{name:?} {size}");
    }
    for Formatted { category, id, size, name } in &names.formatted {
        assert_eq!(format_animation_name(*category, *id, *size), *name);
    }
    // C# fails for these
    for name in ["a99999999999999999999_0", "a0_99999999999999999999", "a9223372036854775807_1"] {
        assert_eq!(parse_animation_name(name, 1_000_000), None, "{name}");
    }
    assert_eq!(format_animation_name(i64::MIN, 0, 10_000), "a-9223372036854775808_0000");
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Character {
    character: String,
    category_size: i64,
    is_damaged: bool,
    time_acts: Vec<String>,
    categories: Vec<String>,
    files: Vec<String>,
}

impl Character {
    fn check(&self, read: &CharacterAnimations) {
        let name = &self.character;
        assert_eq!((&read.character, read.category_size), (name, self.category_size));
        assert_eq!(read.error.is_some(), self.is_damaged, "{name} {:?}", read.error);
        assert_eq!((read.time_act_entries(), read.files()), (self.time_acts.len(), self.files.len()), "{name}");
        for line in &self.time_acts {
            let (id, time_act) = line.split_once(' ').unwrap();
            assert_eq!(read.time_act(id.parse().unwrap()), Some(time_act), "{name} {id}");
        }
        for line in &self.categories {
            let (id, categories) = line.split_once(' ').unwrap();
            let found: Vec<_> = read.categories(id.parse().unwrap()).map(|category| category.to_string()).collect();
            assert_eq!(found.join(","), categories, "{name} {id}");
        }
        for file in &self.files {
            assert!(read.has_file(file) && read.has_file(&file.to_uppercase()), "{name} {file}");
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AnimationCase {
    game: ProjectType,
    files: BTreeMap<String, String>,
    characters: Vec<Character>,
}

impl AnimationCase {
    fn world(&self) -> World {
        let files = self.files.iter().map(|(path, data)| (format!("project{path}"), from_base64(data)));
        World::new(self.game, &files.collect::<Vec<_>>())
    }
}

#[test]
fn animations_of_characters() {
    for case in answers::<Vec<AnimationCase>>("animations.json") {
        let world = case.world();
        assert_eq!(category_size(case.game), case.characters[0].category_size);
        for character in &case.characters {
            let read = Animations::load(&world.cx(), &character.character).unwrap();
            // Those of a character are kept by its name without case
            let expected = Character { character: read.character.clone(), ..character.clone() };
            assert!(read.character.eq_ignore_ascii_case(&character.character));
            expected.check(&read);
        }
    }
}

#[test]
fn animations_are_kept_until_they_are_forgotten() {
    let case = answers::<Vec<AnimationCase>>("animations.json").swap_remove(0);
    let world = case.world();
    let get = || world.read(|project| Animations::get(project, "C1000"));
    assert!(get().is_none());
    let read = Animations::load(&world.cx(), "c1000").unwrap();
    assert!(read.error.is_some());
    assert!(Arc::ptr_eq(&read, &get().unwrap()));

    // The damaged binder is repaired. A name with folders as the games write them
    let file = r"N:\GR\data\hkx\a001_012001.hkx";
    world.put("project/chr/c1000_div00.anibnd.dcx", &binder(&[(file, b"hkx".to_vec())]));
    assert!(Arc::ptr_eq(&read, &Animations::load(&world.cx(), "c1000").unwrap()));
    world.edit(|project| {
        Animations::forget(project, "C1000");
        Ok(())
    });
    assert!(get().is_none());
    let again = Animations::load(&world.cx(), "c1000").unwrap();
    assert!(again.error.is_none() && again.has_file("a001_012001") && again.has_file("a001_012000"));
    assert!(!read.has_file("a001_012001"));

    // Many ask at once: it is read once, and all get the same
    let same: Vec<_> = std::thread::scope(|scope| {
        let ask = || scope.spawn(|| Animations::load(&world.cx(), "c0000").unwrap());
        let asked: Vec<_> = (0..4).map(|_| ask()).collect();
        asked.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    assert!(same.iter().all(|read| Arc::ptr_eq(read, &same[0])));
}

#[test]
fn a_cancelled_load_of_animations_leaves_nothing() {
    let case = answers::<Vec<AnimationCase>>("animations.json").swap_remove(0);
    let world = case.world();
    let (sender, receiver) = channel();
    let task = world.start(move |cx| {
        cx.shared().tasks().cancel(cx.shared().tasks().list()[0].id).unwrap();
        sender.send(Animations::load(&cx, "c0000").unwrap_err().code).unwrap();
    });
    world.wait(task);
    assert_eq!(receiver.recv().unwrap(), ErrorCode::Cancelled);
    assert!(world.read(|project| Animations::get(project, "c0000")).is_none());
    case.characters[0].check(&Animations::load(&world.cx(), "c0000").unwrap());
}

#[test]
fn locators() {
    for (_, answers) in Answers::all() {
        for (name, expected) in &answers.locators {
            let document = read(name);
            let symbols = Symbols::new(&document).unwrap();
            let behavior = Behavior::new(&document, &symbols);
            let locators = Locators::new(behavior);
            let found: Vec<_> = symbols.objects().iter().map(|object| locators.get(object).unwrap()).collect();
            assert_eq!(found.iter().map(locator_line).collect::<Vec<_>>().join("\n"), *expected, "{name}");
            for (locator, object) in found.iter().zip(symbols.objects()) {
                assert_eq!(locator.find(&behavior).as_ref(), Some(object), "{name} {locator:?}");
            }

            let none = |locator: ObjectLocator| assert_eq!(locator.find(&behavior), None, "{name} {locator:?}");
            none(ObjectLocator { ordinal: -1, ..found[0].clone() });
            none(ObjectLocator { ordinal: 1, ..found[0].clone() });
            none(ObjectLocator { class: "NamedVariant".to_owned(), ..found[0].clone() });
            assert_eq!(locators.get(&Place::from(document.root).item(9)), None);
        }
    }
}

#[test]
fn searches_as_csharp() {
    for (game, answers) in Answers::all() {
        let world = answers.world(game);
        let check = |case: &ScanCase| {
            let (binder, file) = if case.shown == "c0000" { (PLAYER, PLAYER_FILE) } else { (ENEMY, ENEMY_FILE) };
            world.open(VIEW, binder, file);
            let scan = Scan::default();
            let search = Search { mode: case.mode, text: case.text.clone(), exact: case.exact };
            world.search(&scan, VIEW, case.scope, &search).unwrap();
            let what = format!("{game:?} {:?} {search:?}", case.scope);
            assert_eq!(world.lines(&scan), case.results, "{what}");
            scan.read(|scanned| {
                assert_eq!(scanned.state, ScanState::Done);
                let failed: Vec<_> = scanned.failed.iter().map(|(name, _)| name.as_str()).collect();
                assert_eq!(failed, case.failed, "{what}");
            });
        };
        let (saved, unsaved): (Vec<_>, Vec<_>) = answers.scans.iter().partition(|case| case.unsaved.is_none());
        saved.into_iter().for_each(check);
        let doc = world.open(OTHER_VIEW, ENEMY, ENEMY_FILE);
        world.rename(doc, "Attack3001", "Attack3001_Edited");
        unsaved.into_iter().for_each(check);
        let graph = world.with_doc(doc, |doc| Symbols::of(doc).unwrap().graphs[0].clone());
        let selector = world.named(doc, "Shared");
        world.change(doc, |draft| draft.set_field(&graph, "rootGenerator", selector.object));
        check(&answers.alone);
        assert!(answers.alone.results.iter().any(|result| result.ends_with("in -")));
    }
}

#[test]
fn file_names_as_csharp() {
    for (game, answers) in Answers::all() {
        let world = answers.world(game);
        assert_eq!(world.read(BehaviorFiles::progress).unwrap(), progress(0, 7, 0));
        assert_eq!(world.names(PLAYER), None);
        BehaviorFiles::load(&world.cx()).unwrap();
        assert_eq!(world.read(BehaviorFiles::progress).unwrap(), progress(7, 7, answers.failed));
        let binders = world.read(behavior_binders).unwrap();
        let names: Vec<_> = binders.iter().map(|binder| (&*binder.name, world.names(binder.path.as_str()))).collect();
        let expected: Vec<_> = answers.index.iter().map(|listed| (&*listed.binder, listed.files.clone())).collect();
        assert_eq!(names, expected);
        // An open binder has the same list
        for (binder, expected) in binders.iter().zip(&answers.index).filter(|(_, listed)| listed.files.is_some()) {
            world.open_binder(VIEW, binder.path.as_str());
            assert_eq!(world.names(binder.path.as_str()), expected.files);
        }
    }
}

fn progress(done: usize, total: usize, failed: usize) -> IndexProgress {
    IndexProgress { done, total, failed }
}

#[test]
fn file_names_follow_the_bank() {
    let (world, _) = Answers::first();
    BehaviorFiles::load(&world.cx()).unwrap();
    let first = world.names(ENEMY).unwrap();
    // A binder is read once, whatever happens to it then
    world.put(&format!("project{ENEMY}"), b"This is no binder");
    BehaviorFiles::load(&world.cx()).unwrap();
    assert_eq!(world.names(ENEMY).as_ref(), Some(&first));
    world.put(&format!("project{ENEMY}"), &binder(&[(ENEMY_FILE, shared_file("er.hkx"))]));

    let renamed = vec!["Behaviors/new.hkx".to_owned()];
    let rename = || {
        world.open_binder(VIEW, ENEMY);
        let change = FileChange::Rename { file: world.uid(ENEMY, ENEMY_FILE), name: "new".to_owned() };
        change.execute(&world.cx(), VIEW, &path(ENEMY)).unwrap();
    };
    rename();
    assert_eq!(world.names(ENEMY).as_ref(), Some(&renamed));
    world.undo();
    assert_eq!(world.names(ENEMY).as_ref(), Some(&first));
    world.redo();

    // What is thrown away has to be read again
    HavokEditor::Behavior.load(&world.cx()).unwrap();
    assert_eq!(world.names(ENEMY), None);
    BehaviorFiles::load(&world.cx()).unwrap();
    assert_eq!(world.names(ENEMY).as_ref(), Some(&first));

    // A saved list stays when the bank closes the binder
    rename();
    world.save();
    world.edit(|project| project.forget(VIEW));
    world.open_binder(VIEW, PLAYER);
    let is_open = world.read(|project| project.parts.get::<HavokBank>().unwrap().binder(&path(ENEMY)).is_some());
    assert!(!is_open);
    assert_eq!(world.names(ENEMY), Some(renamed));
}

/// Its behaviors are beside its animations, so the Havok Editor can have the binder open too.
#[test]
fn file_names_of_bloodborne() {
    const BINDER: &str = "/chr/c0000.anibnd.dcx";
    let files = [r"N:\SPRJ\chr\c0000\hkx\a000\a000_000000.hkx", r"N:\SPRJ\Export\Behaviors\c0000.hkx", "c0000.tae"];
    let data = binder(&files.map(|name| (name, shared_file("ds3_odd.hkx"))));
    let world = World::new(ProjectType::BB, &[(format!("project{BINDER}"), data)]);
    BehaviorFiles::load(&world.cx()).unwrap();
    let graph = Some(vec![files[1].to_owned()]);
    assert_eq!(world.names(BINDER), graph);

    let view = HistoryId { editor: HAVOK, view: 0 };
    open_binder(&world.cx(), Some(view), Category::Animation, &path(BINDER)).unwrap();
    assert_eq!(world.names(BINDER), graph);
    let change = FileChange::Rename { file: world.uid(BINDER, files[1]), name: "new".to_owned() };
    change.execute(&world.cx(), view, &path(BINDER)).unwrap();
    assert_eq!(world.names(BINDER), Some(vec![r"N:\SPRJ\Export\Behaviors\new.hkx".to_owned()]));
    // That editor closes, and throws the new name away
    world.edit(|project| {
        HavokEditor::Havok.unload(project);
        Ok(())
    });
    assert_eq!(world.names(BINDER), None);
    BehaviorFiles::load(&world.cx()).unwrap();
    assert_eq!(world.names(BINDER), graph);
}

#[test]
fn a_cancelled_index_goes_on() {
    let (world, answers) = Answers::first();
    let (sender, receiver) = channel();
    let task = world.start(move |cx| {
        let tasks = cx.shared().tasks();
        let id = tasks.list()[0].id;
        let result = std::thread::scope(|scope| {
            let load = scope.spawn(|| BehaviorFiles::load(&cx));
            while cx.read(|project| Ok(BehaviorFiles::progress(project)?.done == 0)).unwrap_or(false) {
                std::thread::yield_now();
            }
            tasks.cancel(id).unwrap();
            load.join().unwrap()
        });
        sender.send(result).unwrap();
    });
    world.wait(task);
    let result = receiver.recv().unwrap();
    let before = world.read(BehaviorFiles::progress).unwrap();
    assert!(before.done > 0 && (result.is_err() || before.is_ready()), "{before:?} {result:?}");
    BehaviorFiles::load(&world.cx()).unwrap();
    assert_eq!(world.read(BehaviorFiles::progress).unwrap(), progress(7, 7, answers.failed));
}

#[test]
fn binders_by_name() {
    let (world, _) = Answers::first();
    let find = |name: &str| world.host.read_project(world.id, |project| find_behavior_binder(project, name));
    assert_eq!(find("C0000").unwrap().path, path(PLAYER));
    let error = find("c5000").unwrap_err();
    assert_eq!((error.code, &*error.message), (ErrorCode::NotFound, "Havok Editor: there is no binder named c5000."));
}

#[test]
fn a_scope_needs_a_file() {
    let (world, _) = Answers::first();
    let scan = Scan::default();
    let attack = search(SearchMode::State, "Attack3001");
    for scope in [ScanScope::File, ScanScope::Binder] {
        assert_eq!(world.search(&scan, VIEW, scope, &attack).unwrap_err().code, ErrorCode::Refused);
        assert_eq!(scan.read(|scanned| scanned.state), ScanState::New);
    }
    // Each view has its own
    world.open(OTHER_VIEW, ENEMY, ENEMY_FILE);
    world.open(VIEW, PLAYER, PLAYER_FILE);
    let found = |view| {
        world.search(&scan, view, ScanScope::File, &attack).unwrap();
        world.lines(&scan)
    };
    let of_player = ["c0000/c0000.hkx|StateInfo 0 Attack3001_New|Outline -1|Attack_SM › Attack3001_New  [id 1]"];
    assert_eq!(found(VIEW), of_player);
    let of_enemy = ["c4000/c4000.hkx|StateInfo 0 Attack3001|Outline -1|Attack_SM › Attack3001  [id 1]"];
    assert_eq!(found(OTHER_VIEW), of_enemy);
}

#[test]
fn a_scope_needs_a_behavior_graph() {
    let (world, _) = Answers::first();
    let doc = world.open(VIEW, ENEMY, ENEMY_FILE);
    let run = |scope| {
        let scan = Scan::default();
        let result = world.search(&scan, VIEW, scope, &search(SearchMode::State, "Attack3001"));
        result.map(|()| world.lines(&scan).len()).map_err(|error| (error.code, error.message))
    };
    let refused = || {
        let error = Err((ErrorCode::Refused, "Open a behavior file to use this scope.".to_owned()));
        assert_eq!((run(ScanScope::File), run(ScanScope::Binder)), (error.clone(), error));
        assert_eq!(run(ScanScope::All), Ok(2));
    };
    assert_eq!((run(ScanScope::File), run(ScanScope::Binder)), (Ok(1), Ok(1)));

    // The file has its names still, but no graph
    let (variant, data) = world.with_doc(doc, |doc| {
        let document = doc.document();
        let graph = Symbols::of(doc).unwrap().graphs[0].clone();
        let variants = Place::from(document.root).field(document, "namedVariants").unwrap();
        let count = variants.items(document).unwrap().len();
        let leads_there = |variant: &Place| variant.target_in(document, "variant").as_ref() == Some(&graph);
        let variant = (0..count).map(|index| variants.item(index)).find(leads_there).unwrap();
        (variant, graph.target_in(document, "data").unwrap())
    });
    world.change(doc, |draft| draft.set_field(&variant, "variant", data.object));
    refused();
    // Nor the names
    world.change(doc, |draft| draft.set_field(&variant, "variant", None::<ObjectId>));
    refused();
}

#[test]
fn nothing_is_found_without_a_text() {
    let (world, _) = Answers::first();
    for mode in [SearchMode::Event, SearchMode::Variable, SearchMode::Animation, SearchMode::State, SearchMode::Name] {
        for exact in [false, true] {
            let scan = Scan::default();
            let search = Search { mode, text: "  ".to_owned(), exact };
            world.search(&scan, VIEW, ScanScope::All, &search).unwrap();
            assert_eq!(world.lines(&scan), [""; 0]);
        }
    }
}

#[test]
fn results_follow_their_objects() {
    let (world, _) = Answers::first();
    let doc = world.open(VIEW, ENEMY, ENEMY_FILE);
    let scan = Scan::default();
    world.search(&scan, VIEW, ScanScope::File, &search(SearchMode::State, "Attack300")).unwrap();
    let names = |numbers: &[u32]| numbers.iter().map(|n| Some(format!("Attack300{n}"))).collect::<Vec<_>>();
    assert_eq!(world.targets(&scan, doc), names(&[0, 1, 2, 3, 4, 5, 6, 7]));

    // Another name doesn't matter, and neither does another place in the list
    world.rename(doc, "Attack3003", "Else");
    let machine = world.named(doc, "Attack_SM");
    let states = world.with_doc(doc, |doc| machine.field(doc.document(), "states").unwrap());
    world.change(doc, |draft| draft.remove(&states, 1));
    let mut expected = names(&[0, 1, 2, 3, 4, 5, 6, 7]);
    expected[3] = Some("Else".to_owned());
    // One that is gone isn't replaced by another one
    expected[1] = None;
    assert_eq!(world.targets(&scan, doc), expected);
    world.rename(doc, "Attack3002", "Attack3001");
    expected[2] = Some("Attack3001".to_owned());
    assert_eq!(world.targets(&scan, doc), expected);

    // The same object is there again after undoing it
    for _ in 0..3 {
        world.undo();
    }
    assert_eq!(world.targets(&scan, doc), names(&[0, 1, 2, 3, 4, 5, 6, 7]));
    for _ in 0..3 {
        world.redo();
    }
    assert_eq!(world.targets(&scan, doc), expected);
    // After a step of the future was replaced by another one
    for _ in 0..3 {
        world.undo();
    }
    world.change(doc, |draft| draft.remove(&states, 0));
    let mut expected = names(&[0, 1, 2, 3, 4, 5, 6, 7]);
    expected[0] = None;
    assert_eq!(world.targets(&scan, doc), expected);
}

#[test]
fn results_lead_into_files_that_are_opened_later() {
    let (world, _) = Answers::first();
    let (states, events) = (Scan::default(), Scan::default());
    world.search(&states, VIEW, ScanScope::All, &search(SearchMode::State, "Attack3007")).unwrap();
    world.search(&events, VIEW, ScanScope::All, &search(SearchMode::Event, "W_Attack3050")).unwrap();
    assert_eq!(world.lines(&states).len(), 3);

    let doc = world.open(VIEW, ENEMY, ENEMY_FILE);
    let found = |doc| (world.targets(&states, doc)[2].clone(), world.targets(&events, doc)[0].clone());
    // The event is only in the file of the player
    assert_eq!(found(doc), (Some("Attack3007".to_owned()), None));
    // By name, which is another object when the names change
    world.rename(doc, "Attack3007", "Attack3008");
    assert_eq!(found(doc), (None, None));
    let doc = world.open(VIEW, PLAYER, PLAYER_FILE);
    assert_eq!(found(doc).1, Some("event 23".to_owned()));
}

#[test]
fn results_lead_into_files_that_were_closed() {
    let (world, _) = Answers::first();
    let doc = world.open(VIEW, ENEMY, ENEMY_FILE);
    let machine = world.named(doc, "Attack_SM");
    let states = world.with_doc(doc, |doc| machine.field(doc.document(), "states").unwrap());
    world.change(doc, |draft| draft.remove(&states, 1));
    let scan = Scan::default();
    world.search(&scan, VIEW, ScanScope::File, &search(SearchMode::State, "Attack300")).unwrap();
    let targets = world.targets(&scan, doc);
    assert_eq!((targets.len(), targets[1].as_deref()), (7, Some("Attack3002")));
    world.save();
    world.edit(|project| {
        HavokEditor::Behavior.unload(project);
        Ok(())
    });
    // Its document is another one now, which knows nothing of the edits before
    let doc = world.open(VIEW, ENEMY, ENEMY_FILE);
    assert_eq!(world.targets(&scan, doc), targets);
}

#[test]
fn unsaved_files_are_found_as_they_are_called_now() {
    let (world, _) = Answers::first();
    world.open_binder(VIEW, ENEMY);
    let change = FileChange::Rename { file: world.uid(ENEMY, ENEMY_FILE), name: "new".to_owned() };
    change.execute(&world.cx(), VIEW, &path(ENEMY)).unwrap();
    let of_enemy = |lines: Vec<String>| {
        lines
            .into_iter()
            .filter(|line| line.starts_with("c4000"))
            .map(|line| line.split('|').next().unwrap().to_owned())
    };
    let labels = || of_enemy(world.find_states(ScanScope::All, "Attack3001")).collect::<Vec<_>>();
    assert_eq!(labels(), ["c4000/new.hkx"]);
    // An unsaved file is searched once, with its new name
    let doc = world.open(VIEW, ENEMY, "Behaviors/new.hkx");
    world.rename(doc, "Attack3001", "Attack3001_Edited");
    assert_eq!(labels(), ["c4000/new.hkx"]);
    assert_eq!(world.find_states(ScanScope::Binder, "Attack3001_Edited").len(), 1);
    world.undo();
    world.undo();
    assert_eq!(labels(), ["c4000/c4000.hkx"]);

    // So is one that can't be read
    world.open_binder(VIEW, "/chr/c2000.behbnd.dcx");
    let broken = world.uid("/chr/c2000.behbnd.dcx", "Behaviors/c2000.hkx");
    let change = FileChange::Rename { file: broken, name: "broken".to_owned() };
    change.execute(&world.cx(), VIEW, &path("/chr/c2000.behbnd.dcx")).unwrap();
    let scan = Scan::default();
    world.search(&scan, VIEW, ScanScope::All, &search(SearchMode::State, "Attack3001")).unwrap();
    assert_eq!(scan.read(|scanned| scanned.failed[0].0.clone()), "c2000/broken.hkx");

    let delete = FileChange::Delete(vec![world.uid(ENEMY, ENEMY_FILE)]);
    delete.execute(&world.cx(), VIEW, &path(ENEMY)).unwrap();
    assert_eq!(labels(), [""; 0]);
}

#[test]
fn a_save_during_a_scan_doubles_nothing() {
    let (world, _) = Answers::first();
    world.open_binder(VIEW, ENEMY);
    let change = |change: FileChange| change.execute(&world.cx(), VIEW, &path(ENEMY)).unwrap()[0];
    let renamed = change(FileChange::Rename { file: world.uid(ENEMY, ENEMY_FILE), name: "new".to_owned() });
    let added = change(FileChange::Insert(vec![("own.hkx".to_owned(), shared_file("er.hkx"))]));
    for file in [renamed, added] {
        let doc = open_file(&world.cx(), Some(VIEW), file).unwrap();
        world.rename(doc, "Attack3001", "Attack3001_Edited");
    }
    let scan = Scan::default();
    let (search, meta) = (search(SearchMode::State, "Attack3001"), HavokMeta::of(&world.host.shared));
    let save = std::sync::Once::new();
    let work = |behavior: &Behavior, sink: &mut Sink<Found>| {
        save.call_once(|| world.save());
        search.find(behavior, &meta, sink);
    };
    scan.run(&world.cx(), VIEW, ScanScope::Binder, work).unwrap();
    let labels: Vec<_> = scan.read(|scanned| scanned.results.iter().map(|result| result.file.label()).collect());
    assert_eq!(labels, ["c4000/new.hkx", "c4000/own.hkx"]);
    // What is on the disk has these names now
    assert_eq!(world.find_states(ScanScope::Binder, "Attack3001_Edited").len(), 2);
}

/// An unsaved file has the name that another file has on the disk.
#[test]
fn a_file_whose_name_was_taken_is_scanned() {
    let (world, _) = Answers::first();
    world.open_binder(VIEW, PLAYER);
    let rename = |file: &str, name: &str| {
        let change = FileChange::Rename { file: world.uid(PLAYER, file), name: name.to_owned() };
        change.execute(&world.cx(), VIEW, &path(PLAYER)).unwrap();
    };
    rename(r"N:\GR\data\Behaviors\c9997.hkx", "other");
    rename(PLAYER_FILE, "c9997");
    let doc = world.open(VIEW, PLAYER, r"N:\GR\data\Behaviors\c9997.hkx");
    world.rename(doc, "Attack3001_New", "Attack3001_Edited");
    let found = world.find_states(ScanScope::Binder, "Attack3001");
    let found: Vec<_> = found.iter().map(|line| line.split("|Outline").next().unwrap()).collect();
    assert_eq!(found, ["c0000/c9997.hkx|StateInfo 0 Attack3001_Edited", "c0000/other.hkx|StateInfo 0 Attack3001"]);
}

/// Adds a result for each object, in the order of the walk.
fn all_objects(behavior: &Behavior, sink: &mut Sink<usize>) {
    for (number, object) in behavior.symbols.objects().iter().enumerate() {
        sink.add(number, Target::Object(object.clone()));
    }
}

#[test]
fn a_scan_stops_when_it_is_full() {
    let mut names = Vec::new();
    let data = shared_file("er.hkx");
    let of_one = {
        let document = read("er.hkx");
        Symbols::new(&document).unwrap().objects().len()
    };
    for number in 0..MAX_RESULTS / of_one + 4 {
        names.push(format!("Behaviors/b{number:03}.hkx"));
    }
    let files: Vec<_> = names.iter().map(|name| (&**name, data.clone())).collect();
    let bad = b"This is no binder".to_vec();
    let world = World::new(
        ProjectType::ER,
        &[
            ("project/chr/c0000.behbnd.dcx".to_owned(), binder(&files)),
            ("project/chr/c9999.behbnd.dcx".to_owned(), bad),
        ],
    );
    let scan = Scan::default();
    let visited = AtomicUsize::new(0);
    let count = |behavior: &Behavior, sink: &mut Sink<usize>| {
        visited.fetch_add(1, Relaxed);
        assert!(!sink.is_full());
        all_objects(behavior, sink);
    };
    scan.run(&world.cx(), VIEW, ScanScope::All, count).unwrap();
    assert_eq!(visited.into_inner(), MAX_RESULTS / of_one + 1);
    scan.read(|scanned| {
        assert!(scanned.is_full() && scanned.state == ScanState::Done);
        assert_eq!(scanned.results.len(), MAX_RESULTS);
        // In the order of the files, and in each in that of the walk
        for (number, result) in scanned.results.iter().enumerate() {
            assert_eq!((&*result.file.name, result.found), (&*names[number / of_one], number % of_one));
        }
        let notes = scanned.notes(&world.words());
        assert_eq!(notes[0], "Only the first 5000 results are listed.");
    });
    scan.clear();
    scan.read(|scanned| assert!(scanned.results.is_empty() && scanned.state == ScanState::New));
}

#[test]
fn results_are_in_the_order_of_the_binders() {
    let of = |names: &[&str]| binder(&names.iter().map(|name| (*name, shared_file("er_odd.hkx"))).collect::<Vec<_>>());
    let files: Vec<_> = (0..12)
        .map(|n| (format!("project/chr/c{n:04}.behbnd.dcx"), of(&["Behaviors/b.hkx", "Behaviors/a.hkx"])))
        .collect();
    let world = World::new(ProjectType::ER, &files);
    let scan = Scan::default();
    // The first ones take the longest
    let started = AtomicUsize::new(0);
    let slow = |_: &Behavior, sink: &mut Sink<()>| {
        std::thread::sleep(Duration::from_millis(20_u64.saturating_sub(started.fetch_add(4, Relaxed) as u64)));
        sink.add((), Target::Event(0));
    };
    scan.run(&world.cx(), VIEW, ScanScope::All, slow).unwrap();
    let labels: Vec<_> = scan.read(|scanned| scanned.results.iter().map(|result| result.file.label()).collect());
    let expected: Vec<_> = (0..12).flat_map(|n| ["b", "a"].map(|file| format!("c{n:04}/{file}.hkx"))).collect();
    assert_eq!(labels, expected);
}

#[test]
fn a_cancelled_scan_keeps_what_it_found() {
    let (world, _) = Answers::first();
    let scan = Scan::default();
    let of_task = scan.clone();
    let (sender, receiver) = channel();
    let task = world.start(move |cx| {
        let id = cx.shared().tasks().list()[0].id;
        let work = |behavior: &Behavior, sink: &mut Sink<usize>| {
            all_objects(behavior, sink);
            cx.shared().tasks().cancel(id).unwrap();
        };
        sender.send(of_task.run(&cx, VIEW, ScanScope::All, work)).unwrap();
    });
    world.wait(task);
    assert_eq!(receiver.recv().unwrap().unwrap_err().code, ErrorCode::Cancelled);
    scan.read(|scanned| {
        assert_eq!(scanned.state, ScanState::Cancelled);
        assert!(!scanned.results.is_empty());
        // With many processors the broken file is read before the first result, and gets a note after this
        let notes = scanned.notes(&world.words());
        assert_eq!(notes[0], "Cancelled. The results are incomplete.");
        assert_eq!(notes.len(), 1 + usize::from(!scanned.failed.is_empty()));
    });
}

#[test]
fn a_new_scan_replaces_one_that_runs() {
    let (world, _) = Answers::first();
    let scan: Scan<&'static str> = Scan::default();
    let (started, on_start) = channel();
    let (go_on, on_go) = channel::<()>();
    let (started, on_go) = (Mutex::new(started), Mutex::new(on_go));
    std::thread::scope(|scope| {
        let old = scope.spawn(|| {
            scan.run(&world.cx(), VIEW, ScanScope::All, |_, sink| {
                let _ = started.lock().send(());
                // One file waits until the other scan is over
                let _ = on_go.lock().recv_timeout(Duration::from_secs(20));
                sink.add("old", Target::Event(0));
            })
        });
        on_start.recv().unwrap();
        scan.run(&world.cx(), VIEW, ScanScope::All, |_, sink| sink.add("new", Target::Event(0))).unwrap();
        let before = scan.read(|scanned| scanned.results.len());
        drop(go_on);
        assert_eq!(old.join().unwrap().unwrap_err().code, ErrorCode::Cancelled);
        scan.read(|scanned| {
            assert_eq!((scanned.state, scanned.results.len()), (ScanState::Done, before));
            assert!(scanned.results.iter().all(|result| result.found == "new"));
            assert_eq!(scanned.failed.len(), 2);
        });
    });
}

#[test]
fn a_file_that_makes_a_check_panic_is_listed() {
    let (world, _) = Answers::first();
    let scan = Scan::default();
    let run = |scope| {
        let work = |behavior: &Behavior, sink: &mut Sink<&'static str>| {
            sink.add("begun", Target::Event(0));
            let is_changed = |object: &Place| behavior.text(object, "name") == "Attack3001_New";
            assert!(!behavior.symbols.objects().iter().any(is_changed), "in a check");
            sink.add("done", Target::Event(0));
        };
        scan.run(&world.cx(), VIEW, scope, work).unwrap();
        scan.read(|scanned| {
            assert_eq!(scanned.state, ScanState::Done);
            let results: Vec<_> = scanned.results.iter().map(|r| format!("{} {}", r.file.label(), r.found)).collect();
            (results, scanned.failed.iter().map(|(name, error)| (name.clone(), error.code)).collect::<Vec<_>>())
        })
    };
    let (results, failed) = run(ScanScope::All);
    let internal = |name: &str| (name.to_owned(), ErrorCode::Internal);
    assert_eq!(failed[0], internal("c0000/c0000.hkx"));
    assert_eq!(failed[1..].iter().map(|(name, _)| &**name).collect::<Vec<_>>(), ["c2000/c2000.hkx", "c3000"]);
    // What was found before stays, and the other files are scanned
    assert_eq!(results[..3], ["c0000/c0000.hkx begun", "c0000/c9997.hkx begun", "c0000/c9997.hkx done"]);
    assert_eq!(results.len(), 13);

    // Nor does an open one end the scan
    world.open(VIEW, PLAYER, PLAYER_FILE);
    assert_eq!(run(ScanScope::File), (vec!["c0000/c0000.hkx begun".to_owned()], vec![internal("c0000/c0000.hkx")]));
}

/// The program saves what is unsaved and ends when a thread panics that isn't known to catch it.
#[test]
fn a_check_that_panics_doesnt_end_the_program() {
    const NAME: &str = "a_check_that_panics_doesnt_end_the_program";
    if std::env::var_os("ED_HAVOK_CHILD").is_none() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        let output = child.args([NAME, "--exact", "--nocapture"]).env("ED_HAVOK_CHILD", "1").output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        return;
    }
    sb_core::app_host::crash::install("test", |title, text| println!("{title}: {text}"));
    let (world, _) = Answers::first();
    let scan: Scan<()> = Scan::default();
    let own = std::thread::current().id();
    let work = |_: &Behavior, _: &mut Sink<()>| {
        // The other threads get some of the files
        std::thread::sleep(Duration::from_millis(20));
        assert!(std::thread::current().id() == own, "on another thread");
    };
    scan.run(&world.cx(), VIEW, ScanScope::All, work).unwrap();
    assert_eq!(scan.read(|scanned| scanned.state), ScanState::Done);
}

#[test]
fn a_file_with_unsaved_changes_isnt_read() {
    let (world, _) = Answers::first();
    let doc = world.open(VIEW, ENEMY, ENEMY_FILE);
    world.rename(doc, "Attack3001", "Attack3001_Edited");
    // Someone else damages the file
    world.put("project/chr/c4000.behbnd.dcx", b"This is no binder");
    let scan = Scan::default();
    world.search(&scan, VIEW, ScanScope::Binder, &search(SearchMode::State, "Attack3001")).unwrap();
    assert_eq!(world.lines(&scan).len(), 1);
    scan.read(|scanned| {
        assert_eq!(scanned.failed.iter().map(|(name, _)| &**name).collect::<Vec<_>>(), ["c4000"]);
        assert_eq!(scanned.notes(&world.words()), ["1 file(s) couldn't be read (hover to see the list)."]);
    });
}

const BOOKMARKS: &str = "project/.smithbox/BehaviorBookmarks.txt";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BookmarkAnswers {
    files: Vec<String>,
    labels: Vec<String>,
    written: String,
    changed: String,
    odd: String,
    loaded: Vec<String>,
}

fn bookmark_line(Bookmark { binder, file, object, label }: &Bookmark) -> String {
    format!("{binder}|{file}|{}|{}|{}|{label}", object.class, object.name, object.ordinal)
}

impl World {
    fn bookmarks(&self) -> Vec<Bookmark> {
        self.read(|project| project.parts.get::<Bookmarks>().unwrap().list().to_vec())
    }

    fn bookmarks_file(&self) -> String {
        fs::read_to_string(self.folder.join(BOOKMARKS)).unwrap()
    }
}

#[test]
fn bookmarks_as_csharp() {
    let answers: BookmarkAnswers = answers("bookmarks.json");
    let world = World::new(ProjectType::ER, &[]);
    Bookmarks::load(&world.cx()).unwrap();
    assert_eq!(world.bookmarks(), []);
    let mut made = Vec::new();
    for name in &answers.files {
        let document = read(name);
        let symbols = Symbols::new(&document).unwrap();
        let behavior = Behavior::new(&document, &symbols);
        for object in symbols.objects().iter().step_by(7) {
            let bookmark = Bookmark::new(&behavior, "c0000", &format!(r"N:\GR\{name}"), object).unwrap();
            assert_eq!(bookmark.object.find(&behavior).as_ref(), Some(object));
            assert!(answers.labels.contains(&bookmark.file_label()));
            made.push(bookmark);
        }
    }
    for bookmark in &made {
        Bookmarks::toggle(&world.cx(), bookmark.clone()).unwrap();
    }
    assert_eq!(world.bookmarks_file(), answers.written.replace('\n', sb_settings::json::NEWLINE));
    // What is in the file is what was made
    Bookmarks::load(&world.cx()).unwrap();
    assert_eq!(world.bookmarks(), made);

    Bookmarks::toggle(&world.cx(), made[1].clone()).unwrap();
    Bookmarks::remove(&world.cx(), &made[made.len() - 1]).unwrap();
    assert_eq!(world.bookmarks_file(), answers.changed.replace('\n', sb_settings::json::NEWLINE));

    world.put(BOOKMARKS, &from_base64(&answers.odd));
    Bookmarks::load(&world.cx()).unwrap();
    assert_eq!(world.bookmarks().iter().map(bookmark_line).collect::<Vec<_>>(), answers.loaded);
}

fn bookmark(name: &str, label: &str) -> Bookmark {
    let object = ObjectLocator { class: "hkbStateMachine".to_owned(), name: name.to_owned(), ordinal: 0 };
    Bookmark { binder: "c0000".to_owned(), file: "Behaviors/c0000.hkx".to_owned(), object, label: label.to_owned() }
}

#[test]
fn bookmarks_that_others_change() {
    let world = World::new(ProjectType::ER, &[]);
    let (first, second) = (bookmark("A", "a\tlabel\r\nof two"), bookmark("B", "b"));
    Bookmarks::toggle(&world.cx(), first.clone()).unwrap();
    assert!(world.read(|project| project.parts.get::<Bookmarks>().unwrap().has(&bookmark("A", ""))));
    assert!(world.bookmarks_file().starts_with("c0000\tBehaviors/c0000.hkx\thkbStateMachine\tA\t0\ta label  of two"));

    // Another program adds one, which stays when one is added here
    let theirs = "c1000\tf\tC\tn\t0\ttheirs\r\n";
    world.put(BOOKMARKS, (world.bookmarks_file() + theirs).as_bytes());
    Bookmarks::toggle(&world.cx(), second.clone()).unwrap();
    let labels = || world.bookmarks().into_iter().map(|bookmark| bookmark.label).collect::<Vec<_>>();
    assert_eq!(labels(), ["a label  of two", "theirs", "b"]);
    // Two that are the same when the case of the file doesn't matter
    let same = Bookmark { file: "behaviors/C0000.hkx".to_owned(), ..second };
    Bookmarks::toggle(&world.cx(), same).unwrap();
    assert_eq!(labels(), ["a label  of two", "theirs"]);

    // The project's list is older than the file: what the user sees as a bookmark is removed, and nothing is added twice
    world.put(BOOKMARKS, theirs.as_bytes());
    Bookmarks::toggle(&world.cx(), first.clone()).unwrap();
    assert_eq!(labels(), ["theirs"]);
    world.put(BOOKMARKS, format!("{theirs}c0000\tBehaviors/c0000.hkx\thkbStateMachine\tA\t0\ttheir a\r\n").as_bytes());
    Bookmarks::toggle(&world.cx(), first).unwrap();
    assert_eq!(labels(), ["theirs", "their a"]);

    // Many at once
    let many: Vec<_> = (0..8).map(|number| bookmark(&number.to_string(), "many")).collect();
    std::thread::scope(|scope| {
        for bookmark in &many {
            scope.spawn(|| Bookmarks::toggle(&world.cx(), bookmark.clone()).unwrap());
        }
    });
    assert_eq!(labels().len(), 10);
    assert_eq!(world.bookmarks_file().lines().count(), 10);
}

#[test]
fn a_bookmark_whose_name_has_a_tab_can_be_removed() {
    let world = World::new(ProjectType::ER, &[]);
    let odd = bookmark("A\tB\r\n", "a");
    let has = || world.read(|project| project.parts.get::<Bookmarks>().unwrap().has(&odd));
    for _ in 0..2 {
        Bookmarks::toggle(&world.cx(), odd.clone()).unwrap();
        assert!(has());
        assert_eq!(world.bookmarks_file().lines().count(), 1);
        Bookmarks::toggle(&world.cx(), odd.clone()).unwrap();
        assert!(!has());
        assert_eq!(world.bookmarks_file(), "");
    }
}

#[test]
fn bookmarks_can_be_read_while_the_project_is_locked() {
    let world = World::new(ProjectType::ER, &[]);
    std::thread::scope(|scope| {
        world.read(|project| {
            scope.spawn(|| Bookmarks::toggle(&world.cx(), bookmark("A", "a")).unwrap());
            while !world.folder.join(BOOKMARKS).exists() {
                std::thread::sleep(Duration::from_millis(1));
            }
            // The change waits for the project now. Whoever has it must not wait for the file
            let files = project.parts.get::<ProjectModel>().unwrap().files.clone();
            let (sender, receiver) = channel();
            std::thread::spawn(move || sender.send(files.project().try_read(&path(&BOOKMARKS[7..])).unwrap()));
            assert!(receiver.recv_timeout(Duration::from_secs(10)).expect("still reserved").is_some());
        });
    });
    assert_eq!(world.bookmarks(), [bookmark("A", "a")]);
}

#[test]
fn bookmarks_that_cant_be_read_stay() {
    let world = World::new(ProjectType::ER, &[]);
    Bookmarks::toggle(&world.cx(), bookmark("A", "a")).unwrap();
    // The drive of the project is gone
    let (project, away) = (world.folder.join("project"), world.folder.join("away"));
    fs::rename(&project, &away).unwrap();
    let error = Bookmarks::toggle(&world.cx(), bookmark("B", "b")).unwrap_err();
    assert!(error.message.starts_with("Couldn't read the behavior bookmarks from "), "{error}");
    assert!(!project.exists());
    assert_eq!(world.bookmarks(), [bookmark("A", "a")]);
    fs::rename(&away, &project).unwrap();
    Bookmarks::toggle(&world.cx(), bookmark("B", "b")).unwrap();
    assert_eq!(world.bookmarks(), [bookmark("A", "a"), bookmark("B", "b")]);
}
