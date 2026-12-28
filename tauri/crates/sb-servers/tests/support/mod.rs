//! A project of made-up files with the server, and a client that shows what comes over HTTP.

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use indexmap::IndexMap;
use parking_lot::RwLock;
use sb_contract::*;
use sb_core::app_host::{self, testing::start_in};
use sb_project::project_model::{enable_all_editors, new_descriptor, Descriptors};
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio::time::{sleep, timeout};

/// Nothing here takes as long, unless something is wrong.
pub const LONG: Duration = Duration::from_secs(20);

pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mcp_host").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn from_base64(text: &str) -> Vec<u8> {
    use base64::prelude::{Engine, BASE64_STANDARD};
    BASE64_STANDARD.decode(text).unwrap()
}

pub struct TempFolder(pub PathBuf);

impl TempFolder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = env::temp_dir().join(format!("mcp-host-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// The files that `CoreMcpHost.cs` made its project of.
    pub fn with_files() -> Self {
        let folder = Self::new();
        for (path, data) in fixture::<IndexMap<String, String>>("files") {
            let path = folder.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, from_base64(&data)).unwrap();
        }
        folder
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

pub fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < LONG, "waited too long until {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// What the program registers, as far as it matters here.
pub fn registry(register: impl FnOnce(&mut Registry)) -> Registry {
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    sb_settings::register(&mut registry);
    sb_project::register(&mut registry);
    sb_edit::register(&mut registry);
    sb_core::register(&mut registry);
    ed_param::register(&mut registry);
    ed_text::register(&mut registry);
    // These host tests add the providers under test explicitly.
    registry.module("sb-servers/mcp_host", sb_servers::mcp_host::register);
    register(&mut registry);
    registry
}

/// The log is there once for all tests. The one that looks at it takes this for itself.
pub static LOGGING: RwLock<()> = RwLock::new(());

/// The program without a window, with its settings in a folder of its own and one project in the list.
pub struct World {
    pub host: Arc<Host>,
    _log: Box<dyn Any>,
    pub port: u16,
    pub folder: TempFolder,
    pub guid: String,
}

impl World {
    /// `register` adds what a later package would.
    pub fn without_server(register: impl FnOnce(&mut Registry)) -> Self {
        // Recursive, because a test can have two of them
        Self::logging(LOGGING.read_recursive(), ProjectType::SDT, register)
    }

    pub fn game(game: ProjectType, register: impl FnOnce(&mut Registry)) -> Self {
        Self::logging(LOGGING.read_recursive(), game, register).start()
    }

    fn logging(log: impl Any, game: ProjectType, register: impl FnOnce(&mut Registry)) -> Self {
        let folder = if game == ProjectType::SDT {
            TempFolder::with_files()
        } else {
            let folder = TempFolder::new();
            for path in ["game/chr", "project/chr"] {
                fs::create_dir_all(folder.0.join(path)).unwrap();
            }
            folder
        };
        let registry = registry(register);
        let shared = Shared::default();
        shared.update(|version: &mut app_host::Version| version.0 = "3.0.0".to_owned());
        let host = Host::new(shared, registry);

        let guid = "00000000-0000-0000-0000-000000000001".to_owned();
        let mut descriptor = Descriptor {
            project_guid: guid.clone(),
            project_name: "Test".to_owned(),
            project_type: game,
            project_path: folder.0.join("project").display().to_string(),
            data_path: folder.0.join("game").display().to_string(),
            ..new_descriptor()
        };
        enable_all_editors(&mut descriptor, true);
        let app = folder.0.join("app");
        Descriptors::in_folder(app.join("Projects")).save(&descriptor).unwrap();
        start_in(&host, &app).unwrap();
        Self { host, _log: Box::new(log), port: free_port(), folder, guid }
    }

    pub fn new() -> Self {
        Self::with(|_| {})
    }

    /// With the server running.
    pub fn with(register: impl FnOnce(&mut Registry)) -> Self {
        Self::game(ProjectType::SDT, register)
    }

    /// Nobody else logs meanwhile.
    pub fn alone() -> Self {
        Self::logging(LOGGING.write(), ProjectType::SDT, |_| {}).start()
    }

    fn start(mut self) -> Self {
        sb_servers::mcp_host::start(&self.host, "3.0.0");
        loop {
            self.set(json!({ "Mcp_Port": self.port, "Mcp_Enable_Server": true }));
            let is_there = |key: &str| ![Value::Null, false.into()].contains(&self.status()[key]);
            wait_until("the server runs", || is_there("running") || is_there("error"));
            if is_there("running") {
                return self;
            }
            // Another program was faster
            self.set(json!({ "Mcp_Enable_Server": false }));
            wait_until("the server gives up", || !is_there("error"));
            self.port = free_port();
        }
    }

    pub fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: None, args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    pub fn set(&self, values: Value) {
        self.call("settings/set", json!({ "values": values })).unwrap();
    }

    pub fn status(&self) -> Value {
        self.call("mcp/status", Value::Null).unwrap()
    }

    pub fn wait_for(&self, running: bool) {
        wait_until("the server runs or stops", || self.status()["running"] == running);
    }

    pub fn open(&self) {
        let task = self.call("project/open", json!({ "guid": self.guid, "atStart": false })).unwrap();
        self.host.shared.tasks().wait(serde_json::from_value(task).unwrap()).unwrap();
    }

    /// Somebody else edits the project, until this is dropped.
    pub fn hold(&self) -> Hold {
        let (host, project) = (self.host.clone(), self.project());
        let ((held, is_held), (over, is_over)) = (channel(), channel::<()>());
        let thread = thread::spawn(move || {
            let hold = |_: &mut Project| {
                held.send(()).unwrap();
                // Ends when the other side is dropped
                let _ = is_over.recv();
                Ok(())
            };
            host.edit_project(project, hold).unwrap();
        });
        is_held.recv().unwrap();
        Hold { over: Some(over), thread: Some(thread) }
    }

    pub fn project(&self) -> ProjectId {
        self.host.shared.get::<app_host::Projects>().selected.unwrap()
    }

    pub fn client(&self) -> Client {
        Client::new(self.port)
    }

    pub fn session(&self) -> Session {
        self.client().initialize()
    }
}

pub struct Hold {
    over: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.over = None;
        self.thread.take().unwrap().join().unwrap();
    }
}

/// An answer as it came over HTTP.
#[derive(Debug)]
pub struct HttpReply {
    pub status: u16,
    pub content_type: Option<String>,
    pub session: Option<String>,
    pub messages: Vec<Value>,
    pub text: String,
}

/// One connection for each request.
pub struct Client {
    runtime: Runtime,
    port: u16,
}

pub fn message(id: impl Into<Value>, method: &str, params: Value) -> String {
    let mut message = json!({ "jsonrpc": "2.0", "id": id.into(), "method": method });
    if !params.is_null() {
        message["params"] = params;
    }
    message.to_string()
}

pub fn initialize_params(version: &str) -> Value {
    json!({ "protocolVersion": version, "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } })
}

fn events(text: &str) -> Vec<Value> {
    let data = text.lines().filter_map(|line| line.strip_prefix("data: {"));
    data.map(|data| serde_json::from_str(&format!("{{{data}")).unwrap()).collect()
}

impl Client {
    pub fn new(port: u16) -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        Self { runtime, port }
    }

    async fn request(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Response<Incoming> {
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await.unwrap();
        tokio::spawn(connection);
        let mut request = Request::builder().method(method).uri(path);
        let own_host = format!("127.0.0.1:{port}");
        let defaults = [
            ("Host", own_host.as_str()),
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
        ];
        let is_given = |name: &str| headers.iter().any(|(given, _)| given.eq_ignore_ascii_case(name));
        for (name, value) in headers.iter().copied().chain(defaults.into_iter().filter(|(name, _)| !is_given(name))) {
            request = request.header(name, value);
        }
        sender.send_request(request.body(Full::new(Bytes::from(body.to_owned()))).unwrap()).await.unwrap()
    }

    pub fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> HttpReply {
        self.send_with_timeout(method, path, headers, body, LONG)
    }

    fn send_with_timeout(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
        wait: Duration,
    ) -> HttpReply {
        let answer = async {
            let response = Self::request(self.port, method, path, headers, body).await;
            let header = |name: &str| response.headers().get(name).map(|value| value.to_str().unwrap().to_owned());
            let (status, session) = (response.status().as_u16(), header("Mcp-Session-Id"));
            let content_type = header("Content-Type").map(|kind| kind.split(';').next().unwrap().to_owned());
            let text = response.into_body().collect().await.unwrap().to_bytes();
            let text = String::from_utf8(text.to_vec()).unwrap();
            let messages = match content_type.as_deref() {
                Some("text/event-stream") => events(&text),
                Some("application/json") => vec![serde_json::from_str(&text).unwrap()],
                _ => Vec::new(),
            };
            HttpReply { status, content_type, session, messages, text }
        };
        self.runtime.block_on(async { timeout(wait, answer).await.expect("the server doesn't answer") })
    }

    pub fn initialize(self) -> Session {
        let reply = self.send("POST", "/mcp", &[], &message(0, "initialize", initialize_params("2025-06-18")));
        let session = Session { client: self, id: reply.session.unwrap(), next: 1.into() };
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string();
        assert_eq!(session.post(&initialized).status, 202);
        session
    }
}

/// A client that has introduced itself.
pub struct Session {
    pub client: Client,
    pub id: String,
    next: AtomicU32,
}

impl Session {
    pub fn headers(&self) -> [(&str, &str); 2] {
        [("Mcp-Session-Id", &self.id), ("MCP-Protocol-Version", "2025-06-18")]
    }

    pub fn post(&self, body: &str) -> HttpReply {
        self.client.send("POST", "/mcp", &self.headers(), body)
    }

    /// Goes away before the answer comes.
    pub fn leave(&self, body: &str, when: impl Fn() -> bool) {
        let headers = self.headers();
        let request = async {
            let response = Client::request(self.client.port, "POST", "/mcp", &headers, body).await;
            response.into_body().collect().await
        };
        let is_time = async {
            while !when() {
                sleep(Duration::from_millis(2)).await;
            }
        };
        self.client.runtime.block_on(async {
            tokio::select! {
                answer = request => panic!("it was answered: {answer:?}"),
                () = is_time => {}
                () = sleep(LONG) => panic!("waited too long"),
            }
        });
    }

    /// The answer without the keys that all have.
    pub fn request(&self, method: &str, params: Value) -> Map<String, Value> {
        // Software rendering can outlast a normal request. Give the host
        // time to return its own three-minute capture timeout.
        let render = method == "tools/call" && params["name"].as_str().is_some_and(|n| n.starts_with("render_"));
        let wait = if render { Duration::from_secs(180) + LONG } else { LONG };
        let body = message(self.next.fetch_add(1, Relaxed), method, params);
        let mut reply = self.client.send_with_timeout("POST", "/mcp", &self.headers(), &body, wait);
        let answer = reply.messages.pop().unwrap_or_else(|| panic!("{method}: {reply:?}"));
        let Value::Object(mut answer) = answer else { panic!("{answer}") };
        answer.remove("id");
        answer.remove("jsonrpc");
        answer
    }

    /// The text that a tool answers, and whether it is an error.
    pub fn tool(&self, name: &str, arguments: Value) -> (String, bool) {
        let answer = self.request("tools/call", json!({ "name": name, "arguments": arguments }));
        let result = answer.get("result").unwrap_or_else(|| panic!("{name}: {answer:?}"));
        (result["content"][0]["text"].as_str().unwrap().to_owned(), result["isError"] == true)
    }

    /// What a tool that works answers.
    pub fn value(&self, name: &str, arguments: Value) -> Value {
        let (text, is_error) = self.tool(name, arguments);
        assert!(!is_error, "{name}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    pub fn tools(&self) -> Vec<String> {
        let answer = self.request("tools/list", Value::Null);
        let tools = answer["result"]["tools"].as_array().unwrap();
        tools.iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect()
    }

    /// What the server says by itself.
    pub fn listen(&self) -> Listener<'_> {
        let headers = self.headers();
        let request = Client::request(self.client.port, "GET", "/mcp", &headers, "");
        let response = self.client.runtime.block_on(async { timeout(LONG, request).await.unwrap() });
        assert_eq!(response.status(), 200);
        Listener { client: &self.client, body: response.into_body(), text: String::new() }
    }
}

pub struct Listener<'a> {
    client: &'a Client,
    body: Incoming,
    text: String,
}

impl Listener<'_> {
    /// `None` when nothing came in this time, or the stream is over.
    pub fn next(&mut self, wait: Duration) -> Option<Value> {
        let next = async {
            loop {
                while let Some((line, rest)) = self.text.split_once('\n') {
                    let (event, rest) = (events(line).pop(), rest.to_owned());
                    self.text = rest;
                    if event.is_some() {
                        return event;
                    }
                }
                let data = self.body.frame().await?.ok()?.into_data().ok()?;
                self.text.push_str(std::str::from_utf8(&data).unwrap());
            }
        };
        self.client.runtime.block_on(async { timeout(wait, next).await.ok().flatten() })
    }

    /// Whether the server ends the stream in time.
    pub fn is_ended(&mut self) -> bool {
        let rest = async { while let Some(Ok(_)) = self.body.frame().await {} };
        self.client.runtime.block_on(async { timeout(LONG, rest).await.is_ok() })
    }
}
