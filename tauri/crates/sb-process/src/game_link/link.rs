use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use parking_lot::{Condvar, Mutex, MutexGuard};
use sb_contract::event::Cause;
use sb_contract::{AppError, ChangedIds, DocId, Event, Host, Part, Project, ProjectId, ProjectType, Result, Shared};
use sb_core::app_host;
use sb_project::vfs::Warning;
use sb_settings::Assets;
use serde::Serialize;
use ts_rs::TS;

use super::characters::CharacterReload;
use super::game::Game;
use super::offsets::{CharacterOffsets, GameLinkOffsets, OffsetGroup, OffsetGroups};
use super::process::{Process, Processes};
use super::quit_out::QuitOut;
use super::request::Requests;
use super::world::WorldReload;

/// The connection of a project to its running game, which all tools share that change the game (`GameLink.cs`). It is a
/// part of every open project: `project.parts.get::<GameLink>()?.clone()`.
///
/// Take a clone and work in a task, on a thread, never while the project is locked: looking for the game and searching it
/// take seconds. Nothing here attaches by itself; the game is looked for when a tool asks for it.
///
/// - Reading, for a list that a tool shows: [`lock`](Self::lock), then [`Access::attach`].
/// - Changing the game: [`begin`](Self::begin) an [`Operation`] first, so that no other tool does it at the same time.
#[derive(Clone)]
pub struct GameLink(Arc<Inner>);

impl Part for GameLink {}

struct Inner {
    host: Weak<Host>,
    shared: Shared,
    project: ProjectId,
    doc: DocId,
    game: ProjectType,
    processes: Option<Arc<dyn Processes>>,
    offsets: OnceLock<OffsetGroups<GameLinkOffsets>>,
    /// The game's program, from a tool with offsets for a game that the link itself has none for.
    program: OnceLock<String>,
    character_offsets: OnceLock<OffsetGroups<CharacterOffsets>>,
    connection: Mutex<Connection>,
    requests: Requests,
    status: Mutex<Status>,
    is_free: Condvar,
    /// Since the page was told the last time.
    has_changed: AtomicBool,
}

#[derive(Default)]
struct Connection {
    attached: Option<Attached>,
    attach_id: u32,
}

/// The game, and what the link itself found in it.
pub(super) struct Attached {
    pub(super) game: Game,
    quit_out: Option<QuitOut>,
    world: Option<WorldReload>,
    characters: Option<CharacterReload>,
}

/// What the interface shows of the link. Behind a lock of its own that is only held for a moment, so asking for it doesn't
/// wait for a search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub state: LinkState,
    /// About the state, in the user's language.
    pub message: String,
    /// What is being done to the game right now.
    pub activity: Option<Activity>,
    /// Whether quitting to the title screen was found in the attached game.
    pub can_quit_out: bool,
    /// The same for loading the world again: whether that saves first.
    pub world_reload_saves: Option<bool>,
    /// How the last one ended. None before the first.
    pub last_world_reload: Option<String>,
    pub last_quit_out: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GameLinkState")]
pub enum LinkState {
    /// Not looked for yet, not running, or disconnected.
    #[default]
    NotRunning,
    Attached,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GameLinkActivity")]
pub enum Activity {
    ReloadingWorld,
    QuittingOut,
    ReloadingCharacters,
    /// A tool of an editor sends something to the game.
    Sending,
}

impl GameLink {
    pub(super) fn new(host: &Arc<Host>, project: &Project, game: ProjectType) -> Self {
        Self(Arc::new(Inner {
            host: Arc::downgrade(host),
            shared: project.shared.clone(),
            project: project.id,
            doc: DocId(project.new_id()),
            game,
            processes: project.shared.service(),
            offsets: OnceLock::new(),
            program: OnceLock::new(),
            character_offsets: OnceLock::new(),
            connection: Mutex::default(),
            requests: Requests::default(),
            status: Mutex::default(),
            is_free: Condvar::new(),
            has_changed: AtomicBool::new(false),
        }))
    }

    /// Changes whenever [`status`](Self::status) does. Name it in the answer of a query that shows any of it.
    pub fn doc(&self) -> DocId {
        self.0.doc
    }

    pub fn status(&self) -> Status {
        self.0.status.lock().clone()
    }

    /// Whether a game can be reached at all on this system (`PlatformFeatures.GameMemory`).
    pub fn is_available(&self) -> bool {
        self.0.processes.is_some()
    }

    /// The program of the game. Empty when neither the link nor a tool knows it.
    fn exe_name(&self) -> &str {
        let own = self.offsets().exe_name();
        if own.is_empty() {
            self.0.program.get().map_or("", String::as_str)
        } else {
            own
        }
    }

    /// Whether anything is known about this game. Reads its offsets the first time.
    pub fn is_supported(&self) -> bool {
        !self.offsets().exe_name().is_empty()
    }

    /// What the program knows about this game, attached or not. For the tools whose offsets are in the same files.
    pub fn offsets(&self) -> &OffsetGroups<GameLinkOffsets> {
        self.0.offsets.get_or_init(|| self.load("Game Link", "GAMELINK_Offsets_Read_Failed"))
    }

    pub(super) fn character_offsets(&self) -> &OffsetGroups<CharacterOffsets> {
        let unreadable = "COMMON_CharacterReloader_Error_Failed_Read_Offsets";
        self.0.character_offsets.get_or_init(|| self.load("Character Reloader", unreadable))
    }

    /// Only from the program's own files: C# has no copy of them in a project either.
    fn load<T: OffsetGroup>(&self, folder: &str, unreadable: &str) -> OffsetGroups<T> {
        OffsetGroups::load(&Assets::path(folder).join(self.0.game.folder()), |file, error| {
            let message = self.text(unreadable, &[&file.display().to_string()]);
            app_host::log_warning(&Warning { message, error: Some(error) });
        })
    }

    /// Whether the world of this game can be loaded again, attached or not.
    pub fn offers_world_reload(&self) -> bool {
        self.offsets().iter().any(|group| !group.world_reload_method.is_blank())
    }

    /// Whether this game can be sent back to its title screen, attached or not.
    pub fn offers_quit_out(&self) -> bool {
        self.offsets().iter().any(|group| !group.quit_out_aob.is_blank())
    }

    /// Whether loading the world again saves first. Where it doesn't (AC6), what was done since the last save is lost. From
    /// the attached game, or else from the offsets.
    pub fn world_reload_saves(&self) -> bool {
        self.0.status.lock().world_reload_saves.unwrap_or_else(|| {
            let saves = |group: &GameLinkOffsets| {
                !group.world_reload_method.is_blank() && !group.world_save_request_aob.is_blank()
            };
            self.offsets().iter().any(saves)
        })
    }

    pub(super) fn shared(&self) -> &Shared {
        &self.0.shared
    }

    pub(super) fn requests(&self) -> &Requests {
        &self.0.requests
    }

    /// The project is closed. Those who still have the link can do nothing with it from now on.
    pub(super) fn end(&self) {
        self.0.requests.end();
    }

    /// A text of the program in the user's language.
    pub(crate) fn text(&self, key: &str, arguments: &[&str]) -> String {
        app_host::text(&self.0.shared)(key, arguments)
    }

    // ---------------------------------------------------------------- Access

    /// Waits until nobody else uses the connection. Hold it for one piece of work: a tool that changes the game or lists
    /// something from it waits meanwhile.
    pub fn lock(&self) -> Access<'_> {
        Access { link: self, connection: Some(self.0.connection.lock()) }
    }

    /// Asks the game something every `interval`, the first time after one. The lock is free in between.
    pub fn wait_for(
        &self,
        attach_id: u32,
        timeout: Duration,
        interval: Duration,
        mut is_met: impl FnMut(&Game) -> Result<bool>,
    ) -> Result<Waited> {
        self.poll(timeout, interval, |access| {
            let answer = is_met(access.game(attach_id)?);
            // Asked again: it may have failed because the game ended just now
            access.game(attach_id).map(|_| answer)
        })
    }

    /// `ask` gives None when the game is gone.
    pub(super) fn poll(
        &self,
        timeout: Duration,
        interval: Duration,
        mut ask: impl FnMut(&Access) -> Option<Result<bool>>,
    ) -> Result<Waited> {
        let Some(processes) = &self.0.processes else { return Ok(Waited::GameEnded) };
        let mut waited = Duration::ZERO;
        while waited < timeout {
            processes.sleep(interval);
            waited += interval.max(Duration::from_millis(1));
            let Some(is_met) = ask(&self.lock()) else { return Ok(Waited::GameEnded) };
            if is_met? {
                return Ok(Waited::Met);
            }
        }
        Ok(Waited::TimedOut)
    }

    /// Closes the connection. The next use attaches again.
    pub fn detach(&self) {
        let mut access = self.lock();
        access.close();
        self.set_state(LinkState::NotRunning, String::new());
    }

    // ---------------------------------------------------------------- One action at a time

    /// Keeps every other tool from changing the game until this is dropped. `Refused` while another one does.
    pub fn begin(&self, activity: Activity) -> Result<Operation> {
        let mut status = self.0.status.lock();
        if status.activity.is_some() {
            drop(status);
            return Err(AppError::refused(self.text("MAP_WorldReloader_Busy", &[])));
        }
        Ok(self.start(&mut status, activity))
    }

    /// Like [`begin`](Self::begin), but waits until the game is free, for what must not get lost. `check` can end the wait;
    /// that is [`TaskContext::check`](sb_contract::TaskContext::check) in a task.
    pub fn begin_when_free(&self, activity: Activity, check: impl Fn() -> Result<()>) -> Result<Operation> {
        let mut status = self.0.status.lock();
        while status.activity.is_some() {
            self.0.is_free.wait_for(&mut status, Duration::from_millis(200));
            MutexGuard::unlocked(&mut status, &check)?;
        }
        Ok(self.start(&mut status, activity))
    }

    fn start(&self, status: &mut MutexGuard<Status>, activity: Activity) -> Operation {
        status.activity = Some(activity);
        self.0.has_changed.store(true, Relaxed);
        MutexGuard::unlocked(status, || self.announce());
        Operation(self.clone())
    }

    // ---------------------------------------------------------------- Status

    fn set_state(&self, state: LinkState, message: String) {
        self.change(|status| (status.state, status.message) = (state, message));
    }

    pub(super) fn change(&self, change: impl FnOnce(&mut Status)) {
        let mut status = self.0.status.lock();
        let before = status.clone();
        change(&mut status);
        // A tool that waits for the game looks for it again and again
        if *status != before {
            self.0.has_changed.store(true, Relaxed);
        }
    }

    /// Tells the page to ask again. That takes the project's lock, so never while the connection or the status is locked.
    fn announce(&self) {
        if self.0.has_changed.swap(false, Relaxed) {
            if let Some(host) = self.0.host.upgrade() {
                announce(&host, self.0.project, self.0.doc);
            }
        }
    }
}

/// Tells the page that what it knows about a document is old. A project that was closed meanwhile has no page.
pub(crate) fn announce(host: &Host, project: ProjectId, doc: DocId) {
    let _ = host.read_project(project, |project| {
        emit(project, doc);
        Ok(())
    });
}

pub(super) fn emit(project: &Project, doc: DocId) {
    project.emit(Event::DocChanged(sb_contract::event::DocChanged {
        project: project.id,
        cause: Cause::Replace,
        version: project.next_version(),
        docs: vec![doc],
        ids: ChangedIds::All,
    }));
}

/// How [`GameLink::wait_for`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waited {
    Met,
    TimedOut,
    /// Or the link was closed, or attached to another process.
    GameEnded,
}

/// The connection, for as long as this is held.
pub struct Access<'a> {
    link: &'a GameLink,
    connection: Option<MutexGuard<'a, Connection>>,
}

impl Access<'_> {
    /// The game, which is looked for if the link isn't attached to one that still runs. The error is what the state says
    /// then: the game isn't running, or can't be opened.
    pub fn attach(&mut self) -> Result<&Game> {
        self.attached().map(|attached| &attached.game)
    }

    /// Like [`attach`](Self::attach), for a tool that knows a game the link has no offsets for: this is its program then.
    pub fn attach_to(&mut self, exe_name: &str) -> Result<&Game> {
        if !exe_name.is_empty() {
            self.link.0.program.get_or_init(|| exe_name.to_owned());
        }
        self.attach()
    }

    /// The game if it is still the one with this [`attach_id`](Game::attach_id), so that what was found in it holds.
    pub fn game(&self, attach_id: u32) -> Option<&Game> {
        let attached = self.connection.as_ref()?.attached.as_ref()?;
        let is_same = attached.game.attach_id() == attach_id && !attached.game.process().has_ended();
        is_same.then_some(&attached.game)
    }

    /// Closes the connection and shows why, when what was read makes no sense.
    pub fn fail(&mut self, message: impl Into<String>) {
        self.close();
        self.link.set_state(LinkState::Failed, message.into());
    }

    fn attached(&mut self) -> Result<&mut Attached> {
        self.link.requests().check()?;
        let ended = |attached: &Attached| attached.game.process().has_ended();
        if self.connection().attached.as_ref().is_none_or(ended) {
            self.close();
            let process = self.link.find_game()?;
            self.connection().attach_id += 1;
            let game = Game::new(process, self.connection().attach_id);
            let mut attached = Attached { game, quit_out: None, world: None, characters: None };
            self.link.find_quit_out(&mut attached);
            self.link.find_world(&mut attached);
            self.connection().attached = Some(attached);
        }
        self.connection().attached.as_mut().ok_or_else(|| AppError::internal("The link isn't attached"))
    }

    /// What wasn't found when the link attached earlier is looked for again, here and in `world`: a game that had only just
    /// started may not have had all of its code yet.
    pub(super) fn quit_out(&mut self) -> Result<(Game, Option<QuitOut>)> {
        let (link, known) = (self.link, self.connection().attach_id);
        let attached = self.attached()?;
        if attached.quit_out.is_none() && attached.game.attach_id() == known {
            link.find_quit_out(attached);
        }
        Ok((attached.game.again(), attached.quit_out))
    }

    pub(super) fn world(&mut self) -> Result<(Game, Option<WorldReload>)> {
        let (link, known) = (self.link, self.connection().attach_id);
        let attached = self.attached()?;
        if attached.world.is_none() && attached.game.attach_id() == known {
            link.find_world(attached);
        }
        Ok((attached.game.again(), attached.world))
    }

    /// The game with what the reload of characters found in it. `find` runs once for each attached process, and again
    /// after a failure: the game may only have started.
    pub(super) fn characters(
        &mut self,
        find: impl FnOnce(&Game) -> Result<CharacterReload>,
    ) -> Result<(&Game, &CharacterReload)> {
        let attached = self.attached()?;
        let found = match attached.characters.take() {
            Some(found) => found,
            None => find(&attached.game)?,
        };
        Ok((&attached.game, attached.characters.insert(found)))
    }

    fn connection(&mut self) -> &mut Connection {
        // Only the drop takes it
        self.connection.as_mut().expect("the connection is held")
    }

    fn close(&mut self) {
        if self.connection().attached.take().is_some() {
            self.link.change(|status| {
                status.can_quit_out = false;
                status.world_reload_saves = None;
            });
        }
    }
}

impl Drop for Access<'_> {
    fn drop(&mut self) {
        let has_ended = self.connection().attached.as_ref().is_some_and(|attached| attached.game.process().has_ended());
        if has_ended {
            self.close();
            self.link.set_state(LinkState::NotRunning, self.link.not_running());
        }
        self.connection = None;
        self.link.announce();
    }
}

impl GameLink {
    /// Finds the game's process and opens it. What is wrong is shown as the state, too.
    fn find_game(&self) -> Result<Arc<dyn Process>> {
        let fail = |state, message: String| {
            self.set_state(state, message.clone());
            Err(AppError::refused(message))
        };
        if self.exe_name().is_empty() {
            return fail(LinkState::Failed, self.text("GAMELINK_State_Not_Supported", &[]));
        }
        let Some(processes) = &self.0.processes else {
            let message = self.no_games();
            static LOGGED: AtomicBool = AtomicBool::new(false);
            if !LOGGED.swap(true, Relaxed) {
                tracing::warn!("{message}");
            }
            return fail(LinkState::Failed, message);
        };
        let exe_name = self.exe_name();
        let mut refused = None;
        for id in processes.find(exe_name) {
            match processes.open(id) {
                // The game may have ended since, and its id gone to something else
                Ok(process) if process.exe_name().eq_ignore_ascii_case(exe_name) => {
                    self.set_state(
                        LinkState::Attached,
                        self.text("GAMELINK_State_Attached", &[exe_name, &process.id().to_string()]),
                    );
                    tracing::info!("[Game Link] Attached to {exe_name} {}, pid {id}.", process.version());
                    return Ok(process);
                }
                Ok(_) => {}
                Err(error) => refused = refused.or(Some(error)),
            }
        }
        match refused {
            Some(error) => fail(LinkState::Failed, self.text("GAMELINK_State_Open_Failed", &[&error.to_string()])),
            None => fail(LinkState::NotRunning, self.not_running()),
        }
    }

    /// Why no game can be reached on this system. None where one can be.
    pub fn unavailable(&self) -> Option<String> {
        (!self.is_available()).then(|| self.no_games())
    }

    /// What there is instead of a link on a system without one.
    pub(super) fn no_games(&self) -> String {
        let system = match std::env::consts::OS {
            "linux" => "Linux",
            "macos" => "macOS",
            other => other,
        };
        self.text("PLATFORM_GameMemory_Unavailable", &[system])
    }

    pub(crate) fn not_running(&self) -> String {
        self.text("GAMELINK_State_Not_Running", &[self.exe_name()])
    }

    /// Looks through the game's code only if the offsets have the action. The same for `find_world`.
    fn find_quit_out(&self, attached: &mut Attached) {
        let groups = self.offsets().for_version(attached.game.version());
        attached.quit_out = QuitOut::find(&attached.game, &groups);
        self.change(|status| status.can_quit_out = attached.quit_out.is_some());
    }

    fn find_world(&self, attached: &mut Attached) {
        let groups = self.offsets().for_version(attached.game.version());
        attached.world = WorldReload::find(&attached.game, &groups);
        self.change(|status| status.world_reload_saves = attached.world.map(|world| world.saves_first()));
    }
}

/// The right to change the game, for one tool at a time. Dropping it lets the next one begin.
pub struct Operation(GameLink);

impl Operation {
    pub fn link(&self) -> &GameLink {
        &self.0
    }

    /// Shows that something else is done meanwhile, such as loading the world after a tool sent its change.
    pub(super) fn show<R>(&self, activity: Activity, run: impl FnOnce() -> R) -> R {
        let set = |activity| {
            let mut before = None;
            self.0.change(|status| before = std::mem::replace(&mut status.activity, activity));
            self.0.announce();
            before
        };
        let before = set(Some(activity));
        let result = run();
        set(before);
        result
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        self.0.change(|status| status.activity = None);
        self.0 .0.is_free.notify_all();
        self.0.announce();
    }
}
