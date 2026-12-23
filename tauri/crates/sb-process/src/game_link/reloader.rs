use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use notify::{EventKind, RecursiveMode, Watcher};
use parking_lot::Mutex;
use sb_contract::{AppError, DocId, ErrorCode, Host, Part, Project, ProjectId, Result};
use sb_core::app_host::crash;
use sb_project::project_model::{names, FileEntry, FileKind, ProjectModel};

use super::link::{emit, Activity, GameLink};

/// A file is written in several steps, and a character has several files. So long after the last change it is reloaded.
const DEBOUNCE: Duration = Duration::from_millis(300);

/// Which characters of a project are reloaded in the running game, and whether that happens by itself when their files
/// change (`CharacterReloaderTool.cs`). All editors that show the tool show this one, while in C# each view has a list of
/// its own.
#[derive(Clone)]
pub struct CharacterReloader(Arc<Inner>);

impl Part for CharacterReloader {}

struct Inner {
    link: GameLink,
    host: Weak<Host>,
    project: ProjectId,
    doc: DocId,
    characters: OnceLock<Characters>,
    choice: Mutex<Choice>,
}

/// In the order of their names. They have consecutive ids.
pub(super) struct Characters {
    first: u32,
    all: Vec<Character>,
}

#[derive(Debug, Clone)]
pub(super) struct Character {
    /// `c1000`
    pub(super) name: String,
    /// Where its files are in the project: those that begin with its name.
    folder: PathBuf,
    /// Its Havok script in the project, if the game has one.
    script: Option<PathBuf>,
}

#[derive(Default)]
struct Choice {
    included: BTreeSet<u32>,
    /// There while files are watched.
    watch: Option<Watch>,
}

impl Characters {
    fn of(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let root = model.files.root();
        let scripts = model.locator.list(FileKind::HavokScripts);
        // One can be there more than once, such as in the folder of a DLC, but it is reloaded by its name
        let mut entries: BTreeMap<&str, &FileEntry> = BTreeMap::new();
        for entry in model.locator.list(FileKind::Characters) {
            entries.entry(&entry.name).or_insert(entry);
        }
        let mut all: Vec<_> = entries
            .into_values()
            .map(|entry| Character {
                name: entry.name.clone(),
                folder: root.join(entry.folder().trim_start_matches('/')),
                script: scripts
                    .iter()
                    .find(|script| is_same(&script.name, &entry.name))
                    .map(|script| root.join(script.path.relative())),
            })
            .collect();
        all.sort_by(|a, b| names::culture_order(&a.name, &b.name));
        Ok(Self { first: project.ids(all.len() as u32).start, all })
    }

    pub(super) fn ids(&self) -> Range<u32> {
        self.first..self.first + self.all.len() as u32
    }

    pub(super) fn get(&self, id: u32) -> Option<&Character> {
        self.all.get(id.checked_sub(self.first)? as usize)
    }
}

impl Character {
    /// Whether a change of this file changes the character.
    fn has_file(&self, file: &Path) -> bool {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(|name| name.to_str())) else {
            return false;
        };
        let is_script = |script: &PathBuf| {
            script.parent() == Some(folder)
                && script.file_name().is_some_and(|script| is_same(&script.to_string_lossy(), name))
        };
        let begins = name.get(..self.name.len()).is_some_and(|start| is_same(start, &self.name));
        (begins && self.folder == folder) || self.script.as_ref().is_some_and(is_script)
    }
}

/// Of two file names, as Windows compares them.
fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl CharacterReloader {
    pub(super) fn new(host: &Arc<Host>, project: &Project, link: GameLink) -> Self {
        Self(Arc::new(Inner {
            link,
            host: Arc::downgrade(host),
            project: project.id,
            doc: DocId(project.new_id()),
            characters: OnceLock::new(),
            choice: Mutex::default(),
        }))
    }

    /// Changes with the list and the switch.
    pub(super) fn doc(&self) -> DocId {
        self.0.doc
    }

    /// The characters of the game and the project, from the first time on.
    pub(super) fn characters(&self, project: &Project) -> Result<&Characters> {
        match self.0.characters.get() {
            Some(characters) => Ok(characters),
            None => {
                let characters = Characters::of(project)?;
                Ok(self.0.characters.get_or_init(|| characters))
            }
        }
    }

    pub(super) fn included(&self) -> BTreeSet<u32> {
        self.0.choice.lock().included.clone()
    }

    pub(super) fn included_names(&self) -> Vec<String> {
        let Some(characters) = self.0.characters.get() else { return Vec::new() };
        let choice = self.0.choice.lock();
        choice.included.iter().filter_map(|id| characters.get(*id)).map(|character| character.name.clone()).collect()
    }

    pub(super) fn is_watching(&self) -> bool {
        self.0.choice.lock().watch.is_some()
    }

    /// Puts characters into the list, or takes them out. None: all of them.
    pub(super) fn include(&self, project: &Project, ids: Option<&[u32]>, is_included: bool) -> Result<()> {
        let characters = self.characters(project)?;
        let ids = match ids {
            Some(ids) => ids.iter().copied().filter(|id| characters.get(*id).is_some()).collect(),
            None => characters.ids().collect::<BTreeSet<_>>(),
        };
        let mut choice = self.0.choice.lock();
        match is_included {
            true => choice.included.extend(ids),
            false => choice.included.retain(|id| !ids.contains(id)),
        }
        if let Some(watch) = &choice.watch {
            watch.sync();
        }
        drop(choice);
        emit(project, self.0.doc);
        Ok(())
    }

    /// Turns the watching of files on or off. It is off when a project opens.
    pub(super) fn set_watching(&self, project: &Project, watches: bool) -> Result<()> {
        self.characters(project)?;
        let mut choice = self.0.choice.lock();
        if choice.watch.is_some() == watches {
            return Ok(());
        }
        choice.watch = watches.then(|| Watch::start(self)).transpose()?;
        drop(choice);
        emit(project, self.0.doc);
        Ok(())
    }
}

/// Turning it off isn't a failure.
fn ended_early(error: AppError) -> Result<()> {
    match error.code {
        ErrorCode::Cancelled => Ok(()),
        _ => Err(error),
    }
}

enum Message {
    /// The list has changed.
    Sync,
    File(PathBuf, Instant),
    Stop,
}

/// The thread that watches. It ends when this is dropped, with the switch or with the project.
struct Watch(Sender<Message>);

impl Watch {
    fn start(reloader: &CharacterReloader) -> Result<Self> {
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

    fn sync(&self) {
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
    let on_event = move |event: notify::Result<notify::Event>| {
        // A failure in between, such as too many changes at once, is lost in C# too
        let Ok(event) = event else { return };
        if is_change(event.kind) {
            for path in event.paths {
                let _ = events.send(Message::File(path, Instant::now()));
            }
        }
    };
    let mut watcher = match notify::recommended_watcher(on_event) {
        Ok(watcher) => watcher,
        Err(error) => return log_failure(reloader, &error),
    };
    let mut folders = BTreeSet::new();
    let mut pending: BTreeMap<u32, Instant> = BTreeMap::new();
    loop {
        let due = pending.values().min().map(|changed| *changed + DEBOUNCE);
        let message = match due {
            Some(due) => messages.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        // Not kept in between, or the project's end wouldn't end this
        let Some(reloader) = reloader.upgrade().map(CharacterReloader) else { return };
        match message {
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Message::Sync) => {
                let included = reloader.included();
                pending.retain(|id, _| included.contains(id));
                for error in watch_folders(&mut watcher, &mut folders, &reloader.folders()) {
                    log_failure(&Arc::downgrade(&reloader.0), &error);
                }
            }
            Ok(Message::File(path, changed)) => {
                pending.extend(reloader.owners(&path).into_iter().map(|id| (id, changed)));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let is_due = |changed: &Instant| changed.elapsed() >= DEBOUNCE;
        let due: Vec<_> = pending.iter().filter(|(_, changed)| is_due(changed)).map(|(id, _)| *id).collect();
        pending.retain(|_, changed| !is_due(changed));
        reloader.reload(&due);
    }
}

/// `NotifyFilters.LastWrite | Size | FileName`, without files that go. On Windows a change of anything else looks the same.
fn is_change(kind: EventKind) -> bool {
    use notify::event::ModifyKind;
    match kind {
        EventKind::Create(_) => true,
        EventKind::Modify(kind) => !matches!(kind, ModifyKind::Metadata(_)),
        _ => false,
    }
}

/// Watches these folders and no others. One that isn't there is left out.
fn watch_folders(
    watcher: &mut notify::RecommendedWatcher,
    watched: &mut BTreeSet<PathBuf>,
    wanted: &BTreeSet<PathBuf>,
) -> Vec<notify::Error> {
    watched.retain(|folder| {
        let stays = wanted.contains(folder);
        if !stays {
            // Fails when the folder is gone, and the watch with it
            let _ = watcher.unwatch(folder);
        }
        stays
    });
    let mut errors = Vec::new();
    for folder in wanted {
        if !watched.contains(folder) && folder.is_dir() {
            match watcher.watch(folder, RecursiveMode::NonRecursive) {
                Ok(()) => drop(watched.insert(folder.clone())),
                Err(error) => errors.push(error),
            }
        }
    }
    errors
}

fn log_failure(reloader: &Weak<Inner>, error: &notify::Error) {
    if let Some(reloader) = reloader.upgrade() {
        let message = reloader.link.text("COMMON_CharacterReloader_Error_Failed_Create_Watcher", &[]);
        tracing::error!("{message}\n{error}");
    }
}

impl CharacterReloader {
    /// Of the included characters and their scripts.
    fn folders(&self) -> BTreeSet<PathBuf> {
        let Some(characters) = self.0.characters.get() else { return BTreeSet::new() };
        let included = self.included();
        let included = included.iter().filter_map(|id| characters.get(*id));
        included
            .flat_map(|character| {
                let script = character.script.as_deref().and_then(Path::parent);
                [Some(character.folder.as_path()), script].into_iter().flatten().map(Path::to_owned)
            })
            .collect()
    }

    /// The included characters that this file belongs to.
    fn owners(&self, file: &Path) -> Vec<u32> {
        let Some(characters) = self.0.characters.get() else { return Vec::new() };
        let is_owner = |id: &u32| characters.get(*id).is_some_and(|character| character.has_file(file));
        self.included().into_iter().filter(is_owner).collect()
    }

    /// Those of these characters that are still in the list, once no other tool is changing the game.
    fn reload(&self, ids: &[u32]) {
        let Some(characters) = self.0.characters.get().filter(|_| !ids.is_empty()) else { return };
        let is_wanted = || match self.0.host.upgrade() {
            Some(host) if host.is_open(self.0.project) && self.is_watching() => Ok(()),
            _ => Err(AppError::cancelled()),
        };
        let link = &self.0.link;
        let result = link.begin_when_free(Activity::ReloadingCharacters, is_wanted).and_then(|operation| {
            let included = self.included();
            let ids = ids.iter().filter(|id| included.contains(id));
            let names = ids.filter_map(|id| characters.get(*id)).map(|character| character.name.as_str());
            operation.reload_characters(names, is_wanted)
        });
        if let Err(error) = result.or_else(ended_early) {
            tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
        }
    }
}
