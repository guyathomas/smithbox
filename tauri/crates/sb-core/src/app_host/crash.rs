//! Panics (`Program.cs`, `CrashLogFile.cs`, `EditorFaults.cs`). One that is caught costs a command; any other ends the program,
//! after what is unsaved was written to a recovery folder.

use std::backtrace::Backtrace;
use std::cell::Cell;
use std::collections::HashSet;
use std::fmt::Write;
use std::panic::{catch_unwind, AssertUnwindSafe, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{mpsc, Arc, OnceLock, Weak};
use std::thread::{self, ThreadId};
use std::time::Duration;
use std::{env, fs};

use chrono::Local;
use parking_lot::Mutex;
use sb_contract::{in_command, Host, Shared};
use sb_edit::{is_recovering, recover, Crashed};
use sb_settings::{AppData, Localization};

use super::{log, projects, state::Projects};

/// Shows a message box, title and text, and waits until it is closed. It may be called on any thread, also when the main
/// thread doesn't answer any more.
pub type ShowError = fn(&str, &str);

struct Setup {
    version: String,
    show: ShowError,
    main: ThreadId,
}

static SETUP: OnceLock<Setup> = OnceLock::new();
static HOST: Mutex<Weak<Host>> = Mutex::new(Weak::new());
static CRASHED: AtomicBool = AtomicBool::new(false);
/// Caught panics that have a crash log already. A fault that comes with every call would fill the disk.
static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
}

/// Sets the panic hook. Called on the main thread, before anything that can fail.
pub fn install(version: &str, show: ShowError) {
    let setup = Setup { version: version.to_owned(), show, main: thread::current().id() };
    if SETUP.set(setup).is_err() {
        return;
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        if in_command() || GUARDED.get() {
            caught(info);
        } else {
            crashed(info);
        }
    }));
}

/// Whose unsaved files are recovered after a crash.
pub(super) fn attach(host: &Arc<Host>) {
    *HOST.lock() = Arc::downgrade(host);
}

/// Runs something whose panic is dealt with here: it is logged and nothing else happens. For threads of the program's own,
/// where no command catches it. `None` after a panic.
pub fn guarded<R>(run: impl FnOnce() -> R) -> Option<R> {
    let outer = GUARDED.replace(true);
    let result = catch_unwind(AssertUnwindSafe(run));
    GUARDED.set(outer);
    result.ok()
}

fn describe(info: &PanicHookInfo) -> String {
    let payload = info.payload();
    let text = payload.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or("no message");
    match info.location() {
        Some(at) => format!("{text}\nat {at}"),
        None => text.to_owned(),
    }
}

fn caught(info: &PanicHookInfo) {
    let what = describe(info);
    let is_new = SEEN.lock().get_or_insert_default().insert(what.clone());
    if !is_new {
        tracing::error!("Something went wrong inside Smithbox: {what}");
        return;
    }
    let backtrace = Backtrace::force_capture();
    let file = write_log(&["Error, recovered without closing", &what, &backtrace.to_string()]);
    let file = file.map_or("-".to_owned(), |file| file.display().to_string());
    tracing::error!(details = %backtrace, "Something went wrong inside Smithbox: {what}\nCrash log: {file}");
}

/// Never returns on the thread that crashed first, nor on the main thread, whose end would be that of the program.
fn crashed(info: &PanicHookInfo) {
    let is_main = SETUP.get().is_some_and(|setup| setup.main == thread::current().id());
    if is_recovering() && !is_main && !CRASHED.load(SeqCst) {
        // A save of `recover_unsaved`, which catches it
        return caught(info);
    }
    if CRASHED.swap(true, SeqCst) {
        // While the first one saves. What the saves themselves do wrong is caught by them
        if is_main {
            loop {
                thread::park();
            }
        }
        return;
    }
    let what = describe(info);
    let backtrace = Backtrace::force_capture().to_string();
    let host = HOST.lock().upgrade();
    // A second panic in here would end the program at once, without a log
    let notice = host.map_or(Vec::new(), |host| on_other_thread(CLEAR_AUTO_LOAD + RECOVER, move || save(&host)));

    let mut lines = notice.clone();
    lines.extend([what.clone(), backtrace, "The last lines of the log:".to_owned()]);
    lines.extend(
        log::tail(100)
            .into_iter()
            .map(|line| format!("[{}] {:?} {}: {}", line.time, line.level, line.source, line.text)),
    );
    let lines: Vec<_> = lines.iter().map(String::as_str).collect();
    let file = write_log(&lines);

    let mut text = "Smithbox has run into an issue.\n".to_owned();
    let _ = match &file {
        Some(file) => write!(text, "Crash log has been generated at \"{}\".", file.display()),
        None => write!(text, "The crash log couldn't be written.\n\n{what}"),
    };
    if !notice.is_empty() {
        let _ = write!(text, "\n\n{}", notice.join("\n"));
    }
    if let Some(setup) = SETUP.get() {
        (setup.show)(&format!("Smithbox Unhandled Error - {}", setup.version), &text);
    }
    std::process::exit(101);
}

const CLEAR_AUTO_LOAD: Duration = Duration::from_secs(5);
/// Longer than `recover` takes at most.
const RECOVER: Duration = Duration::from_secs(160);

/// The crashed thread may hold a lock that is needed here.
fn on_other_thread<R: Default + Send + 'static>(longest: Duration, run: impl FnOnce() -> R + Send + 'static) -> R {
    let (send, receive) = mpsc::channel();
    let started = thread::Builder::new().spawn(move || {
        if let Some(result) = guarded(run) {
            let _ = send.send(result);
        }
    });
    started.ok().and_then(|_| receive.recv_timeout(longest).ok()).unwrap_or_default()
}

/// Gives the lines for the user.
fn save(host: &Arc<Host>) -> Vec<String> {
    let shared = host.shared.clone();
    on_other_thread(CLEAR_AUTO_LOAD, move || projects::clear_auto_load_of_loading(&shared));
    recover_projects(host)
}

fn recover_projects(host: &Arc<Host>) -> Vec<String> {
    let projects = host.shared.get::<Projects>();
    let open = projects.open.iter().map(|project| Crashed { id: project.id, name: project.name.clone() });
    recover(host, open.collect())
}

/// For an end that can't be stopped, such as logging out of the system: unsaved files go to the recovery folder.
pub fn recover_unsaved(host: &Arc<Host>) {
    for line in recover_projects(host) {
        tracing::warn!("{line}");
    }
}

/// The folders for crash logs: beside the program or, where that can't be written, in the app data.
fn folders() -> [PathBuf; 2] {
    let program = env::current_exe().ok().and_then(|program| program.parent().map(Path::to_owned));
    [program.unwrap_or_default().join("Crash Logs"), AppData::root().join("Crash Logs")]
}

static LAST_FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(super) fn folder() -> PathBuf {
    let last = LAST_FOLDER.lock().clone();
    let [first, second] = folders();
    last.unwrap_or_else(|| if second.is_dir() && !first.is_dir() { second } else { first })
}

fn write_log(parts: &[&str]) -> Option<PathBuf> {
    let version = SETUP.get().map_or("undefined", |setup| &setup.version);
    let text = format!("Smithbox - Version {version} (Tauri)\n\n{}\n", parts.join("\n\n"));
    let name = format!("Log {}", Local::now().format("%Y-%-m-%d--%H-%M-%S"));
    for folder in folders() {
        if fs::create_dir_all(&folder).is_err() {
            continue;
        }
        // Several in one second
        for number in 1..100 {
            let end = if number == 1 { String::new() } else { format!("_{number}") };
            let path = folder.join(format!("{name}{end}.txt"));
            match fs::File::create_new(&path) {
                Ok(mut file) => {
                    if std::io::Write::write_all(&mut file, text.as_bytes()).is_ok() {
                        *LAST_FOLDER.lock() = Some(folder);
                        return Some(path);
                    }
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => break,
            }
        }
    }
    None
}

/// Something in the page failed: gives the crash log.
pub(super) fn of_page(shared: &Shared, place: &str, message: &str, stack: Option<&str>) -> Option<PathBuf> {
    let is_new = SEEN.lock().get_or_insert_default().insert(format!("{place}\n{message}"));
    let file =
        is_new.then(|| write_log(&[&format!("Error in the page: {place}"), message, stack.unwrap_or("")])).flatten();
    let shown = file.as_ref().map_or("-".to_owned(), |file| file.display().to_string());
    let text = shared.get::<Localization>().format("EDITOR_Fault_Log", &[&place, &shown]);
    tracing::error!(details = stack.unwrap_or_default(), "{text}\n{message}");
    file
}
