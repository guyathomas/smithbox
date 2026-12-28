//! Reads files from the project, the game's folder and its archives, and writes those of the project. Package `core-vfs`
//! (tauri/docs/wave-1.md).
//!
//! No other code writes files of a project. [`ProjectFiles::write`] replaces a file as a whole or leaves it as it was, also
//! when the disk is full, another program has the file open, or the program ends in between.

mod archives;
mod create;
mod disk;
mod guard;
mod journal;
mod merged;
mod operations;
mod path;
mod reserve;
mod status;
mod text;
mod write;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::RwLock;
use sb_contract::{AppError, Descriptor, ErrorCode, InFile, Part, ProjectType, Registry, Result, VanillaStatus};
use sb_io::encoding::to_lower_invariant;

use archives::Archives;
use disk::{Disk, Folder};
use journal::Recovered;
use merged::Merged;
use status::Statuses;
use text::explain;
use write::{Copies, Failure, NewFile};

pub use create::{CreationCheck, NewProjectFile};
pub use path::VfsPath;
pub use reserve::Reservation;
pub use text::{english, Text, Warning};

/// There are no commands: the page never gets files by their path.
pub fn register(_r: &mut Registry) {}

/// Where files can be read from. File access can wait for a save, so don't use it in an `edit`.
pub trait FileSystem: Send + Sync {
    /// `None` when there is no such file. A file that is there and can't be read is an error.
    fn try_read(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>>;

    /// A part of a file, for those that are too large to be read whole. Fails when the file ends before it does.
    fn try_read_part(&self, path: &VfsPath, offset: usize, length: usize) -> Result<Option<Vec<u8>>> {
        let Some(data) = self.try_read(path)? else { return Ok(None) };
        let part = offset.checked_add(length).and_then(|end| data.get(offset..end));
        part.map(|part| Some(part.to_vec()))
            .ok_or_else(|| AppError::invalid(format!("{path} ends before {offset} + {length} bytes")))
    }

    /// Also `true` when that can't be told, so that reading it gives the reason.
    fn exists(&self, path: &VfsPath) -> bool;

    /// The files and folders in a folder, by name. Empty when there is no such folder. Files in archives whose names
    /// aren't known are left out.
    fn list(&self, folder: &VfsPath) -> Result<Vec<Listed>>;

    fn source(&self, path: &VfsPath) -> Option<Source>;

    /// How large a file is and where in its source it begins, without reading it.
    fn stored(&self, path: &VfsPath) -> Option<Stored> {
        let source = self.source(path)?;
        let size = match &source {
            Source::Project(file) | Source::GameFolder(file) => std::fs::metadata(file).ok()?.len(),
            Source::Archive(_) => return None,
        };
        Some(Stored { source, size, offset: 0 })
    }

    /// The error of [`read`](Self::read) when there is no such file.
    fn missing(&self, path: &VfsPath) -> AppError {
        text::missing(&english(), path)
    }

    /// Fails when there is no such file.
    fn read(&self, path: &VfsPath) -> Result<Arc<[u8]>> {
        self.try_read(path)?.ok_or_else(|| self.missing(path))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// As on disk. Lower case for files in archives.
    pub name: String,
    pub is_folder: bool,
}

/// Where a file comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The file on disk.
    Project(PathBuf),
    /// The file on disk.
    GameFolder(PathBuf),
    /// The header of the archive.
    Archive(PathBuf),
}

/// What [`FileSystem::stored`] knows about a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub source: Source,
    /// In bytes. Without the padding that an archive puts after it, where the archive tells.
    pub size: u64,
    /// Files of one archive are read fastest in this order.
    pub offset: u64,
}

/// By name. Of names that differ only in case the first one stays.
fn sorted(mut listed: Vec<Listed>) -> Vec<Listed> {
    listed.sort_by_cached_key(|entry| to_lower_invariant(&entry.name));
    listed.dedup_by(|second, first| {
        second.is_folder == first.is_folder && to_lower_invariant(&second.name) == to_lower_invariant(&first.name)
    });
    listed
}

#[derive(Clone)]
pub struct OpenOptions {
    /// Files in the game's folder win over those in its archives (`Project_VFS_Prefer_Loose_Files`).
    pub prefer_loose: bool,
    /// `Assets/UXM Dictionaries`, with the names of the files in the archives.
    pub dictionaries: PathBuf,
    /// The texts of errors and warnings in the user's language, such as [`english`].
    pub text: Text,
}

/// Which copies of the old file to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteOptions {
    /// The last version, beside the file as `.prev` (`Project_Enable_Backup_Saves`).
    pub prev: bool,
    /// Every version, in `.backup/<time>` (`Project_Enable_Comprehensive_Backups`).
    pub backup: bool,
}

impl Default for WriteOptions {
    /// The defaults of the settings.
    fn default() -> Self {
        Self { prev: true, backup: false }
    }
}

impl WriteOptions {
    /// For files the program keeps for itself.
    pub const NO_COPIES: Self = Self { prev: false, backup: false };
}

/// Looks at the files of one write before anything is changed. An error stops it.
pub type BeforeWrite = dyn Fn(&[(&VfsPath, &[u8])]) -> Result<()> + Send + Sync;
type CheckedWrite = dyn Fn(&[(&VfsPath, &[u8])], WriteCheck<'_>) -> Result<()> + Send + Sync;

/// What the originating operation needs in addition to a successful file check.
pub enum WriteCheck<'a> {
    /// A standalone save can be retried with exactly these destinations.
    Save(&'a WriteReview),
    /// The editor must reapply a checked operation, including any in-memory effects.
    Edit,
    /// A new file can be one member of a group that has yet to be published.
    Create(&'a mut CreationCheck),
}

/// The files of a project and its game. Clones share everything, so a save can take one to its worker.
#[derive(Clone)]
pub struct ProjectFiles(Arc<Inner>);

/// The exact project destinations selected before reading files for an edit.
/// Includes any plain Demon's Souls companions, even when they don't yet exist.
#[derive(Clone)]
pub struct WriteReview {
    disk: Arc<Disk>,
    targets: Vec<(VfsPath, guard::Watched)>,
    /// Independent copies needed to recover the contents being replaced.
    copies: Vec<guard::ProtectedCopy>,
    kind: ReviewKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReviewKind {
    Edit,
    /// First attempt, even when we captured its destination before reading the file.
    Save,
    /// Only the file checker gets a review that can accept a removed obstruction.
    Replay,
}

impl WriteReview {
    /// Includes plain companions that may have to be written alongside a DCX.
    pub fn is_vacant(&self) -> bool {
        self.targets.iter().all(|(_, target)| !target.present())
    }

    fn changed() -> AppError {
        AppError::conflict("The project files changed while preparing the edit")
    }

    fn check(&mut self, disk: &Arc<Disk>, paths: &[VfsPath], retry: bool) -> Result<()> {
        if !Arc::ptr_eq(disk, &self.disk) || !paths.iter().eq(self.targets.iter().map(|(p, _)| p)) {
            return Err(Self::changed());
        }
        for (path, target) in &mut self.targets {
            if retry {
                target.allow_removed_obstruction();
            }
            target.check_project(disk, path).map_err(|e| Self::changed().with_details(e.to_string()))?;
        }
        Ok(())
    }
}

/// Whoever opens a project puts one in, for saves (`sb-edit`).
impl Part for ProjectFiles {}

struct Inner {
    project: Arc<Folder>,
    game_folder: Arc<dyn FileSystem>,
    game_root: Option<PathBuf>,
    archives: Arc<dyn FileSystem>,
    merged: Merged,
    vanilla: Arc<dyn FileSystem>,
    statuses: Statuses,
    before_write: RwLock<Option<Arc<CheckedWrite>>>,
    /// Demon's Souls has most files twice, as `X` and `X.dcx`.
    has_twins: bool,
    /// The project is the game's own folder, so a write replaces original files.
    is_game_folder: bool,
    text: Text,
}

impl ProjectFiles {
    /// Opens the archives, which takes seconds for the larger games; `on_progress` gets how many are done and can stop it with
    /// an error. An archive that can't be opened is a warning, so that the others can still be used.
    ///
    /// First finishes a save that was cut off the last time.
    pub fn open(
        descriptor: &Descriptor,
        options: &OpenOptions,
        on_progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<(Self, Vec<Warning>)> {
        Self::open_inner(descriptor, options, true, on_progress)
    }

    /// Access saved files of a closed project without opening its game or
    /// recovering an interrupted editor save as a side effect of browsing.
    pub fn project_folder(path: &str, text: Text) -> Result<Self> {
        let descriptor =
            Descriptor { project_type: ProjectType::Undefined, project_path: path.to_owned(), ..Descriptor::default() };
        let options = OpenOptions { prefer_loose: false, dictionaries: PathBuf::new(), text };
        Self::open_inner(&descriptor, &options, false, |_, _| Ok(())).map(|(files, _)| files)
    }

    fn open_inner(
        descriptor: &Descriptor,
        options: &OpenOptions,
        recover_saves: bool,
        mut on_progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<(Self, Vec<Warning>)> {
        let text = options.text.clone();
        let (project_path, game_path) = (&descriptor.project_path, &descriptor.data_path);
        // An empty path would be the folder the program runs in
        let folder = |path: &str, is_project| match path.trim().is_empty() {
            true => Err(std::io::ErrorKind::NotFound.into()),
            false => Folder::new(Path::new(path), is_project, text.clone()),
        };
        let missing = |path: &str, error| {
            let mut error = AppError::from(error).with_details(path);
            error.message = text("VFS_Folder_Missing", &[path]);
            error
        };
        let mut warnings = Vec::new();

        let project = Arc::new(folder(project_path, true).map_err(|error| missing(project_path, error))?);
        if recover_saves {
            warnings.extend(recover(&project, &text));
        }

        let merged = |order| Merged { order, text: text.clone() };
        let nothing = || Arc::new(merged(Vec::new())) as Arc<dyn FileSystem>;
        let (mut game_folder, mut archives) = (nothing(), nothing());
        let mut game_root = None;
        let mut is_game_folder = false;
        if descriptor.project_type != ProjectType::Undefined {
            match folder(game_path, false) {
                Ok(game) => {
                    let (opened, failures) = open_archives(&game, descriptor.project_type, options, &mut on_progress)?;
                    archives = opened.unwrap_or(archives);
                    warnings.extend(failures);
                    let root = VfsPath::root();
                    is_game_folder = game.target().0.reserved_as(&root) == project.target().0.reserved_as(&root);
                    game_root = Some(game.target().0.opened.resolved.clone());
                    game_folder = Arc::new(game);
                }
                Err(error) => {
                    let error = missing(game_path, error);
                    warnings.push(Warning { message: error.message.clone(), error: Some(error) });
                }
            }
        }

        let mut order: Vec<Arc<dyn FileSystem>> = vec![project.clone(), archives.clone(), game_folder.clone()];
        if options.prefer_loose {
            order.swap(1, 2);
        }
        let vanilla: Arc<dyn FileSystem> = Arc::new(merged(vec![archives.clone(), game_folder.clone()]));
        let inner = Inner {
            statuses: Statuses::new(project.clone(), vanilla.clone()),
            project,
            game_folder,
            game_root,
            archives,
            merged: merged(order),
            vanilla,
            before_write: RwLock::default(),
            has_twins: descriptor.project_type == ProjectType::DES,
            is_game_folder,
            text: text.clone(),
        };
        Ok((Self(Arc::new(inner)), warnings))
    }

    /// The project's files over the game's.
    pub fn fs(&self) -> &dyn FileSystem {
        &self.0.merged
    }

    /// The game's files, those in archives first. What "compare with vanilla" uses.
    pub fn vanilla(&self) -> &dyn FileSystem {
        &*self.0.vanilla
    }

    /// Only the project's files.
    pub fn project(&self) -> &dyn FileSystem {
        &*self.0.project
    }

    /// Only the loose files in the game's folder.
    pub fn game_folder(&self) -> &dyn FileSystem {
        &*self.0.game_folder
    }

    /// Only the files in the game's archives.
    pub fn archives(&self) -> &dyn FileSystem {
        &*self.0.archives
    }

    /// The project's folder. Use [`write`](Self::write) for files in it.
    pub fn root(&self) -> &Path {
        self.0.project.root()
    }

    /// Refuse links below the chosen project root. Recursive tools use this
    /// before entering a directory or publishing a file from a library.
    /// Use the same case resolution as read and write, including on Linux.
    pub fn check_unlinked(&self, path: &VfsPath) -> Result<()> {
        let (disk, redirected) = self.0.project.target();
        if redirected {
            return Err(AppError::conflict("The project is saving to a recovery folder"));
        }
        disk.check_root().in_file(&disk.root)?;
        // The selected root itself may be an intentional alias. It must still point
        // to the folder that was opened, even if a move took the temporary along.
        disk.opened.check().map_err(|error| {
            AppError::conflict("The project folder changed. Reopen the project.").with_details(error.to_string())
        })?;
        let check = |mut location: PathBuf| -> Result<()> {
            while location != disk.root {
                match location.symlink_metadata() {
                    Ok(metadata) => {
                        #[cfg(windows)]
                        let linked = std::os::windows::fs::MetadataExt::file_attributes(&metadata) & 0x400 != 0;
                        #[cfg(not(windows))]
                        let linked = metadata.is_symlink();
                        if linked {
                            return Err(AppError::invalid(format!("Path contains a link: {}", location.display())));
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error).in_file(&location),
                }
                if !location.pop() {
                    return Err(AppError::invalid("Expected a path within the project"));
                }
            }
            Ok(())
        };
        if path != &VfsPath::root() {
            let (destination, _) = disk.place(path).in_file(path.as_str())?;
            if let Some(folder) = disk.folder(path).in_file(path.as_str())? {
                if folder != destination {
                    check(folder)?;
                }
            }
            check(destination)?;
        }
        Ok(())
    }

    /// The emergency save path is active. Tools that also write project
    /// metadata outside of the VFS must leave the live folder untouched.
    pub fn writes_redirected(&self) -> bool {
        self.0.project.target().1
    }

    /// Makes everyone else who uses these files wait until the reservation is dropped. Waits itself while another save has one
    /// of them. Reserve all files of a save at once: a second reservation could wait for a save that waits for the first.
    pub fn reserve(&self, paths: &[VfsPath]) -> Reservation {
        let paths: Vec<_> = paths.iter().cloned().chain(paths.iter().filter_map(|path| self.twin(path))).collect();
        Reservation::wait_for(self.reserved_as(&paths))
    }

    /// Capture the two halves of a split binder before a save can replace
    /// either of them. Read on this thread and parse the buffers afterwards.
    /// As with a normal read, call this on a worker outside the project lock.
    pub fn read_pair<T>(
        &self,
        header: &VfsPath,
        data: &VfsPath,
        read: impl Fn(&VfsPath) -> Result<T>,
    ) -> Result<[T; 2]> {
        let paths = [header.clone(), data.clone()];
        // A save may be reading back the pair that it already reserved.
        let reservation = Reservation::for_write(self.reserved_as(&paths))
            .ok_or_else(|| AppError::conflict((self.0.text)("VFS_File_Is_Being_Saved", &[header.as_str()])))?;
        reservation.run(|| Ok([read(header)?, read(data)?]))
    }

    /// Acquires all paths or returns immediately. Use when committing a prepared
    /// change under a project lock. Revalidate the inputs and save the files
    /// inside [Reservation::run], then drop the reservation before releasing the lock.
    pub fn try_reserve(&self, paths: &[VfsPath]) -> Option<Reservation> {
        let paths: Vec<_> = paths.iter().cloned().chain(paths.iter().filter_map(|path| self.twin(path))).collect();
        Reservation::try_for_write(self.reserved_as(&paths))
    }

    fn reserved_as(&self, paths: &[VfsPath]) -> Vec<String> {
        let (disk, _) = self.0.project.target();
        paths.iter().map(|path| disk.reserved_as(path)).collect()
    }

    /// Writes a file of the project, making its folder. Demon's Souls: the plain copy of a `.dcx` is written with it.
    ///
    /// In a save with a [`Reservation`], call it inside of [`Reservation::run`]. When it fails the old file is unchanged.
    pub fn write(&self, path: &VfsPath, data: &[u8], options: &WriteOptions) -> Result<()> {
        self.write_all(&[(path, data)], options)
    }

    /// Capture destinations before reading their contents for a read-modify-write
    /// operation. No reservation is held while the caller works on the data.
    pub fn review_write(&self, paths: &[VfsPath]) -> Result<WriteReview> {
        let (disk, _) = self.0.project.target();
        disk.opened.check().in_file(&disk.root)?;
        let paths = paths.iter().cloned().chain(paths.iter().filter_map(|path| self.twin(path)));
        let targets = paths
            .map(|path| {
                let target =
                    guard::Watched::project(&disk, &path, self.0.game_root.as_deref()).in_file(path.as_str())?;
                Ok((path, target))
            })
            .collect::<Result<_>>()?;
        Ok(WriteReview { disk, targets, copies: Vec::new(), kind: ReviewKind::Edit })
    }

    /// Capture a single independent save destination, including any plain twin, before reading its binder.
    /// Pass this to [Self::write_reviewed]. The file checker can retry the same bytes after approval.
    /// For conditional edits that must run again in their editor, use [Self::review_write] instead.
    pub fn review_save(&self, path: &VfsPath) -> Result<WriteReview> {
        let mut review = self.review_write(std::slice::from_ref(path))?;
        review.kind = ReviewKind::Save;
        Ok(review)
    }

    /// Require a recovery copy to keep these bytes until the reviewed write
    /// is published. A link to the original would follow its replacement.
    pub fn protect_copy(&self, review: &mut WriteReview, path: &VfsPath, bytes: &[u8]) -> Result<()> {
        let (disk, redirected) = self.0.project.target();
        if redirected || !Arc::ptr_eq(&disk, &review.disk) || review.targets.iter().any(|(p, _)| p == path) {
            return Err(WriteReview::changed());
        }
        self.check_unlinked(path)?;
        let copy = guard::Watched::project(&disk, path, self.0.game_root.as_deref()).in_file(path.as_str())?;
        if copy.regular_identity().is_none() || self.project().try_read(path)?.as_deref() != Some(bytes) {
            return Err(WriteReview::changed());
        }
        copy.check_project(&disk, path).map_err(|error| WriteReview::changed().with_details(error.to_string()))?;
        review.copies.push(guard::ProtectedCopy::new(copy, bytes).in_file(path.as_str())?);
        Ok(())
    }

    /// Like [Self::write_all], requiring the same destinations in the same order as
    /// [Self::review_write]. A changed file, folder or project aborts the whole write.
    pub fn write_reviewed(
        &self,
        review: WriteReview,
        given: &[(&VfsPath, &[u8])],
        options: &WriteOptions,
    ) -> Result<()> {
        self.write_inner(given, options, Some(review))
    }

    /// Writes two files that only fit each other, such as the header and the data of a split binder: both are replaced or
    /// neither is.
    pub fn write_pair(&self, header: (&VfsPath, &[u8]), data: (&VfsPath, &[u8]), options: &WriteOptions) -> Result<()> {
        self.write_all(&[header, data], options)
    }

    /// Saves a set of related files in a single transaction. For example, a map port's
    /// collision layers, asset binders and MSB must agree. The whole set shares a recovery
    /// journal. As with [Self::write_pair], call inside [Reservation::run] when reserved.
    ///
    /// A path may appear only once, including any plain twins and backup names. Comparisons
    /// use the same case-insensitive keys as the VFS. An empty set has nothing to save.
    pub fn write_all(&self, given: &[(&VfsPath, &[u8])], options: &WriteOptions) -> Result<()> {
        self.write_inner(given, options, None)
    }

    fn write_inner(
        &self,
        given: &[(&VfsPath, &[u8])],
        options: &WriteOptions,
        review: Option<WriteReview>,
    ) -> Result<()> {
        let changed = WriteReview::changed;
        if review.as_ref().is_some_and(|r| r.targets.is_empty() != given.is_empty()) {
            return Err(changed());
        }
        if given.is_empty() {
            return Ok(());
        }
        let twins: Vec<_> = given.iter().map(|(path, _)| self.twin(path)).collect();
        let paths: Vec<_> = given.iter().map(|(path, _)| *path).chain(twins.iter().flatten()).cloned().collect();
        let mut keys = std::collections::HashSet::with_capacity(paths.len());
        for path in &paths {
            if path.file_name().is_empty() || !keys.insert(path.key()) {
                return Err(AppError::internal(format!("{path} can't be written in this way")));
            }
        }
        // A backup cannot also serve as a parent directory for another member.
        let backup = |key: &str| {
            let of_member = |suffix| key.strip_suffix(suffix).is_some_and(|file| keys.contains(file));
            options.prev && (of_member(".prev") || self.0.is_game_folder && of_member(".bak"))
        };
        for path in &paths {
            let key = path.key();
            if backup(key) || key.match_indices('/').any(|(at, _)| keys.contains(&key[..at]) || backup(&key[..at])) {
                return Err(AppError::conflict(format!("{path} would overlap another file in the same save.")));
            }
        }
        let reservation = Reservation::for_write(self.reserved_as(&paths)).ok_or_else(|| {
            AppError::new(ErrorCode::Conflict, (self.0.text)("VFS_File_Is_Being_Saved", &[given[0].0.as_str()]))
        })?;
        reservation.run(|| {
            let (disk, is_redirected) = self.0.project.target();
            // Files saved after a crash are written whatever is wrong with them
            let hook = self.0.before_write.read().clone().filter(|_| !is_redirected);
            let game = self.0.game_root.as_deref();
            let checked = review.is_some();
            if checked {
                disk.opened.check().map_err(|error| changed().with_details(error.to_string()))?;
            } else {
                disk.opened.check().in_file(&disk.root)?;
            }
            let retry = review.as_ref().is_some_and(|review| review.kind == ReviewKind::Replay);
            let mut review = match review {
                Some(mut review) => {
                    review.check(&disk, &paths, retry)?;
                    review
                }
                None => WriteReview {
                    disk: disk.clone(),
                    kind: ReviewKind::Save,
                    copies: Vec::new(),
                    targets: paths
                        .iter()
                        .map(|path| {
                            let target = guard::Watched::project(&disk, path, game).in_file(path.as_str())?;
                            Ok((path.clone(), target))
                        })
                        .collect::<Result<_>>()?,
                },
            };
            if let Some(hook) = hook {
                let check = if review.kind == ReviewKind::Edit {
                    WriteCheck::Edit
                } else {
                    review.kind = ReviewKind::Replay;
                    WriteCheck::Save(&review)
                };
                hook(given, check)?;
                if !Arc::ptr_eq(&disk, &self.0.project.target().0) {
                    return Err(AppError::conflict("The project save location changed"));
                }
                for (path, target) in &review.targets {
                    if checked {
                        target.check_project(&disk, path).map_err(|error| changed().with_details(error.to_string()))?;
                    } else {
                        target.check_project(&disk, path).in_file(path.as_str())?;
                    }
                }
            }
            for copy in &review.copies {
                copy.check().map_err(|error| WriteReview::changed().with_details(error.to_string()))?;
            }
            if is_redirected
                && review.targets.iter().any(|(_, target)| !target.folder.resolved.starts_with(&disk.opened.resolved))
            {
                return Err(WriteReview::changed());
            }
            let mut files: Vec<(&VfsPath, Cow<[u8]>)> =
                given.iter().map(|(path, data)| (*path, Cow::Borrowed(*data))).collect();
            for ((path, data), twin) in given.iter().zip(&twins) {
                if let Some(twin) = twin.as_ref().filter(|twin| self.fs().exists(twin)) {
                    if sb_containers::is_dcx(data) {
                        let (plain, _) = sb_containers::decompress(data).in_file(path.as_str())?;
                        files.push((twin, plain.into()));
                    } else if checked && raw_fx_binder(path, data) {
                        // FfxBinders.TwinOf mirrors by name even when a repack
                        // left the .dcx as a native binder. Keep both raw.
                        if !is_redirected {
                            if let Some(other) = self.project().try_read(twin)? {
                                if self.fs().try_read(path)?.as_deref() != Some(other.as_ref()) {
                                    return Err(changed());
                                }
                            }
                        }
                        files.push((twin, Cow::Borrowed(*data)));
                    } else {
                        tracing::warn!("{path} isn't compressed, so {twin} wasn't written");
                    }
                }
            }
            let reviewed: std::collections::HashMap<_, _> = review.targets.into_iter().collect();
            let files: Vec<_> =
                files.iter().map(|(path, data)| NewFile { path, data, target: &reviewed[*path] }).collect();
            if retry {
                // An obstruction would force a rollback, replacing earlier
                // identities and invalidating a later retry after it is cleared.
                if let Some(file) = files.iter().find(|file| file.target.present() && !file.target.is_file()) {
                    let error = std::io::Error::other("The destination is not a regular file");
                    return Err(explain(&self.0.text, "VFS_Write_Failed", file.path.as_str(), error));
                }
            }
            // After a crash the project's own files aren't touched, so there is nothing to copy
            let copies = Copies {
                prev: options.prev && !is_redirected,
                original: options.prev && self.0.is_game_folder && !is_redirected,
                backup: options.backup && !is_redirected,
            };
            let result = write::write_all(&disk, &files, &copies, !is_redirected, &review.copies);
            for path in &paths {
                self.0.statuses.forget(path);
            }
            result.map_err(|failure| match failure {
                Failure::Unchanged(path, error) if operations::is_in_use(&error) => {
                    explain(&self.0.text, "VFS_File_In_Use", path.as_str(), error)
                }
                Failure::Unchanged(path, error) => explain(&self.0.text, "VFS_Write_Failed", path.as_str(), error),
                Failure::Half { id, error } => {
                    let names = join(files.iter().map(|file| file.path));
                    let mut error = AppError::from(error).with_details(names.clone());
                    error.message = (self.0.text)("VFS_Half_Written", &[&names, &id]);
                    error
                }
            })
        })
    }

    /// Takes a file out of the project, so that the game's is used again. It isn't deleted but moved to
    /// `.backup/<time>_deleted`; the answer is where. `None` when the project doesn't have it, and after
    /// [`redirect_writes`](Self::redirect_writes), when the project must stay as it is.
    pub fn remove(&self, path: &VfsPath) -> Result<Option<PathBuf>> {
        self.remove_inner(path, None)
    }

    /// As [Self::remove], using the destinations captured by [Self::review_write]
    /// before checking that this is still the file owned by an undo action.
    /// The review must be for this path alone, including its automatic plain twin.
    pub fn remove_reviewed(&self, review: WriteReview, path: &VfsPath) -> Result<Option<PathBuf>> {
        self.remove_inner(path, Some(review))
    }

    fn remove_inner(&self, path: &VfsPath, review: Option<WriteReview>) -> Result<Option<PathBuf>> {
        Ok(self.remove_set(std::slice::from_ref(path), review, false)?.into_iter().next())
    }

    /// Move a group of existing project files to the backup folder together. A missing member,
    /// redirected writes or a change since [Self::review_write] stops a restore of project defaults.
    pub fn remove_all_reviewed(&self, review: WriteReview, files: &[VfsPath]) -> Result<Vec<PathBuf>> {
        self.remove_set(files, Some(review), true)
    }

    fn remove_set(
        &self,
        files: &[VfsPath],
        mut review: Option<WriteReview>,
        require_all: bool,
    ) -> Result<Vec<PathBuf>> {
        let path = files.first().ok_or_else(WriteReview::changed)?;
        let paths: Vec<_> = files.iter().cloned().chain(files.iter().filter_map(|p| self.twin(p))).collect();
        let mut keys = std::collections::HashSet::with_capacity(paths.len());
        if paths.iter().any(|p| p.file_name().is_empty() || !keys.insert(p.key())) {
            return Err(WriteReview::changed());
        }
        let reservation = Reservation::for_write(self.reserved_as(&paths)).ok_or_else(|| {
            AppError::new(ErrorCode::Conflict, (self.0.text)("VFS_File_Is_Being_Saved", &[path.as_str()]))
        })?;
        reservation.run(|| {
            let (disk, is_redirected) = self.0.project.target();
            if is_redirected {
                return if require_all { Err(WriteReview::changed()) } else { Ok(Vec::new()) };
            }
            let explained = |error| explain(&self.0.text, "VFS_Remove_Failed", path.as_str(), error);
            if let Some(review) = &mut review {
                review.check(&disk, &paths, false)?;
                if require_all && review.targets.iter().take(files.len()).any(|(_, target)| !target.is_file()) {
                    return Err(WriteReview::changed());
                }
                for copy in &review.copies {
                    copy.check().map_err(|error| WriteReview::changed().with_details(error.to_string()))?;
                }
            }
            if disk.file(path).map_err(explained)?.is_none() {
                disk.check_root().map_err(explained)?;
                return if require_all { Err(WriteReview::changed()) } else { Ok(Vec::new()) };
            }
            let targets = match review {
                Some(review) => review.targets,
                None => paths
                    .iter()
                    .map(|path| {
                        let target =
                            guard::Watched::project(&disk, path, self.0.game_root.as_deref()).map_err(explained)?;
                        Ok((path.clone(), target))
                    })
                    .collect::<Result<_>>()?,
            };
            let moved = write::move_to_backup(&disk, targets).map_err(explained);
            for path in &paths {
                self.0.statuses.forget(path);
            }
            moved
        })
    }

    fn twin(&self, path: &VfsPath) -> Option<VfsPath> {
        let is_compressed = self.0.has_twins && path.has_extension(".dcx");
        let plain = &path.as_str()[..path.as_str().len().checked_sub(4).filter(|_| is_compressed)?];
        VfsPath::new(plain).ok().filter(|plain| !plain.file_name().is_empty())
    }

    /// From now on writes go to this folder, which is made, and the project's own files stay as they are. Files in it are read
    /// before the project's. For saving after a crash, when the documents may be half edited. There is no way back.
    pub fn redirect_writes(&self, folder: &Path) -> Result<()> {
        self.0.project.redirect(folder).in_file(folder)?;
        self.0.statuses.forget_all();
        Ok(())
    }

    /// Sets what looks at every write before it is made. There is only one. It can run on any thread.
    pub fn before_write(&self, hook: impl Fn(&[(&VfsPath, &[u8])]) -> Result<()> + Send + Sync + 'static) {
        self.before_checked_write(move |files, _| hook(files));
    }

    /// Like [Self::before_write], providing the destinations captured before the check
    /// of an independent save for a later retry through [Self::write_reviewed].
    /// Only the originating tool can repeat a conditional or create-only write.
    pub fn before_checked_write(
        &self,
        hook: impl Fn(&[(&VfsPath, &[u8])], WriteCheck<'_>) -> Result<()> + Send + Sync + 'static,
    ) {
        *self.0.before_write.write() = Some(Arc::new(hook));
    }

    /// How a file compares with the game's copy. Doesn't wait for the comparison: until that is done the answer is `None`, and
    /// [`status_version`](Self::status_version) changes afterwards.
    pub fn status(&self, path: &VfsPath) -> VanillaStatus {
        self.status_against(path, path)
    }

    /// For a file that the project has at another path than the game, such as `/sd/x.bnk` for `/x.bnk`.
    pub fn status_against(&self, path: &VfsPath, vanilla: &VfsPath) -> VanillaStatus {
        self.0.statuses.get(path, vanilla)
    }

    /// Goes up whenever a status may have changed.
    pub fn status_version(&self) -> u32 {
        self.0.statuses.version()
    }

    /// After another program changed files of the project.
    pub fn forget_statuses(&self) {
        self.0.statuses.forget_all();
    }
}

/// The files of a game alone, for what is taken from it into a project of another game. Opens its archives, as
/// [`ProjectFiles::open`] does.
pub fn open_game(
    game: ProjectType,
    folder: &str,
    options: &OpenOptions,
    mut on_progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Opened<Arc<dyn FileSystem>>> {
    let text = options.text.clone();
    let opened = match folder.trim().is_empty() {
        true => Err(std::io::ErrorKind::NotFound.into()),
        false => Folder::new(Path::new(folder), false, text.clone()),
    };
    let loose = opened.map_err(|error| {
        let error = AppError::from(error).with_details(folder);
        AppError { message: text("VFS_Folder_Missing", &[folder]), ..error }
    })?;
    let (archives, warnings) = open_archives(&loose, game, options, &mut on_progress)?;
    let mut order: Vec<Arc<dyn FileSystem>> = archives.into_iter().collect();
    order.insert(if options.prefer_loose { 0 } else { order.len() }, Arc::new(loose));
    Ok((Arc::new(Merged { order, text }), warnings))
}

/// What was opened, and what went wrong.
type Opened<T> = (T, Vec<Warning>);

/// `None` for a game without archives.
fn open_archives(
    folder: &Folder,
    game: ProjectType,
    options: &OpenOptions,
    on_progress: &mut dyn FnMut(usize, usize) -> Result<()>,
) -> Result<Opened<Option<Arc<dyn FileSystem>>>> {
    let text = &options.text;
    let opened = Archives::open(folder.root(), game, &options.dictionaries, text.clone(), on_progress)?;
    let Some((archives, failures)) = opened else { return Ok((None, Vec::new())) };
    let failures = failures.into_iter().map(|(path, error)| Warning {
        message: text("PROJECT_Setup_Archive_Skipped", &[&path.display().to_string()]),
        error: Err::<(), _>(error).in_file(&path).err(),
    });
    Ok((Some(Arc::new(archives)), failures.collect()))
}

/// Only the reviewed Demon's Souls FX twin path accepts an unwrapped binder.
/// A suffix or a magic number alone must not turn unrelated bytes into a mirror.
fn raw_fx_binder(path: &VfsPath, data: &[u8]) -> bool {
    if !path.key().starts_with("/sfx/") || !path.key().ends_with(".ffxbnd.dcx") {
        return false;
    }
    match data.get(..4) {
        Some(b"BND3") => sb_containers::read_file::<sb_containers::Bnd3>(data).is_ok(),
        Some(b"BND4") => sb_containers::read_file::<sb_containers::Bnd4>(data).is_ok(),
        _ => false,
    }
}

fn join<'a>(paths: impl IntoIterator<Item = &'a VfsPath>) -> String {
    paths.into_iter().map(VfsPath::as_str).collect::<Vec<_>>().join(", ")
}

fn recover(project: &Folder, text: &Text) -> Vec<Warning> {
    let (disk, _): (Arc<Disk>, _) = project.target();
    let reserve = |files: &[VfsPath]| Reservation::wait_for(files.iter().map(|file| disk.reserved_as(file)).collect());
    let recovered = match journal::recover(&disk.root, reserve) {
        Ok(recovered) => recovered,
        Err(error) => {
            let error = explain(text, "VFS_Read_Failed", "/.smithbox", error);
            return vec![Warning { message: error.message.clone(), error: Some(error) }];
        }
    };
    let warnings = recovered.into_iter().map(|recovered| {
        let message = match recovered {
            Recovered::Finished { files } => text("VFS_Save_Finished", &[&join(&files)]),
            Recovered::Broken { files, id } => text("VFS_Save_Not_Finished", &[&join(&files), &id]),
        };
        Warning { message, error: None }
    });
    warnings.collect()
}

#[cfg(test)]
mod tests;
