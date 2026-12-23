//! What the server answers to each request of the protocol.

use std::sync::{Arc, Weak};
use std::time::Duration;

use base64::prelude::{Engine, BASE64_STANDARD};
use parking_lot::Mutex;
use rmcp::model::*;
use rmcp::service::{NotificationContext, RequestContext};
use rmcp::{ErrorData, Peer, RoleServer, ServerHandler};
use sb_contract::Host;
use sb_core::app_host::crash;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::capture_mode::CaptureMode;
use super::catalog::{Catalog, Resource as Reference};
use super::prompts;
use super::server::Limits;
use super::tool::{Content, Hints, Progress, Reply, Tool as OwnTool, ToolCall, ToolError, ToolResult};
use super::turn::Turn;

type McpResult<T> = Result<T, ErrorData>;

/// Everything a server that is running has. Clones share it; each client's session has one.
#[derive(Clone)]
pub(super) struct Handler(Arc<Inner>);

struct Inner {
    /// Not kept, so that the server ends with it.
    host: Weak<Host>,
    catalog: Arc<Catalog>,
    version: String,
    instructions: String,
    /// Cancelled when the server stops.
    stop: CancellationToken,
    clients: Mutex<Vec<Peer<RoleServer>>>,
    /// The names of the tools that the clients know of. `None` before anybody asked.
    offered: Mutex<Option<Vec<&'static str>>>,
}

/// How far a tool is: from 0 to 1, if it knows.
type Step = (String, Option<f32>);

/// How a call of a tool ended.
enum Outcome {
    /// It isn't offered, for this reason.
    Refused(String),
    /// An argument is missing or of another type.
    Unbound,
    Done(Reply),
}

/// A list that was right a moment ago is better than one that comes late.
const LIST_WAIT: Duration = Duration::from_secs(2);
/// Longer than anything keeps the project.
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn failed() -> ErrorData {
    ErrorData::internal_error("An error occurred.", None)
}

fn not_available(method: &str) -> ErrorData {
    ErrorData::new(ErrorCode::METHOD_NOT_FOUND, format!("Method '{method}' is not available."), None)
}

impl Handler {
    pub fn new(
        host: &Arc<Host>,
        catalog: Arc<Catalog>,
        version: &str,
        instructions: String,
        stop: CancellationToken,
    ) -> Self {
        let (host, version) = (Arc::downgrade(host), version.to_owned());
        let (clients, offered) = (Mutex::default(), Mutex::default());
        Self(Arc::new(Inner { host, catalog, version, instructions, stop, clients, offered }))
    }

    /// Runs something that may wait for the project, but not longer than this, or that reads files. `None` when it panics,
    /// or the program is ending.
    async fn working<R: Send + 'static>(
        &self,
        longest: Duration,
        cancelled: CancellationToken,
        progress: Option<Progress>,
        work: impl FnOnce(ToolCall) -> ToolResult<R> + Send + 'static,
    ) -> Option<ToolResult<R>> {
        let (host, catalog) = (self.0.host.upgrade()?, self.0.catalog.clone());
        let turn = Arc::new(Turn::new(cancelled, self.0.stop.clone()));
        let call = ToolCall { host, catalog, arguments: Default::default(), turn: turn.clone(), progress };
        let work = tokio::task::spawn_blocking(move || crash::guarded(|| work(call)));
        tokio::select! {
            biased;
            done = work => done.ok().flatten(),
            // The thread finds out when it gets the project
            error = turn.given_up(longest) => Some(Err(error)),
        }
    }

    fn longest_wait(&self) -> Duration {
        self.0.host.upgrade().map_or(Duration::ZERO, |host| host.shared.get::<Limits>().wait)
    }

    /// The tools that are offered now, or an error when the project can't be asked in this time.
    async fn offered(&self, longest: Duration) -> Option<ToolResult<Vec<Arc<OwnTool>>>> {
        self.working(longest, CancellationToken::new(), None, |call| call.catalog.offered(&call)).await
    }

    /// Whether other tools are offered than the clients know of. They know of these from now on.
    pub async fn has_other_tools(&self) -> bool {
        // An error is a panic, which is in the log, or the end of the server
        let Some(Ok(offered)) = self.offered(A_DAY).await else { return false };
        let names: Vec<_> = offered.iter().map(|tool| tool.name).collect();
        let known = self.0.offered.lock().replace(names.clone());
        known.is_some_and(|known| known != names)
    }

    /// The clients that hear of changes, without those that are gone.
    pub fn clients(&self) -> Vec<Peer<RoleServer>> {
        let mut clients = self.0.clients.lock();
        clients.retain(|client| !client.is_transport_closed());
        clients.clone()
    }

    fn note_activity(&self) {
        if let Some(host) = self.0.host.upgrade() {
            host.shared.get::<CaptureMode>().note_activity();
        }
    }

    /// The newest version has no handshake, so each answer says whose it is.
    fn introduction(&self, context: &RequestContext<RoleServer>) -> Option<MetaObject> {
        let version = context.meta.protocol_version()?;
        (version >= ProtocolVersion::NO_INITIALIZE).then(|| {
            let server = serde_json::json!(self.name());
            JsonObject::from_iter([("io.modelcontextprotocol/serverInfo".to_owned(), server)]).into()
        })
    }

    fn name(&self) -> Implementation {
        Implementation::new("Smithbox", &*self.0.version).with_title("Smithbox")
    }

    async fn run(&self, tool: Arc<OwnTool>, given: JsonObject, context: RequestContext<RoleServer>) -> CallToolResult {
        let name = tool.name;
        let (sender, mut steps) = mpsc::unbounded_channel::<Step>();
        let progress = context.meta.get_progress_token().map(|_| -> Progress {
            Box::new(move |message, done| {
                // Fails when nobody waits any more
                let _ = sender.send((message.to_owned(), done));
            })
        });
        let work = self.working(self.longest_wait(), context.ct.clone(), progress, move |mut call| {
            if let Some(reason) = call.catalog.refusal(&call, tool.name)? {
                return Ok(Outcome::Refused(reason));
            }
            let Some(arguments) = tool.bind(given) else { return Ok(Outcome::Unbound) };
            call.arguments = arguments;
            tool.run(&call).map(Outcome::Done)
        });
        let mut work = std::pin::pin!(work);
        let mut told = Told::default();
        let outcome = loop {
            tokio::select! {
                biased;
                Some(step) = steps.recv() => told.tell(&context, step).await,
                outcome = &mut work => break outcome,
            }
        };
        // The tool can have ended between the two
        while let Ok(step) = steps.try_recv() {
            told.tell(&context, step).await;
        }
        match outcome {
            Some(Ok(Outcome::Refused(reason))) => CallToolResult::error(vec![ContentBlock::text(reason)]),
            Some(Ok(Outcome::Unbound)) => error(name, None),
            Some(Ok(Outcome::Done(reply))) => {
                let mut result = CallToolResult::success(reply.0.into_iter().map(content).collect());
                // Left out, as by the C# server
                result.is_error = None;
                result
            }
            Some(Err(ToolError::Told(message))) => error(name, Some(&message)),
            Some(Err(ToolError::Failed(reason))) => {
                let details = reason.details.as_deref().unwrap_or_default();
                tracing::warn!(details, "The MCP tool {name} failed: {reason}");
                error(name, None)
            }
            // The panic is in the log
            None => error(name, None),
        }
    }
}

/// What the client heard of a tool's progress.
#[derive(Default)]
struct Told {
    last: Option<String>,
    steps: u32,
}

impl Told {
    /// Only when the client asked for it, and when there is something new. The protocol wants numbers that go up, so a tool
    /// that doesn't know how far it is counts its steps.
    async fn tell(&mut self, context: &RequestContext<RoleServer>, (message, done): Step) {
        let Some(token) = context.meta.get_progress_token() else { return };
        if self.last.as_ref() == Some(&message) {
            return;
        }
        self.last = Some(message.clone());
        let step = match done {
            Some(done) => ProgressNotificationParam::new(token, done.into()).with_total(1.0),
            None => {
                self.steps += 1;
                ProgressNotificationParam::new(token, self.steps.into())
            }
        };
        // The client went away. The tool finishes all the same
        let _ = context.peer.notify_progress(step.with_message(message)).await;
    }
}

fn error(tool: &str, message: Option<&str>) -> CallToolResult {
    let text = match message {
        Some(message) => format!("An error occurred invoking '{tool}': {message}"),
        None => format!("An error occurred invoking '{tool}'."),
    };
    CallToolResult::error(vec![ContentBlock::text(text)])
}

fn content(content: Content) -> ContentBlock {
    match content {
        Content::Text(text) => ContentBlock::text(text),
        Content::Png(png) => ContentBlock::image(BASE64_STANDARD.encode(png), "image/png"),
    }
}

fn listed(tool: &OwnTool) -> Tool {
    let Hints { read_only, destructive, idempotent } = tool.hints;
    // All of them stay on this computer
    let hints = ToolAnnotations::from_raw(Some(tool.title.to_owned()), read_only, destructive, idempotent, Some(false));
    Tool::new(tool.name, tool.description, Arc::new(tool.schema())).with_title(tool.title).with_annotations(hints)
}

fn capabilities(with_changes: bool) -> ServerCapabilities {
    let list_changed = with_changes.then_some(true);
    let mut capabilities = ServerCapabilities::builder().enable_prompts().enable_resources().enable_tools().build();
    if let Some(prompts) = &mut capabilities.prompts {
        prompts.list_changed = list_changed;
    }
    if let Some(resources) = &mut capabilities.resources {
        resources.list_changed = list_changed;
    }
    if let Some(tools) = &mut capabilities.tools {
        tools.list_changed = list_changed;
    }
    capabilities.logging = with_changes.then(JsonObject::new);
    capabilities
}

impl ServerHandler for Handler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(capabilities(true)).with_server_info(self.name()).with_instructions(&*self.0.instructions)
    }

    /// As the C# server, which takes an unknown version for an old one, but not one that has no handshake any more.
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> McpResult<InitializeResult> {
        let requested = request.protocol_version.as_str();
        if requested >= ProtocolVersion::NO_INITIALIZE.as_str() {
            let versions = ProtocolVersion::KNOWN_VERSIONS.iter().filter(|version| version.has_initialize());
            let mut supported: Vec<_> = versions.map(ProtocolVersion::as_str).collect();
            supported.sort_unstable();
            return Err(ErrorData::new(
                ErrorCode::UNSUPPORTED_PROTOCOL_VERSION,
                format!("Protocol version '{requested}' is not available through the initialize handshake."),
                Some(serde_json::json!({ "supported": supported, "requested": requested })),
            ));
        }
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    /// A client of the newest version has no session, so it hears of no changes.
    async fn discover(&self, context: RequestContext<RoleServer>) -> McpResult<DiscoverResult> {
        let mut result = DiscoverResult::new(vec![ProtocolVersion::NO_INITIALIZE], capabilities(false));
        result.instructions = Some(self.0.instructions.clone());
        result.meta = self.introduction(&context);
        Ok(result)
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        // Without those that are gone
        let mut clients = self.clients();
        clients.push(context.peer);
        *self.0.clients.lock() = clients;
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> McpResult<ListToolsResult> {
        let tools: Vec<_> = match self.offered(LIST_WAIT).await.ok_or_else(failed)? {
            Ok(tools) => tools,
            Err(_) => {
                let known = self.0.offered.lock().clone();
                let is_known = |tool: &Arc<OwnTool>| known.as_ref().is_none_or(|known| known.contains(&tool.name));
                self.0.catalog.all().filter(is_known).collect()
            }
        };
        // When it was wrong, the client hears of it
        self.0.offered.lock().get_or_insert_with(|| tools.iter().map(|tool| tool.name).collect());
        let mut result = ListToolsResult::with_all_items(tools.iter().map(|tool| listed(tool)).collect());
        result.meta = self.introduction(&context);
        Ok(result)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> McpResult<CallToolResponse> {
        self.note_activity();
        let Some(tool) = self.0.catalog.find(&request.name) else {
            return Err(ErrorData::invalid_params(format!("Unknown tool: '{}'", request.name), None));
        };
        let arguments = request.arguments.unwrap_or_default();
        let introduction = self.introduction(&context);
        let mut result = self.run(tool.clone(), arguments, context).await;
        result.meta = introduction;
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> McpResult<ListPromptsResult> {
        let prompts = prompts::offered(&self.0.catalog).map(|prompt| {
            let argument = |(name, description): &(&str, &str)| {
                PromptArgument::new(*name).with_description(*description).with_required(true)
            };
            let arguments = prompt.arguments.iter().map(argument).collect();
            Prompt::new(prompt.name, Some(prompt.description), Some(arguments)).with_title(prompt.title)
        });
        let mut result = ListPromptsResult::with_all_items(prompts.collect());
        result.meta = self.introduction(&context);
        Ok(result)
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        context: RequestContext<RoleServer>,
    ) -> McpResult<GetPromptResponse> {
        let prompt = prompts::offered(&self.0.catalog).find(|prompt| prompt.name == request.name);
        let Some(prompt) = prompt else {
            return Err(ErrorData::invalid_params(format!("Unknown prompt: '{}'", request.name), None));
        };
        let text = prompt.fill(&request.arguments.unwrap_or_default()).ok_or_else(failed)?;
        let message = PromptMessage::new_text(Role::User, text);
        let mut result = GetPromptResult::new(vec![message]).with_description(prompt.description);
        result.meta = self.introduction(&context);
        Ok(result.into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> McpResult<ListResourcesResult> {
        let fixed = self.0.catalog.resources.iter().filter(|resource| !resource.is_template());
        let resources = fixed.map(|resource| {
            let Reference { uri, name, title, description, mime_type, .. } = *resource;
            Resource::new(uri, name).with_title(title).with_description(description).with_mime_type(mime_type)
        });
        let mut result = ListResourcesResult::with_all_items(resources.collect());
        result.meta = self.introduction(&context);
        Ok(result)
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> McpResult<ListResourceTemplatesResult> {
        let templates = self.0.catalog.resources.iter().filter(|resource| resource.is_template());
        let templates = templates.map(|resource| {
            let Reference { uri, name, title, description, mime_type, .. } = *resource;
            ResourceTemplate::new(uri, name).with_title(title).with_description(description).with_mime_type(mime_type)
        });
        let mut result = ListResourceTemplatesResult::with_all_items(templates.collect());
        result.meta = self.introduction(&context);
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> McpResult<ReadResourceResponse> {
        self.note_activity();
        let uri = request.uri;
        let mut resources = self.0.catalog.resources.iter();
        let found = resources.find_map(|resource| Some((resource.read, resource.mime_type, resource.matches(&uri)?)));
        let Some((read, mime_type, (name, value))) = found else {
            let message = format!("Unknown resource URI: '{uri}'");
            return Err(ErrorData::new(ErrorCode::RESOURCE_NOT_FOUND, message, None));
        };
        let text = self.working(self.longest_wait(), context.ct.clone(), None, move |mut call| {
            call.arguments = [(name.to_owned(), value.into())].into_iter().collect();
            read(&call)
        });
        let text = text.await.ok_or_else(failed)?;
        let text = text.map_err(|error| match error {
            ToolError::Told(message) => ErrorData::internal_error(message, None),
            ToolError::Failed(reason) => {
                let details = reason.details.as_deref().unwrap_or_default();
                tracing::warn!(details, "The MCP resource {uri} failed: {reason}");
                failed()
            }
        })?;
        Ok(ReadResourceResult::new(vec![ResourceContents::text(text, uri).with_mime_type(mime_type)]).into())
    }

    /// Still part of the versions that clients speak.
    #[expect(deprecated)]
    async fn set_level(&self, _request: SetLevelRequestParams, _context: RequestContext<RoleServer>) -> McpResult<()> {
        // Clients read the log with a tool
        Ok(())
    }

    async fn subscribe(&self, _request: SubscribeRequestParams, _context: RequestContext<RoleServer>) -> McpResult<()> {
        Ok(())
    }

    async fn unsubscribe(
        &self,
        _request: UnsubscribeRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> McpResult<()> {
        Ok(())
    }

    async fn complete(
        &self,
        _request: CompleteRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> McpResult<CompleteResult> {
        Err(not_available("completion/complete"))
    }

    async fn on_custom_request(
        &self,
        request: CustomRequest,
        _context: RequestContext<RoleServer>,
    ) -> McpResult<CustomResult> {
        Err(not_available(&request.method))
    }
}
