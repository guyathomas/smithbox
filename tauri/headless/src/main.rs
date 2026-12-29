use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs, process};

use headless::{demo, platform, server};
use sb_contract::{Host, Registry, Shared};
use sb_core::app_host::{self, crash, log};
use sb_servers::mcp_host;

const USAGE: &str = "headless [--port 1430] [--ui <folder>] [--data <folder>] [--demo]
  --port   where to listen on 127.0.0.1; 0 takes a free one
  --ui     the built page, by default tauri/ui/dist
  --data   settings and the list of projects, instead of those of the user
  --demo   adds the commands of the browser tests (test/...). Without --data they get a new, empty folder";

fn main() -> ExitCode {
    log::init();
    crash::install(env!("CARGO_PKG_VERSION"), |title, text| eprintln!("{title}\n{text}"));
    if let Some(code) = mcp_host::capture(env::args_os().skip(1), env!("CARGO_PKG_VERSION"), headless::host) {
        return ExitCode::from(code);
    }
    if let Some(code) = headless::capture_models(env::args_os().skip(1), headless::host) {
        return ExitCode::from(code);
    }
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
    let mut data = None;
    let mut is_demo = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().and_then(|port| port.parse().ok()).ok_or(USAGE)?,
            "--ui" => ui = args.next().ok_or(USAGE)?.into(),
            "--data" => data = Some(PathBuf::from(args.next().ok_or(USAGE)?)),
            "--demo" => is_demo = true,
            _ => return Err(USAGE.to_owned()),
        }
    }

    // Tests must never write into the settings of the user
    if is_demo && data.is_none() {
        data = Some(env::temp_dir().join(format!("smithbox-demo-{}", process::id())));
    }
    if let Some(data) = data {
        fs::create_dir_all(&data).map_err(|error| format!("{}: {error}", data.display()))?;
        // No other thread runs yet
        env::set_var("SMITHBOX_APP_DATA", data);
    }

    let mut registry = Registry::default();
    headless::register(&mut registry);
    let shared = Shared::default();
    if is_demo {
        registry.module("headless/demo", demo::register);
        registry.module("headless/platform", platform::register);
        platform::provide(&shared);
    }
    sb_settings::load_all(&shared);
    let host = Host::new(shared, registry);
    app_host::start(&host, env!("CARGO_PKG_VERSION"));
    mcp_host::start(&host, env!("CARGO_PKG_VERSION"));
    sb_servers::soapstone::start(&host);

    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|error| format!("Port {port}: {error}"))?;
    println!("http://{}", listener.local_addr().map_err(|error| error.to_string())?);
    server::serve(&host, &listener, &ui);
    Ok(())
}
