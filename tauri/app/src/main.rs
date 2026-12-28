#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(all(feature = "built-page", missing_desktop_page))]
compile_error!("Build the desktop UI first with `pnpm --dir ui build` in tauri/.");

mod commands;
mod cursor;
#[cfg(target_os = "macos")]
mod menu;
mod placement;
mod platform;
mod watchdog;
mod window;

use std::sync::Arc;
use std::{env, process};

use sb_contract::Shared;
use sb_core::app_host::{self, crash, log, page};
use sb_servers::mcp_host;
use tauri::{AppHandle, RunEvent, WindowEvent};

use crate::window::CurrentWindow;

fn main() {
    let version = env!("CARGO_PKG_VERSION");
    log::init();
    crash::install(version, platform::show_error);
    if let Some(code) = mcp_host::capture(env::args_os().skip(1), version, headless::host) {
        process::exit(code.into());
    }
    if let Some(code) = headless::capture_models(env::args_os().skip(1), headless::host) {
        process::exit(code.into());
    }

    let shared = Shared::default();
    sb_release::updater::provide(&shared, sb_release::github::GitHub);
    sb_settings::load_all(&shared);
    let host = headless::host(shared);
    let page = Arc::new(commands::Page::default());
    host.subscribe(page.clone());

    let builder = tauri::Builder::default()
        .runtime(tauri_runtime_wry::Wry::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(host.clone())
        .manage(page)
        .manage(CurrentWindow::default())
        .on_window_event(cursor::window_event)
        .on_page_load(cursor::page_load)
        .invoke_handler(tauri::generate_handler![
            commands::call,
            commands::bytes,
            commands::events,
            cursor::viewport_cursor
        ]);
    #[cfg(target_os = "macos")]
    let builder = menu::add(builder, &host);

    let start_host = host.clone();
    let app = builder
        .setup(move |app| {
            platform::provide(app.handle(), &start_host);
            window::follow_title(app.handle(), &start_host);
            app_host::start(&start_host, version);
            mcp_host::start(&start_host, version);
            sb_servers::soapstone::start(&start_host);
            window::open(app.handle(), &start_host)?;
            watchdog::start(app.handle(), &start_host)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the window can be opened");

    app.run(move |app: &AppHandle, event| match event {
        RunEvent::WindowEvent { event: WindowEvent::CloseRequested { api, .. }, .. } => {
            api.prevent_close();
            page::request_close(&host);
        }
        // After `app/exit` no project is open any more. The system can also end the program without a question
        RunEvent::Exit => {
            placement::remember(app, &host);
            app_host::save_state(&host.shared);
            crash::recover_unsaved(&host);
        }
        _ => {}
    });
}
