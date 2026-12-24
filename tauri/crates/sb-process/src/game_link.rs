//! The link to the running game: reading and changing its memory, loading its world again and reloading characters.
//! Package `core-game-link` (tauri/docs/map-core-2.md §14).
//!
//! A tool of an editor gets the project's [`GameLink`] and works with it in a task:
//!
//! ```ignore
//! let link = cx.read(|project| project.parts.get::<GameLink>().cloned())?;
//! let operation = link.begin_when_free(Activity::Sending, || cx.check())?;
//! let mut access = link.lock();
//! let game = access.attach()?;
//! if self.found_in != Some(game.attach_id()) {
//!     // scan() for the addresses, and keep them with the attach_id
//! }
//! let buffers = game.buffers();
//! let data = buffers.allocate(bytes.len(), false)?;
//! game.write(data, &bytes)?;
//! // ... and code that uses it, for buffers.run_thread(..)
//! drop(access);
//! operation.reload_world()?;
//! ```

mod characters;
mod commands;
mod game;
mod link;
mod offsets;
mod pattern;
mod process;
mod quit_out;
mod reloader;
mod request;
pub mod testing;
#[cfg(windows)]
mod windows;
mod world;

use std::sync::Arc;

use sb_contract::services::ProjectExtension;
use sb_contract::{Host, Part, Project, Registry, Result};
use sb_project::project_model::ProjectModel;

pub use game::{Buffers, Code, Game, Match};
pub(crate) use link::announce;
pub use link::{Access, Activity, GameLink, LinkState, Operation, Status, Waited};
pub use offsets::{CharacterOffsets, Field, GameLinkOffsets, OffsetGroup, OffsetGroups};
pub use pattern::{offset, parse_bytes, parse_hex, Pattern, Relative};
pub use process::{Module, Process, Processes, Region, ThreadOutcome};
pub use reloader::CharacterReloader;

pub fn register(r: &mut Registry) {
    #[cfg(windows)]
    r.service::<dyn Processes>(Arc::new(windows::WindowsProcesses));
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    commands::register(r);
}

struct Extension;

/// A task may hold the link for longer than its project is open, so this ends it.
struct EndWithProject(GameLink);

impl Part for EndWithProject {}

impl Drop for EndWithProject {
    fn drop(&mut self) {
        self.0.end();
    }
}

impl ProjectExtension for Extension {
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let link = GameLink::new(host, project, game);
        let reloader = CharacterReloader::new(project, link.clone());
        project.parts.insert(EndWithProject(link.clone()));
        project.parts.insert(link);
        project.parts.insert(reloader);
        Ok(())
    }
}
