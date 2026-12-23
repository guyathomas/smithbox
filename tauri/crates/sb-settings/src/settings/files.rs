//! Loads the settings files and writes back what changed.
//!
//! The C# program may be open at the same time, so a file is read again right before it is written and only the keys that
//! changed here are replaced (backend.md §7).

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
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
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // Not the C# program's `.tmp`: it may be writing at this moment
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{}-{}.tmp", process::id(), NEXT.fetch_add(1, Relaxed)));
    let temp = PathBuf::from(temp);

    let write = || {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = fs::File::create(&temp)?;
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        drop(file);
        replace(&temp, path)
    };
    write()
        .inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
        .in_file(path)
}

/// On Windows a file that another program reads can't be replaced at that moment. The last save, when the program ends, has no
/// later one that would make up for it.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..3 {
        match fs::rename(from, to) {
            Err(error) if cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)) => {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
    fs::rename(from, to)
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
