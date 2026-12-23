//! Checks every file a project saves, whichever editor saves it (`GameReadGuard.cs`). A file the game can't load is held back
//! until the user decides; anything less is saved and reported.

mod commands;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Weak};
use std::thread;

use parking_lot::Mutex;
use sb_containers::{DcxType, Game, ReadOptions};
use sb_contract::event::{Cause, DocChanged};
use sb_contract::services::ProjectExtension;
use sb_contract::{
    AppError, ChangedIds, DocId, ErrorCode, Event, Host, Part, Project, ProjectId, ProjectType, Registry, Result,
    Shared,
};
use sb_edit::{is_automatic_save, is_recovering};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::{Localization, Settings};

use crate::{GameReadIssue, GameReadProfile, GameReadReport, GameReadResult, GameReadSeverity, ReadError};

pub use commands::GameReadSaves;

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    commands::register(r);
}

pub type CheckFile = dyn Fn(&'static GameReadProfile, &str, &[u8], Option<&[u8]>, &ReadOptions) -> Result<Vec<GameReadResult>, ReadError>
    + Send
    + Sync;

/// What checks a file: [`crate::check`]. A shared value, so that a test can put another one in its place.
#[derive(Clone)]
pub struct Checker(pub Arc<CheckFile>);

impl Default for Checker {
    fn default() -> Self {
        Self(Arc::new(crate::check))
    }
}

struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let Some(game) = game_of(game).and_then(GameReadProfile::of) else { return Ok(()) };
        let guard = Arc::new(Guard {
            host: Arc::downgrade(host),
            project: project.id,
            shared: project.shared.clone(),
            game,
            doc: DocId(project.new_id()),
            state: Mutex::default(),
            is_telling: AtomicBool::new(false),
        });
        let hook = guard.clone();
        project.parts.get::<ProjectFiles>()?.before_write(move |files| hook.before_write(files));
        project.parts.insert(GuardPart(guard));
        Ok(())
    }
}

fn game_of(game: ProjectType) -> Option<Game> {
    Some(match game {
        ProjectType::DES => Game::Des,
        ProjectType::DS1 => Game::Ds1,
        ProjectType::DS1R => Game::Ds1r,
        ProjectType::DS2 => Game::Ds2,
        ProjectType::DS2S => Game::Ds2s,
        ProjectType::DS3 => Game::Ds3,
        ProjectType::BB => Game::Bb,
        ProjectType::SDT => Game::Sdt,
        ProjectType::ER => Game::Er,
        ProjectType::AC6 => Game::Ac6,
        ProjectType::NR => Game::Nr,
        ProjectType::DB_NT => Game::DbNt,
        ProjectType::DB => Game::Db,
        ProjectType::Undefined => return None,
    })
}

/// Missing in a project whose game has no reading rules.
struct GuardPart(Arc<Guard>);
impl Part for GuardPart {}

/// What a save writes at once: one file, or the header and the data of a split binder.
type Written = Vec<(VfsPath, Arc<[u8]>)>;

struct Finding {
    /// Its name inside the saved file. Empty for the saved file itself.
    file: String,
    issue: GameReadIssue,
    /// How often the rule was broken. At most [`GameReadReport::MAX_PER_RULE`] of them are findings.
    count: usize,
}

impl Finding {
    /// What makes two findings the same problem.
    fn problem(&self) -> Problem {
        (self.file.clone(), self.issue.rule, self.issue.message.clone())
    }

    fn is_note(&self) -> bool {
        self.issue.severity == GameReadSeverity::Notice
    }
}

type Problem = (String, &'static str, String);

/// The last check of one saved file, if it found something.
struct Save {
    path: VfsPath,
    /// The most severe first.
    findings: Vec<Finding>,
    /// What the save was about to write, if the check stopped it. Empty if the file was written.
    held: Written,
    /// The id of the first finding in the page's list. The others follow. `None` until the list was made.
    first_id: Option<u32>,
}

impl Save {
    fn is_held(&self) -> bool {
        !self.held.is_empty()
    }
}

#[derive(Default)]
struct State {
    /// Of the document, which is what the page is told of when this changes.
    version: u32,
    saves: HashMap<VfsPath, Save>,
    /// The files the user chose to save anyway, for as long as the project is loaded.
    allowed: HashSet<VfsPath>,
    /// The problems each file had at its last check, so that an automatic save that repeats them every few minutes opens
    /// nothing.
    seen: HashMap<VfsPath, HashSet<Problem>>,
    /// How many checks found something new that the user should see.
    attention: u32,
    /// How many of them the page has shown.
    noticed: u32,
}

impl State {
    /// Those that are held come first.
    fn sorted(&self) -> Vec<&Save> {
        let mut saves: Vec<_> = self.saves.values().collect();
        // As StringComparer.OrdinalIgnoreCase, which compares in upper case
        let name = |save: &Save| save.path.relative().to_uppercase().encode_utf16().collect::<Vec<_>>();
        saves.sort_by_cached_key(|save| (!save.is_held(), name(save)));
        saves
    }
}

/// Belongs to one open project. The files of the project have it too, and saves on other threads use those, so it must
/// not keep the project or its host.
struct Guard {
    host: Weak<Host>,
    project: ProjectId,
    shared: Shared,
    game: &'static GameReadProfile,
    doc: DocId,
    /// Locked for a moment only, and nothing else is locked or waited for meanwhile.
    state: Mutex<State>,
    /// A thread is on its way to tell the page.
    is_telling: AtomicBool,
}

impl Guard {
    /// Runs on the thread that saves, which has the files reserved. A command may hold the project's lock while it waits for
    /// one of them, so nothing here may take that lock.
    fn before_write(self: &Arc<Self>, files: &[(&VfsPath, &[u8])]) -> Result<()> {
        let Some(&(path, data)) = files.first() else { return Ok(()) };
        let settings = self.shared.get::<Settings>();
        // After a crash whatever there is is saved
        if !settings.project.Project_Check_Files_On_Save || is_recovering() {
            self.forget(path);
            return Ok(());
        }

        let localization = self.shared.get::<Localization>();
        let split_data = files.get(1).map(|(_, data)| *data);
        let mut findings = match self.check(path, data, split_data, &settings) {
            Ok(results) => results.into_iter().flat_map(findings_of).collect::<Vec<_>>(),
            Err(reason) => {
                // The check itself failed, which must never cost the user their save
                let message = localization.format("PROJECT_GameRead_Log_Check_Failed", &[&path.relative()]);
                tracing::warn!(priority = "low", details = reason, "{message}");
                self.forget(path);
                return Ok(());
            }
        };
        findings.sort_by_key(|finding| Reverse(finding.issue.severity));
        let Some(worst) = findings.first() else {
            self.state.lock().seen.remove(path);
            self.forget(path);
            return Ok(());
        };

        let error = localization.format("PROJECT_GameRead_Held", &[&path.relative(), &worst.issue.message]);
        let is_fatal = worst.issue.severity == GameReadSeverity::Fatal;
        let summary = Summary::new(path, &findings);
        let is_held = is_fatal && !self.state.lock().allowed.contains(path);
        let held = files.iter().filter(|_| is_held).map(|(path, data)| ((*path).clone(), Arc::from(*data))).collect();
        let is_new = {
            let mut state = self.state.lock();
            // Only what the file has now: a problem that was fixed and comes back is new again
            let seen = state.seen.insert(path.clone(), findings.iter().map(Finding::problem).collect());
            let is_known = |finding: &Finding| seen.as_ref().is_some_and(|seen| seen.contains(&finding.problem()));
            let is_new = is_held && !is_automatic_save()
                || findings.iter().any(|finding| !finding.is_note() && !is_known(finding));
            state.saves.insert(path.clone(), Save { path: path.clone(), findings, held, first_id: None });
            state.attention += u32::from(is_new);
            is_new
        };
        self.tell_page();
        let priority = match is_new {
            // The editor says of a held file that it wasn't saved, and one message box is enough. It says nothing in an
            // automatic save
            true if is_held && !is_automatic_save() => "normal",
            true => "high",
            false => "low",
        };
        summary.log(&localization, priority);
        match is_held {
            true => Err(AppError::new(ErrorCode::Held, error)),
            false => Ok(()),
        }
    }

    /// The error is the reason why the check doesn't work.
    fn check(
        &self,
        path: &VfsPath,
        data: &[u8],
        split_data: Option<&[u8]>,
        settings: &Settings,
    ) -> Result<Vec<GameReadResult>, String> {
        let fallback = settings.program.System_Apply_DCX_Heuristic.then(|| DcxType::fallback_for(self.game.id));
        let options = ReadOptions {
            ignore_asserts: settings.program.System_Ignore_Read_Asserts,
            dcx_fallback: fallback.flatten(),
        };
        let check = self.shared.get::<Checker>();
        match catch_unwind(AssertUnwindSafe(|| (check.0)(self.game, path.relative(), data, split_data, &options))) {
            Ok(result) => result.map_err(|error| error.to_string()),
            // The panic hook has written down what it was
            Err(_) => Err("a panic".to_owned()),
        }
    }

    /// The file is about to be written without findings, so what was found or held before is over.
    fn forget(self: &Arc<Self>, path: &VfsPath) {
        if self.state.lock().saves.remove(path).is_some() {
            self.tell_page();
        }
    }

    /// Sends the event from another thread, which can wait for the project's lock.
    fn tell_page(self: &Arc<Self>) {
        if self.is_telling.swap(true, SeqCst) {
            return;
        }
        let guard = self.clone();
        let started = thread::Builder::new().name("game file check".to_owned()).spawn(move || {
            let Some(host) = guard.host.upgrade() else { return };
            let told = host.read_project(guard.project, |project| {
                // First: a check that comes now needs an event of its own
                guard.is_telling.store(false, SeqCst);
                guard.changed(project);
                Ok(())
            });
            // The project was closed, or isn't open yet. Then nobody has asked for the findings, but someone may later
            if told.is_err() {
                guard.is_telling.store(false, SeqCst);
            }
        });
        if let Err(error) = started {
            self.is_telling.store(false, SeqCst);
            tracing::error!("The Game File Check window doesn't follow a save: {error}");
        }
    }

    fn changed(&self, project: &Project) {
        let version = {
            let mut state = self.state.lock();
            state.version = project.next_version();
            state.version
        };
        project.emit(Event::DocChanged(DocChanged {
            project: project.id,
            cause: Cause::Replace,
            version,
            docs: vec![self.doc],
            ids: ChangedIds::All,
        }));
    }

    /// Those of these files that are held are never held again. Gives what the saves were about to write.
    fn allow_held(&self, files: &HashSet<VfsPath>) -> Vec<Written> {
        let mut state = self.state.lock();
        let held = state.sorted().into_iter().filter(|save| save.is_held() && files.contains(&save.path));
        let (paths, held): (Vec<_>, Vec<_>) = held.map(|save| (save.path.clone(), save.held.clone())).unzip();
        state.allowed.extend(paths);
        held
    }

    /// The check lists a file as written just before it is. This one couldn't be, so the user decides again.
    fn hold_again(&self, files: &Written) {
        let Some((path, _)) = files.first() else { return };
        let mut state = self.state.lock();
        state.allowed.remove(path);
        // The window may be closed by now
        state.attention += 1;
        // The check may have found nothing this time, or not have run
        let nothing = || Save { path: path.clone(), findings: Vec::new(), held: Vec::new(), first_id: None };
        state.saves.entry(path.clone()).or_insert_with(nothing).held.clone_from(files);
    }

    /// What was being saved is still unsaved in its editor.
    fn drop_held(&self, files: &HashSet<VfsPath>) {
        self.state.lock().saves.retain(|path, save| !save.is_held() || !files.contains(path));
    }
}

fn findings_of(result: GameReadResult) -> impl Iterator<Item = Finding> {
    let GameReadReport { issues, counts, .. } = result.report;
    issues.into_iter().map(move |issue| {
        let count = counts.get(issue.rule).copied().unwrap_or(1);
        Finding { file: result.file.clone(), issue, count }
    })
}

/// The line in the log about one check.
struct Summary {
    path: String,
    fatal: usize,
    wrong: usize,
    notes: usize,
}

impl Summary {
    fn new(path: &VfsPath, findings: &[Finding]) -> Self {
        let count = |severity| findings.iter().filter(|finding| finding.issue.severity == severity).count();
        Self {
            path: path.relative().to_owned(),
            fatal: count(GameReadSeverity::Fatal),
            wrong: count(GameReadSeverity::Wrong),
            notes: count(GameReadSeverity::Notice),
        }
    }

    fn log(&self, localization: &Localization, priority: &str) {
        let Self { path, fatal, wrong, notes } = self;
        let message = localization.format("PROJECT_GameRead_Log_Found", &[path, fatal, wrong, notes]);
        if fatal + wrong > 0 {
            tracing::warn!(priority, "{message}");
        } else {
            tracing::info!("{message}");
        }
    }
}
