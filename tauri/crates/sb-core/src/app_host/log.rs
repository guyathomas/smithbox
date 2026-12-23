//! What the program says with `tracing`: the lines of the log window, and a file (`TaskLogs` in C#).

use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use chrono::Local;
use parking_lot::Mutex;
use sb_contract::event::{LogLevel, LogLine, LogPriority};
use sb_contract::{Event, Host};
use tracing::field::{Field, Visit};
use tracing::{span, Level, Metadata, Subscriber};

/// So many lines are kept for the log window.
const KEPT_LINES: usize = 5000;
/// Only a fault that repeats without end gets there.
const LONGEST_FILE: usize = 20 * 1024 * 1024;

static LOG: Mutex<Lines> = Mutex::new(Lines { last: 0, lines: VecDeque::new() });
static FILE: Mutex<Option<LogFile>> = Mutex::new(None);
static HOSTS: Mutex<Vec<Weak<Host>>> = Mutex::new(Vec::new());

struct Lines {
    last: u32,
    lines: VecDeque<LogLine>,
}

struct LogFile {
    path: PathBuf,
    file: File,
    left: usize,
}

/// From now on everything logged with `tracing` is kept. The first thing the program does.
///
/// A field `priority` (`"high"`, `"normal"` or `"low"`) sets how prominent the message is: `high` is also a message box. Without it
/// warnings and errors are `Normal`, the rest `Low`. A field `details` holds what is only for a bug report, such as a backtrace.
pub fn init() {
    // Fails when it is set already, which only happens in tests
    let _ = tracing::subscriber::set_global_default(Log);
}

/// The lines are sent to this host as events, too.
pub(super) fn attach(host: &Arc<Host>) {
    let mut hosts = HOSTS.lock();
    hosts.retain(|host| host.strong_count() > 0);
    hosts.push(Arc::downgrade(host));
}

/// Writes the log to `Smithbox.log` in this folder as well, starting with what was logged so far. The one of the last run
/// is kept as `Smithbox.previous.log`.
pub(super) fn open_file(folder: &Path) {
    let path = folder.join("Smithbox.log");
    let open = || {
        fs::create_dir_all(folder)?;
        if path.exists() {
            // Fails when a second Smithbox is running. Both then write to the end of one file
            let _ = fs::rename(&path, folder.join("Smithbox.previous.log"));
        }
        OpenOptions::new().create(true).append(true).open(&path)
    };
    match open() {
        Ok(file) => {
            let mut file = LogFile { path, file, left: LONGEST_FILE };
            let mut current = FILE.lock();
            tail(KEPT_LINES).iter().for_each(|line| file.write(line));
            *current = Some(file);
        }
        Err(error) => tracing::warn!("The log can't be written to {}: {error}", path.display()),
    }
}

pub(super) fn file() -> Option<PathBuf> {
    FILE.lock().as_ref().map(|file| file.path.clone())
}

impl LogFile {
    fn write(&mut self, line: &LogLine) {
        let mut text = format!("[{}] {:?} {}: {}\n", line.time, line.level, line.source, line.text);
        if let Some(details) = &line.details {
            text.extend([details.trim_end(), "\n"]);
        }
        if let Some(left) = self.left.checked_sub(text.len()) {
            self.left = left;
            // At once, so that the last lines are there when the program is killed. A full disk is nothing to report here
            let _ = self.file.write_all(text.as_bytes());
        }
    }
}

/// Those with a higher number than `after`. Lines of threads that log at the same time may arrive as events in another
/// order than that of their numbers.
pub fn lines(after: u32) -> Vec<LogLine> {
    let log = LOG.lock();
    let first = log.lines.partition_point(|line| line.number <= after);
    log.lines.range(first..).cloned().collect()
}

pub(super) fn tail(count: usize) -> Vec<LogLine> {
    let log = LOG.lock();
    log.lines.range(log.lines.len().saturating_sub(count)..).cloned().collect()
}

/// The program's `tracing` subscriber. Spans mean nothing to it.
struct Log;

impl Subscriber for Log {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let source = metadata.target();
        let own = ["sb_", "ed_", "headless", "smithbox"].iter().any(|start| source.starts_with(start));
        metadata.is_event() && *metadata.level() <= if own { Level::DEBUG } else { Level::WARN }
    }

    fn event(&self, event: &tracing::Event<'_>) {
        // Outside of the lock: formatting a value runs code of others
        let mut found = Fields::default();
        event.record(&mut found);
        let level = match *event.metadata().level() {
            Level::ERROR => LogLevel::Error,
            Level::WARN => LogLevel::Warning,
            Level::INFO => LogLevel::Information,
            _ => LogLevel::Debug,
        };
        let priority = found.priority.unwrap_or(match level {
            LogLevel::Warning | LogLevel::Error => LogPriority::Normal,
            _ => LogPriority::Low,
        });
        add(LogLine {
            number: 0,
            time: Local::now().format("%H:%M:%S").to_string(),
            level,
            priority,
            source: event.metadata().target().to_owned(),
            text: found.text,
            details: found.details,
        });
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

fn add(mut line: LogLine) {
    {
        // First, so that the file has the order of the numbers
        let mut file = FILE.lock();
        let mut log = LOG.lock();
        log.last += 1;
        line.number = log.last;
        if log.lines.len() == KEPT_LINES {
            log.lines.pop_front();
        }
        log.lines.push_back(line.clone());
        drop(log);
        if let Some(file) = &mut *file {
            file.write(&line);
        }
    }
    let hosts: Vec<_> = HOSTS.lock().iter().filter_map(Weak::upgrade).collect();
    for host in hosts {
        // Inside a command it is sent when that ends
        host.emit(Event::Log(line.clone()));
    }
}

#[derive(Default)]
struct Fields {
    text: String,
    details: Option<String>,
    priority: Option<LogPriority>,
}

impl Fields {
    fn set(&mut self, field: &Field, value: String) {
        match field.name() {
            "message" => self.text.insert_str(0, &value),
            "details" => self.details = Some(value),
            "priority" => {
                self.priority = match value.as_str() {
                    "high" => Some(LogPriority::High),
                    "normal" => Some(LogPriority::Normal),
                    "low" => Some(LogPriority::Low),
                    _ => None,
                }
            }
            name => self.text.push_str(&format!(" {name}={value}")),
        }
    }
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.set(field, format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.set(field, value.to_owned());
    }
}
