use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use notify::event::{ModifyKind, RemoveKind};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sb_contract::{ErrorCode, Result};
use sb_core::app_host::crash;

use super::super::link::Activity;
use super::{CharacterReloader, Inner};

/// A file is written in several steps, and a character has several files. So long after the last change it is reloaded, and
/// so long after the game was busy it is tried again.
const DEBOUNCE: Duration = Duration::from_millis(300);
enum Message {
    /// The list has changed.
    Sync,
    /// A file or a folder, and when it was changed.
    Change(EventKind, PathBuf, Instant),
    Stop,
}

/// The thread that watches the files of the included characters. It ends when this is dropped, with the switch or with the
/// project.
pub(super) struct Watch(Sender<Message>);

impl Watch {
    pub(super) fn start(reloader: &CharacterReloader) -> Result<Self> {
        let (sender, messages) = mpsc::channel();
        let events = sender.clone();
        let reloader = Arc::downgrade(&reloader.0);
        let watch = Self(sender);
        std::thread::Builder::new().name("character files".to_owned()).spawn(move || {
            crash::guarded(|| run(&reloader, &messages, events));
        })?;
        watch.sync();
        Ok(watch)
    }

    pub(super) fn sync(&self) {
        // Fails when the thread has ended because nothing can be watched, which it logged
        let _ = self.0.send(Message::Sync);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.send(Message::Stop);
    }
}

fn run(reloader: &Weak<Inner>, messages: &Receiver<Message>, events: Sender<Message>) {
    let mut folders = match Folders::new(events) {
        Ok(folders) => folders,
        Err(error) => {
            if let Some(reloader) = reloader.upgrade() {
                log_failure(&reloader, &error);
            }
            return;
        }
    };
    // When each of these characters was changed last
    let mut pending: BTreeMap<u32, Instant> = BTreeMap::new();
    let mut not_before = Instant::now();
    loop {
        let due = pending.values().min().map(|changed| (*changed + DEBOUNCE).max(not_before));
        let message = match due {
            Some(due) => messages.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        // Not kept in between, or the project's end wouldn't end this
        let Some(reloader) = reloader.upgrade().map(CharacterReloader) else { return };
        let mut message = match message {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // All that came during a reload, before anything is due: only the last change of a character counts
        while let Some(next) = message {
            match next {
                Message::Stop => return,
                Message::Sync => {
                    let included = reloader.included();
                    pending.retain(|id, _| included.contains(id));
                    folders.set(&reloader.folders());
                }
                Message::Change(kind, path, changed) => {
                    if is_change(kind) {
                        pending.extend(reloader.owners(&path).into_iter().map(|id| (id, changed)));
                    }
                    for file in folders.follow(kind, &path) {
                        pending.extend(reloader.owners(&file).into_iter().map(|id| (id, Instant::now())));
                    }
                }
            }
            message = messages.try_recv().ok();
        }
        for error in std::mem::take(&mut folders.errors) {
            log_failure(&reloader.0, &error);
        }

        // One at a time, as the files of the next one may change during its reload
        let is_due = |changed: &Instant| changed.elapsed() >= DEBOUNCE;
        let Some(id) = pending.iter().find(|(_, changed)| is_due(changed)).map(|(id, _)| *id) else { continue };
        match reloader.reload(id) {
            // Waiting for the game in there would leave the changes that come meanwhile unseen
            None => not_before = Instant::now() + DEBOUNCE,
            Some(Ok(())) => drop(pending.remove(&id)),
            Some(Err(error)) => {
                // The reason is the same for all
                pending.retain(|_, changed| !is_due(changed));
                // The project was closed meanwhile
                if error.code != ErrorCode::Cancelled {
                    tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
                }
            }
        }
    }
}

impl CharacterReloader {
    /// Not done when something else is changing the game.
    fn reload(&self, id: u32) -> Option<Result<()>> {
        let Some(character) = self.0.characters.get().and_then(|all| all.get(id)) else { return Some(Ok(())) };
        let _operation = self.0.link.begin(Activity::ReloadingCharacters).ok()?;
        self.0.link.reload_character(&character.name, Duration::ZERO)
    }
}

fn log_failure(reloader: &Inner, error: &notify::Error) {
    let message = reloader.link.text("COMMON_CharacterReloader_Error_Failed_Create_Watcher", &[]);
    tracing::error!("{message}\n{error}");
}

/// `NotifyFilters.LastWrite | Size | FileName`, without files that go. What is known to be a change of only the metadata
/// doesn't count, but Windows doesn't tell: there such a change is `Modify(Any)` like any other and reloads the character.
fn is_change(kind: EventKind) -> bool {
    match kind {
        EventKind::Create(_) => true,
        EventKind::Modify(kind) => !matches!(kind, ModifyKind::Metadata(_)),
        _ => false,
    }
}

/// macOS repeats what happened to a file earlier with each new event of it, so that one that goes seems to be made again.
fn kind_at(kind: EventKind, path: &Path) -> EventKind {
    let is_gone = cfg!(target_os = "macos") && path.symlink_metadata().is_err();
    if is_gone {
        EventKind::Remove(RemoveKind::Any)
    } else {
        kind
    }
}

/// Whether the name stands for something else than before, or for nothing.
fn is_other_name(kind: EventKind) -> bool {
    matches!(kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)))
}

/// The folders that are watched, and those that should be but aren't there.
struct Folders {
    watcher: RecommendedWatcher,
    watched: BTreeSet<PathBuf>,
    missing: BTreeSet<PathBuf>,
    /// Why some can't be watched.
    errors: Vec<notify::Error>,
}

impl Folders {
    fn new(events: Sender<Message>) -> notify::Result<Self> {
        let on_event = move |event: notify::Result<notify::Event>| {
            // A failure in between, such as too many changes at once, is lost in C# too
            let Ok(event) = event else { return };
            for path in event.paths {
                let kind = kind_at(event.kind, &path);
                if is_change(kind) || is_other_name(kind) {
                    let _ = events.send(Message::Change(kind, path, Instant::now()));
                }
            }
        };
        let watcher = notify::recommended_watcher(on_event)?;
        Ok(Self { watcher, watched: BTreeSet::new(), missing: BTreeSet::new(), errors: Vec::new() })
    }

    /// Watches these folders and no others. The folder that one is in has to be among them, or it isn't seen when that one
    /// is made or goes.
    fn set(&mut self, wanted: &BTreeSet<PathBuf>) {
        let watcher = &mut self.watcher;
        self.watched.retain(|folder| {
            let stays = wanted.contains(folder);
            if !stays {
                let _ = watcher.unwatch(folder);
            }
            stays
        });
        self.missing.retain(|folder| wanted.contains(folder));
        // The outer ones come first
        for folder in wanted {
            if !self.watched.contains(folder) && !self.missing.contains(folder) {
                self.watch(folder);
            }
        }
    }

    fn watch(&mut self, folder: &Path) -> bool {
        if folder.is_dir() {
            match self.watcher.watch(folder, RecursiveMode::NonRecursive) {
                Ok(()) => return self.watched.insert(folder.to_owned()),
                // Not again before the list or the switch changes
                Err(error) if folder.is_dir() => {
                    self.errors.push(error);
                    return false;
                }
                // It went just now
                Err(_) => {}
            }
        }
        self.missing.insert(folder.to_owned());
        false
    }

    /// A folder that is deleted or gets another name takes its watch with it, and those inside do too. So after such a
    /// change whatever has the name now is watched. Gives the files in there, which are all new.
    fn follow(&mut self, kind: EventKind, path: &Path) -> Vec<PathBuf> {
        if !is_other_name(kind) {
            return Vec::new();
        }
        let lost: Vec<_> = self.watched.iter().filter(|folder| folder.starts_with(path)).cloned().collect();
        for folder in lost {
            let _ = self.watcher.unwatch(&folder);
            self.watched.remove(&folder);
            self.missing.insert(folder);
        }
        let there: Vec<_> = self.missing.iter().filter(|folder| folder.starts_with(path)).cloned().collect();
        let mut files = Vec::new();
        for folder in there {
            self.missing.remove(&folder);
            if self.watch(&folder) {
                // Read after the watch began, so that none is lost
                let entries = std::fs::read_dir(&folder).into_iter().flatten();
                files.extend(entries.flatten().map(|entry| entry.path()));
            }
        }
        files
    }
}
