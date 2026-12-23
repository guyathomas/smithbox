#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod window;

use std::sync::Arc;

use sb_contract::Shared;

fn main() {
    let host = headless::host(Shared::default());
    let page = Arc::new(commands::Page::default());
    host.subscribe(page.clone());

    tauri::Builder::default()
        .runtime(tauri_runtime_wry::Wry::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(host)
        .manage(page)
        .invoke_handler(tauri::generate_handler![commands::call, commands::bytes, commands::events])
        .setup(|app| Ok(window::open(app)?))
        .run(tauri::generate_context!())
        .expect("the window can be opened");
}
