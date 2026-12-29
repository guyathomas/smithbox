use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use sb_contract::{AppError, DocId, ErrorCode, FailedFile, Project, Result, SaveReport, TaskContext};
use sb_project::vfs::{ProjectFiles, Reservation, VfsPath, WriteOptions, WriteReview};
use sb_settings::settings::Settings;

use super::history::{has_live, histories, Edit};

type Write = Box<dyn FnOnce(&SaveFiles, &mut HashSet<DocId>) -> Result<()> + Send>;
type OnSaved = Box<dyn FnOnce(&mut Project, Option<&[DocId]>) + Send>;

/// One file of a save, or several that are written together. Its content is taken while the project is locked, so that it
/// is all from one moment; what is slow comes later, in `write`.
pub struct PendingFile {
    name: String,
    docs: Vec<DocId>,
    paths: Vec<VfsPath>,
    write: Write,
    on_saved: Option<OnSaved>,
}

impl PendingFile {
    /// - `name`: as the user knows it.
    /// - `docs`: the documents in it. They count as saved when all files they are in are written.
    /// - `paths`: every file that `write` reads or writes in the project. Nobody else gets them until the save is over.
    /// - `write`: compresses, encrypts and writes. It holds no lock and must not take one of the project. A binder is read
    ///   again here and only the edited entries are replaced, because another editor may have saved into it.
    pub fn new(
        name: impl Into<String>,
        docs: Vec<DocId>,
        paths: Vec<VfsPath>,
        write: impl FnOnce(&SaveFiles) -> Result<()> + Send + 'static,
    ) -> Self {
        Self::group(name, docs, paths, move |files, _| write(files))
    }

    /// Like [`Self::new`] for groups where some documents can be saved even
    /// though another fails. On error the writer can name the documents
    /// whose *entire* share of this group reached disk in `completed`.
    /// Each still needs all the other groups containing it to succeed.
    pub fn group(
        name: impl Into<String>,
        docs: Vec<DocId>,
        paths: Vec<VfsPath>,
        write: impl FnOnce(&SaveFiles, &mut HashSet<DocId>) -> Result<()> + Send + 'static,
    ) -> Self {
        Self { name: name.into(), docs, paths, write: Box::new(write), on_saved: None }
    }

    /// A file that is written as it is.
    pub fn bytes(name: impl Into<String>, docs: Vec<DocId>, path: VfsPath, data: Vec<u8>) -> Self {
        Self::new(name, docs, vec![path.clone()], move |files| files.write(&path, &data))
    }

    /// One that couldn't be serialised. The others are saved, and this one is reported.
    pub fn failed(name: impl Into<String>, docs: Vec<DocId>, error: AppError) -> Self {
        Self::new(name, docs, Vec::new(), |_| Err(error))
    }

    /// Runs with the project locked when the file is written, for unsaved marks that aren't those of a document.
    #[must_use]
    pub fn on_saved(mut self, run: impl FnOnce(&mut Project) + Send + 'static) -> Self {
        self.on_saved = Some(Box::new(move |project, partial| {
            if partial.is_none() {
                run(project);
            }
        }));
        self
    }

    /// Instead of [`Self::on_saved`], run for the documents this group
    /// saved, including those completed in a partial write.
    #[must_use]
    pub fn on_saved_documents(mut self, run: impl FnOnce(&mut Project, &[DocId]) + Send + 'static) -> Self {
        let docs = self.docs.clone();
        self.on_saved = Some(Box::new(move |project, partial| run(project, partial.unwrap_or(&docs))));
        self
    }
}

/// What a save writes with: the files of the project, with backups as the user set them.
pub struct SaveFiles {
    files: ProjectFiles,
    options: WriteOptions,
    warnings: RefCell<Vec<String>>,
    /// Whether the current file, or one written with it, is new on the disk.
    has_changed: Cell<bool>,
}

impl SaveFiles {
    /// For reading and reviewing destinations before a conditional save.
    pub fn files(&self) -> &ProjectFiles {
        &self.files
    }

    pub fn options(&self) -> &WriteOptions {
        &self.options
    }

    pub fn write(&self, path: &VfsPath, data: &[u8]) -> Result<()> {
        self.note(self.files.write(path, data, &self.options), &[(path, data)])
    }

    /// Publish only if the project and game still have no file at this path.
    pub fn write_new(&self, path: &VfsPath, data: &[u8]) -> Result<()> {
        // During recovery only the new folder must be empty. The live project
        // may now contain an unrelated file that blocked the original save.
        if self.files.writes_redirected() {
            let review = self.files.review_write(std::slice::from_ref(path))?;
            if !review.is_vacant() {
                return Err(AppError::conflict(format!("{path} already exists in the recovery folder")));
            }
            return self.write_reviewed(review, &[(path, data)]);
        }
        self.files.write_new(path, data)?;
        self.has_changed.set(true);
        Ok(())
    }

    /// A successful move to backup changes the document on disk, just like
    /// a write. If a later operation fails, undo alone cannot make it clean.
    pub fn remove_reviewed(&self, review: WriteReview, path: &VfsPath) -> Result<Option<std::path::PathBuf>> {
        if self.files.writes_redirected() {
            // Copying the recovery folder back into the project cannot remove a file.
            return Err(AppError::refused(format!("Cannot recover the removal of {path}")));
        }
        let backup = self.files.remove_reviewed(review, path)?;
        if backup.is_some() {
            self.has_changed.set(true);
        }
        Ok(backup)
    }

    pub fn write_pair(&self, header: (&VfsPath, &[u8]), data: (&VfsPath, &[u8])) -> Result<()> {
        self.note(self.files.write_pair(header, data, &self.options), &[header, data])
    }

    /// Retry an independent held save with its original targets and one journal for the whole group.
    pub fn write_reviewed(&self, review: WriteReview, given: &[(&VfsPath, &[u8])]) -> Result<()> {
        self.note(self.files.write_reviewed(review, given, &self.options), given)
    }

    /// A pair that failed can be half written, so look.
    fn note(&self, result: Result<()>, written: &[(&VfsPath, &[u8])]) -> Result<()> {
        let is_new = |(path, data): &(&VfsPath, &[u8])| {
            self.files.project().try_read(path).is_ok_and(|found| found.as_deref() == Some(*data))
        };
        if result.is_ok() || written.iter().any(is_new) {
            self.has_changed.set(true);
        }
        result
    }

    /// For the user, although the file is saved.
    pub fn warn(&self, message: impl Into<String>) {
        self.warnings.borrow_mut().push(message.into());
    }
}

/// Whose turn it is to save. One save runs at a time in a project: two that write the same document, such as a param that
/// the Map Editor saves too, would otherwise be written in one order and noted as saved in the other.
#[derive(Default)]
pub(super) struct SaveTurn {
    state: Mutex<TurnState>,
    changed: Condvar,
}

#[derive(Default)]
struct TurnState {
    taken: usize,
    /// Advances only for actual write batches. Waiting readers and empty
    /// autosaves do not invalidate one another.
    writes: u64,
    /// After a crash nobody waits for a save that may never end.
    is_open: bool,
}

pub(super) struct Turn<'a>(&'a SaveTurn);

impl SaveTurn {
    pub fn is_taken(&self) -> bool {
        self.state.lock().taken > 0
    }

    fn take(&self, cx: &TaskContext) -> Result<Turn<'_>> {
        let mut state = self.state.lock();
        while state.taken > 0 && !state.is_open {
            cx.check()?;
            self.changed.wait_for(&mut state, Duration::from_millis(100));
        }
        state.taken += 1;
        Ok(Turn(self))
    }

    /// Whether no save runs any more before the time is up.
    pub fn wait(&self, longest: Duration) -> bool {
        let end = Instant::now() + longest;
        let mut state = self.state.lock();
        while state.taken > 0 {
            if self.changed.wait_until(&mut state, end).timed_out() {
                return state.taken == 0;
            }
        }
        true
    }

    /// From now on nobody waits.
    pub fn open(&self) {
        self.state.lock().is_open = true;
        self.changed.notify_all();
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.state.lock().taken -= 1;
        self.0.changed.notify_all();
    }
}

fn turn(cx: &TaskContext) -> Result<Arc<SaveTurn>> {
    cx.edit(|project| Ok(histories(project).turn.clone()))
}

/// Before files are unloaded or a project is closed. Another save can begin right afterwards, so ask
/// [`Edit::is_saving`] again in the edit that unloads.
pub fn wait_for_saves(cx: &TaskContext) -> Result<()> {
    turn(cx)?.take(cx).map(drop)
}

/// Read a set of files off the project lock, then replace its documents in
/// one edit. A save can start *and finish* while the files are being read.
/// Retry that read, even when the first attempt failed on mixed versions.
pub fn load_current<T, R>(
    cx: &TaskContext,
    mut read: impl FnMut() -> Result<T>,
    install: impl FnOnce(&mut Project, T) -> Result<R>,
) -> Result<R> {
    let turn = turn(cx)?;
    let mut install = Some(install);
    loop {
        cx.check()?;
        let idle = turn.take(cx)?;
        let before = turn.state.lock().writes;
        drop(idle);
        let result = read();
        let applied = cx.edit(|project| {
            {
                let now = turn.state.lock();
                if now.taken > 0 || now.writes != before {
                    return Ok(None);
                }
            }
            let install = install.take().ok_or_else(|| AppError::internal("The files were installed twice"))?;
            install(project, result?).map(Some)
        })?;
        if let Some(value) = applied {
            return Ok(value);
        }
    }
}

struct Started {
    jobs: Vec<(PendingFile, Vec<(DocId, u64)>)>,
    writing: Option<(SaveFiles, Reservation)>,
}

/// Saves files in the background (tauri/docs/architecture/backend.md §6). For `Editor::save`.
///
/// `prepare` serialises, under a lock of the project: no compression, and no writing. It gives the files to write; no
/// files is a report of nothing. An edit that comes while they are written stays unsaved. A file that fails doesn't hold
/// the others: the answer is only an error when nothing was written at all.
pub fn save(cx: &TaskContext, prepare: impl FnOnce(&Project) -> Result<Vec<PendingFile>>) -> Result<SaveReport> {
    let turn = turn(cx)?;
    let _turn = turn.take(cx)?;
    cx.edit(|project| project.take_back())?;

    let mut prepare = Some(prepare);
    let mut start = |project: &Project| match prepare.take() {
        Some(prepare) => start(project, prepare),
        None => Err(AppError::internal("A save was prepared twice")),
    };
    // A live value may have been shown between the two locks. It must not get into the file
    let started = cx.read(|project| if has_live(project) { Ok(None) } else { start(project).map(Some) })?;
    let started = match started {
        Some(started) => started,
        None => cx.edit(|project| {
            project.take_back()?;
            start(project)
        })?,
    };
    write_prepared(cx, &turn, started)
}

/// Like [`save`], after an edit that belongs to it. Take the save turn before editing so a reload
/// cannot replace the new state. Keep the same project lock until the files and their document
/// revisions are captured. A racing edit or undo must never become part of an approved write.
pub fn edit_and_save(
    cx: &TaskContext,
    edit: impl FnOnce(&mut Project) -> Result<()>,
    prepare: impl FnOnce(&Project) -> Result<Vec<PendingFile>>,
) -> Result<SaveReport> {
    let turn = turn(cx)?;
    let _turn = turn.take(cx)?;
    let started = cx.edit(|project| {
        project.take_back()?;
        edit(project)?;
        if has_live(project) {
            project.take_back()?;
        }
        start(project, prepare)
    })?;
    write_prepared(cx, &turn, started)
}

fn write_prepared(cx: &TaskContext, turn: &SaveTurn, started: Started) -> Result<SaveReport> {
    let Some((files, reservation)) = started.writing else { return Ok(SaveReport::default()) };
    turn.state.lock().writes += 1;

    let cx = cx.uncancellable();
    let count = started.jobs.len();
    let mut report = SaveReport::default();
    let mut saved = Vec::new();
    let mut notes = Vec::new();
    let mut unsaved_docs = HashSet::new();
    // Of the files that failed, what they were to hold, when something of it was written or may still be
    let mut half_written = Vec::new();
    reservation.run(|| {
        for (done, (job, states)) in started.jobs.into_iter().enumerate() {
            let _ = cx.progress(done, count);
            files.has_changed.set(false);
            let mut completed = HashSet::new();
            let partial = match write(job.write, &files, &mut completed) {
                Ok(()) => {
                    report.saved.push(job.name);
                    saved.extend(states);
                    None
                }
                Err(error) => {
                    tracing::error!("Couldn't save {}: {error}", job.name);
                    if !files.has_changed.get() {
                        completed.clear();
                    }
                    let (written, failed): (Vec<_>, _) = job.docs.into_iter().partition(|doc| completed.contains(doc));
                    unsaved_docs.extend(failed);
                    // The user may have a held file written later, and nothing here hears of that
                    let uncertain = files.has_changed.get() || error.code == ErrorCode::Held;
                    for (doc, state) in states {
                        if completed.contains(&doc) {
                            saved.push((doc, state));
                        } else if uncertain {
                            half_written.push((doc, state));
                        }
                    }
                    report.failed.push(FailedFile { name: job.name, error });
                    if written.is_empty() {
                        continue;
                    }
                    Some(written)
                }
            };
            if let Some(run) = job.on_saved {
                notes.push((run, partial));
            }
        }
    });
    // Before the project is locked: a command may have it locked while it waits to read one of the files
    drop(reservation);
    report.warnings = files.warnings.into_inner();

    let noted = cx.edit(|project| {
        let documents = project.parts.get_or_default::<super::Documents>();
        let written = saved.into_iter().map(|(doc, state)| (doc, state, unsaved_docs.contains(&doc)));
        for (doc, state, is_half) in written.chain(half_written.into_iter().map(|(doc, state)| (doc, state, true))) {
            match documents.state(doc) {
                Some(document) if is_half => document.end_half_save(state),
                Some(document) => document.end_save(state),
                // Closed in the meantime
                None => {}
            }
        }
        for (run, partial) in notes {
            run(project, partial.as_deref());
        }
        project.update_unsaved();
        Ok(())
    });
    match noted {
        // The project was closed. The files are written all the same
        Err(error) if !matches!(error.code, ErrorCode::NotFound | ErrorCode::Cancelled) => Err(error),
        _ => Ok(report),
    }
}

fn start(project: &Project, prepare: impl FnOnce(&Project) -> Result<Vec<PendingFile>>) -> Result<Started> {
    let files = prepare(project)?;
    if files.is_empty() {
        return Ok(Started { jobs: Vec::new(), writing: None });
    }
    let documents = project.documents();
    let states = |file: &PendingFile| {
        file.docs.iter().filter_map(|doc| Some((*doc, documents.begin_save(*doc)?))).collect::<Vec<_>>()
    };
    let jobs: Vec<_> =
        files.into_iter().map(|file| (states(&file), file)).map(|(states, file)| (file, states)).collect();

    let settings = project.shared.get::<Settings>();
    let options = WriteOptions {
        prev: settings.project.Project_Enable_Backup_Saves,
        backup: settings.project.Project_Enable_Comprehensive_Backups,
    };
    let files = project.parts.get::<ProjectFiles>()?.clone();
    // While the project is still locked. Otherwise a file could be closed and opened again before it is reserved, and the
    // old one would be read. This rarely waits, as other saves of the project have ended
    let paths: Vec<_> = jobs.iter().flat_map(|(file, _)| file.paths.iter().cloned()).collect();
    let reservation = files.reserve(&paths);
    Ok(Started {
        jobs,
        writing: Some((
            SaveFiles { files, options, warnings: RefCell::default(), has_changed: Cell::new(false) },
            reservation,
        )),
    })
}

fn write(write: Write, files: &SaveFiles, completed: &mut HashSet<DocId>) -> Result<()> {
    catch_unwind(AssertUnwindSafe(|| write(files, completed))).unwrap_or_else(|panic| {
        completed.clear();
        let text = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
        let details = format!("panic: {}", text.unwrap_or("no message"));
        Err(AppError::internal("Something went wrong inside Smithbox").with_details(details))
    })
}
