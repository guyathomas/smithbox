use std::any::{Any, TypeId};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ts_rs::{Config, TS};

use crate::bindings::Declaration;
use crate::editor::{Editor, EDITOR_IDS};
use crate::host::{App, Host, Project, ProjectId};
use crate::list::ListSource;
use crate::props::{Decorator, PropertyProvider};
use crate::shared::{Registered, Services};
use crate::task::TaskContext;
use crate::{AppError, Result};

type QueuedCancel<A> = Arc<dyn Fn(TaskContext, A) -> Result<()> + Send + Sync>;

/// A command call as the page, a test or MCP sends it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Call {
    pub name: String,
    #[serde(default)]
    pub project: Option<ProjectId>,
    #[serde(default)]
    pub args: serde_json::Value,
}

/// What a command answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Json(String),
    Bytes(Vec<u8>),
}

impl Answer {
    pub fn into_json(self) -> Result<String> {
        match self {
            Self::Json(text) => Ok(text),
            Self::Bytes(_) => Err(AppError::invalid("This command answers with bytes: call it with `bytes`")),
        }
    }

    pub fn into_bytes(self) -> Result<Vec<u8>> {
        match self {
            Self::Bytes(bytes) => Ok(bytes),
            Self::Json(_) => Err(AppError::invalid("This command doesn't answer with bytes: call it with `call`")),
        }
    }
}

/// The result of a query or task that answers with raw bytes: textures, audio, large arrays. The page fetches it with
/// `bytes`, not with `call`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bytes(pub Vec<u8>);

impl Serialize for Bytes {
    fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("Bytes can't be part of another result"))
    }
}

impl TS for Bytes {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &Config) -> String {
        "ArrayBuffer".to_owned()
    }

    fn inline(cfg: &Config) -> String {
        Self::name(cfg)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
    Query,
    Edit,
    Task,
    AppQuery,
    AppEdit,
    AppTask,
}

impl CommandKind {
    /// Whether the call must name a project.
    pub fn of_project(self) -> bool {
        matches!(self, Self::Query | Self::Edit | Self::Task)
    }
}

type Handler = Box<dyn Fn(&Arc<Host>, Option<ProjectId>, serde_json::Value) -> Result<Answer> + Send + Sync>;

struct Command {
    name: &'static str,
    kind: CommandKind,
    run: Handler,
}

/// Every command of the program, with what the editors offer to the shell, the property grid and each other.
#[derive(Default)]
pub struct Registry {
    commands: BTreeMap<&'static str, Command>,
    declarations: BTreeMap<&'static str, Vec<Declaration>>,
    module: &'static str,
    registered: Registered,
    services: Services,
}

impl Registry {
    /// Registers a module of a crate, named after both: `r.module("ed-param/edit_core", edit_core::register)`.
    /// Its TypeScript goes to `ui/src/bindings/ed-param/edit_core.ts`.
    pub fn module(&mut self, name: &'static str, register: impl FnOnce(&mut Self)) {
        let parts: Vec<_> = name.split('/').collect();
        assert!(parts.len() == 2 && parts.iter().all(|p| !p.is_empty()), "\"{name}\" isn't <crate>/<module>");
        assert!(self.declarations.insert(name, Vec::new()).is_none(), "the module {name} is registered twice");
        let outer = std::mem::replace(&mut self.module, name);
        register(self);
        self.module = outer;
    }

    /// Reads the project. Runs beside other queries.
    pub fn query<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(&Project, A) -> Result<R> + Send + Sync + 'static,
    ) {
        self.add::<A, R>(name, CommandKind::Query, move |host, project, args| {
            let args = parse(args)?;
            answer(host.read_project(needed(project)?, |project| run(project, args))?)
        });
    }

    /// Changes the project, alone with it. No file access or other slow work here: that is for a task.
    pub fn edit<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(&mut Project, A) -> Result<R> + Send + Sync + 'static,
    ) {
        self.add::<A, R>(name, CommandKind::Edit, move |host, project, args| {
            let args = parse(args)?;
            answer(host.edit_project(needed(project)?, |project| run(project, args))?)
        });
    }

    /// Anything that can take more than 100 ms. It holds no lock but what it takes through the [`TaskContext`].
    pub fn task<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(TaskContext, A) -> Result<R> + Send + Sync + 'static,
    ) {
        self.project_task(name, run, None);
    }

    /// Like [`Self::task`], with cleanup for work cancelled before it starts.
    /// On the worker, exactly one of `run` and `cancelled` receives the arguments.
    /// The latter runs before the task reports completion, with a cancelled
    /// context. Use [`TaskContext::uncancellable`] to release reservations.
    pub fn task_with_queued_cancel<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(TaskContext, A) -> Result<R> + Send + Sync + 'static,
        cancelled: impl Fn(TaskContext, A) -> Result<()> + Send + Sync + 'static,
    ) {
        self.project_task(name, run, Some(Arc::new(cancelled)));
    }

    fn project_task<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(TaskContext, A) -> Result<R> + Send + Sync + 'static,
        cancelled: Option<QueuedCancel<A>>,
    ) {
        let run = Arc::new(run);
        self.add::<A, R>(name, CommandKind::Task, move |host, project, args| {
            let project = needed(project)?;
            if !host.is_open(project) {
                return Err(AppError::not_found("The project is closed"));
            }
            start(host, name, Some(project), args, &run, cancelled.clone())
        });
    }

    pub fn app_query<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(&App, A) -> Result<R> + Send + Sync + 'static,
    ) {
        self.add::<A, R>(name, CommandKind::AppQuery, move |host, _, args| {
            let args = parse(args)?;
            answer(host.read_app(|app| run(app, args))?)
        });
    }

    pub fn app_edit<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(&mut App, A) -> Result<R> + Send + Sync + 'static,
    ) {
        self.add::<A, R>(name, CommandKind::AppEdit, move |host, _, args| {
            let args = parse(args)?;
            answer(host.edit_app(|app| run(app, args))?)
        });
    }

    /// A task that needs no project, or opens one.
    pub fn app_task<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        run: impl Fn(TaskContext, A) -> Result<R> + Send + Sync + 'static,
    ) {
        let run = Arc::new(run);
        self.add::<A, R>(name, CommandKind::AppTask, move |host, _, args| start(host, name, None, args, &run, None));
    }

    pub fn editor(&mut self, editor: Arc<dyn Editor>) {
        let id = editor.id();
        assert!(EDITOR_IDS.contains(&id), "\"{id}\" isn't one of EDITOR_IDS");
        assert!(self.registered.editors.iter().all(|e| e.id() != id), "the editor {id} is registered twice");
        self.registered.editors.push(editor);
    }

    /// Who gives the properties of the targets with this `source`.
    pub fn provider(&mut self, source: &'static str, provider: Arc<dyn PropertyProvider>) {
        let old = self.registered.providers.insert(source, provider);
        assert!(old.is_none(), "the property provider {source} is registered twice");
    }

    /// Adds to what the provider gives. Decorators run in the order they were registered.
    pub fn decorator(&mut self, source: &'static str, decorator: Arc<dyn Decorator>) {
        self.registered.decorators.entry(source).or_default().push(decorator);
    }

    /// Who fills the lists that are opened with this `source`.
    pub fn list(&mut self, source: &'static str, list: Arc<dyn ListSource>) {
        let old = self.registered.lists.insert(source, list);
        assert!(old.is_none(), "the list {source} is registered twice");
    }

    /// Offers a service to crates below this one: `r.service::<dyn UsedBy>(Arc::new(ParamUses))`.
    pub fn service<S: ?Sized + Any + Send + Sync>(&mut self, service: Arc<S>) {
        self.services.add(service);
    }

    pub fn commands(&self) -> impl Iterator<Item = (&'static str, CommandKind)> + '_ {
        self.commands.values().map(|c| (c.name, c.kind))
    }

    pub(crate) fn call(&self, host: &Arc<Host>, call: Call) -> Result<Answer> {
        let command = self.commands.get(call.name.as_str());
        let command = command.ok_or_else(|| AppError::not_found(format!("There is no command \"{}\"", call.name)))?;
        let _inside = InCommand::enter(command.name);
        catch(|| (command.run)(host, call.project, call.args))
    }

    pub(crate) fn declarations(&self, module: &str) -> Option<&[Declaration]> {
        self.declarations.get(module).map(Vec::as_slice)
    }

    pub(crate) fn take_registered(&mut self) -> (Registered, Services) {
        (std::mem::take(&mut self.registered), std::mem::take(&mut self.services))
    }

    fn add<A: Args, R: Output>(
        &mut self,
        name: &'static str,
        kind: CommandKind,
        run: impl Fn(&Arc<Host>, Option<ProjectId>, serde_json::Value) -> Result<Answer> + Send + Sync + 'static,
    ) {
        assert!(is_command_name(name), "\"{name}\" isn't <editor>/<verb> in lowercase");
        let module = self.declarations.get_mut(self.module).unwrap_or_else(|| panic!("{name} belongs to no module"));
        module.push(Declaration::new::<A, R>(name, kind));
        let old = self.commands.insert(name, Command { name, kind, run: Box::new(run) });
        assert!(old.is_none(), "the command {name} is registered twice");
    }
}

/// The arguments of a command: a struct, a plain value, or `()` for none.
pub trait Args: DeserializeOwned + TS + Send + 'static {}
impl<T: DeserializeOwned + TS + Send + 'static> Args for T {}

/// The result of a command.
pub trait Output: Serialize + TS + Send + 'static {}
impl<T: Serialize + TS + Send + 'static> Output for T {}

fn is_command_name(name: &str) -> bool {
    let parts: Vec<_> = name.split('/').collect();
    let valid = |part: &&str| {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    parts.len() >= 2 && parts.iter().all(valid)
}

fn needed(project: Option<ProjectId>) -> Result<ProjectId> {
    project.ok_or_else(|| AppError::invalid("This command needs a project"))
}

fn parse<A: Args>(args: serde_json::Value) -> Result<A> {
    serde_json::from_value(args)
        .map_err(|error| AppError::invalid("The arguments of the command are wrong").with_details(error.to_string()))
}

pub(crate) fn answer<R: Output>(result: R) -> Result<Answer> {
    if TypeId::of::<R>() == TypeId::of::<Bytes>() {
        let bytes: Box<dyn Any> = Box::new(result);
        return Ok(Answer::Bytes(bytes.downcast::<Bytes>().map(|b| b.0).unwrap_or_default()));
    }
    serde_json::to_string(&result).map(Answer::Json).map_err(|error| AppError::internal(error.to_string()))
}

fn start<A: Args, R: Output>(
    host: &Arc<Host>,
    name: &'static str,
    project: Option<ProjectId>,
    args: serde_json::Value,
    run: &Arc<impl Fn(TaskContext, A) -> Result<R> + Send + Sync + 'static>,
    cancelled: Option<QueuedCancel<A>>,
) -> Result<Answer> {
    let args = parse(args)?;
    let run = run.clone();
    answer(TaskContext::start(host, name, project, move |cx, ready| {
        let _inside = InCommand::enter(name);
        catch(|| match ready {
            Ok(()) => answer(run(cx, args)?),
            Err(error) => {
                if let Some(cancelled) = cancelled {
                    cancelled(cx, args)?;
                }
                Err(error)
            }
        })
    }))
}

/// Runs something and turns a panic into an error.
pub(crate) fn catch<R>(run: impl FnOnce() -> Result<R>) -> Result<R> {
    std::panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| Err(panicked(panic)))
}

pub(crate) fn panicked(panic: Box<dyn Any + Send>) -> AppError {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("no message");
    AppError::internal("Something went wrong inside Smithbox").with_details(format!("panic: {text}"))
}

thread_local! {
    static COMMAND: Cell<Option<&'static str>> = const { Cell::new(None) };
}

struct InCommand(Option<&'static str>);

impl InCommand {
    fn enter(name: &'static str) -> Self {
        Self(COMMAND.replace(Some(name)))
    }
}

impl Drop for InCommand {
    fn drop(&mut self) {
        COMMAND.set(self.0);
    }
}

pub(crate) fn current_command() -> Option<&'static str> {
    COMMAND.get()
}

/// Whether this thread runs a command, so that a panic will be caught and only fail that. The panic hook saves unsaved
/// files for any other panic.
pub fn in_command() -> bool {
    COMMAND.get().is_some()
}
