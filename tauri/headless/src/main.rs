use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;

use headless::{demo, server};
use sb_contract::{Host, Registry, Shared};

const USAGE: &str = "headless [--port 1430] [--ui <folder>] [--demo]
  --port   where to listen on 127.0.0.1; 0 takes a free one
  --ui     the built page, by default tauri/ui/dist
  --demo   adds the commands of the browser tests (test/...)";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut port = 1430;
    let mut ui = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/dist"));
    let mut registry = Registry::default();
    headless::register(&mut registry);

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().and_then(|port| port.parse().ok()).ok_or(USAGE)?,
            "--ui" => ui = args.next().ok_or(USAGE)?.into(),
            "--demo" => registry.module("headless/demo", demo::register),
            _ => return Err(USAGE.to_owned()),
        }
    }

    let host = Host::new(Shared::default(), registry);
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|error| format!("Port {port}: {error}"))?;
    println!("http://{}", listener.local_addr().map_err(|error| error.to_string())?);
    server::serve(&host, &listener, &ui);
    Ok(())
}
