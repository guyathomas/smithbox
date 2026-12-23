//! What the server answers to each request of the protocol.

use std::sync::{Arc, Weak};

use base64::prelude::{Engine, BASE64_STANDARD};
use parking_lot::Mutex;
use rmcp::model::*;
use rmcp::service::{NotificationContext, RequestContext};
use rmcp::{ErrorData, Peer, RoleServer, ServerHandler};
use sb_contract::Host;
use sb_core::app_host::crash;
use tokio::sync::mpsc;

use super::capture_mode::CaptureMode;
use super::catalog::{Catalog, Resource as Reference};
use super::prompts;
use super::tool::{Content, Hints, Progress, Tool as OwnTool, ToolCall, ToolError, ToolResult};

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
    clients: Mutex<Vec<Peer<RoleServer>>>,
}

/// How far a tool is: from 0 to 1, if it knows.
type Step = (String, Option<f32>);

fn failed() -> ErrorData {
    ErrorData::internal_error("An error occurred.", None)
}

fn not_available(method: &str) -> ErrorData {
    ErrorData::new(ErrorCode::METHOD_NOT_FOUND, format!("Method '{method}' is not available."), None)
}

impl Handler {
    pub fn new(host: &Arc<Host>, catalog: Arc<Catalog>, version: &str, instructions: String) -> Self {
        let (host, version) = (Arc::downgrade(host), version.to_owned());
        Self(Arc::new(Inner { host, catalog, version, instructions, clients: Mutex::default() }))
    }

    /// Runs something that may wait for the project, or read files. `None` when it panics, or the program is ending.
    pub async fn blocking<R: Send + 'static>(
        &self,
        work: impl FnOnce(&Arc<Host>, &Arc<Catalog>) -> R + Send + 'static,
    ) -> Option<R> {
        let (host, catalog) = (self.0.host.upgrade()?, self.0.catalog.clone());
        let work = move || crash::guarded(|| work(&host, &catalog));
        tokio::task::spawn_blocking(work).await.ok().flatten()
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
        let refusal = self.blocking(move |host, catalog| catalog.refusal(host, name)).await.flatten();
        if let Some(reason) = refusal {
            return CallToolResult::error(vec![ContentBlock::text(reason)]);
        }
        let Some(arguments) = tool.bind(given) else { return error(name, None) };

        let (sender, mut steps) = mpsc::unbounded_channel::<Step>();
        let progress = context.meta.get_progress_token().map(|_| -> Progress {
            Box::new(move |message, done| {
                // Fails when nobody waits any more
                let _ = sender.send((message.to_owned(), done));
            })
        });
        let cancelled = context.ct.clone();
        let mut work = std::pin::pin!(self.blocking(move |host, catalog| {
            let (host, catalog) = (host.clone(), catalog.clone());
            tool.run(&ToolCall { host, catalog, arguments, cancelled, progress })
        }));
        let outcome = loop {
            tokio::select! {
                biased;
                Some(step) = steps.recv() => tell(&context, step).await,
                outcome = &mut work => break outcome,
            }
        };
        // The tool can have ended between the two
        while let Ok(step) = steps.try_recv() {
            tell(&context, step).await;
        }
        match outcome {
            Some(Ok(reply)) => {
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

/// Only when the client asked for it.
async fn tell(context: &RequestContext<RoleServer>, (message, done): Step) {
    let Some(token) = context.meta.get_progress_token() else { return };
    let step = ProgressNotificationParam::new(token, done.unwrap_or_default().into()).with_message(message);
    let step = if done.is_some() { step.with_total(1.0) } else { step };
    // The client went away. The tool finishes all the same
    let _ = context.peer.notify_progress(step).await;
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
        let tools = self.blocking(|host, catalog| {
            let offered = catalog.offered(host);
            offered.iter().map(|tool| listed(tool)).collect()
        });
        let mut result = ListToolsResult::with_all_items(tools.await.ok_or_else(failed)?);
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
        let arguments = [(name.to_owned(), value.into())].into_iter().collect();
        let cancelled = context.ct.clone();
        let text = self.blocking(move |host, catalog| {
            let (host, catalog) = (host.clone(), catalog.clone());
            read(&ToolCall { host, catalog, arguments, cancelled, progress: None })
        });
        let text: ToolResult<String> = text.await.ok_or_else(failed)?;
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
