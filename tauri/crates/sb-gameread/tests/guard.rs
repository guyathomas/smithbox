//! The rules of `GameReadGuard.cs`, on projects in folders of their own.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_containers::{DcxType, ReadOptions};
use sb_contract::event::{LogLevel, LogPriority};
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_core::app_host::log;
use sb_core::app_host::testing::start_in;
use sb_edit::{automatic_save, save, DocKey, Edit, PendingFile, SaveFiles, UnsavedRule};
use sb_gameread::guard::Checker;
use sb_gameread::GameReadSeverity::{self, Fatal, Notice, Wrong};
use sb_gameread::{GameReadProfile, GameReadReport, GameReadResult, ReadError};
use sb_project::vfs::{NewProjectFile, ProjectFiles, VfsPath, WriteOptions};
use sb_settings::Settings;
use serde_json::{json, Value};

const DS3: i32 = 5;
const BLOODBORNE: i32 = 6;

#[test]
fn bindings() {
    assert_bindings("sb-gameread/guard", sb_gameread::guard::register);
}

/// A file inside the saved one, a rule, how bad it is and a message.
type Finding = (&'static str, &'static str, GameReadSeverity, &'static str);

#[derive(Clone)]
enum Found {
    These(Vec<Finding>),
    Fails,
    Panics,
}

const FATAL: Finding = ("", "R", Fatal, "broken");

/// What the check says of each file, by its path. Nothing about the others.
type Script = Arc<Mutex<HashMap<String, Found>>>;

/// The path, the size of the data and of the second file, and the options of each check.
type Checks = Arc<Mutex<Vec<(String, usize, Option<usize>, ReadOptions)>>>;

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    script: Script,
    checks: Checks,
    events: Arc<Mutex<Vec<Event>>>,
}

impl World {
    fn new(game: i32) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        log::init();
        let number = NEXT.fetch_add(1, Relaxed);
        let folder = std::env::temp_dir().join(format!("sb-gameread-{}-{number}", std::process::id()));
        for part in ["mod", "game", "Projects"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let descriptor = json!({
            "ProjectGUID": "00000000-0000-0000-0000-000000000001", "ProjectName": "mod", "ProjectType": game,
            "ProjectPath": folder.join("mod"), "DataPath": folder.join("game"),
        });
        fs::write(folder.join("Projects/00000000-0000-0000-0000-000000000001.json"), descriptor.to_string()).unwrap();

        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_gameread::register(&mut registry);
        sb_core::register(&mut registry);
        registry.module("test/files", |r| {
            r.query("test/read", |project, path: String| {
                let read = project.parts.get::<ProjectFiles>()?.fs().read(&at(&path))?;
                Ok(String::from_utf8_lossy(&read).into_owned())
            });
        });
        let host = Host::new(Shared::default(), registry);
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let sink = events.clone();
        host.subscribe(Arc::new(move |event: &Event| sink.lock().push(event.clone())));
        start_in(&host, &folder).unwrap();
        let mut world = Self { host, id: ProjectId(0), folder, script: Arc::default(), checks: Arc::default(), events };
        world.id = world.open();
        world
    }

    /// With a check that says what the test told it.
    fn scripted() -> Self {
        let world = Self::new(DS3);
        let (script, checks) = (world.script.clone(), world.checks.clone());
        let check = move |game: &'static GameReadProfile,
                          path: &str,
                          data: &[u8],
                          split_data: Option<&[u8]>,
                          options: &ReadOptions| {
            checks.lock().push((path.to_owned(), data.len(), split_data.map(<[u8]>::len), *options));
            let found = script.lock().get(path).cloned();
            let findings = match found {
                Some(Found::These(findings)) => findings,
                Some(Found::Fails) => return Err(ReadError::Failed("a reader that is wrong".to_owned())),
                Some(Found::Panics) => panic!("a reader that panics"),
                None => return Ok(Vec::new()),
            };
            // One result for each, in the order of the test
            let results = findings.into_iter().map(|(file, rule, severity, message)| {
                let mut report = GameReadReport::new(file, game, path);
                report.add(rule, severity, 0, message);
                GameReadResult { file: file.to_owned(), report }
            });
            Ok(results.collect())
        };
        world.host.shared.update(|checker: &mut Checker| *checker = Checker(Arc::new(check)));
        world
    }

    fn open(&self) -> ProjectId {
        let guid = json!({ "guid": "00000000-0000-0000-0000-000000000001" });
        serde_json::from_value(self.task("project/open", None, guid).unwrap()).unwrap()
    }

    fn find(&self, path: &str, findings: &[Finding]) {
        self.script.lock().insert(path.to_owned(), Found::These(findings.to_vec()));
    }

    fn settings(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update(change);
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer)?)
    }

    fn task(&self, name: &str, project: Option<ProjectId>, args: Value) -> Result<Value> {
        let task = self.host.call(Call { name: name.to_owned(), project, args })?.into_json()?;
        let task = self.host.shared.tasks().wait(serde_json::from_str(&task)?)?;
        Ok(serde_json::from_str(&task.into_json()?)?)
    }

    /// Save Anyway for all files that are held now. Whether none is afterwards.
    fn save_held(&self) -> bool {
        self.save_these(self.held()).unwrap()["held"] == json!([])
    }

    fn save_these(&self, files: Value) -> Result<Value> {
        self.task("game-read/save-held", Some(self.id), files)
    }

    fn drop_held(&self) -> Value {
        self.call("game-read/drop-held", self.held()).unwrap()
    }

    /// A folder is where the file should be written.
    fn block(&self, path: &str) -> PathBuf {
        let folder = self.folder.join("mod").join(path);
        fs::create_dir(&folder).unwrap();
        folder
    }

    /// As an editor does.
    fn save(&self, path: &str, data: &[u8]) -> SaveReport {
        let cx = TaskContext::detached(&self.host, Some(self.id));
        save(&cx, |_| Ok(vec![PendingFile::bytes("the file", Vec::new(), at(path), data.to_vec())])).unwrap()
    }

    fn save_pair(&self, header: (&str, &[u8]), data: (&str, &[u8])) -> SaveReport {
        let cx = TaskContext::detached(&self.host, Some(self.id));
        let files = [header, data].map(|(path, bytes)| (at(path), bytes.to_vec()));
        let paths = files.iter().map(|(path, _)| path.clone()).collect();
        let [(header, header_bytes), (data, data_bytes)] = files;
        let write = move |files: &SaveFiles| files.write_pair((&header, &header_bytes), (&data, &data_bytes));
        save(&cx, |_| Ok(vec![PendingFile::new("the pair", Vec::new(), paths, write)])).unwrap()
    }

    fn text(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.folder.join("mod").join(path)).ok()
    }

    fn saves(&self) -> Value {
        self.call("game-read/saves", Value::Null).unwrap()
    }

    fn held(&self) -> Value {
        self.saves()["held"].take()
    }

    fn decision(&self) -> Value {
        let saves = self.saves();
        json!({ "files": saves["held"], "review": saves["review"] })
    }

    fn files(&self) -> ProjectFiles {
        self.host.read_project(self.id, |p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap()
    }

    /// Whether the window opens now, as `TakeAttention`.
    fn take_attention(&self) -> bool {
        let attention = self.saves()["attention"].take();
        if attention.is_null() {
            return false;
        }
        self.call("game-read/noticed", attention).unwrap();
        assert_eq!(self.saves()["attention"], Value::Null);
        true
    }

    /// The cells of the list.
    fn rows(&self, show_notes: bool) -> Vec<Vec<String>> {
        let args = json!({ "source": "game-read/findings", "args": { "showNotes": show_notes } });
        let list = self.call("list/open", args).unwrap();
        assert_eq!(list["docs"], self.saves()["docs"]);
        let args = json!({ "list": list["list"], "first": 0, "count": 1000 });
        let rows = self.call("list/window", args).unwrap()["rows"].take();
        rows.as_array().unwrap().iter().map(|row| serde_json::from_value(row["cells"].clone()).unwrap()).collect()
    }

    fn problems(&self, show_notes: bool) -> Vec<String> {
        self.rows(show_notes).into_iter().map(|cells| format!("{}: {}", cells[3], cells[1])).collect()
    }

    /// The versions of the findings that the page was told of.
    fn told(&self) -> Vec<u32> {
        let doc = self.saves()["docs"][0].take();
        let events = self.events.lock();
        let versions = events.iter().filter_map(|event| match event {
            Event::DocChanged(changed) if json!(changed.docs) == json!([doc]) && changed.project == self.id => {
                Some(changed.version)
            }
            _ => None,
        });
        versions.collect()
    }

    /// Waits until the page was told of a change of the findings.
    fn wait_for_event(&self) {
        until(|| !self.told().is_empty());
        self.events.lock().clear();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn at(path: &str) -> VfsPath {
    VfsPath::new(path).unwrap()
}

fn until(mut what: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !what() {
        assert!(Instant::now() < end, "it takes too long");
        thread::sleep(Duration::from_millis(2));
    }
}

/// How loud the lines about a file were. The log is one for all tests, so each has files of its own.
fn logged(path: &str) -> Vec<(LogLevel, LogPriority)> {
    let lines = log::lines(0).into_iter().filter(|line| line.text.contains(path) && line.source.contains("gameread"));
    lines.map(|line| (line.level, line.priority)).collect()
}

/// A compressed file whose header has a version that every game refuses.
fn broken_dcx() -> Vec<u8> {
    let mut data = sb_containers::compress(b"some data", DcxType::DcxDflt10000_44_9).unwrap();
    data[4..8].copy_from_slice(&0x20000_u32.to_be_bytes());
    data
}

#[test]
fn a_file_the_game_cannot_load_is_held_and_its_editor_keeps_it_unsaved() {
    let world = World::new(DS3);
    fs::write(world.folder.join("mod/a.msb.dcx"), "old").unwrap();
    let doc = world.host.edit_project(world.id, |project| {
        let doc = project.open_doc(DocKey::new("test", "a"), UnsavedRule::Differs)?;
        project.mark_unsaved(doc);
        Ok(doc)
    });
    let doc = doc.unwrap();
    let is_unsaved = || world.host.read_project(world.id, |project| Ok(project.documents().is_unsaved(doc))).unwrap();
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let save =
        |data: Vec<u8>| save(&cx, |_| Ok(vec![PendingFile::bytes("a", vec![doc], at("a.msb.dcx"), data)])).unwrap();

    let report = save(broken_dcx());
    assert_eq!((report.saved.len(), report.failed.len(), report.failed[0].name.as_str()), (0, 1, "a"));
    let error = &report.failed[0].error;
    assert_eq!(error.code, ErrorCode::Held);
    assert!(error.message.starts_with("a.msb.dcx was not saved, as the game can't load it: "), "{error}");
    assert!(error.message.contains("version 0x20000"), "{error}");
    assert!(is_unsaved());
    assert_eq!((world.text("a.msb.dcx").as_deref(), world.text("a.msb.dcx.prev")), (Some("old"), None));
    assert_eq!(world.held(), json!(["a.msb.dcx"]));
    assert!(world.take_attention());

    // The user takes it as it is. Its editor doesn't know, as in the C#
    assert!(world.save_held());
    assert_eq!(fs::read(world.folder.join("mod/a.msb.dcx")).unwrap(), broken_dcx());
    assert_eq!(world.text("a.msb.dcx.prev").as_deref(), Some("old"));
    assert!(is_unsaved());
    let saves = world.saves();
    assert_eq!((&saves["count"], &saves["held"], &saves["attention"]), (&json!(1), &json!([]), &Value::Null));

    // And from now on, until the project is loaded again
    assert_eq!(save(broken_dcx()).saved, ["a"]);
    assert!(!is_unsaved());
    let discard = json!({ "project": world.id, "discard": true });
    let id = world.task("project/reload", None, discard).unwrap();
    let cx = TaskContext::detached(&world.host, serde_json::from_value(id).unwrap());
    let again = sb_edit::save(&cx, |_| Ok(vec![PendingFile::bytes("a", Vec::new(), at("a.msb.dcx"), broken_dcx())]));
    assert_eq!(again.unwrap().failed.len(), 1);
}

#[test]
fn a_game_without_rules_is_not_checked() {
    let world = World::new(BLOODBORNE);
    assert_eq!(world.save("a.dcx", &broken_dcx()).saved, ["the file"]);
    let nothing = json!({ "version": 0, "docs": [], "isChecked": false, "count": 0, "held": [], "attention": null });
    assert_eq!(world.saves(), nothing);
    assert!(world.rows(true).is_empty());
    assert_eq!(world.drop_held(), nothing);
    assert_eq!(world.save_these(json!(["a.dcx"])).unwrap(), nothing);
}

#[test]
fn every_game_with_rules_is_checked() {
    use ProjectType::*;
    let checked = [DS1R, DS2, DS2S, DS3, SDT, ER, NR, AC6];
    for game in ProjectType::GAMES {
        let world = World::new(game.number());
        assert_eq!(world.saves()["isChecked"], checked.contains(&game), "{game:?}");
    }
}

#[test]
fn the_window_opens_for_what_is_new() {
    let world = World::scripted();
    let (note, wrong, other) = (("", "R1", Notice, "odd"), ("", "R2", Wrong, "bad"), ("in it", "R2", Wrong, "bad"));
    let save = |path: &str, findings: &[Finding]| {
        world.find(path, findings);
        world.save(path, b"x");
        world.take_attention()
    };
    let save_by_itself = |path: &str, findings: &[Finding]| automatic_save(|| save(path, findings));

    assert!(!save("new/a", &[]));
    assert!(!save("new/a", &[note]), "notes never do");
    assert!(save("new/a", &[note, wrong]));
    assert!(!save("new/a", &[wrong]), "it was shown");
    assert!(!save_by_itself("NEW/A", &[wrong]), "it is the same file");
    assert!(save_by_itself("new/a", &[wrong, other]), "in another file inside");
    assert!(!save("new/a", &[]));
    assert!(save_by_itself("new/a", &[wrong]), "it was fixed and is back");
    let (high, low) = (LogPriority::High, LogPriority::Low);
    let warnings = [high, low, high, high].map(|priority| (LogLevel::Warning, priority));
    assert_eq!(logged("new/a "), [&[(LogLevel::Information, low)], &warnings[..]].concat());
    assert_eq!(logged("NEW/A "), [(LogLevel::Warning, low)]);

    // A held file does each time the user saves, and only once when the program saves by itself
    let fatal = ("", "R3", Fatal, "broken");
    assert!(save_by_itself("new/b", &[fatal]));
    assert!(!save_by_itself("new/b", &[fatal]));
    assert!(save("new/b", &[fatal]));
    assert!(save("new/b", &[fatal]));
    // The user hears of a file that wasn't saved from the save, so the line isn't a second message box
    let priorities: Vec<_> = logged("new/b ").into_iter().map(|(_, priority)| priority).collect();
    assert_eq!(priorities, [high, low, LogPriority::Normal, LogPriority::Normal]);
}

#[test]
fn the_window_does_not_miss_what_comes_while_it_opens() {
    let world = World::scripted();
    world.find("a", &[("", "R", Wrong, "bad")]);
    world.find("b", &[("", "R", Wrong, "bad")]);
    world.save("a", b"x");
    let first = world.saves()["attention"].take();
    world.save("b", b"x");
    world.call("game-read/noticed", first).unwrap();
    assert!(world.take_attention());
    // A number that never was
    world.call("game-read/noticed", json!(1000)).unwrap();
    world.find("b", &[("", "R", Wrong, "worse")]);
    world.save("b", b"x");
    assert!(world.take_attention());
}

#[test]
fn held_files_come_first_and_the_worst_of_each() {
    let world = World::scripted();
    world.find("map_b", &[("", "R1", Wrong, "1")]);
    world.find("mapA", &[("x.tpf", "R1", Notice, "2"), ("y.tpf", "R2", Wrong, "3"), ("", "R3", Wrong, "4")]);
    world.find("Zoo", &[("", "R1", Notice, "5"), ("in > deep", "R2", Fatal, "6"), ("", "R4", Fatal, "7")]);
    for path in ["map_b", "Zoo", "mapA"] {
        world.save(path, b"x");
    }
    assert_eq!(world.held(), json!(["Zoo"]));
    let all = ["Zoo > in > deep: 6", "Zoo: 7", "Zoo: 5", "mapA > y.tpf: 3", "mapA: 4", "mapA > x.tpf: 2", "map_b: 1"];
    assert_eq!(world.problems(true), all);
    let shown = ["Zoo > in > deep: 6", "Zoo: 7", "mapA > y.tpf: 3", "mapA: 4", "map_b: 1"];
    assert_eq!(world.problems(false), shown);

    let rows = world.rows(false);
    assert_eq!(rows[0], ["in > deep", "6", "Fatal", "Zoo > in > deep", "6\n\nRule: R2"]);
    assert_eq!(rows[1], ["Zoo", "7", "Fatal", "Zoo", "7\n\nRule: R4"]);
    assert_eq!(rows[2][2], "Wrong");
    assert!(world.save("Zoo", b"x").failed[0].error.message.contains("can't load it: 6"));
}

#[test]
fn a_rule_that_is_broken_often_says_how_often() {
    let world = World::scripted();
    let check = |game: &'static GameReadProfile, path: &str, _: &[u8], _: Option<&[u8]>, _: &ReadOptions| {
        let mut report = GameReadReport::new(path, game, path);
        for _ in 0..GameReadReport::MAX_PER_RULE + 5 {
            report.wrong("R1", 0, "bad");
        }
        report.wrong("R2", 0, "bad");
        Ok(vec![GameReadResult { file: String::new(), report }])
    };
    world.host.shared.update(|checker: &mut Checker| *checker = Checker(Arc::new(check)));
    world.save("a", b"x");
    let rows = world.rows(false);
    assert_eq!(rows.len(), 21);
    assert_eq!(rows[0][4], "bad\n\nRule: R1, broken 25 times in this file. Only the first 20 are listed.");
    assert_eq!(rows[20][4], "bad\n\nRule: R2");
}

#[test]
fn a_pair_is_checked_held_and_written_together() {
    let world = World::scripted();
    for file in ["a.bhd", "a.bdt"] {
        fs::write(world.folder.join("mod").join(file), "old").unwrap();
    }
    world.find("a.bhd", &[("", "R", Fatal, "broken")]);
    assert_eq!(world.save_pair(("a.bhd", b"head"), ("a.bdt", b"data!")).failed.len(), 1);
    assert_eq!(world.checks.lock()[0], ("a.bhd".to_owned(), 4, Some(5), ReadOptions::default()));
    assert_eq!((world.text("a.bhd").as_deref(), world.text("a.bdt").as_deref()), (Some("old"), Some("old")));
    assert_eq!(world.held(), json!(["a.bhd"]));

    assert!(world.save_held());
    assert_eq!((world.text("a.bhd").as_deref(), world.text("a.bdt").as_deref()), (Some("head"), Some("data!")));
    let copies = (world.text("a.bhd.prev"), world.text("a.bdt.prev"));
    assert_eq!((copies.0.as_deref(), copies.1.as_deref()), (Some("old"), Some("old")));
    assert_eq!(world.checks.lock().len(), 2);
}

#[test]
fn copies_and_the_reading_follow_the_settings() {
    let world = World::scripted();
    world.settings(|settings| {
        settings.project.Project_Enable_Backup_Saves = false;
        settings.program.System_Ignore_Read_Asserts = true;
        settings.program.System_Apply_DCX_Heuristic = true;
    });
    fs::write(world.folder.join("mod/a"), "old").unwrap();
    world.find("a", &[("", "R", Fatal, "broken")]);
    world.save("a", b"new");
    assert!(world.save_held());
    assert_eq!((world.text("a").as_deref(), world.text("a.prev")), (Some("new"), None));
    let options = ReadOptions { ignore_asserts: true, dcx_fallback: Some(DcxType::DcxDflt10000_44_9) };
    assert_eq!(world.checks.lock()[0].3, options);
}

#[test]
fn several_held_files_are_written_or_dropped_at_once() {
    let world = World::scripted();
    for path in ["a", "b"] {
        world.find(path, &[("", "R", Fatal, "broken")]);
        world.save(path, path.as_bytes());
    }
    world.find("c", &[("", "R", Wrong, "bad")]);
    world.save("c", b"c");
    world.wait_for_event();
    assert_eq!(world.drop_held(), world.saves());
    world.wait_for_event();
    assert_eq!((&world.saves()["count"], world.held()), (&json!(1), json!([])));
    assert_eq!(world.problems(true), ["c: bad"]);
    assert!(world.save_held(), "there is nothing left");
    assert_eq!((world.text("a"), world.text("b"), world.text("c").as_deref()), (None, None, Some("c")));

    for path in ["b", "a"] {
        assert_eq!(world.save(path, path.as_bytes()).failed.len(), 1, "dropped isn't allowed");
    }
    assert_eq!(world.held(), json!(["a", "b"]));
    assert!(world.save_held());
    assert_eq!((world.text("a").as_deref(), world.text("b").as_deref()), (Some("a"), Some("b")));
}

/// The C# lists it as written then, and what was held is gone.
#[test]
fn a_held_file_that_cannot_be_written_stays_held() {
    let world = World::scripted();
    let blocked = world.block("only here");
    for path in ["only here", "free"] {
        world.find(path, &[FATAL]);
        world.save(path, b"new");
    }
    assert!(world.take_attention());
    assert!(!world.save_held());
    assert_eq!(world.text("free").as_deref(), Some("new"));
    assert_eq!(world.held(), json!(["only here"]));
    assert_eq!(logged("Failed to save only here"), [(LogLevel::Error, LogPriority::High)]);
    assert!(world.take_attention(), "the user may have closed the window meanwhile");

    fs::remove_dir(&blocked).unwrap();
    assert!(world.save_held());
    assert_eq!(world.text("only here").as_deref(), Some("new"));
    assert!(!world.take_attention());
}

#[test]
fn the_page_is_told_of_a_file_that_is_held_again() {
    let world = World::scripted();
    world.block("blocked");
    world.find("blocked", &[FATAL]);
    world.save("blocked", b"new");
    world.wait_for_event();
    // Once when the check listed it as written, and once when it couldn't be. It is told of both at once if the first is late
    until(|| {
        world.events.lock().clear();
        let (mut answer, mut saves) = (world.save_these(world.held()).unwrap(), world.saves());
        assert_eq!(answer["held"], json!(["blocked"]));
        assert!(answer["version"].take().as_u64() <= saves["version"].take().as_u64());
        assert_eq!(answer, saves);
        thread::sleep(Duration::from_millis(20));
        world.told().len() == 2
    });
}

/// The first check of a file that is written anyway lists it with its problems. The next one may do nothing.
#[test]
fn a_held_file_without_findings_stays_held_too() {
    let changes: [fn(&World); 3] = [
        |world| world.settings(|settings| settings.project.Project_Check_Files_On_Save = false),
        |world| drop(world.script.lock().insert("blocked".to_owned(), Found::Fails)),
        |world| world.find("blocked", &[]),
    ];
    for change in changes {
        let world = World::scripted();
        let blocked = world.block("blocked");
        world.find("blocked", &[FATAL]);
        world.save("blocked", b"new");
        change(&world);
        assert!(!world.save_held());
        assert_eq!((world.held(), world.rows(true).len()), (json!(["blocked"]), 0));
        fs::remove_dir(&blocked).unwrap();
        assert!(world.save_held());
        assert_eq!(world.text("blocked").as_deref(), Some("new"));
    }
}

#[test]
fn a_file_that_could_not_be_written_is_not_allowed_yet() {
    let world = World::scripted();
    let blocked = world.block("blocked");
    world.find("blocked", &[FATAL]);
    world.save("blocked", b"new");
    assert!(!world.save_held());
    world.drop_held();
    fs::remove_dir(&blocked).unwrap();
    assert_eq!(automatic_save(|| world.save("blocked", b"new")).failed.len(), 1);
    assert_eq!(world.text("blocked"), None, "the last thing the user said was Don't Save");
}

#[test]
fn a_held_group_is_retried_as_one_checked_transaction() {
    let world = World::scripted();
    let files = world.files();
    let blocked = world.block("third");
    let paths = ["first", "second", "third"].map(at);
    for name in ["first", "second"] {
        fs::write(world.folder.join("mod").join(name), b"old").unwrap();
    }
    world.find("first", &[FATAL]);
    let group = paths.each_ref().map(|path| (path, b"new".as_slice()));
    assert_eq!(files.write_all(&group, &WriteOptions::default()).unwrap_err().code, ErrorCode::Held);
    assert_eq!(world.saves()["companions"], json!(["second", "third"]));
    assert_eq!(world.save_these(world.decision()).unwrap()["held"], json!(["first"]));
    for name in ["first", "second"] {
        assert_eq!(world.text(name).as_deref(), Some("old"));
        assert_eq!(world.text(&format!("{name}.prev")), None);
    }
    fs::remove_dir(blocked).unwrap();
    assert_eq!(world.save_these(world.decision()).unwrap()["held"], json!([]));
    for path in &paths {
        assert_eq!(world.text(path.relative()).as_deref(), Some("new"));
    }
    // Once per attempt, with the full group passed to the VFS.
    assert_eq!(world.checks.lock().len(), 3);
}

#[test]
fn a_competing_write_during_the_check_invalidates_the_entire_held_pair() {
    let world = World::scripted();
    let data = world.folder.join("mod/a.bdt");
    fs::write(&data, b"old").unwrap();
    world.find("a.bhd", &[FATAL]);
    world.host.shared.update(|checker: &mut Checker| {
        let check = checker.0.clone();
        checker.0 = Arc::new(move |game, path, bytes, split, options| {
            fs::write(&data, b"other writer").unwrap();
            check(game, path, bytes, split, options)
        });
    });
    let failed = world.save_pair(("a.bhd", b"header"), ("a.bdt", b"payload")).failed;
    assert_eq!(failed[0].error.code, ErrorCode::Held);
    let conflict = world.save_these(world.decision()).unwrap_err();
    assert_eq!(conflict.code, ErrorCode::Conflict);
    assert!(conflict.message.contains("save again from the editor"));
    assert_eq!(world.held(), json!(["a.bhd"]));
    assert_eq!(world.text("a.bdt").as_deref(), Some("other writer"));
    assert_eq!((world.text("a.bhd"), world.text("a.bdt.prev")), (None, None));
    world.drop_held();
    assert_eq!(world.save("a.bhd", b"new").failed[0].error.code, ErrorCode::Held);
}

#[test]
fn approving_or_dropping_a_replaced_hold_requires_reviewing_the_new_save() {
    let world = World::scripted();
    world.find("a", &[FATAL]);
    world.save("a", b"old");
    let old = world.decision();
    world.save("a", b"replacement");
    assert_eq!(world.save_these(old.clone()).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.call("game-read/drop-held", old).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.text("a"), None);
    assert_eq!(world.held(), json!(["a"]));

    // The same bytes with a new fatal finding also need review.
    world.find("a", &[("", "S", Fatal, "a different problem")]);
    assert_eq!(world.save_these(world.decision()).unwrap()["held"], json!(["a"]));
    assert_eq!(world.text("a"), None);
    assert_eq!(world.problems(true), ["a: a different problem"]);
    assert!(world.save_held());
    assert_eq!(world.text("a").as_deref(), Some("replacement"));
}

#[test]
fn a_checked_tool_operation_must_rerun_with_matching_input_and_fresh_guards() {
    let world = World::scripted();
    let files = world.files();
    let paths = ["map", "model", "history.json"].map(at);
    world.find("map", &[FATAL]);
    let write = |map: &[u8], timestamp: &[u8]| {
        let review = files.review_write(&paths)?;
        let group = [(&paths[0], map), (&paths[1], b"model".as_slice()), (&paths[2], timestamp)];
        files.write_reviewed(review, &group, &WriteOptions::default())
    };
    assert_eq!(write(b"one", b"1").unwrap_err().code, ErrorCode::Held);
    assert_eq!(world.saves()["retry"], json!(["map"]));
    let approved = world.save_these(world.decision()).unwrap();
    assert_eq!(approved["approved"], json!(["map"]));
    assert_eq!(approved["held"], json!([]));
    assert_eq!((world.text("map"), world.text("model"), world.text("history.json")), (None, None, None));
    assert_eq!(write(b"two", b"2").unwrap_err().code, ErrorCode::Held);
    assert!(world.save_held());
    write(b"two", b"3").unwrap();
    assert_eq!(world.text("map").as_deref(), Some("two"));
    assert_eq!(world.text("history.json").as_deref(), Some("3"));
    assert_eq!(world.saves()["approved"], Value::Null);
    assert_eq!(write(b"two", b"4").unwrap_err().code, ErrorCode::Held);
    world.call("game-read/drop-held", world.decision()).unwrap();
    assert_eq!(write(b"two", b"5").unwrap_err().code, ErrorCode::Held);
}

#[test]
fn create_approvals_survive_another_held_companion_and_are_consumed_on_commit() {
    let world = World::scripted();
    let files = world.files();
    for path in ["first", "second"] {
        world.find(path, &[FATAL]);
    }
    let run = || {
        let first = files.stage_new(&at("first"), b"one")?;
        let second = files.stage_new(&at("second"), b"two")?;
        NewProjectFile::commit_group(vec![first, second], || Ok(()))
    };
    for path in ["first", "second"] {
        assert_eq!(run().unwrap_err().code, ErrorCode::Held);
        assert_eq!(world.held(), json!([path]));
        assert!(world.save_held());
        assert_eq!((world.text("first"), world.text("second")), (None, None));
    }
    assert_eq!(world.saves()["approved"], json!(["first", "second"]));
    run().unwrap();
    assert_eq!(world.saves()["approved"], Value::Null);
    assert_eq!(world.text("first").as_deref(), Some("one"));
    assert_eq!(world.text("second").as_deref(), Some("two"));
}

#[test]
fn approving_a_create_only_save_never_overwrites_a_competing_file() {
    let world = World::scripted();
    let files = world.files();
    world.find("copy", &[FATAL]);
    assert_eq!(files.write_new(&at("copy"), b"ours").unwrap_err().code, ErrorCode::Held);
    fs::write(world.folder.join("mod/copy"), b"theirs").unwrap();
    assert!(world.save_held());
    assert_eq!(world.text("copy").as_deref(), Some("theirs"));
    assert!(files.write_new(&at("copy"), b"ours").is_err());
    assert_eq!(world.text("copy").as_deref(), Some("theirs"));
    assert_eq!(world.text("copy.prev"), None);
    let path = at("copy");
    let review = files.review_write(std::slice::from_ref(&path)).unwrap();
    let write = files.write_reviewed(review, &[(&path, b"ours")], &WriteOptions::default());
    assert_eq!(write.unwrap_err().code, ErrorCode::Held);
    assert_eq!(world.text("copy").as_deref(), Some("theirs"));
    assert_eq!(world.save("copy", b"ours").failed[0].error.code, ErrorCode::Held);
}

/// Another save may have been running when the user pressed the button.
#[test]
fn a_file_that_the_user_was_not_shown_stays_held() {
    let world = World::scripted();
    for path in ["dropped", "Later", "written"] {
        world.find(path, &[FATAL]);
        world.save(path, b"new");
    }
    let answer = world.save_these(json!(["WRITTEN", "unknown"])).unwrap();
    assert_eq!(answer["held"], json!(["dropped", "Later"]));
    let answer = world.call("game-read/drop-held", json!(["dropped", "written"])).unwrap();
    assert_eq!((&answer["held"], &answer["count"]), (&json!(["Later"]), &json!(2)));
    assert_eq!((world.text("dropped"), world.text("Later")), (None, None));
    assert_eq!(world.text("written").as_deref(), Some("new"));
    assert_eq!(world.save_these(json!(["../outside"])).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(world.held(), json!(["Later"]));
}

/// That must not look as if the file was written.
#[test]
fn a_cancel_while_save_anyway_waits_for_another_save_is_an_error() {
    let world = World::scripted();
    world.find("a", &[FATAL]);
    world.save("a", b"a");
    let (is_saving, go_on) = (channel(), channel::<()>());
    let (saving, wait) = (is_saving.0, Mutex::new(go_on.1));
    thread::scope(|scope| {
        let cx = TaskContext::detached(&world.host, Some(world.id));
        scope.spawn(move || {
            let write = move |_: &SaveFiles| {
                saving.send(()).unwrap();
                wait.lock().recv().unwrap();
                Ok(())
            };
            save(&cx, |_| Ok(vec![PendingFile::new("slow", Vec::new(), vec![at("slow")], write)])).unwrap()
        });
        is_saving.1.recv().unwrap();
        // It waits for the end of the other save
        let call = Call { name: "game-read/save-held".to_owned(), project: Some(world.id), args: json!(["a"]) };
        let task = serde_json::from_str(&world.host.call(call).unwrap().into_json().unwrap()).unwrap();
        world.host.shared.tasks().cancel(task).unwrap();
        assert_eq!(world.host.shared.tasks().wait(task).err().unwrap().code, ErrorCode::Cancelled);
        go_on.0.send(()).unwrap();
    });
    assert_eq!((world.held(), world.text("a")), (json!(["a"]), None));
}

struct Edited(DocId);

impl Action for Edited {
    fn apply(&mut self, _: &mut Project, _: bool) -> Result<Changes> {
        Ok(Changes { docs: vec![self.0], ids: ChangedIds::All, reveal: None })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, false)
    }

    fn describe(&self) -> Description {
        Description::new("edit")
    }
}

/// The file on disk then holds what was undone.
#[test]
fn undoing_what_was_saved_anyway_is_unsaved() {
    let world = World::scripted();
    let history = HistoryId { editor: "param", view: 0 };
    let doc =
        world.host.edit_project(world.id, |project| project.open_doc(DocKey::new("test", "a"), UnsavedRule::Differs));
    let doc = doc.unwrap();
    let undo = || world.host.edit_project(world.id, |project| project.undo(history)).unwrap();
    let cx = TaskContext::detached(&world.host, Some(world.id));
    for (path, is_undone_first) in [("a", false), ("b", true)] {
        world.host.edit_project(world.id, |project| project.execute(history, Box::new(Edited(doc)))).unwrap();
        world.find(path, &[FATAL]);
        let files = |_: &Project| Ok(vec![PendingFile::bytes("a", vec![doc], at(path), b"bad".to_vec())]);
        assert_eq!(save(&cx, files).unwrap().failed.len(), 1);
        if is_undone_first {
            undo();
        }
        assert!(world.save_held());
        if !is_undone_first {
            undo();
        }
        assert_eq!(world.text(path).as_deref(), Some("bad"));
        assert!(world.host.read_project(world.id, |project| Ok(project.documents().is_unsaved(doc))).unwrap());
    }
}

#[test]
fn a_check_that_does_not_work_never_costs_the_save() {
    let world = World::scripted();
    for (number, wrong) in [Found::Fails, Found::Panics].into_iter().enumerate() {
        let path = format!("unchecked/{number}");
        world.find(&path, &[("", "R", Fatal, "broken")]);
        world.save(&path, b"held");
        assert_eq!(world.held(), json!([path]));
        world.script.lock().insert(path.clone(), wrong);
        assert_eq!(world.save(&path, b"newer").saved, ["the file"]);
        assert_eq!(logged(&path).last(), Some(&(LogLevel::Warning, LogPriority::Low)));
        // What was held is older than the file now. The C# would still write it over that
        assert!(world.save_held());
        assert_eq!((world.held(), world.text(&path).as_deref()), (json!([]), Some("newer")));
    }
}

#[test]
fn nothing_is_checked_when_the_setting_is_off() {
    let world = World::scripted();
    world.find("a", &[("", "R", Fatal, "broken")]);
    world.save("a", b"held");
    world.settings(|settings| settings.project.Project_Check_Files_On_Save = false);
    assert_eq!(world.save("a", b"newer").saved, ["the file"]);
    assert_eq!((world.saves()["count"].take(), world.checks.lock().len()), (json!(0), 1));
    assert!(world.save_held());
    assert_eq!(world.text("a").as_deref(), Some("newer"));
}

/// A command has the project locked while it waits for the file that is being checked.
#[test]
fn a_query_that_waits_for_the_file_gets_it_after_the_check() {
    let world = World::scripted();
    fs::write(world.folder.join("mod/a"), "old").unwrap();
    let ((checking, is_checking), (go_on, wait)) = (channel(), channel());
    let (checking, wait) = (Mutex::new(checking), Mutex::new(wait));
    let check = move |game: &'static GameReadProfile, path: &str, _: &[u8], _: Option<&[u8]>, _: &ReadOptions| {
        checking.lock().send(()).unwrap();
        wait.lock().recv_timeout(Duration::from_secs(20)).unwrap();
        let mut report = GameReadReport::new(path, game, path);
        report.fatal("R", 0, "broken");
        Ok(vec![GameReadResult { file: String::new(), report }])
    };
    world.host.shared.update(|checker: &mut Checker| *checker = Checker(Arc::new(check)));

    let (done, is_done) = channel();
    let reading = &world;
    thread::scope(|scope| {
        scope.spawn(|| assert_eq!(world.save("a", b"new").failed.len(), 1));
        is_checking.recv_timeout(Duration::from_secs(20)).unwrap();
        scope.spawn(move || {
            let _ = done.send(reading.call("test/read", json!("a")).unwrap());
        });
        // Long enough for the query to have the lock
        assert!(is_done.recv_timeout(Duration::from_millis(300)).is_err());
        go_on.send(()).unwrap();
        assert_eq!(is_done.recv_timeout(Duration::from_secs(20)).unwrap(), "old");
    });
}

#[test]
fn the_page_is_told_with_the_version_of_the_answer() {
    let world = World::scripted();
    world.find("a", &[("", "R", Notice, "odd")]);
    world.save("a", b"x");
    let doc = world.saves()["docs"][0].take();
    let mut version = 0;
    until(|| {
        let events = world.events.lock();
        let mut changed = events.iter().filter_map(|event| match event {
            Event::DocChanged(changed) if json!(changed.docs) == json!([doc]) => Some(changed.version),
            _ => None,
        });
        version = changed.next_back().unwrap_or(0);
        version > 0
    });
    assert_eq!(world.saves()["version"], version);
}

#[test]
fn the_page_is_told_of_a_problem_that_is_gone() {
    let world = World::scripted();
    let fixes: [fn(&World); 2] = [
        |world| world.find("a", &[]),
        |world| world.settings(|settings| settings.project.Project_Check_Files_On_Save = false),
    ];
    for fix in fixes {
        world.find("a", &[("", "R", Wrong, "bad")]);
        world.save("a", b"a");
        world.wait_for_event();
        fix(&world);
        world.save("a", b"a");
        world.wait_for_event();
        assert_eq!(world.saves()["count"], 0);
    }
}

/// Writes a file before the host has the project.
struct WritesEarly;

impl ProjectExtension for WritesEarly {
    fn opened(&self, _: &Arc<Host>, project: &mut Project) -> Result<()> {
        let files = project.parts.get::<ProjectFiles>()?;
        files.write(&at("early.dcx"), &broken_dcx(), &WriteOptions::default()).unwrap_err();
        // Until the thread that tells the page has found no project
        thread::sleep(Duration::from_millis(100));
        Ok(())
    }
}

#[test]
fn a_write_while_the_project_opens_does_not_silence_the_guard() {
    let mut world = World::new(DS3);
    world.host.shared.provide::<dyn ProjectExtension>(Arc::new(WritesEarly));
    let discard = json!({ "project": world.id, "discard": true });
    world.id = serde_json::from_value(world.task("project/reload", None, discard).unwrap()).unwrap();
    assert_eq!(world.held(), json!(["early.dcx"]));
    world.events.lock().clear();
    world.save("late.dcx", &broken_dcx());
    world.wait_for_event();
}

/// Many saves on many threads, with decisions and queries beside them.
#[test]
fn nothing_hangs_and_the_page_ends_up_with_the_truth() {
    let world = World::scripted();
    let paths = ["f0", "f1", "f2", "f3"];
    thread::scope(|scope| {
        for path in paths {
            let world = &world;
            world.find(path, &[FATAL]);
            scope.spawn(move || {
                for step in 0..60 {
                    match step % 5 {
                        0 | 1 => drop(world.save(path, path.as_bytes())),
                        2 => drop(world.save_held()),
                        3 => drop(world.drop_held()),
                        _ => drop(world.rows(true)),
                    }
                }
            });
        }
    });
    until(|| Some(&world.saves()["version"]) == world.told().last().map(|version| json!(version)).as_ref());
}

#[test]
fn the_guard_keeps_neither_the_project_nor_the_program() {
    let world = World::new(DS3);
    let files = world.host.read_project(world.id, |project| Ok(project.parts.get::<ProjectFiles>()?.clone())).unwrap();
    world.task("project/close", None, json!({ "project": world.id })).unwrap();
    // A save on another thread may still have the files
    assert_eq!(files.write(&at("a.dcx"), &broken_dcx(), &WriteOptions::default()).unwrap_err().code, ErrorCode::Held);
    let host = Arc::downgrade(&world.host);
    drop(world);
    until(|| Weak::strong_count(&host) == 0);
    assert!(files.write(&at("a.dcx"), &broken_dcx(), &WriteOptions::default()).is_err());
}
