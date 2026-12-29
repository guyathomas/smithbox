//! Reads containers, outside of any lock of the project.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;
use sb_containers::{Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{AppError, ChangedIds, DocId, Event, Project, ProjectType, Result, TaskContext};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::Text;
use sb_scripts::fmg::Fmg;
use sb_settings::{Localization, Settings};

use super::doc::{LooseFile, SavedLoose};
use super::loading::{compare_ahead, log_failure, EDITOR};
use super::names::Naming;
use super::{text_of, FmgDoc, Origin, TextBanks, Which};

/// What a file had in it.
#[derive(Clone)]
pub(super) struct ReadFile {
    pub compression: DcxType,
    pub fmgs: Vec<ReadFmg>,
    loose: Option<SavedLoose>,
}

#[derive(Clone)]
pub(super) struct ReadFmg {
    pub id: i32,
    pub member_path: String,
    pub repeated: Option<Vec<u8>>,
    pub fmg: Arc<Fmg>,
}

/// How the files of a game are read.
#[derive(Clone, Copy)]
pub(super) struct Reader {
    pub game: ProjectType,
    pub options: ReadOptions,
}

impl Reader {
    pub fn new(game: ProjectType, settings: &Settings) -> Result<Self> {
        Ok(Self { game, options: read_options(containers_game(game)?, settings) })
    }

    /// `ReadFmgWrappers` and `LoadFmg`. One FMG that can't be read makes the whole file one, as in C#.
    fn read(&self, file: &FileEntry, bytes: &[u8]) -> Result<ReadFile> {
        if is_loose(file) {
            let (fmg, compression) = sb_containers::read_file_with::<Fmg>(bytes, &self.options)?;
            let fmg = ReadFmg { id: -1, member_path: file.name.clone(), repeated: None, fmg: Arc::new(fmg) };
            return Ok(ReadFile { compression, fmgs: vec![fmg], loose: None });
        }
        let (binder, compression) = AnyBinder::read(self.game, bytes, &self.options)?;
        let mut counts = BTreeMap::new();
        let mut files = Vec::new();
        for file in binder.files() {
            if let Some(path) = fmg_path(file) {
                *counts.entry((file.id, path)).or_insert(0usize) += 1;
                files.push((file, path));
            }
        }
        let fmgs = in_parallel(&files, 4, |&(file, path)| {
            match Fmg::from_bytes_with(&file.bytes, self.options.ignore_asserts) {
                Ok(fmg) => {
                    let repeated = (counts[&(file.id, path)] > 1).then(|| file.bytes.clone());
                    Ok(ReadFmg { id: file.id, member_path: path.to_owned(), repeated, fmg: Arc::new(fmg) })
                }
                Err(error) => {
                    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
                    let error = AppError::from(error);
                    Err(AppError { message: format!("{name}: {}", error.message), ..error })
                }
            }
        });
        Ok(ReadFile { compression, fmgs: fmgs.into_iter().collect::<Result<_>>()?, loose: None })
    }

    /// Reads a file of a bank, and the game's copy of it when `vanilla` is given. When both are the same, they share the texts.
    pub fn read_pair(
        &self,
        file: &FileEntry,
        ours: &Origin,
        vanilla: Option<&Origin>,
    ) -> (Result<ReadFile>, Option<Result<ReadFile>>) {
        let loose = is_loose(file) && !ours.is_vanilla;
        let in_project = loose && ours.files.project().exists(&file.path);
        let source = if in_project { ours.files.project() } else { ours.fs() };
        let bytes = source.read(&file.path);
        let read = bytes.as_ref().map_err(Clone::clone).and_then(|bytes| {
            let mut read = self.read(file, bytes)?;
            if loose {
                read.loose = Some(Arc::new(Mutex::new(LooseFile { in_project, bytes: bytes.clone() })));
            }
            Ok(read)
        });
        let vanilla = vanilla.filter(|vanilla| vanilla.fs().exists(&file.path)).map(|vanilla| {
            let source = vanilla.fs().source(&file.path);
            if source.is_some() && source == ours.fs().source(&file.path) {
                return read.clone();
            }
            let theirs = vanilla.fs().read(&file.path)?;
            match &bytes {
                Ok(bytes) if bytes[..] == theirs[..] => read.clone(),
                _ => self.read(file, &theirs),
            }
        });
        (read, vanilla)
    }
}

pub(super) fn is_loose(file: &FileEntry) -> bool {
    &*file.extension == "fmg"
}

/// The full name of an FMG in a binder. `None` for other files.
pub(super) fn fmg_path(file: &sb_containers::BinderFile) -> Option<&str> {
    // Case counts, and it can be anywhere in the name, as in C#
    file.name.as_deref().filter(|name| name.contains(".fmg"))
}

/// A binder of either kind.
pub(super) enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl AnyBinder {
    pub fn read(game: ProjectType, data: &[u8], options: &ReadOptions) -> Result<(Self, DcxType)> {
        Ok(match game {
            ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R => {
                let (binder, compression) = sb_containers::read_file_with::<Bnd3>(data, options)?;
                (Self::Bnd3(binder), compression)
            }
            _ => {
                let (binder, compression) = sb_containers::read_file_with::<Bnd4>(data, options)?;
                (Self::Bnd4(binder), compression)
            }
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Bnd3(binder) => binder.to_bytes()?,
            Self::Bnd4(binder) => binder.to_bytes()?,
        })
    }

    pub fn files(&self) -> &[sb_containers::BinderFile] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
        }
    }

    pub fn files_mut(&mut self) -> &mut [sb_containers::BinderFile] {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }
}

/// The FMGs of a file with their ids. Those of the project are opened as documents: `<path>|<ID>`.
pub(super) fn to_docs(
    project: &mut Project,
    game: ProjectType,
    file: &FileEntry,
    read: ReadFile,
    is_open: bool,
) -> Result<Vec<FmgDoc>> {
    let path = file.path.as_str();
    let mut docs: Vec<FmgDoc> = Vec::with_capacity(read.fmgs.len());
    for ReadFmg { id, member_path, repeated, fmg } in read.fmgs {
        let doc = match is_open {
            true => {
                let earlier = docs.iter().filter(|other| other.fmg_id == id).count();
                let key = match (is_loose(file), earlier) {
                    (true, _) => path.to_owned(),
                    (false, 0) => format!("{path}|{id}"),
                    (false, earlier) => format!("{path}|{id}#{earlier}"),
                };
                project.open_doc(DocKey::new(EDITOR, key), UnsavedRule::AnyEdit)
            }
            false => Ok(DocId(project.new_id())),
        }?;
        let count = u32::try_from(fmg.entries.len()).map_err(|error| AppError::internal(error.to_string()))?;
        let naming = Naming::of(game, path, id);
        let mut fmg = FmgDoc::new(id, member_path, naming, fmg);
        if is_open {
            fmg.occurrence = repeated.map(|bytes| Arc::new(Mutex::new(bytes)));
            fmg.loose = read.loose.clone();
        }
        fmg.set_ids(doc, project.ids(count));
        docs.push(fmg);
    }
    Ok(docs)
}

impl TextBanks {
    /// Puts in what was read, or why it couldn't be.
    pub(super) fn fill(&mut self, which: Which, index: usize, read: Result<(DcxType, Vec<FmgDoc>)>) {
        let Some(container) = self.bank_mut(which).and_then(|bank| bank.containers.get_mut(index)) else { return };
        match read {
            Ok((compression, docs)) => {
                container.compression = compression;
                container.problem = None;
                container.fmgs = Some(docs);
                self.add_places(which, index);
            }
            Err(error) => container.problem = Some(error),
        }
    }
}

/// A container that somebody wants to read.
struct Job {
    file: FileEntry,
    ours: Origin,
    vanilla: Option<Origin>,
    bank: String,
    reader: Reader,
    text: Text,
    reading: Arc<Mutex<()>>,
}

impl Job {
    /// `None` when there is nothing to read: somebody else did it, or the container was closed.
    fn new(project: &Project, container: u32) -> Result<Option<Self>> {
        let Ok(banks) = project.parts.get::<TextBanks>() else { return Ok(None) };
        let Some((which, index)) = banks.place_of(container) else { return Ok(None) };
        let Some(bank) = banks.bank(which) else { return Ok(None) };
        let container = &bank.containers[index];
        let (false, Some(ours)) = (container.is_read(), &bank.origin) else { return Ok(None) };
        let mut twins = banks.vanilla.containers.iter().filter(|other| other.file.path == container.file.path);
        let is_wanted = which != Which::Vanilla && twins.any(|twin| !twin.is_read());
        Ok(Some(Self {
            file: container.file.clone(),
            ours: ours.clone(),
            vanilla: banks.vanilla.origin.clone().filter(|_| is_wanted),
            bank: bank.name.clone(),
            reader: Reader::new(
                project.parts.get::<ProjectModel>()?.descriptor.project_type,
                &project.shared.get::<Settings>(),
            )?,
            text: text_of(project.shared.get::<Localization>()),
            reading: container.reading.clone(),
        }))
    }
}

/// Reads those of these containers that aren't read yet, and the game's copies of them. The answer is how many were. One that
/// can't be read has a [`problem`](super::Container::problem) then, which is also in the log.
///
/// Texts that are open are never replaced: whoever comes second waits for the first and finds them read.
pub fn read_containers(cx: &TaskContext, containers: &[u32]) -> Result<usize> {
    let results = in_parallel(containers, 1, |container| read_container(cx, *container));
    let read = results.into_iter().collect::<Result<Vec<_>>>()?;
    Ok(read.into_iter().filter(|is_new| *is_new).count())
}

pub(super) fn read_container(cx: &TaskContext, id: u32) -> Result<bool> {
    let Some(job) = cx.read(|project| Job::new(project, id))? else { return Ok(false) };
    // No lock of the project is held here, and whoever has this one takes them only for a moment
    let turn = loop {
        match job.reading.try_lock_for(Duration::from_millis(50)) {
            Some(turn) => break turn,
            None => cx.check()?,
        }
    };
    let is_done = |project: &Project| Ok(Job::new(project, id)?.is_none());
    if cx.read(is_done)? {
        return Ok(false);
    }
    let (read, vanilla) = job.reader.read_pair(&job.file, &job.ours, job.vanilla.as_ref());
    log_failure(&job.text, &job.file, &job.bank, read.as_ref().err());
    log_failure(&job.text, &job.file, "Vanilla", vanilla.as_ref().and_then(|read| read.as_ref().err()));
    let mut results = Some((read, vanilla));
    let is_read = cx.edit(|project| {
        let game = job.reader.game;
        let find = |project: &Project| project.parts.get::<TextBanks>().ok().and_then(|banks| banks.place_of(id));
        // Closed meanwhile, or loaded again
        let (Some((which, index)), Some((read, vanilla))) = (find(project), results.take()) else { return Ok(false) };
        // Before the documents, whose version it is
        let version = project.next_version();
        let read = with_docs(project, game, &job.file, read, which == Which::Primary);
        let vanilla = vanilla.map(|read| with_docs(project, game, &job.file, read, false));
        let docs = read.as_ref().map(|(_, docs)| docs.iter().map(|doc| doc.id).collect::<Vec<_>>());
        let docs = docs.unwrap_or_default();
        let is_read = read.is_ok();
        let banks = project.parts.get_mut::<TextBanks>()?;
        let same = |other: &super::Container| other.file.path == job.file.path && !other.is_read();
        if let Some((vanilla, index)) = vanilla.zip(banks.vanilla.containers.iter().position(same)) {
            banks.fill(Which::Vanilla, index, vanilla);
        }
        banks.fill(which, index, read);
        if which == Which::Primary && !docs.is_empty() {
            let (project_id, ids) = (project.id, ChangedIds::All);
            let changed = DocChanged { project: project_id, cause: Cause::Replace, version, docs, ids };
            project.emit(Event::DocChanged(changed));
        }
        Ok(is_read)
    })?;
    drop(turn);
    if is_read {
        compare_ahead(cx, Some(id));
    }
    Ok(is_read)
}

fn with_docs(
    project: &mut Project,
    game: ProjectType,
    file: &FileEntry,
    read: Result<ReadFile>,
    is_open: bool,
) -> Result<(DcxType, Vec<FmgDoc>)> {
    let read = read?;
    let compression = read.compression;
    Ok((compression, to_docs(project, game, file, read, is_open)?))
}

/// The results in the order of the items. No thread is started for fewer than `least` items.
pub(super) fn in_parallel<T: Sync, R: Send>(items: &[T], least: usize, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, usize::from).min(8).min(items.len() / least);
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
