use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use parking_lot::Mutex;
use sb_contract::event::LoadState;
use sb_contract::services::platform::Platform;
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_core::app_host::page::{Beat, Remedy, Watchdog, Window, SILENCE};
use sb_core::app_host::testing::{auto_save, start_in, PlatformAnswer, ScriptedPlatform};
use sb_core::app_host::{self, crash, log, page};
use sb_edit::{is_automatic_save, save, DocKey, Edit, PendingFile, UnsavedRule};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Settings;
use serde_json::{json, Value};

const HISTORY: HistoryId = HistoryId { editor: "test", view: 0 };

#[test]
fn bindings() {
    assert_bindings("sb-core/app_host", app_host::register);
}

struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = env::temp_dir().join(format!("sb-core-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst)));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// Adds a project to the list.
    fn project(&self, number: u32, name: &str, more: Value) -> String {
        let guid = format!("00000000-0000-0000-0000-{number:012}");
        let (project, game) = (self.0.join(name), self.0.join("game"));
        for folder in [&project, &game, &self.0.join("Projects")] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(project.join("note.txt"), "1").unwrap();
        let mut descriptor = json!({
            "ProjectGUID": guid, "ProjectName": name, "ProjectPath": project, "DataPath": game, "ProjectType": 2,
            "FromTheFuture": { "a": 1.0 },
        });
        descriptor.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        fs::write(self.descriptor_file(&guid), descriptor.to_string()).unwrap();
        guid
    }

    fn descriptor_file(&self, guid: &str) -> PathBuf {
        self.0.join(format!("Projects/{guid}.json"))
    }

    fn descriptor(&self, guid: &str) -> Value {
        serde_json::from_slice(&fs::read(self.descriptor_file(guid)).unwrap()).unwrap()
    }

    fn note(&self, project: &str) -> String {
        fs::read_to_string(self.0.join(project).join("note.txt")).unwrap()
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A number in a file.
struct Note {
    doc: DocId,
    value: i32,
}
impl Part for Note {}

struct SetNote {
    value: i32,
}

impl Action for SetNote {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let note = project.parts.get_mut::<Note>()?;
        std::mem::swap(&mut note.value, &mut self.value);
        Ok(Changes { docs: vec![note.doc], ids: ChangedIds::All, reveal: None })
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, false)
    }
    fn describe(&self) -> Description {
        Description::new("set")
    }
}

#[derive(Default)]
struct Behaviour {
    load_fails: AtomicBool,
    load_panics: AtomicBool,
    /// `load` waits until this is false or it is cancelled.
    load_waits: AtomicBool,
    unsaved_panics: AtomicBool,
    save_fails: AtomicBool,
    save_waits: AtomicBool,
    /// `save` waits before it begins.
    save_is_late: AtomicBool,
    save_warns: AtomicBool,
    saves: AtomicU32,
    /// Of each file that was written, whether the program saved it by itself.
    automatic: Mutex<Vec<bool>>,
    unloaded: AtomicU32,
}

struct NoteEditor(Arc<Behaviour>, &'static str);

impl Editor for NoteEditor {
    fn id(&self) -> &'static str {
        self.1
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn load(&self, cx: &TaskContext) -> Result<()> {
        let path = VfsPath::new("note.txt")?;
        let files = cx.read(|project| Ok(project.parts.get::<ProjectFiles>()?.clone()))?;
        let value = String::from_utf8_lossy(&files.fs().read(&path)?).parse().unwrap();
        cx.edit(|project| {
            let doc = project.open_doc(DocKey::new("test", "note"), UnsavedRule::Differs)?;
            project.parts.insert(Note { doc, value });
            Ok(())
        })?;
        while self.0.load_waits.load(SeqCst) {
            cx.check()?;
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!self.0.load_panics.load(SeqCst), "a panic while loading");
        match self.0.load_fails.load(SeqCst) {
            true => Err(AppError::invalid("damaged")),
            false => Ok(()),
        }
    }
    fn unload(&self, project: &mut Project) {
        self.0.unloaded.fetch_add(1, SeqCst);
        project.parts.remove::<Note>();
    }
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        assert!(!self.0.unsaved_panics.load(SeqCst), "a panic while asking");
        let unsaved = project.documents().unsaved("test");
        unsaved
            .map(|(doc, key)| UnsavedFile { editor: self.1.into(), name: key.name().into(), doc: Some(doc) })
            .collect()
    }
    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        let behaviour = self.0.clone();
        behaviour.saves.fetch_add(1, SeqCst);
        while behaviour.save_is_late.load(SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        save(cx, |project| {
            let Ok(note) = project.parts.get::<Note>() else { return Ok(Vec::new()) };
            let path = VfsPath::new("note.txt")?;
            let text = note.value.to_string();
            Ok(vec![PendingFile::new("note", vec![note.doc], vec![path.clone()], move |files| {
                while behaviour.save_waits.load(SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                if behaviour.save_fails.load(SeqCst) {
                    return Err(AppError::new(ErrorCode::Io, "The disk is full"));
                }
                if behaviour.save_warns.load(SeqCst) {
                    files.warn("a warning of the save");
                }
                behaviour.automatic.lock().push(is_automatic_save());
                files.write(&path, text.as_bytes())
            })])
        })
    }
    fn mark_unsaved(&self, project: &mut Project) {
        if let Ok(doc) = project.parts.get::<Note>().map(|note| note.doc) {
            project.mark_unsaved(doc);
        }
    }
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        match command {
            ["set", value] => {
                let value = value.parse().map_err(|_| AppError::invalid("no number"))?;
                project.execute(HISTORY, Box::new(SetNote { value })).map(drop)
            }
            _ => Err(AppError::unsupported("no such link")),
        }
    }
}

struct OtherEditor;
impl Editor for OtherEditor {
    fn id(&self) -> &'static str {
        "text"
    }
    fn available(&self, descriptor: &Descriptor) -> Availability {
        match descriptor.enable_text_editor {
            true => Availability::Available,
            false => Availability::Off,
        }
    }
}

/// The open projects, and the selected one.
type Change = (Vec<(u32, LoadState)>, Option<u32>);

struct Program {
    host: Arc<Host>,
    behaviour: Arc<Behaviour>,
    events: Arc<Mutex<Vec<Event>>>,
    platform: Arc<ScriptedPlatform>,
}

fn start(folder: &TempFolder) -> Program {
    start_with(folder, "test")
}

fn start_with(folder: &TempFolder, editor: &'static str) -> Program {
    log::init();
    let behaviour = Arc::new(Behaviour::default());
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    registry.module("sb-core/app_host", app_host::register);
    registry.module("test/commands", |r| {
        r.edit("test/set", |project, value: i32| project.execute(HISTORY, Box::new(SetNote { value })).map(drop));
        r.query("test/get", |project, (): ()| Ok(project.parts.get::<Note>()?.value));
        r.edit("test/panic", |_, (): ()| -> Result<()> { panic!("a panic in a command") });
        r.task("test/wait", |cx, (): ()| -> Result<()> {
            loop {
                cx.read(|_| Ok(()))?;
                thread::sleep(Duration::from_millis(5));
            }
        });
    });
    registry.editor(Arc::new(NoteEditor(behaviour.clone(), editor)));
    registry.editor(Arc::new(OtherEditor));
    let host = Host::new(Shared::default(), registry);
    let platform = Arc::new(ScriptedPlatform::default());
    host.shared.provide::<dyn Platform>(platform.clone());
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    host.subscribe(Arc::new(move |event: &Event| sink.lock().push(event.clone())));
    start_in(&host, &folder.0).unwrap();
    Program { host, behaviour, events, platform }
}

impl Program {
    fn call(&self, name: &str, project: Option<ProjectId>, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project, args })?.into_json()?;
        Ok(serde_json::from_str(&answer)?)
    }

    fn start_task(&self, name: &str, project: Option<ProjectId>, args: Value) -> TaskId {
        serde_json::from_value(self.call(name, project, args).unwrap()).unwrap()
    }

    fn wait(&self, task: TaskId) -> Result<Value> {
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    fn task(&self, name: &str, project: Option<ProjectId>, args: Value) -> Result<Value> {
        self.wait(self.start_task(name, project, args))
    }

    fn open(&self, guid: &str) -> Result<ProjectId> {
        Ok(serde_json::from_value(self.task("project/open", None, json!({ "guid": guid }))?)?)
    }

    fn list(&self) -> Value {
        self.call("project/list", None, Value::Null).unwrap()
    }

    fn set(&self, project: ProjectId, value: i32) {
        self.call("test/set", Some(project), json!(value)).unwrap();
    }

    fn get(&self, project: ProjectId) -> Result<Value> {
        self.call("test/get", Some(project), Value::Null)
    }

    fn unsaved(&self, project: ProjectId) -> Value {
        self.call("files/unsaved", Some(project), Value::Null).unwrap()["files"].clone()
    }

    /// The open projects and the selected one of each event since the last time.
    fn changes(&self) -> Vec<Change> {
        let events = std::mem::take(&mut *self.events.lock());
        let changes = events.into_iter().filter_map(|event| match event {
            Event::ProjectsChanged(changed) => {
                let open = changed.open.iter().map(|open| (open.id.0, open.state)).collect();
                Some((open, changed.selected.map(|id| id.0)))
            }
            _ => None,
        });
        let mut changes: Vec<_> = changes.collect();
        changes.dedup();
        changes
    }
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    result.unwrap_err().code
}

/// The log is one for all tests.
fn was_logged(text: &str) -> bool {
    log::lines(0).iter().any(|line| line.text.contains(text))
}

fn until(mut what: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !what() {
        assert!(Instant::now() < end, "it takes too long");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_project_is_opened_edited_saved_and_closed() {
    let folder = TempFolder::new();
    let a = folder.project(1, "a", json!({}));
    let b = folder.project(2, "b", json!({ "AutoSelect": true }));
    let program = start(&folder);
    let list = program.list();
    assert_eq!(list["projects"][0]["configuration"]["name"], "a");
    assert_eq!((&list["projects"][1]["autoLoad"], &list["projects"][1]["gameFolder"]), (&json!(true), &json!("DS1")));
    assert_eq!((&list["open"], &list["selected"], &list["loading"]), (&json!([]), &Value::Null, &Value::Null));

    program.changes();
    let id = program.open(&a).unwrap();
    let (loading, loaded) = (vec![(id.0, LoadState::Loading)], vec![(id.0, LoadState::Loaded)]);
    assert_eq!(program.changes(), [(vec![], None), (loading, None), (loaded, Some(id.0))]);
    assert_eq!(program.open(&a).unwrap(), id, "it is open already");
    assert_eq!(program.list()["projects"][0]["open"], json!(id));

    // The one that was opened last is opened at the next start
    app_host::save_state(&program.host.shared);
    assert_eq!(
        (&folder.descriptor(&a)["AutoSelect"], &folder.descriptor(&b)["AutoSelect"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(folder.descriptor(&a)["FromTheFuture"], json!({ "a": 1.0 }));

    program.set(id, 5);
    assert_eq!(program.unsaved(id)[0]["name"], "note");
    let refused = program.task("project/close", None, json!({ "project": id })).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Refused);
    assert!(refused.message.contains("note") && refused.message.contains("\"a\""), "{refused}");
    assert_eq!(program.get(id).unwrap(), 5);
    assert_eq!(code(program.task("project/reload", None, json!({ "project": id }))), ErrorCode::Refused);

    let report = program.task("files/save-all", Some(id), Value::Null).unwrap();
    assert_eq!(report["saved"], json!(["note"]));
    assert_eq!((folder.note("a"), program.unsaved(id)), ("5".to_owned(), json!([])));

    // An unsaved value is dropped when the user says so
    program.set(id, 6);
    let new = program.task("project/reload", None, json!({ "project": id, "discard": true })).unwrap();
    let new: ProjectId = serde_json::from_value(new).unwrap();
    assert_ne!(new, id);
    assert_eq!((program.get(new).unwrap(), code(program.get(id))), (json!(5), ErrorCode::NotFound));

    // Two at once: the other one takes the place of the closed one
    let other = program.open(&b).unwrap();
    assert_eq!(program.list()["selected"], json!(other));
    program.call("project/select", None, json!({ "project": new })).unwrap();
    assert_eq!(program.list()["projects"][0]["autoLoad"], true);
    program.task("project/close", None, json!({ "project": new })).unwrap();
    let list = program.list();
    assert_eq!((&list["selected"], &list["projects"][1]["autoLoad"]), (&json!(other), &json!(true)));
    assert_eq!(code(program.task("project/close", None, json!({ "project": new }))), ErrorCode::NotFound);
    assert_eq!(code(program.call("project/select", None, json!({ "project": new }))), ErrorCode::NotFound);
    assert_eq!(code(program.open("nothing")), ErrorCode::NotFound);
}

#[test]
fn project_load_log_is_optional_and_flushed_while_a_loader_runs() {
    let folder = TempFolder::new();
    let first = folder.project(1, "before", json!({}));
    let second = folder.project(2, "active", json!({}));
    let third = folder.project(3, "after", json!({}));
    let path = folder.0.join("project_load_log.txt");
    let program = start(&folder);
    program.open(&first).unwrap();
    assert!(!path.exists());
    program.host.shared.update(|s: &mut Settings| s.program.Logger_Enable_Project_Load_Log = true);
    program.behaviour.load_waits.store(true, SeqCst);
    let task = program.start_task("project/open", None, json!({ "guid": second }));
    until(|| {
        let log = fs::read_to_string(&path).unwrap_or_default();
        log.contains("active: test: start") && log.contains("memory sample")
    });
    program.behaviour.load_waits.store(false, SeqCst);
    program.wait(task).unwrap();
    let log = fs::read_to_string(&path).unwrap();
    assert!(log.starts_with("Smithbox ") && !log.contains("before:"));
    assert!(log.contains("active: test: done (ok)"));
    assert!(log.contains("active: project: done (ok)"));
    program.host.shared.update(|s: &mut Settings| s.program.Logger_Enable_Project_Load_Log = false);
    program.open(&third).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("after:"));
}

#[test]
fn project_load_log_does_not_block_loads_or_hide_failures() {
    let folder = TempFolder::new();
    let one = folder.project(1, "one", json!({}));
    let bad = folder.project(2, "bad", json!({ "DataPath": folder.0.join("missing") }));
    let path = folder.0.join("project_load_log.txt");
    fs::create_dir(&path).unwrap();
    let program = start(&folder);
    program.host.shared.update(|s: &mut Settings| s.program.Logger_Enable_Project_Load_Log = true);
    program.open(&one).unwrap();
    assert!(path.is_dir());
    fs::rename(&path, folder.0.join("folder")).unwrap();
    let program = start(&folder);
    program.host.shared.update(|s: &mut Settings| s.program.Logger_Enable_Project_Load_Log = true);
    assert!(program.open(&bad).is_err());
    program.behaviour.load_fails.store(true, SeqCst);
    program.open(&one).unwrap();
    let log = fs::read_to_string(path).unwrap();
    assert!(log.contains("bad: project: failed") && log.contains("one: test: failed"), "{log}");
}

#[test]
fn a_project_that_cannot_be_opened_changes_nothing() {
    let folder = TempFolder::new();
    let a = folder.project(1, "a", json!({}));
    let bad = folder.project(2, "bad", json!({ "DataPath": folder.0.join("nowhere") }));
    let program = start(&folder);
    let id = program.open(&a).unwrap();
    let error = program.open(&bad).unwrap_err();
    assert!(error.message.contains("nowhere"), "{error}");
    let list = program.list();
    assert_eq!((&list["selected"], &list["loading"]), (&json!(id), &Value::Null));
    assert_eq!(list["open"].as_array().unwrap().len(), 1);

    // Nor does a reload, as long as that shows before the project is closed
    fs::rename(folder.0.join("game"), folder.0.join("moved")).unwrap();
    assert!(program.task("project/reload", None, json!({ "project": id })).is_err());
    assert_eq!(program.get(id).unwrap(), 1);
}

#[test]
fn an_editor_that_fails_to_load_is_unavailable() {
    let folder = TempFolder::new();
    let a = folder.project(1, "a", json!({}));
    let both = folder.project(2, "both", json!({ "EnableTextEditor": true }));
    let program = start(&folder);
    for (guid, panics) in [(&a, false), (&a, true), (&both, true)] {
        program.behaviour.load_fails.store(!panics, SeqCst);
        program.behaviour.load_panics.store(panics, SeqCst);
        let id = program.open(guid).unwrap();
        let editors = program.call("project/editors", Some(id), Value::Null).unwrap();
        assert_eq!(editors[0]["state"]["kind"], "Failed");
        assert_eq!(editors[0]["state"]["error"]["code"], if panics { "Internal" } else { "Invalid" });
        assert_eq!(editors[1]["state"], if guid == &both { json!({ "kind": "Loaded" }) } else { Value::Null });
        assert_eq!(code(program.get(id)), ErrorCode::NotLoaded, "what it had loaded is gone");
        assert_eq!(code(program.call("project/navigate", Some(id), json!("test/set/1"))), ErrorCode::NotLoaded);
        program.task("project/close", None, json!({ "project": id })).unwrap();
    }
}

/// Notes whether the files and the data of the editor were there.
struct Extra(Arc<Mutex<Vec<(bool, bool)>>>);
impl Part for Extra {}
impl ProjectExtension for Extra {
    fn opened(&self, _: &Arc<Host>, project: &mut Project) -> Result<()> {
        self.0.lock().push((project.parts.get::<ProjectFiles>().is_ok(), project.parts.get::<Note>().is_ok()));
        project.parts.insert(Extra(self.0.clone()));
        Ok(())
    }
}

struct BadExtra(bool);
impl ProjectExtension for BadExtra {
    fn opened(&self, _: &Arc<Host>, _: &mut Project) -> Result<()> {
        assert!(!self.0, "a panic in an extension");
        Err(AppError::invalid("an extension that fails"))
    }
}

#[test]
fn a_crate_without_an_editor_adds_to_each_project() {
    let folder = TempFolder::new();
    let (a, b) = (folder.project(1, "a", json!({})), folder.project(2, "b", json!({})));
    let program = start(&folder);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let shared = &program.host.shared;
    shared.provide::<dyn ProjectExtension>(Arc::new(BadExtra(true)));
    shared.provide::<dyn ProjectExtension>(Arc::new(BadExtra(false)));
    shared.provide::<dyn ProjectExtension>(Arc::new(Extra(seen.clone())));
    for guid in [&a, &b] {
        let id = program.open(guid).unwrap();
        assert_eq!(program.get(id).unwrap(), 1);
        program.host.read_project(id, |project| project.parts.get::<Extra>().map(drop)).unwrap();
    }
    assert_eq!(*seen.lock(), [(true, false); 2], "after the files, before the editors");
    let missing = "A part of Smithbox is missing in this project: ";
    assert!(was_logged(&format!("{missing}an extension that fails")) && was_logged(&format!("{missing}It crashed")));
}

#[test]
fn loading_can_be_stopped() {
    let folder = TempFolder::new();
    let one = folder.project(1, "one", json!({}));
    let both = folder.project(2, "both", json!({ "EnableTextEditor": true }));
    let program = start(&folder);
    program.behaviour.load_waits.store(true, SeqCst);
    for guid in [&one, &both] {
        for cancels in [true, false] {
            let task = program.start_task("project/open", None, json!({ "guid": guid }));
            until(|| program.list()["open"] != json!([]));
            assert_eq!(program.list()["loading"], json!(guid));
            let id = program.list()["open"][0]["id"].clone();
            assert_eq!(code(program.call("project/select", None, json!({ "project": id }))), ErrorCode::Refused);
            if cancels {
                program.call("task/cancel", None, json!({ "task": task })).unwrap();
            } else {
                program.task("project/close", None, json!({ "project": id })).unwrap();
            }
            assert_eq!(code(program.wait(task)), ErrorCode::Cancelled);
            let list = program.list();
            assert_eq!((&list["open"], &list["selected"], &list["loading"]), (&json!([]), &Value::Null, &Value::Null));
            assert_eq!(program.host.projects(), []);
        }
    }
}

#[test]
fn a_panic_in_a_command_leaves_the_project_usable() {
    let folder = TempFolder::new();
    let program = start(&folder);
    let guid = folder.project(1, "a", json!({}));
    start_in(&program.host, &folder.0).unwrap();
    let id = program.open(&guid).unwrap();
    assert_eq!(code(program.call("test/panic", Some(id), Value::Null)), ErrorCode::Internal);
    assert_eq!(program.unsaved(id)[0]["name"], "note", "nobody knows what the command did");
    program.set(id, 3);
    program.task("files/save", Some(id), json!({ "editor": "test", "scope": { "kind": "All" } })).unwrap();
    assert_eq!(folder.note("a"), "3");
}

#[test]
fn a_task_ends_with_its_project() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&guid).unwrap();
    let task = program.start_task("test/wait", Some(id), Value::Null);
    program.task("project/close", None, json!({ "project": id })).unwrap();
    assert_eq!(code(program.wait(task)), ErrorCode::Cancelled);
}

#[test]
fn closing_waits_for_a_running_save() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&guid).unwrap();
    program.set(id, 7);
    program.behaviour.save_waits.store(true, SeqCst);
    let saving = program.start_task("files/save-all", Some(id), Value::Null);
    until(|| program.call("files/unsaved", Some(id), Value::Null).unwrap()["saving"] == true);
    let closing = program.start_task("project/close", None, json!({ "project": id }));
    thread::sleep(Duration::from_millis(50));
    assert!(program.host.is_open(id));
    program.behaviour.save_waits.store(false, SeqCst);
    // Nothing is unsaved after it, so it isn't refused
    program.wait(closing).unwrap();
    program.wait(saving).unwrap();
    assert_eq!(folder.note("a"), "7");
}

#[test]
fn what_cannot_be_asked_or_saved_stays() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&guid).unwrap();
    program.behaviour.unsaved_panics.store(true, SeqCst);
    assert_eq!(code(program.task("project/close", None, json!({ "project": id }))), ErrorCode::Refused);
    program.behaviour.unsaved_panics.store(false, SeqCst);

    program.set(id, 2);
    program.behaviour.save_fails.store(true, SeqCst);
    let report = program.task("files/save-all", Some(id), Value::Null).unwrap();
    assert_eq!(report["failed"][0]["error"]["message"], "The disk is full");
    assert_eq!(folder.note("a"), "1");
    assert_eq!(code(program.task("app/exit", None, json!({}))), ErrorCode::Refused);
    assert!(program.host.is_open(id));
}

#[test]
fn the_configuration_of_a_project_is_changed() {
    let folder = TempFolder::new();
    let a = folder.project(1, "a", json!({ "PinnedParams": ["NpcParam"] }));
    let program = start(&folder);
    let id = program.open(&a).unwrap();
    let mut configuration = program.list()["projects"][0]["configuration"].clone();
    assert_eq!(configuration["editors"], json!(["projectile", "facegen"]), "on when the file has no switch");

    configuration["name"] = json!(" new ");
    configuration["editors"] = json!(["param"]);
    program.task("project/save-descriptor", None, configuration.clone()).unwrap();
    let saved = folder.descriptor(&a);
    assert_eq!((&saved["ProjectName"], &saved["EnableParamEditor"]), (&json!("new"), &json!(true)));
    assert_eq!((&saved["EnableFaceGenEditor"], &saved["FromTheFuture"]), (&json!(false), &json!({ "a": 1.0 })));
    assert_eq!(program.list()["open"][0]["name"], "new");

    for (key, wrong) in [("dataPath", json!("/nowhere")), ("name", json!(" ")), ("editors", json!(["nothing"]))] {
        let mut wrong_one = configuration.clone();
        wrong_one[key] = wrong;
        assert_eq!(code(program.task("project/save-descriptor", None, wrong_one)), ErrorCode::Invalid, "{key}");
    }
    assert_eq!(folder.descriptor(&a)["ProjectName"], "new");

    // Pins are changed in edits, and follow later
    program
        .host
        .edit_project(id, |project| {
            app_host::edit_descriptor(project, |descriptor| descriptor.pinned_params.push("SpEffect".to_owned()))?;
            assert_eq!(app_host::descriptor(project)?.pinned_params, ["NpcParam", "SpEffect"]);
            Ok(())
        })
        .unwrap();
    app_host::save_state(&program.host.shared);
    assert_eq!(folder.descriptor(&a)["PinnedParams"], json!(["NpcParam", "SpEffect"]));
}

#[test]
fn a_removed_project_keeps_its_folder() {
    let folder = TempFolder::new();
    let a = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&a).unwrap();
    program.set(id, 2);
    assert_eq!(code(program.task("project/remove", None, json!({ "guid": a }))), ErrorCode::Refused);
    assert!(folder.descriptor_file(&a).exists());
    program.task("project/remove", None, json!({ "guid": a, "discard": true })).unwrap();
    app_host::save_state(&program.host.shared);
    assert!(!folder.descriptor_file(&a).exists());
    assert_eq!((folder.note("a").as_str(), &program.list()["projects"]), ("1", &json!([])));

    // A new one, as ed-project makes it
    let template = Descriptor {
        project_name: " n ".to_owned(),
        project_path: folder.0.join("a").display().to_string(),
        data_path: folder.0.join("game").display().to_string(),
        ..Descriptor::default()
    };
    let made = app_host::create(&TaskContext::detached(&program.host, None), &template).unwrap();
    assert_eq!(folder.descriptor(&made.project_guid)["ProjectName"], "n");
    program.open(&made.project_guid).unwrap();
}

#[test]
fn links_go_to_their_editor() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&guid).unwrap();
    let go = |link: &str| program.call("project/navigate", Some(id), json!(link));
    go("test/set/9").unwrap();
    assert_eq!(program.get(id).unwrap(), 9);
    go("project").unwrap();
    for (link, expected) in [
        ("nothing/a", ErrorCode::Invalid),
        ("test/other", ErrorCode::Unsupported),
        ("text/select", ErrorCode::NotLoaded),
        ("map/load/m10", ErrorCode::Unsupported),
        ("", ErrorCode::Invalid),
    ] {
        assert_eq!(code(go(link)), expected, "{link}");
    }
    let events = program.events.lock();
    let links = events.iter().filter_map(|event| match event {
        Event::Navigate(link) => Some(link.command.as_str()),
        _ => None,
    });
    assert_eq!(links.collect::<Vec<_>>(), ["test/set/9", "project"], "one that fails shows nothing");
}

#[test]
fn the_shown_editor_is_saved_by_itself() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({ "EnableParamEditor": true }));
    let program = start_with(&folder, "param");
    let id = program.open(&guid).unwrap();
    program.set(id, 4);
    program.call("project/editor-shown", Some(id), json!({ "editor": "param" })).unwrap();
    let allow = |allow| {
        let set = |settings: &mut Settings| settings.param_editor.ParamEditor_Allow_Automatic_Save = allow;
        program.host.shared.update(set);
    };
    allow(false);
    auto_save(&program.host);
    assert_eq!(folder.note("a"), "1");
    allow(true);
    auto_save(&program.host);
    assert_eq!((folder.note("a"), program.unsaved(id)), ("4".to_owned(), json!([])));

    program.set(id, 5);
    program.behaviour.save_fails.store(true, SeqCst);
    auto_save(&program.host);
    assert!(!is_automatic_save(), "the mark ends with a save that fails");
    program.behaviour.save_fails.store(false, SeqCst);
    program.task("files/save-all", Some(id), Value::Null).unwrap();
    assert_eq!(folder.note("a"), "5");
    assert_eq!(*program.behaviour.automatic.lock(), [true, false]);
}

#[test]
fn a_project_closed_before_an_automatic_save_is_no_failure() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({ "EnableParamEditor": true }));
    let program = start_with(&folder, "param");
    let id = program.open(&guid).unwrap();
    program.set(id, 4);
    program.call("project/editor-shown", Some(id), json!({ "editor": "param" })).unwrap();
    program.behaviour.save_is_late.store(true, SeqCst);
    thread::scope(|scope| {
        let saving = scope.spawn(|| auto_save(&program.host));
        until(|| program.behaviour.saves.load(SeqCst) == 1);
        program.task("project/close", None, json!({ "project": id, "discard": true })).unwrap();
        program.behaviour.save_is_late.store(false, SeqCst);
        saving.join().unwrap();
    });
    assert_eq!(folder.note("a"), "1");
    assert!(!was_logged("Auto-save failed."));

    // What a save has to say is said here too
    let id = program.open(&guid).unwrap();
    program.set(id, 4);
    program.call("project/editor-shown", Some(id), json!({ "editor": "param" })).unwrap();
    program.behaviour.save_warns.store(true, SeqCst);
    auto_save(&program.host);
    assert!(was_logged("a warning of the save"));
}

#[test]
fn a_project_that_just_closed_is_opened_anew() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&guid).unwrap();
    // As far as closing gets before the list is changed
    program.host.close_project(id, |_| Ok(())).unwrap();
    let new = program.open(&guid).unwrap();
    assert_ne!(new, id);
    assert_eq!(program.get(new).unwrap(), 1);
    let list = program.list();
    assert_eq!((list["open"].as_array().unwrap().len(), &list["selected"]), (1, &json!(new)));
}

#[test]
fn only_the_shown_editor_is_saved_by_itself() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let id = program.open(&guid).unwrap();
    program.set(id, 4);
    auto_save(&program.host);
    // `test` isn't among the editors of `PerformAutoSave`
    program.call("project/editor-shown", Some(id), json!({ "editor": "test" })).unwrap();
    auto_save(&program.host);
    assert_eq!(folder.note("a"), "1");
    assert_eq!(code(program.call("project/editor-shown", Some(id), json!({ "editor": "x" }))), ErrorCode::Invalid);
}

struct Closed(AtomicU32);
impl Window for Closed {
    fn close(&self) {
        self.0.fetch_add(1, SeqCst);
    }
}

#[test]
fn the_program_closes_without_a_page() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({}));
    let program = start(&folder);
    let window = Arc::new(Closed(AtomicU32::new(0)));
    program.host.shared.provide::<dyn Window>(window.clone());
    let id = program.open(&guid).unwrap();
    program.set(id, 2);
    let yes = |yes| program.platform.answer(PlatformAnswer::Confirm { yes });
    let asked = |count| {
        let mut calls = Vec::new();
        until(|| false_or(&program, &mut calls, count));
        calls
    };

    // Neither saved nor dropped: it stays open
    yes(false);
    yes(false);
    page::request_close(&program.host);
    let calls = asked(2);
    assert!(calls[0].starts_with("confirm There are unsaved changes") && calls[0].ends_with("note"), "{calls:?}");
    thread::sleep(Duration::from_millis(50));
    assert_eq!((window.0.load(SeqCst), program.host.is_open(id)), (0, true));

    // Saving fails once
    program.behaviour.save_fails.store(true, SeqCst);
    yes(true);
    yes(false);
    yes(false);
    page::request_close(&program.host);
    assert_eq!(asked(3).len(), 3);
    thread::sleep(Duration::from_millis(50));
    program.behaviour.save_fails.store(false, SeqCst);
    yes(true);
    page::request_close(&program.host);
    until(|| window.0.load(SeqCst) == 1);
    assert_eq!((folder.note("a").as_str(), program.host.projects()), ("2", vec![]));

    // A page that answers is asked instead
    program.call("page/alive", None, json!({ "visible": true })).unwrap();
    page::request_close(&program.host);
    assert!(program.events.lock().contains(&Event::CloseRequested));
    assert_eq!(window.0.load(SeqCst), 1);
    program.task("app/exit", None, json!({})).unwrap();
    assert_eq!(window.0.load(SeqCst), 2);
}

fn false_or(program: &Program, calls: &mut Vec<String>, count: usize) -> bool {
    calls.extend(program.platform.take_calls());
    calls.len() >= count
}

#[test]
fn a_silent_page_is_replaced_step_by_step() {
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    let beat = |seconds, visible| Some(Beat { at: at(seconds), visible });
    // Asked every two seconds, with the last beat at that time
    let run = |last: Option<Beat>, from: u64, to: u64, dog: &mut Watchdog| {
        let seconds = (from..=to).step_by(2);
        seconds.filter_map(|now| Some((now, dog.check(at(now), last, false)?))).collect::<Vec<_>>()
    };

    let mut dog = Watchdog::new(start);
    assert_eq!(run(None, 0, 100, &mut dog), [], "it never said anything");
    let steps = run(beat(100, true), 102, 164, &mut dog);
    assert_eq!(steps, [(116, Remedy::Reload), (132, Remedy::Recreate), (148, Remedy::Ask), (164, Remedy::Reload)]);
    assert_eq!(SILENCE.as_secs(), 15);

    // A new page came after the first remedy
    let mut dog = Watchdog::new(start);
    assert_eq!(run(beat(1, true), 2, 16, &mut dog), [(16, Remedy::Reload)]);
    assert_eq!(run(beat(18, true), 18, 34, &mut dog), [(34, Remedy::Reload)]);

    // Closing the window asks a page that may answer. The timers of a hidden one are slow
    let recent = |visible, now| beat(100, visible).unwrap().is_recent(at(now));
    assert_eq!((recent(true, 105), recent(true, 106)), (true, false));
    assert_eq!((recent(false, 165), recent(false, 170)), (true, false));

    // Hidden, minimised, or the computer slept
    let mut dog = Watchdog::new(start);
    assert_eq!(run(beat(1, false), 2, 100, &mut dog), []);
    let mut dog = Watchdog::new(start);
    assert!((2..100).step_by(2).all(|now| dog.check(at(now), beat(1, true), true).is_none()));
    let mut dog = Watchdog::new(start);
    dog.check(at(2), beat(2, true), false);
    assert_eq!(dog.check(at(5000), beat(2, true), false), None);

    let mut dog = Watchdog::new(start);
    assert_eq!(dog.failed(at(1), false), Remedy::Reload);
    assert_eq!(Watchdog::new(start).failed(at(1), true), Remedy::Recreate);
}

#[test]
fn the_layout_and_the_log_are_kept() {
    let folder = TempFolder::new();
    let program = start(&folder);
    assert_eq!(program.call("page/layout", None, Value::Null).unwrap(), Value::Null);
    let layout = r#"{ "param": [1, 2] }"#;
    program.call("page/save-layout", None, json!(layout)).unwrap();
    assert_eq!(code(program.call("page/save-layout", None, json!("{"))), ErrorCode::Invalid);
    fs::write(folder.0.join("Configuration/tauri-settings.json"), r#"{ "Other": 1 }"#).unwrap();
    app_host::remember_place(&program.host.shared, "game", &folder.0.join("eldenring.exe"));
    app_host::save_state(&program.host.shared);

    let program = start(&folder);
    assert_eq!(program.call("page/layout", None, Value::Null).unwrap(), json!(layout));
    assert_eq!(app_host::place(&program.host.shared, "game"), Some(folder.0.clone()));
    let settings = fs::read_to_string(folder.0.join("Configuration/tauri-settings.json")).unwrap();
    assert!(settings.contains("\"Other\": 1"));

    // A damaged file is copied before it is written again
    fs::write(folder.0.join("Configuration/tauri-layout.json"), "{ half").unwrap();
    let program = start(&folder);
    assert_eq!(program.call("page/layout", None, Value::Null).unwrap(), Value::Null);
    assert!(folder.0.join("Configuration/tauri-layout.json.bak").exists());

    let last = log::lines(0).last().map_or(0, |line| line.number);
    tracing::warn!(target: "sb_test", count = 2, details = "at a", priority = "high", "a warning {}", 1);
    tracing::info!(target: "somewhere_else", "not ours");
    tracing::debug!(target: "sb_test", "a detail");
    let lines = program.call("log/lines", None, json!({ "after": last })).unwrap();
    let lines: Vec<_> = lines.as_array().unwrap().iter().filter(|line| line["source"] == "sb_test").collect();
    assert_eq!(lines.len(), 2);
    assert_eq!((&lines[0]["text"], &lines[0]["details"]), (&json!("a warning 1 count=2"), &json!("at a")));
    assert_eq!((&lines[0]["level"], &lines[0]["priority"]), (&json!("Warning"), &json!("High")));
    assert_eq!(lines[1]["priority"], "Low");
    until(|| program.events.lock().iter().any(|e| matches!(e, Event::Log(line) if line.text == "a detail")));
    assert!(!was_logged("not ours"));
}

/// Two projects at once: whatever comes in between, a value that was taken is in the file once its project is closed.
#[test]
fn nothing_is_lost_when_all_happens_at_once() {
    let folder = TempFolder::new();
    let guids = [folder.project(1, "a", json!({})), folder.project(2, "b", json!({}))];
    let program = start(&folder);
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let workers = guids.iter().zip(["a", "b"]).map(|(guid, name)| {
            let program = &program;
            let folder = &folder;
            scope.spawn(move || {
                let mut last = 1;
                for round in 0..8 {
                    let id = program.open(guid).unwrap();
                    assert_eq!(program.get(id).unwrap(), last, "{name} in round {round}");
                    let saving = program.start_task("files/save-all", Some(id), Value::Null);
                    let mut closing = program.start_task("project/close", None, json!({ "project": id }));
                    for value in 1..20 {
                        // Refused once it is closed
                        match program.call("test/set", Some(id), json!(round * 100 + value)) {
                            Ok(_) => last = round * 100 + value,
                            Err(error) => assert_eq!(error.code, ErrorCode::NotFound),
                        }
                    }
                    let _ = program.wait(saving);
                    while let Err(error) = program.wait(closing) {
                        assert_eq!(error.code, ErrorCode::Refused);
                        program.task("files/save-all", Some(id), Value::Null).unwrap();
                        closing = program.start_task("project/close", None, json!({ "project": id }));
                    }
                    assert_eq!(folder.note(name), last.to_string(), "{name} in round {round}");
                }
            })
        });
        let workers: Vec<_> = workers.collect();
        // The housekeeping, meanwhile
        scope.spawn(|| {
            while !done.load(SeqCst) {
                app_host::save_state(&program.host.shared);
                thread::sleep(Duration::from_millis(5));
            }
        });
        let results: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
        done.store(true, SeqCst);
        assert!(results.iter().all(|result| result.is_ok()));
    });
    let list = program.list();
    assert_eq!((&list["open"], &list["selected"], &list["loading"]), (&json!([]), &Value::Null, &Value::Null));
    let marked = guids.iter().filter(|guid| folder.descriptor(guid)["AutoSelect"] == true);
    app_host::save_state(&program.host.shared);
    assert_eq!(marked.count(), 1);
}

#[test]
fn a_layout_that_cannot_be_written_keeps_nothing_else() {
    let folder = TempFolder::new();
    let program = start(&folder);
    let layout = folder.0.join("Configuration/tauri-layout.json");
    fs::create_dir_all(layout.join("in the way")).unwrap();
    program.call("page/save-layout", None, json!("[1]")).unwrap();
    app_host::remember_place(&program.host.shared, "game", &folder.0);
    app_host::save_state(&program.host.shared);
    assert!(fs::read_to_string(folder.0.join("Configuration/tauri-settings.json")).unwrap().contains("game"));

    // It is tried again
    fs::rename(&layout, folder.0.join("moved")).unwrap();
    app_host::save_state(&program.host.shared);
    assert_eq!(fs::read_to_string(&layout).unwrap(), "[1]");
}

/// Runs this test alone in a process of its own, which may crash.
fn child(test: &str, folder: &Path, loading: bool) -> (Option<i32>, String) {
    let output = std::process::Command::new(env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env("SB_CORE_CHILD", folder)
        .env("SMITHBOX_APP_DATA", folder)
        .env("SB_CORE_LOADING", if loading { "1" } else { "" })
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code(), text.into_owned())
}

fn child_folder() -> Option<TempFolder> {
    // The parent removes it
    env::var_os("SB_CORE_CHILD").map(|folder| TempFolder(folder.into()))
}

fn print(title: &str, text: &str) {
    println!("BOX {title}: {text}");
}

fn crash_log(output: &str) -> String {
    let path = output.split("Crash log has been generated at \"").nth(1).expect(output).split('"').next().unwrap();
    let log = fs::read_to_string(path).unwrap();
    fs::remove_file(path).unwrap();
    log
}

#[test]
fn a_crash_saves_what_is_unsaved() {
    const NAME: &str = "a_crash_saves_what_is_unsaved";
    if let Some(folder) = child_folder() {
        let guid = "00000000-0000-0000-0000-000000000001";
        crash::install("9.9", print);
        let program = start(&folder);
        app_host::start(&program.host, "9.9");
        until(|| program.list()["selected"] != Value::Null);
        let id: ProjectId = serde_json::from_value(program.list()["selected"].clone()).unwrap();
        program.set(id, 42);
        // Caught, so the program goes on
        program.call("test/panic", Some(id), Value::Null).unwrap_err();
        assert!(crash::guarded(|| panic!("a guarded panic")).is_none());

        let is_loading = env::var_os("SB_CORE_LOADING").is_some_and(|value| value == "1");
        if is_loading {
            program.behaviour.load_waits.store(true, SeqCst);
            program.start_task("project/reload", None, json!({ "project": id, "discard": true }));
            until(|| program.list()["loading"] == guid && program.list()["open"][0]["state"] == "Loading");
        }
        let _ = thread::spawn(|| panic!("the end")).join();
        unreachable!();
    }

    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({ "AutoSelect": true }));
    let (status, output) = child(NAME, &folder.0, false);
    assert_eq!(status, Some(101), "{output}");
    assert!(output.contains("BOX Smithbox Unhandled Error - 9.9: Smithbox has run into an issue."), "{output}");
    let (_, path) = output.split_once("The recovery folder for \"a\" is \"").expect(&output);
    let (path, _) = path.split_once('"').expect(&output);
    assert!(output.contains("compare the recovered files with your current files"), "{output}");
    assert_eq!(folder.note("a"), "1", "the project itself isn't touched");
    let recovered = fs::read_dir(folder.0.join("a/.recovery")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::canonicalize(path).unwrap(), recovered.canonicalize().unwrap());
    assert_eq!(fs::read_to_string(recovered.join("note.txt")).unwrap(), "42");
    let log = crash_log(&output);
    assert!(log.contains("the end") && log.contains("Version 9.9") && log.contains("a guarded panic"), "{log}");
    assert!(folder.descriptor(&guid)["AutoSelect"] == true);
    let written = fs::read_to_string(folder.0.join("Logs/Smithbox.log")).unwrap();
    assert!(written.contains("Opened \"a\""), "{written}");
}

#[test]
fn a_project_that_crashes_while_loading_is_not_opened_again() {
    let folder = TempFolder::new();
    let guid = folder.project(1, "a", json!({ "AutoSelect": true }));
    let (status, output) = child("a_crash_saves_what_is_unsaved", &folder.0, true);
    assert_eq!(status, Some(101), "{output}");
    crash_log(&output);
    assert_eq!(folder.descriptor(&guid)["AutoSelect"], false);
}
