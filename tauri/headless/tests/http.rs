use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;

use sb_contract::{assert_bindings, Host, Registry, Shared};
use serde_json::{json, Value};

#[test]
fn bindings() {
    assert_bindings("headless/demo", headless::demo::register);
}

#[test]
fn every_crate_registers_without_a_clash() {
    let host = headless::host(Shared::default());
    assert!(host.registry().commands().count() > 0);
}

fn start() -> SocketAddr {
    let mut registry = Registry::default();
    headless::register(&mut registry);
    registry.module("headless/demo", headless::demo::register);
    let host = Host::new(Shared::default(), registry);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || headless::server::serve(&host, &listener, Path::new(env!("CARGO_MANIFEST_DIR"))));
    address
}

/// The status and the body.
fn send(address: SocketAddr, head: &str, body: &str) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let status = String::from_utf8_lossy(&answer[9..12]).parse().unwrap();
    (status, answer[end + 4..].to_vec())
}

fn call(address: SocketAddr, call: Value) -> (u16, Value) {
    let (status, body) = send(address, "POST /api/call HTTP/1.1\r\nHost: localhost", &call.to_string());
    (status, serde_json::from_slice(&body).unwrap())
}

#[test]
fn commands_events_and_bytes() {
    let address = start();
    let mut events = BufReader::new(TcpStream::connect(address).unwrap());
    write!(events.get_mut(), "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
    let mut line = String::new();
    while line != "\r\n" {
        line.clear();
        events.read_line(&mut line).unwrap();
    }
    let mut next_event = || loop {
        let mut line = String::new();
        events.read_line(&mut line).unwrap();
        if let Some(event) = line.strip_prefix("data: ") {
            return serde_json::from_str::<Value>(event).unwrap();
        }
    };

    let (_, task) = call(address, json!({ "name": "test/open", "args": 5 }));
    while next_event()["state"] != "Done" {}
    let (_, result) = call(address, json!({ "name": "task/result", "args": { "task": task } }));
    let project = &result["result"];

    let (status, _) = call(address, json!({ "name": "test/set-number", "project": project, "args": { "text": "12" } }));
    assert_eq!(status, 200);
    let event = next_event();
    assert_eq!((&event["kind"], &event["project"]), (&json!("doc-changed"), project));
    let (_, number) = call(address, json!({ "name": "test/number", "project": project }));
    assert_eq!((&number["text"], &number["version"]), (&json!("12"), &event["version"]));

    let (status, error) =
        call(address, json!({ "name": "test/set-number", "project": project, "args": { "text": "x" } }));
    assert_eq!((status, &error["code"]), (422, &json!("Invalid")));

    let bytes = json!({ "name": "test/bytes", "project": project, "args": 3 }).to_string();
    let head = "POST /api/bytes HTTP/1.1\r\nHost: localhost";
    assert_eq!(send(address, head, &bytes), (200, vec![0, 1, 2]));
    assert_eq!(send(address, head, r#"{"name":"test/opened"}"#).0, 422, "JSON isn't bytes");
}

#[test]
fn only_this_machine_and_only_the_folder() {
    let address = start();
    let get = |path: &str, more: &str| send(address, &format!("GET {path} HTTP/1.1\r\nHost: localhost{more}"), "").0;
    assert_eq!(get("/Cargo.toml", ""), 200);
    assert_eq!(get("/Cargo.toml?v=1", "\r\nOrigin: http://localhost:5173"), 200);
    assert_eq!(get("/nothing.js", ""), 404);
    assert_eq!(get("/../Cargo.toml", ""), 404);
    assert_eq!(get("//etc/passwd", ""), 404);
    assert_eq!(get("/Cargo.toml", "\r\nOrigin: https://example.com"), 403);
    assert_eq!(send(address, "GET /Cargo.toml HTTP/1.1\r\nHost: example.com", "").0, 403);
    assert_eq!(send(address, "PUT /Cargo.toml HTTP/1.1\r\nHost: localhost", "").0, 405);
}
