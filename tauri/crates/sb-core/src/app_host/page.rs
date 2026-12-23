//! The page and the window it is in: whether the page still answers, and closing the program.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_contract::services::platform::{MessageOptions, Platform};
use sb_contract::*;
use sb_edit::wait_for_saves;
use sb_settings::Localization;

use super::crash::guarded;
use super::{files, projects, save_state, Projects};

/// Ends the program. A service of `app`; without it `app/exit` only closes the projects.
pub trait Window: Send + Sync {
    fn close(&self);
}

/// What the page last said.
#[derive(Clone, Default)]
pub(super) struct Heartbeat(Arc<Mutex<Option<Beat>>>);

#[derive(Debug, Clone, Copy)]
pub struct Beat {
    pub at: Instant,
    pub visible: bool,
}

impl Beat {
    /// Whether the page can be expected to answer. The browser slows the timers of a hidden page down to one a minute.
    pub fn is_recent(&self, now: Instant) -> bool {
        let longest = Duration::from_secs(if self.visible { 6 } else { 70 });
        now.saturating_duration_since(self.at) < longest
    }
}

impl Heartbeat {
    pub fn beat(&self, visible: bool) {
        *self.0.lock() = Some(Beat { at: Instant::now(), visible });
    }
}

/// When the page last said that it is there.
pub fn last_beat(shared: &Shared) -> Option<Beat> {
    *shared.get::<Heartbeat>().0.lock()
}

/// So long nothing may come from a page that can be seen. It says something every two seconds.
pub const SILENCE: Duration = Duration::from_secs(15);

/// Decides what to do about a page that doesn't answer any more. Ask it every second or two.
#[derive(Debug)]
pub struct Watchdog {
    /// How many remedies were tried.
    tried: usize,
    /// Silence before this doesn't count.
    since: Instant,
    asked: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    Reload,
    /// Make a new window with a new web view.
    Recreate,
    /// Ask the user, with a box of the system, whether to save everything.
    Ask,
}

impl Watchdog {
    pub fn new(now: Instant) -> Self {
        Self { tried: 0, since: now, asked: now }
    }

    /// `hidden`: the window is minimised or not shown.
    pub fn check(&mut self, now: Instant, last: Option<Beat>, hidden: bool) -> Option<Remedy> {
        // The computer slept
        if now - self.asked > Duration::from_secs(8) {
            self.since = now;
        }
        self.asked = now;
        // Before its first word nobody knows whether it would say anything
        if hidden || last.is_some_and(|beat| !beat.visible) || last.is_none() && self.tried == 0 {
            self.since = now;
            return None;
        }
        let heard = last.map(|beat| beat.at).filter(|at| *at > self.since);
        if heard.is_some() {
            self.tried = 0;
        }
        if now - heard.unwrap_or(self.since) < SILENCE {
            return None;
        }
        Some(self.next(now))
    }

    /// The page's process ended. `gone`: the whole web view did, so that there is nothing to reload.
    pub fn failed(&mut self, now: Instant, gone: bool) -> Remedy {
        if gone && self.tried == 0 {
            self.tried = 1;
        }
        self.next(now)
    }

    /// It does answer when asked in another way, so it is only busy.
    pub fn is_alive(&mut self, now: Instant) {
        self.tried = 0;
        self.since = now;
    }

    fn next(&mut self, now: Instant) -> Remedy {
        let remedy = [Remedy::Reload, Remedy::Recreate, Remedy::Ask][self.tried];
        self.tried = (self.tried + 1) % 3;
        self.since = now;
        remedy
    }
}

/// The user wants to close the window. The page asks about unsaved files; if it doesn't answer, a box of the system does.
pub fn request_close(host: &Arc<Host>) {
    let answers = last_beat(&host.shared).is_some_and(|beat| beat.is_recent(Instant::now()));
    if answers {
        host.emit(Event::CloseRequested);
    } else {
        ask_to_close(host, false);
    }
}

/// Closes the program without the page, on a thread of its own. `unasked`: the page is gone, so the user is told so first.
pub fn ask_to_close(host: &Arc<Host>, unasked: bool) {
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, SeqCst) {
        return;
    }
    let host = host.clone();
    thread::spawn(move || {
        let result = guarded(|| ask(&host, unasked));
        ASKING.store(false, SeqCst);
        if let Some(Err(error)) = result {
            tracing::error!("Smithbox couldn't be closed: {error}");
        }
    });
}

fn ask(host: &Arc<Host>, unasked: bool) -> Result<()> {
    let cx = TaskContext::detached(host, None);
    let localization = host.shared.get::<Localization>();
    let platform = host.shared.service::<dyn Platform>();
    let confirm = |text: String, accept: &str, cancel: &str| match &platform {
        Some(platform) => platform.confirm(&MessageOptions {
            title: Some("Smithbox".to_owned()),
            text,
            accept: Some(localization.get(accept).to_owned()),
            cancel: Some(localization.get(cancel).to_owned()),
        }),
        None => Err(AppError::unsupported("There is nobody to ask")),
    };

    if unasked {
        let text = localization.get("APP_Page_Gone").to_owned();
        if !confirm(text, "APP_Close_Program", "APP_Keep_Waiting")? {
            return Ok(());
        }
    }
    let mut message = localization.get("UNSAVED_Message_Exit").to_owned();
    loop {
        let unsaved = unsaved(&cx)?;
        if unsaved.is_empty() {
            return exit(&cx, false);
        }
        let list = unsaved.join("\n");
        if confirm(format!("{message}\n\n{list}"), "UNSAVED_Action_Save_All", "APP_Do_Not_Save")? {
            for open in &host.shared.get::<Projects>().open {
                // What fails is logged, and still unsaved in the next round
                let _ = files::save_all(&cx.for_project(open.id));
            }
            message = localization.get("UNSAVED_Save_Incomplete").to_owned();
        } else if confirm(
            format!("{}\n\n{list}", localization.get("UNSAVED_Action_Discard_TT")),
            "UNSAVED_Action_Discard_Exit",
            "UNSAVED_Action_Cancel",
        )? {
            // Closing the first box isn't an answer, so nothing is dropped without this one
            return exit(&cx, true);
        } else {
            return Ok(());
        }
    }
}

/// The names of the unsaved files of all open projects, once no save is running.
fn unsaved(cx: &TaskContext) -> Result<Vec<String>> {
    let mut all = Vec::new();
    for open in &cx.shared().get::<Projects>().open {
        let of_project = cx.for_project(open.id);
        let files = wait_for_saves(&of_project).and_then(|()| of_project.read(|project| Ok(files::unsaved(project))));
        cx.check()?;
        match files {
            Ok(files) => all.extend(files.into_iter().map(|file| file.name)),
            // Closed in the meantime
            Err(error) if matches!(error.code, ErrorCode::NotFound | ErrorCode::Cancelled) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(all)
}

/// Closes all projects and then the program. `Refused` when something is unsaved, unless `discard`; nothing is closed then.
pub(super) fn exit(cx: &TaskContext, discard: bool) -> Result<()> {
    if !discard {
        let unsaved = unsaved(cx)?;
        if !unsaved.is_empty() {
            let localization = cx.shared().get::<Localization>();
            return Err(AppError::refused(localization.get("UNSAVED_Message_Exit")).with_details(unsaved.join("\n")));
        }
    }
    projects::close_all(cx, discard)?;
    save_state(cx.shared());
    if let Some(window) = cx.shared().service::<dyn Window>() {
        window.close();
    }
    Ok(())
}
