//! Start and end of the program, opening and closing projects, saving, the log and links. Package `core-app-host`
//! (tauri/docs/wave-1.md).
//!
//! `app` and `headless` start like this:
//!
//! ```ignore
//! log::init();
//! crash::install(version, show_error);
//! let shared = Shared::default();
//! sb_settings::load_all(&shared);
//! let host = headless::host(shared);
//! app_host::start(&host, version);
//! ```

mod commands;
pub mod crash;
mod files;
mod housekeeping;
mod keep;
mod load_trace;
pub mod log;
pub mod page;
mod projects;
mod state;
pub mod testing;

use std::sync::Arc;

use sb_contract::{Host, Shared};
use sb_project::project_model::Descriptors;
use sb_project::vfs::{Text, Warning};
use sb_settings::localization::Argument;
use sb_settings::{AppData, Localization, Settings};

pub use commands::*;
pub use files::unsaved;
pub use keep::{place, remember_place};
pub use page::Window;
pub use projects::{create, prepare_oodle};
pub use state::{descriptor, edit_descriptor, Projects};

/// What the program is called, for the window's title and crash logs.
#[derive(Debug, Clone, Default)]
pub struct Version(pub String);

/// Reads the project list, begins to save settings and projects by themselves, and opens the project that is marked for it.
/// `settings::load_all` comes before.
pub fn start(host: &Arc<Host>, version: &str) {
    host.shared.update(|current: &mut Version| current.0 = version.to_owned());
    log::attach(host);
    log::open_file(&AppData::root().join("Logs"));
    load_trace::configure(&host.shared, load_trace::folders(std::env::current_exe().ok(), AppData::root()));
    crash::attach(host);
    tracing::info!("Smithbox {version}");
    keep::load(&host.shared, &AppData::configuration());
    if let Err(error) = state::load(host, Descriptors::new()) {
        tracing::error!("The project list couldn't be loaded: {error}");
    }
    housekeeping::start(host);
    if host.shared.get::<Settings>().project.Project_Enable_Auto_Load {
        projects::auto_load(host);
    }
}

/// Writes what the housekeeping would write within the next second. For the end of the program; may be called twice.
pub fn save_state(shared: &Shared) {
    // Each logs its own failures
    let _ = sb_settings::save_changed(shared);
    state::save(shared);
    keep::save(shared);
}

/// The texts of the program in the user's language, for [`sb_project`].
pub fn text(shared: &Shared) -> Text {
    let localization = shared.get::<Localization>();
    Arc::new(move |key, arguments| {
        let arguments: Vec<&dyn Argument> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}

/// Puts a warning of [`sb_project`] into the log.
pub fn log_warning(warning: &Warning) {
    match &warning.error {
        Some(error) => {
            tracing::warn!(details = error.details.as_deref().unwrap_or_default(), "{}\n{error}", warning.message);
        }
        None => tracing::warn!("{}", warning.message),
    }
}
