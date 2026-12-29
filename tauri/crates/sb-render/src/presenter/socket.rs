//! The way of the pictures to the page: a WebSocket on this computer, which is three times as fast as Tauri's own ways
//! (tauri/docs/architecture/viewport.md). Any web page the user has open could try to connect, so it takes only the
//! program's own pages, and those that know a word that is made at each start.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use sb_core::app_host::crash::guarded;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

use super::protocol::FrameRequest;
use super::viewport::{Connection, FramePresenter};
use super::{ViewportId, Viewports};

/// To connect and say who it is
const PATIENCE: Duration = Duration::from_secs(5);
/// To take a part of a picture. A page that hangs for a few times as long has to connect again: the system can take a little
/// itself, and then the time begins anew
const STALLED: Duration = Duration::from_secs(10);
const MAX_CONNECTIONS: usize = 64;
/// Of a message from the page
const MAX_MESSAGE: usize = 1 << 20;

/// What the page needs to connect
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct SocketAddress {
    pub port: u16,
    pub token: String,
}

/// The first message of the page
#[derive(Debug, Serialize, Deserialize, TS)]
pub struct Hello {
    pub token: String,
    pub viewport: ViewportId,
    /// The page had the viewport before. Then it doesn't take it from another one.
    pub again: bool,
}

struct Server {
    viewports: Weak<Viewports>,
    token: String,
    connections: AtomicUsize,
}

/// Starts to listen. It goes on until the program ends.
pub fn listen(viewports: &Arc<Viewports>) -> io::Result<SocketAddress> {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    let port = listener.local_addr()?.port();
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let viewports = Arc::downgrade(viewports);
    let server = Arc::new(Server { viewports, token: token.clone(), connections: AtomicUsize::new(0) });
    thread::Builder::new().name("viewport socket".to_owned()).spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => server.clone().accept(stream),
                // Such as too many open files. It would come again at once
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
    })?;
    Ok(SocketAddress { port, token })
}

impl Server {
    fn accept(self: Arc<Self>, stream: TcpStream) {
        if self.connections.fetch_add(1, SeqCst) >= MAX_CONNECTIONS {
            self.connections.fetch_sub(1, SeqCst);
            return;
        }
        let server = self.clone();
        let work = move || {
            guarded(|| {
                if let Err(error) = server.serve(stream) {
                    tracing::debug!("A connection to a viewport ended: {error}");
                }
            });
            server.connections.fetch_sub(1, SeqCst);
        };
        if thread::Builder::new().name("viewport page".to_owned()).spawn(work).is_err() {
            self.connections.fetch_sub(1, SeqCst);
        }
    }

    fn serve(&self, stream: TcpStream) -> Result<(), String> {
        let text = |error: io::Error| error.to_string();
        stream.set_nodelay(true).map_err(text)?;
        stream.set_write_timeout(Some(STALLED)).map_err(text)?;
        let writer = stream.try_clone().map_err(text)?;
        let stream = Page { stream, until: Some(Instant::now() + PATIENCE) };
        let limits = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
        let check = |request: &Request, response: Response| self.check(request, response);
        let socket = tungstenite::accept_hdr_with_config(stream, check, Some(limits));
        let mut socket = socket.map_err(|error| error.to_string())?;

        let hello: Hello = read(&mut socket)?.ok_or("closed before it said anything")?;
        if hello.token != self.token {
            return Err("a wrong token".to_owned());
        }
        let viewport = self.viewports.upgrade().and_then(|viewports| viewports.get(hello.viewport));
        let viewport = viewport.ok_or("there is no such viewport")?;
        // From here on it may be at rest for as long as it likes
        socket.get_mut().until = None;
        socket.get_ref().stream.set_read_timeout(None).map_err(text)?;
        let presenter = Arc::new(SocketPresenter(writer));
        let connection = if hello.again { viewport.reconnect(presenter) } else { Some(viewport.connect(presenter)) };
        let connection = connection.ok_or("another page has the viewport")?;
        // It is not to be kept open by its page
        drop(viewport);
        let result = pass_on(&mut socket, &connection);
        connection.close();
        result
    }

    /// The browser says itself which page wants to connect, and no page can change that
    #[allow(clippy::result_large_err)] // The type is that of tungstenite
    fn check(&self, request: &Request, response: Response) -> Result<Response, ErrorResponse> {
        let origin = request.headers().get("origin").and_then(|origin| origin.to_str().ok()).unwrap_or_default();
        if is_own_page(origin) {
            return Ok(response);
        }
        tracing::warn!("The page {origin} tried to connect to a viewport");
        let mut refusal = ErrorResponse::new(None);
        *refusal.status_mut() = StatusCode::FORBIDDEN;
        Err(refusal)
    }
}

/// The pages of the program: on Windows, on the others, and while developing those of Vite or `headless`
fn is_own_page(origin: &str) -> bool {
    let is_local = || origin.strip_prefix("http://127.0.0.1:").is_some_and(|port| port.parse::<u16>().is_ok());
    matches!(origin, "http://tauri.localhost" | "tauri://localhost") || (cfg!(debug_assertions) && is_local())
}

/// A connection whose reads all end at a set time. The time limit of a socket begins anew with each read, so a page that
/// says a little now and then could keep its place for ever.
struct Page {
    stream: TcpStream,
    until: Option<Instant>,
}

impl Read for Page {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if let Some(until) = self.until {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
        }
        self.stream.read(buffer)
    }
}

impl Write for Page {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn pass_on(socket: &mut WebSocket<Page>, connection: &Connection) -> Result<(), String> {
    while let Some(request) = read::<FrameRequest>(socket)? {
        if !connection.request(request) {
            return Err("another page has the viewport, or it was closed".to_owned());
        }
    }
    Ok(())
}

/// The next message, or `None` at the end
fn read<T: for<'a> Deserialize<'a>>(socket: &mut WebSocket<Page>) -> Result<Option<T>, String> {
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => return serde_json::from_str(&text).map(Some).map_err(|error| error.to_string()),
            Ok(Message::Close(_)) | Err(tungstenite::Error::ConnectionClosed) => return Ok(None),
            Ok(_) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// What comes before a binary message. Browsers end the connection if the length isn't in the shortest form (RFC 6455, 5.2).
fn message_start(length: usize) -> Vec<u8> {
    const BINARY_AND_LAST: u8 = 0x82;
    match (u8::try_from(length), u16::try_from(length)) {
        (Ok(length @ ..=125), _) => vec![BINARY_AND_LAST, length],
        (_, Ok(length)) => [&[BINARY_AND_LAST, 126][..], &length.to_be_bytes()].concat(),
        _ => [&[BINARY_AND_LAST, 127][..], &(length as u64).to_be_bytes()].concat(),
    }
}

/// Writes past tungstenite, which would copy each picture once more. What a server sends isn't masked, so a message is a
/// few bytes and then the data itself.
struct SocketPresenter(TcpStream);

impl FramePresenter for SocketPresenter {
    fn present(&self, header: &[u8], pixels: &[u8]) -> io::Result<()> {
        let mut start = message_start(header.len() + pixels.len());
        start.extend(header);
        let mut stream = &self.0;
        stream.write_all(&start)?;
        stream.write_all(pixels)
    }

    /// It also ends the thread that reads
    fn stop(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tungstenite, which the other tests read with, also takes longer forms
    #[test]
    fn lengths_have_their_shortest_form() {
        for (length, expected) in [
            (0, vec![0x82, 0]),
            (125, vec![0x82, 125]),
            (126, vec![0x82, 126, 0, 126]),
            (65_535, vec![0x82, 126, 255, 255]),
            (65_536, vec![0x82, 127, 0, 0, 0, 0, 0, 1, 0, 0]),
        ] {
            assert_eq!(message_start(length), expected, "{length}");
        }
    }

    #[test]
    fn only_own_pages_may_connect() {
        for origin in ["http://tauri.localhost", "tauri://localhost"] {
            assert!(is_own_page(origin), "{origin}");
        }
        assert_eq!(is_own_page("http://127.0.0.1:5173"), cfg!(debug_assertions));
        for origin in [
            "",
            "null",
            "https://example.com",
            "http://tauri.localhost.example.com",
            "http://127.0.0.1",
            "http://127.0.0.1:80.example.com",
            "http://127.0.0.1:5173@example.com",
            "http://localhost:5173",
        ] {
            assert!(!is_own_page(origin), "{origin}");
        }
    }
}
