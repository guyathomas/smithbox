//! A save that replaces several files can be cut off between two of them, and a header then belongs to other data. So it
//! first writes a list of what it is about to do, and the next start finishes the save.

use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use sb_settings::settings::FileIdentity;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::disk::is_missing;
use super::guard::{changed, Directory, Watched};
use super::{operations, VfsPath};

const FOLDER: &str = ".smithbox";
const PREFIX: &str = "unfinished-save-";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// From the project's folder, spelled as on disk.
    pub path: VfsPath,
    /// The file that was there.
    pub before: Option<Stamp>,
    /// The new file, which is complete and waits under the name of [`temporary`].
    pub after: Stamp,
    /// Older journals only have the two size/time pairs.
    #[serde(default)]
    pub folder: Option<u64>,
    #[serde(default)]
    pub original: Option<u64>,
    #[serde(default)]
    pub pending: Option<u64>,
    #[serde(default)]
    pub copy: Option<u64>,
    /// Earlier journals have no proof that a missing temporary was installed.
    #[serde(default)]
    pub publication: Option<Publication>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Publication {
    identity: u64,
    sha256: [u8; 32],
}

fn identity_hash(identity: &FileIdentity) -> u64 {
    let mut hash = DefaultHasher::new();
    identity.hash(&mut hash);
    hash.finish()
}

impl Publication {
    pub fn new(file: &Watched, bytes: &[u8]) -> io::Result<Self> {
        let identity = file.regular_identity().ok_or_else(|| changed(&file.path))?;
        Ok(Self { identity: identity_hash(&identity.for_rename()), sha256: Sha256::digest(bytes).into() })
    }

    /// Recheck bytes after a rename or when the file's change time is imprecise.
    pub(super) fn matches(&self, item: &Watched, size: u64) -> io::Result<bool> {
        let Some(identity) = item.regular_identity() else { return Ok(false) };
        // Earlier Windows journals included the creation time. Accept that exact
        // identity too. Both paths still verify the open file and all its bytes.
        if identity_hash(&identity.for_rename()) != self.identity && identity_hash(identity) != self.identity {
            return Ok(false);
        }
        let file = File::open(&item.path)?;
        if !item.belongs_to(&FileIdentity::of(&file)?) {
            return Ok(false);
        }
        let mut input = file.take(size.saturating_add(1));
        let mut digest = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            digest.update(&buffer[..n]);
        }
        item.check()?;
        Ok(digest.finalize().as_slice() == self.sha256)
    }
}

/// Tells whether a file is still the one that was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    /// Nanoseconds since 1970.
    pub time: u64,
}

impl Stamp {
    pub fn new(metadata: &Metadata) -> io::Result<Self> {
        let time = metadata.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
        Ok(Self { size: metadata.len(), time: u64::try_from(time.as_nanos()).unwrap_or(u64::MAX) })
    }

    fn of(path: &Path) -> io::Result<Option<Self>> {
        match fs::metadata(path) {
            Ok(metadata) => Self::new(&metadata).map(Some),
            Err(error) if is_missing(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// The new file until it takes the place of `file`. The C# program ignores this extension.
pub fn temporary(file: &Path, id: &str) -> PathBuf {
    with_suffix(file, &format!(".{id}.temp"))
}

/// The old file, until the save is done.
pub fn old(file: &Path, id: &str) -> PathBuf {
    with_suffix(file, &format!(".{id}.old"))
}

pub fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Files that saves left behind when the program ended, once they are of no use. Younger ones may be those of another
/// Smithbox that is saving now.
pub fn remove_leftovers(file: &Path, older_than: Duration) {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(|name| name.to_str())) else { return };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let other = entry.file_name();
        let id = other.to_str().and_then(|other| other.strip_prefix(name)?.strip_prefix('.')?.split_once('.'));
        let is_leftover = id.is_some_and(|(id, rest)| is_id(id) && matches!(rest, "temp" | "old"));
        // When it was made: the copy of an old file has that file's time
        let made = || entry.metadata().and_then(|metadata| metadata.created()).ok();
        let is_aged = || made().and_then(|time| time.elapsed().ok()).is_some_and(|age| age >= older_than);
        if is_leftover && is_aged() {
            let _ = operations::remove(&entry.path());
        }
    }
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_owned()
}

fn is_id(id: &str) -> bool {
    id.len() == 8 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Locked while the save runs, so that another Smithbox with the same project doesn't take it for a save that was cut off.
pub struct Journal {
    file: Watched,
    _lock: File,
}

impl Journal {
    pub fn write(root: &Path, id: &str, entries: &[Entry]) -> io::Result<Self> {
        let folder = root.join(FOLDER);
        let directory = Directory::internal(root, &folder)?.create()?;
        let path = folder.join(format!("{PREFIX}{id}.json"));
        let (mut file, identity) = Self::create(&path)?;
        let written = (|| {
            operations::fault::step()?;
            file.write_all(&serde_json::to_vec_pretty(entries)?)?;
            file.sync_all()
        })();
        directory.check()?;
        let current = Watched::at(&path)?;
        if !current.belongs_to(&identity) {
            return Err(changed(&path));
        }
        if let Err(error) = written {
            let _ = current.remove();
            return Err(error);
        }
        operations::sync_folder(&folder);
        Ok(Self { file: current, _lock: file })
    }

    /// Locks it while it is still empty. A project that is opened at this moment can be faster: it finds an empty list, takes
    /// it away, and must not come back to it once it is full.
    fn create(path: &Path) -> io::Result<(File, FileIdentity)> {
        loop {
            let file = OpenOptions::new().write(true).create_new(true).open(path)?;
            // Some network drives have no locks
            if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
                file.lock()?;
            }
            // A reader can finish removing the empty list and release its lock
            // before our very first lock attempt. Never write to a detached handle.
            let identity = FileIdentity::of(&file)?;
            let meta = match path.symlink_metadata() {
                Err(error) if is_missing(&error) => continue,
                result => result?,
            };
            if FileIdentity::at(path, &meta)? != identity {
                return Err(changed(path));
            }
            return Ok((file, identity));
        }
    }

    pub fn remove(self) {
        if let Err(error) = self.file.remove() {
            // The next start sees that there is nothing left to do
            tracing::warn!("Couldn't remove {}: {error}", self.file.path.display());
        }
    }
}

/// What became of a save that was cut off.
#[derive(Debug, PartialEq)]
pub enum Recovered {
    Finished {
        files: Vec<VfsPath>,
    },
    /// Something else changed the files since, or one couldn't be replaced.
    Broken {
        files: Vec<VfsPath>,
        id: String,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The new file is in place.
    Replaced,
    /// The new file is there and the old one still in place.
    Waiting,
    /// The old file is in place and the new one gone.
    Old,
    /// The new file is there, but something else changed the old one.
    Overtaken,
    /// The save got it done, and it was changed since.
    Other,
}

/// Finishes the saves that were cut off. `reserve` keeps others in this program away from the files meanwhile.
pub fn recover<R>(root: &Path, reserve: impl Fn(&[VfsPath]) -> R) -> io::Result<Vec<Recovered>> {
    let folder = Directory::internal(root, &root.join(FOLDER))?;
    let entries = match fs::read_dir(root.join(FOLDER)) {
        Ok(entries) => entries,
        Err(error) if is_missing(&error) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut recovered = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let id = name.strip_prefix(PREFIX).and_then(|name| name.strip_suffix(".json")).filter(|id| is_id(id));
        let Some(id) = id.map(str::to_owned) else { continue };
        folder.check()?;
        let mut file = match operations::open(&path) {
            Ok(file) => file,
            // Its save is done
            Err(error) if is_missing(&error) => continue,
            Err(error) => return Err(error),
        };
        if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
            continue;
        }
        // The writer can finish and remove its list between open and try_lock.
        let list = match Watched::at(&path) {
            Err(error) if is_missing(&error) => continue,
            current => current?,
        };
        if !list.belongs_to(&FileIdentity::of(&file)?) {
            continue;
        }
        let mut text = Vec::new();
        file.read_to_end(&mut text)?;
        let result = match serde_json::from_slice::<Vec<Entry>>(&text) {
            Ok(entries) => {
                let files: Vec<_> = entries.iter().map(|entry| entry.path.clone()).collect();
                let _reservation = reserve(&files);
                finish(root, &id, &entries)?
            }
            // It was cut off while it wrote the list, so before it touched any file
            Err(_) => None,
        };
        let is_broken = matches!(result, Some(Recovered::Broken { .. }));
        recovered.extend(result);
        // A file may only be locked now, so a broken save is tried again next time, unless something else changed
        if !is_broken {
            match list.remove() {
                // Its save was only just done, and took it away
                Err(error) if !is_missing(&error) => return Err(error),
                _ => {}
            }
        }
    }
    Ok(recovered)
}

fn finish(root: &Path, id: &str, entries: &[Entry]) -> io::Result<Option<Recovered>> {
    let mut states = Vec::new();
    let mut paths = Vec::new();
    let files = || entries.iter().map(|entry| entry.path.clone()).collect::<Vec<_>>();
    let broken = || Some(Recovered::Broken { files: files(), id: id.to_owned() });
    for entry in entries {
        let file = root.join(entry.path.relative());
        let parent = file.parent().unwrap_or(root);
        let directory = Directory::at(parent)?;
        if entry.folder.is_some_and(|version| directory.version() != version)
            || (entry.folder.is_none() && Directory::internal(root, parent).is_err())
        {
            return Ok(broken());
        }
        let target = Watched::at(&file)?;
        let staged = Watched::at(&temporary(&file, id))?;
        let (current, waiting) = (Stamp::of(&file)?, Stamp::of(&staged.path)?);
        let verified = |item: &Watched| match &entry.publication {
            Some(proof) => proof.matches(item, entry.after.size),
            // Older journals can still finish if every temporary is present.
            None => Ok(waiting.is_some() && item.regular_identity().is_some()),
        };
        states.push(match waiting {
            None if current == Some(entry.after) && verified(&target)? => State::Replaced,
            None if current == entry.before => State::Old,
            Some(stamp)
                if stamp == entry.after
                    && current == entry.before
                    && (entry.folder.is_none()
                        || (entry.pending == staged.version() && entry.original == target.version()))
                    && verified(&staged)? =>
            {
                State::Waiting
            }
            Some(_) => State::Overtaken,
            None => State::Other,
        });
        paths.push((target, staged));
    }
    let has = |state| states.contains(&state);

    let mut result = None;
    if has(State::Waiting) && states.iter().all(|state| matches!(state, State::Waiting | State::Replaced)) {
        let mut installed: Vec<_> = paths
            .iter()
            .zip(&states)
            .filter(|(_, state)| **state == State::Replaced)
            .map(|((target, _), _)| target.clone())
            .collect();
        for ((target, staged), state) in paths.iter().zip(&states) {
            if *state != State::Waiting {
                continue;
            }
            let check = || installed.iter().try_for_each(Watched::check);
            match staged.install_after(target, check).and_then(|()| staged.moved_to(target)) {
                Ok(receipt) => installed.push(receipt),
                Err(error) => {
                    tracing::error!("Couldn't finish the save of {}: {error}", target.path.display());
                    return Ok(broken());
                }
            }
            operations::sync_folder(target.path.parent().unwrap_or(root));
        }
        result = Some(Recovered::Finished { files: files() });
    } else if has(State::Waiting) || (has(State::Replaced) && states.iter().any(|s| *s != State::Replaced)) {
        // A pending companion and an unverified original must never be
        // discarded just because no installed file can be positively identified.
        return Ok(broken());
    }
    for ((target, staged), entry) in paths.into_iter().zip(entries) {
        target.folder.check()?;
        let copy = Watched::at(&old(&target.path, id))?;
        for (leftover, expected) in [(staged, entry.pending), (copy, entry.copy)] {
            if !leftover.present() || (entry.folder.is_some() && expected != leftover.version()) {
                continue;
            }
            match leftover.remove() {
                Err(error) if !is_missing(&error) => {
                    tracing::warn!("Couldn't remove {}: {error}", leftover.path.display())
                }
                _ => {}
            }
        }
    }
    Ok(result)
}
