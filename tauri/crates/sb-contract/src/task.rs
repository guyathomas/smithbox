use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use ts_rs::TS;

use crate::event::Event;
use crate::host::{App, Host, Project, ProjectId};
use crate::registry::{Answer, Bytes, Registry};
use crate::shared::Shared;
use crate::{AppError, ErrorCode, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct TaskId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TaskState {
    /// Until one of the tasks before it is done.
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaskInfo {
    pub id: TaskId,
    pub project: Option<ProjectId>,
    pub command: String,
    /// For the user. Empty for a task that isn't worth showing.
    pub title: String,
    /// From 0 to 1, or null when it isn't known.
    pub progress: Option<f32>,
    pub message: String,
    pub state: TaskState,
}

/// The answer of `task/result`.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind")]
pub enum TaskResult {
    /// Not finished: ask again after the `task` event that says so.
    Pending,
    Done {
        #[ts(type = "unknown")]
        result: Box<RawValue>,
    },
    /// Done, and `task/bytes` gives the result.
    Bytes,
    Failed {
        error: AppError,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub struct TaskArgs {
    pub task: TaskId,
}

/// Progress events of a task are at least this far apart.
const EVENT_INTERVAL: Duration = Duration::from_millis(50);

/// So many finished tasks whose result nobody fetched are kept.
const KEPT_RESULTS: usize = 100;

/// The running and finished tasks, in [`Shared::tasks`].
#[derive(Default)]
pub struct Tasks {
    next: AtomicU32,
    entries: Mutex<BTreeMap<TaskId, Arc<Entry>>>,
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    workers: usize,
    waiting: VecDeque<Box<dyn FnOnce() + Send>>,
}

struct Entry {
    info: Mutex<TaskInfo>,
    sent: Mutex<Option<Instant>>,
    cancelled: AtomicBool,
    cancel_if: Option<Box<dyn Fn() -> bool + Send + Sync>>,
    result: Mutex<Option<Result<Answer>>>,
    finished: Condvar,
}

impl Entry {
    fn new(id: TaskId, project: Option<ProjectId>, command: &str) -> Self {
        Self {
            info: Mutex::new(TaskInfo {
                id,
                project,
                command: command.to_owned(),
                title: String::new(),
                progress: None,
                message: String::new(),
                state: TaskState::Waiting,
            }),
            sent: Mutex::default(),
            cancelled: AtomicBool::new(false),
            cancel_if: None,
            result: Mutex::default(),
            finished: Condvar::new(),
        }
    }
}

impl Tasks {
    /// Includes queued tasks and tasks whose results have already been collected.
    pub fn last_issued(&self) -> TaskId {
        TaskId(self.next.load(Relaxed))
    }

    /// Those running or waiting, and those whose result hasn't been fetched.
    pub fn list(&self) -> Vec<TaskInfo> {
        self.entries.lock().values().map(|entry| entry.info.lock().clone()).collect()
    }

    /// The task stops at its next step.
    pub fn cancel(&self, id: TaskId) -> Result<()> {
        self.entry(id)?.cancelled.store(true, Relaxed);
        Ok(())
    }

    pub(crate) fn cancel_project(&self, project: ProjectId) {
        for entry in self.entries.lock().values().filter(|e| e.info.lock().project == Some(project)) {
            entry.cancelled.store(true, Relaxed);
        }
    }

    /// The result once there is one. It can be fetched only once.
    pub fn take_result(&self, id: TaskId) -> Result<Option<Result<Answer>>> {
        self.take_unless(id, |_| false)
    }

    /// Leaves a result that `stays` is true for, and gives `None` then too. One step, because a task may finish at any time.
    fn take_unless(&self, id: TaskId, stays: impl FnOnce(&Result<Answer>) -> bool) -> Result<Option<Result<Answer>>> {
        let entry = self.entry(id)?;
        let mut result = entry.result.lock();
        if result.as_ref().is_none_or(stays) {
            return Ok(None);
        }
        self.entries.lock().remove(&id);
        Ok(result.take())
    }

    /// Waits for a task and takes its result. For tests and servers, never inside a command.
    pub fn wait(&self, id: TaskId) -> Result<Answer> {
        let entry = self.entry(id)?;
        let mut result = entry.result.lock();
        entry.finished.wait_while(&mut result, |result| result.is_none());
        self.entries.lock().remove(&id);
        result.take().unwrap_or_else(|| Err(no_task()))
    }

    fn entry(&self, id: TaskId) -> Result<Arc<Entry>> {
        self.entries.lock().get(&id).cloned().ok_or_else(no_task)
    }

    fn add(&self, project: Option<ProjectId>, command: &str) -> (TaskId, Arc<Entry>) {
        let id = TaskId(self.next.fetch_add(1, Relaxed) + 1);
        let entry = Arc::new(Entry::new(id, project, command));
        let mut entries = self.entries.lock();
        entries.insert(id, entry.clone());
        let finished: Vec<_> =
            entries.iter().filter(|(_, e)| e.info.lock().state.is_finished()).map(|(id, _)| *id).collect();
        for old in finished.iter().take(finished.len().saturating_sub(KEPT_RESULTS)) {
            entries.remove(old);
        }
        (id, entry)
    }

    /// Runs as many at once as there are cores; the others wait their turn.
    fn run(self: &Arc<Self>, job: Box<dyn FnOnce() + Send>) {
        let limit = std::thread::available_parallelism().map_or(2, |n| n.get().max(2));
        let mut queue = self.queue.lock();
        queue.waiting.push_back(job);
        if queue.workers < limit {
            queue.workers += 1;
            let tasks = self.clone();
            std::thread::spawn(move || {
                while let Some(job) = tasks.next_job() {
                    job();
                }
            });
        }
    }

    fn next_job(&self) -> Option<Box<dyn FnOnce() + Send>> {
        let mut queue = self.queue.lock();
        let job = queue.waiting.pop_front();
        if job.is_none() {
            queue.workers -= 1;
        }
        job
    }
}

fn no_task() -> AppError {
    AppError::not_found("There is no such task")
}

/// What a task has to work with. It holds no lock; `read` and `edit` take one for as long as the closure runs, so keep
/// slow work outside of them. Clones belong to the same task and may go to other threads.
#[derive(Clone)]
pub struct TaskContext {
    host: Arc<Host>,
    project: Option<ProjectId>,
    entry: Arc<Entry>,
    span: (f32, f32),
    uncancellable: bool,
}

impl TaskContext {
    pub(crate) fn start(
        host: &Arc<Host>,
        command: &'static str,
        project: Option<ProjectId>,
        dispatch: impl FnOnce(Self, Result<()>) -> Result<Answer> + Send + 'static,
    ) -> TaskId {
        let tasks = host.shared.tasks();
        let (id, entry) = tasks.add(project, command);
        let cx = Self { host: host.clone(), project, entry, span: (0.0, 1.0), uncancellable: false };
        tasks.run(Box::new(move || {
            cx.set(true, |info| info.state = TaskState::Running);
            // Pick exactly one branch on this worker. Once the command has
            // started it owns its cancellation and cleanup, as before.
            let result = dispatch(cx.clone(), cx.check());
            cx.finish(result);
        }));
        id
    }

    /// A context that belongs to no started task, for work on a thread of its own (autosave) and for tests.
    pub fn detached(host: &Arc<Host>, project: Option<ProjectId>) -> Self {
        let entry = Arc::new(Entry::new(TaskId(0), project, ""));
        Self { host: host.clone(), project, entry, span: (0.0, 1.0), uncancellable: false }
    }

    /// For requests owned by another service. Its cancellation check also runs
    /// in nested loads and workers, so it must never acquire a project lock.
    pub fn detached_with_cancel(
        host: &Arc<Host>,
        project: Option<ProjectId>,
        cancel_if: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        let mut entry = Entry::new(TaskId(0), project, "");
        entry.cancel_if = Some(Box::new(cancel_if));
        Self { host: host.clone(), project, entry: Arc::new(entry), span: (0.0, 1.0), uncancellable: false }
    }

    /// The ID shown in progress events, or zero for a detached context.
    pub fn id(&self) -> TaskId {
        self.entry.info.lock().id
    }

    pub fn host(&self) -> &Arc<Host> {
        &self.host
    }

    pub fn shared(&self) -> &Shared {
        &self.host.shared
    }

    /// `Invalid` in an app task, unless it comes from [`for_project`](Self::for_project).
    pub fn project(&self) -> Result<ProjectId> {
        self.project.ok_or_else(|| AppError::invalid("This task has no project"))
    }

    /// Reads the project under its shared lock.
    pub fn read<R>(&self, read: impl FnOnce(&Project) -> Result<R>) -> Result<R> {
        self.check()?;
        self.host.read_project(self.project()?, read).map_err(|error| self.explain(error))
    }

    /// Changes the project under its exclusive lock.
    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.check()?;
        self.host.edit_project(self.project()?, edit).map_err(|error| self.explain(error))
    }

    pub fn app<R>(&self, read: impl FnOnce(&App) -> Result<R>) -> Result<R> {
        self.check()?;
        self.host.read_app(read)
    }

    pub fn edit_app<R>(&self, edit: impl FnOnce(&mut App) -> Result<R>) -> Result<R> {
        self.check()?;
        self.host.edit_app(edit)
    }

    /// `Err(Cancelled)` once the user cancelled the task or closed the project it works on. Every other method checks this
    /// too.
    pub fn check(&self) -> Result<()> {
        // Also asked of the host: a task can start while its project closes, and one that opened a project isn't in its list
        let is_over = || {
            self.entry.cancelled.load(Relaxed)
                || self.is_project_closed()
                || self.entry.cancel_if.as_ref().is_some_and(|cancel_if| cancel_if())
        };
        match !self.uncancellable && is_over() {
            true => Err(AppError::cancelled()),
            false => Ok(()),
        }
    }

    pub fn progress(&self, done: usize, all: usize) -> Result<()> {
        let (from, to) = self.span;
        let part = if all == 0 { 1.0 } else { (done as f32 / all as f32).min(1.0) };
        self.set(false, |info| info.progress = Some(from + (to - from) * part));
        self.check()
    }

    /// What the task is, for the user. Without one the shell doesn't show the task.
    pub fn title(&self, title: impl Into<String>) {
        self.set(true, |info| info.title = title.into());
    }

    /// What it is doing right now.
    pub fn message(&self, message: impl Into<String>) {
        self.set(false, |info| info.message = message.into());
    }

    /// The same task, whose progress from 0 to 1 is this part of the whole: `cx.part(0.4, 0.8)`.
    #[must_use]
    pub fn part(&self, from: f32, to: f32) -> Self {
        let (start, end) = self.span;
        let at = |part: f32| start + (end - start) * part;
        Self { span: (at(from), at(to)), ..self.clone() }
    }

    /// The same task, working on a project that it opened.
    #[must_use]
    pub fn for_project(&self, project: ProjectId) -> Self {
        Self { project: Some(project), ..self.clone() }
    }

    /// The same task for steps that must not be left half done, such as noting that a file was written.
    #[must_use]
    pub fn uncancellable(&self) -> Self {
        Self { uncancellable: true, ..self.clone() }
    }

    pub fn emit(&self, event: Event) {
        self.host.emit(event);
    }

    fn is_project_closed(&self) -> bool {
        self.project.is_some_and(|project| !self.host.is_open(project))
    }

    /// A task whose project was closed was cancelled by that.
    fn explain(&self, error: AppError) -> AppError {
        if self.is_project_closed() {
            AppError::cancelled()
        } else {
            error
        }
    }

    fn set(&self, always: bool, change: impl FnOnce(&mut TaskInfo)) {
        let mut info = self.entry.info.lock();
        change(&mut info);
        let mut sent = self.entry.sent.lock();
        if info.id.0 != 0 && (always || sent.is_none_or(|at| at.elapsed() >= EVENT_INTERVAL)) {
            *sent = Some(Instant::now());
            // Before the unlock, or another thread's newer state could get there first
            self.host.post(vec![Event::Task(info.clone())]);
            drop((sent, info));
            self.host.deliver();
        }
    }

    fn finish(&self, result: Result<Answer>) {
        let state = match &result {
            Ok(_) => TaskState::Done,
            Err(error) if error.code == ErrorCode::Cancelled => TaskState::Cancelled,
            Err(_) => TaskState::Failed,
        };
        *self.entry.result.lock() = Some(result);
        self.set(true, |info| info.state = state);
        self.entry.finished.notify_all();
    }
}

pub fn register(r: &mut Registry) {
    r.app_query("task/list", |app, (): ()| Ok(app.shared.tasks().list()));
    r.app_query("task/cancel", |app, args: TaskArgs| app.shared.tasks().cancel(args.task));
    r.app_query("task/result", result);
    r.app_query("task/bytes", bytes);
}

fn result(app: &App, args: TaskArgs) -> Result<TaskResult> {
    let mut bytes = false;
    let taken = app.shared.tasks().take_unless(args.task, |result| {
        bytes = matches!(result, Ok(Answer::Bytes(_)));
        bytes
    })?;
    Ok(match taken {
        Some(Ok(Answer::Json(json))) => TaskResult::Done { result: RawValue::from_string(json)? },
        Some(Err(error)) => TaskResult::Failed { error },
        Some(Ok(Answer::Bytes(_))) => TaskResult::Bytes,
        None if bytes => TaskResult::Bytes,
        None => TaskResult::Pending,
    })
}

fn bytes(app: &App, args: TaskArgs) -> Result<Bytes> {
    match app.shared.tasks().take_result(args.task)? {
        Some(Ok(Answer::Bytes(bytes))) => Ok(Bytes(bytes)),
        Some(Ok(Answer::Json(_))) => Err(AppError::invalid("The result of this task isn't bytes")),
        Some(Err(error)) => Err(error),
        None => Err(AppError::refused("The task isn't finished")),
    }
}
