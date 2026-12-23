//! The main window (tauri/docs/architecture/ui.md §3, viewport.md §9).

use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{App, Url, WebviewUrl, WebviewWindowBuilder};

/// The first ones are what wry sets by itself, which setting any replaces. The last two are Chromium's checks that would
/// keep the page from the socket for frames on 127.0.0.1.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
    LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets --autoplay-policy=no-user-gesture-required";

pub fn open(app: &App) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title(format!("Smithbox - {}", app.package_info().version))
        .inner_size(1600.0, 900.0)
        .min_inner_size(640.0, 400.0)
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
    Ok(())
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
