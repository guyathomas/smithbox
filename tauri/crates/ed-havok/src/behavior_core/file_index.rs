//! The names of the files in every binder with behaviors, for the list of the Behavior Editor (`HavokBehaviorFileIndex.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use parking_lot::{Mutex, MutexGuard};
use sb_contract::{AppError, ErrorCode, Part, Project, Result, TaskContext};
use sb_core::app_host::crash::guarded;
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use crate::bank::{Category, From, HavokBank, HavokBinder, Source};

/// The binders with behaviors, by name.
pub fn behavior_binders(project: &Project) -> Result<Vec<FileEntry>> {
    let model = project.parts.get::<ProjectModel>()?;
    let mut binders = Category::Behavior.binders(&model.locator).to_vec();
    // In upper case, as C# compares: an underscore comes after the letters
    binders.sort_by_cached_key(|binder| binder.name.to_uppercase());
    Ok(binders)
}

/// The binder with behaviors that has a name, such as `c0000`.
pub fn find_behavior_binder(project: &Project, name: &str) -> Result<FileEntry> {
    let binders = Category::Behavior.binders(&project.parts.get::<ProjectModel>()?.locator);
    binders.iter().find(|binder| same(&binder.name, name)).cloned().ok_or_else(|| {
        let words = project.shared.get::<Localization>();
        AppError::not_found(words.format("HAVOK_Select_No_Binder", &[&name]))
    })
}

/// As `OrdinalIgnoreCase` of .NET.
pub(super) fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_uppercase() == b.to_uppercase()
}

/// The names of files as they are in a binder, mostly with a folder.
pub type FileNames = Arc<[Arc<str>]>;

/// What is known about the binders with behaviors that aren't open.
#[derive(Debug, Clone, Default)]
pub struct BehaviorFiles(Arc<Index>);

impl Part for BehaviorFiles {}

#[derive(Debug, Default)]
struct Index {
    /// Locked while the binders are read.
    reading: Mutex<()>,
    /// The names in each binder that was read or was open. `None` for one that couldn't be read.
    binders: Mutex<HashMap<VfsPath, Option<FileNames>>>,
}

/// How far the index is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndexProgress {
    pub done: usize,
    pub total: usize,
    /// How many of those that are done couldn't be read.
    pub failed: usize,
}

impl IndexProgress {
    pub fn is_ready(&self) -> bool {
        self.done == self.total
    }
}

impl BehaviorFiles {
    /// Reads the binders that nobody has read yet. The names can be asked for while it runs. When another task is reading them
    /// already, it waits for that one. After it was cancelled, the next one goes on from there.
    pub fn load(cx: &TaskContext) -> Result<()> {
        let Self(index) = cx.edit(|project| Ok(project.parts.get_or_default::<Self>().clone()))?;
        let _reading = lock(cx, &index.reading)?;
        let (mut binders, source) = cx.read(|project| Ok((behavior_binders(project)?, Source::of(project)?)))?;
        binders.retain(|binder| !index.binders.lock().contains_key(&binder.path));
        // One that was open in the meantime has a newer list
        let note = |binder: &FileEntry, names| {
            index.binders.lock().entry(binder.path.clone()).or_insert(names);
        };
        let read = |binder: &FileEntry| {
            let names = source.file_names(From::Project, &binder.path)?;
            note(binder, Some(listed(&binder.path, names)));
            Ok(())
        };
        let failed = AtomicUsize::new(0);
        in_parallel(cx, "BHV_Havok_Indexing", &binders, read, |binder, error| {
            tracing::warn!("{error}");
            failed.fetch_add(1, Relaxed);
            note(binder, None);
        })?;
        let failed = failed.into_inner();
        if failed > 0 {
            let words = cx.shared().get::<Localization>();
            tracing::error!("{}", words.format("BHV_Havok_Index_Unreadable", &[&failed]));
        }
        Ok(())
    }

    pub fn progress(project: &Project) -> Result<IndexProgress> {
        let binders = Category::Behavior.binders(&project.parts.get::<ProjectModel>()?.locator);
        let mut progress = IndexProgress { total: binders.len(), ..IndexProgress::default() };
        if let Ok(Self(index)) = project.parts.get::<Self>() {
            let known = index.binders.lock();
            for names in binders.iter().filter_map(|binder| known.get(&binder.path)) {
                progress.done += 1;
                progress.failed += usize::from(names.is_none());
            }
        }
        Ok(progress)
    }

    /// The files that the Behavior Editor lists of a binder, each name once. Those of an open binder are as they are there,
    /// with changes that aren't saved. `None` for one that isn't open and that wasn't read yet or can't be.
    pub fn names(project: &Project, binder: &VfsPath) -> Option<FileNames> {
        let bank = project.parts.get::<HavokBank>().ok();
        if let Some(open) = bank.and_then(|bank| bank.binder(binder)) {
            return Some(names_of(open));
        }
        let Self(index) = project.parts.get::<Self>().ok()?;
        let binders = index.binders.lock();
        binders.get(binder)?.clone()
    }

    /// Takes over the list of a binder that the bank closes, which can be another one than was read here. After changes that
    /// are thrown away it has to be read again.
    pub(crate) fn closed(project: &Project, binder: &HavokBinder) {
        let (Ok(Self(index)), Ok(model)) = (project.parts.get::<Self>(), project.parts.get::<ProjectModel>()) else {
            return;
        };
        if Category::Behavior.binders(&model.locator).iter().any(|entry| entry.path == binder.path) {
            let mut binders = index.binders.lock();
            match project.documents().is_unsaved(binder.id) {
                true => binders.remove(&binder.path),
                false => binders.insert(binder.path.clone(), Some(names_of(binder))),
            };
        }
    }
}

fn names_of(binder: &HavokBinder) -> FileNames {
    binder.files(Category::Behavior).map(|file| file.name.clone()).collect()
}

/// As [`HavokBinder::files`].
fn listed(binder: &VfsPath, names: Vec<String>) -> FileNames {
    let mut seen = HashSet::new();
    let names = names.into_iter().map(Arc::<str>::from);
    names.filter(|name| Category::Behavior.lists(binder.as_str(), name) && seen.insert(name.clone())).collect()
}

/// Waits for a lock that another task has while it reads files.
pub(super) fn lock<'a>(cx: &TaskContext, mutex: &'a Mutex<()>) -> Result<MutexGuard<'a, ()>> {
    loop {
        if let Some(guard) = mutex.try_lock_for(Duration::from_millis(50)) {
            return Ok(guard);
        }
        cx.check()?;
    }
}

/// Runs something for one file. A panic is an error of that file, as every exception is in C#. The threads of [`in_parallel`]
/// belong to no command, so a panic on one of them would even end the program.
pub(super) fn caught(run: impl FnOnce() -> Result<()>) -> Result<()> {
    guarded(run).unwrap_or_else(|| Err(AppError::internal("Something went wrong inside Smithbox")))
}

/// Works on many binders at once, with half of the cores because each is unpacked as a whole. Shows the progress with a text
/// that takes the number of those that are done and that of all. `failed` gets the error of a binder, and the others go on.
/// Only `Cancelled` ends it.
pub(super) fn in_parallel<T: Sync>(
    cx: &TaskContext,
    text: &str,
    items: &[T],
    work: impl Fn(&T) -> Result<()> + Sync,
    failed: impl Fn(&T, AppError) + Sync,
) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let show = |done: usize| {
        cx.message(words.format(text, &[&done, &items.len()]));
        cx.progress(done, items.len())
    };
    let run = || {
        while let Some(item) = items.get(next.fetch_add(1, Relaxed)) {
            let one = || {
                cx.check()?;
                match caught(|| work(item)) {
                    Err(error) if error.code != ErrorCode::Cancelled => failed(item, error),
                    result => result?,
                }
                show(done.fetch_add(1, Relaxed) + 1)
            };
            let result = one();
            if result.is_err() {
                next.store(items.len(), Relaxed);
                return result;
            }
        }
        Ok(())
    };
    if items.is_empty() {
        return cx.check();
    }
    show(0)?;
    let threads = (thread::available_parallelism().map_or(1, usize::from) / 2).min(items.len());
    thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
        let first = run();
        let join =
            |other: thread::ScopedJoinHandle<_>| other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        others.into_iter().map(join).fold(first, Result::and)
    })
}

#[cfg(test)]
mod tests {
    use sb_contract::{Host, Registry, Shared};

    use super::*;

    #[test]
    fn only_a_cancelled_item_ends_the_others() {
        let cx = TaskContext::detached(&Host::new(Shared::default(), Registry::default()), None);
        let failed = Mutex::new(Vec::new());
        let note = |item: &i32, error: AppError| failed.lock().push((*item, error.code));
        let work = |item: &i32| match item % 3 {
            0 => Ok(()),
            1 => Err(AppError::invalid("An error")),
            _ => panic!("a panic"),
        };
        in_parallel(&cx, "", &[0, 1, 2, 3, 4, 5], work, note).unwrap();
        failed.lock().sort_by_key(|(item, _)| *item);
        let (invalid, internal) = (ErrorCode::Invalid, ErrorCode::Internal);
        assert_eq!(*failed.lock(), [(1, invalid), (2, internal), (4, invalid), (5, internal)]);

        let ended = in_parallel(&cx, "", &[0], |_| Err(AppError::cancelled()), note);
        assert_eq!(ended.unwrap_err().code, ErrorCode::Cancelled);
        assert_eq!(failed.lock().len(), 4);
    }
}
