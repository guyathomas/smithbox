//! What only this program keeps between two runs, in files of its own beside the settings of the C# program: the layout
//! of the page and where the file dialogs were left.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, InFile, Result, Shared};
use sb_settings::settings::json::{self, Encoder};
use sb_settings::write_file;
use serde_json::{Map, Value};

/// The page's own text, which nobody here looks into.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Layout(pub Option<Arc<str>>);

/// The folder each kind of file dialog was left in.
#[derive(Clone, Default, PartialEq)]
struct Places(BTreeMap<String, String>);

const LAYOUT: &str = "tauri-layout.json";
const SETTINGS: &str = "tauri-settings.json";
const PLACES: &str = "Places";

/// Locked while files are read and written.
#[derive(Clone, Default)]
struct Store(Arc<Mutex<Option<Saved>>>);

struct Saved {
    folder: PathBuf,
    layout: Arc<Layout>,
    places: Arc<Places>,
    /// It couldn't be read, so it must not be written.
    protected: [bool; 2],
    warned: bool,
}

pub(super) fn load(shared: &Shared, folder: &Path) {
    let (layout, layout_protected) = read(&folder.join(LAYOUT));
    let (settings, settings_protected) = read(&folder.join(SETTINGS));
    let places = settings.and_then(|(_, value)| value.get(PLACES).cloned());
    let places = Places(places.and_then(|places| serde_json::from_value(places).ok()).unwrap_or_default());
    shared.update(|current| *current = Layout(layout.map(|(text, _)| text.into())));
    shared.update(|current| *current = places);
    *shared.get::<Store>().0.lock() = Some(Saved {
        folder: folder.to_owned(),
        layout: shared.get(),
        places: shared.get(),
        protected: [layout_protected, settings_protected],
        warned: false,
    });
}

/// The text and what is in it, and whether the file has to stay as it is.
fn read(path: &Path) -> (Option<(String, Value)>, bool) {
    let text = match fs::read(path) {
        Ok(bytes) => json::decode(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (None, false),
        Err(error) => {
            tracing::warn!("{} couldn't be read, so it won't be changed: {error}", path.display());
            return (None, true);
        }
    };
    match serde_json::from_str(&text) {
        Ok(value) => (Some((text, value)), false),
        Err(error) => {
            tracing::warn!("{} is damaged: {error}", path.display());
            let mut backup = path.as_os_str().to_owned();
            backup.push(".bak");
            (None, fs::copy(path, &backup).is_err())
        }
    }
}

/// Writes what changed.
pub(super) fn save(shared: &Shared) {
    let store = shared.get::<Store>();
    let mut saved = store.0.lock();
    let Some(saved) = &mut *saved else { return };
    let (layout, places) = (shared.get::<Layout>(), shared.get::<Places>());

    // One that fails must not keep the other from being written
    let mut result = Ok(());
    if *layout != *saved.layout {
        let written = match &layout.0 {
            Some(text) if !saved.protected[0] => write_file(&saved.folder.join(LAYOUT), text.as_bytes()),
            _ => Ok(()),
        };
        match written {
            Ok(()) => saved.layout = layout,
            Err(error) => result = Err(error),
        }
    }
    if *places != *saved.places {
        let written = match saved.protected[1] {
            true => Ok(()),
            false => write_places(&saved.folder.join(SETTINGS), &places),
        };
        match written {
            Ok(()) => saved.places = places,
            Err(error) => result = Err(error),
        }
    }
    match result {
        Ok(()) => saved.warned = false,
        Err(error) if !saved.warned => {
            saved.warned = true;
            tracing::warn!(
                details = error.details.unwrap_or_default(),
                "The layout couldn't be saved: {}",
                error.message
            );
        }
        Err(_) => {}
    }
}

/// Everything else in the file stays.
fn write_places(path: &Path, places: &Places) -> Result<()> {
    let mut settings: Map<String, Value> = match fs::read(path) {
        Ok(bytes) => serde_json::from_str(&json::decode(&bytes)).unwrap_or_default(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(error) => return Err(error).in_file(path),
    };
    settings.insert(PLACES.to_owned(), serde_json::to_value(&places.0)?);
    write_file(path, json::to_string(&settings, Encoder::Relaxed)?.as_bytes())
}

pub(super) fn set_layout(shared: &Shared, text: &str) -> Result<()> {
    serde_json::from_str::<serde::de::IgnoredAny>(text)
        .map_err(|error| AppError::invalid("The layout isn't JSON").with_details(error.to_string()))?;
    shared.update(|layout: &mut Layout| layout.0 = Some(text.into()));
    Ok(())
}

/// Where a file dialog with this [`place`](sb_contract::services::platform::PickOptions::place) was left. For the
/// implementations of `Platform`.
pub fn place(shared: &Shared, name: &str) -> Option<PathBuf> {
    shared.get::<Places>().0.get(name).map(PathBuf::from).filter(|folder| folder.is_dir())
}

/// `chosen` is the file or folder the user picked.
pub fn remember_place(shared: &Shared, name: &str, chosen: &Path) {
    let folder = if chosen.is_dir() { Some(chosen) } else { chosen.parent() };
    if let Some(folder) = folder.filter(|folder| !folder.as_os_str().is_empty()) {
        let folder = folder.display().to_string();
        shared.update(|places: &mut Places| places.0.insert(name.to_owned(), folder));
    }
}
