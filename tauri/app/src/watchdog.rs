//! Brings back a page that died or hangs (tauri/docs/architecture/backend.md §6). When to do what is decided in
//! `sb_core::app_host::page`; here it is done.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use sb_contract::Host;
use sb_core::app_host::crash::guarded;
use sb_core::app_host::page::{ask_to_close, last_beat, Remedy, Watchdog};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::placement;
use crate::window::{self, current};

const INTERVAL: Duration = Duration::from_secs(2);

/// A process of the web view ended.
#[derive(Debug, Clone, Copy)]
pub struct Failed {
    /// The whole web view is gone, not only the page.
    pub gone: bool,
}

/// Where the web view reports it. Only on Windows it does.
pub struct Failures(#[cfg_attr(not(windows), allow(dead_code))] pub SyncSender<Failed>);

pub fn start(app: &AppHandle, host: &Arc<Host>) -> io::Result<()> {
    let (send, failures) = mpsc::sync_channel(16);
    app.manage(Failures(send));
    if let Some(window) = current(app) {
        report_failures(&window);
    }
    let (app, host) = (app.clone(), host.clone());
    thread::Builder::new().name("watchdog".to_owned()).spawn(move || run(&app, &host, &failures))?;
    Ok(())
}

fn run(app: &AppHandle, host: &Arc<Host>, failures: &Receiver<Failed>) {
    let mut dog = Watchdog::new(Instant::now());
    loop {
        let failed = match failures.recv_timeout(INTERVAL) {
            Ok(failed) => Some(failed),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        guarded(|| {
            placement::remember(app, host);
            look(app, host, &mut dog, failed);
        });
    }
}

fn look(app: &AppHandle, host: &Arc<Host>, dog: &mut Watchdog, failed: Option<Failed>) {
    let Some(window) = current(app) else { return };
    let remedy = match failed {
        Some(failed) => {
            tracing::error!("The page's process ended");
            dog.failed(Instant::now(), failed.gone)
        }
        None => {
            let hidden = window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(true);
            let Some(remedy) = dog.check(Instant::now(), last_beat(&host.shared), hidden) else { return };
            // Its messages may only be waiting behind something else
            if answers(&window) {
                return dog.is_alive(Instant::now());
            }
            tracing::error!("The page doesn't answer any more");
            remedy
        }
    };
    let result = match remedy {
        Remedy::Reload => window.reload(),
        Remedy::Recreate => window::replace(app, host, &window),
        Remedy::Ask => {
            ask_to_close(host, true);
            Ok(())
        }
    };
    if let Err(error) = result {
        tracing::error!("The page couldn't be brought back ({remedy:?}): {error}");
    }
}

/// Whether the page still runs scripts.
fn answers(window: &WebviewWindow) -> bool {
    let (send, answer) = mpsc::channel();
    let asked = window.eval_with_callback("1", move |_| {
        let _ = send.send(());
    });
    asked.is_ok() && answer.recv_timeout(Duration::from_secs(3)).is_ok()
}

#[cfg(not(windows))]
pub fn report_failures(_: &WebviewWindow) {}

#[cfg(windows)]
pub fn report_failures(window: &WebviewWindow) {
    use tauri_runtime_wry::WebviewWryExt;

    let Some(failures) = window.try_state::<Failures>().map(|failures| failures.0.clone()) else { return };
    let result = window.with_wry_webview(move |webview| {
        let handler = failure_handler(failures);
        // SAFETY: this runs on the thread of the web view, which keeps the handler.
        let added = unsafe {
            let mut token = 0;
            webview.controller().CoreWebView2().and_then(|view| view.add_ProcessFailed(&handler, &mut token))
        };
        if let Err(error) = added {
            tracing::warn!("The end of the page's process won't be noticed at once: {error}");
        }
    });
    if let Err(error) = result {
        tracing::warn!("The end of the page's process won't be noticed at once: {error}");
    }
}

#[cfg(windows)]
fn failure_handler(
    failures: SyncSender<Failed>,
) -> webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ProcessFailedEventHandler {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };

    webview2_com::ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(args) = args {
            // SAFETY: the arguments live as long as this call, and `kind` is a place to write to.
            unsafe { args.ProcessFailedKind(&mut kind)? };
        }
        // The others, such as the graphics process, start again by themselves. One that hangs is found by its silence
        let gone = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
        if gone || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            // When it is full, one is on its way already
            let _ = failures.try_send(Failed { gone });
        }
        Ok(())
    }))
}
