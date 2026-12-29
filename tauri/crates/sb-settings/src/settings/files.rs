//! Loads the settings files and writes back what changed.
//!
//! The C# program may be open at the same time, so a file is read again right before it is written and only the keys that
//! changed here are replaced (backend.md §7).

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use std::{fs, io, process, thread};

use parking_lot::Mutex;
use sb_contract::{AppError, InFile, Result, Shared};

use super::json::{self, is_complete, merge, parse_object, to_string, Encoder, Object, Order};
use super::keybinds::{Action, Bindings};
use super::{theme, AppData, Keybinds, Localization, Settings, Startup, Theme};

pub(super) const STARTUP: &str = "Startup.json";

/// `None` when there is no such file. One that is only locked for a moment is tried again.
pub(super) fn read_text(path: &Path) -> io::Result<Option<String>> {
    let mut tries = 0;
    loop {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(json::decode(&bytes).into_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) if tries == 3 => return Err(error),
            Err(_) => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Writes a file of the app data through a temporary one, so that a crash or a full disk leaves the old file whole. For
/// files of a project there is `sb-project`'s `write`.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    stage_file(path, bytes)?.commit(true)
}

/// A complete, flushed file in the destination folder. Committing does only the final rename/link.
/// This lets a task validate its inputs once more without locking the project during the write.
/// Dropping a staged file without publishing it cleans up the temporary copy.
#[derive(Debug)]
pub struct StagedFile {
    destination: PathBuf,
    temporary: PathBuf,
    identity: FileIdentity,
    sealed: Option<FileStamp>,
    // Unix may reuse an inode as soon as its last handle goes away. Hold it
    // through the final checks of a streamed archive or media export.
    streaming: Option<fs::File>,
}

/// Metadata shared by the release scanner, streamed writes and grouped saves.
#[derive(Debug, Hash, PartialEq, Eq)]
pub struct FileStamp {
    identity: FileIdentity,
    size: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(windows)]
    changed: Option<i64>,
}

impl FileStamp {
    /// Whether this stamp includes a change time finer than a millisecond.
    /// A missing or rounded change time can hide a same-length edit whose
    /// last-write time was restored. In that case compare the contents again.
    /// A precise clock that landed on an exact millisecond also takes the safe path.
    pub fn has_submillisecond_change_time(&self) -> bool {
        #[cfg(unix)]
        {
            self.changed.1 % 1_000_000 != 0
        }
        #[cfg(windows)]
        {
            // FILE_BASIC_INFO counts intervals of 100 nanoseconds.
            self.changed.is_some_and(|time| time % 10_000 != 0)
        }
    }
}

#[cfg(unix)]
impl FileStamp {
    fn from_meta(meta: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            identity: FileIdentity::from_meta(meta),
            size: meta.len(),
            modified: meta.modified().ok(),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }

    pub fn at(_path: &Path, meta: &fs::Metadata) -> io::Result<Self> {
        Ok(Self::from_meta(meta))
    }

    pub fn of(file: &fs::File) -> io::Result<Self> {
        Ok(Self::from_meta(&file.metadata()?))
    }
}

#[cfg(windows)]
fn file_error(error: windows::core::Error) -> io::Error {
    // std::io classifies a Win32 status, whereas windows::core::Error holds an HRESULT.
    match windows::Win32::Foundation::WIN32_ERROR::from_error(&error) {
        Some(status) => io::Error::from_raw_os_error(status.0 as i32),
        None => error.into(),
    }
}

#[cfg(windows)]
fn unsupported_info(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(1 | 50 | 87))
}

#[cfg(windows)]
impl FileStamp {
    pub fn at(path: &Path, _meta: &fs::Metadata) -> io::Result<Self> {
        Self::of(&attributes(path)?)
    }

    pub fn of(file: &fs::File) -> io::Result<Self> {
        use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            FileBasicInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO,
        };
        let meta = file.metadata()?;
        if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Expected an ordinary file"));
        }
        let mut info = FILE_BASIC_INFO::default();
        // SAFETY: file remains open. FileBasicInfo fills this FILE_BASIC_INFO synchronously.
        let status = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileBasicInfo,
                (&raw mut info).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            )
        };
        // Some file systems only expose creation and last-write times.
        let changed = match status.map_err(file_error) {
            Ok(()) => Some(info.ChangeTime),
            Err(error) if unsupported_info(&error) => None,
            Err(error) => return Err(error),
        };
        Ok(Self { identity: FileIdentity::of(file)?, size: meta.len(), modified: meta.modified().ok(), changed })
    }
}

/// Compare a directory entry with a previously reviewed file or an open handle.
/// A file keeps its identity across ordinary writes. Use [FileStamp] to check for edits too.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileIdentity(u64, u128, Option<SystemTime>);

impl FileIdentity {
    /// Only for identifying a file across a rename. Windows can give a file
    /// the creation time of a recently removed destination (NTFS tunneling).
    /// Keep the full volume and file ID. Without a usable ID, stay strict.
    pub fn for_rename(&self) -> Self {
        if cfg!(windows) && self.1 != 0 {
            Self(self.0, self.1, None)
        } else {
            self.clone()
        }
    }
}

/// A new file that may need to be moved to a backup if a companion write fails.
/// Store its identity and the final timestamps, without keeping hundreds of files open.
#[derive(Debug)]
pub struct PublishedFile {
    path: PathBuf,
    parent: PathBuf,
    stamp: FileStamp,
}

impl PublishedFile {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Keep later edits or replacements at the original name. Never overwrite an existing backup.
    pub fn move_unchanged(&self, backup: &Path) -> Result<()> {
        let path = &self.path;
        let meta = match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => result.in_file(path)?,
        };
        if !meta.is_file()
            || FileStamp::at(path, &meta).in_file(path)? != self.stamp
            || path.parent().and_then(|parent| parent.canonicalize().ok()).as_ref() != Some(&self.parent)
        {
            return Err(AppError::conflict(format!("Kept a file that changed after creation: {}", path.display())));
        }
        move_exclusive(path, backup).in_file(backup)
    }
}

/// Move a file within one filesystem without replacing an existing destination.
/// On Windows and Unix a racing creator keeps its file, the source stays put
/// and the move returns an error. The caller owns the source and both parents.
/// Some Unix filesystems require a hard link followed by unlink, so a crash
/// during a successful move can leave both names pointing to the same file.
pub fn move_exclusive(source: &Path, destination: &Path) -> io::Result<()> {
    move_new(source, destination)
}

#[cfg(unix)]
fn move_new(source: &Path, destination: &Path) -> io::Result<()> {
    let mut path = tempfile::TempPath::try_from_path(source.to_owned())?;
    path.disable_cleanup(true);
    path.persist_noclobber(destination).map_err(|error| error.error)
}

// A failed rollback must not set FILE_ATTRIBUTE_TEMPORARY on the original file.
#[cfg(windows)]
fn move_new(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};
    let wide = |path: &Path| {
        let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
        if name.contains(&0) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid file name"));
        }
        name.push(0);
        Ok(name)
    };
    let source = wide(source)?;
    let destination = wide(destination)?;
    // SAFETY: both buffers are NUL terminated and alive for the call. Zero flags refuse replacement.
    unsafe { MoveFileExW(PCWSTR(source.as_ptr()), PCWSTR(destination.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(file_error)
}

#[cfg(unix)]
impl FileIdentity {
    fn from_meta(meta: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self(meta.dev(), meta.ino().into(), meta.created().ok())
    }

    pub fn of(file: &fs::File) -> io::Result<Self> {
        file.metadata().map(|meta| Self::from_meta(&meta))
    }

    pub fn at(_path: &Path, meta: &fs::Metadata) -> io::Result<Self> {
        Ok(Self::from_meta(meta))
    }
}

#[cfg(windows)]
fn attributes(path: &Path) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    };
    fs::File::options()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
}

#[cfg(windows)]
impl FileIdentity {
    pub fn of(file: &fs::File) -> io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx, BY_HANDLE_FILE_INFORMATION,
            FILE_ID_INFO,
        };
        // ReFS needs the full 128-bit identifier. Older volumes only provide the legacy index.
        let handle = HANDLE(file.as_raw_handle());
        let created = file.metadata()?.created().ok();
        let mut id = FILE_ID_INFO::default();
        // SAFETY: the open handle and the FILE_ID_INFO buffer outlive this synchronous call.
        let status = unsafe {
            GetFileInformationByHandleEx(handle, FileIdInfo, (&raw mut id).cast(), size_of::<FILE_ID_INFO>() as u32)
        };
        match status.map_err(file_error) {
            Ok(()) => return Ok(Self(id.VolumeSerialNumber, u128::from_le_bytes(id.FileId.Identifier), created)),
            Err(error) if unsupported_info(&error) => {}
            Err(error) => return Err(error),
        }
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file owns the handle throughout this call. info is a writable
        // BY_HANDLE_FILE_INFORMATION and Windows retains neither argument.
        unsafe { GetFileInformationByHandle(handle, &mut info) }.map_err(file_error)?;
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        Ok(Self(u64::from(info.dwVolumeSerialNumber), index.into(), created))
    }

    pub fn at(path: &Path, _meta: &fs::Metadata) -> io::Result<Self> {
        Self::of(&attributes(path)?)
    }
}

pub fn stage_file(path: &Path, bytes: &[u8]) -> Result<StagedFile> {
    // A grouped publish can prepare hundreds of files. Keep the identity and
    // timestamps, but do not require an open descriptor for every file.
    stage(path, false, |file| io::Write::write_all(file, bytes).in_file(path))
}

/// Stages a file from a stream or encoder. Any read, write or cancellation
/// error drops the incomplete file without touching the prior destination.
pub fn stage_with(path: &Path, write: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<StagedFile> {
    stage(path, true, write)
}

fn stage(path: &Path, streaming: bool, write: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<StagedFile> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).in_file(path)?;
    }
    let (temporary, mut file) = loop {
        let mut temp = path.as_os_str().to_owned();
        temp.push(format!(".{}-{}.tmp", process::id(), NEXT.fetch_add(1, Relaxed)));
        let temporary = PathBuf::from(temp);
        match fs::File::create_new(&temporary) {
            Ok(file) => break (temporary, file),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err).in_file(path),
        }
    };
    let identity = FileIdentity::of(&file).in_file(path)?;
    let mut staged = StagedFile { destination: path.to_owned(), temporary, identity, sealed: None, streaming: None };
    let result = write(&mut file).and_then(|_| file.sync_all().in_file(path));
    if streaming && cfg!(unix) {
        staged.streaming = Some(file);
    } else {
        drop(file);
    }
    result?;
    // Windows can finish setting the modification time when the writer closes.
    let meta = fs::symlink_metadata(&staged.temporary).in_file(path)?;
    staged.sealed = Some(FileStamp::at(&staged.temporary, &meta).in_file(path)?);
    Ok(staged)
}

impl StagedFile {
    fn unchanged(&self) -> io::Result<bool> {
        let meta = match fs::symlink_metadata(&self.temporary) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            result => result?,
        };
        if !meta.is_file() {
            return Ok(false);
        }
        let current = FileStamp::at(&self.temporary, &meta)?;
        Ok(self.identity == current.identity && self.sealed.as_ref().is_none_or(|stamp| *stamp == current))
    }

    fn verify(&self) -> Result<()> {
        if !self.unchanged().in_file(&self.temporary)? {
            return Err(AppError::conflict("The staged file changed before publication")
                .with_details(self.destination.display().to_string()));
        }
        Ok(())
    }

    /// With overwrite disabled, even a concurrent creator after the caller's last check wins.
    pub fn commit(self, overwrite: bool) -> Result<()> {
        self.commit_if(overwrite, || Ok(()))
    }

    /// Preserve the identity across the rename, which can change the Unix status-change timestamp.
    pub fn publish_new(self) -> Result<PublishedFile> {
        let path = self.destination.clone();
        let parent = path.parent().unwrap_or(Path::new(".")).canonicalize().in_file(&path)?;
        let identity = self.identity.clone();
        let original = self.sealed.as_ref().map(|s| (s.size, s.modified));
        self.commit(false)?;
        let meta = path.symlink_metadata().in_file(&path)?;
        let stamp = FileStamp::at(&path, &meta).in_file(&path)?;
        if !meta.is_file()
            || identity.for_rename() != stamp.identity.for_rename()
            || Some((stamp.size, stamp.modified)) != original
        {
            return Err(AppError::conflict(format!("Changed during creation: {}", path.display())));
        }
        Ok(PublishedFile { path, parent, stamp })
    }

    /// Recheck the caller's conditions before each publication attempt, including sharing retries.
    pub fn commit_if(mut self, overwrite: bool, check: impl Fn() -> Result<()>) -> Result<()> {
        if overwrite {
            self.replace(check)?;
            self.temporary.clear();
            return Ok(());
        }
        // Prefer an exclusive move so removable drives without hard links can accept new files.
        // On failure our Drop must check identity before removing the temporary.
        check()?;
        self.verify()?;
        match move_exclusive(&self.temporary, &self.destination) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err(AppError::conflict(format!("{} already exists", self.destination.display())))
            }
            Err(error) => Err(error).in_file(&self.destination),
            Ok(()) => {
                self.temporary.clear();
                Ok(())
            }
        }
    }

    // On Windows another program may be reading the destination. Recheck after each delay.
    fn replace(&self, check: impl Fn() -> Result<()>) -> Result<()> {
        for _ in 0..3 {
            check()?;
            self.verify()?;
            match fs::rename(&self.temporary, &self.destination) {
                Err(error) if cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)) => {
                    thread::sleep(Duration::from_millis(50));
                }
                result => return result.in_file(&self.destination),
            }
        }
        check()?;
        self.verify()?;
        fs::rename(&self.temporary, &self.destination).in_file(&self.destination)
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.temporary.as_os_str().is_empty() && self.unchanged().unwrap_or(false) {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

struct ConfigFile {
    path: PathBuf,
    order: Order,
    /// What the values here were when they were last the same as the file. The file may have changed since.
    saved: Object,
    /// Whether the file has every key. If not, it is written although nothing changed here.
    complete: bool,
    /// The values come from elsewhere (a theme), so all of them are written once one changes.
    replace: bool,
    /// It couldn't be read, nor copied, so writing it would lose what is in it.
    protected: bool,
    /// The user knows that it can't be written.
    warned: bool,
    /// The value that `saved` was made of, to see quickly that nothing changed.
    seen: Option<Arc<dyn Any + Send + Sync>>,
}

impl ConfigFile {
    fn new(folder: &Path, name: &str, order: Order) -> Self {
        Self {
            path: folder.join(name),
            order,
            saved: Object::new(),
            complete: false,
            replace: false,
            protected: false,
            warned: false,
            seen: None,
        }
    }

    /// `None` when the defaults are to be used: there is no file, or it can't be read and `failed` was logged.
    fn load(&mut self, localization: &Localization, failed: &str) -> Option<Object> {
        let error = match read_text(&self.path) {
            Ok(None) => return None,
            Ok(Some(text)) => match parse_object(&text) {
                Ok(object) => return Some(object),
                Err(error) => error,
            },
            Err(error) => error.into(),
        };
        tracing::error!("{}\n{error}", localization.format(failed, &[&self.name()]));
        self.keep_unreadable(localization);
        None
    }

    fn name(&self) -> String {
        self.path.display().to_string()
    }

    /// Copies the file to `.bak` before something else is written over it.
    fn keep_unreadable(&mut self, localization: &Localization) {
        let mut backup = self.path.as_os_str().to_owned();
        backup.push(".bak");
        match fs::copy(&self.path, &backup) {
            Ok(_) => {
                let backup = Path::new(&backup).display().to_string();
                tracing::warn!("{}", localization.format("SYS_Config_Backed_Up", &[&backup]));
            }
            Err(error) => {
                self.protected = true;
                tracing::warn!("{}\n{error}", localization.format("SYS_Config_Backup_Failed", &[&self.name()]));
            }
        }
    }

    /// The values are what `file` gave.
    fn loaded(&mut self, values: Object, file: &Object) {
        self.complete = is_complete(&values, file);
        self.saved = values;
    }

    /// Writes the file if `current` differs from what was last read or written. After a failure the next call tries
    /// again, but only the first one is logged.
    fn save<T: Any + Send + Sync>(
        &mut self,
        current: Arc<T>,
        localization: &Localization,
        values: impl FnOnce(&T) -> Object,
    ) -> Result<()> {
        let current_any: Arc<dyn Any + Send + Sync> = current.clone();
        if self.protected || self.complete && self.seen.as_ref().is_some_and(|seen| Arc::ptr_eq(seen, &current_any)) {
            return Ok(());
        }
        let mut ours = values(&current);
        // One that JSON can't hold is missing. It isn't removed: the file keeps the value it has
        for (key, value) in &self.saved {
            if !ours.contains_key(key) {
                ours.insert(key.clone(), value.clone());
            }
        }

        if !self.complete || ours != self.saved {
            if let Err(error) = self.write(&ours, localization) {
                if !self.warned {
                    self.warned = true;
                    tracing::warn!("{}\n{error}", localization.format("SYS_Config_Save_Failed", &[&self.name()]));
                }
                return Err(error);
            }
            self.saved = ours;
            self.complete = true;
            self.replace = false;
            self.warned = false;
        }
        self.seen = Some(current_any);
        Ok(())
    }

    fn write(&mut self, ours: &Object, localization: &Localization) -> Result<()> {
        // An error here leaves the file alone: it may only be locked
        let text = read_text(&self.path).in_file(&self.path)?;
        let theirs = match text.as_deref().map(parse_object) {
            Some(Ok(object)) => object,
            Some(Err(_)) => {
                self.keep_unreadable(localization);
                if self.protected {
                    return Ok(());
                }
                Object::new()
            }
            None => Object::new(),
        };
        let nothing = Object::new();
        let base = if self.replace { &nothing } else { &self.saved };
        let new = to_string(&merge(base, ours, &theirs, self.order, !self.complete), Encoder::Default)?;
        if text.as_deref() == Some(new.as_str()) {
            return Ok(());
        }
        write_file(&self.path, new.as_bytes())
    }
}

struct Files {
    startup: ConfigFile,
    configuration: ConfigFile,
    interface: ConfigFile,
    keybinds: ConfigFile,
    mousebinds: ConfigFile,
}

/// Empty until the settings are loaded. Held while files are read and written, never while a command waits for it.
#[derive(Clone, Default)]
struct Store(Arc<Mutex<Option<Files>>>);

/// Loads everything of this crate into `shared`: the first thing the program does. Problems are only logged, so set up
/// `tracing` before. Afterwards call [`save_changed`] about once a second and at the end.
pub fn load_all(shared: &Shared) {
    load_from(shared, &AppData::configuration());
}

/// [`load_all`] from another folder than that of the user, for tests.
pub fn load_from(shared: &Shared, folder: &Path) {
    let store = shared.get::<Store>();
    let mut files = store.0.lock();
    let files = files.insert(Files {
        startup: ConfigFile::new(folder, STARTUP, Order::Declared),
        configuration: ConfigFile::new(folder, "Configuration.json", Order::File("Param_Export_Delimiter")),
        interface: ConfigFile::new(folder, "Interface.json", Order::Declared),
        keybinds: ConfigFile::new(folder, "Keybinds.json", Order::Declared),
        mousebinds: ConfigFile::new(folder, "Mousebinds.json", Order::Declared),
    });

    // The language comes first, for the messages of the others
    let object = files.startup.load(&Localization::default(), "SYS_CFG_Failed_To_Read");
    let mut startup = object.as_ref().map(Startup::from_object).unwrap_or_default();
    if let Some(object) = &object {
        files.startup.loaded(startup.to_object(), object);
    }
    let localization = Localization::load(&mut startup);

    let keybinds = Keybinds {
        keys: load_bindings(&mut files.keybinds, &localization, "INPUT_Keybinds_Failed_Load"),
        mouse: load_bindings(&mut files.mousebinds, &localization, "INPUT_Mousebinds_Failed_Load"),
    };

    let mut settings = Settings::default();
    if let Some(object) = files.configuration.load(&localization, "SYS_CFG_Failed_To_Read") {
        let problems;
        (settings, problems) = Settings::from_object(&object);
        report(problems, &files.configuration, &localization);
        files.configuration.loaded(settings.to_object(), &object);
        settings.migrate_grids(&object);
    }
    settings.correct();

    let theme = load_theme(&mut files.interface, &settings.interface.Interface_Selected_Theme, &localization);

    shared.update(|value| *value = startup);
    shared.update(|value| *value = localization);
    shared.update(|value| *value = keybinds);
    shared.update(|value| *value = settings);
    shared.update(|value| *value = theme);
    let _ = save(files, shared); // logged there
}

fn load_bindings<A: Action>(file: &mut ConfigFile, localization: &Localization, failed: &str) -> Bindings<A> {
    let Some(object) = file.load(localization, failed) else { return Bindings::default() };
    let (bindings, skipped) = Bindings::from_object(&object);
    if !skipped.is_empty() {
        let name = file.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        tracing::info!("{}", localization.format("INPUT_Bindings_Skipped", &[&name, &skipped.join(", ")]));
    }
    file.loaded(bindings.to_object(), &object);
    bindings
}

/// The theme of that name, or else the user's own colours.
fn load_theme(interface: &mut ConfigFile, name: &str, localization: &Localization) -> Theme {
    let missing = ConfigFile::new(interface.path.parent().unwrap_or(Path::new("")), "Interface.json", interface.order);
    let protected = interface.protected;
    *interface = ConfigFile { protected, warned: interface.warned, ..missing };

    if !name.is_empty() {
        let path = theme::file(name);
        match read_text(&path).map_err(AppError::from).and_then(|text| text.as_deref().map(parse_object).transpose()) {
            Ok(Some(object)) => {
                let (mut theme, problems) = Theme::from_object(name, &object);
                report(
                    problems,
                    &ConfigFile { path, ..ConfigFile::new(Path::new(""), "", Order::Declared) },
                    localization,
                );
                theme.migrate(&object);
                // Interface.json stays as it is until the user changes a colour
                interface.saved = theme.to_object();
                interface.complete = true;
                interface.replace = true;
                return theme;
            }
            Ok(None) => {}
            Err(error) => {
                let path = path.display().to_string();
                tracing::error!("{}\n{error}", localization.format("INTERFACE_Theme_Failed_Read", &[&path]));
            }
        }
    }

    let Some(object) = interface.load(localization, "INTERFACE_UI_Failed_Read") else { return Theme::default() };
    let (mut theme, problems) = Theme::from_object("", &object);
    report(problems, interface, localization);
    interface.loaded(theme.to_object(), &object);
    theme.migrate(&object);
    theme
}

fn report(problems: Vec<(String, AppError)>, file: &ConfigFile, localization: &Localization) {
    for (key, error) in problems {
        let arguments: [&dyn super::localization::Argument; 3] = [&key, &file.name(), &error.message];
        tracing::warn!("{}", localization.format("SETTINGS_Value_Unreadable", &arguments));
    }
}

/// Writes the files whose values changed since they were last read or written. Reads and writes files, so don't call it
/// in a command that holds a lock. Failures are logged already; the first one is returned.
pub fn save_changed(shared: &Shared) -> Result<()> {
    let store = shared.get::<Store>();
    let mut files = store.0.lock();
    // Before anything is loaded there is nothing to compare with, and defaults must not go over a file
    files.as_mut().map_or(Ok(()), |files| save(files, shared))
}

fn save(files: &mut Files, shared: &Shared) -> Result<()> {
    let localization = shared.get::<Localization>();
    // The colours became the user's own. Interface.json may hold older ones, also where these are those of the theme
    if files.interface.replace && shared.get::<Theme>().name.is_empty() {
        files.interface.complete = false;
    }
    let keybinds = shared.get::<Keybinds>();
    [
        files.startup.save(shared.get(), &localization, Startup::to_object),
        files.configuration.save(shared.get(), &localization, Settings::to_object),
        files.interface.save(shared.get(), &localization, Theme::to_object),
        files.keybinds.save(keybinds.clone(), &localization, |keybinds: &Keybinds| keybinds.keys.to_object()),
        files.mousebinds.save(keybinds, &localization, |keybinds: &Keybinds| keybinds.mouse.to_object()),
    ]
    .into_iter()
    .collect()
}

pub(super) fn select_theme(shared: &Shared, name: &str) {
    let store = shared.get::<Store>();
    let mut files = store.0.lock();
    let localization = shared.get::<Localization>();
    let theme = match files.as_mut() {
        Some(files) => {
            // Colours the user changed would be gone with the theme that comes
            let _ = files.interface.save(shared.get(), &localization, Theme::to_object);
            load_theme(&mut files.interface, name, &localization)
        }
        None => return,
    };
    shared.update(|value| *value = theme);
    shared.update(|settings: &mut Settings| name.clone_into(&mut settings.interface.Interface_Selected_Theme));
}

pub(super) fn select_language(shared: &Shared, name: &str) {
    let mut startup = Startup::clone(&shared.get());
    startup.SetProgramLanguage = true;
    name.clone_into(&mut startup.Program_Language);
    let localization = Localization::load(&mut startup);
    shared.update(|value: &mut Startup| {
        value.SetProgramLanguage = true;
        value.Program_Language.clone_from(&localization.language);
    });
    shared.update(|value| *value = localization);
}

#[cfg(test)]
mod staged_tests {
    use super::*;
    use sb_contract::ErrorCode;

    #[test]
    fn rename_identity_preserves_the_volume_and_full_file_id() {
        let time = SystemTime::UNIX_EPOCH;
        let file = FileIdentity(1, 2, Some(time));
        let later = FileIdentity(1, 2, Some(time + Duration::from_secs(1)));
        assert_ne!(file, later);
        assert_eq!(file.for_rename() == later.for_rename(), cfg!(windows));
        assert_ne!(file.for_rename(), FileIdentity(3, 2, Some(time)).for_rename());
        assert_ne!(file.for_rename(), FileIdentity(1, 2 + (1 << 96), Some(time)).for_rename());
        assert_ne!(FileIdentity(1, 0, Some(time)).for_rename(), FileIdentity(1, 0, None).for_rename());
    }

    #[test]
    fn a_missing_or_rounded_change_time_calls_for_a_content_check() -> Result<()> {
        let mut stamp = FileStamp::of(&tempfile::tempfile()?)?;
        #[cfg(windows)]
        {
            stamp.changed = None;
            assert!(!stamp.has_submillisecond_change_time());
            stamp.changed = Some(10_000);
        }
        #[cfg(unix)]
        {
            stamp.changed = (1, 1_000_000);
        }
        assert!(!stamp.has_submillisecond_change_time());
        #[cfg(windows)]
        {
            stamp.changed = Some(10_001);
        }
        #[cfg(unix)]
        {
            stamp.changed.1 += 1;
        }
        assert!(stamp.has_submillisecond_change_time());
        Ok(())
    }

    #[test]
    fn a_rejected_publication_never_writes_the_destination() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("release.zip");
        for overwrite in [false, true] {
            let staged = stage_file(&path, b"new")?;
            fs::write(&path, b"other")?;
            let error = staged.commit_if(overwrite, || Err(AppError::conflict("destination changed"))).unwrap_err();
            assert_eq!(error.code, ErrorCode::Conflict);
            assert_eq!(fs::read(&path)?, b"other");
            assert_eq!(fs::read_dir(folder.path())?.count(), 1);
        }
        Ok(())
    }

    #[test]
    fn a_receipt_keeps_a_changed_file_and_an_existing_backup() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("item.bin");
        let backup = root.path().join("backup.bin");
        fs::write(&path, b"old")?;
        fs::remove_file(&path)?;
        let published = stage_file(&path, b"new")?.publish_new()?;
        fs::write(&backup, b"prior")?;
        #[cfg(windows)]
        use std::os::windows::fs::MetadataExt;
        #[cfg(windows)]
        let attributes = path.metadata()?.file_attributes();
        assert!(published.move_unchanged(&backup).is_err());
        #[cfg(windows)]
        assert_eq!(path.metadata()?.file_attributes(), attributes);
        assert_eq!(fs::read(&backup)?, b"prior");
        assert_eq!(fs::read(&path)?, b"new");
        fs::write(&path, b"revised")?;
        assert_eq!(published.move_unchanged(&root.path().join("next.bin")).unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(fs::read(&path)?, b"revised");
        Ok(())
    }

    #[test]
    fn a_substituted_temporary_is_neither_published_nor_deleted() -> Result<()> {
        let folder = tempfile::tempdir()?;
        for overwrite in [false, true] {
            let path = folder.path().join(format!("archive-{overwrite}.zip"));
            if overwrite {
                fs::write(&path, b"original")?;
            }
            let staged = stage_file(&path, b"stage")?;
            let temporary = staged.temporary.clone();
            let time = fs::metadata(&temporary)?.modified()?;
            fs::rename(&temporary, path.with_extension("moved"))?;
            fs::write(&temporary, b"other")?;
            fs::File::options().write(true).open(&temporary)?.set_modified(time)?;
            assert_eq!(staged.commit(overwrite).unwrap_err().code, ErrorCode::Conflict);
            assert_eq!(fs::read(&temporary)?, b"other");
            if overwrite {
                assert_eq!(fs::read(&path)?, b"original");
            } else {
                assert!(!path.exists());
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn an_unlinked_stream_cannot_be_replaced_by_recreating_its_name() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("archive.zip");
        let staged = stage_with(&path, |file| Ok(std::io::Write::write_all(file, b"stage")?))?;
        let temporary = staged.temporary.clone();
        let time = fs::metadata(&temporary)?.modified()?;
        fs::remove_file(&temporary)?;
        fs::write(&temporary, b"other")?;
        fs::File::options().write(true).open(&temporary)?.set_modified(time)?;
        assert_eq!(staged.commit(false).unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(fs::read(temporary)?, b"other");
        assert!(!path.exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_link_back_to_the_staged_file_is_not_the_staged_file() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("archive.zip");
        let staged = stage_file(&path, b"archive")?;
        let temporary = staged.temporary.clone();
        let moved = folder.path().join("moved");
        fs::rename(&temporary, &moved)?;
        std::os::unix::fs::symlink(&moved, &temporary)?;
        assert_eq!(staged.commit(false).unwrap_err().code, ErrorCode::Conflict);
        assert!(!path.exists());
        assert_eq!(fs::read_link(temporary)?, moved);
        Ok(())
    }
}
