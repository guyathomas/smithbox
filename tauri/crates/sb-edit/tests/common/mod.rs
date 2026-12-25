#![allow(dead_code)]
//! A project with documents that are lists of numbers, and an editor that saves them as text.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::*;
use sb_edit::*;
use sb_project::vfs::{english, OpenOptions, ProjectFiles, VfsPath};

pub const MAIN: HistoryId = HistoryId { editor: "test", view: 0 };
pub const OTHER: HistoryId = HistoryId { editor: "test", view: 1 };

#[derive(Default)]
pub struct Data {
    pub docs: BTreeMap<DocId, Vec<(u32, i32)>>,
    pub selected: Vec<u32>,
    /// The steps that a view was asked to show.
    pub shown: Vec<(u32, Vec<DocId>)>,
    /// Why edits are refused.
    pub paused: Option<String>,
}
impl Part for Data {}

pub fn data(project: &mut Project) -> &mut Data {
    project.parts.get_or_default()
}

pub fn values(project: &Project, doc: DocId) -> Vec<i32> {
    project.parts.get::<Data>().unwrap().docs[&doc].iter().map(|(_, value)| *value).collect()
}

/// Everything there is, with ids and the selection.
pub fn snapshot(project: &Project) -> String {
    let data = project.parts.get::<Data>().unwrap();
    format!("{:?} {:?}", data.docs, data.selected)
}

pub fn open(project: &mut Project, name: &str, values: &[i32]) -> DocId {
    let doc = project.open_doc(DocKey::new("test", name), UnsavedRule::Differs).unwrap();
    let ids = project.ids(values.len() as u32);
    data(project).docs.insert(doc, ids.zip(values.iter().copied()).collect());
    doc
}

/// The names of the steps, the latest or next one first.
pub fn names(project: &Project, history: HistoryId) -> (Vec<String>, Vec<String>) {
    let steps = project.steps(history);
    let names = |steps: Vec<StepInfo>| steps.into_iter().map(|step| step.name).collect();
    (names(steps.undo), names(steps.redo))
}

fn missing() -> AppError {
    AppError::not_found("no such object")
}

/// Sets the first value of each document.
pub struct Set {
    name: String,
    docs: Vec<DocId>,
    value: i32,
    old: Vec<i32>,
}

pub fn set(name: &str, docs: &[DocId], value: i32) -> Box<dyn Action> {
    Box::new(Set { name: name.to_owned(), docs: docs.to_vec(), value, old: Vec::new() })
}

impl Set {
    fn changes(&self, project: &Project) -> Changes {
        let data = project.parts.get::<Data>().unwrap();
        let ids = self.docs.iter().map(|doc| data.docs[doc][0].0).collect();
        Changes { docs: self.docs.clone(), ids: ChangedIds::These(ids), reveal: None }
    }
}

impl Action for Set {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let all = &mut data(project).docs;
        if self.docs.iter().any(|doc| all.get(doc).is_none_or(Vec::is_empty)) {
            return Err(missing());
        }
        self.old =
            self.docs.iter().map(|doc| std::mem::replace(&mut all.get_mut(doc).unwrap()[0].1, self.value)).collect();
        Ok(self.changes(project))
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let all = &mut data(project).docs;
        if self.docs.iter().any(|doc| !all.contains_key(doc)) {
            return Err(missing());
        }
        for (doc, old) in self.docs.iter().zip(&self.old) {
            all.get_mut(doc).unwrap()[0].1 = *old;
        }
        Ok(self.changes(project))
    }
    fn describe(&self) -> Description {
        Description::new(&self.name)
    }
}

/// Adds a value at the end and selects it.
pub struct Add {
    pub doc: DocId,
    pub value: i32,
    pub id: Option<u32>,
    pub before: Vec<u32>,
}

pub fn add(doc: DocId, value: i32) -> Box<dyn Action> {
    Box::new(Add { doc, value, id: None, before: Vec::new() })
}

impl Add {
    fn changes(&self, objects: Vec<u32>) -> Changes {
        let reveal = Some(Reveal { editor: "test", view: 0, objects });
        Changes { docs: vec![self.doc], ids: ChangedIds::These(self.id.into_iter().collect()), reveal }
    }
}

impl Action for Add {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        assert_eq!(redo, self.id.is_some());
        let id = *self.id.get_or_insert_with(|| project.new_id());
        let data = data(project);
        if !redo {
            self.before = data.selected.clone();
        }
        data.docs.get_mut(&self.doc).ok_or_else(missing)?.push((id, self.value));
        Ok(self.changes(vec![id]))
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        data(project).docs.get_mut(&self.doc).ok_or_else(missing)?.pop();
        Ok(self.changes(self.before.clone()))
    }
    fn describe(&self) -> Description {
        Description::new(format!("add {}", self.value))
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Fails {
    #[default]
    Never,
    Error,
    Panic,
}

/// Does what `inner` does, unless it is told to fail.
pub struct Failing {
    pub inner: Box<dyn Action>,
    pub apply: Fails,
    pub undo: Arc<Mutex<Fails>>,
}

fn fail(how: Fails) -> Result<()> {
    match how {
        Fails::Never => Ok(()),
        Fails::Error => Err(AppError::refused("told to fail")),
        Fails::Panic => panic!("told to panic"),
    }
}

impl Action for Failing {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        fail(self.apply)?;
        self.inner.apply(project, redo)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let how = *self.undo.lock();
        fail(how)?;
        self.inner.undo(project)
    }
    fn describe(&self) -> Description {
        self.inner.describe()
    }
}

pub fn failing(inner: Box<dyn Action>, apply: Fails, undo: Fails) -> Box<dyn Action> {
    Box::new(Failing { inner, apply, undo: Arc::new(Mutex::new(undo)) })
}

/// Runs in a save before each file is written, with its path.
#[derive(Clone, Default)]
pub struct WhileWriting(pub Option<Arc<Hook>>);
type Hook = dyn Fn(&str) -> Result<()> + Send + Sync;

pub struct TestEditor;
impl Editor for TestEditor {
    fn id(&self) -> &'static str {
        "test"
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let unsaved = project.documents().unsaved("test");
        let file = |(doc, key): (DocId, &DocKey)| UnsavedFile {
            editor: "test".to_owned(),
            name: key.name().to_owned(),
            doc: Some(doc),
        };
        unsaved.map(file).collect()
    }
    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        let hook = cx.shared().get::<WhileWriting>();
        save(cx, |project| {
            let files = project.documents().unsaved("test").map(|(doc, key)| {
                let path = path(&format!("{}.txt", key.name()));
                let (text, hook) = (format!("{:?}", values(project, doc)), hook.clone());
                PendingFile::new(key.name(), vec![doc], vec![path.clone()], move |files| {
                    hook.0.as_ref().map_or(Ok(()), |hook| hook(path.as_str()))?;
                    files.write(&path, text.as_bytes())
                })
            });
            Ok(files.collect())
        })
    }
    fn mark_unsaved(&self, project: &mut Project) {
        let docs: Vec<_> = project.documents().of("test").map(|(doc, _)| doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }
    fn reveal(&self, project: &mut Project, _: u32, objects: &[u32]) {
        data(project).selected = objects.to_vec();
    }
    fn show_step(&self, project: &mut Project, view: u32, docs: &[DocId]) {
        data(project).shown.push((view, docs.to_vec()));
    }
    fn refuse(&self, project: &Project, _: HistoryId) -> Option<String> {
        project.parts.get::<Data>().ok()?.paused.clone()
    }
}

pub fn path(path: &str) -> VfsPath {
    VfsPath::new(path).unwrap()
}

/// A host with one open project in a folder of its own.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
    pub events: Arc<Mutex<Vec<Event>>>,
}

impl World {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("sb-edit-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();

        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("test/editor", |r| {
            r.edit("test/panic", |project, doc: DocId| {
                project.execute(MAIN, failing(set("x", &[doc], 1), Fails::Panic, Fails::Never))
            })
        });
        registry.editor(Arc::new(TestEditor));
        let host = Host::new(Shared::default(), registry);
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let sent = events.clone();
        host.subscribe(Arc::new(move |event: &Event| sent.lock().push(event.clone())));

        let files = files(&folder.join("project"));
        let fill = |project: &mut Project| {
            project.parts.insert(files);
            project.parts.insert(Data::default());
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, folder, events }
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    pub fn open(&self, name: &str, values: &[i32]) -> DocId {
        self.edit(|project| Ok(open(project, name, values)))
    }

    pub fn is_unsaved(&self, doc: DocId) -> bool {
        self.read(|project| project.documents().is_unsaved(doc))
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn save(&self) -> SaveReport {
        TestEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    pub fn while_writing(&self, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
        self.host.shared.update::<WhileWriting, _>(|hook| hook.0 = Some(Arc::new(run)));
    }

    pub fn text(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.folder.join("project").join(file)).ok()
    }

    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.lock())
    }
}

pub fn files(folder: &std::path::Path) -> ProjectFiles {
    let descriptor = Descriptor { project_path: folder.display().to_string(), ..Descriptor::default() };
    let options = OpenOptions { prefer_loose: false, dictionaries: folder.join("none"), text: english() };
    ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap().0
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
