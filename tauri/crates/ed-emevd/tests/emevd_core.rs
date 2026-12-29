//! `tests/fixtures/emevd_data` is made by `parity-app/Generators/ScriptEmevdData.cs`: small projects of every game with made-up
//! event files, and what C# finds, reads, compares and saves there, and what each of its edits does and selects.
//! What events mean is tested in `emevd_logic.rs`.

#[path = "../../sb-settings/tests/common/fixture_json.rs"]
mod fixture_json;
#[path = "../../sb-project/tests/common/game_data.rs"]
mod game_data;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_emevd::emevd_core::edits::{self, LinePlace, NewValue};
use ed_emevd::emevd_core::*;
use ed_project::metadata_ui::ProjectEditor;
use parking_lot::Mutex;
use sb_containers::{oodle, Bnd4, DcxType};
use sb_contract::services::open_maps::MapSnapshot;
use sb_contract::services::used_by::Subject;
use sb_contract::services::{OpenMaps, UsedBy};
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::*;
use sb_io::SoulsFile;
use sb_project::project_model::{FileData, ProjectModel};
use sb_project::vfs::{english, ProjectFiles, VfsPath};
use sb_scripts::emevd::{ArgRole, Emevd, Event, Game, Instruction, Parameter, RestBehaviorType};
use sb_settings::settings::json as files_json;
use sb_settings::{Localization, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

const VIEW: u32 = 3;
const HISTORY: HistoryId = HistoryId { editor: "emevd", view: VIEW };
/// Another view of the same project.
const OTHER: HistoryId = HistoryId { editor: "emevd", view: 9 };
const MAP: &str = "m10_00_00_00";
const COMMENTS: &str = "project/.smithbox/Project/EMEVD/Comments";

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/emevd_data").join(format!("{name}.json"));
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

fn hash(text: &str) -> String {
    let hash = text
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

fn game_named(name: &str) -> ProjectType {
    (-1..100).filter_map(ProjectType::from_number).find(|game| format!("{game:?}") == name).unwrap()
}

fn join<T: ToString>(items: impl IntoIterator<Item = T>, by: &str) -> String {
    items.into_iter().map(|item| item.to_string()).collect::<Vec<_>>().join(by)
}

/// An event as the generator writes it.
fn text_of(event: &Event) -> String {
    let mut text =
        format!("{};{};{}|", event.id, event.rest_behavior as u32, event.name.as_deref().unwrap_or_default());
    let line = |line: &Instruction| {
        let mut text = format!("{}.{}:", line.bank, line.id);
        line.arg_data.iter().for_each(|byte| write!(text, "{byte:02X}").unwrap());
        line.layer.iter().for_each(|layer| write!(text, "/{layer}").unwrap());
        text
    };
    let param = |one: &Parameter| {
        let Parameter { instruction_index, target_start_byte, source_start_byte, byte_count, unk_id } = one;
        format!("{instruction_index},{target_start_byte},{source_start_byte},{byte_count},{unk_id}")
    };
    text += &join(event.instructions.iter().map(line), " ");
    text + "|" + &join(event.parameters.iter().map(param), " ")
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// `files` begin with `game/` or `project/`.
    fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("emevd-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let data = folder.join("game");
        Self::open(folder, |folder| Self::model(game, folder, &data, Some(files.keys())))
    }

    fn open(folder: PathBuf, model: impl FnOnce(&Path) -> ProjectModel) -> Self {
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_emevd::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let model = model(&folder);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, folder }
    }

    /// The files of the game, or only `files`.
    fn model<'a>(
        game: ProjectType,
        folder: &Path,
        data: &Path,
        files: Option<impl Iterator<Item = &'a String>>,
    ) -> ProjectModel {
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: data.display().to_string(),
            enable_emevd_editor: true,
            ..Descriptor::default()
        };
        let (mut model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
        let Some(files) = files else { return model };
        // Without the hundreds of files that the game has: those of Demon's Souls have no events
        let nothing = Descriptor { project_type: ProjectType::DES, ..descriptor };
        model.locator = ProjectModel::open(&nothing, &Settings::default(), &english(), |_| Ok(())).unwrap().0.locator;
        let entry = |path: &str| {
            let name = path.rsplit('/').next().unwrap();
            let (name, extension) = name.strip_suffix(".dcx").unwrap_or(name).rsplit_once('.').unwrap();
            let path = VfsPath::new(path).unwrap();
            FileData { path, name: name.into(), extension: extension.into(), archive: "data0".into(), is_added: false }
        };
        let paths: BTreeSet<_> =
            files.map(|path| &path[path.find('/').unwrap()..]).filter(|path| !path.starts_with("/.")).collect();
        model.locator.add(paths.into_iter().map(|path| entry(path).into()).collect());
        model
    }

    fn of(case: &Case) -> Self {
        let world = Self::new(game_named(&case.game), &case.files());
        load(&world.cx()).unwrap();
        world
    }

    /// The project of Elden Ring, with everything read.
    fn edited() -> Self {
        let world = Self::of(&case("ER"));
        world.read_all();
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

    fn read<R>(&self, read: impl FnOnce(&Project, &EmevdData) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, EmevdData::of(project)?))).unwrap()
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update::<Settings, _>(change);
    }

    fn all(&self) -> Vec<u32> {
        self.read(|_, data| data.files().iter().map(|file| file.id).collect())
    }

    fn read_all(&self) {
        read_files(&self.cx(), &self.all()).unwrap();
    }

    fn file(&self, name: &str) -> u32 {
        self.read(|_, data| data.file_named(name).unwrap().id)
    }

    /// The id of an event by its place.
    fn event(&self, file: &str, index: usize) -> u32 {
        self.read(|_, data| data.file_named(file).unwrap().read().unwrap().events()[index].uid)
    }

    fn line(&self, file: &str, event: usize, line: usize) -> u32 {
        self.lines(file, event)[line]
    }

    fn lines(&self, file: &str, event: usize) -> Vec<u32> {
        self.read(|_, data| data.file_named(file).unwrap().read().unwrap().events()[event].lines().to_vec())
    }

    /// A command, as a page calls it.
    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let call = Call { name: name.to_owned(), project: Some(self.id), args };
        Ok(serde_json::from_str(&self.host.call(call)?.into_json()?).unwrap())
    }

    fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, args).unwrap()
    }

    fn undo(&self) -> Option<Changes> {
        self.edit(|project| project.undo(HISTORY))
    }

    fn redo(&self) -> Option<Changes> {
        self.edit(|project| project.redo(HISTORY))
    }

    fn save(&self, scope: SaveScope) -> SaveReport {
        EmevdEditor.save(&self.cx(), scope).unwrap()
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| EmevdEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    fn state(&self, file: &str) -> Vec<String> {
        self.read(|_, data| state(data, file))
    }

    fn path(&self, path: &str) -> PathBuf {
        self.folder.join(path)
    }

    fn bytes(&self, path: &str) -> Vec<u8> {
        fs::read(self.path(path)).unwrap()
    }

    fn put(&self, path: &str, data: &[u8]) {
        fs::create_dir_all(self.path(path).parent().unwrap()).unwrap();
        fs::write(self.path(path), data).unwrap();
    }

    /// All files of the game and the project, without the copies of old ones.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(folder: &Path, name: &str, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = format!("{name}/{}", path.file_name().unwrap().to_str().unwrap());
                match path.is_dir() {
                    true if name.ends_with(".backup") => {}
                    true => add(&path, &name, files),
                    false if name.ends_with(".prev") => {}
                    false => drop(files.insert(name, fs::read(&path).unwrap())),
                }
            }
        }
        let mut files = BTreeMap::new();
        for part in ["game", "project"] {
            add(&self.folder.join(part), part, &mut files);
        }
        files
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn state(data: &EmevdData, file: &str) -> Vec<String> {
    let content = data.file_named(file).unwrap().read().unwrap();
    content.events().iter().map(|event| text_of(event.event())).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    #[serde(default)]
    game: String,
    files: BTreeMap<String, String>,
    found: Vec<String>,
    problems: Vec<String>,
    loaded: Vec<FileOf>,
    starts: Vec<String>,
    edits: Vec<String>,
    kept: Vec<String>,
    edited: Vec<FileOf>,
    unsaved: Vec<String>,
    early: BTreeMap<String, String>,
    saved: BTreeMap<String, String>,
    after: Vec<String>,
    gone: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FileOf {
    path: String,
    status: String,
    in_project: bool,
    events: Option<Vec<String>>,
    comments: Option<Vec<String>>,
}

impl Case {
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        self.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect()
    }
}

fn case(name: &str) -> Case {
    Case { game: name.trim_end_matches("_own").to_owned(), ..fixture(name) }
}

const PROJECTS: [&str; 13] =
    ["DS1", "DS1R", "BB", "DS3", "SDT", "ER", "AC6", "NR", "DB_NT", "DS2", "DS2_own", "DS2S", "DS2S_own"];

/// Each in a thread, as opening a project takes a second in a test build.
fn side_by_side<T: Sync>(items: &[T], check: impl Fn(&T) + Sync) {
    std::thread::scope(|scope| {
        for item in items {
            scope.spawn(|| check(item));
        }
    });
}

/// Found, read, compared, edited and saved as in C#, for every game.
#[test]
fn projects_are_as_in_csharp() {
    side_by_side(&PROJECTS, |name| {
        let case = case(name);
        let world = World::of(&case);
        let shared = if case.game.starts_with("DS2") {
            ["SpEffectMustSub", "SpEffectMustSub"]
        } else {
            ["common_func", "common"]
        };
        world.read(|_, data| {
            let found = data.files().iter().map(|file| {
                format!("{} {} {} {}", path_of(file), file.name, cs(file.in_project()), cs(file.is_common()))
            });
            assert_eq!(found.collect::<Vec<_>>(), case.found, "{name}");
            // The shared ones are read at once
            for file in data.files() {
                assert_eq!(file.content().is_some(), shared.contains(&&*file.name), "{name} {}", file.name);
            }
        });
        world.read_all();
        world.read(|_, data| {
            let problem = |file: &EventFile| {
                let message = file.problem()?.message.replace(" /enc_regulation", " enc_regulation");
                Some(format!("{}: {message}", file.name))
            };
            assert_eq!(data.files().iter().filter_map(problem).collect::<Vec<_>>(), case.problems, "{name}");
            let starts = data.files().iter().filter(|file| file.content().is_some()).flat_map(|file| {
                [0, 1, 50, 700, 90005000, 90005001, 5].map(|id| {
                    let found = data.resolve(file, id).map(|(file, event)| {
                        let index = file.read().unwrap().events().iter().position(|one| one.uid == event.uid).unwrap();
                        format!("{} {index}", file.name)
                    });
                    format!("{} {id}: {}", file.name, found.as_deref().unwrap_or("-"))
                })
            });
            assert_eq!(starts.collect::<Vec<_>>(), case.starts, "{name}");
        });
        check_files(name, &world, &case.loaded);
        case.edits.iter().for_each(|edit| check_edit(name, &world, edit));

        for edit in &case.kept {
            do_edit(&world, &EditOf::new(edit)).unwrap();
        }
        check_files(name, &world, &case.edited);
        let mut unsaved = world.unsaved();
        unsaved.iter_mut().for_each(|path| *path = without_slash(path));
        assert_eq!(unsaved, case.unsaved, "{name}");
        let before = case.files();
        check_changed(&format!("{name} early"), &world, &before, &case.early);
        let report = world.save(SaveScope::All);
        assert!(report.failed.is_empty() && report.warnings.is_empty(), "{name}: {report:?}");
        assert_eq!(world.unsaved(), [""; 0], "{name}");
        check_changed(name, &world, &before, &case.saved);
        world.read(|project, data| {
            let files = project.parts.get::<ProjectFiles>().unwrap();
            let after = data.files().iter();
            let after =
                after.map(|file| format!("{} {:?} {}", file.name, known_status(files, file), cs(file.in_project())));
            assert_eq!(after.collect::<Vec<_>>(), case.after, "{name}");
        });

        // The last comment of a file goes, and its file with it
        let first = world.files();
        let mut last = EditOf::new(case.kept.last().unwrap());
        last.text = String::new();
        do_edit(&world, &last).unwrap();
        let now = world.files();
        assert_eq!(
            first.keys().filter(|path| !now.contains_key(*path)).collect::<Vec<_>>(),
            case.gone.iter().collect::<Vec<_>>()
        );
    });
}

fn cs(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// C# has no slash in front of the regulation.
fn without_slash(path: &str) -> String {
    path.strip_prefix('/').filter(|path| path.starts_with("enc_regulation")).unwrap_or(path).to_owned()
}

fn path_of(file: &EventFile) -> String {
    without_slash(file.path.as_str())
}

/// The files are compared in the background.
fn known_status(files: &ProjectFiles, file: &EventFile) -> VanillaStatus {
    let mut statuses = std::iter::repeat_with(|| {
        let status = file.status(files);
        if status == VanillaStatus::None {
            std::thread::sleep(Duration::from_millis(1));
        }
        status
    });
    statuses.by_ref().take(20_000).find(|status| *status != VanillaStatus::None).unwrap()
}

fn check_files(name: &str, world: &World, theirs: &[FileOf]) {
    world.read(|project, data| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        for (file, theirs) in data.files().iter().zip(theirs) {
            let content = file.content();
            let ours = FileOf {
                path: path_of(file),
                status: format!("{:?}", known_status(files, file)),
                in_project: file.in_project(),
                events: content.map(|content| {
                    let events = content.events().iter().zip(content.statuses());
                    events.map(|(event, status)| format!("{status:?} {}", text_of(event.event()))).collect()
                }),
                comments: content.map(|content| {
                    let comment = |place: String, uid| Some(format!("{place}: {}", content.comment(uid)?));
                    let events = content.events().iter().enumerate().flat_map(|(at, event)| {
                        let lines = event.lines().iter().enumerate();
                        let lines = lines.map(move |(line, uid)| (format!("{at}.{line}"), *uid));
                        std::iter::once((at.to_string(), event.uid)).chain(lines)
                    });
                    events.filter_map(|(place, uid)| comment(place, uid)).collect()
                }),
            };
            assert_eq!(&ours, theirs, "{name}");
            for (event, status) in content.iter().flat_map(|content| content.events().iter().zip(content.statuses())) {
                assert_eq!(content.unwrap().status(event), status);
            }
        }
        assert_eq!(data.files().len(), theirs.len(), "{name}");
    });
}

/// `changed` has the files that aren't as they were in `before`.
fn check_changed(name: &str, world: &World, before: &BTreeMap<String, Vec<u8>>, changed: &BTreeMap<String, String>) {
    let mut ours = world.files();
    ours.retain(|path, data| before.get(path) != Some(data));
    assert_eq!(ours.keys().collect::<Vec<_>>(), changed.keys().collect::<Vec<_>>(), "{name}");
    let plain = |data: Vec<u8>| match sb_containers::is_dcx(&data) {
        true => sb_containers::decompress(&data).unwrap(),
        false => (data, DcxType::None),
    };
    for (path, theirs) in changed {
        let mut expected = from_base64(theirs);
        if path.starts_with("project/.smithbox/Project/EMEVD/Comments/") && path.ends_with(".json") {
            expected = String::from_utf8(expected).unwrap().replace('\n', files_json::NEWLINE).into_bytes();
        }
        let (ours, theirs) = (plain(ours[path].clone()), plain(expected));
        let text = |data: &[u8]| String::from_utf8_lossy(data).into_owned();
        assert_eq!(ours.1, theirs.1, "{name} {path}");
        assert!(ours.0 == theirs.0, "{name} {path}\n{}\n{}", text(&ours.0), text(&theirs.0));
    }
}

/// An edit as the generator writes it.
#[derive(Debug)]
struct EditOf {
    kind: String,
    file: String,
    event: Option<usize>,
    lines: Vec<usize>,
    number: i64,
    text: String,
    flag: bool,
}

impl EditOf {
    fn new(text: &str) -> Self {
        let parts: Vec<_> = text.split('|').collect();
        let [kind, file, event, lines, number, text, flag] = parts[..] else { panic!("{text}") };
        Self {
            kind: kind.to_owned(),
            file: file.to_owned(),
            event: event.parse().ok(),
            lines: lines.split(',').filter_map(|line| line.parse().ok()).collect(),
            number: number.parse().unwrap(),
            text: text.to_owned(),
            flag: flag == "1",
        }
    }
}

fn from_hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
}

/// The command for an edit. The answer is null when there was nothing to do.
fn do_edit(world: &World, edit: &EditOf) -> Result<Value> {
    let event = edit.event.map(|event| world.event(&edit.file, event));
    let ids = edit.event.map(|event| world.lines(&edit.file, event)).unwrap_or_default();
    let lines: Vec<_> = edit.lines.iter().map(|line| ids[*line]).collect();
    let value = |value: Value| {
        let change = json!({ "line": lines[0], "offset": edit.number, "value": value });
        world.call("emevd/args/set", json!({ "view": VIEW, "changes": [change] }))
    };
    let of_lines = |name: &str| world.call(name, json!({ "view": VIEW, "lines": lines, "down": edit.kind == "Down" }));
    let of_event = |name: &str| world.call(name, json!({ "view": VIEW, "event": event }));
    match edit.kind.as_str() {
        "Args" => value(json!({ "Bytes": from_hex(&edit.text) })),
        "Value" => value(json!({ "Int": edit.text.parse::<i64>().unwrap() })),
        "Slot" => {
            let slot = match edit.text.as_str() {
                "none" => json!("None"),
                "new" => json!("New"),
                source => json!({ "At": source.parse::<i64>().unwrap() }),
            };
            let args = json!({ "view": VIEW, "line": lines[0], "offset": edit.number, "slot": slot });
            world.call("emevd/slot/set", args)
        }
        "Rest" => {
            let rest = ["Default", "Restart", "End", "Unknown3"][usize::try_from(edit.number).unwrap()];
            world.call("emevd/event/set-rest", json!({ "view": VIEW, "events": [event], "rest": rest }))
        }
        "Duplicate" => of_event("emevd/event/duplicate"),
        "Delete" => of_event("emevd/event/delete"),
        "Add" => {
            let file = world.file(&edit.file);
            let args = json!({ "view": VIEW, "file": file, "after": event, "id": edit.number, "rest": "Restart" });
            world.call("emevd/event/add", args)
        }
        "Id" => {
            let args = json!({ "view": VIEW, "event": event, "id": edit.number, "updateCalls": edit.flag });
            world.call("emevd/event/set-id", args)
        }
        "DeleteLines" => of_lines("emevd/lines/delete"),
        "DuplicateLines" => of_lines("emevd/lines/duplicate"),
        "Up" | "Down" => of_lines("emevd/lines/step"),
        "Comment" => {
            set_comment(&world.cx(), lines.first().copied().or(event).unwrap(), &edit.text)?;
            Ok(Value::Null)
        }
        other => panic!("{other}"),
    }
}

/// `[edit] => [events of the file]; [place]=[changed event] ...; [selected event]: [lines]`, or `-`, with ` ![message]`.
fn check_edit(name: &str, world: &World, line: &str) {
    let at = format!("{name} {line}");
    let (text, theirs) = line.split_once(" => ").unwrap();
    let edit = EditOf::new(text);
    let (theirs, message) = theirs.split_once(" !").map_or((theirs, None), |(theirs, message)| (theirs, Some(message)));
    let start = world.state(&edit.file);
    let words = world.host.shared.get::<Localization>();
    let calls = edit.event.filter(|_| edit.kind == "Delete").map(|event| {
        let event = world.event(&edit.file, event);
        world.read(|_, data| {
            let at = data.find(event).unwrap();
            let id = at.event.event().id;
            (id, edits::calls_to(data, at.content, id).len())
        })
    });

    let answer = do_edit(world, &edit);
    let now = world.state(&edit.file);
    if theirs == "-" {
        assert_eq!(now, start, "{at}");
        assert!(world.unsaved().is_empty(), "{at}");
        match (answer, message) {
            (Ok(answer), None) => assert!(answer.is_null(), "{at}"),
            (Err(error), Some(message)) => assert_eq!(error.message, message, "{at}"),
            // C# says nothing about a value that doesn't fit
            (Err(error), None) => assert!(edit.kind == "Value" && error.code == ErrorCode::Invalid, "{at}: {error}"),
            (Ok(_), Some(_)) => panic!("{at}"),
        }
        return;
    }
    let answer = answer.unwrap_or_else(|error| panic!("{at}: {error}"));
    let changed = now.iter().enumerate().filter(|(index, event)| start.get(*index) != Some(event));
    let changed = join(changed.map(|(index, event)| format!("{index}={}", hash(event))), " ");
    let mut parts = theirs.splitn(3, "; ");
    let mut next = || parts.next().unwrap_or_default().trim();
    assert_eq!((next(), next()), (&*now.len().to_string(), &*changed), "{at}\n{now:#?}");
    if let Some((id, calls)) = calls {
        let expected = (calls > 0).then(|| words.format("EMEVD_Event_Deleted_Called", &[&id, &calls]));
        assert_eq!(message, expected.as_deref(), "{at}");
    }
    // Values are changed where they are
    if !["Args", "Value", "Slot", "Rest", "Id"].contains(&&*edit.kind) {
        assert_eq!(selected(world, &answer["reveal"]), next(), "{at}");
    }

    let undone = world.undo().unwrap();
    assert_eq!(world.state(&edit.file), start, "{at}");
    assert!(world.unsaved().is_empty(), "{at}");
    assert_eq!(world.redo().unwrap().docs, undone.docs, "{at}");
    assert_eq!(world.state(&edit.file), now, "{at}");
    world.undo();
}

fn selected(world: &World, reveal: &Value) -> String {
    let Some(objects) = reveal["objects"].as_array() else { return String::new() };
    let mut places = objects.iter().map(|id| {
        let id = u32::try_from(id.as_u64().unwrap()).unwrap();
        world.read(|_, data| {
            let at = data.find(id).unwrap();
            (at.content.events().iter().position(|event| event.uid == at.event.uid).unwrap(), at.line)
        })
    });
    let first = places.next().unwrap();
    let mut lines: Vec<_> =
        std::iter::once(first).chain(places).filter_map(|(event, line)| (event == first.0).then_some(line)?).collect();
    lines.sort_unstable();
    format!("{}: {}", first.0, join(lines, ",")).trim().to_owned()
}

#[test]
fn templates_are_as_in_csharp() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Theirs {
        shipped: Vec<Shipped>,
        files: BTreeMap<String, String>,
        own: Vec<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Shipped {
        game: String,
        templates: Vec<String>,
    }
    let theirs: Theirs = fixture("templates");
    let folder = "project/.smithbox/Project/EMEVD/Templates/ER";
    let files = theirs.files.iter().map(|(name, text)| (format!("{folder}/{name}"), text.clone().into_bytes()));
    let world = World::new(ProjectType::ER, &files.collect());
    let (files, text) = world
        .host
        .read_project(world.id, |project| Ok((project.parts.get::<ProjectFiles>()?.clone(), english())))
        .unwrap();
    let write = |template: &EmevdTemplate| {
        fixture_json::with_lf(&files_json::to_string(template, files_json::Encoder::Default).unwrap())
    };
    for game in &theirs.shipped {
        let ours = load_templates(&files, &game.game, &text);
        assert_eq!(
            ours.shipped.iter().map(|one| hash(&write(one))).collect::<Vec<_>>(),
            game.templates,
            "{}",
            game.game
        );
        assert_eq!(ours.project.len(), if game.game == "ER" { 2 } else { 0 });
    }
    assert_eq!(theirs.shipped.len(), 11);

    let ours = load_templates(&files, "ER", &text).project;
    let ours: Vec<_> =
        ours.iter().map(|(path, template)| format!("{} {}", path.file_name(), write(template))).collect();
    let is_read = |line: &&String| !line.ends_with(" failed") && !line.ends_with(" null");
    assert_eq!(ours, theirs.own.iter().filter(is_read).cloned().collect::<Vec<_>>());

    // Saved, read again, and taken away
    let template = EmevdTemplate { name: Some(" a/b:c ".to_owned()), copies: 2, ..EmevdTemplate::default() };
    let path = save_template(&files, "ER", &template, &text).unwrap();
    assert_eq!(path.file_name(), "a_b_c.json");
    assert_eq!(path, template_path("ER", "a|b?c").unwrap());
    let all = load_templates(&files, "ER", &text).project;
    assert_eq!(all.iter().find(|(at, _)| *at == path).unwrap().1, template);
    assert!(archive_template(&files, &path, "a/b:c", &text).unwrap());
    assert!(!archive_template(&files, &path, "a/b:c", &text).unwrap());
    assert_eq!(load_templates(&files, "ER", &text).project.len(), 2);
    let nameless = EmevdTemplate { name: Some("  ".to_owned()), ..template };
    assert_eq!(save_template(&files, "ER", &nameless, &text).unwrap_err().code, ErrorCode::Invalid);
}

/// Every edit is undone and redone exactly, also the ids and what is selected.
#[test]
fn actions_can_be_undone() {
    type Make = Box<dyn Fn(&Project) -> Result<Option<EditEvents>>>;
    let world = World::edited();
    let (events, lines) = ([0, 1, 2].map(|event| world.event(MAP, event)), world.lines(MAP, 0));
    let file = world.file(MAP);
    let line = || Instruction { bank: 2000, id: 0, arg_data: vec![1; 12], layer: None };
    let make: Vec<Make> = vec![
        Box::new({
            let lines = lines.clone();
            move |project| {
                let changes: Vec<_> = lines.iter().map(|line| (*line, 0, NewValue::Bytes(vec![1, 2, 3]))).collect();
                edits::set_args(project, &changes, "Set".to_owned())
            }
        }),
        Box::new({
            let line = lines[1];
            move |project| edits::set_slot(project, line, 4, Some(8), "Slot".to_owned())
        }),
        Box::new({
            let lines = lines[1..3].to_vec();
            move |project| edits::move_lines(project, &lines, LinePlace::Top)
        }),
        Box::new({
            let lines = lines[1..3].to_vec();
            move |project| edits::wrap_lines(project, &lines, 1000, 3)
        }),
        Box::new({
            let lines = lines.clone();
            move |project| {
                let copied = edits::copy_lines(project, &lines[..2])?;
                edits::insert_lines(project, events[1], LinePlace::Top, copied, edits::paste_name(project))
            }
        }),
        // Everything at once: lines and events that are new, changed, moved and gone
        Box::new({
            let lines = lines.clone();
            move |project| {
                let mut step = EventEdit::new(project)?;
                step.set_args(lines[0], 0, &[9])?;
                step.set_id(events[1], 1234)?;
                step.set_rest_behavior(events[1], RestBehaviorType::End)?;
                let new = step.set_lines(
                    events[0],
                    vec![LineSource::New(line()), LineSource::Old(lines[2]), LineSource::Old(lines[0])],
                    Vec::new(),
                )?;
                assert_eq!(new[1..], [lines[2], lines[0]]);
                let mut event = Event::new(5, RestBehaviorType::Default);
                event.instructions = vec![line(), line()];
                let end = step.insert_event(file, 99, event.clone())?;
                step.remove_event(events[2])?;
                step.insert_event(file, 0, event)?;
                step.select(vec![end, new[0]], vec![lines[1]]);
                Ok(step.finish("All"))
            }
        }),
        Box::new(move |project| {
            let mut step = EventEdit::new(project)?;
            let new = Event::new(7, RestBehaviorType::Default);
            step.set_events(
                file,
                vec![EventSource::Old(events[2]), EventSource::New(new), EventSource::Old(events[0])],
            )?;
            Ok(step.finish("Events"))
        }),
    ];
    let snapshot = |project: &Project| {
        let data = EmevdData::of(project).unwrap();
        let ids = data.file(file).unwrap().read().unwrap().events().iter();
        (state(data, MAP), ids.map(|event| (event.uid, event.lines().to_vec())).collect::<Vec<_>>())
    };
    world.edit(|project| {
        for make in &make {
            let step = make(project)?.unwrap();
            let selected = step.selected().to_vec();
            let name = step.describe().name;
            // One that selects nothing shows what it changed only when it is undone or done again
            let step = if selected.is_empty() { step } else { step.shown_in(VIEW) };
            let reports = assert_undo(project, HISTORY, Box::new(step), snapshot);
            assert_eq!(reports.applied.reveal.map(|reveal| reveal.objects).unwrap_or_default(), selected);
            if name == "All" {
                assert_eq!(reports.undone.reveal.unwrap().objects, [lines[1]]);
            }
            project.undo(HISTORY)?;
            if selected.is_empty() {
                let step = make(project)?.unwrap().shown_in(VIEW);
                let touched = step.touched().to_vec();
                assert_eq!(project.execute(HISTORY, Box::new(step))?.reveal, None);
                for is_redo in [false, true] {
                    let changes = if is_redo { project.redo(HISTORY)? } else { project.undo(HISTORY)? }.unwrap();
                    let shown = changes.reveal.unwrap().objects;
                    assert!(
                        shown.len() == 1
                            && touched.contains(&shown[0])
                            && EmevdData::of(project)?.find(shown[0]).is_ok(),
                        "{shown:?} {touched:?}"
                    );
                }
                project.undo(HISTORY)?;
            }
        }
        Ok(())
    });
}

/// Each view has its own history, so an undo finds what another view made of the file.
#[test]
fn an_undo_never_fails_because_of_another_view() {
    let world = World::edited();
    let start = world.state(MAP);
    let (event, lines) = (world.event(MAP, 0), world.lines(MAP, 0));
    let set = |line: u32, byte: u8| {
        world.edit(|project| {
            let step = edits::set_args(project, &[(line, 0, NewValue::Bytes(vec![byte]))], String::new())?.unwrap();
            project.execute(HISTORY, Box::new(step))
        })
    };
    let other = |make: &dyn Fn(&Project) -> Result<Option<EditEvents>>| {
        world.edit(|project| {
            let step = make(project)?.unwrap();
            project.execute(OTHER, Box::new(step))
        })
    };

    // A line and an event that are gone are changed where they are kept
    set(lines[1], 77);
    other(&|project| edits::delete_lines(project, &lines[1..2]));
    assert!(world.undo().unwrap().reveal.is_none());
    assert_eq!(world.edit(|project| project.undo(OTHER)).unwrap().docs.len(), 1);
    assert_eq!(world.state(MAP), start);
    world.redo();
    other(&|project| edits::delete_event(project, event));
    world.undo();
    world.edit(|project| project.undo(OTHER));
    assert_eq!(world.state(MAP), start);

    // The order of the lines goes back to what it was before this view's step, with those of then
    world.edit(|project| {
        let step = edits::duplicate_lines(project, &lines[..1])?.unwrap();
        project.execute(HISTORY, Box::new(step))
    });
    other(&|project| edits::delete_lines(project, &lines[..1]));
    world.undo();
    assert_eq!(world.state(MAP), start);
    for _ in 0..3 {
        world.edit(|project| project.undo(OTHER));
        world.redo();
        world.edit(|project| project.redo(OTHER));
        world.undo();
    }
    // Nothing is there twice, and nothing is lost
    let ids = world.read(|_, data| {
        let content = data.file_named(MAP).unwrap().read().unwrap();
        content.events().iter().flat_map(|event| event.lines().iter().copied().chain([event.uid])).collect::<Vec<_>>()
    });
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
}

/// In C# they stay at the index of the line, so they belong to others after the next start.
#[test]
fn comments_stay_with_their_lines() {
    let world = World::edited();
    let lines = world.lines(MAP, 0);
    set_comment(&world.cx(), lines[1], "this one").unwrap();
    world.edit(|project| {
        let step = edits::move_lines(project, &lines[1..2], LinePlace::Top)?.unwrap();
        project.execute(HISTORY, Box::new(step))
    });
    world.save(SaveScope::All);
    load(&world.cx()).unwrap();
    world.read_all();
    let first = world.line(MAP, 0, 0);
    let comment = |id| world.read(|_, data| data.find(id).unwrap().content.comment(id).map(str::to_owned));
    assert_eq!(comment(first).as_deref(), Some("this one"));
    assert_eq!(comment(world.line(MAP, 0, 1)), None);

    // One on a line that was deleted comes back with it
    world.edit(|project| {
        let step = edits::delete_lines(project, &[first])?.unwrap();
        project.execute(HISTORY, Box::new(step))
    });
    assert_eq!(world.read(|_, data| data.find(first).map(drop)).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(set_comment(&world.cx(), first, "no").unwrap_err().code, ErrorCode::NotFound);
    world.save(SaveScope::All);
    let text = String::from_utf8(world.bytes(&format!("{COMMENTS}/{MAP}.json"))).unwrap();
    assert!(!text.contains("this one"));
    world.undo();
    assert_eq!(comment(first).as_deref(), Some("this one"));
    world.save(SaveScope::All);
    let text = String::from_utf8(world.bytes(&format!("{COMMENTS}/{MAP}.json"))).unwrap();
    assert!(text.contains("this one"));
}

#[test]
fn unreadable_comments_are_kept() {
    let world = World::edited();
    let old = world.bytes(&format!("{COMMENTS}/common.json"));
    set_comment(&world.cx(), world.event("common", 0), "new").unwrap();
    assert_eq!(world.bytes(&format!("{COMMENTS}/common.json.bak")), old);
    let text = String::from_utf8(world.bytes(&format!("{COMMENTS}/common.json"))).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), json!({ "0": { "event": "new" } }));

    // A folder in the way: the comment waits for the next save, which says so
    let path = format!("{COMMENTS}/M11_00_00_00.json");
    fs::create_dir_all(world.path(&path)).unwrap();
    let event = world.event("M11_00_00_00", 0);
    let error = set_comment(&world.cx(), event, "waits").unwrap_err();
    assert!(error.message.contains("M11_00_00_00.json"), "{error:?}");
    assert_eq!(world.save(SaveScope::All).failed.len(), 1);
    fs::remove_dir(world.path(&path)).unwrap();
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert!(String::from_utf8(world.bytes(&path)).unwrap().contains("waits"));
    assert!(world.save(SaveScope::All).saved.is_empty());
}

#[test]
fn files_are_read_once_and_again_after_a_failure() {
    let world = World::of(&case("ER"));
    let (all, broken) = (world.all(), world.file("m12_00_00_00"));
    let counts: Vec<_> = std::thread::scope(|scope| {
        let read = || read_files(&world.cx(), &all).unwrap();
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(read)).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    assert_eq!(counts.iter().sum::<usize>(), all.len() - 3, "{counts:?}");
    assert_eq!(world.read(|_, data| data.file(broken).unwrap().read().map(drop)).unwrap_err().code, ErrorCode::Invalid);
    let good = world.bytes("game/event/common_macro.emevd.dcx");
    world.put("project/event/m12_00_00_00.emevd.dcx", &good);
    assert!(read_file(&world.cx(), broken).unwrap() && !read_file(&world.cx(), broken).unwrap());
    world.read(|_, data| {
        let file = data.file(broken).unwrap();
        assert!(file.problem().is_none() && file.read().unwrap().events().len() == 1);
    });
    assert!(!read_file(&world.cx(), u32::MAX).unwrap());

    // Loaded again, nothing of before is there
    let event = world.event(MAP, 0);
    load(&world.cx()).unwrap();
    assert_eq!(world.read(|_, data| data.find(event).map(drop)).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_view_can_save_what_it_shows_without_changes() {
    let world = World::edited();
    let file = world.file("common");
    world.edit(|project| {
        project.parts.get_mut::<EmevdData>()?.show(VIEW, Some(file));
        Ok(())
    });
    let current = SaveScope::Current { view: VIEW };
    assert!(world.save(current).saved.is_empty());
    world.set(|all| all.emevd_editor.EmevdEditor_Allow_Unmodified_Save = true);
    assert!(world.save(SaveScope::All).saved.is_empty());
    assert_eq!(world.save(current).saved, ["/event/common.emevd.dcx"]);
    assert_eq!(world.save(SaveScope::Current { view: 8 }).saved, [""; 0]);
    assert!(world.read(|_, data| data.file(file).unwrap().in_project()));

    // Every other unsaved file goes with it, as in C#
    do_edit(&world, &EditOf::new("Rest|m20_00_00_00|1||2||0")).unwrap();
    assert_eq!(world.save(current).saved, ["/event/common.emevd.dcx", "/event/m20_00_00_00.emevd.dcx"]);
    world.edit(|project| {
        EmevdEditor.mark_unsaved(project);
        Ok(())
    });
    assert_eq!(world.unsaved().len(), world.all().len() - 1);
}

#[test]
fn a_regulation_with_existing_duplicates_keeps_the_original_first_member() {
    let world = World::of(&case("DS2"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    do_edit(&world, &EditOf::new(&format!("Rest|{MAP}|0||1||0"))).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!(report.saved.len(), 1, "{report:?}");
    let (mut saved, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    let selected = saved.files.iter().position(|file| file.name.as_deref() == Some("m10_00_00_00.emevd")).unwrap();
    let other = saved.files.iter().position(|file| file.name.as_deref() == Some("folder/M10_00_00_00.emevd")).unwrap();
    let untouched = saved.files[other].clone();
    assert_ne!(saved.files[selected].bytes, untouched.bytes);
    world.undo().unwrap();
    // Even a byte-identical sibling cannot take the place of the entry the editor opened.
    let original = world.bytes(path);
    saved.files[other].bytes = saved.files[selected].bytes.clone();
    saved.files.swap(other, selected);
    let changed = saved.to_bytes().unwrap();
    world.put(path, &changed);
    assert_eq!(world.save(SaveScope::All).failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.bytes(path), changed);
    world.put(path, &original);
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    let (restored, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    assert_eq!(restored.files[other], untouched);
}

#[test]
fn a_regulation_refuses_changed_or_ambiguous_scripts_and_keeps_new_members() {
    let world = World::of(&case("DS2S_own"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let (binder, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    let index = binder.files.iter().position(|file| file.name.as_deref() == Some("m10_00_00_00.emevd")).unwrap();
    for file in ["SpEffectRing", MAP] {
        do_edit(&world, &EditOf::new(&format!("Rest|{file}|0||1||0"))).unwrap();
        do_edit(&world, &EditOf::new(&format!("Rest|{file}|1||1||0"))).unwrap();
    }
    let refuse = |bytes: Vec<u8>| {
        world.put(path, &bytes);
        let report = world.save(SaveScope::All);
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert!(report.saved.is_empty());
        assert_eq!(world.unsaved().len(), 2);
        assert_eq!(world.bytes(path), bytes);
    };
    let mut changed = binder.clone();
    changed.files[index].bytes = b"competing edit".to_vec();
    refuse(changed.to_bytes().unwrap());

    let mut duplicate = binder.clone();
    let mut added = binder.files[index].clone();
    added.name = Some(format!(r"other\{MAP}.emevd"));
    added.id = 10001;
    duplicate.files.insert(0, added.clone());
    refuse(duplicate.to_bytes().unwrap());

    let mut current = binder;
    added.name = Some("new.emevd".to_owned());
    current.files.push(added.clone());
    world.put(path, &current.to_bytes().unwrap());
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert!(world.unsaved().is_empty());
    let (saved, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    assert_eq!(saved.files.last(), Some(&added));
    world.undo().unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert!(world.unsaved().is_empty());
}

#[test]
fn recovery_replaces_only_the_same_regulation_member_in_its_own_folder() {
    let world = World::of(&case("DS2S_own"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let (mut binder, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    let index = binder.files.iter().position(|file| file.name.as_deref() == Some("m10_00_00_00.emevd")).unwrap();
    do_edit(&world, &EditOf::new(&format!("Rest|{MAP}|0||1||0"))).unwrap();
    binder.files[index].bytes = b"changed script".to_vec();
    let sidecar = binder.files.iter().position(|file| file.name.as_deref() == Some("Other.param")).unwrap();
    binder.files[sidecar].bytes = b"external param".to_vec();
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = world.path("recovery");
    files.redirect_writes(&recovery).unwrap();
    let target = recovery.join("enc_regulation.bnd.dcx");
    let refuse = |archive: Bnd4| {
        let data = archive.to_bytes().unwrap();
        world.put(path, &data);
        let report = world.save(SaveScope::All);
        assert_eq!(report.failed.len(), 1, "{report:?}");
        assert!(!target.exists());
        assert_eq!(world.bytes(path), data);
    };
    let mut other = binder.clone();
    other.files[index].id += 1;
    refuse(other);
    let mut other = binder.clone();
    other.files[index].name = Some(format!("other/{MAP}.emevd"));
    refuse(other);
    let mut other = binder.clone();
    other.files.push(other.files[index].clone());
    refuse(other);
    let mut other = binder.clone();
    other.files.remove(index);
    refuse(other);
    let live = binder.to_bytes().unwrap();
    world.put(path, &live);
    let report = world.save(SaveScope::All);
    assert_eq!(report.saved.len(), 1, "{report:?}");
    let (saved, _) = sb_containers::read_file::<Bnd4>(&fs::read(target).unwrap()).unwrap();
    assert!(Emevd::from_bytes(&saved.files[index].bytes).is_ok());
    assert_eq!(saved.files[sidecar].bytes, b"external param");
    assert_eq!(world.bytes(path), live);
}

#[test]
fn a_regulation_keeps_a_racing_backup_of_the_encrypted_original() {
    let world = World::of(&case("DS2"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let backup = format!("{path}.bak");
    let target = world.path(&backup);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    do_edit(&world, &EditOf::new(&format!("Rest|{MAP}|0||1||0"))).unwrap();
    files.before_write(move |given| {
        if given.iter().any(|(path, _)| path.as_str().ends_with(".dcx.bak")) {
            fs::write(&target, b"another backup").unwrap();
        }
        Ok(())
    });
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.unsaved().len(), 1);
    assert_eq!(world.bytes(&backup), b"another backup");
    assert!(!world.path(path).exists());
    files.before_write(|_| Ok(()));
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!(world.bytes(&backup), b"another backup");
    assert!(sb_containers::read_file::<Bnd4>(&world.bytes(path)).is_ok());
}

#[test]
fn a_regulation_requires_the_encrypted_copy_until_the_save_is_committed() {
    let world = World::of(&case("DS2"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let copy = format!("{path}.bak");
    let backup = world.path(&copy);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    do_edit(&world, &EditOf::new(&format!("Rest|{MAP}|0||1||0"))).unwrap();
    files.before_write(move |given| {
        if given.iter().any(|(path, _)| path.as_str().ends_with(".bnd.dcx")) {
            fs::rename(&backup, backup.with_extension("moved")).unwrap();
        }
        Ok(())
    });
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.unsaved().len(), 1);
    assert!(!world.path(path).exists());
    files.before_write(|_| Ok(()));
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!(world.bytes(&copy), world.bytes("game/enc_regulation.bnd.dcx"));
    assert!(sb_containers::read_file::<Bnd4>(&world.bytes(path)).is_ok());
}

#[cfg(unix)]
#[test]
fn a_linked_regulation_backup_is_not_a_safe_copy_of_the_encrypted_original() {
    let world = World::of(&case("DS2"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let original = "game/enc_regulation.bnd.dcx";
    let copy = world.path(&format!("{path}.bak"));
    std::os::unix::fs::symlink(world.path(original), &copy).unwrap();
    do_edit(&world, &EditOf::new(&format!("Rest|{MAP}|0||1||0"))).unwrap();
    assert_eq!(world.save(SaveScope::All).failed.len(), 1);
    assert!(!world.path(path).exists());
    assert!(copy.is_symlink());
    fs::rename(&copy, world.path("linked-backup")).unwrap();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!(fs::read(&copy).unwrap(), world.bytes(original));
}

#[test]
fn a_regulation_changed_during_save_is_rechecked_on_retry() {
    let world = World::of(&case("DS2S_own"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let (mut binder, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    let other = binder.files.iter_mut().find(|file| file.name.as_deref() == Some("Other.param")).unwrap();
    other.bytes = b"a competing param edit".to_vec();
    let competing = binder.to_bytes().unwrap();
    do_edit(&world, &EditOf::new(&format!("Rest|{MAP}|0||1||0"))).unwrap();
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let (target, bytes) = (world.path(path), competing.clone());
    files.before_write(move |_| {
        fs::write(&target, &bytes).unwrap();
        Ok(())
    });
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert!(report.saved.is_empty());
    assert_eq!(world.unsaved().len(), 1);
    assert_eq!(world.bytes(path), competing);

    files.before_write(|_| Ok(()));
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    let (saved, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    let other = saved.files.iter().find(|file| file.name.as_deref() == Some("Other.param")).unwrap();
    assert_eq!(other.bytes, b"a competing param edit");
    assert!(world.unsaved().is_empty());
}

/// Another program changed the regulation in the meantime.
#[test]
fn a_regulation_keeps_what_others_saved() {
    let world = World::of(&case("DS2S_own"));
    world.read_all();
    let path = "project/enc_regulation.bnd.dcx";
    let (mut binder, _) = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap();
    binder.files.retain(|file| file.name.as_deref() != Some("SpEffectRing.emevd"));
    let other = binder.files.iter_mut().find(|file| file.name.as_deref() == Some("Other.param")).unwrap();
    other.bytes = b"by the Param Editor".to_vec();
    world.put(path, &binder.to_bytes().unwrap());

    for file in ["SpEffectRing", MAP] {
        do_edit(&world, &EditOf::new(&format!("Rest|{file}|0||1||0"))).unwrap();
        do_edit(&world, &EditOf::new(&format!("Rest|{file}|1||1||0"))).unwrap();
    }
    let report = world.save(SaveScope::All);
    assert_eq!((report.failed.len(), report.warnings.len()), (0, 1), "{report:?}");
    assert!(report.warnings[0].contains("SpEffectRing.emevd"));
    assert_eq!(world.unsaved(), ["/enc_regulation.bnd.dcx/SpEffectRing.emevd"]);
    let saved = sb_containers::read_file::<Bnd4>(&world.bytes(path)).unwrap().0;
    let entry = |name: &str| &saved.files.iter().find(|file| file.name.as_deref() == Some(name)).unwrap().bytes;
    assert_eq!(entry("Other.param"), b"by the Param Editor");
    let events = Emevd::from_bytes(entry("m10_00_00_00.emevd")).unwrap().events;
    assert_eq!(events.iter().map(text_of).collect::<Vec<_>>(), world.state(MAP));

    // Only that one is left: there is nothing to write, and it says why
    let report = world.save(SaveScope::All);
    assert_eq!((report.failed.len(), report.saved.len()), (1, 0), "{report:?}");

    // Back to what the game has
    let vanilla = world.read(|_, data| {
        let content = data.file_named("SpEffectMustSub").unwrap().read().unwrap();
        content.vanilla_of(&content.events()[0]).unwrap().rest_behavior
    });
    fs::write(world.path("game/enc_regulation.bnd.dcx"), b"x").unwrap();
    assert_eq!(vanilla, RestBehaviorType::Default);
    load(&world.cx()).unwrap();
    world.read_all();
    world.read(|project, data| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        for file in data.files() {
            assert_eq!(file.status(files), VanillaStatus::NoVanilla);
            assert!(file.read().unwrap().statuses().iter().all(|status| *status == VanillaStatus::NoVanilla));
        }
    });
}

#[test]
fn commands_refuse_what_makes_no_sense() {
    let world = World::edited();
    let start = world.files();
    let (a, b) = (world.lines(MAP, 0), world.lines(MAP, 1));
    let event = world.event(MAP, 0);
    let gone = 1_000_000_000;
    let place = json!("Top");
    let cases = [
        ("emevd/lines/delete", json!({ "view": VIEW, "lines": [a[0], b[0]] }), ErrorCode::Invalid),
        ("emevd/lines/delete", json!({ "view": VIEW, "lines": [] }), ErrorCode::Invalid),
        ("emevd/lines/delete", json!({ "view": VIEW, "lines": [event] }), ErrorCode::Invalid),
        ("emevd/lines/delete", json!({ "view": VIEW, "lines": [gone] }), ErrorCode::NotFound),
        ("emevd/lines/move", json!({ "view": VIEW, "lines": [a[0]], "place": { "After": a[1] } }), ErrorCode::Invalid),
        (
            "emevd/lines/move",
            json!({ "view": VIEW, "lines": [a[0]], "place": { "Row": { "kind": "Line", "line": b[0] } } }),
            ErrorCode::Invalid,
        ),
        (
            "emevd/lines/insert",
            json!({ "view": VIEW, "event": event, "place": place, "lines": { "Instruction": { "bank": 99, "id": 1 } } }),
            ErrorCode::NotFound,
        ),
        ("emevd/lines/wrap", json!({ "view": VIEW, "lines": [a[0]], "bank": 2000, "id": 0 }), ErrorCode::Refused),
        (
            "emevd/event/set-id",
            json!({ "view": VIEW, "event": event, "id": 50, "updateCalls": true }),
            ErrorCode::Invalid,
        ),
        (
            "emevd/event/set-id",
            json!({ "view": VIEW, "event": event, "id": -1, "updateCalls": true }),
            ErrorCode::Invalid,
        ),
        (
            "emevd/event/add",
            json!({ "view": VIEW, "file": world.file("m12_00_00_00"), "after": null, "id": 1, "rest": "End" }),
            ErrorCode::Invalid,
        ),
        (
            "emevd/event/add",
            json!({ "view": VIEW, "file": gone, "after": null, "id": 1, "rest": "End" }),
            ErrorCode::NotFound,
        ),
        ("emevd/slot/set", json!({ "view": VIEW, "line": a[0], "offset": 999, "slot": "New" }), ErrorCode::Invalid),
        ("emevd/event", json!({ "event": gone }), ErrorCode::NotFound),
        ("emevd/file", json!({ "file": gone }), ErrorCode::NotFound),
    ];
    for (name, args, code) in cases {
        let error = world.call(name, args.clone()).unwrap_err();
        assert_eq!(error.code, code, "{name} {args}: {error}");
    }
    let set = |offset: usize, value: Value| {
        world.call(
            "emevd/args/set",
            json!({ "view": VIEW, "changes": [{ "line": a[0], "offset": offset, "value": value }] }),
        )
    };
    assert_eq!(set(999, json!({ "Bytes": [1] })).unwrap(), Value::Null);
    assert_eq!(set(999, json!({ "Int": 1 })).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(world.files(), start);
    assert!(world.unsaved().is_empty());
}

#[test]
fn pages_see_files_events_and_instructions() {
    let world = World::of(&case("ER"));
    world.read(|project, data| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        data.files().iter().for_each(|file| assert_ne!(known_status(files, file), VanillaStatus::None));
    });
    let files = world.ok("emevd/files", json!(null));
    let of = |files: &Value, name: &str| {
        files["files"].as_array().unwrap().iter().find(|file| file["name"] == name).unwrap().clone()
    };
    let map = of(&files, MAP);
    assert_eq!((&map["read"], &map["eventCount"], &map["vanilla"]), (&json!(false), &Value::Null, &json!("Modified")));
    let unread = world.ok("emevd/file", json!({ "file": map["file"] }));
    assert_eq!((&unread["docs"], &unread["events"]), (&Value::Null, &json!([])));
    assert!(world.ok("emevd/read", json!({ "files": world.all() })).is_number());
    world.read_all();
    let files = world.ok("emevd/files", json!(null));
    assert_eq!(of(&files, MAP)["eventCount"], 5);
    assert!(of(&files, "m12_00_00_00")["problem"].as_str().unwrap().contains("m12_00_00_00.emevd.dcx"));

    let file = world.ok("emevd/file", json!({ "file": map["file"] }));
    let events = file["events"].as_array().unwrap();
    // The alias that comes with the program, and the name that the game has
    assert_eq!((&events[1]["name"], &events[2]["name"]), (&json!("Pre-constructor"), &json!("名前")));
    assert_eq!(
        events.iter().map(|event| event["vanilla"].as_str().unwrap()).collect::<Vec<_>>(),
        ["Unchanged", "Modified", "Unchanged", "Modified", "Added"]
    );
    let event = world.ok("emevd/event", json!({ "event": events[2]["event"] }));
    assert_eq!(event["info"]["comment"], "the event <&> \"名\"");
    let lines = event["lines"].as_array().unwrap();
    assert_eq!(lines.len(), usize::try_from(events[2]["lineCount"].as_u64().unwrap()).unwrap());
    let call = lines.iter().find(|line| line["kind"] == "Call").unwrap();
    assert_eq!(
        (&call["bank"], &call["args"][1]["value"], &call["args"][1]["type"]),
        (&json!(2000), &json!(50.0), &json!("u32"))
    );
    // Both files with the events that others start, and the aliases
    assert!(event["docs"].as_array().unwrap().len() >= 3, "{}", event["docs"]);

    // What is changed is in the ids, and the documents are those that the pages know
    let line = call["line"].as_u64().unwrap();
    let change = json!({ "line": line, "offset": 4, "value": { "Int": 1000 } });
    let changes = world.ok("emevd/args/set", json!({ "view": VIEW, "changes": [change] }));
    assert_eq!(changes["ids"], json!({ "These": [line] }), "{changes}");
    assert!(event["docs"].as_array().unwrap().contains(&changes["docs"][0]));
    assert_eq!(world.ok("emevd/args/set", json!({ "view": VIEW, "changes": [change] })), Value::Null);
    let again = world.ok("emevd/event", json!({ "event": events[2]["event"] }));
    assert_eq!(again["info"]["vanilla"], "Modified");
    assert_eq!(world.ok("emevd/event/calls", json!({ "event": events[1]["event"] })), 1);
    let suggest = |after: &Value| world.ok("emevd/event/suggest-id", json!({ "file": map["file"], "after": after }));
    assert_eq!(
        (suggest(&events[2]["event"]), suggest(&Value::Null)),
        (json!({ "id": 10_002_002 }), json!({ "id": 1 }))
    );
    let check = |id: i64| world.ok("emevd/event/check-id", json!({ "file": map["file"], "event": null, "id": id }));
    assert_eq!((check(2), check(50)["x"].clone()), (Value::Null, Value::Null));
    assert!(check(50).as_str().unwrap().contains("50"));

    // Copied in one file and pasted into another
    let copied = world.ok("emevd/lines/copy", json!({ "lines": [line] }));
    let target = world.event("m20_00_00_00", 1);
    let args = json!({ "view": VIEW, "event": target, "place": "Top", "lines": { "Copied": copied } });
    let pasted = world.ok("emevd/lines/insert", args);
    assert_eq!(pasted["reveal"]["objects"], json!([world.line("m20_00_00_00", 1, 0)]));
    let first = world.line("m20_00_00_00", 1, 0);
    let args = json!({ "view": VIEW, "event": target, "place": { "After": first }, "lines": { "Instruction": { "bank": 2003, "id": 66 } } });
    world.ok("emevd/lines/insert", args);
    let event = world.ok("emevd/event", json!({ "event": target }));
    assert_eq!((&event["lines"][1]["bank"], &event["lines"][1]["id"]), (&json!(2003), &json!(66)));

    for game in PROJECTS.into_iter().filter(|name| !name.ends_with("_own")) {
        let world = World::of(&case(game));
        let catalog = world.ok("emevd/catalog", json!(null));
        let classes = catalog["classes"].as_array().unwrap();
        let wraps = classes.iter().flat_map(|class| class["instructions"].as_array().unwrap());
        let mut wraps: Vec<_> = wraps
            .filter_map(|one| Some((one["key"].as_str()?.to_owned(), one["wraps"].as_str()?.to_owned())))
            .collect();
        wraps.sort();
        let mut ours = world.read(|_, data| {
            let of = |gotos| {
                edits::wrap_defs(&data.catalog, gotos)
                    .into_iter()
                    .map(move |def| (key_of(def.bank, def.id), if gotos { "Goto" } else { "Skip" }.to_owned()))
            };
            of(false).chain(of(true)).collect::<Vec<_>>()
        });
        ours.sort();
        assert_eq!(wraps, ours, "{game}");
    }
}

/// The param rows that events use, in all files.
#[test]
fn uses_of_param_rows_are_found() {
    let world = World::of(&case("ER"));
    let service = world.host.shared.services::<dyn UsedBy>();
    assert_eq!(service.len(), 1);
    // A line that has a row of a param that is always the same one
    let (bank, id, offset, param) = world.read(|_, data| {
        let defs = data.catalog.classes.values().flat_map(|class| class.instructions.values());
        let mut found = defs.flat_map(|def| {
            let args =
                def.args.iter().filter(|arg| arg.role == ArgRole::Param && !arg.optional && arg.arg_type.size() == 4);
            args.filter_map(|arg| Some((def.bank, def.id, usize::try_from(arg.offset).ok()?, arg.role_type.clone()?)))
        });
        found.find(|(_, _, _, param)| param.ends_with("Param")).unwrap()
    });
    read_files(&world.cx(), &[world.file(MAP)]).unwrap();
    let args = json!({ "view": VIEW, "event": world.event(MAP, 1), "place": "Top", "lines": { "Instruction": { "bank": bank, "id": id } } });
    let line = world.ok("emevd/lines/insert", args)["reveal"]["objects"][0].clone();
    let change = json!({ "line": line, "offset": offset, "value": { "Int": 123_456 } });
    world.ok("emevd/args/set", json!({ "view": VIEW, "changes": [change] }));

    let uses = |id| service[0].uses(&world.cx(), &Subject::ParamRow { param: param.clone(), id }).unwrap();
    let found = uses(123_456);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((&*found[0].editor, found[0].command.as_deref()), ("emevd", Some("emevd/select/m10_00_00_00/50/0")));
    assert!(found[0].text.starts_with("m10_00_00_00 › 50 › "), "{found:?}");
    assert!(uses(123_457).is_empty());
    // All files were read for that
    world.read(|_, data| assert!(data.files().iter().all(|file| file.content().is_some() || file.problem().is_some())));
    assert!(service[0].uses(&world.cx(), &Subject::Effect { id: 1 }).unwrap().is_empty());
    world.edit(unload);
    assert!(uses(123_456).is_empty());
}

#[test]
fn aliases_are_the_projects() {
    let world = World::edited();
    // The project editor has the aliases
    ProjectEditor.load(&world.cx()).unwrap();
    let (file, event, named) = (world.file(MAP), world.event(MAP, 4), world.event(MAP, 2));
    let names = || {
        world.read(|project, data| {
            let map = data.file(file).unwrap();
            let name = |event| event_name(project, map, data.find(event).unwrap().event.event()).map(str::to_owned);
            (file_alias(project, map).map(str::to_owned), name(event), name(named))
        })
    };
    let first = names();
    assert_eq!((first.1, first.2.as_deref()), (None, Some("名前")));
    set_alias(&world.cx(), file, " The map ").unwrap();
    set_alias(&world.cx(), event, "Start").unwrap();
    set_alias(&world.cx(), named, "Mine").unwrap();
    let as_text = |name: &str| Some(name.to_owned());
    assert_eq!(names(), (as_text("The map"), as_text("Start"), as_text("Mine")));
    set_alias(&world.cx(), named, "").unwrap();
    assert_eq!(names().2, as_text("名前"));
    // By file and ID, as other files have an event 0 too
    let saved = world.files().into_iter().filter(|(path, _)| path.contains("Aliases"));
    let saved: String = saved.map(|(_, data)| String::from_utf8(data).unwrap()).collect();
    assert!(saved.contains("m10_00_00_00:10002010") && saved.contains("The map") && !saved.contains("\"Mine\""));
    assert_eq!(set_alias(&world.cx(), u32::MAX, "x").unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn other_formats_of_event_files_are_saved_as_they_are() {
    // A file of the console version, whose numbers are the other way round
    let mut file = Emevd::new(Game::DarkSouls1BE);
    let mut event = Event::new(5, RestBehaviorType::Default);
    event.instructions.push(Instruction { bank: 2000, id: 0, arg_data: vec![0; 12], layer: Some(3) });
    file.events.push(event);
    let path = format!("game/event/{MAP}.emevd");
    let world = World::new(ProjectType::DS1, &BTreeMap::from([(path, file.to_bytes().unwrap())]));
    load(&world.cx()).unwrap();
    world.read_all();
    let change = json!({ "line": world.line(MAP, 0, 0), "offset": 4, "value": { "Int": 258 } });
    world.ok("emevd/args/set", json!({ "view": VIEW, "changes": [change] }));
    world.save(SaveScope::All);
    let saved = Emevd::from_bytes(&world.bytes(&format!("project/event/{MAP}.emevd"))).unwrap();
    assert_eq!(saved.events[0].instructions[0].arg_data, [0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0]);
    assert_eq!((saved.format, saved.events[0].instructions[0].layer), (Game::DarkSouls1BE, Some(3)));
}

#[test]
fn bindings_are_current() {
    assert_bindings("ed-emevd/emevd_core", ed_emevd::emevd_core::register);
}

/// Only what is open in the Map Editor, as it is there.
#[test]
fn entities_come_from_the_open_map() {
    struct Open(Vec<u8>);
    impl OpenMaps for Open {
        fn read(&self, _: &Project, map: &str) -> Option<Arc<MapSnapshot>> {
            (map == MAP).then(|| Arc::new(MapSnapshot { map: map.to_owned(), version: 1, bytes: self.0.clone() }))
        }
    }
    let saved = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-maps/tests/fixtures/read/er_original.msb.dcx");
    let map = sb_containers::decompress(&fs::read(saved).unwrap()).unwrap().0;
    let world = World::of(&case("ER"));
    // With the maps of the game
    world.edit(|project| {
        let descriptor = project.parts.get::<ProjectModel>()?.descriptor.clone();
        let model = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(()))?.0;
        project.parts.insert(model);
        Ok(())
    });
    assert!(map_entities(&world.cx(), MAP).unwrap().is_none());
    world.host.shared.provide::<dyn OpenMaps>(Arc::new(Open(map)));
    assert!(map_entities(&world.cx(), "m11_00_00_00").unwrap().is_none());
    let found = map_entities(&world.cx(), MAP).unwrap().unwrap();
    assert_eq!(found.len(), 59);
    assert!(found.is_sorted_by_key(|entity| entity.id) && found.iter().all(|entity| entity.id > 0));
    let named = |name: &str| found.iter().find(|entity| entity.name == name).unwrap().clone();
    let entity = |id, name: &str, class: &str, kind: &str, is_enemy| MapEntity {
        id,
        name: name.to_owned(),
        class: class.to_owned(),
        kind: kind.to_owned(),
        is_enemy,
    };
    let expected = [
        entity(70_033, "Treasures b", "Treasure", "Event: Treasure", false),
        entity(70_636, "SpawnPoints b", "SpawnPoint", "Region: SpawnPoint", false),
        entity(72_304, "Enemies b", "Enemy", "Part: Enemy", true),
        entity(73_288, "DummyEnemies b", "DummyEnemy", "Part: DummyEnemy", true),
        entity(73_870, "Assets b", "Asset", "Part: Asset", false),
        entity(3_999_996_461, "ConnectCollisions b", "ConnectCollision", "Part: ConnectCollision", false),
    ];
    expected.iter().for_each(|entity| assert_eq!(named(&entity.name), *entity));
}

/// The console prints what can't be read, instructions that the layouts don't have, and events that nesting would change. Set
/// `SMITHBOX_GAME_DATA` to a file with lines such as `ER=C:\Games\ELDEN RING\Game` (`game_data.txt`). The games aren't changed:
/// the project is in a folder of its own.
#[test]
#[ignore = "needs installed games"]
fn installed_games_survive_a_save() {
    for (game, path) in game_data::installed("emevd") {
        let name = game.folder();
        oodle::set_folder(Some(path.clone()));
        let folder = game_data::scratch("emevd", name);
        fs::create_dir_all(folder.join("project")).unwrap();
        let none = None::<std::iter::Empty<&String>>;
        let world = World::open(folder, |folder| World::model(game, folder, &path, none));
        let start = Instant::now();
        load(&world.cx()).unwrap_or_else(|error| panic!("{name}: {error}"));
        world.read_all();
        let reading = start.elapsed();
        let states = |world: &World| -> BTreeMap<String, Vec<String>> {
            world.read(|_, data| {
                let read = data.files().iter().filter(|file| file.content().is_some());
                read.map(|file| (file.path.as_str().to_owned(), state(data, &file.name))).collect()
            })
        };
        let before = states(&world);
        let changes = world.read(|_, data| {
            let mut changes = Vec::new();
            let mut missing = 0;
            let (mut events, mut lines, mut unknown, mut nested) = (0, 0, BTreeMap::<String, usize>::new(), 0);
            for file in data.files() {
                let Some(content) = file.content() else {
                    let problem = file.problem().unwrap();
                    if problem.code == ErrorCode::NotFound {
                        missing += 1;
                    } else {
                        println!("{name}: {}: {problem:?}", file.name);
                    }
                    continue;
                };
                for event in content.events() {
                    assert_eq!(content.status(event), VanillaStatus::Unchanged, "{name}: an empty project is the game");
                    let script = data.script(content, event.event());
                    for line in script.lines.iter().filter(|line| line.args.is_none()) {
                        *unknown.entry(key_of(line.instruction.bank, line.instruction.id)).or_default() += 1;
                    }
                    (events, lines) = (events + 1, lines + script.lines.len());
                    let compiled = compile(&script, &decompile(&script));
                    let is_same = compiled.order.iter().copied().eq(0..script.lines.len())
                        && compiled
                            .skip_counts
                            .iter()
                            .all(|(line, count)| script.lines[*line].skip_count == Some(*count));
                    if !is_same {
                        println!("{name}: {} › {}: nesting doesn't give the same lines", file.name, event.event().id);
                    }
                    nested += usize::from(is_same);
                }
                let line = content.events().iter().find_map(|event| {
                    let index = event.event().instructions.iter().position(|line| !line.arg_data.is_empty())?;
                    Some((event.lines()[index], event.event().instructions[index].arg_data[0] ^ 1))
                });
                changes.extend(line.map(|(line, byte)| (line, 0, NewValue::Bytes(vec![byte]))));
            }
            println!(
                "{name}: {} files, {events} events ({nested} nest well), {lines} lines, read in {reading:?}",
                before.len()
            );
            println!("{name}: {missing} files aren't there, lines that no layout fits: {unknown:?}");
            changes
        });
        assert!(!changes.is_empty(), "{name}: no readable event with editable arguments");
        world.edit(|project| {
            let step = edits::set_args(project, &changes, "All".to_owned())?.unwrap();
            project.execute(HISTORY, Box::new(step))
        });
        let edited = states(&world);
        let start = Instant::now();
        let report = world.save(SaveScope::All);
        println!("{name}: {} saved in {:?}", report.saved.len(), start.elapsed());
        assert!(report.failed.is_empty(), "{name}: {report:?}");
        assert!(!report.saved.is_empty(), "{name}: no files saved");
        world.edit(unload);
        load(&world.cx()).unwrap();
        world.read_all();
        assert!(states(&world) == edited && edited != before, "{name}: something else than what was edited is changed");
    }
    oodle::set_folder(None);
}

/// `cargo test --release -p ed-emevd --test emevd_core -- --ignored --nocapture speed`
#[test]
#[ignore = "a measurement"]
fn speed_with_the_events_of_a_large_game() {
    // 400 files with 100 events of 60 lines, and a common_func that is as large as the game's
    let case = case("ER");
    let files = case.files();
    let (path, data) =
        files.iter().find(|(path, _)| path.starts_with("game/") && path.ends_with("m10_00_00_00.emevd.dcx")).unwrap();
    let (data, compression) = sb_containers::decompress(data).unwrap();
    let small = Emevd::from_bytes(&data).unwrap();
    let make = |events: i64| {
        let mut file = small.clone();
        let old = std::mem::take(&mut file.events);
        let lines: Vec<_> = old.iter().flat_map(|event| event.instructions.clone()).cycle().take(60).collect();
        file.events = (0..events)
            .map(|id| {
                let mut event = Event::new(id, RestBehaviorType::Default);
                event.instructions = lines.clone();
                event
            })
            .collect();
        sb_containers::compress(&file.to_bytes().unwrap(), compression).unwrap()
    };
    let map = make(100);
    let mut large: BTreeMap<String, Vec<u8>> = (0..400)
        .map(|index| (path.replace(MAP, &format!("m60_{:02}_{:02}_00", index / 100, index % 100)), map.clone()))
        .collect();
    large.insert(path.replace(MAP, "common_func"), make(2000));
    let world = World::new(ProjectType::ER, &large);
    let time = |name: &str, run: &mut dyn FnMut()| {
        let start = Instant::now();
        run();
        println!("{name}: {:?}", start.elapsed());
    };
    time("load, with common_func", &mut || load(&world.cx()).unwrap());
    time("read 400 files", &mut || world.read_all());
    let service = world.host.shared.services::<dyn UsedBy>();
    let subject = Subject::ParamRow { param: "SpEffectParam".to_owned(), id: 123_456 };
    time("who uses a param row", &mut || drop(service[0].uses(&world.cx(), &subject).unwrap()));
    let (file, event) = (world.file("common_func"), world.event("common_func", 1000));
    let line = world.line("common_func", 1000, 30);
    time("emevd/files", &mut || drop(world.ok("emevd/files", Value::Null)));
    time("emevd/file, 2000 events", &mut || drop(world.ok("emevd/file", json!({ "file": file }))));
    time("emevd/event, 60 lines", &mut || drop(world.ok("emevd/event", json!({ "event": event }))));
    time("change a value", &mut || {
        let change = json!({ "line": line, "offset": 0, "value": { "Bytes": [9] } });
        world.ok("emevd/args/set", json!({ "view": VIEW, "changes": [change] }));
    });
    time("delete a line", &mut || drop(world.ok("emevd/lines/delete", json!({ "view": VIEW, "lines": [line] }))));
    time("undo", &mut || drop(world.undo()));
    time("save", &mut || drop(world.save(SaveScope::All)));
}
/// What a page would be told.
#[derive(Default)]
struct Heard(Mutex<Vec<sb_contract::Event>>);

impl EventSink for Heard {
    fn send(&self, event: &sb_contract::Event) {
        self.0.lock().push(event.clone());
    }
}

fn bytes_of(world: &World, line: u32) -> Vec<u8> {
    world.read(|_, data| {
        let at = data.find(line).unwrap();
        at.event.event().instructions[at.line.unwrap()].arg_data.clone()
    })
}

fn put_byte(world: &World, history: HistoryId, line: u32, byte: u8) {
    world.edit(|project| {
        let step = edits::set_args(project, &[(line, 0, NewValue::Bytes(vec![byte]))], String::new())?.unwrap();
        project.execute(history, Box::new(step))
    });
}

fn on_disk(world: &World, file: &str) -> Vec<String> {
    let data = world.bytes(&format!("project/event/{file}.emevd.dcx"));
    let mut events = Emevd::from_bytes(&sb_containers::decompress(&data).unwrap().0).unwrap().events;
    events.iter_mut().for_each(|event| event.name = None);
    events.iter().map(text_of).collect()
}

fn without_names(world: &World, file: &str) -> Vec<String> {
    world.read(|_, data| {
        let content = data.file_named(file).unwrap().read().unwrap();
        content.events().iter().map(|event| text_of(&Event { name: None, ..event.event().clone() })).collect()
    })
}

/// A redo of one view finds what another has done since the undo, and the next undo brings that back.
#[test]
fn a_file_that_counts_as_saved_is_as_on_the_disk() {
    let world = World::edited();
    let line = world.line(MAP, 0, 1);
    put_byte(&world, HISTORY, line, 77);
    world.undo();
    put_byte(&world, OTHER, line, 99);
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert_eq!(bytes_of(&world, line)[0], 99);
    world.redo();
    world.undo();
    assert!(world.unsaved().is_empty());
    assert_eq!(on_disk(&world, MAP), without_names(&world, MAP));
}

/// The same with lines that the other view added.
#[test]
fn lines_of_another_view_do_not_vanish_from_a_saved_file() {
    let world = World::edited();
    let lines = world.lines(MAP, 0);
    let run = |history: HistoryId, make: &dyn Fn(&Project) -> Result<Option<EditEvents>>| {
        world.edit(|project| {
            let step = make(project)?.unwrap();
            project.execute(history, Box::new(step))
        })
    };
    run(HISTORY, &|project| edits::duplicate_lines(project, &lines[..1]));
    world.undo();
    run(OTHER, &|project| edits::duplicate_lines(project, &lines[1..2]));
    assert!(world.save(SaveScope::All).failed.is_empty());
    let saved = world.lines(MAP, 0).len();
    world.redo();
    world.undo();
    assert_eq!(world.lines(MAP, 0).len(), saved);
    assert!(world.unsaved().is_empty());
}

/// Also when only the places of the lines have changed.
#[test]
fn comments_that_could_not_be_written_come_with_the_next_save() {
    let world = World::edited();
    let lines = world.lines(MAP, 0);
    let path = format!("{COMMENTS}/{MAP}.json");
    set_comment(&world.cx(), lines[2], "this one").unwrap();
    let before = world.bytes(&path);
    world.edit(|project| {
        let step = edits::move_lines(project, &lines[2..3], LinePlace::Top)?.unwrap();
        project.execute(HISTORY, Box::new(step))
    });
    // Something is in the way of the comments
    fs::remove_file(world.path(&path)).unwrap();
    fs::create_dir_all(world.path(&path).join("x")).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!((report.failed.len(), report.warnings.len(), report.saved.len()), (0, 1, 1), "{report:?}");
    assert_eq!(world.unsaved(), [format!("/event/{MAP}.emevd.dcx")]);
    fs::remove_dir_all(world.path(&path)).unwrap();
    world.put(&path, &before);

    let report = world.save(SaveScope::All);
    assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
    assert!(world.unsaved().is_empty());
    load(&world.cx()).unwrap();
    world.read_all();
    let comments: Vec<_> = world.read(|_, data| {
        let content = data.file_named(MAP).unwrap().read().unwrap();
        content.events()[0].lines().iter().map(|line| content.comment(*line).map(str::to_owned)).collect()
    });
    assert_eq!(comments[0].as_deref(), Some("this one"), "{comments:?}");
}

/// The comments couldn't be opened when the event file was read, such as while another program had them.
#[test]
fn comments_that_could_not_be_opened_are_not_lost() {
    let world = World::of(&case("ER"));
    let path = format!("{COMMENTS}/{MAP}.json");
    let old = world.bytes(&path);
    fs::remove_file(world.path(&path)).unwrap();
    fs::create_dir_all(world.path(&path)).unwrap();
    world.read_all();
    fs::remove_dir_all(world.path(&path)).unwrap();
    world.put(&path, &old);
    set_comment(&world.cx(), world.event(MAP, 0), "new").unwrap();
    assert_eq!(world.bytes(&format!("{path}.bak")), old);
}

#[test]
fn recovery_saves_loose_events_and_comments_apart_from_the_changed_originals() {
    let world = World::edited();
    let path = format!("{COMMENTS}/{MAP}.json");
    let script = format!("event/{MAP}.emevd.dcx");
    let external = br#"{ "0": { "event": "external" } }"#;
    put_byte(&world, HISTORY, world.line(MAP, 0, 1), 77);
    set_comment(&world.cx(), world.event(MAP, 0), "recover me").unwrap();
    world.put(&path, external);
    world.put(&format!("project/{script}"), b"changed script");
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = world.path("recovery");
    files.redirect_writes(&recovery).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!(report.saved.len(), 1, "{report:?}");
    let data = fs::read(recovery.join(script)).unwrap();
    let events = Emevd::from_bytes(&sb_containers::decompress(&data).unwrap().0).unwrap().events;
    assert_eq!(events[0].instructions[1].arg_data[0], 77);
    let recovered = recovery.join(path.strip_prefix("project/").unwrap());
    assert!(fs::read_to_string(&recovered).unwrap().contains("recover me"));
    assert!(!recovered.with_extension("json.bak").exists());
    assert_eq!(world.bytes(&path), external);
    assert!(!world.path(&format!("{path}.bak")).exists());
    assert_eq!(world.bytes(&format!("project/event/{MAP}.emevd.dcx")), b"changed script");
}

#[test]
fn reverting_a_failed_comment_edit_clears_the_unsaved_marker_without_a_write() {
    let world = World::edited();
    let uid = world.event("common", 0);
    let marked = || {
        let list = world.ok("emevd/files", Value::Null);
        let common = list["files"].as_array().unwrap().iter().find(|file| file["name"] == "common").unwrap();
        common["unsaved"].as_bool().unwrap()
    };
    let path = format!("{COMMENTS}/common.json");
    let original = world.bytes(&path);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    files.before_write(|_| Err(AppError::conflict("Another writer")));
    assert_eq!(set_comment(&world.cx(), uid, "will not save").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.unsaved(), ["/event/common.emevd.dcx"]);
    assert!(marked());
    set_comment(&world.cx(), uid, "").unwrap();
    assert!(world.unsaved().is_empty());
    assert!(!marked());
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert_eq!(world.bytes(&path), original);
}

#[test]
fn recovery_can_record_removing_the_last_comment() {
    let world = World::edited();
    let uid = world.event("common", 0);
    let path = format!("{COMMENTS}/common.json");
    set_comment(&world.cx(), uid, "mine").unwrap();
    let external = br#"{ "0": { "event": "external" } }"#;
    world.put(&path, external);
    assert_eq!(set_comment(&world.cx(), uid, "").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.unsaved(), ["/event/common.emevd.dcx"]);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = world.path("recovery");
    files.redirect_writes(&recovery).unwrap();
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert_eq!(fs::read(recovery.join(path.strip_prefix("project/").unwrap())).unwrap(), b"{}");
    assert!(world.unsaved().is_empty());
    assert_eq!(world.bytes(&path), external);
}

#[test]
fn comments_are_not_replaced_if_the_backup_disappears_before_publication() {
    let world = World::edited();
    let path = format!("{COMMENTS}/{MAP}.json");
    let external = br#"{ "0": { "event": "external edit" } }"#;
    world.put(&path, external);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let backup = world.path(&format!("{path}.bak"));
    files.before_write(move |given| {
        if given.iter().any(|(path, _)| path.as_str().ends_with(".json")) {
            fs::rename(&backup, backup.with_extension("moved")).unwrap();
        }
        Ok(())
    });
    let failed = set_comment(&world.cx(), world.event(MAP, 0), "mine").unwrap_err();
    assert_eq!(failed.code, ErrorCode::Conflict);
    assert_eq!(world.bytes(&path), external);
    files.before_write(|_| Ok(()));
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert_eq!(world.bytes(&format!("{path}.bak")), external);
    assert!(String::from_utf8(world.bytes(&path)).unwrap().contains("mine"));
}

#[test]
fn comments_changed_while_making_the_backup_are_kept_for_a_retry() {
    let world = World::edited();
    let path = format!("{COMMENTS}/{MAP}.json");
    let first = br#"{ "0": { "event": "first external edit" } }"#;
    let second = br#"{ "0": { "event": "next external edit" } }"#;
    world.put(&path, first);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let target = world.path(&path);
    files.before_write(move |given| {
        if given.iter().any(|(path, _)| path.as_str().ends_with(".json.bak")) {
            fs::write(&target, second).unwrap();
        }
        Ok(())
    });
    let failed = set_comment(&world.cx(), world.event(MAP, 0), "mine").unwrap_err();
    assert_eq!(failed.code, ErrorCode::Conflict);
    assert_eq!(world.unsaved(), [format!("/event/{MAP}.emevd.dcx")]);
    assert_eq!(world.bytes(&path), second);
    assert_eq!(world.bytes(&format!("{path}.bak")), first);

    files.before_write(|_| Ok(()));
    let shown = world.file(MAP);
    world.edit(|project| {
        project.parts.get_mut::<EmevdData>()?.show(VIEW, Some(shown));
        Ok(())
    });
    world.set(|settings| settings.emevd_editor.EmevdEditor_Allow_Unmodified_Save = true);
    let report = world.save(SaveScope::Current { view: VIEW });
    assert_eq!(report.saved, [format!("/event/{MAP}.emevd.dcx")], "{report:?}");
    assert_eq!(world.bytes(&format!("{path}.bak")), first);
    assert_eq!(world.bytes(&format!("{path}.bak.1")), second);
    assert!(world.unsaved().is_empty());
    assert!(String::from_utf8(world.bytes(&path)).unwrap().contains("mine"));

    // An identical earlier copy is sufficient.
    world.put(&path, first);
    set_comment(&world.cx(), world.event(MAP, 0), "mine again").unwrap();
    assert_eq!(world.bytes(&format!("{path}.bak")), first);
    assert_eq!(world.bytes(&format!("{path}.bak.1")), second);
    assert!(!world.path(&format!("{path}.bak.2")).exists());
}

#[test]
fn removing_the_last_comment_requires_the_version_that_was_read() {
    let world = World::edited();
    let uid = world.event("common", 0);
    let path = format!("{COMMENTS}/common.json");
    set_comment(&world.cx(), uid, "mine").unwrap();
    let saved = world.bytes(&path);
    let other = br#"{ "0": { "event": "external" } }"#;
    world.put(&path, other);
    let error = set_comment(&world.cx(), uid, "").unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(world.bytes(&path), other);
    world.put(&path, &saved);
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert!(!world.path(&path).exists());
}

#[cfg(unix)]
#[test]
fn a_link_to_the_comment_file_is_not_an_independent_backup() {
    let world = World::edited();
    let path = format!("{COMMENTS}/{MAP}.json");
    let backup = world.path(&format!("{path}.bak"));
    let external = br#"{ "0": { "event": "from another program" } }"#;
    world.put(&path, external);
    std::os::unix::fs::symlink(world.path(&path), &backup).unwrap();
    set_comment(&world.cx(), world.event(MAP, 0), "mine").unwrap();
    assert!(backup.is_symlink());
    assert_eq!(world.bytes(&format!("{path}.bak.1")), external);
    assert!(String::from_utf8(world.bytes(&path)).unwrap().contains("mine"));
}

/// Those that another program wrote stay as long as no comment and no place of one is another.
#[test]
fn a_save_of_events_keeps_comments_that_came_from_elsewhere() {
    let world = World::edited();
    let path = format!("{COMMENTS}/{MAP}.json");
    // Such as by a git pull, or the C# program
    let theirs = br#"{ "0": { "event": "from a friend" } }"#;
    world.put(&path, theirs);
    do_edit(&world, &EditOf::new(&format!("Args|{MAP}|0|0|0|7F|0"))).unwrap();
    assert!(world.save(SaveScope::All).failed.is_empty());
    assert_eq!(world.bytes(&path), theirs);
    // A copy of them is kept when there is something to write
    set_comment(&world.cx(), world.event(MAP, 0), "mine").unwrap();
    assert_eq!(world.bytes(&format!("{path}.bak")), theirs);
    assert!(String::from_utf8(world.bytes(&path)).unwrap().contains("mine"));
}

#[test]
fn numbers_that_make_no_sense_are_refused() {
    let world = World::edited();
    let target = world.event(MAP, 0);
    let (line, offset) = world.read(|_, data| {
        let at = data.find(target).unwrap();
        let script = data.script(at.content, at.event.event());
        let line = script.lines.iter().find(|line| !line.args().is_empty()).unwrap();
        (at.event.lines()[line.index], line.args()[0].offset)
    });
    // The older games have 32 bits for it
    for source in [-4_i64, i64::MAX, i64::MIN, 1 << 40, (1 << 32) + 4, 1 << 31] {
        let args = json!({ "view": VIEW, "line": line, "offset": offset, "slot": { "At": source } });
        assert_eq!(world.call("emevd/slot/set", args).unwrap_err().code, ErrorCode::Invalid, "{source}");
    }
    // An argument with a decimal
    let float = world.read(|_, data| {
        let mut defs = data.catalog.classes.values().flat_map(|class| class.instructions.values());
        let is_float = |def: &&sb_scripts::emevd::InstrDef| {
            def.args.first().is_some_and(|arg| !arg.optional && arg.arg_type == sb_scripts::emevd::ArgType::F32)
        };
        defs.find(is_float).map(|def| json!({ "bank": def.bank, "id": def.id })).unwrap()
    });
    let args = json!({ "view": VIEW, "event": target, "place": "Top", "lines": { "Instruction": float } });
    let line = world.ok("emevd/lines/insert", args)["reveal"]["objects"][0].clone();
    let set = |value: Value| {
        let change = json!({ "line": line, "offset": 0, "value": value });
        world.call("emevd/args/set", json!({ "view": VIEW, "changes": [change] }))
    };
    let shown = || world.ok("emevd/event", json!({ "event": target }))["lines"][0]["args"][0]["value"].clone();
    set(json!({ "Float": 1.5 })).unwrap();
    assert_eq!(set(json!({ "Float": 1e300 })).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(shown(), 1.5);
    // One that is in the file
    set(json!({ "Bytes": [0, 0, 0xC0, 0x7F] })).unwrap();
    assert!(shown().is_null());
}

/// What a page is told that shows something else.
#[test]
fn reads_and_comments_are_told_to_all_pages() {
    let world = World::of(&case("ER"));
    let heard = Arc::new(Heard::default());
    world.host.subscribe(heard.clone());
    let changed = || {
        let events = std::mem::take(&mut *heard.0.lock());
        let changes = events.into_iter().filter_map(|event| match event {
            sb_contract::Event::DocChanged(changed) => Some((changed.docs, changed.ids)),
            _ => None,
        });
        changes.collect::<Vec<_>>()
    };
    let file = world.file(MAP);
    assert!(read_file(&world.cx(), file).unwrap());
    let doc = world.read(|_, data| data.file(file).unwrap().doc().unwrap());
    assert_eq!(changed(), [(vec![doc], ChangedIds::All)]);
    let event = world.event(MAP, 0);
    set_comment(&world.cx(), event, "one").unwrap();
    assert_eq!(changed(), [(vec![doc], ChangedIds::These(vec![event]))]);
    // One that can't be read has no document. It is told once, or a page that reads what it is told about never ends
    let broken = world.file("m12_00_00_00");
    assert!(!read_file(&world.cx(), broken).unwrap() && !read_file(&world.cx(), broken).unwrap());
    assert_eq!(changed(), [(vec![], ChangedIds::All)]);
}

#[test]
fn events_are_found_and_compared_as_the_game_does() {
    let world = World::edited();
    // The file's own comes first, then common_func, then common
    let event = |file: &str| world.event(file, 0);
    let (own, func, common) = (event(MAP), event("common_func"), event("common"));
    for id in [common, func, own] {
        world.ok("emevd/event/set-id", json!({ "view": VIEW, "event": id, "id": 4_444, "updateCalls": false }));
        world.read(|_, data| {
            let from = data.file_named(MAP).unwrap();
            assert_eq!(data.resolve(from, 4_444).unwrap().1.uid, id);
        });
    }

    // Two with one ID are each compared with their own
    let mut file = Emevd::new(Game::Sekiro);
    for byte in [1, 2] {
        let mut event = Event::new(5, RestBehaviorType::Default);
        event.instructions.push(Instruction { bank: 2000, id: 0, arg_data: vec![byte; 12], layer: None });
        file.events.push(event);
    }
    let game = file.to_bytes().unwrap();
    file.events[1].instructions[0].arg_data[0] = 9;
    let files = [("game", game), ("project", file.to_bytes().unwrap())];
    let files = files.map(|(part, data)| (format!("{part}/event/{MAP}.emevd.dcx"), data));
    let world = World::new(ProjectType::ER, &files.into_iter().collect());
    load(&world.cx()).unwrap();
    world.read_all();
    let statuses = world.read(|_, data| data.file_named(MAP).unwrap().read().unwrap().statuses());
    assert_eq!(statuses, [VanillaStatus::Unchanged, VanillaStatus::Modified]);
}

#[test]
fn lines_from_a_page_can_be_anything() {
    let world = World::edited();
    let target = world.event(MAP, 0);
    let clip = |args: Vec<u8>, target: i64, source: i64, size: i32, unk: i32| json!({ "bank": 2003, "id": 66, "args": args, "layer": u32::MAX, "params": [{ "target": target, "source": source, "size": size, "unkId": unk }] });
    let cases = [
        clip(vec![1, 2, 3], 0, 0, 4, 0),
        clip(vec![0; 12], i64::MAX, i64::MAX, i32::MAX, i32::MAX),
        clip(vec![0; 12], i64::MIN, i64::MIN, i32::MIN, i32::MIN),
        clip(vec![0; 12], 4, -1, -1, -1),
        json!({ "bank": i32::MIN, "id": i32::MAX, "args": [], "layer": null, "params": [] }),
        json!({ "bank": 1014, "id": -5, "args": [], "layer": null, "params": [] }),
    ];
    for line in cases {
        let args = json!({ "view": VIEW, "event": target, "place": "Top", "lines": { "Copied": [line.clone()] } });
        let answer = world.call("emevd/lines/insert", args);
        assert!(answer.is_ok(), "{answer:?}");
        let event = world.call("emevd/event", json!({ "event": target })).unwrap();
        let first = event["lines"][0]["line"].clone();
        for offset in [0, 4] {
            let slot =
                world.call("emevd/slot/set", json!({ "view": VIEW, "line": first, "offset": offset, "slot": "New" }));
            if let Err(error) = slot {
                assert_ne!(error.code, ErrorCode::Internal, "{error:?}");
            }
        }
        let copied = world.call("emevd/lines/copy", json!({ "lines": [first] })).unwrap();
        assert!(copied.is_array());
        let report = world.save(SaveScope::All);
        assert!(report.failed.is_empty(), "{report:?}");
        assert_eq!(on_disk(&world, MAP), without_names(&world, MAP), "{line}");
        while world.undo().is_some() {}
    }
}

#[test]
fn a_failed_read_is_told_to_all_pages() {
    let world = World::of(&case("ER"));
    let heard = Arc::new(Heard::default());
    world.host.subscribe(heard.clone());
    let broken = world.file("m12_00_00_00");
    let before = world.ok("emevd/file", json!({ "file": broken }));
    world.ok("emevd/read", json!({ "files": [broken] }));
    std::thread::sleep(Duration::from_millis(500));
    let after = {
        let mut after = Value::Null;
        for _ in 0..100 {
            after = world.ok("emevd/file", json!({ "file": broken }));
            if !after["info"]["problem"].is_null() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        after
    };
    assert_ne!(before["info"]["problem"], after["info"]["problem"]);
    let heard = heard.0.lock();
    let changes = heard.iter().filter(|event| matches!(event, sb_contract::Event::DocChanged(_))).count();
    assert!(changes > 0, "{heard:?}");
}

/// The problems of an event come from the shared files, too.
#[test]
fn an_event_is_asked_for_again_when_a_shared_file_is_read_after_all() {
    let case = case("ER");
    let mut files = case.files();
    let good = files["game/event/common_func.emevd.dcx"].clone();
    files.insert("project/event/common_func.emevd.dcx".to_owned(), b"broken".to_vec());
    let world = World::new(ProjectType::ER, &files);
    load(&world.cx()).unwrap();
    world.read_all();
    let (map, func) = (world.event(MAP, 0), world.file("common_func"));
    let before = world.ok("emevd/event", json!({ "event": map }));
    world.put("project/event/common_func.emevd.dcx", &good);
    assert!(read_file(&world.cx(), func).unwrap());
    let doc = world.read(|_, data| data.file(func).unwrap().doc().unwrap().0);
    let after = world.ok("emevd/event", json!({ "event": map }));
    assert!(before["docs"].is_null() && after["docs"].as_array().unwrap().contains(&json!(doc)));
}

/// An id of a line where an event is asked for.
#[test]
fn a_line_is_no_event() {
    let world = World::edited();
    let line = world.line(MAP, 0, 0);
    let count = world.state(MAP).len();
    for name in
        ["event/delete", "event/duplicate", "event/set-id", "event/set-rest", "lines/insert", "event", "event/calls"]
    {
        let args = json!({
            "view": VIEW, "event": line, "events": [line], "id": 77, "updateCalls": false, "rest": "End", "place": "Top",
            "lines": { "Instruction": { "bank": 2000, "id": 0 } },
        });
        assert_eq!(world.call(&format!("emevd/{name}"), args).unwrap_err().code, ErrorCode::Invalid, "{name}");
    }
    assert_eq!(set_alias(&world.cx(), line, "x").unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(world.state(MAP).len(), count);
}

/// A save that stops in the middle, until `go` is called.
fn slow_save(world: &World, during: impl FnOnce()) -> SaveReport {
    let (started, wait_start) = std::sync::mpsc::channel::<()>();
    let (go, wait_go) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let save = scope.spawn(move || {
            sb_edit::save(&world.cx(), |project| {
                let slow = PendingFile::new("slow", Vec::new(), Vec::new(), move |_| {
                    started.send(()).unwrap();
                    wait_go.recv().unwrap();
                    Ok(())
                });
                Ok(std::iter::once(slow).chain(pending_files(project, SaveScope::All)?).collect())
            })
            .unwrap()
        });
        wait_start.recv().unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(during));
        go.send(()).unwrap();
        result.unwrap();
        save.join().unwrap()
    })
}

#[test]
fn what_happens_during_a_save_is_not_lost() {
    let world = World::edited();
    let lines = world.lines(MAP, 0);
    let path = format!("{COMMENTS}/{MAP}.json");
    set_comment(&world.cx(), lines[2], "this one").unwrap();
    put_byte(&world, HISTORY, lines[1], 77);
    let saved = without_names(&world, MAP);
    let report = slow_save(&world, || {
        world.edit(|project| {
            let step = edits::move_lines(project, &lines[2..3], LinePlace::Top)?.unwrap();
            project.execute(HISTORY, Box::new(step))
        });
    });
    assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
    assert_eq!(on_disk(&world, MAP), saved);
    assert!(!world.unsaved().is_empty());
    let places = |world: &World| serde_json::from_slice::<Value>(&world.bytes(&path)).unwrap()["0"].clone();
    assert_eq!(places(&world)["2"], "this one");
    world.undo();
    assert!(world.unsaved().is_empty());
    world.redo();
    world.save(SaveScope::All);
    assert_eq!(places(&world)["0"], "this one");

    // Closed while it is written, and loaded again
    put_byte(&world, HISTORY, lines[1], 78);
    let saved = without_names(&world, MAP);
    let report = slow_save(&world, || world.edit(unload));
    assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
    assert_eq!(on_disk(&world, MAP), saved);
    load(&world.cx()).unwrap();
    world.read_all();
    assert!(world.unsaved().is_empty());
}

/// Any edits, undos and redos of three views, and saves in between.
#[test]
fn any_order_of_edits_keeps_the_files_whole() {
    let seeds: Vec<u64> = (1..=6).collect();
    side_by_side(&seeds, |seed| any_order(*seed));
}

fn any_order(seed: u64) {
    let world = World::edited();
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = move |below: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 20) as usize % below.max(1)
    };
    let history = |view: usize| HistoryId { editor: "emevd", view: view as u32 };
    let mut log: Vec<String> = Vec::new();
    for round in 0..600 {
        let view = next(3);
        let events: Vec<(u32, i64, Vec<u32>)> = world.read(|_, data| {
            let content = data.file_named(MAP).unwrap().read().unwrap();
            content.events().iter().map(|event| (event.uid, event.event().id, event.lines().to_vec())).collect()
        });
        let pick = next(events.len());
        let (event, lines) = events.get(pick).map(|event| (event.0, event.2.clone())).unwrap_or_default();
        let line = lines.get(next(lines.len())).copied().unwrap_or_default();
        let kind = next(20);
        let ids = json!([line]);
        let (name, args) = match kind {
            0..=3 => {
                let done = world.try_edit(|project| project.undo(history(view)));
                log.push(format!("{view} undo"));
                done.unwrap_or_else(|error| panic!("{seed} {log:#?} {error}"));
                (None, Value::Null)
            }
            4..=6 => {
                let done = world.try_edit(|project| project.redo(history(view)));
                log.push(format!("{view} redo"));
                done.unwrap_or_else(|error| panic!("{seed} {log:#?} {error}"));
                (None, Value::Null)
            }
            7 => {
                let report = world.save(SaveScope::All);
                assert!(report.failed.is_empty(), "{report:?}");
                log.push("save".to_owned());
                (None, Value::Null)
            }
            8 => (
                Some("emevd/args/set"),
                json!({ "changes": [{ "line": line, "offset": next(12), "value": { "Bytes": [next(256)] } }] }),
            ),
            9 => (
                Some("emevd/slot/set"),
                json!({ "line": line, "offset": next(3) * 4, "slot": (["None", "New"])[next(2)] }),
            ),
            10 => (
                Some("emevd/event/set-rest"),
                json!({ "events": [event], "rest": (["Default", "Restart", "End"])[next(3)] }),
            ),
            11 => (Some("emevd/event/set-id"), json!({ "event": event, "id": next(60), "updateCalls": next(2) == 0 })),
            12 => (Some("emevd/event/delete"), json!({ "event": event })),
            13 => (Some("emevd/event/duplicate"), json!({ "event": event })),
            14 => (Some("emevd/lines/delete"), json!({ "lines": ids })),
            15 => (Some("emevd/lines/duplicate"), json!({ "lines": ids })),
            16 => (Some("emevd/lines/step"), json!({ "lines": ids, "down": next(2) == 0 })),
            17 => (Some("emevd/lines/move"), json!({ "lines": ids, "place": "Top" })),
            18 => (Some("emevd/lines/wrap"), json!({ "lines": ids, "bank": 1000, "id": 3 })),
            _ => {
                let _ = set_comment(&world.cx(), if next(2) == 0 { line } else { event }, &format!("comment {round}"));
                (None, Value::Null)
            }
        };
        if let Some(name) = name {
            let mut args = args;
            args["view"] = json!(view);
            let answer = world.call(name, args.clone());
            log.push(format!(
                "{view} {name} {args}: {}",
                answer.as_ref().map_or_else(|error| error.to_string(), |_| "done".into())
            ));
            if let Err(error) = answer {
                assert_ne!(error.code, ErrorCode::Internal, "{seed} {log:#?} {error:?}");
            }
        }
        let is_unsaved = !world.unsaved().is_empty();
        world.read(|_, data| {
            let content = data.file_named(MAP).unwrap().read().unwrap();
            let mut seen = BTreeSet::new();
            for event in content.events() {
                assert_eq!(event.lines().len(), event.event().instructions.len(), "{seed} {log:#?}");
                for id in event.lines().iter().copied().chain([event.uid]) {
                    assert!(seen.insert(id), "{seed}: {id} is there twice {log:#?}");
                    assert_eq!(data.find(id).unwrap().event.uid, event.uid, "{seed} {log:#?}");
                }
                let first = content.events().iter().find(|other| other.event().id == event.event().id).unwrap();
                assert_eq!(content.with_id(event.event().id).unwrap().uid, first.uid, "{seed} {log:#?}");
            }
        });
        if !is_unsaved && on_disk(&world, MAP) != without_names(&world, MAP) {
            panic!("{seed}: saved, but not as on the disk {log:#?}");
        }
    }
    // Everything is taken back, whatever the order
    for view in 0..3 {
        while world.try_edit(|project| project.undo(history(view))).unwrap().is_some() {}
    }
}

/// When the event's caller sets the argument that picks the param of an ID.
#[test]
fn the_param_of_an_id_is_unknown_when_the_caller_picks_it() {
    let world = World::edited();
    let target = world.event(MAP, 0);
    let def = world.read(|_, data| {
        let defs = data.catalog.classes.values().flat_map(|class| class.instructions.values());
        defs.filter_map(|def| {
            let arg = def.args.iter().find(|arg| arg.role_selector.is_some())?;
            Some((def.bank, def.id, arg.offset, arg.role_selector.unwrap()))
        })
        .next()
        .unwrap()
    });
    let (bank, id, offset, selector) = def;
    let args = json!({ "view": VIEW, "event": target, "place": "Top", "lines": { "Instruction": { "bank": bank, "id": id } } });
    let line = world.ok("emevd/lines/insert", args)["reveal"]["objects"][0].clone();
    world.ok("emevd/slot/set", json!({ "view": VIEW, "line": line, "offset": selector, "slot": "New" }));
    let event = world.ok("emevd/event", json!({ "event": target }));
    let args = event["lines"][0]["args"].as_array().unwrap();
    let arg = args.iter().find(|arg| arg["offset"] == json!(offset)).unwrap();
    assert!(arg["param"].is_null(), "said to be of {}", arg["param"]);
}
