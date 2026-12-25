//! Searches or checks many behavior files at once (`HavokBehaviorScan.cs`).
//!
//! Files with unsaved changes are taken from the project as they are open there, the others from the disk. A [`Scan`] keeps
//! what was found, which can be looked at while it runs. A [`Search`] is one use of it, the check of files another.

mod locator;
mod search;

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, DocId, ErrorCode, HistoryId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_havok::HavokDocument;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use locator::{Locators, ObjectLocator};
pub use search::{Found, Search, SearchMode};

use super::file_index::{behavior_binders, caught, in_parallel};
use super::{Behavior, Symbols};
use crate::bank::{file_name, is_behavior_graph, BinderEntry, Category, HavokBank, HavokBinder, Source};
use crate::doc_model::{HavokDoc, HavokDocs, Place};

/// A scan stops when it has so many results.
pub const MAX_RESULTS: usize = 5000;

/// Which behavior files are scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ScanScope {
    /// The one that the view shows.
    File,
    /// Those in the binder that the view shows.
    Binder,
    /// Those with unsaved changes, and those that are saved and different from the game's.
    Modified,
    All,
}

/// A file with results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedFile {
    pub binder: VfsPath,
    /// `c0000`.
    pub binder_name: String,
    /// As in the binder, mostly with a folder.
    pub name: Arc<str>,
    /// Its results come after those of files with a lower one.
    rank: usize,
}

impl ScannedFile {
    /// `c0000/c0000.hkx`.
    pub fn label(&self) -> String {
        format!("{}/{}", self.binder_name, file_name(&self.name))
    }
}

/// Where a result leads, in the file that it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Object(Place),
    /// By its number.
    Event(i32),
    Variable(i32),
}

/// A [`Target`] that is found again after the file was edited, or was closed and opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptTarget {
    Object {
        locator: ObjectLocator,
        /// When the file was open.
        open: Option<OpenObject>,
    },
    Event(i32),
    Variable(i32),
}

/// An object of an open file, which is found wherever edits move it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenObject {
    pub doc: DocId,
    pub(crate) place: Place,
    pub(crate) moment: usize,
}

impl KeptTarget {
    /// `None` when it isn't there any more. The document must be of the file with the result.
    pub fn find(&self, doc: &HavokDoc) -> Option<Target> {
        let symbols = Symbols::of(doc)?;
        let behavior = Behavior::new(doc.document(), &symbols);
        match self {
            Self::Event(index) => behavior.event_name(*index).map(|_| Target::Event(*index)),
            Self::Variable(index) => behavior.variable_name(*index).map(|_| Target::Variable(*index)),
            Self::Object { locator, open } => {
                let place = match open.as_ref().filter(|open| open.doc == doc.id) {
                    Some(open) => doc.follow(&open.place, open.moment),
                    None => locator.find(&behavior)?,
                };
                symbols.contains(&place).then_some(Target::Object(place))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult<T> {
    pub file: Arc<ScannedFile>,
    pub found: T,
    /// `None` when it is about something that isn't in the file.
    pub target: Option<KeptTarget>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub enum ScanState {
    /// It hasn't run since it was made or cleared.
    #[default]
    New,
    Running,
    Done,
    /// The results are incomplete.
    Cancelled,
}

/// What a scan has found so far.
#[derive(Debug)]
pub struct Scanned<T> {
    pub state: ScanState,
    /// Those of open files with unsaved changes come first, then the others by the names of their binders.
    pub results: Vec<ScanResult<T>>,
    /// What couldn't be read or checked, and why: `c0000/c0000.hkx`, or `c0000` for a whole binder.
    pub failed: Vec<(String, AppError)>,
    /// Goes up when it is cleared, so that what still runs then adds nothing more.
    run: u64,
}

impl<T> Scanned<T> {
    /// Another one after each time that it began anew or was cleared.
    pub fn run(&self) -> u64 {
        self.run
    }

    /// Whether it stopped because it found too much.
    pub fn is_full(&self) -> bool {
        self.results.len() >= MAX_RESULTS
    }

    /// What there is to say about a scan that isn't running: that it was cancelled, that there is more, and that files couldn't
    /// be read.
    pub fn notes(&self, words: &Localization) -> Vec<String> {
        let mut notes = Vec::new();
        if self.state == ScanState::Cancelled {
            notes.push(words.get("HAVOK_Scan_Cancelled").to_owned());
        }
        if self.is_full() {
            notes.push(words.format("HAVOK_Scan_Capped", &[&MAX_RESULTS]));
        }
        if !self.failed.is_empty() {
            notes.push(words.format("HAVOK_Scan_Failed_Files", &[&self.failed.len()]));
        }
        notes
    }
}

/// The last scan of a tool in a view. Clones are the same one, so a task can fill it while the view reads it.
#[derive(Debug)]
pub struct Scan<T>(Arc<Mutex<Scanned<T>>>);

impl<T> Clone for Scan<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Scan<T> {
    fn default() -> Self {
        let scanned = Scanned { state: ScanState::New, results: Vec::new(), failed: Vec::new(), run: 0 };
        Self(Arc::new(Mutex::new(scanned)))
    }
}

impl<T> Scan<T> {
    pub fn read<R>(&self, read: impl FnOnce(&Scanned<T>) -> R) -> R {
        read(&self.0.lock())
    }

    /// Forgets the results. A run that isn't over ends as cancelled.
    pub fn clear(&self) {
        self.reset(ScanState::New);
    }

    /// The answer is the number of the next run.
    fn reset(&self, state: ScanState) -> u64 {
        let mut scanned = self.0.lock();
        let run = scanned.run + 1;
        *scanned = Scanned { state, results: Vec::new(), failed: Vec::new(), run };
        run
    }
}

impl<T: Send> Scan<T> {
    /// Clears it and scans the files of a scope, with what the view shows. `work` gets each file, from several threads at once,
    /// and adds what it finds to the [`Sink`]. A file that makes it panic is one of those that failed. When the task is
    /// cancelled the results that are there stay.
    pub fn run(
        &self,
        cx: &TaskContext,
        view: HistoryId,
        scope: ScanScope,
        work: impl Fn(&Behavior, &mut Sink<T>) + Sync,
    ) -> Result<()> {
        let run = Run { scan: self, number: self.reset(ScanState::Running), cx };
        let files = cx.read(|project| Files::of(project, view, scope));
        let result = files.and_then(|files| run.all(files, &work));
        let state = match &result {
            Ok(()) => ScanState::Done,
            Err(error) if error.code == ErrorCode::Cancelled => ScanState::Cancelled,
            Err(_) => ScanState::New,
        };
        run.change(|scanned| {
            scanned.state = state;
            scanned.failed.sort_by_cached_key(|(name, _)| name.to_uppercase());
        });
        result
    }
}

/// Collects what is found in one file.
pub struct Sink<'a, T> {
    file: Arc<ScannedFile>,
    /// The document and its moment, when the file is open.
    open: Option<(DocId, usize)>,
    locators: Locators<'a>,
    found: &'a mut Vec<ScanResult<T>>,
    /// How many more there can be.
    left: usize,
}

impl<T> Sink<'_, T> {
    /// Whether there are so many results that another one would be left out.
    pub fn is_full(&self) -> bool {
        self.left == 0
    }

    pub fn add(&mut self, found: T, target: Target) {
        if self.is_full() {
            return;
        }
        self.left -= 1;
        let target = match target {
            Target::Event(index) => Some(KeptTarget::Event(index)),
            Target::Variable(index) => Some(KeptTarget::Variable(index)),
            Target::Object(place) => self.locators.get(&place).map(|locator| {
                let open = self.open.map(|(doc, moment)| OpenObject { doc, place, moment });
                KeptTarget::Object { locator, open }
            }),
        };
        self.found.push(ScanResult { file: self.file.clone(), found, target });
    }
}

/// The files of a scan.
struct Files {
    source: Source,
    files: ProjectFiles,
    only_changed: bool,
    open: Vec<OpenFile>,
    binders: Vec<Binder>,
}

/// A file as it is in the project now.
struct OpenFile {
    binder: VfsPath,
    binder_name: String,
    name: Arc<str>,
    doc: DocId,
    moment: usize,
    document: Arc<HavokDocument>,
}

/// A binder whose files are read from the disk.
struct Binder {
    path: VfsPath,
    name: String,
    /// What to call its files, by their names on the disk, when it is open: a file can have another name now that isn't saved.
    /// `None` for one that isn't read, because it was deleted or is an [`OpenFile`]. C# has the old names, and then can't open
    /// the files. An [`OpenFile`] is here by its new name too, which it has on the disk when it is saved during the scan.
    names: HashMap<Arc<str>, Option<Arc<str>>>,
}

impl Binder {
    fn new(path: &VfsPath, name: &str) -> Self {
        Self { path: path.clone(), name: name.to_owned(), names: HashMap::new() }
    }
}

impl Files {
    fn of(project: &Project, view: HistoryId, scope: ScanScope) -> Result<Self> {
        let mut files = Self {
            source: Source::of(project)?,
            files: project.parts.get::<ProjectModel>()?.files.clone(),
            only_changed: scope == ScanScope::Modified,
            open: Vec::new(),
            binders: Vec::new(),
        };
        if let ScanScope::File | ScanScope::Binder = scope {
            let needs_file = || AppError::refused(project.shared.get::<Localization>().get("HAVOK_Scope_Needs_File"));
            let (binder, file, doc) = shown_graph(project, view).ok_or_else(needs_file)?;
            if scope == ScanScope::File {
                files.add_open(project, binder, &file.name, doc)?;
                return Ok(files);
            }
            files.binders.push(Binder::new(&binder.path, &binder.name));
        } else {
            files.binders.extend(behavior_binders(project)?.iter().map(|entry| Binder::new(&entry.path, &entry.name)));
        }

        let bank = project.parts.get::<HavokBank>().ok();
        let unsaved = |doc: &DocId| project.documents().is_unsaved(*doc);
        for open in bank.into_iter().flat_map(HavokBank::binders) {
            let Some(binder) = files.binders.iter_mut().find(|binder| binder.path == open.path) else { continue };
            for (saved, file) in open.saved_files() {
                let file = file.filter(|file| !open.doc(file.uid).is_some_and(|doc| unsaved(&doc)));
                binder.names.insert(saved.clone(), file.map(|file| file.name.clone()));
            }
            let graphs = open.files(Category::Behavior).filter(|file| is_behavior_graph(&file.name));
            let edited: Vec<_> =
                graphs.filter_map(|file| Some((&file.name, open.doc(file.uid).filter(unsaved)?))).collect();
            for (name, _) in &edited {
                // Unless it is the name that another file has until then
                binder.names.entry(Arc::clone(name)).or_insert(None);
            }
            for (name, doc) in edited {
                files.add_open(project, open, name, doc)?;
            }
        }
        Ok(files)
    }

    fn add_open(&mut self, project: &Project, binder: &HavokBinder, name: &Arc<str>, doc: DocId) -> Result<()> {
        let document = project.parts.get::<HavokDocs>()?.get(doc)?;
        self.open.push(OpenFile {
            binder: binder.path.clone(),
            binder_name: binder.name.clone(),
            name: name.clone(),
            doc,
            moment: document.moment(),
            document: document.shared(),
        });
        Ok(())
    }
}

/// The file that a view shows, if the tools can work on it: a binder with behaviors has other files too
/// (`HavokBehaviorView.IsShown`).
fn shown_graph(project: &Project, view: HistoryId) -> Option<(&HavokBinder, &BinderEntry, DocId)> {
    let bank = project.parts.get::<HavokBank>().ok()?;
    let (binder, file) = bank.file(bank.shown(view)?.file?).ok()?;
    let doc = binder.doc(file.uid)?;
    let symbols = Symbols::of(project.parts.get::<HavokDocs>().ok()?.get(doc).ok()?)?;
    (!symbols.graphs.is_empty()).then_some((binder, file, doc))
}

/// A scan that is running, or that is over because another one began.
struct Run<'a, T> {
    scan: &'a Scan<T>,
    number: u64,
    cx: &'a TaskContext,
}

impl<T> Run<'_, T> {
    fn change(&self, change: impl FnOnce(&mut Scanned<T>)) {
        let mut scanned = self.scan.0.lock();
        if scanned.run == self.number {
            change(&mut scanned);
        }
    }

    fn check(&self) -> Result<()> {
        self.cx.check()?;
        match self.scan.read(|scanned| scanned.run == self.number) {
            true => Ok(()),
            false => Err(AppError::cancelled()),
        }
    }

    fn all(&self, mut files: Files, work: &(impl Fn(&Behavior, &mut Sink<T>) + Sync)) -> Result<()>
    where
        T: Send,
    {
        if files.only_changed {
            // How they compare with the game's may not be known yet. C# asks for that, and leaves those out at first
            files.binders.retain(|binder| files.files.project().exists(&binder.path));
        }
        let first = files.open.len();
        for (rank, open) in files.open.drain(..).enumerate() {
            self.check()?;
            let file = ScannedFile { binder: open.binder, binder_name: open.binder_name, name: open.name, rank };
            self.file(file, &open.document, Some((open.doc, open.moment)), work);
        }
        let binders: Vec<_> = (first..).zip(std::mem::take(&mut files.binders)).collect();
        let scan = |(rank, binder): &_| self.binder(&files, *rank, binder, work);
        in_parallel(self.cx, "HAVOK_Scan_Progress", &binders, scan, |(_, binder), error| {
            self.change(|scanned| scanned.failed.push((binder.name.clone(), error)));
        })
    }

    fn binder(
        &self,
        files: &Files,
        rank: usize,
        binder: &Binder,
        work: &impl Fn(&Behavior, &mut Sink<T>),
    ) -> Result<()> {
        self.check()?;
        if self.scan.read(Scanned::is_full) {
            return Ok(());
        }
        let is_read = |name: &str| !matches!(binder.names.get(name), Some(None));
        let file = |name: &str| {
            let name = binder.names.get(name).cloned().flatten().unwrap_or_else(|| name.into());
            ScannedFile { binder: binder.path.clone(), binder_name: binder.name.clone(), name, rank }
        };
        let failed = files.source.visit_behaviors(&binder.path, files.only_changed, is_read, |name, document| {
            self.check()?;
            self.file(file(name), &document, None, work);
            Ok(())
        })?;
        let failed = failed.into_iter().map(|(name, error)| (file(&name).label(), error));
        self.change(|scanned| scanned.failed.extend(failed));
        Ok(())
    }

    fn file(
        &self,
        file: ScannedFile,
        document: &HavokDocument,
        open: Option<(DocId, usize)>,
        work: &impl Fn(&Behavior, &mut Sink<T>),
    ) {
        let file = Arc::new(file);
        let mut found = Vec::new();
        let worked = caught(|| {
            let Some(symbols) = Symbols::new(document) else { return Ok(()) };
            let behavior = Behavior::new(document, &symbols);
            let left = MAX_RESULTS - self.scan.read(|scanned| scanned.results.len());
            let locators = Locators::new(behavior);
            let mut sink = Sink { file: file.clone(), open, locators, found: &mut found, left };
            if !sink.is_full() {
                work(&behavior, &mut sink);
            }
            Ok(())
        });
        self.change(|scanned| {
            scanned.failed.extend(worked.err().map(|error| (file.label(), error)));
            // Files on other threads may have taken the room
            found.truncate(MAX_RESULTS - scanned.results.len());
            let at = scanned.results.partition_point(|result| result.file.rank <= file.rank);
            scanned.results.splice(at..at, found);
        });
    }
}
