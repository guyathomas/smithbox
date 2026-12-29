//! A tool: what clients read about it, and the function that runs it.

use std::fmt;
use std::sync::Arc;

use sb_contract::{AppError, Host, Project, ProjectId};
use serde_json::{json, Map, Value};

use super::access;
use super::catalog::Catalog;
use super::turn::Turn;

/// Names, texts and defaults are what clients and their prompts rely on, so they are those of the C# program.
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub hints: Hints,
    inputs: Vec<Input>,
    run: Run,
}

type Run = Box<dyn Fn(&ToolCall) -> ToolResult<Reply> + Send + Sync>;

/// What a client may tell the user about a tool before it runs. `None` is left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hints {
    pub read_only: Option<bool>,
    pub destructive: Option<bool>,
    pub idempotent: Option<bool>,
}

impl Hints {
    pub const READ: Self = Self { read_only: Some(true), destructive: None, idempotent: Some(true) };
    /// It can take away what was there.
    pub const DESTRUCTIVE: Self = Self { read_only: None, destructive: Some(true), idempotent: None };
    /// It only adds.
    pub const ADDITIVE: Self = Self { destructive: Some(false), ..Self::DESTRUCTIVE };
}

/// The type of an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Of 32 bits, as an ID.
    Integer,
    /// Of 64 bits.
    Long,
    Number,
    Flag,
    Texts,
    Integers,
    Numbers,
    /// An object whose values are texts.
    TextMap,
}

struct Input {
    name: &'static str,
    kind: Kind,
    description: &'static str,
    /// `None` when the argument has to be given.
    default: Option<Value>,
}

impl Tool {
    /// A tool that only reads.
    pub fn reads(name: &'static str, title: &'static str, description: &'static str) -> Self {
        Self::new(name, title, description, Hints::READ)
    }

    /// A tool that changes something.
    pub fn new(name: &'static str, title: &'static str, description: &'static str, hints: Hints) -> Self {
        Self { name, title, description, hints, inputs: Vec::new(), run: Box::new(|_| Ok(Value::Null.into())) }
    }

    /// An argument that has to be given.
    #[must_use]
    pub fn input(mut self, name: &'static str, kind: Kind, description: &'static str) -> Self {
        self.inputs.push(Input { name, kind, description, default: None });
        self
    }

    /// An argument that can be left out. `Value::Null` stands for "not given".
    #[must_use]
    pub fn option(
        mut self,
        name: &'static str,
        kind: Kind,
        default: impl Into<Value>,
        description: &'static str,
    ) -> Self {
        self.inputs.push(Input { name, kind, description, default: Some(default.into()) });
        self
    }

    /// The function. It runs on a thread of its own, which may wait and read files.
    #[must_use]
    pub fn runs<R: Into<Reply>>(self, run: impl Fn(&ToolCall) -> ToolResult<R> + Send + Sync + 'static) -> Self {
        Self { run: Box::new(move |call| run(call).map(Into::into)), ..self }
    }

    /// The JSON schema of its arguments, the way the C# SDK writes it.
    pub fn schema(&self) -> Map<String, Value> {
        let mut properties = Map::new();
        for input in &self.inputs {
            let mut property = Map::new();
            property.insert("description".to_owned(), input.description.into());
            let (kind, items) = input.kind.schema();
            // Texts and lists can be null anyway
            let is_nullable = items.is_none() && input.kind != Kind::Text && input.default == Some(Value::Null);
            property.insert("type".to_owned(), if is_nullable { json!([kind, "null"]) } else { kind.into() });
            if let Some((name, kind)) = items {
                property.insert(name.to_owned(), json!({ "type": kind }));
            }
            if let Some(default) = &input.default {
                property.insert("default".to_owned(), default.clone());
            }
            properties.insert(input.name.to_owned(), property.into());
        }
        let required: Vec<_> = self.inputs.iter().filter(|input| input.default.is_none()).map(|i| i.name).collect();
        let mut schema = Map::new();
        schema.insert("type".to_owned(), "object".into());
        schema.insert("properties".to_owned(), properties.into());
        if !required.is_empty() {
            schema.insert("required".to_owned(), required.into());
        }
        schema
    }

    /// The arguments with their defaults. `None` when one is missing or of another type, without a word which: neither
    /// says the C# SDK. Arguments that the tool doesn't have are ignored.
    pub(super) fn bind(&self, mut given: Map<String, Value>) -> Option<Map<String, Value>> {
        let bind = |input: &Input| {
            let value = match (given.remove(input.name), &input.default) {
                (None, default) => default.clone()?,
                (Some(Value::Null), Some(Value::Null)) => Value::Null,
                (Some(value), _) => input.kind.accept(value)?,
            };
            Some((input.name.to_owned(), value))
        };
        self.inputs.iter().map(bind).collect()
    }

    pub(super) fn run(&self, call: &ToolCall) -> ToolResult<Reply> {
        (self.run)(call)
    }
}

impl Kind {
    /// The type, and for a type of others how those are called and their type.
    fn schema(self) -> (&'static str, Option<(&'static str, &'static str)>) {
        match self {
            Self::Text => ("string", None),
            Self::Integer | Self::Long => ("integer", None),
            Self::Number => ("number", None),
            Self::Flag => ("boolean", None),
            Self::Texts => ("array", Some(("items", "string"))),
            Self::Integers => ("array", Some(("items", "integer"))),
            Self::Numbers => ("array", Some(("items", "number"))),
            Self::TextMap => ("object", Some(("additionalProperties", "string"))),
        }
    }

    /// The value as this type, if it is one: `"5"` is a number, too, but `1.0` isn't an integer.
    fn accept(self, value: Value) -> Option<Value> {
        let all = |kind: Self, value: Value| match value {
            Value::Array(items) => items.into_iter().map(|item| kind.accept(item)).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        match self {
            Self::Text => (value.is_string() || value.is_null()).then_some(value),
            Self::Flag => value.is_boolean().then_some(value),
            Self::Integer => long(&value).and_then(|number| i32::try_from(number).ok()).map(Value::from),
            Self::Long => long(&value).map(Value::from),
            Self::Number => match &value {
                Value::Number(_) => Some(value),
                Value::String(text) => text.parse::<f64>().ok().filter(|number| number.is_finite()).map(Value::from),
                _ => None,
            },
            _ if value.is_null() => Some(value),
            Self::Texts => all(Self::Text, value).map(Value::from),
            Self::Integers => all(Self::Integer, value).map(Value::from),
            Self::Numbers => all(Self::Number, value).map(Value::from),
            Self::TextMap => match value {
                Value::Object(map) if map.values().all(|value| value.is_string() || value.is_null()) => {
                    Some(map.into())
                }
                _ => None,
            },
        }
    }
}

fn long(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => text.parse().ok(),
        value => value.as_i64(),
    }
}

/// A call that is running, with its arguments. The getters give what a wrong name or type would be as empty; a test of
/// the tool shows that at once.
pub struct ToolCall {
    pub(super) host: Arc<Host>,
    pub(super) catalog: Arc<Catalog>,
    pub(super) arguments: Map<String, Value>,
    pub(super) turn: Arc<Turn>,
    pub(super) progress: Option<Progress>,
}

/// Sends a text and how far it is, from 0 to 1.
pub(super) type Progress = Box<dyn Fn(&str, Option<f32>) + Send + Sync>;

impl ToolCall {
    pub fn host(&self) -> &Arc<Host> {
        &self.host
    }

    /// An argument as it came, for lists and objects.
    pub fn value(&self, name: &str) -> &Value {
        self.arguments.get(name).unwrap_or(&Value::Null)
    }

    /// Empty when it isn't given.
    pub fn text(&self, name: &str) -> &str {
        self.given(name).unwrap_or_default()
    }

    /// A text that means something else when it is empty than when it isn't given.
    pub fn given(&self, name: &str) -> Option<&str> {
        self.value(name).as_str()
    }

    /// Without spaces around it. `None` when nothing is left.
    pub fn trimmed(&self, name: &str) -> Option<&str> {
        self.given(name).map(str::trim).filter(|text| !text.is_empty())
    }

    pub fn integer(&self, name: &str) -> i32 {
        self.given_integer(name).unwrap_or_default()
    }

    pub fn given_integer(&self, name: &str) -> Option<i32> {
        self.value(name).as_i64().and_then(|number| i32::try_from(number).ok())
    }

    pub fn long(&self, name: &str) -> i64 {
        self.value(name).as_i64().unwrap_or_default()
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.value(name).as_f64()
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.value(name).as_bool()
    }

    /// How many to list at most, which is at least one.
    pub fn limit(&self, name: &str, highest: usize) -> usize {
        usize::try_from(self.integer(name)).unwrap_or_default().clamp(1, highest)
    }

    /// The project the user works on. Fails with a text for the client when there is none, or it isn't loaded yet.
    pub fn project(&self) -> ToolResult<ProjectId> {
        access::require_project(&self.host.shared)
    }

    /// Reads the project the user works on. It is locked meanwhile, so read files afterwards.
    ///
    /// The client doesn't wait longer than half a minute for the project, and may not wait at all any more when the project
    /// is there. Then this fails. The functions of [`host`](Self::host) don't know that.
    pub fn read<R>(&self, read: impl FnOnce(&Project) -> ToolResult<R>) -> ToolResult<R> {
        let mut read = Some(read);
        self.in_turn(|id| {
            let mut read = |project: &Project| match self.begin(id)? {
                true => read.take().map(|read| read(project)).transpose(),
                false => Ok(None),
            };
            self.host.read_project(id, |project| Ok(read(project)))
        })
    }

    /// Changes the project the user works on, as [`read`](Self::read). Fails when edits aren't allowed, also when the user
    /// turned them off while this waited. A tool asks [`require_edits`](Self::require_edits) before anything else, so that
    /// this is what the client hears first.
    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> ToolResult<R>) -> ToolResult<R> {
        self.navigate(|project| {
            self.require_edits()?;
            edit(project)
        })
    }

    /// Navigation tools may change only what the editor shows. Keep the same
    /// selected-project check, timeout and serialization as document edits.
    pub(super) fn navigate<R>(&self, edit: impl FnOnce(&mut Project) -> ToolResult<R>) -> ToolResult<R> {
        let mut edit = Some(edit);
        self.in_turn(|id| {
            let mut edit = |project: &mut Project| {
                if !self.begin(id)? {
                    return Ok(None);
                }
                edit.take().map(|edit| edit(project)).transpose()
            };
            self.host.edit_project(id, |project| Ok(edit(project)))
        })
    }

    /// Until it is the selected project that `enter` has got.
    fn in_turn<R>(
        &self,
        mut enter: impl FnMut(ProjectId) -> sb_contract::Result<ToolResult<Option<R>>>,
    ) -> ToolResult<R> {
        loop {
            let id = self.project()?;
            self.turn.wait()?;
            let entered = enter(id);
            self.turn.end();
            match entered {
                Ok(result) => {
                    if let Some(result) = result? {
                        return Ok(result);
                    }
                }
                // It was closed while this waited
                Err(_) if self.project()? != id => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Whether this is still the project that the user works on.
    fn begin(&self, id: ProjectId) -> ToolResult<bool> {
        self.turn.begin()?;
        Ok(self.project()? == id)
    }

    /// Later stages of an operation are pinned to the project where files
    /// were resolved. Document identifiers restart on a project switch.
    pub(super) fn read_at<R>(&self, id: ProjectId, read: impl FnOnce(&Project) -> ToolResult<R>) -> ToolResult<R> {
        self.read(|p| {
            current(p, id)?;
            read(p)
        })
    }
    pub(super) fn edit_at<R>(&self, id: ProjectId, edit: impl FnOnce(&mut Project) -> ToolResult<R>) -> ToolResult<R> {
        self.edit(|p| {
            current(p, id)?;
            edit(p)
        })
    }

    pub fn require_edits(&self) -> ToolResult<()> {
        access::require_edits(&self.host.shared)
    }

    pub fn require_saving(&self) -> ToolResult<()> {
        access::require_saving(&self.host.shared)
    }

    /// For tools that read or write a file outside of the project and the game. Any program on this computer can reach
    /// the server.
    pub fn require_file_access(&self) -> ToolResult<()> {
        access::require_file_access(&self.host.shared)
    }

    /// Nobody waits for the answer any more. A long tool asks now and then.
    pub fn is_cancelled(&self) -> bool {
        self.turn.is_cancelled()
    }

    /// Tells the client what it waits for, if it asked for that. How far that is, from 0 to 1, is given always or never: without
    /// it the client gets the number of the step. The same text again tells nothing.
    pub fn progress(&self, message: &str, done: Option<f32>) {
        if let Some(progress) = &self.progress {
            progress(message, done);
        }
    }
}

/// What a tool answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply(pub(super) Vec<Content>);

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Content {
    Text(String),
    Png(Vec<u8>),
}

impl Reply {
    /// A picture, and what it shows. Scale it down before: each pixel costs the client context.
    pub fn picture(png: Vec<u8>, shows: impl Into<Self>) -> Self {
        let mut contents = shows.into().0;
        contents.insert(0, Content::Png(png));
        Self(contents)
    }
}

impl From<String> for Reply {
    fn from(text: String) -> Self {
        Self(vec![Content::Text(text)])
    }
}

/// As a text with JSON. A key whose value is null is left out, wherever it is.
impl From<Value> for Reply {
    fn from(mut value: Value) -> Self {
        remove_nulls(&mut value);
        value.to_string().into()
    }
}

pub(super) fn remove_nulls(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|_, value| !value.is_null());
            map.values_mut().for_each(remove_nulls);
        }
        Value::Array(items) => items.iter_mut().for_each(remove_nulls),
        _ => {}
    }
}

pub type ToolResult<T> = Result<T, ToolError>;

/// Why a tool did nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolError {
    /// The client is told: it can do something about it. In English, because a language model reads it, not the user.
    Told(String),
    /// Goes into the log. The client is only told that it failed, as with an exception in C#.
    Failed(AppError),
}

impl ToolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self::Told(message.into())
    }
}

impl<E: Into<AppError>> From<E> for ToolError {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Told(message) => f.write_str(message),
            Self::Failed(error) => error.fmt(f),
        }
    }
}

pub(super) fn current(project: &Project, id: ProjectId) -> ToolResult<()> {
    if project.id != id {
        return Err(ToolError::new("The selected project changed. Try again."));
    }
    Ok(())
}
