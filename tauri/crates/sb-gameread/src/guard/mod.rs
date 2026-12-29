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
use sb_containers::ReadOptions;
use sb_contract::event::{Cause, DocChanged};
use sb_contract::services::ProjectExtension;
use sb_contract::{
    AppError, ChangedIds, DocId, ErrorCode, Event, Host, Part, Project, ProjectId, Registry, Result, Shared,
};
use sb_edit::{is_automatic_save, is_recovering};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath, WriteCheck, WriteReview};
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
        let Some(game) = containers_game(game).ok().and_then(GameReadProfile::of) else { return Ok(()) };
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
        project
            .parts
            .get::<ProjectFiles>()?
            .before_checked_write(move |files, review| hook.before_write(files, review));
        project.parts.insert(GuardPart(guard));
        Ok(())
    }
}

/// Missing in a project whose game has no reading rules.
struct GuardPart(Arc<Guard>);
impl Part for GuardPart {}

/// A whole independent save, or just the checked input for an operation that must
/// be repeated in its editor. The latter may have rolled back unsaved changes.
struct Held {
    files: Vec<(VfsPath, Arc<[u8]>)>,
    review: Option<WriteReview>,
    create: bool,
    problems: Vec<Problem>,
}

impl Held {
    fn checked<'a>(files: &'a [(&'a VfsPath, &'a [u8])], independent: bool) -> &'a [(&'a VfsPath, &'a [u8])] {
        // A new tool run can have different reports or timestamped metadata.
        // Only a split binder uses a second member as input to the checker.
        let split = files.get(1).is_some_and(|(path, _)| path.key().ends_with("bdt"));
        if independent {
            files
        } else {
            &files[..files.len().min(1 + usize::from(split))]
        }
    }

    fn matches(&self, files: &[(&VfsPath, &[u8])], independent: bool, create: bool, findings: &[Finding]) -> bool {
        self.create == create
            && self.review.is_some() == independent
            && self.problems.iter().cloned().eq(findings.iter().map(Finding::problem))
            && self
                .files
                .iter()
                .map(|(path, data)| (path, data.as_ref()))
                .eq(Self::checked(files, independent).iter().copied())
    }
}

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
    /// What the save was about to write, if the check stopped it.
    held: Option<Arc<Held>>,
    /// The id of the first finding in the page's list. The others follow. `None` until the list was made.
    first_id: Option<u32>,
}

impl Save {
    fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

#[derive(Default)]
struct State {
    /// Of the document, which is what the page is told of when this changes.
    version: u32,
    saves: HashMap<VfsPath, Save>,
    /// Changes synchronously when the held set changes, even before the document event.
    revision: u32,
    /// A single approved recheck of the same input. Conditional writes stay in
    /// their originating tool, which alone can repeat the entire operation.
    retry: HashMap<VfsPath, Arc<Held>>,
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
    fn check_revision(&self, revision: Option<u32>) -> Result<()> {
        if revision.is_some_and(|revision| self.revision != revision) {
            return Err(review_again());
        }
        Ok(())
    }

    fn advance(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Those that are held come first.
    fn sorted(&self) -> Vec<&Save> {
        let mut saves: Vec<_> = self.saves.values().collect();
        // As StringComparer.OrdinalIgnoreCase, which compares in upper case
        let name = |save: &Save| save.path.relative().to_uppercase().encode_utf16().collect::<Vec<_>>();
        saves.sort_by_cached_key(|save| (!save.is_held(), name(save)));
        saves
    }
}

fn review_again() -> AppError {
    AppError::conflict("The held files changed. Review the current Game File Check results and try again.")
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
    fn before_write(self: &Arc<Self>, files: &[(&VfsPath, &[u8])], check: WriteCheck<'_>) -> Result<()> {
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
        let (review, creation) = match check {
            WriteCheck::Save(review) => (Some(review), None),
            WriteCheck::Edit => (None, None),
            WriteCheck::Create(check) => (None, Some(check)),
        };
        let independent = review.is_some();
        let create = creation.is_some();
        let (retry, allowed) = {
            let mut state = self.state.lock();
            (state.retry.remove(path), independent && state.allowed.contains(path))
        };
        let approved = retry.as_ref().is_some_and(|held| held.matches(files, independent, create, &findings));
        if let (true, Some(check), Some(retry)) = (approved, creation, retry) {
            // The next member may also be held. Keep this approval until all
            // companions commit, or the next attempt would start over at file one.
            let guard = self.clone();
            let path = path.clone();
            self.state.lock().retry.insert(path.clone(), retry.clone());
            check.after_commit(move || {
                let mut state = guard.state.lock();
                if state.retry.get(&path).is_some_and(|current| Arc::ptr_eq(current, &retry)) {
                    state.retry.remove(&path);
                    state.saves.insert(path.clone(), Save { path, findings, held: None, first_id: None });
                    drop(state);
                    guard.tell_page();
                }
            });
            return Ok(());
        }
        let is_held = is_fatal && !allowed && !approved;
        let held = is_held.then(|| {
            Arc::new(Held {
                files: Held::checked(files, independent)
                    .iter()
                    .map(|(path, data)| ((*path).clone(), Arc::from(*data)))
                    .collect(),
                review: review.cloned(),
                create,
                problems: findings.iter().map(Finding::problem).collect(),
            })
        });
        let is_new = {
            let mut state = self.state.lock();
            // Only what the file has now: a problem that was fixed and comes back is new again
            let seen = state.seen.insert(path.clone(), findings.iter().map(Finding::problem).collect());
            let is_known = |finding: &Finding| seen.as_ref().is_some_and(|seen| seen.contains(&finding.problem()));
            let is_new = is_held && !is_automatic_save()
                || findings.iter().any(|finding| !finding.is_note() && !is_known(finding));
            let old = state.saves.insert(path.clone(), Save { path: path.clone(), findings, held, first_id: None });
            if is_held || old.is_some_and(|save| save.is_held()) {
                state.advance();
            }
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
        let options = read_options(self.game.id, settings);
        let check = self.shared.get::<Checker>();
        match catch_unwind(AssertUnwindSafe(|| (check.0)(self.game, path.relative(), data, split_data, &options))) {
            Ok(result) => result.map_err(|error| error.to_string()),
            // The panic hook has written down what it was
            Err(_) => Err("a panic".to_owned()),
        }
    }

    /// The file is about to be written without findings, so what was found or held before is over.
    fn forget(self: &Arc<Self>, path: &VfsPath) {
        let mut state = self.state.lock();
        let retry = state.retry.remove(path);
        let old = state.saves.remove(path);
        if old.as_ref().is_some_and(Save::is_held) {
            state.advance();
        }
        drop(state);
        if old.is_some() || retry.is_some() {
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

    /// Capture what the page approved before waiting for the save turn.
    fn selected(&self, files: &HashSet<VfsPath>, revision: Option<u32>) -> Result<Vec<(VfsPath, Arc<Held>)>> {
        let state = self.state.lock();
        state.check_revision(revision)?;
        Ok(state
            .sorted()
            .into_iter()
            .filter(|save| files.contains(&save.path))
            .filter_map(|save| Some((save.path.clone(), save.held.clone()?)))
            .collect())
    }

    /// Runs under the write reservation. A competing save or rejection while
    /// waiting must never approve a replacement at the same path.
    fn approve(&self, path: &VfsPath, held: &Arc<Held>) -> bool {
        let mut state = self.state.lock();
        if !state.saves.get(path).and_then(|save| save.held.as_ref()).is_some_and(|now| Arc::ptr_eq(now, held)) {
            return false;
        }
        if held.review.is_some() {
            if let Some(save) = state.saves.get_mut(path) {
                save.held = None;
            }
        } else {
            state.saves.remove(path);
        }
        state.retry.insert(path.clone(), held.clone());
        state.advance();
        true
    }

    /// The check lists a file as written just before it is. This one couldn't be, so the user decides again.
    fn hold_again(&self, path: &VfsPath, held: &Arc<Held>) {
        let mut state = self.state.lock();
        state.retry.remove(path);
        if state.saves.get(path).is_some_and(Save::is_held) {
            return;
        }
        // The window may be closed by now
        state.attention += 1;
        // The check may have found nothing this time, or not have run
        let nothing = || Save { path: path.clone(), findings: Vec::new(), held: None, first_id: None };
        state.saves.entry(path.clone()).or_insert_with(nothing).held = Some(held.clone());
        state.advance();
    }

    /// What was being saved is still unsaved in its editor.
    fn drop_held(&self, files: &HashSet<VfsPath>, revision: Option<u32>) -> Result<()> {
        let mut state = self.state.lock();
        state.check_revision(revision)?;
        let before = state.saves.len();
        state.saves.retain(|path, save| !save.is_held() || !files.contains(path));
        if before != state.saves.len() {
            state.advance();
        }
        Ok(())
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
