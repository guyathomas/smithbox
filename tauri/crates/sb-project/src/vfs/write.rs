//! The writing of project files. The rule for all of it: at every moment, also when the program or the computer stops
//! there, each file is completely the old one or completely the new one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Local;
use parking_lot::Mutex;

use super::disk::Disk;
use super::journal::{self, Journal, Stamp};
use super::operations::{copy_new, remove, replace, sync_folder, write_new};
use super::VfsPath;

const HOUR: Duration = Duration::from_secs(3600);

pub(super) struct NewFile<'a> {
    pub path: &'a VfsPath,
    pub data: &'a [u8],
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
    file: PathBuf,
    is_there: bool,
    temporary: PathBuf,
    old: PathBuf,
    before: Option<Stamp>,
    after: Option<Stamp>,
}

/// Removed when the save is over, however it ends.
#[derive(Default)]
struct Leftovers(Vec<PathBuf>);

impl Drop for Leftovers {
    fn drop(&mut self) {
        for path in self.0.drain(..) {
            // Most are gone already. One that stays does no harm
            let _ = remove(&path);
        }
    }
}

/// Replaces all of the files or none. The caller has reserved them.
pub(super) fn write_all<'a>(
    disk: &Disk,
    files: &'a [NewFile<'a>],
    copies: &Copies,
    keep_journal: bool,
) -> Result<(), Failure<'a>> {
    let id = journal::new_id();
    let mut leftovers = Leftovers::default();
    let mut planned = Vec::with_capacity(files.len());

    // The new files first: they are what may not fit on the disk
    for new in files {
        let plan = (|| {
            disk.check_root()?;
            let (file, there) = disk.place(new.path)?;
            fs::create_dir_all(file.parent().unwrap_or(&disk.root))?;
            let (temporary, old) = (journal::temporary(&file, &id), journal::old(&file, &id));
            leftovers.0.push(temporary.clone());
            write_new(&temporary, new.data)?;
            let after = Some(Stamp::new(&fs::metadata(&temporary)?)?);
            let before = there.as_ref().map(Stamp::new).transpose()?;
            io::Result::Ok(Planned { new, file, is_there: there.is_some(), temporary, old, before, after })
        })();
        planned.push(plan.map_err(|error| Failure::Unchanged(new.path, error))?);
    }

    for (i, plan) in planned.iter().enumerate().filter(|(_, plan)| plan.is_there) {
        let result = (|| {
            if copies.backup {
                back_up(&disk.root, &plan.file, &id)?;
            }
            if copies.original {
                keep_original(&plan.file, &id)?;
            }
            // Becomes the .prev at the end, so that a save that fails leaves the last .prev too. The last file needs none
            // to be put back
            if copies.prev || i + 1 < planned.len() {
                leftovers.0.push(plan.old.clone());
                copy_new(&plan.file, &plan.old)?;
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

    for (i, plan) in planned.iter().enumerate() {
        let Err(error) = replace(&plan.temporary, &plan.file) else { continue };
        let put_back = planned[..i].iter().rev().try_for_each(|done| match done.is_there {
            true => replace(&done.old, &done.file),
            false => remove(&done.file),
        });
        if let Err(second) = put_back {
            tracing::error!("Couldn't put the files of a save back: {second}");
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

    let mut folders: Vec<_> = planned.iter().filter_map(|plan| plan.file.parent()).collect();
    folders.dedup();
    folders.into_iter().for_each(sync_folder);
    if let Some(journal) = journal {
        journal.remove();
    }
    for plan in planned.iter().filter(|plan| copies.prev && plan.is_there) {
        if let Err(error) = replace(&plan.old, &journal::with_suffix(&plan.file, ".prev")) {
            // The save itself is done. The old file stays under its other name
            tracing::warn!("Couldn't rename {} to .prev: {error}", plan.old.display());
            leftovers.0.retain(|path| *path != plan.old);
        }
    }
    drop(leftovers);
    planned.iter().for_each(|plan| journal::remove_leftovers(&plan.file, HOUR));
    Ok(())
}

fn write_journal(disk: &Disk, id: &str, planned: &[Planned]) -> io::Result<Journal> {
    let entries = planned.iter().map(|plan| {
        let path = plan.file.strip_prefix(&disk.root).map_err(io::Error::other)?;
        let path = path.to_str().and_then(|path| VfsPath::new(path).ok());
        let path = path.ok_or_else(|| io::Error::other("The name of a folder isn't allowed"))?;
        let after = plan.after.ok_or_else(|| io::Error::other("The new file wasn't written"))?;
        Ok(journal::Entry { path, before: plan.before, after })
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
fn back_up(root: &Path, file: &Path, id: &str) -> io::Result<()> {
    let name = file.file_name().unwrap_or_default();
    let _naming = NAMING.lock();
    copy_whole(file, &free_name(|time| root.join(".backup").join(time).join(name)), id)
}

/// `.bak`, which is never written again.
fn keep_original(file: &Path, id: &str) -> io::Result<()> {
    let copy = journal::with_suffix(file, ".bak");
    let _naming = NAMING.lock();
    if copy.try_exists()? {
        return Ok(());
    }
    copy_whole(file, &copy, id)
}

/// The copy gets its name when it is complete.
fn copy_whole(from: &Path, to: &Path, id: &str) -> io::Result<()> {
    fs::create_dir_all(to.parent().unwrap_or(to))?;
    let temporary = journal::temporary(to, id);
    let _leftovers = Leftovers(vec![temporary.clone()]);
    copy_new(from, &temporary)?;
    replace(&temporary, to)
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
pub(super) fn move_to_backup(disk: &Disk, paths: &[VfsPath]) -> io::Result<Vec<PathBuf>> {
    disk.check_root()?;
    let _naming = NAMING.lock();
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for path in paths {
        let Some((file, _)) = disk.named_file(path)? else { continue };
        let to = deleted_path(disk, &file)?;
        let result = fs::create_dir_all(to.parent().unwrap_or(&to)).and_then(|()| replace(&file, &to));
        if let Err(error) = result {
            for (file, to) in moved.iter().rev() {
                if let Err(second) = replace(to, file) {
                    tracing::error!("Couldn't move {} back to {}: {second}", to.display(), file.display());
                }
            }
            return Err(error);
        }
        moved.push((file, to));
    }
    for (file, to) in &moved {
        [file, to].into_iter().filter_map(|path| path.parent()).for_each(sync_folder);
    }
    Ok(moved.into_iter().map(|(_, to)| to).collect())
}
