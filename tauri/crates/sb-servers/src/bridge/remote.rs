//! The side of Smithbox: MCP's Streamable HTTP.

use std::cell::RefCell;
use std::time::Duration;

use base64::prelude::{Engine, BASE64_STANDARD};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE, HOST};
use hyper::{Method, Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{Map, Value};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::endpoint::Endpoint;
use super::events::Events;

const SESSION: &str = "mcp-session-id";
const VERSION: &str = "mcp-protocol-version";
/// In `_meta` of each request since the version that has no `initialize`.
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

/// A message of the client, with what goes into the headers.
pub struct Message {
    line: Bytes,
    /// Of a request, which is what gets an answer.
    pub id: Option<Value>,
    pub is_initialize: bool,
    /// Works with the project.
    pub is_call: bool,
    /// The request that the client doesn't wait for any more.
    cancels: Option<Value>,
    headers: Vec<(&'static str, HeaderValue)>,
}

impl Message {
    /// `None` when it isn't one.
    pub fn parse(line: &[u8]) -> Option<Self> {
        let line = line.trim_ascii();
        let message: Map<String, Value> = serde_json::from_slice(line).ok()?;
        let method = message.get("method").and_then(Value::as_str);
        let params = message.get("params");
        let version = params.and_then(|params| params.get("_meta")?.get(VERSION_KEY)?.as_str());
        let mut headers = Vec::new();
        if let (Some(method), Some(version)) = (method, version) {
            headers.extend(header(VERSION, version));
            headers.extend(header("mcp-method", method));
            let key = if method == "resources/read" { "uri" } else { "name" };
            let name = params.and_then(|params| params.get(key)?.as_str());
            if let Some(name) = name.filter(|_| ["tools/call", "prompts/get", "resources/read"].contains(&method)) {
                headers.extend(header("mcp-name", name));
            }
        }
        Some(Self {
            line: Bytes::copy_from_slice(line),
            id: message.get("id").filter(|_| method.is_some()).cloned(),
            is_initialize: method == Some("initialize"),
            is_call: matches!(method, Some("tools/call" | "resources/read")),
            cancels: params
                .filter(|_| method == Some("notifications/cancelled"))
                .and_then(|p| p.get("requestId").cloned()),
            headers,
        })
    }
}

/// The value as the protocol wants it when a header can't hold it.
fn header(name: &'static str, value: &str) -> Option<(&'static str, HeaderValue)> {
    let is_plain = value.trim() == value && value.bytes().all(|byte| (b' '..=b'~').contains(&byte));
    let value = match is_plain && !value.starts_with("=?base64?") {
        true => value.to_owned(),
        false => format!("=?base64?{}?=", BASE64_STANDARD.encode(value)),
    };
    Some((name, value.parse().ok()?))
}

/// What Smithbox answers to one message, or sends by itself.
pub struct Answer {
    pub status: hyper::StatusCode,
    session: Option<HeaderValue>,
    is_stream: bool,
    body: Incoming,
    events: Events,
    ready: std::vec::IntoIter<Vec<u8>>,
}

impl Answer {
    fn new(response: Response<Incoming>) -> Self {
        let kind = response.headers().get(CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
        Self {
            status: response.status(),
            session: response.headers().get(SESSION).cloned(),
            is_stream: kind.is_some_and(|kind| kind.starts_with("text/event-stream")),
            body: response.into_body(),
            events: Events::default(),
            ready: Vec::new().into_iter(),
        }
    }

    /// The next message. `None` when there are no more, also when the connection breaks.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        if !self.is_stream {
            let all = (&mut self.body).collect().await.ok()?.to_bytes();
            return (!all.trim_ascii().is_empty()).then(|| all.to_vec());
        }
        loop {
            if let Some(event) = self.ready.next() {
                return Some(event);
            }
            if let Ok(data) = self.body.frame().await?.ok()?.into_data() {
                self.ready = self.events.read(&data).into_iter();
            }
        }
    }
}

pub struct Remote {
    pub endpoint: Endpoint,
    /// The headers that say which session it is, once there is one.
    session: RefCell<HeaderMap>,
    cancelled: RefCell<Vec<Value>>,
}

impl Remote {
    pub fn new(endpoint: Endpoint) -> Self {
        Self { endpoint, session: RefCell::default(), cancelled: RefCell::default() }
    }

    /// Fails with the reason when Smithbox can't be reached.
    pub async fn send(&self, message: &Message) -> Result<Answer, String> {
        self.cancelled.borrow_mut().extend(message.cancels.clone());
        self.request(Method::POST, message.line.clone(), &message.headers).await
    }

    pub fn is_cancelled(&self, message: &Message) -> bool {
        message.id.as_ref().is_some_and(|id| self.cancelled.borrow().contains(id))
    }

    /// What Smithbox says without being asked.
    pub async fn listen(&self) -> Result<Answer, String> {
        self.request(Method::GET, Bytes::new(), &[]).await
    }

    /// From the answer to `initialize`.
    pub fn begin_session(&self, answer: &Answer, version: Option<&str>) {
        let mut session = HeaderMap::new();
        session.extend(answer.session.clone().map(|id| (SESSION.parse().ok(), id)));
        session.extend(version.and_then(|version| version.parse().ok()).map(|version| (VERSION.parse().ok(), version)));
        self.session.replace(session);
    }

    pub fn has_session(&self) -> bool {
        self.session.borrow().contains_key(SESSION)
    }

    /// So that Smithbox doesn't keep the session for hours.
    pub async fn close(&self) {
        if self.has_session() {
            // It may be closed already
            let _ = timeout(Duration::from_secs(1), self.request(Method::DELETE, Bytes::new(), &[])).await;
        }
    }

    async fn request(
        &self,
        method: Method,
        body: Bytes,
        headers: &[(&'static str, HeaderValue)],
    ) -> Result<Answer, String> {
        let Endpoint { host, port, authority, path, .. } = &self.endpoint;
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(HOST, authority)
            .header(ACCEPT, "application/json, text/event-stream")
            .header(CONTENT_TYPE, "application/json")
            .body(Full::new(body))
            .map_err(|error| error.to_string())?;
        let all = request.headers_mut();
        all.extend(self.session.borrow().iter().map(|(name, value)| (name.clone(), value.clone())));
        for (name, value) in headers {
            all.insert(*name, value.clone());
        }
        let connecting = timeout(Duration::from_secs(10), TcpStream::connect((host.as_str(), *port))).await;
        let stream = connecting.map_err(|_| "it doesn't answer")?.map_err(|error| error.to_string())?;
        let _ = stream.set_nodelay(true);
        let connection = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await;
        let (mut sender, connection) = connection.map_err(|error| error.to_string())?;
        // How it ends shows in the answer
        tokio::spawn(connection);
        let response = sender.send_request(request).await.map_err(|error| error.to_string())?;
        Ok(Answer::new(response))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_into_the_headers() {
        let parse = |line: &str| Message::parse(line.as_bytes());
        for wrong in ["", "x", "5", "[]", "{", "\u{FEFF}"] {
            assert!(parse(wrong).is_none(), "{wrong}");
        }
        let request = parse(" {\"id\":\"a\",\"method\":\"initialize\"}\r\n").unwrap();
        assert_eq!((request.id, request.is_initialize, request.headers.len()), (Some("a".into()), true, 0));
        assert_eq!(&*request.line, b"{\"id\":\"a\",\"method\":\"initialize\"}");
        // An answer to Smithbox gets none itself
        assert_eq!(parse(r#"{"id":1,"result":{}}"#).unwrap().id, None);

        let newest = |method: &str, rest: &str| {
            let line = format!(r#"{{"id":1,"method":"{method}","params":{{"_meta":{{"{VERSION_KEY}":"v"}}{rest}}}}}"#);
            let headers = parse(&line).unwrap().headers;
            headers.iter().map(|(_, value)| value.to_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(newest("tools/list", r#","name":"x""#), ["v", "tools/list"]);
        assert_eq!(newest("tools/call", r#","name":"x y""#), ["v", "tools/call", "x y"]);
        assert_eq!(newest("prompts/get", r#","name":" ä""#), ["v", "prompts/get", "=?base64?IMOk?="]);
        assert_eq!(newest("resources/read", r#","uri":"smithbox://a""#), ["v", "resources/read", "smithbox://a"]);
    }
}
