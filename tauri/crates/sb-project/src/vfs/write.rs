//! The writing of project files. The rule for all of it: at every moment, also when the program or the computer stops
//! there, each file is completely the old one or completely the new one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Local;
use parking_lot::Mutex;

use super::disk::Disk;
use super::guard::{changed, Directory, ProtectedCopy, Watched};
use super::journal::{self, Journal, Stamp};
use super::operations::{copy_new, sync_folder, write_new};
use super::VfsPath;

const HOUR: Duration = Duration::from_secs(3600);

pub(super) struct NewFile<'a> {
    pub path: &'a VfsPath,
    pub data: &'a [u8],
    pub target: &'a Watched,
}

pub(super) struct Copies {
    pub prev: bool,
    pub original: bool,
    pub backup: bool,
}

#[derive(Debug)]
pub(super) enum Failure<'a> {
    /// Nothing was changed.
    Unchanged(&'a VfsPath, io::Error),
    /// Some files are new, some are old. What is needed to put that right stays, under this id.
    Half { id: String, error: io::Error },
}

struct Planned<'a> {
    new: &'a NewFile<'a>,
    target: Watched,
    temporary: Watched,
    old: Option<Watched>,
    previous: Option<Watched>,
    before: Option<Stamp>,
    after: Stamp,
}

/// Removed when the save is over, however it ends.
#[derive(Default)]
struct Leftovers(Vec<Watched>);

impl Leftovers {
    fn create(&mut self, path: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<Watched> {
        let folder = Directory::at(path.parent().ok_or_else(|| changed(path))?)?;
        let mut file = fs::File::create_new(path)?;
        let result = write(&mut file);
        // On macOS restoring the source's older modification time can move the copy's
        // creation time back too. Read its final identity from the handle we created.
        let identity = sb_settings::settings::FileIdentity::of(&file)?;
        drop(file);
        folder.check()?;
        let staged = Watched::at(path)?;
        if !staged.is_file() || !staged.belongs_to(&identity) {
            return Err(changed(path));
        }
        self.0.push(staged.clone());
        result?;
        Ok(staged)
    }
}

impl Drop for Leftovers {
    fn drop(&mut self) {
        for file in self.0.drain(..) {
            // Most are gone already. One that stays does no harm
            let _ = file.remove();
        }
    }
}

/// Replaces all of the files or none. The caller has reserved them.
pub(super) fn write_all<'a>(
    disk: &Disk,
    files: &'a [NewFile<'a>],
    copies: &Copies,
    keep_journal: bool,
    protected: &[ProtectedCopy],
) -> Result<(), Failure<'a>> {
    let id = journal::new_id();
    let mut leftovers = Leftovers::default();
    let mut planned = Vec::with_capacity(files.len());

    // The new files first: they are what may not fit on the disk
    for new in files {
        let plan = (|| {
            disk.opened.check()?;
            new.target.check_project(disk, new.path)?;
            let target = new.target.prepare()?;
            let before = target.is_file().then(|| Stamp::new(&target.path.metadata()?)).transpose()?;
            let previous = (copies.prev && before.is_some())
                .then(|| Watched::at(&journal::with_suffix(&target.path, ".prev")))
                .transpose()?;
            let name = journal::temporary(&target.path, &id);
            let temporary = leftovers.create(&name, |out| write_new(out, new.data))?;
            let after = Stamp::new(&temporary.path.metadata()?)?;
            io::Result::Ok(Planned { new, target, temporary, old: None, previous, before, after })
        })();
        planned.push(plan.map_err(|error| Failure::Unchanged(new.path, error))?);
    }

    let count = planned.len();
    for (i, plan) in planned.iter_mut().enumerate().filter(|(_, plan)| plan.before.is_some()) {
        let result = (|| {
            let file = &plan.target.path;
            plan.target.check()?;
            if copies.backup {
                back_up(disk, file, &id)?;
            }
            if copies.original {
                keep_original(file, &id)?;
            }
            // Becomes the .prev at the end, so that a save that fails leaves the last .prev too. The last file needs none
            // to be put back
            if copies.prev || i + 1 < count {
                let old = journal::old(file, &id);
                plan.old = Some(leftovers.create(&old, |out| copy_new(file, out))?);
            }
            io::Result::Ok(())
        })();
        result.map_err(|error| Failure::Unchanged(plan.new.path, error))?;
    }

    let mut journal = None;
    if keep_journal && planned.len() > 1 {
        let result = write_journal(disk, &id, &planned);
        journal = Some(result.map_err(|error| Failure::Unchanged(planned[0].new.path, error))?);
    }

    let mut installed = Vec::with_capacity(count);
    for (i, plan) in planned.iter().enumerate() {
        let publish = plan.target.check_project(disk, plan.new.path).and_then(|()| {
            plan.temporary.install_after(&plan.target, || protected.iter().try_for_each(ProtectedCopy::check))
        });
        let (error, mut incomplete) = match publish {
            Err(error) => (error, false),
            Ok(()) => match plan.temporary.moved_to(&plan.target) {
                Ok(receipt) => {
                    installed.push(receipt);
                    continue;
                }
                Err(error) => (error, true),
            },
        };
        for (done, receipt) in planned[..i].iter().zip(&installed).rev() {
            let result = match &done.old {
                Some(old) => done.target.restore(receipt, old, &done.temporary),
                None => receipt.remove(),
            };
            if let Err(second) = result {
                tracing::error!("Couldn't put {} back: {second}", receipt.path.display());
                incomplete = true;
            }
        }
        if incomplete {
            leftovers.0.clear();
            return Err(Failure::Half { id, error });
        }
        // The new files go before the journal, or a start in between would finish a save that was reported as failed
        drop(leftovers);
        if let Some(journal) = journal {
            journal.remove();
        }
        return Err(Failure::Unchanged(plan.new.path, error));
    }

    let mut folders: Vec<_> = planned.iter().filter_map(|plan| plan.target.path.parent()).collect();
    folders.dedup();
    folders.into_iter().for_each(sync_folder);
    if let Some(journal) = journal {
        journal.remove();
    }
    for plan in &planned {
        let (Some(old), Some(previous)) = (&plan.old, &plan.previous) else { continue };
        if let Err(error) = old.install(previous) {
            // The save itself is done. The old file stays under its other name
            tracing::warn!("Couldn't rename {} to .prev: {error}", old.path.display());
            leftovers.0.retain(|item| item.path != old.path);
        }
    }
    drop(leftovers);
    for plan in planned {
        if plan.target.folder.check().is_ok() {
            journal::remove_leftovers(&plan.target.path, HOUR);
        }
    }
    Ok(())
}

fn write_journal(disk: &Disk, id: &str, planned: &[Planned]) -> io::Result<Journal> {
    let entries = planned.iter().map(|plan| {
        let path = plan.target.path.strip_prefix(&disk.root).map_err(io::Error::other)?;
        let path = path.to_str().and_then(|path| VfsPath::new(path).ok());
        let path = path.ok_or_else(|| io::Error::other("The name of a folder isn't allowed"))?;
        Ok(journal::Entry {
            path,
            before: plan.before,
            after: plan.after,
            folder: Some(plan.target.folder.version()),
            // An obstructing directory can be removed before recovery. Only a file
            // that would have been overwritten needs to match its previous revision.
            original: plan.before.and_then(|_| plan.target.version()),
            pending: plan.temporary.version(),
            copy: plan.old.as_ref().and_then(Watched::version),
            publication: Some(journal::Publication::new(&plan.temporary, plan.new.data)?),
        })
    });
    Journal::write(&disk.root, id, &entries.collect::<io::Result<Vec<_>>>()?)
}

/// Two copies never take the same name.
static NAMING: Mutex<()> = Mutex::new(());

/// Gives the first path that is free: `make` gets the time, with a number from the second try on.
fn free_name(make: impl Fn(&str) -> PathBuf) -> PathBuf {
    let time = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let free = |path: &PathBuf| path.symlink_metadata().is_err();
    let first = make(&time);
    if free(&first) {
        return first;
    }
    (2..).map(|n| make(&format!("{time}_{n}"))).find(free).unwrap_or(first)
}

/// `.backup/<time>/<name>`, as the C# program. There, two files with the same name in one second overwrite each other.
fn back_up(disk: &Disk, file: &Path, id: &str) -> io::Result<()> {
    let name = file.file_name().unwrap_or_default();
    let _naming = NAMING.lock();
    let backup = free_name(|time| disk.root.join(".backup").join(time).join(name));
    disk.opened.check()?;
    Directory::internal(&disk.root, backup.parent().unwrap_or(&disk.root))?.create()?;
    copy_whole(file, &backup, id)
}

/// `.bak`, which is never written again.
fn keep_original(file: &Path, id: &str) -> io::Result<()> {
    let copy = journal::with_suffix(file, ".bak");
    let _naming = NAMING.lock();
    if copy.try_exists()? {
        return if copy.is_file() { Ok(()) } else { Err(io::ErrorKind::AlreadyExists.into()) };
    }
    copy_whole(file, &copy, id)
}

/// The copy gets its name when it is complete.
fn copy_whole(from: &Path, to: &Path, id: &str) -> io::Result<()> {
    let target = Watched::at(to)?;
    if target.present() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let temporary = journal::temporary(to, id);
    let mut leftovers = Leftovers::default();
    leftovers.create(&temporary, |out| copy_new(from, out))?.install(&target)
}

fn deleted_path(disk: &Disk, file: &Path) -> io::Result<PathBuf> {
    let relative = file.strip_prefix(&disk.root).map_err(io::Error::other)?;
    Ok(free_name(|time| {
        // The number goes last: the C# program looks for nothing here, but people sort by it
        let (time, number) = time.split_at(19);
        disk.root.join(".backup").join(format!("{time}_deleted{number}")).join(relative)
    }))
}

/// The source must still be the exact file installed by the current group.
pub(super) fn back_up_new(
    files: &super::ProjectFiles,
    disk: &Disk,
    published: &sb_settings::settings::PublishedFile,
) -> sb_contract::Result<()> {
    use sb_contract::InFile;
    let _naming = NAMING.lock();
    let from = published.path();
    let to = deleted_path(disk, from)?;
    let relative = to.strip_prefix(&disk.root).map_err(io::Error::other)?;
    let backup = VfsPath::new(&relative.to_string_lossy())?;
    files.check_unlinked(&backup)?;
    let parent = to.parent().unwrap_or(&to);
    fs::create_dir_all(parent).in_file(&to)?;
    files.check_unlinked(&backup)?;
    published.move_unchanged(&to)?;
    sync_folder(parent);
    if let Some(folder) = from.parent() {
        sync_folder(folder);
    }
    Ok(())
}

/// Moves the files to `.backup/<time>_deleted/<path>`, all or none, and gives their new places. Those that aren't there
/// are left out.
pub(super) fn move_to_backup(disk: &Disk, wanted: Vec<(VfsPath, Watched)>) -> io::Result<Vec<PathBuf>> {
    disk.opened.check()?;
    let _naming = NAMING.lock();
    let mut moved: Vec<(Watched, Watched)> = Vec::new();
    for (path, file) in wanted {
        let move_one = || {
            // Keep the original observation through the move. A previously
            // absent twin that appeared during the first rename also matters.
            file.check_project(disk, &path)?;
            if !file.is_file() {
                return Ok(None);
            }
            let to = deleted_path(disk, &file.path)?;
            disk.opened.check()?;
            Directory::internal(&disk.root, to.parent().unwrap_or(&disk.root))?.create()?;
            let target = Watched::at(&to)?;
            if target.present() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            file.install(&target)?;
            file.moved_to(&target).map(Some)
        };
        match move_one() {
            Ok(Some(receipt)) => moved.push((file.vacant(), receipt)),
            Ok(None) => {}
            Err(error) => {
                for (original, backup) in moved.iter().rev() {
                    if let Err(second) = backup.install(original) {
                        tracing::error!(
                            "Couldn't move {} back to {}: {second}",
                            backup.path.display(),
                            original.path.display()
                        );
                    }
                }
                return Err(error);
            }
        }
    }
    for (file, to) in &moved {
        [file, to].into_iter().filter_map(|item| item.path.parent()).for_each(sync_folder);
    }
    Ok(moved.into_iter().map(|(_, to)| to.path).collect())
}
