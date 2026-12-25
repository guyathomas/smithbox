//! A program with one project, whose files are those of a case that C# was tried with.
#![allow(dead_code, reason = "Each test uses a part of it")]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ed_project::metadata_ui;
use ed_sound::backend::{
    self, load_bank, AudioFormat, AudioOutput, AudioStream, Decoder, Fill, LoadedBank, OnLost, PlayerInfo, SoundEditor,
    SoundInfo, Sounds, Source,
};
use sb_contract::services::Platform;
use sb_contract::*;
use sb_core::app_host::testing::ScriptedPlatform;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::{json, Value};

pub const HISTORY: HistoryId = HistoryId { editor: "sound", view: 0 };

// What C# gave

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Case {
    pub game: String,
    pub files: BTreeMap<String, String>,
    pub bank_count: usize,
    pub streamed_wem_count: usize,
    pub opened: BTreeMap<String, Opened>,
    pub index: Option<BTreeMap<String, Vec<String>>>,
    pub edits: Option<Edits>,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Opened {
    pub failed: bool,
    pub format_info: String,
    pub event_count: usize,
    pub generated_count: usize,
    pub fev_info: Option<String>,
    pub file_alias: Option<String>,
    pub status: String,
    pub in_project: bool,
    pub sounds: Vec<String>,
    pub events: Vec<String>,
    /// As WAV, and in the Wwise games as wem.
    pub exported: Vec<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Edits {
    pub reverted: Vec<String>,
    pub unsaved: BTreeMap<String, Opened>,
    pub pending: Vec<String>,
    pub affected: Vec<String>,
    pub saved: BTreeMap<String, String>,
    pub after: BTreeMap<String, Opened>,
    pub unreadable: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct List {
    pub count: usize,
    pub streamed_wem_count: usize,
    pub first: Option<String>,
    pub last: Option<String>,
    pub hash: String,
}

pub fn fixture<T: for<'a> Deserialize<'a>>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/backend").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

pub fn game(folder: &str) -> ProjectType {
    (0..100).filter_map(ProjectType::from_number).find(|game| game.folder() == folder).unwrap()
}

// The program with one project

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
    pub game: ProjectType,
    pub platform: Arc<ScriptedPlatform>,
    pub decoder: Arc<Numbers>,
    pub speaker: Arc<Speaker>,
    pub events: Arc<Mutex<Vec<sb_contract::Event>>>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    pub fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("sound-backend-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }

        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        registry.module("ed-project/metadata_ui", metadata_ui::register);
        registry.module("ed-sound/backend", backend::register);
        registry.module("ed-sound/ui", ed_sound::ui::register);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let (platform, decoder, speaker) = <(Arc<ScriptedPlatform>, Arc<Numbers>, Arc<Speaker>)>::default();
        host.shared.provide::<dyn Platform>(platform.clone());
        host.shared.provide::<dyn Decoder>(decoder.clone());
        host.shared.provide::<dyn AudioOutput>(speaker.clone());
        let events = Arc::<Mutex<Vec<_>>>::default();
        let sent = events.clone();
        host.subscribe(Arc::new(move |event: &sb_contract::Event| sent.lock().unwrap().push(event.clone())));

        let mut world = Self { host, id: ProjectId(0), folder, game, platform, decoder, speaker, events };
        world.open();
        world
    }

    pub fn of(case: &Case) -> Self {
        let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
        Self::new(game(&case.game), &files)
    }

    /// Opens the project (again).
    pub fn open(&mut self) {
        let path = |name: &str| self.folder.join(name).display().to_string();
        let descriptor = Descriptor {
            project_type: self.game,
            project_path: path("project"),
            data_path: path("game"),
            enable_sound_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        self.id = self.host.add_project(fill).unwrap();
        metadata_ui::ProjectEditor.load(&self.cx()).unwrap();
        SoundEditor.load(&self.cx()).unwrap();
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &Sounds) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<Sounds>()?))).unwrap()
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    pub fn try_call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }

    pub fn call(&self, name: &str, args: Value) -> Value {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub fn try_task(&self, name: &str, args: Value) -> Result<Value> {
        let task = serde_json::from_value(self.try_call(name, args)?)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    pub fn task(&self, name: &str, args: Value) -> Value {
        self.try_task(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub fn bank(&self, path: &str) -> u32 {
        let find = |sounds: &Sounds| sounds.files().banks.iter().find(|bank| bank.path.as_str() == path).map(|b| b.id);
        self.read(|_, sounds| find(sounds)).unwrap_or_else(|| panic!("{path} isn't listed"))
    }

    pub fn load(&self, path: &str) -> Arc<LoadedBank> {
        load_bank(&self.cx(), self.bank(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    pub fn sound(&self, path: &str, media: u32) -> u32 {
        let loaded = self.load(path);
        loaded.sound_id(loaded.sounds.iter().position(|sound| sound.media == media).unwrap())
    }

    pub fn event(&self, path: &str, name: &str) -> u32 {
        let loaded = self.load(path);
        loaded.event_id(loaded.find_event(name).unwrap())
    }

    pub fn revert(&self, path: &str, media: u32) {
        self.task("sound/revert", json!({ "history": HISTORY, "sound": self.sound(path, media) }));
    }

    pub fn save(&self) -> SaveReport {
        SoundEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    pub fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| SoundEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// The files of the project and the game.
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(folder: &Path, root: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, root, files);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        for part in ["game", "project"] {
            add(&self.folder.join(part), &self.folder, &mut files);
        }
        files
    }

    /// What is different since then, without the copies that a save keeps of what it replaced.
    pub fn changed(&self, before: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
        let now = self.files().into_iter();
        now.filter(|(name, data)| before.get(name) != Some(data) && !name.ends_with(".prev")).collect()
    }

    pub fn player(&self) -> PlayerInfo {
        self.read(|_, sounds| sounds.player().info())
    }

    /// Waits until the player is like this.
    pub fn until(&self, is_it: impl Fn(&PlayerInfo) -> bool) -> PlayerInfo {
        until(|| self.player(), is_it)
    }
}

pub fn until<T: std::fmt::Debug>(get: impl Fn() -> T, is_it: impl Fn(&T) -> bool) -> T {
    let start = Instant::now();
    loop {
        let now = get();
        if is_it(&now) {
            return now;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "it stays {now:?}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// A decoder that takes the bytes of a sound for its samples, four times over.
#[derive(Default)]
pub struct Numbers {
    pub decoded: AtomicUsize,
    /// Fails for sources with this in their name.
    pub broken: Mutex<Option<String>>,
}

pub const RATE: u32 = 1000;

impl Decoder for Numbers {
    fn check(&self) -> Result<()> {
        Ok(())
    }

    fn info(&self, source: &Source) -> Result<SoundInfo> {
        let samples = source.data.read()?.len() as i64 * 4;
        Ok(SoundInfo { samples, channels: 1, stream_index: source.number as i32, ..SoundInfo::default() })
    }

    fn decode(&self, source: &Source) -> Result<Box<dyn Read + Send>> {
        self.decoded.fetch_add(1, Relaxed);
        if self.broken.lock().unwrap().as_ref().is_some_and(|broken| source.name.contains(broken)) {
            return Err(AppError::new(ErrorCode::Io, "It is broken"));
        }
        let data = source.data.read()?;
        let samples = data.repeat(4).into_iter().flat_map(|byte| (i16::from(byte) * 100).to_le_bytes());
        Ok(Box::new(io::Cursor::new(wav(RATE, 1, &samples.collect::<Vec<_>>()))))
    }
}

pub fn wav(rate: u32, channels: u16, samples: &[u8]) -> Vec<u8> {
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(channels) * 2).to_le_bytes());
    file.extend((channels * 2).to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend((samples.len() as u32).to_le_bytes());
    file.extend(samples);
    file
}

/// A device that takes samples when a test tells it to.
#[derive(Default)]
pub struct Speaker {
    pub open: Arc<Mutex<Vec<Opening>>>,
    pub opened: AtomicUsize,
    pub is_broken: Mutex<bool>,
}

pub struct Opening {
    pub number: usize,
    pub format: AudioFormat,
    pub fill: Fill,
    pub on_lost: OnLost,
}

pub struct Open(Arc<Mutex<Vec<Opening>>>, usize);

impl AudioStream for Open {}

impl Drop for Open {
    fn drop(&mut self) {
        // What it asks for next would wait for the player, which may wait for this
        let closed = {
            let mut open = self.0.lock().unwrap();
            open.iter().position(|opening| opening.number == self.1).map(|index| open.remove(index))
        };
        drop(closed);
    }
}

impl AudioOutput for Speaker {
    fn open(&self, format: AudioFormat, fill: Fill, on_lost: OnLost) -> Result<Box<dyn AudioStream>> {
        if *self.is_broken.lock().unwrap() {
            return Err(AppError::not_found("There is no audio device"));
        }
        let number = self.opened.fetch_add(1, Relaxed);
        self.open.lock().unwrap().push(Opening { number, format, fill, on_lost });
        Ok(Box::new(Open(self.open.clone(), number)))
    }
}

impl Speaker {
    pub fn is_open(&self) -> bool {
        !self.open.lock().unwrap().is_empty()
    }

    /// The next samples for the only stream, as whole numbers.
    pub fn hear(&self, count: usize) -> Vec<i32> {
        let mut open = self.open.lock().unwrap();
        assert_eq!(open.len(), 1);
        let mut samples = vec![9.0; count * open[0].format.channels];
        (open[0].fill)(&mut samples, Duration::ZERO);
        samples.into_iter().map(|sample| (sample * 32768.0).round() as i32).collect()
    }

    pub fn lose(&self) {
        let mut lost = self.open.lock().unwrap().remove(0);
        (lost.on_lost)(AppError::not_found("It was unplugged"));
    }
}
