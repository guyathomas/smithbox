//! The main window (tauri/docs/architecture/ui.md §3, viewport.md §9).

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::event::ProjectsChanged;
use sb_contract::{Event, Host};
use sb_core::app_host::Version;
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::{placement, watchdog};

/// The first ones are what wry sets by itself, which setting any replaces. The last two are Chromium's checks that would
/// keep the page from the socket for frames on 127.0.0.1.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
    LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets --autoplay-policy=no-user-gesture-required";

/// The label of the window, which is another one after it was replaced, and its title.
#[derive(Default)]
pub struct CurrentWindow {
    label: Mutex<String>,
    title: Mutex<Option<String>>,
}

pub fn current(app: &AppHandle) -> Option<WebviewWindow> {
    let label = app.state::<CurrentWindow>().label.lock().clone();
    app.get_webview_window(&label)
}

/// Shows the selected project in the title. Call it before a project can be opened.
pub fn follow_title(app: &AppHandle, host: &Host) {
    let (app, shared) = (app.clone(), host.shared.clone());
    host.subscribe(Arc::new(move |event: &Event| {
        if let Event::ProjectsChanged(changed) = event {
            let title = title(changed, &shared.get::<Version>().0);
            app.state::<CurrentWindow>().title.lock().clone_from(&Some(title.clone()));
            if let Some(window) = current(&app) {
                let _ = window.set_title(&title);
            }
        }
    }));
}

fn title(projects: &ProjectsChanged, version: &str) -> String {
    let selected = projects.open.iter().find(|open| Some(open.id) == projects.selected);
    format!("{} - {version}", selected.map_or("Smithbox", |open| &open.name))
}

pub fn open(app: &AppHandle, host: &Host) -> tauri::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let number = NEXT.fetch_add(1, Relaxed);
    let label = if number == 1 { "main".to_owned() } else { format!("main-{number}") };
    let title = app.state::<CurrentWindow>().title.lock().clone();
    let title = title.unwrap_or_else(|| format!("Smithbox - {}", host.shared.get::<Version>().0));

    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(1600.0, 900.0)
        .min_inner_size(640.0, 400.0)
        // Until it is in its place
        .visible(false)
        // On Windows it would keep the page from getting any drag at all
        .disable_drag_drop_handler()
        // The page has its own shortcuts for what the browser would do with F5, Ctrl+F or Ctrl+P
        .browser_accelerator_keys(false)
        .additional_browser_args(BROWSER_ARGS)
        .on_navigation(is_own_page)
        // Only the own page is ever shown, so it is the one that asks. The permission for 127.0.0.1 is too new to have
        // a kind of its own
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Other => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .build()?;
    // Without a place it is still a window
    if let Err(error) = placement::apply(&window, host) {
        tracing::warn!("The window couldn't be put where it was: {error}");
    }
    *app.state::<CurrentWindow>().label.lock() = label;
    window.maximize()?;
    window.show()
}

/// Makes a new window with a new web view in place of one that is dead. Not on the main thread.
pub fn replace(app: &AppHandle, host: &Host, old: &WebviewWindow) -> tauri::Result<()> {
    // The program ends with its last window, so the new one comes first
    open(app, host)?;
    if let Some(window) = current(app) {
        watchdog::report_failures(&window);
    }
    old.destroy()
}

fn is_own_page(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        _ if url.host_str() == Some("tauri.localhost") => true,
        _ => tauri::is_dev() && url.host_str() == Some("127.0.0.1"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_other_page_is_shown() {
        let own = |url: &str| is_own_page(&url.parse().unwrap());
        assert!(own("tauri://localhost/index.html"));
        assert!(own("http://tauri.localhost/"));
        assert!(!own("https://example.com/"));
        assert!(!own("https://tauri.localhost.example.com/"));
    }
}
