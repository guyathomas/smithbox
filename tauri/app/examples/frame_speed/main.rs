//! Measures how fast pictures get from the graphics card to the page (tauri/docs/map-renderer.md §1.3). It draws a scene
//! about as heavy as a map, turns the camera by itself, and saves what it found in a file beside the program.
//!
//! `frame_speed`                              opens the window
//! `frame_speed --serve 1432 [--objects 200]` serves the page to a browser instead, to work on it
//!
//! Build the page first: `pnpm build:e2e` in tauri/ui. Measure a release build: `cargo build -p app --release --example
//! frame_speed`. `--serve` needs one with debug assertions, because in others the socket takes only the program's own
//! windows.

// Closing the console that Windows opens would end the program before it has saved anything
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(missing_frame_speed_page)]
compile_error!("Build the Frame Speed UI first with `pnpm --dir ui build:e2e` in tauri/.");

mod commands;
#[path = "../../src/cursor.rs"]
mod cursor;
mod mixed;
#[path = "../../src/commands.rs"]
mod page;
mod scene;
mod tables;

use std::env;
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

use sb_contract::{Host, Registry, Shared};
use sb_core::app_host::{crash, log};
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{App, DynRuntime, WebviewUrl, WebviewWindowBuilder};

const PAGE: &str = "frame-speed.html";
/// As in the program (`src/window.rs`)
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
    LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets --autoplay-policy=no-user-gesture-required";
/// As if a later version of WebView2 had these checks on, whatever the program asks for. The permission must be enough.
const STRICT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
    --enable-features=LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets,\
    msWebViewAllowLocalNetworkAccessChecks --autoplay-policy=no-user-gesture-required";

fn main() {
    log::init();
    crash::install(env!("CARGO_PKG_VERSION"), |title, text| {
        let text = format!("{title}\n{text}\n");
        eprintln!("{text}");
        let _ = commands::save("Smithbox-Frame-Speed-error.txt", &text);
    });
    let args: Vec<String> = env::args().skip(1).collect();
    let option = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)?.parse().ok());

    // Not the whole program, so that it touches none of the user's settings
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    sb_render::register(&mut registry);
    registry.module("app/frame-speed", commands::register);
    let host = Host::new(Shared::default(), registry);
    *host.shared.get::<commands::Program>().objects.lock() = option("--objects");

    match option("--serve") {
        Some(port) => serve(&host, port),
        None => show(&host),
    }
}

fn serve(host: &Arc<Host>, port: u32) {
    let listener = TcpListener::bind(("127.0.0.1", port as u16)).expect("the port is free");
    println!("http://127.0.0.1:{port}/{PAGE}");
    headless::server::serve(host, &listener, Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/dist-e2e")));
}

fn show(host: &Arc<Host>) {
    let page = Arc::new(page::Page::default());
    let program = host.shared.get::<commands::Program>();
    host.subscribe(page.clone());
    tauri::Builder::default()
        .runtime(tauri_runtime_wry::Wry::default())
        .manage(host.clone())
        .manage(page)
        .on_page_load(cursor::page_load)
        .invoke_handler(tauri::generate_handler![page::call, page::bytes, page::events, cursor::viewport_cursor])
        .setup(move |app| {
            window(app, "main", PAGE, BROWSER_ARGS, None).maximized(true).build()?;
            // Two web views with other arguments can't share a folder
            let folder = env::temp_dir().join("smithbox-frame-speed");
            let strict = format!("{PAGE}#strict");
            let strict = window(app, "strict", &strict, STRICT_ARGS, Some(program.clone())).visible(false);
            if let Err(error) = strict.data_directory(folder).build() {
                program.tell(format!("the second window can't be opened: {error}"));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            cursor::window_event(window, event);
            // The hidden one would keep the program open
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                std::process::exit(0);
            }
        })
        .run(tauri::generate_context!("examples/frame_speed/tauri.conf.json"))
        .expect("the window can be opened");
}

/// `counted` is told how often the window's browser asks for a permission
fn window<'a>(
    app: &'a App,
    label: &str,
    page: &str,
    browser_args: &str,
    counted: Option<Arc<commands::Program>>,
) -> WebviewWindowBuilder<'a, DynRuntime, App> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title("Smithbox - speed of the 3D view")
        .inner_size(1600.0, 900.0)
        .additional_browser_args(browser_args)
        .on_permission_request(move |_, kind| match kind {
            PermissionKind::Other => {
                if let Some(program) = &counted {
                    program.asked.fetch_add(1, Relaxed);
                }
                PermissionResponse::Allow
            }
            _ => PermissionResponse::Default,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings() {
        sb_contract::assert_bindings("app/frame-speed", commands::register);
    }
}
