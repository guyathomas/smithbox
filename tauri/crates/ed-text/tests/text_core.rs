//! `tests/fixtures/text_core` is made by `parity-app/Generators/ScriptTextCore.cs`: small projects of every game with made-up
//! texts, what C# loads, compares, finds and saves, and what each of its actions does.

#[path = "../../sb-project/tests/common/game_data.rs"]
mod game_data;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Barrier};
use std::time::Instant;

use ed_text::text_core::*;
use parking_lot::Mutex;
use sb_containers::{oodle, Bnd4, DcxType};
use sb_contract::services::TextLookup;
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::*;
use sb_io::SoulsFile;
use sb_project::project_model::{FileData, ProjectModel};
use sb_project::vfs::{english, ProjectFiles, VfsPath};
use sb_scripts::fmg::{self, Fmg, FmgVersion};
use sb_settings::{Localization, Settings, TextContainerCategory, TextEditorSettings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

const HISTORY: HistoryId = HistoryId { editor: "text", view: 3 };
const ITEM: &str = "/msg/engus/item_dlc02.msgbnd.dcx";
const LOOSE_ITEM: &str = "/menu/text/english/itemname.fmg";

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text_core").join(format!("{name}.json"));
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

fn hash(data: &[u8]) -> String {
    let hash = data
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

fn game_named(name: &str) -> ProjectType {
    (-1..100).filter_map(ProjectType::from_number).find(|game| format!("{game:?}") == name).unwrap()
}

fn language(name: &str) -> TextContainerCategory {
    language_named(name).unwrap()
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    events: Arc<Events>,
}

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

impl World {
    /// `files` begin with `game/` or `project/`.
    fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>, set: impl FnOnce(&mut TextEditorSettings)) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("text-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let game_folder = folder.join("game");
        Self::open(game, folder, &game_folder, files.keys(), set)
    }

    fn open<'a>(
        game: ProjectType,
        folder: PathBuf,
        game_folder: &Path,
        files: impl Iterator<Item = &'a String>,
        set: impl FnOnce(&mut TextEditorSettings),
    ) -> Self {
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-text/text_core", ed_text::text_core::register);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(|all| set(&mut all.text_editor));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let model = Self::model(game, &folder, game_folder, files);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, folder, events }
    }

    fn model<'a>(
        game: ProjectType,
        folder: &Path,
        game_folder: &Path,
        files: impl Iterator<Item = &'a String>,
    ) -> ProjectModel {
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: game_folder.display().to_string(),
            enable_text_editor: true,
            ..Descriptor::default()
        };
        let (mut model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
        // Some of the files are only in this test
        let entry = |path: &str| {
            let name = path.rsplit('/').next().unwrap();
            let (name, extension) = name.strip_suffix(".dcx").unwrap_or(name).rsplit_once('.').unwrap();
            let path = VfsPath::new(path).unwrap();
            FileData { path, name: name.into(), extension: extension.into(), archive: "data0".into(), is_added: false }
        };
        let paths: BTreeSet<_> = files.map(|path| &path[path.find('/').unwrap()..]).collect();
        model.locator.add(paths.into_iter().map(|path| entry(path).into()).collect());
        model
    }

    fn of(case: &Case) -> Self {
        let primary = language(&case.primary);
        let world = Self::new(game_named(&case.game), &case.files(), |all| all.TextEditor_Primary_Category = primary);
        load(&world.cx()).unwrap();
        world
    }

    /// The container that most tests are about, of Elden Ring.
    fn edited() -> Self {
        let actions: Actions = fixture("actions");
        let world = Self::new(ProjectType::ER, &decoded(&actions.files), |_| {});
        load(&world.cx()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn try_edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.try_edit(edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &TextBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<TextBanks>()?))).unwrap()
    }

    fn set(&self, change: impl FnOnce(&mut TextEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.text_editor));
    }

    /// Reads the containers of all languages.
    fn read_all(&self) {
        let all: Vec<_> = self.read(|_, banks| banks.primary.containers().iter().map(|one| one.id).collect());
        read_containers(&self.cx(), &all).unwrap();
    }

    fn container(&self, path: &str) -> u32 {
        self.read(|_, banks| container_at(banks, path).id)
    }

    fn save(&self, containers: &[&str]) -> SaveReport {
        let containers: Vec<_> = containers.iter().map(|path| self.container(path)).collect();
        save_containers(&self.cx(), &containers).unwrap()
    }

    /// A command, as a page calls it.
    fn call(&self, name: &str, args: serde_json::Value) -> Result<serde_json::Value> {
        let call = Call { name: name.to_owned(), project: Some(self.id), args };
        Ok(serde_json::from_str(&self.host.call(call)?.into_json()?).unwrap())
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, banks| {
            let documents = project.documents();
            let of = |one: &Container| -> Vec<String> {
                let unsaved = one.fmgs().iter().filter(|fmg| documents.is_unsaved(fmg.id));
                unsaved.map(|fmg| format!("{}|{}", one.file.path.as_str(), fmg.fmg_id)).collect()
            };
            let mut unsaved: Vec<_> = banks.primary.containers().iter().flat_map(of).collect();
            unsaved.sort();
            unsaved
        })
    }

    fn file(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn decoded(files: &BTreeMap<String, String>) -> BTreeMap<String, Vec<u8>> {
    files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    primary: String,
    files: BTreeMap<String, String>,
    known: Vec<Known>,
    log: Vec<String>,
    failed: Vec<String>,
    loaded: Vec<Loaded>,
    edits: Vec<EditOf>,
    unsaved: Vec<String>,
    saved: BTreeMap<String, String>,
}

impl Case {
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        decoded(&self.files)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Known {
    path: String,
    count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Loaded {
    path: String,
    language: String,
    sub: String,
    name: String,
    fmgs: Vec<LoadedFmg>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoadedFmg {
    #[serde(rename = "ID")]
    id: i32,
    name: String,
    display: String,
    internal: String,
    group: String,
    dlc: String,
    status: String,
    deleted: Vec<(i32, Option<String>)>,
    entries: Vec<(i32, Option<String>, String)>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditOf {
    kind: String,
    file: String,
    fmg: i32,
    index: i32,
    id: i32,
    text: Option<String>,
}

const PROJECTS: [&str; 13] =
    ["des", "ds1", "ds1r", "ds2", "ds2s", "bb", "ds3", "sdt", "er", "er_french", "ac6", "nr", "db_nt"];

fn container_at<'a>(banks: &'a TextBanks, path: &str) -> &'a Container {
    banks.primary.at(&VfsPath::new(path).unwrap()).unwrap()
}

fn doc(banks: &TextBanks, path: &str, fmg: i32) -> DocId {
    container_at(banks, path).fmg(fmg).unwrap().id
}

fn uid(banks: &TextBanks, fmg: DocId, index: usize) -> u32 {
    banks.doc(fmg).unwrap().uids()[index]
}

fn boxed(action: Option<impl Action + 'static>) -> Option<Box<dyn Action>> {
    action.map(|action| Box::new(action) as Box<dyn Action>)
}

/// The action for an edit of the fixtures. `None` when it would change nothing.
fn action_for(project: &Project, edit: &EditOf) -> Result<Option<Box<dyn Action>>> {
    let banks = project.parts.get::<TextBanks>()?;
    let fmg = doc(banks, &edit.file, edit.fmg);
    let entry = || uid(banks, fmg, usize::try_from(edit.index).unwrap());
    let new = || vec![NewEntry { fmg, id: edit.id, text: edit.text.clone() }];
    Ok(match edit.kind.as_str() {
        "Text" => boxed(SetTexts::new(project, vec![(entry(), edit.text.clone())])?),
        "Sync" => boxed(SetTexts::new(project, vec![(entry(), SetTexts::to_translate(project, edit.text.clone()))])?),
        "Id" => boxed(SetIds::new(project, vec![(entry(), edit.id)])?),
        "Delete" => boxed(DeleteEntries::new(project, vec![entry()])?),
        "Duplicate" => boxed(AddEntries::copies(project, &[(entry(), edit.id)])?),
        "Add" | "Slot" => boxed(AddEntries::new(project, new())?),
        "Sort" => boxed(SortEntries::new(project, fmg)?),
        other => panic!("{other}"),
    })
}

/// Each in a thread, as opening a project takes a second in a test build.
fn side_by_side<T: Sync>(items: &[T], check: impl Fn(&T) + Sync) {
    std::thread::scope(|scope| {
        for item in items {
            scope.spawn(|| check(item));
        }
    });
}

/// Loaded, compared, edited and saved as in C#, for every game.
#[test]
fn projects_are_as_in_csharp() {
    side_by_side(&PROJECTS, |name| {
        let case: Case = fixture(name);
        let world = World::of(&case);
        check_known(name, &case, &world);
        world.read_all();
        check_loaded(name, &case, &world);

        for edit in &case.edits {
            world.edit(|project| {
                let action = action_for(project, edit)?.unwrap();
                project.execute(HISTORY, action)
            });
        }
        assert_eq!(world.unsaved(), case.unsaved, "{name}");
        let report = TextEditor.save(&world.cx(), SaveScope::All).unwrap();
        assert!(report.failed.is_empty(), "{name}: {report:?}");
        assert!(world.unsaved().is_empty(), "{name}");
        check_saved(name, &case, &world);
    });
}

fn check_known(name: &str, case: &Case, world: &World) {
    world.read(|_, banks| {
        let containers = banks.primary.containers();
        let paths: BTreeSet<_> = containers.iter().map(|one| one.file.path.as_str()).collect();
        assert_eq!(paths, case.known.iter().map(|one| one.path.as_str()).collect(), "{name}");
        for known in &case.known {
            let one = container_at(banks, &known.path);
            // C# reads all languages of Dark Souls II at once
            let is_other = one.language != language(&case.primary);
            assert_eq!(one.is_read(), !is_other, "{name} {}", known.path);
            if !is_other {
                assert_eq!(one.fmgs().len(), known.count, "{name} {}", known.path);
            }
        }
    });
}

fn check_loaded(name: &str, case: &Case, world: &World) {
    world.read(|_, banks| {
        for theirs in &case.loaded {
            let at = format!("{name} {}", theirs.path);
            let ours = container_at(banks, &theirs.path);
            assert_eq!(language_name(ours.language), theirs.language, "{at}");
            assert_eq!(ours.folder.map_or("None".to_owned(), |sub| format!("{sub:?}")), sub_of(&theirs.sub), "{at}");
            // There are no names for the files of Dark Souls II in C#
            if ours.folder.is_none() {
                assert_eq!(display_name(game_named(&case.game), &ours.file.name, false), theirs.name, "{at}");
            }
            assert_eq!(ours.fmgs().len(), theirs.fmgs.len(), "{at}");
            for (ours, theirs) in ours.fmgs().iter().zip(&theirs.fmgs) {
                let at = format!("{at} {}", theirs.id);
                assert_eq!((ours.fmg_id, &ours.name), (theirs.id, &theirs.name), "{at}");
                assert_eq!(ours.naming.display().unwrap_or("Unknown"), theirs.display, "{at}");
                assert_eq!(ours.internal_name(), theirs.internal, "{at}");
                assert_eq!((group_name(ours), part_name(ours)), (theirs.group.clone(), theirs.dlc.clone()), "{at}");
                let entries: Vec<_> = ours.entries().iter().map(|entry| (entry.id, entry.text.clone())).collect();
                assert_eq!(
                    entries,
                    theirs.entries.iter().map(|(id, text, _)| (*id, text.clone())).collect::<Vec<_>>(),
                    "{at}"
                );
                check_compared(&at, banks, ours, theirs);
            }
        }
    });
}

fn sub_of(name: &str) -> String {
    match name {
        "common" => "Common",
        "bloodmes" => "BloodMessage",
        "talk" => "Talk",
        other => other,
    }
    .to_owned()
}

fn group_name(fmg: &FmgDoc) -> String {
    match fmg.naming {
        Naming::Named(_, name) => name.group.to_owned(),
        _ => "Unknown".to_owned(),
    }
}

fn part_name(fmg: &FmgDoc) -> String {
    match fmg.naming {
        Naming::Named(_, name) => name.dlc.to_owned(),
        _ => "Unknown".to_owned(),
    }
}

fn check_compared(at: &str, banks: &TextBanks, ours: &FmgDoc, theirs: &LoadedFmg) {
    let statuses: Vec<_> = ours.uids().iter().map(|entry| format!("{:?}", banks.entry_status(*entry))).collect();
    let Some(diff) = banks.diff(ours.id) else {
        // C# says that they are unchanged
        assert!(statuses.iter().all(|status| status == "NoVanilla"), "{at}");
        assert_eq!(banks.fmg_status(ours.id), VanillaStatus::Added, "{at}");
        return;
    };
    let vanilla = banks.vanilla_doc(ours).unwrap();
    // C# compares all entries with an ID with the last one of the game
    let expected = theirs.entries.iter().enumerate().map(|(index, (id, text, status))| {
        let nth = theirs.entries[..index].iter().filter(|other| other.0 == *id).count();
        let same = vanilla.with_id(*id).nth(nth).is_some_and(|other| vanilla.entries()[other].text == *text);
        if same {
            "Unchanged".to_owned()
        } else {
            status.clone()
        }
    });
    let expected: Vec<_> = expected.collect();
    assert_eq!(statuses, expected, "{at}");
    let is_same = theirs.deleted.is_empty() && expected.iter().all(|status| status == "Unchanged");
    let status = if is_same { "Unchanged" } else { theirs.status.as_str() };
    assert_eq!(format!("{:?}", banks.fmg_status(ours.id)), status, "{at}");
    let deleted = diff.deleted.iter().map(|entry| {
        let (doc, index) = banks.find(*entry).unwrap();
        (doc.entries()[index].id, doc.entries()[index].text.clone())
    });
    assert_eq!(deleted.collect::<Vec<_>>(), theirs.deleted, "{at}");
    for (entry, status) in ours.uids().iter().zip(&statuses) {
        assert_eq!(diff.added.contains(entry), status == "Added", "{at}");
        assert_eq!(diff.modified.contains(entry), status == "Modified", "{at}");
        assert_eq!(banks.vanilla_entry(*entry).is_some(), status != "Added", "{at}");
    }
}

/// Every file that C# wrote is the same, apart from what a compressor made of it, and there is no other.
fn check_saved(name: &str, case: &Case, world: &World) {
    let before = case.files();
    for (path, theirs) in &case.saved {
        let (theirs, ours) = (from_base64(theirs), world.file(path));
        let plain = |data: Vec<u8>| match path.ends_with(".dcx") {
            true => sb_containers::decompress(&data).unwrap(),
            false => (data, DcxType::None),
        };
        let (theirs, ours) = (plain(theirs), plain(ours));
        assert_eq!(ours.1, theirs.1, "{name} {path}");
        assert!(ours.0 == theirs.0, "{name} {path}");
    }
    for (path, data) in &before {
        if !case.saved.contains_key(path) {
            assert_eq!(&world.file(path), data, "{name} {path} was changed");
        }
    }
}

// Names

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Names {
    categories: Vec<CategoryOf>,
    containers: Vec<ContainersOf>,
    file_names: Vec<(String, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CategoryOf {
    path: String,
    language: String,
    in_demons_souls: String,
    sub: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainersOf {
    game: String,
    files: Vec<ContainerOf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ContainerOf {
    name: String,
    short: String,
    long: String,
    is_unused: bool,
    is_obsolete: bool,
}

#[test]
fn names_are_as_in_csharp() {
    let names: Names = fixture("names");
    for CategoryOf { path, language, in_demons_souls, sub } in &names.categories {
        assert_eq!(language_name(language_of(ProjectType::ER, path)), language, "{path}");
        assert_eq!(language_name(language_of(ProjectType::DES, path)), in_demons_souls, "{path}");
        assert_eq!(folder_of(ProjectType::ER, path), None);
        assert_eq!(format!("{:?}", folder_of(ProjectType::DS2S, path).unwrap()), sub_of(sub), "{path}");
    }
    for ContainersOf { game, files } in &names.containers {
        let project_type = game_named(game);
        for file in files {
            let at = format!("{game} {}", file.name);
            assert_eq!(display_name(project_type, &file.name, false), file.short, "{at}");
            assert_eq!(display_name(project_type, &file.name, true), file.long, "{at}");
            assert_eq!(is_unused(project_type, &file.name), file.is_unused, "{at}");
            assert_eq!(is_obsolete(project_type, &file.name), file.is_obsolete, "{at}");
        }
    }
    for (name, expected) in &names.file_names {
        assert_eq!(&export_file_name(name), expected, "{name}");
    }
}

/// What the C# test compares `TextUtils` with: every container and FMG of every game.
#[test]
fn golden_names() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Tests/Golden/TextUtils.golden.txt");
    let golden = fs::read_to_string(path).unwrap();
    let (mut game, mut count) = (ProjectType::Undefined, 0);
    for line in golden.trim_start_matches('\u{feff}').lines().filter(|line| !line.trim().is_empty()) {
        if let Some(name) = line.strip_prefix("## ") {
            game = game_named(name.trim());
            continue;
        }
        let (left, names) = line.split_once(" => ").unwrap();
        let (kind, id) = left.split_once(' ').unwrap();
        let path = format!("/msg/engus/{}.msgbnd.dcx", kind.to_lowercase());
        let naming = Naming::of(game, &path, id.parse().unwrap());
        let (group, part) = match naming {
            Naming::Named(_, name) => (name.group, name.dlc),
            _ => ("Unknown", "Unknown"),
        };
        let internal = if naming == Naming::File { format!("fmg{id}") } else { naming.internal().to_owned() };
        let mut ours = format!("{} | {internal} | {group} | {part}", naming.display().unwrap_or("Unknown"));
        if let Naming::NotInTable(kind, ..) = naming {
            // What it logs there
            ours.push_str("  ## Error: TEXT_Util_Log_Missing_Enum_DisplayName; ");
            if kind != Kind::Sample {
                ours.push_str("Error: TEXT_Util_Log_Missing_Enum_InternalName; ");
            }
            ours.push_str("Error: TEXT_Util_Log_Missing_Enum_FmgGrouping; ");
            ours.push_str("Information: TEXT_Util_Log_Missing_Enum_DlcGrouping");
        }
        assert_eq!(ours.trim_end(), names.trim_end(), "{game:?} {left}");
        count += 1;
    }
    assert!(count > 1000, "{count}");
}

#[test]
fn languages_have_names() {
    let words = english_words();
    for game in (0..100).filter_map(ProjectType::from_number) {
        for language in languages_of(game) {
            assert!(!language_name(language).is_empty());
            assert!(words.has(language_key(language)), "{game:?} {language:?}");
            assert_eq!(language_named(language_name(language)), Some(language));
        }
    }
    assert_eq!(language_name(TextContainerCategory(-1)), "");
    assert_eq!(language_name(TextContainerCategory(1000)), "");
}

/// C# has a preference for each game that nothing reads.
#[test]
fn the_primary_language_can_be_chosen() {
    let (assets, _) = TextAssets::load(&sb_settings::Assets::path("FMG"), ProjectType::ER, &english());
    let mut settings = TextEditorSettings::default();
    let primary = |settings: &TextEditorSettings, game| primary_language(game, settings, &assets);
    assert_eq!(primary(&settings, ProjectType::ER), TextContainerCategory::English);
    settings.TextEditor_Primary_Category = TextContainerCategory::German;
    assert_eq!(primary(&settings, ProjectType::ER), TextContainerCategory::German);
    // As the preferences list them
    settings.TextEditor_Primary_Language_ER = "Traditional Chinese".to_owned();
    assert_eq!(primary(&settings, ProjectType::ER), TextContainerCategory::TraditionalChinese);
    assert_eq!(primary(&settings, ProjectType::NR), TextContainerCategory::German);
    settings.TextEditor_Primary_Language_ER = "Klingon".to_owned();
    assert_eq!(primary(&settings, ProjectType::ER), TextContainerCategory::German);
    // As exports have them
    settings.TextEditor_Primary_Language_ER = "TraditionalChinese".to_owned();
    assert_eq!(primary(&settings, ProjectType::ER), TextContainerCategory::TraditionalChinese);
}

/// Every language that the preferences list for a game is that of its folder, whatever its name there.
#[test]
fn every_language_of_the_preferences_has_its_containers() {
    let mut count = 0;
    for game in (0..100).filter_map(ProjectType::from_number) {
        let (assets, _) = TextAssets::load(&sb_settings::Assets::path("FMG"), game, &english());
        let mut found = BTreeSet::new();
        for descriptor in &assets.descriptors.languages {
            let mut settings = TextEditorSettings::default();
            set_primary_language(&mut settings, game, descriptor.language.clone().unwrap());
            let chosen = primary_language(game, &settings, &assets);
            let folder = descriptor.abbreviation.as_deref().unwrap();
            let folder = if game == ProjectType::DES { "na_english" } else { folder };
            let of_file = language_of(game, &format!("/msg/{folder}/item.msgbnd.dcx"));
            assert_eq!(language_name(chosen), language_name(of_file), "{game:?} {descriptor:?}");
            found.insert(chosen.0);
            count += 1;
        }
        // There the lists of languages have the same ones
        if matches!(game, ProjectType::DS2 | ProjectType::DS2S) {
            assert_eq!(found, languages_of(game).map(|language| language.0).collect(), "{game:?}");
        }
    }
    assert!(count > 100, "{count}");
}

fn set_primary_language(settings: &mut TextEditorSettings, game: ProjectType, name: String) {
    *match game {
        ProjectType::DES => &mut settings.TextEditor_Primary_Language_DES,
        ProjectType::DS1 => &mut settings.TextEditor_Primary_Language_DS1,
        ProjectType::DS1R => &mut settings.TextEditor_Primary_Language_DS1R,
        ProjectType::DS2 => &mut settings.TextEditor_Primary_Language_DS2,
        ProjectType::DS2S => &mut settings.TextEditor_Primary_Language_DS2S,
        ProjectType::BB => &mut settings.TextEditor_Primary_Language_BB,
        ProjectType::DS3 => &mut settings.TextEditor_Primary_Language_DS3,
        ProjectType::SDT => &mut settings.TextEditor_Primary_Language_SDT,
        ProjectType::ER => &mut settings.TextEditor_Primary_Language_ER,
        ProjectType::AC6 => &mut settings.TextEditor_Primary_Language_AC6,
        ProjectType::NR => &mut settings.TextEditor_Primary_Language_NR,
        ProjectType::DB_NT => &mut settings.TextEditor_Primary_Language_DB_NT,
        ProjectType::DB => &mut settings.TextEditor_Primary_Language_DB,
        ProjectType::Undefined => panic!("no game"),
    } = name;
}

// What the program knows about texts

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Definitions {
    games: Vec<Hashes>,
    files: BTreeMap<String, String>,
    broken: Vec<Lines>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Hashes {
    game: String,
    groups: String,
    descriptors: String,
    templates: String,
    count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Lines {
    game: String,
    groups: Vec<String>,
    descriptors: Vec<String>,
    templates: Vec<String>,
    log: Vec<String>,
}

fn group_lines(assets: &TextAssets, words: &Localization) -> Vec<String> {
    let slot = |slot: &GroupSlot| {
        let title = if slot.is_title() { "!" } else { "" };
        format!("{}={} [{}]{title}", slot.meaning, slot.fmg_id, slot.label(words))
    };
    let slots = |group: &EntryGroup| group.slots.iter().map(slot).collect::<Vec<_>>().join(", ");
    assets.groups.iter().map(|group| format!("{}: {}", group.name, slots(group))).collect()
}

fn descriptor_lines(assets: &TextAssets) -> Vec<String> {
    let descriptors = &assets.descriptors;
    let join = |parts: &[&Option<String>]| {
        parts.iter().map(|part| part.as_deref().unwrap_or_default()).collect::<Vec<_>>().join("|")
    };
    let mut lines = vec![descriptors.project_type.to_string()];
    lines.extend(descriptors.languages.iter().map(|one| join(&[&one.abbreviation, &one.language, &one.language_key])));
    lines.extend(descriptors.containers.iter().map(|one| {
        let names = [&one.full_name, &one.simple_name, &one.container_name, &one.variant_name, &one.display_name];
        format!("{}|{}", join(&names), if one.obsolete { "True" } else { "False" })
    }));
    lines.extend(descriptors.list.iter().map(|one| {
        let names = [&one.display_name, &one.domain, &one.secondary_domain, &one.container, &one.role, &one.variant];
        format!("{}|{}", one.id, join(&names))
    }));
    lines
}

fn template_lines(assets: &TextAssets) -> Vec<String> {
    let line = |one: &IncrementalTemplate| {
        let entries: Vec<_> = one.entries.iter().map(|entry| entry.as_deref().unwrap_or_default()).collect();
        let (name, key) = (one.name.as_deref().unwrap_or_default(), one.localization_key.as_deref());
        let is_prefix = if one.apply_as_prefix { "True" } else { "False" };
        let (order, key) = (one.order_id, key.unwrap_or_default());
        format!("{order}|{name}|{key}|{is_prefix}|{}|{}|{}", one.amount, one.increment_id, entries.join(","))
    };
    assets.templates.iter().map(line).collect()
}

fn english_words() -> Arc<Localization> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!("text-core-words-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
    let (shared, folder) = (Shared::default(), std::env::temp_dir().join(name));
    sb_settings::load_from(&shared, &folder);
    let _ = fs::remove_dir_all(folder);
    shared.get::<Localization>()
}

#[test]
fn definitions_are_as_in_csharp() {
    let definitions: Definitions = fixture("definitions");
    let words = english_words();
    let text: sb_project::vfs::Text = {
        let words = words.clone();
        Arc::new(move |key, arguments| {
            let arguments: Vec<_> =
                arguments.iter().map(|one| one as &dyn sb_settings::localization::Argument).collect();
            words.format(key, &arguments)
        })
    };
    for Hashes { game, groups, descriptors, templates, count } in &definitions.games {
        let (assets, warnings) = TextAssets::load(&sb_settings::Assets::path("FMG"), game_named(game), &text);
        assert!(warnings.is_empty(), "{game}: {warnings:?}");
        assert_eq!(assets.groups.len(), *count, "{game}");
        assert_eq!(&hash(group_lines(&assets, &words).join("\n").as_bytes()), groups, "{game}");
        assert_eq!(&hash(template_lines(&assets).join("\n").as_bytes()), templates, "{game}");
        assert_eq!(&hash(descriptor_lines(&assets).join("\n").as_bytes()), descriptors, "{game}");
    }

    let folder = std::env::temp_dir().join(format!("text-core-assets-{}", std::process::id()));
    for (name, text) in &definitions.files {
        // As the files of the program are spelled, which isn't how C# asks for them
        let path = folder.join(name.replace("FMG Descriptor", "Fmg Descriptor"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    for Lines { game, groups, descriptors, templates, log } in &definitions.broken {
        let (assets, warnings) = TextAssets::load(&folder, game_named(game), &text);
        assert_eq!(&group_lines(&assets, &words), groups, "{game}");
        assert_eq!(&descriptor_lines(&assets), descriptors, "{game}");
        assert_eq!(&template_lines(&assets), templates, "{game}");
        // The messages without the folders
        let short = |line: &str| {
            let line = line.split_once(": ").map_or(line, |(_, line)| line).replace('\\', "/");
            line.replace(&folder.display().to_string().replace('\\', "/"), "")
                .replace("//Assets/FMG", "")
                .replace("/Assets/FMG", "")
                .replace("//", "/")
        };
        let ours: BTreeSet<_> = warnings.iter().map(|warning| short(&format!("Error: {}", warning.message))).collect();
        assert_eq!(ours, log.iter().map(|line| short(line)).collect(), "{game}");
    }
    let (nothing, warnings) = TextAssets::load(&folder.join("missing"), ProjectType::ER, &english());
    assert_eq!((nothing, warnings.len()), (TextAssets::default(), 1));
    fs::remove_dir_all(folder).unwrap();
}

// Actions

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Actions {
    files: BTreeMap<String, String>,
    file: String,
    start: Vec<FmgState>,
    cases: Vec<ActionCase>,
    groups: Vec<GroupCase>,
    views: Vec<Vec<String>>,
}

/// The ID, the entries as they are listed, and the hash of the bytes that a save writes.
type FmgState = (i32, Vec<(i32, Option<String>)>, String);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ActionCase {
    name: String,
    edits: Vec<EditOf>,
    steps: usize,
    description: Option<String>,
    done: Vec<FmgState>,
    undone: Vec<FmgState>,
    redone: Vec<FmgState>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GroupCase {
    fmg: i32,
    index: usize,
    supports_grouping: bool,
    slots: Vec<String>,
}

fn state(project: &Project, path: &str) -> Vec<FmgState> {
    let banks = project.parts.get::<TextBanks>().unwrap();
    let of = |fmg: &FmgDoc| {
        let entries: Vec<_> = fmg.entries().iter().map(|entry| (entry.id, entry.text.clone())).collect();
        let mut written = Fmg::new(FmgVersion::DarkSouls3);
        written.entries = fmg.entries().to_vec();
        (fmg.fmg_id, entries, hash(&written.to_bytes().unwrap()))
    };
    container_at(banks, path).fmgs().iter().map(of).collect()
}

fn uids(project: &Project, path: &str) -> Vec<Vec<u32>> {
    let banks = project.parts.get::<TextBanks>().unwrap();
    container_at(banks, path).fmgs().iter().map(|fmg| fmg.uids().to_vec()).collect()
}

/// What the fixture has: only the FMGs that aren't as at first.
fn after(start: &[FmgState], changed: &[FmgState]) -> Vec<FmgState> {
    let of = |fmg: &FmgState| changed.iter().find(|other| other.0 == fmg.0).unwrap_or(fmg).clone();
    start.iter().map(of).collect()
}

/// Several actions as one step, as `FmgGroupedAction` does it.
struct Several(Vec<Box<dyn Action>>);

impl Action for Several {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let mut all = Changes::default();
        for action in &mut self.0 {
            all.docs.extend(action.apply(project, redo)?.docs);
        }
        Ok(all)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let mut all = Changes::default();
        for action in self.0.iter_mut().rev() {
            all.docs.extend(action.undo(project)?.docs);
        }
        Ok(all)
    }
    fn describe(&self) -> Description {
        Description::default()
    }
}

/// Does what a case does. The answer is the number of steps.
fn run(world: &World, case: &ActionCase) -> usize {
    let ids = |edits: &[EditOf], banks: &TextBanks| -> Vec<u32> {
        let id = |edit: &EditOf| uid(banks, doc(banks, &edit.file, edit.fmg), usize::try_from(edit.index).unwrap());
        edits.iter().map(id).collect()
    };
    let grouped = Some(case.edits[0].kind == "Grouped");
    world.edit(|project| {
        let actions: Vec<Box<dyn Action>> = match case.name.as_str() {
            "DuplicateSelected" => {
                let entries = ids(&case.edits, project.parts.get::<TextBanks>()?);
                let entries: Vec<_> = entries.into_iter().map(|entry| (entry, None)).collect();
                let copies = duplicates(project, &entries, grouped)?;
                vec![boxed(AddEntries::copies(project, &copies)?).unwrap()]
            }
            "DeleteSelected" => {
                let entries = ids(&case.edits, project.parts.get::<TextBanks>()?);
                let entries = with_groups(project, &entries, grouped)?;
                vec![boxed(DeleteEntries::new(project, entries)?).unwrap()]
            }
            "SetId" => {
                let entries = ids(&case.edits, project.parts.get::<TextBanks>()?);
                let (entries, id) = (with_groups(project, &entries, grouped)?, case.edits[0].id);
                let action = SetIds::new(project, entries.iter().map(|entry| (*entry, id)).collect())?;
                match action {
                    Some(action) if check_id(project, &entries, id, grouped).is_ok() => vec![Box::new(action)],
                    _ => Vec::new(),
                }
            }
            // None is about what another one makes, so all can be made before any is done
            "Group" => {
                let actions = case.edits.iter().filter_map(|edit| action_for(project, edit).transpose());
                vec![Box::new(Several(actions.collect::<Result<_>>()?))]
            }
            _ => {
                let mut count = 0;
                for edit in &case.edits {
                    if let Some(action) = action_for(project, edit)? {
                        project.execute(HISTORY, action)?;
                        count += 1;
                    }
                }
                return Ok(count);
            }
        };
        let count = actions.len();
        for action in actions {
            project.execute(HISTORY, action)?;
        }
        Ok(count)
    })
}

/// The entries, their order and the bytes after each action of C#, after its undo and after its redo.
#[test]
fn actions_do_what_those_of_csharp_do() {
    let actions: Actions = fixture("actions");
    assert!(actions.cases.len() > 200);
    let world = World::edited();
    let read = |of: fn(&Project, &str) -> Vec<FmgState>| world.read(|project, _| of(project, &actions.file));
    assert_eq!(read(state), actions.start);
    let ids = || world.read(|project, _| uids(project, &actions.file));
    let first_ids = ids();
    for (number, case) in actions.cases.iter().enumerate() {
        let at = format!("case {number}: {} {:?}", case.name, case.edits);
        let steps = run(&world, case);
        if steps == 0 && case.name == "Id" {
            // C# moves an entry to where its ID belongs, too, but its editor never asks for that
            let edit = &case.edits[0];
            let of = actions.start.iter().find(|fmg| fmg.0 == edit.fmg).unwrap();
            assert_eq!(of.1[usize::try_from(edit.index).unwrap()].0, edit.id, "{at}");
            continue;
        }
        // What changes nothing is no step here
        if case.done.is_empty() || case.name == "Steps" {
            assert!(steps <= case.steps, "{at}");
        } else {
            assert_eq!(steps, case.steps, "{at}");
        }
        assert_eq!(read(state), after(&actions.start, &case.done), "{at}");
        if let Some(theirs) = case.description.as_ref().filter(|_| steps == 1 && case.name != "Group") {
            let step = world.read(|project, _| project.steps(HISTORY).undo[0].clone());
            check_description(&at, &step, theirs);
        }
        let done_ids = ids();
        for _ in 0..steps {
            world.edit(|project| project.undo(HISTORY)).unwrap();
        }
        assert_eq!(read(state), after(&actions.start, &case.undone), "{at}, undone");
        assert_eq!(ids(), first_ids, "{at}");
        for _ in 0..steps {
            world.edit(|project| project.redo(HISTORY)).unwrap();
        }
        assert_eq!(read(state), after(&actions.start, &case.redone), "{at}, redone");
        assert_eq!(ids(), done_ids, "{at}");
        for _ in 0..steps {
            world.edit(|project| project.undo(HISTORY)).unwrap();
        }
    }
}

/// Two views change the same entries, each with undo and redo. What one of them finds removed or changed by the other never
/// stops it.
#[test]
fn two_views_do_what_those_of_csharp_do() {
    let actions: Actions = fixture("actions");
    assert!(actions.views.iter().map(Vec::len).sum::<usize>() > 1000);
    let world = World::edited();
    for (number, lines) in actions.views.iter().enumerate() {
        load(&world.cx()).unwrap();
        for (step, line) in lines.iter().enumerate() {
            let at = format!("sequence {number}, step {step}: {line}");
            let parts: Vec<_> = line.split(' ').collect();
            let part = |index: usize| parts[index].parse::<i32>().unwrap();
            let history = HistoryId { editor: "text", view: part(0) as u32 };
            world.edit(|project| {
                match parts[1] {
                    "Undo" => assert!(project.undo(history)?.is_some(), "{at}"),
                    "Redo" => assert!(project.redo(history)?.is_some(), "{at}"),
                    kind => {
                        let (kind, file, text) = (kind.to_owned(), ITEM.to_owned(), Some(format!("text {}", parts[5])));
                        let edit = EditOf { kind, file, fmg: part(2), index: part(3), id: part(4), text };
                        let action = action_for(project, &edit)?.unwrap();
                        project.execute(history, action)?;
                    }
                }
                let mut now = String::new();
                for (fmg, entries, _) in state(project, ITEM).iter().filter(|fmg| [10, 20].contains(&fmg.0)) {
                    for (id, text) in entries {
                        now.push_str(&format!("{fmg} {id} {}\n", text.as_deref().unwrap_or("null")));
                    }
                }
                assert_eq!(hash(now.as_bytes()), parts[6], "{at}\n{now}");
                Ok(())
            });
        }
    }
}

/// C# writes "x1" for one that was made as a group, and names the place of the last entry instead of the first.
fn check_description(at: &str, step: &StepInfo, theirs: &str) {
    let (name, place) = theirs.split_once(" - ").unwrap_or((theirs, ""));
    assert_eq!(step.name, name.trim_end_matches(" x1"), "{at}");
    if name != "Sort" && (step.name != name || !name.contains(" x")) {
        assert_eq!(step.details.as_deref(), Some(place), "{at}");
    }
}

#[test]
fn groups_are_as_in_csharp() {
    let actions: Actions = fixture("actions");
    let world = World::edited();
    world.read(|project, banks| {
        let (assets, words) = (project.parts.get::<TextAssets>().unwrap(), project.shared.get::<Localization>());
        for case in &actions.groups {
            let entry = uid(banks, doc(banks, &actions.file, case.fmg), case.index);
            let group = group_of(banks, assets, entry);
            assert_eq!(group.is_some(), case.supports_grouping);
            let slot = |member: &GroupMember<'_>| {
                let title = if member.slot.is_title() { "!" } else { "" };
                let index = member.index.map_or(-1, |index| i32::try_from(index).unwrap());
                format!("{}{title} {} {index}", member.slot.label(&words), member.fmg.fmg_id)
            };
            let slots: Vec<_> = group.iter().flatten().map(slot).collect();
            assert_eq!(slots, case.slots, "{} {}", case.fmg, case.index);
        }
    });
}

// Finding

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Finds {
    project: String,
    ids: Vec<i32>,
    offsets: Vec<i32>,
    /// Only those that are found.
    results: BTreeMap<String, Vec<(i32, i32, String)>>,
    global: Vec<GlobalFind>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GlobalFind {
    term: String,
    ignore_case: bool,
    /// By all, by text, by ID.
    found: [Vec<String>; 3],
}

fn place(found: &FoundText<'_>) -> String {
    format!("{}|{}|{}", found.container.file.path.as_str(), found.fmg.fmg_id, found.index)
}

#[test]
fn texts_are_found_as_in_csharp() {
    let finds: Vec<Finds> = fixture("find");
    side_by_side(&finds, |case| {
        let world = World::of(&fixture(&case.project));
        world.read(|project, banks| {
            for (role, results) in &case.results {
                for (id, offset) in case.ids.iter().flat_map(|id| case.offsets.iter().map(move |offset| (id, offset))) {
                    let at = format!("{} {role} {id} + {offset}", case.project);
                    let theirs = results.iter().find(|result| (result.0, result.1) == (*id, *offset));
                    let ours = find_text(project, role, *id, *offset);
                    assert_eq!(ours.is_some(), theirs.is_some(), "{at}");
                    let (Some(ours), Some(theirs)) = (ours, theirs) else { continue };
                    assert_eq!(ours.id(), id.abs().wrapping_add(*offset), "{at}");
                    assert_eq!(ours.entry(), ours.fmg.uids()[ours.index]);
                    if place(&ours) != theirs.2 {
                        // C# has no order for the containers that are used, and none for the others
                        check_other_container(&at, project, banks, role, &ours, &theirs.2);
                    }
                }
            }
            for search in &case.global {
                check_search(&case.project, project, banks, search);
            }
        });
    });
}

/// Ours is the first in the order of the list, and theirs is as good.
fn check_other_container(
    at: &str,
    project: &Project,
    banks: &TextBanks,
    role: &str,
    ours: &FoundText<'_>,
    theirs: &str,
) {
    let game = project.parts.get::<ProjectModel>().unwrap().descriptor.project_type;
    let mut parts = theirs.split('|');
    let container = container_at(banks, parts.next().unwrap());
    let fmg = container.fmg(parts.next().unwrap().parse().unwrap()).unwrap();
    assert_ne!(container.id, ours.container.id, "{at}: in one container the first FMG counts");
    assert!(fmg.internal_name().contains(role) && fmg.has_id(ours.id()), "{at}");
    let is_unused = |container: &Container| is_unused(game, &container.file.name);
    assert_eq!(is_unused(container), is_unused(ours.container), "{at}");
    let order: Vec<_> = banks.primary.containers().iter().map(|one| one.id).collect();
    let index = |container: &Container| order.iter().position(|id| *id == container.id);
    assert!(index(ours.container) < index(container), "{at}");
}

fn check_search(name: &str, project: &Project, banks: &TextBanks, search: &GlobalFind) {
    for (by, theirs) in [SearchMatch::All, SearchMatch::Text, SearchMatch::Id].into_iter().zip(&search.found) {
        let containers = searched(project, SearchIn::PrimaryLanguage, false).unwrap();
        let hits = Search::new(&search.term, by, search.ignore_case).run(containers.iter().flat_map(|one| one.fmgs()));
        let ours = hits.iter().map(|hit| {
            let (doc, index) = banks.find(hit.entry).unwrap();
            assert_eq!(doc.id, hit.fmg);
            format!("{}|{}|{index}", banks.container_of(doc.id).unwrap().file.path.as_str(), doc.fmg_id)
        });
        let ours: BTreeSet<_> = ours.collect();
        assert_eq!(ours.len(), hits.len(), "each once");
        assert_eq!(ours, theirs.iter().cloned().collect(), "{name} {} {by:?}", search.term);
    }
}

#[test]
fn exports_are_written_as_in_csharp() {
    let stored: BTreeMap<String, String> = fixture("stored");
    let entry = |id, text: Option<&str>| fmg::Entry { id, text: text.map(ToOwned::to_owned) };
    let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
    fmg.entries = vec![entry(5, Some("é \"quoted\" <b> 名\n\t💠 & +")), entry(-1, None), entry(7, Some(""))];
    let name = Some("WeaponName.fmg".to_owned());
    let container = StoredFmgContainer {
        name: Some("Export".to_owned()),
        source_container: Some("item_dlc02".to_owned()),
        source_category: Some(language_name(TextContainerCategory::English).to_owned()),
        fmg_wrappers: Some(vec![StoredFmgWrapper {
            name: name.clone(),
            id: 11,
            fmg: Some(StoredFmg::new(name, &fmg, &fmg.entries)),
        }]),
    };
    for (container, theirs) in [(container, &stored["Text"]), (StoredFmgContainer::default(), &stored["Empty"])] {
        let ours = write_stored(&container).unwrap();
        assert_eq!(&ours.replace("\r\n", "\n"), theirs);
        assert_eq!(read_stored(ours.as_bytes()).unwrap(), container);
        let with_bom = [b"\xEF\xBB\xBF", theirs.as_bytes()].concat();
        assert_eq!(read_stored(&with_bom).unwrap(), container);
    }
    let list: TextExportList = serde_json::from_str(&stored["List"]).unwrap();
    let first = &list.entries.as_ref().unwrap()[0];
    assert_eq!((first.entry_id, first.entry_text.as_deref()), (3, Some("é <名>")));
    // What the C# program can't read isn't taken for an empty export
    for broken in ["[]", "3", "{\"FmgWrappers\": 3}", "{\"Name\": \"a\"", "{} {}"] {
        assert!(read_stored(broken.as_bytes()).is_err(), "{broken}");
    }
}

// Loading

#[test]
fn bindings_are_up_to_date() {
    assert_bindings("ed-text/text_core", ed_text::text_core::register);
}

fn paths_of(log: &[String], bank: &str) -> BTreeSet<String> {
    let lines = log.iter().filter(|line| line.ends_with(bank));
    lines.map(|line| line.split(' ').find(|part| part.starts_with("/msg")).unwrap().to_owned()).collect()
}

/// What can't be read doesn't keep the rest from loading.
#[test]
fn damaged_files_are_left_out() {
    let case: Case = fixture("damaged");
    let world = World::of(&case);
    // C# opens the compression of all languages with the editor, and leaves this one out. Here it is found when it is read
    let damaged = "/msg/deude/item_dlc02.msgbnd.dcx";
    let mut found = case.known.iter().map(|one| one.path.as_str()).collect::<BTreeSet<_>>();
    assert!(found.insert(damaged));
    world.read(|_, banks| {
        assert_eq!(found, banks.primary.containers().iter().map(|one| one.file.path.as_str()).collect());
        for known in case.known.iter().filter(|one| one.path.contains("engus")) {
            assert_eq!(container_at(banks, &known.path).fmgs().len(), known.count, "{}", known.path);
        }
    });
    let there: BTreeSet<_> = case.files.keys().map(|path| path["game".len()..].to_owned()).collect();
    let known: BTreeSet<_> = case.known.iter().map(|one| one.path.clone()).collect();
    assert_eq!(there.difference(&known).cloned().collect::<BTreeSet<_>>(), paths_of(&case.log, "Primary"));
    world.read(|_, banks| {
        // The game's own copies are known, and why there is nothing in them
        let broken = banks.vanilla.containers().iter().filter(|one| one.problem().is_some());
        let broken: BTreeSet<_> = broken.map(|one| one.file.path.as_str().to_owned()).collect();
        let mut theirs = paths_of(&case.log, "Vanilla");
        assert!(theirs.remove(damaged));
        assert_eq!(broken, theirs);
    });

    // Those of other languages stay in the list, with the reason
    world.read_all();
    world.read(|_, banks| {
        let broken: Vec<_> = banks.primary.containers().iter().filter(|one| !one.is_read()).collect();
        let paths: BTreeSet<_> = broken.iter().map(|one| one.file.path.as_str().to_owned()).collect();
        let mut theirs = paths_of(&case.failed, "Primary");
        assert!(theirs.insert(damaged.to_owned()));
        assert_eq!(paths, theirs);
        let problem = |path: &str| container_at(banks, path).problem().unwrap().message.clone();
        assert!(problem("/msg/frafr/item_dlc02.msgbnd.dcx").starts_with("Broken.fmg: "));
        assert!(!problem(damaged).is_empty());
        // An empty binder is one that was read
        assert!(container_at(banks, "/msg/engus/menu.msgbnd.dcx").is_read());
        let names: Vec<_> = container_at(banks, ITEM).fmgs().iter().map(|fmg| fmg.name.as_str()).collect();
        assert_eq!(names, ["GoodsName.fmg", "Unknown.fmg", "Second.fmg", "a.fmg.bak"]);
    });

    // Of two FMGs with the same ID each keeps its own texts. C# writes the first one into both
    let second = world.read(|_, banks| {
        let fmg = &container_at(banks, ITEM).fmgs()[2];
        (fmg.id, fmg.uids()[0])
    });
    world.edit(|project| {
        let action = SetTexts::new(project, vec![(second.1, Some("changed".to_owned()))])?.unwrap();
        project.execute(HISTORY, Box::new(action))
    });
    assert!(world.save(&[ITEM]).failed.is_empty());
    let (before, after) = (binder(&world.file(&format!("game{ITEM}"))), binder(&world.file(&format!("project{ITEM}"))));
    assert_eq!(before.files.len(), after.files.len());
    for (before, after) in before.files.iter().zip(&after.files) {
        match before.name.as_deref().unwrap().ends_with("Second.fmg") {
            true => assert_eq!(Fmg::from_bytes(&after.bytes).unwrap().text(300), Some("changed")),
            false => assert_eq!(before.bytes, after.bytes),
        }
    }
}

fn binder(file: &[u8]) -> Bnd4 {
    Bnd4::from_bytes(&sb_containers::decompress(file).unwrap().0).unwrap()
}

/// Whatever is in a file, loading goes on and nothing panics.
#[test]
fn random_damage() {
    let world = World::edited();
    let path = world.folder.join(format!("game{ITEM}"));
    let (plain, compression) = sb_containers::decompress(&fs::read(&path).unwrap()).unwrap();
    let mut seed = 7_u32;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % below
    };
    for round in 0..300 {
        let mut data = plain.clone();
        for _ in 0..=random(4) {
            // The headers are where most can go wrong
            let place = if round % 2 == 0 { random(1024) } else { random(data.len()) };
            data[place] = random(256) as u8;
        }
        data.truncate(if round % 5 == 0 { random(data.len()) } else { data.len() });
        let file = if round % 3 == 0 { data } else { sb_containers::compress(&data, compression).unwrap() };
        fs::write(&path, file).unwrap();
        load(&world.cx()).unwrap();
        world.read(|_, banks| {
            for doc in banks.primary.docs() {
                assert_eq!(doc.entries().len(), doc.uids().len());
                banks.fmg_status(doc.id);
            }
        });
    }
}

/// Only the primary language is there at first. A task reads the rest that the game uses.
#[test]
fn other_languages_are_read_in_the_background() {
    let case: Case = fixture("er_french");
    let world = World::of(&case);
    world.events.0.lock().clear();
    TextEditor.load(&world.cx()).unwrap();
    let wanted = ["/msg/engus/item_dlc02.msgbnd.dcx", "/msg/engus/menu_dlc02.msgbnd.dcx"];
    let start = Instant::now();
    while !world.read(|_, banks| wanted.iter().all(|path| container_at(banks, path).is_read())) {
        assert!(start.elapsed().as_secs() < 60);
        std::thread::yield_now();
    }
    for task in world.host.shared.tasks().list() {
        world.host.shared.tasks().wait(task.id).unwrap();
    }
    // The game doesn't use that one, so it is read only for who asks
    let unused = world.container("/msg/engus/item_dlc01.msgbnd.dcx");
    world.read(|_, banks| assert!(!banks.primary.container(unused).unwrap().is_read()));
    let read = std::mem::take(&mut *world.events.0.lock());
    let opened = read.iter().filter_map(|event| match event {
        Event::DocChanged(changed) => Some((changed.version, changed.docs.clone())),
        _ => None,
    });
    let opened: Vec<_> = opened.collect();
    assert_eq!(opened.len(), 2, "one for each container");
    world.read(|project, banks| {
        for (version, docs) in &opened {
            assert!(*version > 0 && *version <= project.version());
            let container = banks.container_of(docs[0]).unwrap();
            assert_eq!(docs, &container.fmgs().iter().map(|fmg| fmg.id).collect::<Vec<_>>());
            // The game's copy came with it
            assert_ne!(banks.fmg_status(docs[0]), VanillaStatus::NoVanilla);
        }
    });
    assert_eq!(world.call("text/read", json!({ "containers": [unused] })).map(|task| task.is_number()), Ok(true));
}

/// All of them ask for the same containers at once. Each is read by one, and what one of them edits then is kept.
#[test]
fn many_readers_at_once() {
    let case: Case = fixture("er_french");
    let world = World::of(&case);
    let others: Vec<_> = world.read(|_, banks| {
        let others = banks.primary.containers().iter().filter(|one| !one.is_read());
        others.map(|one| one.id).collect()
    });
    assert_eq!(others.len(), 3);
    let (barrier, count) = (Barrier::new(8), AtomicU32::new(0));
    std::thread::scope(|scope| {
        for view in 0..8 {
            let (world, others, barrier, count) = (&world, &others, &barrier, &count);
            scope.spawn(move || {
                barrier.wait();
                let read = read_containers(&world.cx(), others).unwrap();
                count.fetch_add(u32::try_from(read).unwrap(), Relaxed);
                world.edit(|project| {
                    let banks = project.parts.get::<TextBanks>()?;
                    let fmg = banks.primary.container(others[0]).unwrap().fmgs()[0].id;
                    let new = NewEntry { fmg, id: 7000 + view, text: None };
                    let action = AddEntries::new(project, vec![new])?.unwrap();
                    project.execute(HistoryId { editor: "text", view: view as u32 }, Box::new(action))
                });
            });
        }
    });
    assert_eq!(count.load(Relaxed), 3);
    assert_eq!(read_containers(&world.cx(), &others).unwrap(), 0);
    world.read(|_, banks| {
        let fmg = &banks.primary.container(others[0]).unwrap().fmgs()[0];
        assert!((7000..7008).all(|id| fmg.has_id(id)));
        let all: Vec<_> = banks.primary.docs().chain(banks.vanilla.docs()).flat_map(|doc| doc.uids()).collect();
        assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len(), "an id is that of one entry");
        for entry in all {
            let (doc, index) = banks.find(*entry).unwrap();
            assert_eq!(doc.uids()[index], *entry);
        }
    });
    // One that is gone is nothing to read
    assert_eq!(read_containers(&world.cx(), &[0, u32::MAX]).unwrap(), 0);
}

#[test]
fn loading_again_and_closing() {
    let world = World::edited();
    let entry = |world: &World| world.read(|_, banks| uid(banks, doc(banks, ITEM, 10), 0));
    let first = entry(&world);
    let set = |world: &World, entry: u32| {
        world.edit(|project| {
            let action = SetTexts::new(project, vec![(entry, Some("changed".to_owned()))])?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
    };
    set(&world, first);
    load(&world.cx()).unwrap();
    assert!(world.unsaved().is_empty());
    assert_eq!(world.edit(|project| project.undo(HISTORY)), None, "its step went with the texts");
    let error = world.try_edit(|project| SetTexts::new(project, vec![(first, None)]).map(|_| ())).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    set(&world, entry(&world));
    world.edit(|project| {
        TextEditor.unload(project);
        assert_eq!(project.documents().ids().count(), 0);
        TextEditor.mark_unsaved(project);
        assert!(TextEditor.unsaved(project).is_empty());
        Ok(())
    });
    preload(&world.cx()).unwrap();
    for (name, args) in [("text/containers", json!(null)), ("text/find", json!({ "role": "a", "id": 1 }))] {
        assert_eq!(world.call(name, args).unwrap_err().code, ErrorCode::NotLoaded, "{name}");
    }
}

/// How many FMGs have a comparison that is kept.
fn compared(world: &World) -> usize {
    world.read(|_, banks| format!("{banks:?}").matches("Compared {").count())
}

/// Whoever reads a container compares it too, so that the first list of all doesn't keep edits waiting for that.
#[test]
fn what_is_read_is_compared() {
    let world = World::of(&fixture("er_french"));
    let count = || world.read(|_, banks| banks.primary.docs().filter(|doc| banks.vanilla_doc(doc).is_some()).count());
    let before = count();
    assert_eq!(compared(&world), before);
    preload(&world.cx()).unwrap();
    assert!(count() > before);
    assert_eq!(compared(&world), count());
}

/// The texts of another project of the same game.
#[test]
fn other_projects_beside_this_one() {
    let case: Case = fixture("er");
    let world = World::of(&case);
    let files = case.files();
    let model = World::model(ProjectType::ER, &world.folder, &world.folder.join("game"), files.keys());
    let ids = |banks: &TextBanks| banks.primary.docs().flat_map(|doc| doc.uids().to_vec()).collect::<Vec<_>>();
    let before = world.read(|_, banks| ids(banks));
    for name in ["a", "b", "a"] {
        load_other(&world.cx(), name, &model).unwrap();
    }
    let other = world.read(|_, banks| {
        assert_eq!(banks.others.iter().map(|bank| bank.name()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(ids(banks), before);
        for bank in &banks.others {
            let own = container_at(banks, ITEM);
            let container = bank.at(&own.file.path).unwrap();
            assert_eq!(container.fmgs().len(), own.fmgs().len());
            for (theirs, ours) in container.fmgs().iter().zip(own.fmgs()) {
                assert_eq!(theirs.entries(), ours.entries());
                assert_eq!(banks.fmg_status(theirs.id), banks.fmg_status(ours.id));
                assert_eq!(banks.container_of(theirs.id).unwrap().id, container.id);
            }
        }
        banks.others[1].docs().next().unwrap().uids()[0]
    });
    // They are only for reading
    let error = world.try_edit(|project| SetTexts::new(project, vec![(other, None)]).map(|_| ())).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
    world.edit(|project| {
        let banks = project.parts.get_mut::<TextBanks>()?;
        banks.remove_other("b");
        assert!(banks.find(other).is_some());
        banks.remove_other("a");
        assert!(banks.find(other).is_none() && banks.others.is_empty());
        banks.remove_other("a");
        Ok(())
    });
    // Nothing of them is left
    let own = world.read(|_, banks| banks.primary.docs().filter(|doc| banks.vanilla_doc(doc).is_some()).count());
    assert_eq!(compared(&world), own);
    let mut wrong = model.clone();
    wrong.descriptor.project_type = ProjectType::NR;
    assert_eq!(load_other(&world.cx(), "c", &wrong).unwrap_err().code, ErrorCode::Invalid);
}

// Editing

/// The rules for every action (`sb_edit::testing`), and that an undo or redo leads to the entry while the edit itself doesn't.
#[test]
fn actions_keep_the_rules() {
    let world = World::edited();
    world.edit(|project| {
        // Without this the mark would be another after an undo, as it is in C#
        TextEditor.mark_unsaved(project);
        let (item, npc, entries) = {
            let banks = project.parts.get::<TextBanks>()?;
            let item = doc(banks, ITEM, 10);
            let entry = |fmg, index| uid(banks, doc(banks, ITEM, fmg), index);
            (item, doc(banks, ITEM, 18), [entry(10, 0), entry(10, 3), entry(20, 1), entry(18, 2)])
        };
        type Make<'a> = Box<dyn Fn(&Project, Option<u32>) -> Box<dyn Action> + 'a>;
        macro_rules! make {
            ($make:expr) => {
                Box::new(move |project: &Project, view: Option<u32>| {
                    let make: fn(&Project, [u32; 4], DocId, DocId) -> _ = $make;
                    let action = make(project, entries, item, npc).unwrap().unwrap();
                    let action: Box<dyn Action> = match view {
                        Some(view) => Box::new(action.shown_in(view)),
                        None => Box::new(action),
                    };
                    action
                })
            };
        }
        // With the entry that each leads to: of an entry that is given twice only the last one counts
        let all: [(u32, Make<'_>); 6] = [
            (
                entries[0],
                make!(|project, entries, _, _| {
                    SetTexts::new(project, [1, 0, 2, 3, 1].map(|i| (entries[i], Some(format!("text {i}")))).to_vec())
                }),
            ),
            (
                entries[0],
                make!(|project, entries, _, _| {
                    SetIds::new(
                        project,
                        vec![(entries[2], 5), (entries[0], 106), (entries[3], 106), (entries[2], 9000)],
                    )
                }),
            ),
            (
                0,
                make!(|project, _, item, npc| {
                    let new = |fmg, id| NewEntry { fmg, id, text: None };
                    AddEntries::new(project, vec![new(npc, 105), new(item, 105), new(item, 105), new(item, -1)])
                }),
            ),
            (0, make!(|project, entries, _, _| AddEntries::copies(project, &entries.map(|entry| (entry, 3))))),
            (
                entries[3],
                make!(|project, entries, _, _| {
                    DeleteEntries::new(project, vec![entries[3], entries[0], entries[1], entries[0], entries[2]])
                }),
            ),
            (0, make!(|project, _, _, npc| SortEntries::new(project, npc))),
        ];
        let snapshot = |project: &Project| (state(project, ITEM), uids(project, ITEM));
        for (first, make) in &all {
            let reports = assert_undo(project, HISTORY, make(project, None), snapshot);
            assert_eq!([&reports.applied.reveal, &reports.undone.reveal, &reports.redone.reveal], [&None; 3]);
            project.undo(HISTORY)?;

            let applied = project.execute(HISTORY, make(project, Some(8)))?;
            assert_eq!(applied.reveal, None);
            for changes in [project.undo(HISTORY)?.unwrap(), project.redo(HISTORY)?.unwrap()] {
                match &changes.ids {
                    ChangedIds::All => assert_eq!(changes.reveal, None),
                    ChangedIds::These(ids) => {
                        let shown = changes.reveal.unwrap();
                        assert_eq!((shown.editor, shown.view, &shown.objects[..]), ("text", 8, &ids[..1]));
                        assert!(*first == 0 || *first == ids[0]);
                        // Also for one that isn't there: then its FMG is shown
                        assert!(project.parts.get::<TextBanks>()?.doc_of(ids[0]).is_some());
                    }
                }
            }
            project.undo(HISTORY)?;
        }
        Ok(())
    });
}

#[test]
fn an_action_that_does_nothing_is_no_step() {
    let world = World::edited();
    world.edit(|project| {
        let banks = project.parts.get::<TextBanks>()?;
        let (item, entry) = (doc(banks, ITEM, 10), uid(banks, doc(banks, ITEM, 10), 0));
        let text = banks.doc(item).unwrap().entries()[0].text.clone();
        assert!(SetTexts::new(project, vec![(entry, text)])?.is_none());
        assert!(SetTexts::new(project, Vec::new())?.is_none());
        assert!(SetIds::new(project, vec![(entry, 100)])?.is_none());
        assert!(AddEntries::new(project, Vec::new())?.is_none());
        assert!(DeleteEntries::new(project, Vec::new())?.is_none());
        assert!(SortEntries::new(project, item)?.is_none());
        Ok(())
    });
    world.set(|all| all.TextEditor_Language_Sync_Apply_Prefix = false);
    world.read(|project, _| assert_eq!(SetTexts::to_translate(project, None), None));
    world.set(|all| {
        all.TextEditor_Language_Sync_Apply_Prefix = true;
        all.TextEditor_Language_Sync_Prefix = "TODO ".to_owned();
    });
    world.read(|project, _| {
        assert_eq!(SetTexts::to_translate(project, None).as_deref(), Some("TODO "));
        assert_eq!(SetTexts::to_translate(project, Some("a".to_owned())).as_deref(), Some("TODO a"));
    });
}

/// One view deletes entries that steps of another one are about. Those steps go on being undone and redone, so that the
/// older ones can be reached, also when the other view is closed.
#[test]
fn steps_about_entries_that_are_gone() {
    let world = World::edited();
    let other = HistoryId { editor: "text", view: 4 };
    let start = fixture::<Actions>("actions").start;
    let read = |project: &Project, entry: u32| {
        let banks = project.parts.get::<TextBanks>().unwrap();
        banks.find(entry).map(|(doc, index)| doc.entries()[index].text.clone().unwrap_or_default())
    };
    for is_closed in [false, true] {
        world.edit(|project| {
            let entries = uids(project, ITEM).concat();
            let set = |entry: u32, text: &str| vec![(entry, Some(text.to_owned()))];
            let kept = entries[0];
            let old = read(project, kept);
            project.execute(HISTORY, Box::new(SetTexts::new(project, set(kept, "older"))?.unwrap()))?;
            // Several actions on several entries, some of which stay
            let texts = [set(entries[1], "a"), set(entries[2], "b"), set(entries[3], "c")].concat();
            project.execute(HISTORY, Box::new(SetTexts::new(project, texts)?.unwrap()))?;
            let ids = vec![(entries[1], 5000), (entries[2], 5001), (entries[4], 5002)];
            project.execute(HISTORY, Box::new(SetIds::new(project, ids)?.unwrap()))?;
            let copies = AddEntries::copies(project, &[(entries[1], 6000), (entries[5], 6001)])?.unwrap();
            let copied = copies.entries();
            project.execute(HISTORY, Box::new(copies))?;
            let delete = DeleteEntries::new(project, vec![entries[6], entries[7]])?.unwrap();
            project.execute(HISTORY, Box::new(delete))?;
            let done = state(project, ITEM);

            let gone = vec![entries[1], entries[2], copied[0]];
            project.execute(other, Box::new(DeleteEntries::new(project, gone)?.unwrap()))?;
            if is_closed {
                project.forget(other)?;
            }
            for _ in 0..5 {
                assert!(project.undo(HISTORY)?.is_some());
            }
            assert_eq!((read(project, kept), read(project, entries[1])), (old, None));
            assert_eq!(project.undo(HISTORY)?, None);
            if is_closed {
                let left: Vec<_> = uids(project, ITEM).concat();
                assert_eq!(
                    left,
                    entries
                        .iter()
                        .filter(|entry| ![entries[1], entries[2]].contains(entry))
                        .copied()
                        .collect::<Vec<_>>()
                );
                return Ok(());
            }
            for _ in 0..5 {
                assert!(project.redo(HISTORY)?.is_some());
            }
            // What was done to them meanwhile is in them
            project.undo(other)?.unwrap();
            let sorted = |mut state: Vec<FmgState>| {
                state.iter_mut().for_each(|fmg| fmg.1.sort());
                state.into_iter().map(|(id, entries, _)| (id, entries)).collect::<Vec<_>>()
            };
            assert_eq!(sorted(state(project, ITEM)), sorted(done));
            for _ in 0..5 {
                project.undo(HISTORY)?.unwrap();
            }
            assert_eq!(sorted(state(project, ITEM)), sorted(start.clone()));
            Ok(())
        });
        load(&world.cx()).unwrap();
    }
}

/// One view adds an entry and another deletes it. Whatever is undone and redone then, it is there once; in C# it can be in the
/// list twice.
#[test]
fn an_entry_is_there_once() {
    let world = World::edited();
    let other = HistoryId { editor: "text", view: 4 };
    world.edit(|project| {
        let fmg = doc(project.parts.get::<TextBanks>()?, ITEM, 10);
        let add = AddEntries::new(project, vec![NewEntry { fmg, id: 103, text: None }])?.unwrap();
        let entry = add.entries()[0];
        let count = |project: &Project| uids(project, ITEM).concat().iter().filter(|uid| **uid == entry).count();
        project.execute(HISTORY, Box::new(add))?;
        project.execute(other, Box::new(DeleteEntries::new(project, vec![entry])?.unwrap()))?;
        project.undo(HISTORY)?.unwrap();
        project.undo(other)?.unwrap();
        assert_eq!(count(project), 1);
        project.redo(HISTORY)?.unwrap();
        assert_eq!(count(project), 1);
        project.undo(HISTORY)?.unwrap();
        assert_eq!(count(project), 0);
        project.redo(other)?.unwrap();
        project.redo(HISTORY)?.unwrap();
        project.undo(other)?.unwrap();
        assert_eq!(count(project), 1);
        assert_eq!(uids(project, ITEM)[0].len(), 10);
        Ok(())
    });
}

/// As if they were made one after another, so the last one counts, also when it is what was there.
#[test]
fn the_same_entry_twice_in_one_edit() {
    let world = World::edited();
    let entry = world.read(|_, banks| uid(banks, doc(banks, ITEM, 10), 0));
    let old = |world: &World| world.read(|project, _| state(project, ITEM));
    let start = old(&world);
    let text = start[0].1[0].1.clone().unwrap();
    let set = |texts: &[&str]| {
        let changes: Vec<_> = texts.iter().map(|text| json!({ "entry": entry, "text": text })).collect();
        world.call("text/entry/set-text", json!({ "view": 3, "changes": changes })).unwrap()
    };
    assert_eq!(set(&["x", &text]), json!(null));
    assert_eq!(old(&world), start);
    assert_eq!(set(&["x", &text, "y"])["ids"], json!({ "These": [entry] }));
    assert_eq!(old(&world)[0].1[0].1.as_deref(), Some("y"));
    world.edit(|project| {
        project.undo(HISTORY)?;
        assert!(SetIds::new(project, vec![(entry, 5), (entry, 100)])?.is_none());
        let action = SetIds::new(project, vec![(entry, 5), (entry, 150)])?.unwrap();
        project.execute(HISTORY, Box::new(action))?;
        assert_eq!(state(project, ITEM)[0].1[5].0, 150);
        project.undo(HISTORY)
    });
    assert_eq!(old(&world), start);
}

// Saving

fn hook(world: &World, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
    world.read(|project, _| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        files.before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    });
}

/// Sets the text of an entry of an FMG of [`ITEM`], or of another file.
fn set(world: &World, path: &str, fmg: i32, index: usize, text: &str) {
    world.edit(|project| {
        let banks = project.parts.get::<TextBanks>()?;
        let entry = uid(banks, doc(banks, path, fmg), index);
        let action = SetTexts::new(project, vec![(entry, Some(text.to_owned()))])?.unwrap();
        project.execute(HISTORY, Box::new(action))
    });
}

#[test]
fn a_save_that_fails_keeps_the_file_and_the_marks() {
    let world = World::of(&fixture("er"));
    let menu = "/msg/engus/menu_dlc02.msgbnd.dcx";
    set(&world, ITEM, 10, 0, "changed");
    set(&world, menu, 1, 0, "changed");
    let unsaved = || world.read(|project, _| TextEditor.unsaved(project));
    let names = |files: &[UnsavedFile]| files.iter().map(|file| file.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&unsaved()), [ITEM, menu]);
    let first = world.read(|_, banks| doc(banks, ITEM, 10));
    assert_eq!((unsaved()[0].editor.as_str(), unsaved()[0].doc), ("text", Some(first)));

    let before = world.file(&format!("project{ITEM}"));
    hook(&world, |path| match path.contains("item") {
        true => Err(AppError::refused("in use")),
        false => Ok(()),
    });
    let report = TextEditor.save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.saved.len(), 1, "{report:?}");
    assert_eq!(report.failed.iter().map(|file| file.error.code).collect::<Vec<_>>(), [ErrorCode::Refused]);
    assert_eq!(names(&unsaved()), [ITEM]);
    assert_eq!(world.file(&format!("project{ITEM}")), before);

    hook(&world, |_| Ok(()));
    assert!(world.save(&[ITEM]).failed.is_empty());
    assert!(unsaved().is_empty());
    // As in C#, an undo is a change, too
    world.edit(|project| project.undo(HISTORY));
    assert_eq!(names(&unsaved()), [menu]);
}

/// Another program or editor changed the file. What isn't an FMG stays, and an FMG that is gone isn't lost silently.
#[test]
fn a_file_that_was_changed_since() {
    let world = World::of(&fixture("er"));
    let path = world.folder.join(format!("project{ITEM}"));
    let (plain, compression) = sb_containers::decompress(&fs::read(&path).unwrap()).unwrap();
    let mut theirs = Bnd4::from_bytes(&plain).unwrap();
    let write = |binder: &Bnd4| {
        fs::write(&path, sb_containers::compress(&binder.to_bytes().unwrap(), compression).unwrap()).unwrap();
    };
    set(&world, ITEM, 10, 0, "changed");
    let other = theirs.files.iter().position(|file| file.id == 5555).unwrap();
    theirs.files[other].bytes = b"another program".to_vec();
    theirs.files.reverse();
    write(&theirs);
    assert!(world.save(&[ITEM]).failed.is_empty());
    let written = binder(&fs::read(&path).unwrap());
    let ids = |binder: &Bnd4| binder.files.iter().map(|file| file.id).collect::<Vec<_>>();
    assert_eq!(ids(&written), ids(&theirs));
    let of = |id: i32| &written.files.iter().find(|file| file.id == id).unwrap().bytes;
    assert_eq!(of(5555), b"another program");
    assert_eq!(Fmg::from_bytes(of(10)).unwrap().text(100), Some("changed"));

    // One that wasn't changed here may go
    theirs.files.retain(|file| file.id != 11);
    write(&theirs);
    set(&world, ITEM, 10, 0, "again");
    assert!(world.save(&[ITEM]).failed.is_empty());
    theirs.files.retain(|file| file.id != 10);
    write(&theirs);
    set(&world, ITEM, 10, 0, "and again");
    let before = fs::read(&path).unwrap();
    let report = world.save(&[ITEM]);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert!(report.failed[0].error.message.starts_with("Fmg_10.fmg isn't in the file any more"), "{report:?}");
    assert_eq!(world.unsaved(), [format!("{ITEM}|10")]);
    assert_eq!(fs::read(&path).unwrap(), before);
    // A file that is no container now isn't overwritten
    fs::write(&path, b"nothing").unwrap();
    assert_eq!(world.save(&[ITEM]).failed.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"nothing");
}

fn edit_binder(bytes: &[u8], edit: impl FnOnce(&mut Bnd4)) -> Vec<u8> {
    let (plain, compression) = sb_containers::decompress(bytes).unwrap();
    let mut binder = Bnd4::from_bytes(&plain).unwrap();
    edit(&mut binder);
    sb_containers::compress(&binder.to_bytes().unwrap(), compression).unwrap()
}

#[test]
fn a_save_and_undo_keep_another_writers_fmgs() {
    let world = World::of(&fixture("er"));
    let path = world.folder.join(format!("project{ITEM}"));
    let original = fs::read(&path).unwrap();
    let title = |binder: &Bnd4| {
        let file = binder.files.iter().find(|file| file.id == 10).unwrap();
        Fmg::from_bytes(&file.bytes).unwrap().text(100).map(str::to_owned)
    };
    let before = title(&binder(&original));
    set(&world, ITEM, 10, 0, "local");
    let external = edit_binder(&original, |binder| {
        let sibling = binder.files.iter_mut().find(|file| file.id == 11).unwrap();
        let mut fmg = Fmg::from_bytes(&sibling.bytes).unwrap();
        fmg.set_text(100, Some("outside".into()));
        sibling.bytes = fmg.to_bytes().unwrap();
        sibling.bytes.extend_from_slice(b"preserve this padding");
        let mut new = sibling.clone();
        new.id = 9001;
        new.name = Some("Added.fmg".into());
        binder.files.push(new);
        binder.files.reverse();
    });
    fs::write(&path, &external).unwrap();
    let others = |binder: Bnd4| binder.files.into_iter().filter(|file| file.id != 10).collect::<Vec<_>>();
    let expected = others(binder(&external));
    let save = |text: Option<&str>| {
        let report = world.save(&[ITEM]);
        assert_eq!(report.saved.len(), 1, "{report:?}");
        assert!(world.unsaved().is_empty());
        let current = binder(&fs::read(&path).unwrap());
        assert_eq!(title(&current).as_deref(), text);
        assert_eq!(others(current), expected);
    };
    save(Some("local"));
    world.edit(|project| project.undo(HISTORY));
    save(before.as_deref());
    world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
    save(before.as_deref());
}

#[test]
fn a_des_save_preserves_an_independent_or_racing_plain_binder() {
    const ITEM_DES: &str = "/msg/na_english/item.msgbnd.dcx";
    let world = World::of(&fixture("des"));
    world.read_all();
    let packed = format!("project{ITEM_DES}");
    let twin = world.folder.join("project/msg/na_english/item.msgbnd");
    let original = world.file(&packed);
    let (plain, _) = sb_containers::decompress(&original).unwrap();
    let mut other = sb_containers::Bnd3::from_bytes(&plain).unwrap();
    let sibling = other.files.iter_mut().find(|file| file.id == 11).unwrap();
    let mut fmg = Fmg::from_bytes(&sibling.bytes).unwrap();
    fmg.set_text(100, Some("outside".into()));
    sibling.bytes = fmg.to_bytes().unwrap();
    let external = other.to_bytes().unwrap();
    set(&world, ITEM_DES, 10, 0, "local");

    let conflict = || {
        let report = world.save(&[ITEM_DES]);
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
        assert_eq!(world.unsaved(), [format!("{ITEM_DES}|10")]);
        assert_eq!(world.file(&packed), original);
        assert_eq!(fs::read(&twin).unwrap(), external);
    };
    fs::write(&twin, &external).unwrap();
    conflict();

    fs::write(&twin, &plain).unwrap();
    let (target, bytes) = (twin.clone(), external.clone());
    hook(&world, move |_| Ok(fs::write(&target, &bytes)?));
    conflict();

    hook(&world, |_| Ok(()));
    fs::write(&twin, &plain).unwrap();
    assert_eq!(world.save(&[ITEM_DES]).saved.len(), 1);
    assert!(world.unsaved().is_empty());
    let (saved, _) = sb_containers::decompress(&world.file(&packed)).unwrap();
    assert_eq!(fs::read(&twin).unwrap(), saved);
    let binder = sb_containers::Bnd3::from_bytes(&saved).unwrap();
    let local = binder.files.iter().find(|file| file.id == 10).unwrap();
    assert_eq!(Fmg::from_bytes(&local.bytes).unwrap().text(100), Some("local"));
}

#[test]
fn a_same_named_fmg_in_another_folder_does_not_inherit_edits() {
    let world = World::of(&fixture("er"));
    let path = world.folder.join(format!("project{ITEM}"));
    set(&world, ITEM, 10, 0, "local");
    let external = edit_binder(&fs::read(&path).unwrap(), |binder| {
        let file = binder.files.iter_mut().find(|file| file.id == 10).unwrap();
        file.name = Some("another/Fmg_10.fmg".to_owned());
    });
    fs::write(&path, &external).unwrap();
    let report = world.save(&[ITEM]);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(world.unsaved(), [format!("{ITEM}|10")]);
}

#[test]
fn simultaneous_edits_of_repeated_fmgs_need_identifiable_slots() {
    for same_path in [false, true] {
        let mut files = fixture::<Case>("damaged").files();
        let original = edit_binder(&files[&format!("game{ITEM}")], |binder| {
            let mut pair = binder.files.iter_mut().filter(|file| file.id == 7777);
            let first = r"one\Shared.fmg";
            let second = if same_path { first } else { "two/Shared.fmg" };
            pair.next().unwrap().name = Some(first.to_owned());
            pair.next().unwrap().name = Some(second.to_owned());
        });
        files.insert(format!("project{ITEM}"), original.clone());
        let world = World::new(ProjectType::ER, &files, |_| {});
        load(&world.cx()).unwrap();
        let changes = world.read(|_, banks| {
            let pair = container_at(banks, ITEM).fmgs().iter().filter(|fmg| fmg.fmg_id == 7777);
            pair.map(|fmg| {
                assert_eq!(fmg.name, "Shared.fmg");
                (fmg.uids()[0], Some(format!("local {}", fmg.entries()[0].id)))
            })
            .collect()
        });
        world.edit(|project| {
            let action = SetTexts::new(project, changes)?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
        let path = world.folder.join(format!("project{ITEM}"));
        let reordered = edit_binder(&original, |binder| binder.files.reverse());
        fs::write(&path, &reordered).unwrap();
        if same_path {
            let report = world.save(&[ITEM]);
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
            assert_eq!(fs::read(&path).unwrap(), reordered);
            assert_eq!(world.unsaved().len(), 2);
            fs::write(&path, &original).unwrap();
            world.read(|project, _| {
                project.parts.get::<ProjectFiles>().unwrap().before_checked_write(|_, check| {
                    assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
                    Err(AppError::new(ErrorCode::Held, "review"))
                });
            });
            assert_eq!(world.save(&[ITEM]).failed[0].error.code, ErrorCode::Held);
            assert_eq!(fs::read(&path).unwrap(), original);
            hook(&world, |_| Ok(()));
        }
        let before = binder(if same_path { &original } else { &reordered });
        assert_eq!(world.save(&[ITEM]).saved.len(), 1);
        assert!(world.unsaved().is_empty());
        let after = binder(&fs::read(&path).unwrap());
        for (old, new) in before.files.iter().zip(&after.files) {
            if old.id == 7777 {
                assert_eq!(old.name, new.name);
                let id = Fmg::from_bytes(&old.bytes).unwrap().entries[0].id;
                let actual = Fmg::from_bytes(&new.bytes).unwrap();
                assert_eq!(actual.text(id).unwrap(), format!("local {id}"));
            } else {
                assert_eq!(old, new);
            }
        }
        world.edit(|project| project.undo(HISTORY));
        assert_eq!(world.save(&[ITEM]).saved.len(), 1);
        assert_eq!(binder(&fs::read(&path).unwrap()).files, before.files);
    }
}

#[test]
fn repeated_fmg_ids_follow_names_and_refuse_an_ambiguous_reorder() {
    for (same_name, reorder) in [(false, true), (true, false), (true, true)] {
        let mut files = fixture::<Case>("damaged").files();
        let original = edit_binder(&files[&format!("game{ITEM}")], |binder| {
            if same_name {
                let mut pair = binder.files.iter_mut().filter(|file| file.id == 7777);
                let name = pair.next().unwrap().name.clone();
                pair.next().unwrap().name = name;
            }
        });
        files.insert(format!("project{ITEM}"), original.clone());
        let world = World::new(ProjectType::ER, &files, |_| {});
        load(&world.cx()).unwrap();
        let entry = world.read(|_, banks| container_at(banks, ITEM).fmgs()[2].uids()[0]);
        world.edit(|project| {
            let action = SetTexts::new(project, vec![(entry, Some("local".into()))])?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
        let path = world.folder.join(format!("project{ITEM}"));
        let latest = edit_binder(&original, |binder| {
            if reorder {
                binder.files.reverse();
            }
        });
        fs::write(&path, &latest).unwrap();
        let report = world.save(&[ITEM]);
        let written = fs::read(&path).unwrap();
        if same_name && reorder {
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert_eq!(written, latest);
            assert_eq!(world.unsaved(), [format!("{ITEM}|7777")]);
        } else {
            assert_eq!(report.saved.len(), 1, "{report:?}");
            for (before, after) in binder(&latest).files.iter().zip(binder(&written).files) {
                if before.id == 7777 && Fmg::from_bytes(&before.bytes).unwrap().text(300).is_some() {
                    assert_eq!(Fmg::from_bytes(&after.bytes).unwrap().text(300), Some("local"));
                } else {
                    assert_eq!(*before, after);
                }
            }
        }
    }
}

#[test]
fn a_binder_changed_during_publication_stays_unsaved() {
    let world = World::of(&fixture("er"));
    let path = world.folder.join(format!("project{ITEM}"));
    let external = edit_binder(&fs::read(&path).unwrap(), |binder| binder.files.reverse());
    set(&world, ITEM, 10, 0, "local");
    let bytes = external.clone();
    world.read(|project, _| {
        project.parts.get::<ProjectFiles>().unwrap().before_checked_write(move |_, check| {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Save(_)));
            Ok(fs::write(&path, &bytes)?)
        });
    });
    let report = world.save(&[ITEM]);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert_eq!(world.file(&format!("project{ITEM}")), external);
    assert_eq!(world.unsaved(), [format!("{ITEM}|10")]);
}

#[test]
fn clean_loose_fmgs_require_the_loaded_file() {
    for name in ["ds2", "ds2s"] {
        let mut case = fixture::<Case>(name);
        let project = format!("project{LOOSE_ITEM}");
        // A missing project file must be noticed even when the game has the same bytes.
        case.files.insert(format!("game{LOOSE_ITEM}"), case.files[&project].clone());
        let world = World::of(&case);
        let path = world.folder.join(project);
        let original = fs::read(&path).unwrap();
        let mut other = Fmg::from_bytes(&original).unwrap();
        other.set_text(100, Some("outside".into()));
        let external = other.to_bytes().unwrap();
        fs::write(&path, &external).unwrap();
        let report = world.save(&[LOOSE_ITEM]);
        assert!(report.saved.is_empty() && report.failed.is_empty(), "{name}: {report:?}");
        world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
        let report = TextEditor.save(&world.cx(), SaveScope::All).unwrap();
        assert!(report.saved.is_empty() && report.failed.is_empty(), "{name}: {report:?}");
        let conflict = || {
            let report = world.save(&[LOOSE_ITEM]);
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{name}: {report:?}");
            assert!(report.saved.is_empty() && world.unsaved().is_empty());
        };
        conflict();
        assert_eq!(fs::read(&path).unwrap(), external);
        fs::remove_file(&path).unwrap();
        conflict();
        assert!(!path.exists());
        fs::write(&path, &original).unwrap();
        assert_eq!(world.save(&[LOOSE_ITEM]).saved.len(), 1);
        assert!(world.unsaved().is_empty());
    }
}

#[test]
fn loose_fmg_first_save_edits_and_undo_refresh_the_file() {
    let mut case = fixture::<Case>("ds2s");
    let project = format!("project{LOOSE_ITEM}");
    case.files.remove(&project);
    let world = World::of(&case);
    world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
    let game = world.folder.join(format!("game{LOOSE_ITEM}"));
    let path = world.folder.join(project);
    let original = fs::read(&game).unwrap();
    fs::write(&game, b"changed").unwrap();
    assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
    assert!(!path.exists());
    fs::remove_file(&game).unwrap();
    assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
    assert!(!path.exists());
    fs::write(&game, &original).unwrap();
    let save = || {
        let report = world.save(&[LOOSE_ITEM]);
        assert_eq!(report.saved.len(), 1, "{report:?}");
        assert!(world.unsaved().is_empty());
        Fmg::from_bytes(&fs::read(&path).unwrap()).unwrap()
    };
    let first = save();
    assert_eq!(first, Fmg::from_bytes(&original).unwrap());
    fs::remove_file(&path).unwrap();
    assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
    // An explicit edit of the singleton still wins over the current file.
    fs::write(&path, b"external").unwrap();
    set(&world, LOOSE_ITEM, -1, 0, "local");
    assert_eq!(save().text(100), Some("local"));
    assert_eq!(save().text(100), Some("local"));
    // Another writer restores the exact bytes from load. These are no longer ours.
    fs::write(&path, &original).unwrap();
    assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(world.unsaved().is_empty());
    world.edit(|project| project.undo(HISTORY));
    assert_eq!(world.unsaved(), [format!("{LOOSE_ITEM}|-1")]);
    assert_eq!(save(), first);
    assert_eq!(save(), first);
}

#[test]
fn held_clean_loose_fmgs_require_an_editor_retry_and_remember_what_was_written() {
    for in_project in [false, true] {
        let project = format!("project{LOOSE_ITEM}");
        let mut inputs = fixture::<Case>("ds2").files();
        if in_project {
            // An unmodified save can still change the file's representation.
            inputs.get_mut(&project).unwrap().extend_from_slice(b"padding");
        } else {
            inputs.remove(&project);
        }
        let world = World::new(ProjectType::DS2, &inputs, |all| all.TextEditor_Allow_Unmodified_Save = true);
        load(&world.cx()).unwrap();
        let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
        let target = world.folder.join(&project);
        let source = if in_project { target.clone() } else { world.folder.join(format!("game{LOOSE_ITEM}")) };
        let original = fs::read(&source).unwrap();
        files.before_checked_write(|_, check| {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
            Err(AppError::new(ErrorCode::Held, "review"))
        });
        assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Held);
        assert_eq!(target.exists(), in_project);
        assert_eq!(fs::read(&source).unwrap(), original);
        assert!(world.unsaved().is_empty());

        // Approval permits this operation to be attempted again in the editor.
        files.before_checked_write(|_, check| {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
            Ok(())
        });
        fs::write(&source, b"changed while held").unwrap();
        assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&source).unwrap(), b"changed while held");
        assert_eq!(target.exists(), in_project);
        fs::write(&source, &original).unwrap();
        assert_eq!(world.save(&[LOOSE_ITEM]).saved.len(), 1);
        assert_eq!(fs::read(&target).unwrap(), Fmg::from_bytes(&original).unwrap().to_bytes().unwrap());

        // Immediately restore the pre-approval state. The old bytes are no longer current.
        if in_project {
            assert_ne!(fs::read(&target).unwrap(), original);
            fs::write(&target, &original).unwrap();
        } else {
            fs::remove_file(&target).unwrap();
        }
        assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(target.exists(), in_project);
        assert_eq!(fs::read(&source).unwrap(), original);
        assert!(world.unsaved().is_empty());
    }
}

#[test]
fn held_dirty_loose_fmgs_recheck_the_destination_and_keep_new_edits_dirty() {
    let project = format!("project{LOOSE_ITEM}");
    let world = World::of(&fixture("ds2"));
    world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let hold = || {
        let (send, receive) = std::sync::mpsc::channel();
        files.before_checked_write(move |given, check| {
            let sb_project::vfs::WriteCheck::Save(review) = check else { panic!("expected an independent save") };
            let (path, data) = given[0];
            send.send((review.clone(), path.clone(), data.to_vec())).unwrap();
            Err(AppError::new(ErrorCode::Held, "review"))
        });
        assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Held);
        hook(&world, |_| Ok(()));
        receive.try_recv().unwrap()
    };
    let original = world.file(&project);
    set(&world, LOOSE_ITEM, -1, 0, "held");
    let (review, path, data) = hold();
    assert_eq!(world.file(&project), original);
    assert_eq!(world.unsaved(), [format!("{LOOSE_ITEM}|-1")]);
    let target = world.folder.join(&project);
    fs::write(&target, b"changed while held").unwrap();
    let retry = files.write_reviewed(review, &[(&path, &data)], &Default::default()).unwrap_err();
    assert_eq!(retry.code, ErrorCode::Conflict);
    assert_eq!(world.file(&project), b"changed while held");
    assert_eq!(world.unsaved(), [format!("{LOOSE_ITEM}|-1")]);

    let (review, path, data) = hold();
    set(&world, LOOSE_ITEM, -1, 0, "newer");
    files.write_reviewed(review, &[(&path, &data)], &Default::default()).unwrap();
    assert_eq!(Fmg::from_bytes(&world.file(&project)).unwrap().text(100), Some("held"));
    assert_eq!(world.unsaved(), [format!("{LOOSE_ITEM}|-1")]);
    assert_eq!(world.save(&[LOOSE_ITEM]).saved.len(), 1);
    assert_eq!(Fmg::from_bytes(&world.file(&project)).unwrap().text(100), Some("newer"));
    assert!(world.unsaved().is_empty());
    assert_eq!(world.save(&[LOOSE_ITEM]).saved.len(), 1);
}

#[test]
fn a_clean_loose_fmg_changed_during_publication_is_preserved() {
    let world = World::of(&fixture("ds2s"));
    world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
    let project = format!("project{LOOSE_ITEM}");
    let target = world.folder.join(&project);
    hook(&world, move |_| Ok(fs::write(&target, b"outside")?));
    let report = world.save(&[LOOSE_ITEM]);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert_eq!(world.file(&project), b"outside");
    assert!(world.unsaved().is_empty());
}

#[test]
fn loose_fmg_recovery_only_writes_local_edits_to_a_vacant_target() {
    let world = World::of(&fixture("ds2s"));
    world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
    let project = format!("project{LOOSE_ITEM}");
    fs::write(world.folder.join(&project), b"external").unwrap();
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    files.redirect_writes(&world.folder.join("recovery")).unwrap();
    let target = world.folder.join(format!("recovery{LOOSE_ITEM}"));
    assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
    assert!(!target.exists());
    set(&world, LOOSE_ITEM, -1, 0, "local");
    assert_eq!(TextEditor.save(&world.cx(), SaveScope::All).unwrap().saved.len(), 1);
    let recovered = fs::read(&target).unwrap();
    assert_eq!(Fmg::from_bytes(&recovered).unwrap().text(100), Some("local"));
    set(&world, LOOSE_ITEM, -1, 0, "later");
    assert_eq!(world.save(&[LOOSE_ITEM]).failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), recovered);
    assert_eq!(world.file(&project), b"external");
    assert_eq!(world.unsaved(), [format!("{LOOSE_ITEM}|-1")]);
}

/// `FMG.Write` sorts the list that the C# editor shows, so that a save moves the entries there. Here only the file is sorted.
#[test]
fn a_save_leaves_the_order_of_the_list() {
    let world = World::edited();
    let project_file = world.folder.join(format!("project{ITEM}"));
    // Nothing is unsaved, so nothing is written, unless the user wants it
    assert!(world.save(&[ITEM]).saved.is_empty() && !project_file.exists());
    world.set(|all| all.TextEditor_Allow_Unmodified_Save = true);
    assert!(TextEditor.save(&world.cx(), SaveScope::All).unwrap().saved.is_empty());
    let read = || world.read(|project, _| (state(project, ITEM), uids(project, ITEM)));
    let before = read();
    assert_eq!(world.save(&[ITEM]).saved.len(), 1);
    assert_eq!(read(), before);
    assert!(world.unsaved().is_empty());

    let ids = |fmg: &Fmg| fmg.entries.iter().map(|entry| entry.id).collect::<Vec<_>>();
    let written = binder(&fs::read(&project_file).unwrap());
    let npc = written.files.iter().find(|file| file.id == 18).unwrap();
    assert_eq!(ids(&Fmg::from_bytes(&npc.bytes).unwrap()), [1, 100, 104, 105, 105, 300, 301, 9999]);
    load(&world.cx()).unwrap();
    world.read(|_, banks| {
        let npc = doc(banks, ITEM, 18);
        assert_eq!(banks.doc(npc).unwrap().entries()[0].id, 1);
        // The project has its own file now, in which only the order is another
        assert_eq!(banks.fmg_status(npc), VanillaStatus::Unchanged);
    });
}

// Comparing

#[test]
fn a_comparison_is_always_current() {
    let world = World::edited();
    let compare = || {
        world.read(|_, banks| {
            let fmg = doc(banks, ITEM, 10);
            let diff = banks.diff(fmg).unwrap();
            let of = |uids: &std::collections::HashSet<u32>| {
                let mut ids: Vec<_> = uids
                    .iter()
                    .map(|entry| {
                        let (doc, index) = banks.find(*entry).unwrap();
                        doc.entries()[index].id
                    })
                    .collect();
                ids.sort_unstable();
                ids
            };
            let deleted = diff.deleted.iter().map(|entry| {
                let (doc, index) = banks.find(*entry).unwrap();
                doc.entries()[index].id
            });
            (banks.fmg_status(fmg), of(&diff.added), of(&diff.modified), deleted.collect::<Vec<_>>())
        })
    };
    let same = (VanillaStatus::Unchanged, vec![], vec![], vec![]);
    assert_eq!(compare(), same);
    set(&world, ITEM, 10, 0, "changed");
    assert_eq!(compare(), (VanillaStatus::Modified, vec![], vec![100], vec![]));
    world.edit(|project| {
        let banks = project.parts.get::<TextBanks>()?;
        let entry = uid(banks, doc(banks, ITEM, 10), 1);
        let action = SetIds::new(project, vec![(entry, 103)])?.unwrap();
        project.execute(HISTORY, Box::new(action))
    });
    assert_eq!(compare(), (VanillaStatus::Modified, vec![103], vec![100], vec![101]));
    world.edit(|project| {
        project.undo(HISTORY)?;
        project.undo(HISTORY)
    });
    assert_eq!(compare(), same);
    // Empty isn't the same as none
    set(&world, ITEM, 10, 1, "");
    assert_eq!(compare(), (VanillaStatus::Modified, vec![], vec![101], vec![]));
    TextBanks::refresh_diffs(&world.cx(), None).unwrap();
    assert_eq!(compare().2, [101]);
}

/// An FMG with two entries for an ID of which one goes, or that gets a third, isn't as in the game.
#[test]
fn repeated_ids_count() {
    let world = World::edited();
    type Make<'a> = &'a dyn Fn(&Project, Vec<u32>) -> Box<dyn Action>;
    let change = |make: Make<'_>| {
        world.edit(|project| {
            let banks = project.parts.get::<TextBanks>()?;
            let npc = banks.doc(doc(banks, ITEM, 18)).unwrap();
            assert_eq!(banks.fmg_status(npc.id), VanillaStatus::Unchanged);
            let same: Vec<_> = npc.with_id(105).map(|index| npc.uids()[index]).collect();
            assert_eq!(same.len(), 2);
            let (npc, action) = (npc.id, make(project, same));
            project.execute(HISTORY, action)?;
            assert_eq!(project.parts.get::<TextBanks>()?.fmg_status(npc), VanillaStatus::Modified);
            Ok(())
        });
        let all = world.call("text/containers", json!(null)).unwrap();
        assert_eq!(all["containers"][0]["vanilla"], "Modified");
        world.edit(|project| project.undo(HISTORY));
    };
    for which in 0..2 {
        change(&|project, same| Box::new(DeleteEntries::new(project, vec![same[which]]).unwrap().unwrap()));
    }
    // With the text of the last one, so that only their number is another
    change(&|project, same| Box::new(AddEntries::copies(project, &[(same[1], 105)]).unwrap().unwrap()));
    // One of 105 for one of 104: as many as before
    change(&|project, same| Box::new(SetIds::new(project, vec![(same[1], 104)]).unwrap().unwrap()));
    world.read(|_, banks| assert!(banks.diff(doc(banks, ITEM, 18)).unwrap().is_empty()));
}

#[test]
fn the_same_entry_elsewhere() {
    let world = World::of(&fixture("er"));
    let entry = world.read(|_, banks| uid(banks, doc(banks, ITEM, 10), 0));
    let from = |from: Reference| {
        world.read(|_, banks| reference_of(banks, entry, from).map(|found| found.text().map(ToOwned::to_owned)))
    };
    let arabic = Reference::Language(TextContainerCategory::Arabic);
    assert_eq!(from(Reference::Vanilla), Some(Some("engus 10 100 ".to_owned())));
    assert_eq!(from(arabic), None, "not read yet");
    let container = world.read(|_, banks| reference_container(banks, container_at(banks, ITEM), arabic).unwrap().id);
    assert_eq!(container, world.container("/msg/araae/item_dlc02.msgbnd.dcx"));
    read_containers(&world.cx(), &[container]).unwrap();
    assert_eq!(from(arabic), Some(Some("araae 10 100 ".to_owned())));
    assert_eq!(from(Reference::Language(TextContainerCategory::English)), None, "itself");
    assert_eq!(from(Reference::Language(TextContainerCategory::French)), None);
}

/// What other editors ask, with an answer that follows every edit and setting.
#[test]
fn lookups_follow_the_texts() {
    let world = World::of(&fixture("er"));
    let text = |role: &str, id: i32| {
        world.read(|project, _| project.shared.service::<dyn TextLookup>().unwrap().text(project, role, id))
    };
    let title = "Title_Goods";
    assert_eq!(text(title, 100).as_deref(), Some("engus 10 100  by the project"));
    assert_eq!(text(title, -100), text(title, 100));
    assert_eq!((text(title, 101), text(title, 102), text(title, i32::MIN)), (None, None, None));
    // An entry without a text is one that is found
    world.read(|project, _| assert_eq!(find_text(project, title, 101, 0).unwrap().text(), None));
    set(&world, ITEM, 10, 0, "changed");
    assert_eq!(text(title, 100).as_deref(), Some("changed"));
    world.edit(|project| project.undo(HISTORY));
    assert_eq!(text(title, 100).as_deref(), Some("engus 10 100  by the project"));
    // Only the container that the game doesn't read has it, until there is one in the other
    assert_eq!(text(title, 140).as_deref(), Some("goods 140 "));
    world.edit(|project| {
        let fmg = doc(project.parts.get::<TextBanks>()?, ITEM, 10);
        let new = NewEntry { fmg, id: 140, text: Some("new".to_owned()) };
        let action = AddEntries::new(project, vec![new])?.unwrap();
        project.execute(HISTORY, Box::new(action))
    });
    assert_eq!(text(title, 140).as_deref(), Some("new"));

    world.set(|all| all.TextEditor_Primary_Language_ER = "Arabic".to_owned());
    assert_eq!(text(title, 100), None, "not read yet");
    world.read_all();
    assert_eq!(text(title, 100).as_deref(), Some("araae 10 100 "));
    // More roles than there are
    for number in 0..2500 {
        assert_eq!(text(&format!("made up {number}"), 100), None);
    }
    world.edit(unload);
    let service = world.host.shared.service::<dyn TextLookup>().unwrap();
    let text = world.host.read_project(world.id, |project| Ok(service.text(project, title, 100)));
    assert_eq!(text, Ok(None));
}

/// Another language is chosen while the project is open. Then the same is found as when it is opened with that one.
#[test]
fn another_primary_language() {
    let world = World::of(&fixture("er_french"));
    preload(&world.cx()).unwrap();
    let find = || {
        world.read(|project, _| {
            find_text(project, "Title_Goods", 140, 0).map(|found| found.container.file.path.as_str().to_owned())
        })
    };
    assert_eq!(find(), None);
    world.set(|all| all.TextEditor_Primary_Category = TextContainerCategory::English);
    // Only a container that isn't used has it
    assert_eq!(find(), None);
    preload(&world.cx()).unwrap();
    assert_eq!(find().as_deref(), Some("/msg/engus/item_dlc01.msgbnd.dcx"));
}

/// The entries to choose from for a role are those that a lookup finds.
#[test]
fn all_texts_of_a_role() {
    let world = World::of(&fixture("er"));
    world.read(|project, banks| {
        for role in ["Title_Goods", "Title_Weapons", "Summary_Goods", "", "Nothing"] {
            let texts = texts_of_role(project, role);
            assert!(texts.is_sorted_by(|a, b| a.id() < b.id()));
            for found in &texts {
                assert_eq!(find_text(project, role, found.id(), 0).unwrap().entry(), found.entry(), "{role}");
            }
            let fmgs = fmgs_of_role(project, role);
            let all: BTreeSet<_> = fmgs.iter().flat_map(|fmg| fmg.entries()).map(|entry| entry.id).collect();
            assert_eq!(texts.iter().map(FoundText::id).collect::<BTreeSet<_>>(), all, "{role}");
            assert_eq!(fmgs.is_empty(), role == "Nothing");
        }
        // The unused container is last
        let names = fmgs_of_role(project, "Title_Goods").into_iter().map(|fmg| banks.container_of(fmg.id).unwrap());
        assert_eq!(
            names.map(|one| &*one.file.name).collect::<Vec<_>>(),
            ["item_dlc02", "item_dlc02", "item_dlc02", "item_dlc01"]
        );
    });
    world.edit(unload);
    let count = world.host.read_project(world.id, |project| {
        Ok((fmgs_of_role(project, "Title_Goods").len(), texts_of_role(project, "Title_Goods").len()))
    });
    assert_eq!(count, Ok((0, 0)));
}

// Commands

/// The list of files, one of them, its entries and one entry, as a page asks for them.
#[test]
fn queries() {
    let world = World::of(&fixture("er"));
    let all = world.call("text/containers", json!(null)).unwrap();
    assert_eq!(all["primaryLanguage"], "English");
    let containers = all["containers"].as_array().unwrap();
    let one = |path: &str| containers.iter().find(|one| one["path"] == path).unwrap();
    let info = one(ITEM);
    assert_eq!(
        info,
        &json!({
            "container": info["container"], "path": ITEM, "name": "item_dlc02", "displayName": "Item", "language": "English",
            "languageName": "English", "folder": null, "unused": false, "read": true, "problem": null, "fmgCount": 10,
            "unsaved": false, "vanilla": "Modified",
        })
    );
    let old = one("/msg/engus/item_dlc01.msgbnd.dcx");
    assert_eq!((&old["unused"], &old["vanilla"]), (&json!(true), &json!("Unchanged")));
    let arabic = one("/msg/araae/item_dlc02.msgbnd.dcx");
    assert_eq!(
        (&arabic["read"], &arabic["fmgCount"], &arabic["language"]),
        (&json!(false), &json!(0), &json!("Arabic"))
    );
    let unread = world.call("text/container", json!({ "container": arabic["container"] })).unwrap();
    assert_eq!((&unread["docs"], &unread["fmgs"]), (&json!(null), &json!([])));

    let container = world.call("text/container", json!({ "container": info["container"] })).unwrap();
    let fmgs = container["fmgs"].as_array().unwrap();
    assert_eq!(container["docs"], fmgs.iter().map(|fmg| fmg["fmg"].clone()).collect::<serde_json::Value>());
    let fmg = &fmgs[0]["fmg"];
    assert_eq!(
        fmgs[0],
        json!({
            "fmg": fmg, "id": 10, "name": "Fmg_10.fmg", "displayName": "Goods", "internalName": "Title_Goods",
            "group": "Title", "part": "Base", "grouped": true, "entryCount": 7, "unsaved": false, "vanilla": "Modified",
        })
    );
    // One that the game's own files don't have, and that nobody has a name for
    let unknown = fmgs.last().unwrap();
    assert_eq!((&unknown["id"], &unknown["displayName"]), (&json!(9500), &json!(null)));
    assert_eq!((&unknown["group"], &unknown["vanilla"]), (&json!("Unknown"), &json!("Added")));

    let window = |first: u64, count: u64| {
        let answer = world.call("text/entries", json!({ "fmg": fmg, "first": first, "count": count })).unwrap();
        assert_eq!((&answer["total"], &answer["docs"]), (&json!(7), &json!([fmg])));
        answer["entries"].as_array().unwrap().clone()
    };
    let entries = window(0, u64::from(u32::MAX));
    let short: Vec<_> = entries.iter().map(|one| json!([one["id"], one["text"], one["vanilla"]])).collect();
    assert_eq!(short[0], json!([100, "engus 10 100  by the project", "Modified"]));
    assert_eq!(short[1], json!([101, null, "Unchanged"]));
    assert_eq!(short[4], json!([200, "engus 10 200 ", "Added"]));
    assert_eq!(window(5, 1), entries[5..6]);
    assert_eq!(window(6, 100), entries[6..]);
    assert!(window(100, 1).is_empty());
    let deleted = world.call("text/deleted", json!({ "fmg": fmg })).unwrap();
    assert_eq!(deleted["entries"], json!([{ "id": 205, "text": "engus 10 205 " }]));

    let entry = world.call("text/entry", json!({ "entry": entries[0]["entry"] })).unwrap();
    assert_eq!((&entry["entry"], &entry["fmg"]), (&entries[0], fmg));
    assert_eq!((&entry["container"], &entry["vanillaText"]), (&info["container"], &json!("engus 10 100 ")));
    let group: Vec<_> = entry["group"].as_array().unwrap().iter().map(|slot| slot["label"].clone()).collect();
    assert_eq!(group, ["Title", "Summary", "Description"]);
    assert_eq!(entry["group"][0]["entry"], entries[0]);
    assert_eq!(entry["group"][1]["entry"]["id"], 100);

    let found = world.call("text/find", json!({ "role": "Title_Goods", "id": -100 })).unwrap();
    assert_eq!((&found["entry"], &found["path"], &found["id"]), (&entries[0]["entry"], &json!(ITEM), &json!(100)));
    assert_eq!(world.call("text/find", json!({ "role": "Title_Goods", "id": 1 })), Ok(json!(null)));

    // Without the comparison nobody is told of one
    world.host.shared.update::<Settings, _>(|all| all.text_editor.TextEditor_Include_Vanilla_Cache = false);
    assert_eq!(window(0, 1)[0]["vanilla"], "None");
    assert_eq!(world.call("text/deleted", json!({ "fmg": fmg })).unwrap()["entries"], json!([]));
    let entry = world.call("text/entry", json!({ "entry": entries[0]["entry"] })).unwrap();
    assert_eq!((&entry["entry"]["vanilla"], &entry["vanillaText"]), (&json!("None"), &json!(null)));
    let container = world.call("text/container", json!({ "container": info["container"] })).unwrap();
    assert_eq!((&container["info"]["vanilla"], &container["fmgs"][0]["vanilla"]), (&json!("None"), &json!("None")));

    let all = world.call("text/containers", json!(null)).unwrap();
    assert!(all["containers"].as_array().unwrap().iter().all(|one| one["vanilla"] == "None"), "{all}");

    for (name, args) in [
        ("text/container", json!({ "container": 0 })),
        ("text/entries", json!({ "fmg": 0, "first": 0, "count": 1 })),
        ("text/entry", json!({ "entry": u32::MAX })),
    ] {
        assert_eq!(world.call(name, args).unwrap_err().code, ErrorCode::NotFound, "{name}");
    }
}

/// Dark Souls II has files with one FMG each, whose names are in the descriptors.
#[test]
fn files_of_dark_souls_2() {
    let world = World::of(&fixture("ds2s"));
    let all = world.call("text/containers", json!(null)).unwrap();
    let containers = all["containers"].as_array().unwrap();
    let path = "/menu/text/english/itemname.fmg";
    let info = containers.iter().find(|one| one["path"] == path).unwrap();
    assert_eq!((&info["folder"], &info["fmgCount"]), (&json!("Common"), &json!(1)));
    assert_ne!(info["displayName"], "itemname", "C# says \"Unknown\"");
    let container = world.call("text/container", json!({ "container": info["container"] })).unwrap();
    let fmg = &container["fmgs"][0];
    assert_eq!((&fmg["internalName"], &fmg["displayName"]), (&json!("itemname"), &info["displayName"]));
    assert_eq!(world.call("text/find", json!({ "role": "itemname", "id": 100 })).unwrap()["path"], path);
    let folders: BTreeSet<_> = containers.iter().map(|one| one["folder"].to_string()).collect();
    assert_eq!(folders.into_iter().collect::<Vec<_>>(), ["\"BloodMessage\"", "\"Common\"", "\"Talk\""]);

    // Many files have the same name in two folders
    let (assets, _) = TextAssets::load(&sb_settings::Assets::path("FMG"), ProjectType::DS2S, &english());
    let name = |folder, file| assets.file_descriptor(folder, file).and_then(|fmg| fmg.display_name.as_deref());
    assert_eq!(name(TextFolder::BloodMessage, "m10_15_00_00"), Some("Aldia's Kee"));
    assert_eq!(name(TextFolder::Talk, "m10_15_00_00"), Some("Aldia's Keep"));
    assert_eq!(name(TextFolder::Common, "m10_15_00_00"), None);
    for fmg in &assets.descriptors.list {
        let folders = [TextFolder::Common, TextFolder::BloodMessage, TextFolder::Talk];
        let found = folders.map(|folder| assets.file_descriptor(folder, fmg.container.as_deref().unwrap()));
        assert!(found.contains(&Some(fmg)), "{fmg:?}");
    }
}

/// The preferences call the language of the folder `portuguese` otherwise than its containers do.
#[test]
fn portuguese_in_dark_souls_2() {
    let files = fixture::<Case>("ds2s").files();
    let english = files["game/menu/text/english/itemname.fmg"].clone();
    let files = ["english", "portuguese"].map(|name| (format!("game/menu/text/{name}/itemname.fmg"), english.clone()));
    let set = |all: &mut TextEditorSettings| all.TextEditor_Primary_Language_DS2S = "Portuguese".to_owned();
    let world = World::new(ProjectType::DS2S, &BTreeMap::from(files), set);
    load(&world.cx()).unwrap();
    let found = world.call("text/find", json!({ "role": "itemname", "id": 100 })).unwrap();
    assert_eq!(found["path"], "/menu/text/portuguese/itemname.fmg");
}

#[test]
fn edits() {
    let world = World::edited();
    let start = fixture::<Actions>("actions").start;
    let read = || world.read(|project, _| state(project, ITEM));
    let entry = |fmg, index| world.read(|_, banks| uid(banks, doc(banks, ITEM, fmg), index));
    let steps = || world.read(|project, _| project.steps(HISTORY).undo.len());
    let undo = |changes: serde_json::Value| {
        assert!(changes["docs"].is_array(), "{changes}");
        assert_eq!(steps(), 1);
        let undone = world.call("edit/undo", json!({ "editor": "text", "view": 3 })).unwrap();
        assert_eq!(undone["reveal"]["view"], 3);
        assert_eq!(read(), start);
    };
    let ids = |fmg: i32| {
        let state = read();
        state.iter().find(|one| one.0 == fmg).unwrap().1.iter().map(|(id, _)| *id).collect::<Vec<_>>()
    };

    // Several texts are one step, and none is none
    let (first, second) = (entry(10, 0), entry(20, 0));
    let changes = json!([{ "entry": first, "text": "a" }, { "entry": second, "text": null }]);
    let changed = world.call("text/entry/set-text", json!({ "view": 3, "changes": changes })).unwrap();
    assert_eq!(changed["ids"], json!({ "These": [first, second] }));
    let again = world.call("text/entry/set-text", json!({ "view": 3, "changes": changes }));
    assert_eq!(again, Ok(json!(null)));
    undo(changed);

    // 102 has a summary and a description, and all of them move, as the user has it or as asked
    let args =
        |id: i32, grouped: Option<bool>| json!({ "view": 3, "entry": entry(10, 2), "id": id, "grouped": grouped });
    for (grouped, others) in [(None, true), (Some(false), false), (Some(true), true)] {
        let changed = world.call("text/entry/set-id", args(500, grouped)).unwrap();
        for (fmg, is_moved) in [(10, true), (20, others), (24, others)] {
            assert_eq!(ids(fmg).last() == Some(&500), is_moved, "{fmg} {grouped:?}");
        }
        undo(changed);
    }
    // 103 is free in the FMG of the names only
    let error = world.call("text/entry/set-id", args(103, None)).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    assert!(error.message.contains("103") && error.message.contains("GoodsInfo.fmg"), "{error:?}");
    undo(world.call("text/entry/set-id", args(103, Some(false))).unwrap());
    assert_eq!(world.call("text/entry/set-id", args(102, None)), Ok(json!(null)));

    let item = world.read(|_, banks| doc(banks, ITEM, 10));
    let add = |new: &[(i32, Option<&str>)]| {
        let new: Vec<_> = new.iter().map(|(id, text)| json!({ "fmg": item, "id": id, "text": text })).collect();
        world.call("text/entry/add", json!({ "view": 3, "entries": new }))
    };
    let added = add(&[(103, Some("b")), (99, None)]).unwrap();
    assert_eq!(ids(10)[..5], [99, 100, 101, 102, 103]);
    undo(added);
    for taken in [&[(100, None)][..], &[(1, None), (1, None)], &[(1, None), (400, None)]] {
        assert_eq!(add(taken).unwrap_err().code, ErrorCode::Refused);
    }

    let copy = |copies: &[(u32, Option<i32>)], grouped: bool| {
        let copies: Vec<_> = copies.iter().map(|(entry, id)| json!({ "entry": entry, "id": id })).collect();
        world.call("text/entry/duplicate", json!({ "view": 3, "entries": copies, "grouped": grouped }))
    };
    // 103 is taken in both of the others, and so are 104 and 105
    let copied = copy(&[(entry(10, 2), None), (first, Some(1000))], true).unwrap();
    assert_eq!((ids(10)[5], ids(20)[3], ids(24)[5]), (106, 106, 106));
    assert_eq!((ids(10).last(), ids(20).last(), ids(24).last()), (Some(&1000), Some(&1000), Some(&1000)));
    undo(copied);
    undo(copy(&[(entry(10, 2), None)], false).unwrap());
    assert_eq!(copy(&[(first, Some(1)), (first, Some(1))], false).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(copy(&[(first, Some(103))], true).unwrap_err().code, ErrorCode::Refused);

    let delete = |entries: &[u32]| world.call("text/entry/delete", json!({ "view": 3, "entries": entries }));
    let deleted = delete(&[first, second, entry(10, 1)]).unwrap();
    assert_eq!((ids(10)[0], ids(20)[0], ids(24)[0]), (102, 102, 102));
    undo(deleted);
    assert_eq!(delete(&[]), Ok(json!(null)));
    assert_eq!(delete(&[first, 0]).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(read(), start);

    // Whoever wants the same ID twice can have it
    world.set(|all| {
        all.TextEditor_Text_Entry_Allow_Duplicate_ID = true;
        all.TextEditor_Text_Entry_List_Ignore_ID_Check = true;
    });
    undo(world.call("text/entry/set-id", args(103, None)).unwrap());
    undo(add(&[(100, None), (100, None)]).unwrap());
    let copied = copy(&[(first, None)], true).unwrap();
    assert_eq!((ids(10)[..2].to_vec(), ids(20)[..2].to_vec()), (vec![100, 100], vec![100, 100]));
    undo(copied);
}

/// There is no next ID after the last one.
#[test]
fn a_copy_of_the_last_id() {
    let world = World::edited();
    world.edit(|project| {
        let fmg = doc(project.parts.get::<TextBanks>()?, ITEM, 18);
        let new = AddEntries::new(project, vec![NewEntry { fmg, id: i32::MAX, text: None }])?.unwrap();
        let entry = new.entries()[0];
        project.execute(HISTORY, Box::new(new))?;
        let error = duplicates(project, &[(entry, None)], None).unwrap_err();
        assert_eq!(error.code, ErrorCode::Refused);
        Ok(())
    });
}

/// Set `SMITHBOX_GAME_DATA` to a file with lines such as `ER=C:\Games\ELDEN RING\Game` (`game_data.txt`). The games
/// aren't changed: the project is in a folder of its own.
#[test]
#[ignore = "needs installed games"]
fn installed_games_survive_a_save() {
    for (game, path) in game_data::installed("text") {
        let name = game.folder();
        oodle::set_folder(Some(path.clone()));
        let folder = game_data::scratch("text", name);
        fs::create_dir_all(folder.join("project")).unwrap();
        let world = World::open(game, folder, &path, std::iter::empty(), |_| {});
        let start = Instant::now();
        load(&world.cx()).unwrap();
        let loading = start.elapsed();
        let start = Instant::now();
        world.read_all();
        let others = start.elapsed();
        type Texts = Vec<(String, i32, Vec<fmg::Entry>)>;
        let texts = |world: &World| -> Texts {
            world.read(|_, banks| {
                let of = |one: &FmgDoc| {
                    let path = banks.container_of(one.id).unwrap().file.path.as_str().to_owned();
                    let mut entries = one.entries().to_vec();
                    entries.sort_by_key(|entry| entry.id);
                    (path, one.fmg_id, entries)
                };
                banks.primary.docs().map(of).collect()
            })
        };
        let (all, unnamed) = world.read(|_, banks| {
            for container in banks.primary.containers() {
                if let Some(problem) = container.problem() {
                    println!("{name}: {}: {problem}", container.file.path.as_str());
                }
            }
            for doc in banks.primary.docs() {
                assert_eq!(banks.fmg_status(doc.id), VanillaStatus::Unchanged, "{name}: an empty project is the game");
            }
            let unnamed = banks.primary.docs().filter(|doc| matches!(doc.naming, Naming::NotInTable(..)));
            (banks.primary.containers().len(), unnamed.count())
        });
        let before = texts(&world);
        world.edit(|project| {
            let banks = project.parts.get::<TextBanks>()?;
            let entries = banks.primary.containers().iter().filter_map(|one| {
                let fmg = one.fmgs().iter().find(|fmg| !fmg.entries().is_empty())?;
                Some((fmg.uids()[0], Some("changed 名".to_owned())))
            });
            let entries = entries.collect();
            let action = SetTexts::new(project, entries)?.unwrap_or_else(|| panic!("{name}: no editable text entries"));
            project.execute(HISTORY, Box::new(action))
        });
        let edited = texts(&world);
        let start = Instant::now();
        let report = TextEditor.save(&world.cx(), SaveScope::All).unwrap();
        println!(
            "{name}: {all} containers, {} FMGs ({unnamed} without a name), {} texts, loaded in {loading:?}, the other \
             languages in {others:?}, {} saved in {:?}",
            before.len(),
            before.iter().map(|one| one.2.len()).sum::<usize>(),
            report.saved.len(),
            start.elapsed()
        );
        assert!(report.failed.is_empty(), "{name}: {report:?}");
        assert!(!report.saved.is_empty(), "{name}: no files saved");
        load(&world.cx()).unwrap();
        world.read_all();
        assert!(texts(&world) == edited && edited != before, "{name}: something else than what was edited is changed");
    }
    oodle::set_folder(None);
}

/// `cargo test --release -p ed-text --test text_core -- --ignored --nocapture speed`
#[test]
#[ignore = "a measurement"]
fn speed_with_a_language_like_that_of_elden_ring() {
    let mut total = 0;
    let mut container = |name: &str, ids: &[i32], count: i32, is_project: bool| {
        let mut file = binder(&from_base64(&fixture::<Actions>("actions").files[&format!("game{ITEM}")]));
        let template = file.files[0].clone();
        file.files.clear();
        for fmg_id in ids {
            let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
            for index in 0..count {
                let id = index * 10 + index % 3;
                let change = if is_project && index % 100 == 0 { "changed " } else { "" };
                let text = format!("{change}Text {id} of the FMG {fmg_id}, about as long as those of the game are");
                fmg.entries.push(fmg::Entry { id, text: (index % 11 != 0).then_some(text) });
            }
            total += fmg.entries.len();
            let bytes = fmg.to_bytes().unwrap();
            let name = Some(format!("N:\\GR\\data\\{name}{fmg_id}.fmg"));
            file.files.push(sb_containers::BinderFile { id: *fmg_id, name, bytes, ..template.clone() });
        }
        sb_containers::compress(&file.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap()
    };
    let ids = |kind: &str| -> Vec<i32> {
        let path = format!("/msg/engus/{kind}.msgbnd.dcx");
        (0..1000).filter(|id| matches!(Naming::of(ProjectType::ER, &path, *id), Naming::Named(..))).take(50).collect()
    };
    let mut files = BTreeMap::new();
    for (part, is_project) in [("game", false), ("project", true)] {
        for kind in ["item", "menu"] {
            let data = container(kind, &ids(kind), 600, is_project);
            files.insert(format!("{part}/msg/engus/{kind}_dlc02.msgbnd.dcx"), data);
        }
    }
    let world = World::new(ProjectType::ER, &files, |_| {});
    let time = |name: &str, run: &mut dyn FnMut()| {
        let start = Instant::now();
        run();
        println!("{name}: {:?}", start.elapsed());
    };
    println!("{} texts in the project and as many in the game", total / 2);
    for _ in 0..3 {
        time("load, with the comparison", &mut || load(&world.cx()).unwrap());
    }
    world.read(|project, banks| {
        time("first lookup of a role", &mut || assert!(find_text(project, "Title_Weapons", 0, 0).is_some()));
        for (name, from) in [("10000 lookups that hit", 0), ("10000 lookups that miss", 1_000_000)] {
            time(name, &mut || {
                for index in 0..10_000 {
                    let id = index % 600 * 10 + index % 600 % 3 + from;
                    assert_eq!(find_text(project, "Title_Weapons", id, 0).is_some(), from == 0);
                }
            });
        }
        time("a role that isn't there", &mut || assert!(find_text(project, "Nothing", 0, 0).is_none()));
        time("status of all FMGs, known", &mut || {
            banks.primary.docs().for_each(|doc| assert_eq!(banks.fmg_status(doc.id), VanillaStatus::Modified));
        });
        time("search in all texts", &mut || {
            let hits = Search::new("GAME 5", SearchMatch::All, true).run(banks.primary.docs());
            assert!(hits.is_empty());
        });
    });
    let path = "/msg/engus/item_dlc02.msgbnd.dcx";
    time("edit of one text", &mut || set(&world, path, ids("item")[0], 300, "changed"));
    let first = world.read(|_, banks| banks.primary.docs().next().unwrap().id);
    time("comparison after it", &mut || drop(world.read(|_, banks| banks.diff(first))));
    time("lookup after it", &mut || {
        world.read(|project, _| assert!(find_text(project, "Title_Goods", 0, 0).is_some()));
    });
    time("list of the files", &mut || drop(world.call("text/containers", json!(null)).unwrap()));
    let all = |banks: &TextBanks| banks.primary.docs().flat_map(|doc| doc.uids().to_vec()).collect::<Vec<_>>();
    let entries = world.read(|_, banks| all(banks));
    time("edit of all texts", &mut || {
        world.edit(|project| {
            let texts = entries.iter().map(|entry| (*entry, Some(String::new()))).collect();
            let action = SetTexts::new(project, texts)?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
    });
    time("deletion of all entries", &mut || {
        world.edit(|project| {
            let action = DeleteEntries::new(project, entries.clone())?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
    });
    time("undo of it", &mut || drop(world.edit(|project| project.undo(HISTORY))));
    time("save", &mut || drop(TextEditor.save(&world.cx(), SaveScope::All).unwrap()));
}
