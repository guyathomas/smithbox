//! Reads event files, outside of any lock of the project (`EmevdFileWrapper.EnsureLoaded`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;
use sb_containers::{DcxType, ReadOptions};
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{AppError, ChangedIds, DocId, Event as Announced, Project, ProjectType, Result, TaskContext};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_scripts::emeld::Emeld;
use sb_scripts::emevd::{Emevd, Event};
use sb_settings::Settings;

use super::actions::to_u32;
use super::comments::{self, ReadComments};
use super::compare::same_event;
use super::data::{Content, EmevdData, EventDoc, EventFile, GameCopy, GameEvents, Source};
use super::loading::EDITOR;
use super::{text_of, words};

/// What a file had in it.
pub(super) struct ReadFile {
    stored: Arc<[u8]>,
    compression: DcxType,
    head: Emevd,
    events: Vec<Arc<Event>>,
    vanilla: Option<GameEvents>,
    comments: ReadComments,
}

/// A file that somebody wants to read.
pub(super) struct Job {
    pub name: String,
    pub path: VfsPath,
    pub source: Source,
    pub files: ProjectFiles,
    pub options: ReadOptions,
    pub text: Text,
    reading: Arc<Mutex<()>>,
}

pub(super) fn options_of(game: ProjectType, settings: &Settings) -> Result<ReadOptions> {
    Ok(read_options(containers_game(game)?, settings))
}

/// The unmodified game file, including its properties and original order of events.
/// Both loose scripts and scripts in a regulation use the editor's normal read options.
pub fn read_vanilla(cx: &TaskContext, id: u32) -> Result<Option<Emevd>> {
    let (source, files, options) = cx.read(|project| {
        let file = EmevdData::of(project)?.file(id)?;
        let model = project.parts.get::<ProjectModel>()?;
        let options = options_of(model.descriptor.project_type, &project.shared.get::<Settings>())?;
        Ok((super::loading::Input::of(file), model.files.clone(), options))
    })?;
    let Some(bytes) = source.vanilla(&files)? else { return Ok(None) };
    Ok(Some(sb_containers::read_file_with::<Emevd>(&bytes, &options)?.0))
}

impl Job {
    /// `None` when there is nothing to read: somebody else did it, or the editor was closed.
    fn new(project: &Project, file: u32) -> Result<Option<Self>> {
        let Ok(data) = EmevdData::of(project) else { return Ok(None) };
        let Ok(file) = data.file(file) else { return Ok(None) };
        if file.content.is_some() {
            return Ok(None);
        }
        let model = project.parts.get::<ProjectModel>()?;
        let options = options_of(model.descriptor.project_type, &project.shared.get::<Settings>())?;
        Ok(Some(Self::of(file, &model.files, options, &text_of(words(project)))))
    }

    pub fn of(file: &EventFile, files: &ProjectFiles, options: ReadOptions, text: &Text) -> Self {
        Self {
            name: file.name.clone(),
            path: file.path.clone(),
            source: file.source.clone(),
            files: files.clone(),
            options,
            text: text.clone(),
            reading: file.reading.clone(),
        }
    }

    /// Why it failed is in the log.
    pub fn read(&self) -> Result<ReadFile> {
        let path = self.path.as_str();
        let bytes = match &self.source {
            Source::Loose { .. } => self.files.fs().try_read(&self.path),
            Source::Regulation(entry) => Ok(Some(entry.data.clone())),
        };
        let bytes = bytes.map_err(|error| self.failed(error))?.ok_or_else(|| {
            let message = (self.text)("EMEVD_Data_Log_Failed_to_Find_File", &[path]);
            tracing::error!("{message}");
            AppError::not_found(message)
        })?;
        let (mut emevd, compression) = self.parse(&bytes).map_err(|error| self.failed(error))?;
        if let Source::Loose { names: Some(names) } = &self.source {
            if let Err(error) = self.add_names(&mut emevd, names) {
                let message = (self.text)("EMEVD_Data_Log_Failed_to_Read_Emeld", &[names.as_str()]);
                tracing::error!("{message} {error}");
            }
        }
        let events: Vec<_> = std::mem::take(&mut emevd.events).into_iter().map(Arc::new).collect();
        let vanilla = self.read_vanilla(&bytes, &events).unwrap_or_else(|error| {
            tracing::warn!("The game's copy of {path} can't be compared: {error}");
            None
        });
        let comments = comments::read(&self.files, &self.name, &self.text);
        Ok(ReadFile { stored: bytes, compression, head: emevd, events, vanilla, comments })
    }

    fn failed(&self, error: AppError) -> AppError {
        let message = (self.text)("EMEVD_Data_Log_Failed_to_Read_File", &[self.path.as_str()]);
        tracing::error!("{message} {error}");
        let reason = error.message.clone();
        AppError { message, ..error.with_details(reason) }
    }

    fn parse(&self, bytes: &[u8]) -> Result<(Emevd, DcxType)> {
        Ok(sb_containers::read_file_with::<Emevd>(bytes, &self.options)?)
    }

    fn add_names(&self, emevd: &mut Emevd, path: &VfsPath) -> Result<()> {
        if let Some(bytes) = self.files.fs().try_read(path)? {
            let names = sb_containers::read_file_with::<Emeld>(&bytes, &self.options)?.0;
            emevd.import_emeld(&names, true);
        }
        Ok(())
    }

    /// The game's events. Those that are the same share their memory with ours, which also makes comparing them fast. Empty when the
    /// game doesn't have the file.
    fn read_vanilla(&self, ours: &[u8], events: &[Arc<Event>]) -> Result<Option<GameEvents>> {
        let theirs = match &self.source {
            Source::Loose { .. } => {
                let (vanilla, fs) = (self.files.vanilla(), self.files.fs());
                let source = vanilla.source(&self.path);
                if source.is_some() && source == fs.source(&self.path) {
                    return Ok(Some(by_id(events.iter().cloned())));
                }
                vanilla.try_read(&self.path)?
            }
            Source::Regulation(entry) => match &entry.vanilla {
                GameCopy::Unreadable => return Ok(None),
                GameCopy::Missing => None,
                GameCopy::Found(data) => Some(data.clone()),
            },
        };
        let Some(theirs) = theirs else { return Ok(Some(GameEvents::new())) };
        if *theirs == *ours {
            return Ok(Some(by_id(events.iter().cloned())));
        }
        let ours = by_id(events.iter().cloned());
        let mut theirs = by_id(self.parse(&theirs)?.0.events.into_iter().map(Arc::new));
        for (id, theirs) in &mut theirs {
            for (ours, theirs) in ours.get(id).into_iter().flatten().zip(theirs) {
                if same_event(ours, theirs) {
                    *theirs = ours.clone();
                }
            }
        }
        Ok(Some(theirs))
    }
}

fn by_id(events: impl Iterator<Item = Arc<Event>>) -> GameEvents {
    let mut all: GameEvents = HashMap::new();
    for event in events {
        all.entry(event.id).or_default().push(event);
    }
    all
}

impl EmevdData {
    /// Opens a file that was read as a document. `ids` are the project's, for each event with its lines.
    pub(super) fn fill(&mut self, file: u32, doc: DocId, read: ReadFile, ids: &[std::ops::Range<u32>]) {
        let ReadFile { stored, compression, head, events, vanilla, comments } = read;
        let mut docs = Vec::with_capacity(events.len());
        for (event, ids) in events.into_iter().zip(ids) {
            self.own(file, ids.start, ids.clone());
            docs.push(EventDoc { uid: ids.start, event, lines: (ids.start + 1..ids.end).collect() });
        }
        let Some(file) = self.file_mut(file) else { return };
        let mut content = Content::new(doc, stored, compression, head, docs);
        content.vanilla = vanilla;
        content.attach(comments);
        file.problem = None;
        file.content = Some(content);
    }
}

/// An id for each event of a file and one for each of its lines.
pub(super) fn ids_for(project: &Project, read: &ReadFile) -> Result<Vec<std::ops::Range<u32>>> {
    read.events.iter().map(|event| Ok(project.ids(to_u32(event.instructions.len() + 1)?))).collect()
}

pub(super) fn open(project: &mut Project, path: &VfsPath) -> Result<DocId> {
    project.open_doc(DocKey::new(EDITOR, path.as_str()), UnsavedRule::Differs)
}

/// Tells everyone about a change that isn't a step. Without ids it is the whole document. Without a document it is only for the pages
/// whose answers name none.
pub(super) fn announce(project: &Project, version: u32, doc: Option<DocId>, ids: &[u32]) {
    let ids = if ids.is_empty() { ChangedIds::All } else { ChangedIds::These(ids.to_vec()) };
    let changed =
        DocChanged { project: project.id, cause: Cause::Replace, version, docs: doc.into_iter().collect(), ids };
    project.emit(Announced::DocChanged(changed));
}

/// Reads those of these files that aren't read yet. The answer is how many were. One that can't be read has a
/// [`problem`](EventFile::problem) then, which is also in the log; the next call tries it again.
///
/// Events that are open are never replaced: whoever comes second waits for the first and finds them read.
pub fn read_files(cx: &TaskContext, files: &[u32]) -> Result<usize> {
    let results = in_parallel(files, |file| read_file(cx, *file));
    let read = results.into_iter().collect::<Result<Vec<_>>>()?;
    Ok(read.into_iter().filter(|is_new| *is_new).count())
}

/// As [`read_files`]. False when it was read already, or couldn't be.
pub fn read_file(cx: &TaskContext, id: u32) -> Result<bool> {
    cx.check()?;
    let Some(job) = cx.read(|project| Job::new(project, id))? else { return Ok(false) };
    // No lock of the project is held here, and whoever has this one takes them only for a moment
    let turn = loop {
        match job.reading.try_lock_for(Duration::from_millis(50)) {
            Some(turn) => break turn,
            None => cx.check()?,
        }
    };
    if cx.read(|project| Ok(Job::new(project, id)?.is_none()))? {
        return Ok(false);
    }
    let mut read = Some(job.read());
    let is_read = cx.edit(|project| {
        // Closed meanwhile, or loaded again
        let is_there = EmevdData::of(project).is_ok_and(|data| data.file(id).is_ok());
        let Some(read) = read.take().filter(|_| is_there) else { return Ok(false) };
        // Before the document, whose version it is
        let version = project.next_version();
        let read = read.and_then(|read| {
            let ids = ids_for(project, &read)?;
            let doc = open(project, &job.path)?;
            Ok((doc, read, ids))
        });
        let doc = match read {
            Ok((doc, read, ids)) => {
                project.parts.get_mut::<EmevdData>()?.fill(id, doc, read, &ids);
                doc
            }
            Err(error) => {
                let file = project.parts.get_mut::<EmevdData>()?.file_mut(id);
                let is_known = file.is_none_or(|file| {
                    let old = file.problem.replace(error);
                    old.is_some() && old == file.problem
                });
                if !is_known {
                    announce(project, version, None, &[]);
                }
                return Ok(false);
            }
        };
        announce(project, version, Some(doc), &[]);
        Ok(true)
    })?;
    drop(turn);
    Ok(is_read)
}

/// The results in the order of the items.
pub(super) fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, usize::from).min(8).min(items.len());
    if threads < 2 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        while let Some((index, item)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
            done.push((index, work(item)));
        }
        done
    };
    let mut results: Vec<(usize, R)> = thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
        let mut results = run();
        for other in others {
            results.extend(other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        results
    });
    results.sort_unstable_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}
