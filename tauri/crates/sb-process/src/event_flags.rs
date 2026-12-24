//! Event flags: which IDs a game stores and what their ranges are for, and those of the running game. Package
//! `core-event-flags` (tauri/docs/map-core-2.md §17).
//!
//! ```ignore
//! let flags = project.parts.get::<EventFlags>()?;
//! let info = flags.describe(flag);        // None for a game without a list, or before it is read
//! ```

mod allocation;
mod commands;
mod layout;
mod monitor;
mod rows;
mod tables;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, Weak};

use sb_containers::ReadOptions;
use sb_contract::services::ProjectExtension;
use sb_contract::{DocId, Host, Part, Project, ProjectId, ProjectType, Registry, Result, Shared};
use sb_core::reference_helpers::{Link, Resolved, Resolver};
use sb_project::project_model::{containers_game, read_options, AliasType, ProjectModel};
use sb_project::vfs::ProjectFiles;
use sb_settings::settings::{Localization, Settings};

use crate::game_link::{announce, GameLink};

pub use allocation::{EventFlagAllocation, EventFlagInfo, Validity};
pub use layout::{BitOrder, Chunk, EventFlagLayout, Region};
pub use monitor::{ChangeKind, EventFlagMonitor, FlagChange, LastWrite, MonitorInfo, MonitorOptions, MonitorStatus};

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    r.service::<dyn Resolver>(Arc::new(FlagResolver));
    commands::register(r);
}

/// The event flags of a project, a part of every open one.
#[derive(Clone)]
pub struct EventFlags(Arc<Inner>);

impl Part for EventFlags {}

struct Inner {
    host: Weak<Host>,
    shared: Shared,
    project: ProjectId,
    doc: DocId,
    /// What the lists are read from. None for a game that has none.
    source: Option<(ProjectFiles, ReadOptions)>,
    is_reading: AtomicBool,
    allocation: OnceLock<Option<Arc<EventFlagAllocation>>>,
    monitor: EventFlagMonitor,
}

impl EventFlags {
    /// Changes when the lists have been read. Name it in the answer of a query that shows what a flag is.
    pub fn doc(&self) -> DocId {
        self.0.doc
    }

    /// Which flags the game stores. None for a game other than Elden Ring, when the lists can't be read, and while they are:
    /// the first call begins that on a thread, and the [`doc`](Self::doc) changes at its end.
    pub fn allocation(&self) -> Option<&Arc<EventFlagAllocation>> {
        if let Some(read) = self.0.allocation.get() {
            return read.as_ref();
        }
        if self.0.source.is_some() && !self.0.is_reading.swap(true, Relaxed) {
            let flags = self.clone();
            let run = move || {
                flags.read_allocation();
                if let Some(host) = flags.0.host.upgrade() {
                    announce(&host, flags.0.project, flags.0.doc);
                }
            };
            if let Err(error) = std::thread::Builder::new().name("event flags".to_owned()).spawn(run) {
                tracing::error!("The event flags can't be read: {error}");
            }
        }
        None
    }

    /// Whether the lists are still being read, so that [`allocation`](Self::allocation) may give something later.
    pub fn is_reading(&self) -> bool {
        self.0.source.is_some() && self.0.allocation.get().is_none()
    }

    /// Like [`allocation`](Self::allocation), but waits for the lists. In a task.
    pub fn read_allocation(&self) -> Option<&Arc<EventFlagAllocation>> {
        let read = || {
            let (files, options) = self.0.source.as_ref()?;
            let words = self.words();
            let read = EventFlagAllocation::read(files, options, &words);
            let log = |error| tracing::error!("{} {error}", words.get("EVENTFLAG_Log_Build_Failed"));
            read.map_err(log).ok().map(Arc::new)
        };
        self.0.allocation.get_or_init(read).as_ref()
    }

    /// Whether the flag is stored, its range and what that is for. None as for [`allocation`](Self::allocation).
    pub fn describe(&self, flag: i64) -> Option<EventFlagInfo> {
        self.allocation().map(|allocation| allocation.describe(flag, &self.words()))
    }

    /// Why a flag can't be used, for a mark beside it: the first line says it in short. None for a flag that is stored, for 0,
    /// and when nobody knows.
    pub fn warning(&self, flag: i64) -> Option<String> {
        let info = self.describe(flag).filter(|info| info.validity == Validity::Unallocated)?;
        let words = self.words();
        Some(format!("{}\n{}", info.summary(&words)?, info.tooltip(&words)))
    }

    /// The flags of the running game.
    pub fn monitor(&self) -> &EventFlagMonitor {
        &self.0.monitor
    }

    fn words(&self) -> Arc<Localization> {
        self.0.shared.get::<Localization>()
    }
}

struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()> {
        let model = project.parts.get::<ProjectModel>()?;
        let game = model.descriptor.project_type;
        let source = if game == ProjectType::ER {
            Some((model.files.clone(), read_options(containers_game(game)?, &project.shared.get::<Settings>())))
        } else {
            None
        };
        let monitor = EventFlagMonitor::new(project.parts.get::<GameLink>()?.clone());
        project.parts.insert(EventFlags(Arc::new(Inner {
            host: Arc::downgrade(host),
            shared: project.shared.clone(),
            project: project.id,
            doc: DocId(project.new_id()),
            source,
            is_reading: AtomicBool::new(false),
            allocation: OnceLock::new(),
            monitor,
        })));
        Ok(())
    }
}

/// Warns beside a value that is a flag the game doesn't store.
struct FlagResolver;

impl Resolver for FlagResolver {
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved> {
        if !matches!(link, Link::Alias { aliases: AliasType::EventFlags }) {
            return None;
        }
        let flags = project.parts.get::<EventFlags>().ok()?;
        match flags.warning(id) {
            Some(warning) => Some(Resolved::Broken(warning)),
            None => flags.is_reading().then_some(Resolved::Reading),
        }
    }
}
