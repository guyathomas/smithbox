use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{mpsc, Arc, OnceLock};

use sb_containers::{bhd5::FileHeader, BhdDictionary, BinderArchive, Game};
use sb_contract::{AppError, InFile, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;

use super::text::{explain, missing, Text};
use super::{FileSystem, Listed, Source, Stored, VfsPath};

/// The game's archives.
pub(super) struct Archives {
    archives: Vec<(PathBuf, BinderArchive)>,
    dictionary: BhdDictionary,
    /// What is in each folder, by the folder's path in lower case. Only the files whose names are known.
    folders: OnceLock<HashMap<String, Vec<Listed>>>,
    text: Text,
}

/// An archive that couldn't be opened, and why.
pub(super) type Failure = (PathBuf, sb_io::Error);

/// The game as the format crates know it, and the file with the names of its archived files. `None` for games whose data
/// is loose. The two files of Dark Souls II look swapped. The C# program has them this way round, and they hardly differ.
fn game(project_type: ProjectType) -> Option<(Game, &'static str)> {
    Some(match project_type {
        ProjectType::DS1 => (Game::Ds1, "DarkSouls"),
        ProjectType::DS1R => (Game::Ds1r, "DarkSouls"),
        ProjectType::DS2S => (Game::Ds2s, "DarkSouls2"),
        ProjectType::DS2 => (Game::Ds2, "Scholar"),
        ProjectType::DS3 => (Game::Ds3, "DarkSouls3"),
        ProjectType::SDT => (Game::Sdt, "Sekiro"),
        ProjectType::ER => (Game::Er, "EldenRing"),
        ProjectType::NR => (Game::Nr, "EldenRingNightreign"),
        ProjectType::AC6 => (Game::Ac6, "ArmoredCore6"),
        ProjectType::Undefined | ProjectType::DES | ProjectType::BB | ProjectType::DB_NT | ProjectType::DB => {
            return None
        }
    })
}

/// Most of the time goes into decrypting the headers, one thread each.
const THREADS: usize = 4;

impl Archives {
    /// Opens those that are in the game's folder. `None` for a game without archives.
    pub fn open(
        folder: &Path,
        project_type: ProjectType,
        dictionaries: &Path,
        text: Text,
        on_progress: &mut dyn FnMut(usize, usize) -> Result<()>,
    ) -> Result<Option<(Self, Vec<Failure>)>> {
        let Some((game, name)) = game(project_type) else { return Ok(None) };
        let Some(bhd_game) = game.bhd_game() else { return Ok(None) };
        let headers = BinderArchive::find_bhds(folder, game);
        let count = headers.len();
        on_progress(0, count)?;

        let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
        let (sender, results) = mpsc::channel();
        let mut opened: Vec<Option<_>> = headers.iter().map(|_| None).collect();
        let mut progress = Ok(());
        std::thread::scope(|scope| {
            for _ in 0..THREADS.min(count) {
                let (sender, headers, next, stop) = (sender.clone(), &headers, &next, &stop);
                scope.spawn(move || {
                    while !stop.load(Relaxed) {
                        let index = next.fetch_add(1, Relaxed);
                        let Some(header) = headers.get(index) else { break };
                        let result = BinderArchive::open(header, &header.with_extension("bdt"), game);
                        let _ = sender.send((index, result));
                    }
                });
            }
            drop(sender);
            for (done, (index, result)) in results.iter().enumerate() {
                opened[index] = Some(result);
                if progress.is_ok() {
                    progress = on_progress(done + 1, count);
                    stop.store(progress.is_err(), Relaxed);
                }
            }
        });
        progress?;

        let file = dictionaries.join(format!("{name}Dictionary.txt"));
        let names = std::fs::read_to_string(&file).in_file(&file)?;
        let (mut archives, mut failures) = (Vec::new(), Vec::new());
        for (path, result) in headers.into_iter().zip(opened) {
            match result {
                Some(Ok(archive)) => archives.push((path, archive)),
                Some(Err(error)) => failures.push((path, error)),
                None => {}
            }
        }
        // An unpacked game can have no archives. Still report a missing or
        // unreadable dictionary, but there are no archived names to look up.
        let dictionary = BhdDictionary::new(if archives.is_empty() { "" } else { &names }, bhd_game);
        Ok(Some((Self { archives, dictionary, folders: OnceLock::new(), text }, failures)))
    }

    /// Works for files that the dictionary doesn't have too. The first archive wins.
    fn find(&self, path: &VfsPath) -> Option<(&Path, &BinderArchive, &FileHeader)> {
        let hash = self.dictionary.hash(path.as_str());
        self.archives.iter().find_map(|(name, archive)| Some((name.as_path(), archive, archive.file_from_hash(hash)?)))
    }

    fn folders(&self) -> &HashMap<String, Vec<Listed>> {
        self.folders.get_or_init(|| {
            let mut folders = HashMap::<String, Vec<Listed>>::new();
            let mut seen = HashSet::new();
            let files = self.archives.iter().flat_map(|(_, archive)| archive.files());
            for path in files.filter_map(|file| self.dictionary.path(file.file_name_hash)) {
                let path = to_lower_invariant(path);
                let (mut folder, name) =
                    path.trim_matches('/').rsplit_once('/').unwrap_or(("", path.trim_matches('/')));
                folders
                    .entry(format!("/{folder}"))
                    .or_default()
                    .push(Listed { name: name.to_owned(), is_folder: false });
                // Each folder goes into the one above it when it is met for the first time
                while !folder.is_empty() {
                    let (parent, name) = folder.rsplit_once('/').unwrap_or(("", folder));
                    if !seen.insert(folder.to_owned()) {
                        break;
                    }
                    let siblings = folders.entry(format!("/{parent}")).or_default();
                    siblings.push(Listed { name: name.to_owned(), is_folder: true });
                    folder = parent;
                }
            }
            folders.into_iter().map(|(folder, listed)| (folder, super::sorted(listed))).collect()
        })
    }
}

impl FileSystem for Archives {
    fn try_read(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        let Some((name, archive, file)) = self.find(path) else { return Ok(None) };
        let data = archive.read_file(file).map_err(|error| {
            explain(&self.text, "VFS_Read_Failed", path.as_str(), error).with_details(name.display().to_string())
        })?;
        Ok(Some(data.into()))
    }

    fn try_read_part(&self, path: &VfsPath, offset: usize, length: usize) -> Result<Option<Vec<u8>>> {
        let Some((name, archive, file)) = self.find(path) else { return Ok(None) };
        let data = archive.read_part(file, offset, length).map_err(|error| {
            explain(&self.text, "VFS_Read_Failed", path.as_str(), error).with_details(name.display().to_string())
        })?;
        Ok(Some(data))
    }

    fn exists(&self, path: &VfsPath) -> bool {
        self.find(path).is_some()
    }

    fn list(&self, folder: &VfsPath) -> Result<Vec<Listed>> {
        Ok(self.folders().get(folder.key()).cloned().unwrap_or_default())
    }

    fn missing(&self, path: &VfsPath) -> AppError {
        missing(&self.text, path)
    }

    fn source(&self, path: &VfsPath) -> Option<Source> {
        self.find(path).map(|(name, ..)| Source::Archive(name.to_owned()))
    }

    fn stored(&self, path: &VfsPath) -> Option<Stored> {
        let (name, _, file) = self.find(path)?;
        let padded = i64::from(file.padded_file_size);
        let size = if file.unpadded_file_size > 0 { file.unpadded_file_size.min(padded) } else { padded };
        Some(Stored {
            source: Source::Archive(name.to_owned()),
            size: size.try_into().unwrap_or_default(),
            offset: file.file_offset.try_into().unwrap_or_default(),
        })
    }
}
