//! A small HTTP server for one user on this machine: no TLS, one request per connection.
//!
//! `POST /api/call` and `/api/bytes` take a [`Call`] and answer with its result, or with status 422 and an `AppError`.
//! `GET /api/events` is a stream of Server-Sent Events. Everything else is a file of the page.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sb_contract::{Answer, AppError, Call, Event, Host};

const MAX_HEAD: u64 = 64 * 1024;
const MAX_BODY: u64 = 256 * 1024 * 1024;

type Clients = Arc<Mutex<Vec<Sender<String>>>>;

/// Answers requests until the program ends.
pub fn serve(host: &Arc<Host>, listener: &TcpListener, ui: &Path) {
    let clients = Clients::default();
    let to = clients.clone();
    host.subscribe(Arc::new(move |event: &Event| {
        if let (Ok(text), Ok(mut clients)) = (serde_json::to_string(event), to.lock()) {
            clients.retain(|client| client.send(text.clone()).is_ok());
        }
    }));
    for stream in listener.incoming().flatten() {
        let (host, clients, ui) = (host.clone(), clients.clone(), ui.to_owned());
        std::thread::spawn(move || {
            // An error here only means that the browser is gone
            let _ = answer(&host, &clients, &ui, stream);
        });
    }
}

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

fn answer(host: &Arc<Host>, clients: &Clients, ui: &Path, stream: TcpStream) -> io::Result<()> {
    let mut reader = BufReader::new(&stream);
    let request = match read_request(&mut reader)? {
        Ok(request) => request,
        Err(status) => return respond(&stream, status, "text/plain", status.as_bytes()),
    };
    match (request.method.as_str(), request.path.as_str()) {
        ("POST", "/api/call" | "/api/bytes") => {
            let answer = serde_json::from_slice::<Call>(&request.body).map_err(AppError::from);
            let answer = answer.and_then(|call| host.call(call));
            let result = match request.path.as_str() {
                "/api/bytes" => answer.and_then(Answer::into_bytes).map(|bytes| (BYTES, bytes)),
                _ => answer.and_then(Answer::into_json).map(|text| (JSON, text.into_bytes())),
            };
            match result {
                Ok((mime, body)) => respond(&stream, "200 OK", mime, &body),
                Err(error) => respond(&stream, "422 Unprocessable Content", JSON, &serde_json::to_vec(&error)?),
            }
        }
        ("GET", "/api/events") => send_events(clients, &stream),
        ("GET", path) => match page_file(ui, path).and_then(|path| Some((mime(&path), std::fs::read(&path).ok()?))) {
            Some((mime, bytes)) => respond(&stream, "200 OK", mime, &bytes),
            None => respond(&stream, "404 Not Found", "text/plain", b"Not found. Was the page built (pnpm build)?"),
        },
        _ => respond(&stream, "405 Method Not Allowed", "text/plain", b""),
    }
}

/// The inner error is the status to refuse the request with.
fn read_request(reader: &mut impl BufRead) -> io::Result<Result<Request, &'static str>> {
    let mut head = reader.by_ref().take(MAX_HEAD);
    let mut line = String::new();
    head.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else { return Ok(Err("400 Bad Request")) };
    let (method, path) = (method.to_owned(), path.split('?').next().unwrap_or_default().to_owned());

    let (mut length, mut local, mut foreign) = (0, false, false);
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            return Ok(Err("400 Bad Request"));
        }
        let Some((name, value)) = line.trim_end().split_once(':') else { break };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap_or(u64::MAX),
            "host" => local = is_local(value),
            // Another site in the same browser must not call commands. Answered after the whole head: a client that is still
            // sending when the connection closes may never see why
            "origin" => foreign |= !value.strip_prefix("http://").is_some_and(is_local),
            _ => {}
        }
    }
    if !local || foreign {
        return Ok(Err("403 Forbidden"));
    }
    if length > MAX_BODY {
        return Ok(Err("413 Content Too Large"));
    }
    let mut body = Vec::new();
    reader.take(length).read_to_end(&mut body)?;
    Ok(Ok(Request { method, path, body }))
}

/// A name that leads here only because someone's DNS says so doesn't count.
fn is_local(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    name == "127.0.0.1" || name == "localhost"
}

const JSON: &str = "application/json";
const BYTES: &str = "application/octet-stream";

fn respond(mut stream: &TcpStream, status: &str, mime: &str, body: &[u8]) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

fn send_events(clients: &Clients, mut stream: &TcpStream) -> io::Result<()> {
    let (sender, receiver) = channel();
    if let Ok(mut clients) = clients.lock() {
        clients.push(sender);
    }
    // The page may count on every event after this answer
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
    )?;
    loop {
        match receiver.recv_timeout(Duration::from_secs(10)) {
            Ok(event) => write!(stream, "data: {event}\n\n")?,
            // A comment, to notice when the browser is gone
            Err(RecvTimeoutError::Timeout) => stream.write_all(b":\n\n")?,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// `None` for a path that leaves the folder.
fn page_file(ui: &Path, path: &str) -> Option<PathBuf> {
    let path = path.trim_start_matches('/');
    let path = Path::new(if path.is_empty() { "index.html" } else { path });
    path.components().all(|part| matches!(part, Component::Normal(_))).then(|| ui.join(path))
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "css" => "text/css",
        "json" | "map" => JSON,
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ttf" => "font/ttf",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => BYTES,
    }
}
