//! Starts and stops the server with the settings, and tells the clients when other tools are offered.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use sb_contract::{Event, Host, Shared};
use sb_settings::{Localization, Settings};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Notify};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::capture_mode::{CaptureMode, State};
use super::catalog::Catalog;
use super::handler::Handler;
use super::http::Service;
use super::instructions;

/// A shared value.
#[derive(Debug, Clone, Default)]
pub(super) struct Status {
    /// Where it runs, if it does.
    pub port: Option<u16>,
    /// Why it doesn't run although it should.
    pub error: Option<String>,
    pub bridge: Option<PathBuf>,
}

/// A shared value, for tests: nobody wants to wait for the real ones.
#[derive(Debug, Clone)]
pub struct Limits {
    /// How long a call waits for the project, as in C#.
    pub wait: Duration,
    /// How long the rest of a request may take after its headers. Kestrel wants 240 bytes a second.
    pub request: Duration,
    /// The C# server keeps 10,000 that nobody uses.
    pub sessions: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { wait: Duration::from_secs(30), request: Duration::from_secs(10), sessions: 1000 }
    }
}

pub(super) fn url(port: i32) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

/// Runs the server whenever the settings say so, until the program ends. Returns at once. Comes after
/// `sb_core::app_host::start`.
pub fn start(host: &Arc<Host>, version: &str) {
    let server = launch(host, version);
    // It ends with the host
    host.shared.update(|kept: &mut Kept| kept.0 = Some(server.changes));
}

#[derive(Clone, Default)]
struct Kept(#[allow(dead_code)] Option<Arc<watch::Sender<()>>>);

pub(super) struct Server {
    changes: Arc<watch::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    shared: Shared,
}

impl Server {
    /// Gives the reason when it can't start.
    pub fn wait_until_started(&self) -> Option<String> {
        loop {
            let status = self.shared.get::<Status>();
            if status.port.is_some() || status.error.is_some() {
                return status.error.clone();
            }
            if self.thread.as_ref().is_none_or(JoinHandle::is_finished) {
                return Some("The server didn't start".to_owned());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Lets the requests that are running finish, if that doesn't take long.
    pub fn stop(self) {
        drop(self.changes);
        if let Some(thread) = self.thread {
            // It has logged its panic
            let _ = thread.join();
        }
    }
}

pub(super) fn launch(host: &Arc<Host>, version: &str) -> Server {
    // Beside the program
    let name = if cfg!(windows) { "Smithbox.Mcp.exe" } else { "Smithbox.Mcp" };
    let bridge = std::env::current_exe().ok().and_then(|program| Some(program.parent()?.join(name)));
    host.shared.update(|status: &mut Status| status.bridge = bridge.filter(|path| path.is_file()));

    let (changes, changed) = watch::channel(());
    let changes = Arc::new(changes);
    let sender = Arc::downgrade(&changes);
    host.subscribe(Arc::new(move |event: &Event| {
        let matters = match event {
            Event::SettingsChanged(changed) => changed.keys.iter().any(|key| key.starts_with("Mcp_")),
            Event::ProjectsChanged(_) => true,
            _ => false,
        };
        if let Some(sender) = sender.upgrade().filter(|_| matters) {
            sender.send_replace(());
        }
    }));
    let (weak, version) = (Arc::downgrade(host), version.to_owned());
    let run = move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().thread_name("mcp tool").build();
        match runtime {
            Ok(runtime) => {
                runtime.block_on(follow_settings(weak, &version, changed));
                // A tool that is still running keeps its thread
                runtime.shutdown_background();
            }
            Err(error) => tracing::error!("The MCP server can't start: {error}"),
        }
    };
    let thread = thread::Builder::new().name("mcp".to_owned()).spawn(run);
    let thread = thread.inspect_err(|error| tracing::error!("The MCP server can't start: {error}")).ok();
    Server { changes, thread, shared: host.shared.clone() }
}

/// `None` when it should be off. What is set can be no port at all.
fn wanted_port(shared: &Shared) -> Option<i32> {
    let mode = shared.get::<CaptureMode>();
    if mode.active {
        return (mode.state != State::ShuttingDown).then_some(mode.port.into());
    }
    let settings = shared.get::<Settings>();
    settings.program.Mcp_Enable_Server.then_some(settings.program.Mcp_Port)
}

async fn follow_settings(host: Weak<Host>, version: &str, mut changed: watch::Receiver<()>) {
    let mut port = None;
    let mut running: Option<Running> = None;
    loop {
        changed.mark_unchanged();
        let Some(current) = host.upgrade() else { break };
        let wanted = wanted_port(&current.shared);
        if wanted != port {
            if let Some(server) = running.take() {
                server.stop().await;
                current.shared.update(|status: &mut Status| status.port = None);
            }
            port = wanted;
            running = match wanted {
                Some(port) => Running::start(&current, version, port).await,
                None => {
                    current.shared.update(|status: &mut Status| status.error = None);
                    None
                }
            };
        }
        if let Some(server) = &running {
            server.changed.notify_one();
        }
        drop(current);
        if changed.changed().await.is_err() {
            break;
        }
    }
    if let Some(server) = running {
        server.stop().await;
    }
}

/// Doesn't keep the host, whose end is also its own.
struct Running {
    words: Arc<Localization>,
    /// Told when other tools may be offered.
    changed: Arc<Notify>,
    stop: CancellationToken,
    accepting: tokio::task::JoinHandle<()>,
    telling: tokio::task::JoinHandle<()>,
}

impl Running {
    /// The error is in the status and the log.
    async fn start(host: &Arc<Host>, version: &str, port: i32) -> Option<Self> {
        let shared = &host.shared;
        let words = shared.get::<Localization>();
        let failed = |error: String| {
            tracing::error!("{error}");
            shared.update(|status: &mut Status| status.error = Some(error));
        };
        let Some(number) = u16::try_from(port).ok().filter(|port| *port > 0) else {
            failed(words.format("SYS_MCP_Invalid_Port", &[&port]));
            return None;
        };
        // Never another address: only programs on this computer may reach it
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, number)).await {
            Ok(listener) => listener,
            Err(error) => {
                failed(words.format("SYS_MCP_Server_Start_Failed", &[&port, &error.to_string()]));
                return None;
            }
        };
        let catalog = Arc::new(Catalog::new(shared));
        let instructions = instructions::text(&catalog, shared);
        let stop = CancellationToken::new();
        let handler = Handler::new(host, catalog, version, instructions, stop.clone());
        let service = Service::new(handler.clone(), stop.clone());
        let accepting = tokio::spawn(accept(listener, service, stop.clone()));
        let changed = Arc::<Notify>::default();
        let telling = tokio::spawn(tell_changes(handler, changed.clone()));
        shared.update(|status: &mut Status| (status.port, status.error) = (Some(number), None));
        tracing::info!("{}", words.format("SYS_MCP_Server_Running", &[&url(port)]));
        Some(Self { words, changed, stop, accepting, telling })
    }

    async fn stop(self) {
        self.stop.cancel();
        self.telling.abort();
        if let Err(error) = self.accepting.await {
            tracing::error!("{}", self.words.format("SYS_MCP_Server_Stop_Failed", &[&error.to_string()]));
        }
        tracing::info!("{}", self.words.get("SYS_MCP_Server_Stopped"));
    }
}

/// Tells the clients whenever other tools are offered. It may have to wait for the project, which nothing else here does:
/// the server can be turned off all the same.
async fn tell_changes(handler: Handler, changed: Arc<Notify>) {
    loop {
        if handler.has_other_tools().await {
            for client in handler.clients() {
                tokio::spawn(async move {
                    // One that doesn't listen asks again anyway
                    let _ = timeout(Duration::from_secs(10), client.notify_tool_list_changed()).await;
                });
            }
        }
        changed.notified().await;
    }
}

async fn accept(listener: TcpListener, service: Service, stop: CancellationToken) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            () = stop.cancelled() => break,
            Some(_) = connections.join_next() => {}
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    connections.spawn(serve(stream, service.clone(), stop.clone()));
                }
                // Such as too many open files. Trying again at once would only keep the processor busy
                Err(_) => sleep(Duration::from_millis(100)).await,
            },
        }
    }
    // Now, so that another server can use the port
    drop(listener);
    while connections.join_next().await.is_some() {}
}

async fn serve(stream: TcpStream, service: Service, stop: CancellationToken) {
    // Answers are small, and each is waited for
    let _ = stream.set_nodelay(true);
    let answer = service_fn(move |request| service.clone().answer(request));
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(60))
        .serve_connection(TokioIo::new(stream), answer);
    let mut connection = std::pin::pin!(connection);
    // How it ends is the client's business
    tokio::select! {
        _ = connection.as_mut() => {}
        () = stop.cancelled() => {
            connection.as_mut().graceful_shutdown();
            let _ = timeout(Duration::from_secs(2), connection).await;
        }
    }
}
