//! The menu bar of macOS. Tauri's own would end the program without a question about unsaved files.

use std::sync::Arc;

use sb_contract::Host;
use sb_core::app_host::page;
use sb_settings::Localization;
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::Builder;

const QUIT: &str = "quit";

pub fn add(builder: Builder, host: &Arc<Host>) -> Builder {
    let localization = host.shared.get::<Localization>();
    let host = host.clone();
    builder
        .enable_macos_default_menu(false)
        .menu(move |app| {
            let quit = MenuItemBuilder::with_id(QUIT, localization.get("APP_Quit")).accelerator("Cmd+Q").build(app)?;
            let program = SubmenuBuilder::new(app, "Smithbox")
                .about(None)
                .separator()
                .services()
                .separator()
                .hide()
                .hide_others()
                .show_all()
                .separator()
                .item(&quit)
                .build()?;
            // Without these, the keys for them do nothing in a text field. Undo and redo are left to the page
            let edit = SubmenuBuilder::new(app, localization.get("APP_Menu_Edit"))
                .cut()
                .copy()
                .paste()
                .select_all()
                .build()?;
            let window = SubmenuBuilder::new(app, localization.get("APP_Menu_Window"))
                .minimize()
                .maximize()
                .fullscreen()
                .build()?;
            MenuBuilder::new(app).items(&[&program, &edit, &window]).build()
        })
        .on_menu_event(move |_, event| {
            if event.id() == QUIT {
                page::request_close(&host);
            }
        })
}
