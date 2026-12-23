//! `tests/fixtures/backend` is made by `parity-app/Generators/ScriptSoundBackend.cs`: small projects with sounds, what C#
//! reads and finds in them, and the files it saves after sounds of the game were brought back.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ed_project::metadata_ui;
use ed_sound::backend::{
    self, load_bank, name_of_bank, name_of_sound, AudioFormat, AudioOutput, AudioStream, BankFormat, BankState,
    Decoder, EventKind, Fill, LoadedBank, NameSource, OnLost, Place, Player, PlayerInfo, PlayerState, ProjectNote,
    SoundEditor, SoundInfo, Sounds, Source, SourceKey,
};
use sb_contract::services::Platform;
use sb_contract::*;
use sb_core::app_host::testing::{PlatformAnswer, ScriptedPlatform};
use sb_core::reference_helpers::{self, Found, Link, Resolved};
use sb_edit::Edit;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use sb_sound::{parse_sound_id, SoundId};
use serde::Deserialize;
use serde_json::{json, Value};

const HISTORY: HistoryId = HistoryId { editor: "sound", view: 0 };

#[test]
fn bindings() {
    assert_bindings("ed-sound/backend", backend::register);
}

// What C# gave

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    files: BTreeMap<String, String>,
    bank_count: usize,
    streamed_wem_count: usize,
    opened: BTreeMap<String, Opened>,
    index: Option<BTreeMap<String, Vec<String>>>,
    edits: Option<Edits>,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Opened {
    failed: bool,
    format_info: String,
    event_count: usize,
    generated_count: usize,
    fev_info: Option<String>,
    file_alias: Option<String>,
    status: String,
    in_project: bool,
    sounds: Vec<String>,
    events: Vec<String>,
    /// As WAV, and in the Wwise games as wem.
    exported: Vec<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edits {
    reverted: Vec<String>,
    unsaved: BTreeMap<String, Opened>,
    pending: Vec<String>,
    affected: Vec<String>,
    saved: BTreeMap<String, String>,
    after: BTreeMap<String, Opened>,
    unreadable: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct List {
    count: usize,
    streamed_wem_count: usize,
    first: Option<String>,
    last: Option<String>,
    hash: String,
}

fn fixture<T: for<'a> Deserialize<'a>>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/backend").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn game(folder: &str) -> ProjectType {
    (0..100).filter_map(ProjectType::from_number).find(|game| game.folder() == folder).unwrap()
}

// The program with one project

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    game: ProjectType,
    platform: Arc<ScriptedPlatform>,
    decoder: Arc<Numbers>,
    speaker: Arc<Speaker>,
    events: Arc<Mutex<Vec<sb_contract::Event>>>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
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

    fn of(case: &Case) -> Self {
        let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
        Self::new(game(&case.game), &files)
    }

    /// Opens the project (again).
    fn open(&mut self) {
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

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &Sounds) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<Sounds>()?))).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn try_call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn try_task(&self, name: &str, args: Value) -> Result<Value> {
        let task = serde_json::from_value(self.try_call(name, args)?)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    fn task(&self, name: &str, args: Value) -> Value {
        self.try_task(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn bank(&self, path: &str) -> u32 {
        let find = |sounds: &Sounds| sounds.files().banks.iter().find(|bank| bank.path.as_str() == path).map(|b| b.id);
        self.read(|_, sounds| find(sounds)).unwrap_or_else(|| panic!("{path} isn't listed"))
    }

    fn load(&self, path: &str) -> Arc<LoadedBank> {
        load_bank(&self.cx(), self.bank(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    fn sound(&self, path: &str, media: u32) -> u32 {
        let loaded = self.load(path);
        loaded.sound_id(loaded.sounds.iter().position(|sound| sound.media == media).unwrap())
    }

    fn event(&self, path: &str, name: &str) -> u32 {
        let loaded = self.load(path);
        loaded.event_id(loaded.find_event(name).unwrap())
    }

    fn revert(&self, path: &str, media: u32) {
        self.task("sound/revert", json!({ "history": HISTORY, "sound": self.sound(path, media) }));
    }

    fn save(&self) -> SaveReport {
        SoundEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| SoundEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// The files of the project and the game.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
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
    fn changed(&self, before: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
        let now = self.files().into_iter();
        now.filter(|(name, data)| before.get(name) != Some(data) && !name.ends_with(".prev")).collect()
    }

    fn player(&self) -> PlayerInfo {
        self.read(|_, sounds| sounds.player().info())
    }

    /// Waits until the player is like this.
    fn until(&self, is_it: impl Fn(&PlayerInfo) -> bool) -> PlayerInfo {
        until(|| self.player(), is_it)
    }
}

fn until<T: std::fmt::Debug>(get: impl Fn() -> T, is_it: impl Fn(&T) -> bool) -> T {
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
struct Numbers {
    decoded: AtomicUsize,
    /// Fails for sources with this in their name.
    broken: Mutex<Option<String>>,
}

const RATE: u32 = 1000;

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

fn wav(rate: u32, channels: u16, samples: &[u8]) -> Vec<u8> {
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
struct Speaker {
    open: Arc<Mutex<Vec<Opening>>>,
    opened: AtomicUsize,
    is_broken: Mutex<bool>,
}

struct Opening {
    number: usize,
    format: AudioFormat,
    fill: Fill,
    on_lost: OnLost,
}

struct Open(Arc<Mutex<Vec<Opening>>>, usize);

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
    fn is_open(&self) -> bool {
        !self.open.lock().unwrap().is_empty()
    }

    /// The next samples for the only stream, as whole numbers.
    fn hear(&self, count: usize) -> Vec<i32> {
        let mut open = self.open.lock().unwrap();
        assert_eq!(open.len(), 1);
        let mut samples = vec![9.0; count * open[0].format.channels];
        (open[0].fill)(&mut samples, Duration::ZERO);
        samples.into_iter().map(|sample| (sample * 32768.0).round() as i32).collect()
    }

    fn lose(&self) {
        let mut lost = self.open.lock().unwrap().remove(0);
        (lost.on_lost)(AppError::not_found("It was unplugged"));
    }
}

// The same lines as C#

fn text<T: ToString>(value: Option<T>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn flag(is_it: bool) -> &'static str {
    if is_it {
        "True"
    } else {
        "False"
    }
}

fn numbers(values: &[usize]) -> String {
    values.iter().map(usize::to_string).collect::<Vec<_>>().join(",")
}

fn digest(data: &[u8]) -> String {
    let hash = data.iter().fold(2166136261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16777619));
    format!("{}:{hash}", data.len())
}

fn type_and_id(id: Option<SoundId>) -> String {
    let (letter, number) = id.map(|id| (id.kind.to_string(), id.number.to_string())).unwrap_or_default();
    format!("{letter}|{number}")
}

fn note(note: &ProjectNote, text: &Localization) -> String {
    match note {
        ProjectNote::Own { events, sound_defs, legacy } => {
            text.format(if *legacy { "SOUND_Fev_Info_Legacy" } else { "SOUND_Fev_Info" }, &[events, sound_defs])
        }
        ProjectNote::Empty { reason } => reason.clone().unwrap_or_else(|| text.get("SOUND_Fev_Empty").to_owned()),
        ProjectNote::Shared(projects) => {
            let projects: Vec<_> = projects.iter().map(|(name, count)| format!("{name} ({count})")).collect();
            text.format("SOUND_Fev_Info_Shared", &[&projects.join(", ")])
        }
        ProjectNote::Language { project, events } => text.format("SOUND_Fev_Info_Language", &[project, events]),
    }
}

/// Reads a bank, and tells about it as C# does.
fn open_bank(world: &World, path: &str) -> Opened {
    let id = world.bank(path);
    let Ok(loaded) = load_bank(&world.cx(), id) else {
        world.read(|_, sounds| {
            assert!(matches!(sounds.state(sounds.find_bank(id).unwrap()), BankState::Failed(_)), "{path}");
        });
        return Opened { failed: true, ..Opened::default() };
    };
    let mut status = status(world, id, &loaded);
    // Files are compared in the background
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(200) {
        thread::sleep(Duration::from_millis(5));
        status = self::status(world, id, &loaded);
    }

    let mut exported = vec![export(world, id, &loaded, "Wav")];
    let opened = world.read(|project, sounds| {
        let texts = project.shared.get::<Localization>();
        let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
        let bank = sounds.find_bank(id).unwrap();
        let file = &sounds.files().banks[bank];
        let formats = loaded.formats.iter().map(|format| match format {
            BankFormat::Fmod { version, codec, encrypted: true } => format!("{version} {codec} (encrypted)"),
            BankFormat::Fmod { version, codec, encrypted: false } => format!("{version} {codec}"),
            BankFormat::Wwise { version } => format!("Wwise v{version}"),
        });
        let sound_lines = loaded.sounds.iter().enumerate().map(|(index, sound)| {
            let format = sounds.format_of(bank, sound);
            let source = sounds.source(bank, &loaded, index);
            let data = source.as_ref().map(|source| source.data.read().unwrap());
            let is_not_audio = sound.place == Place::NotAudio;
            assert_eq!(source.is_some(), sound.can_play());
            [
                index.to_string(),
                sound.media.to_string(),
                sound.display_name(),
                text(sound.source_file.as_ref()),
                type_and_id(sound.sound_id),
                text(sound.sound_id.and_then(|id| name_of_sound(aliases, id))),
                text(sound.inner_file.as_ref()),
                if is_not_audio { String::new() } else { format.codec },
                format.sample_rate.to_string(),
                format.channels.to_string(),
                (format.seconds.to_bits() as i64).to_string(),
                flag(format.is_approximate).to_owned(),
                sound.loop_start.map_or(-1, |at| at as i32).to_string(),
                sound.loop_end.map_or(-1, |at| at as i32).to_string(),
                flag(sound.is_streamed()).to_owned(),
                text(sound.stream_path().map(|path| path.as_str())),
                sound.object_count.to_string(),
                flag(is_not_audio).to_owned(),
                flag(sound.can_play()).to_owned(),
                text(source.as_ref().map(|source| &source.name)),
                text(source.as_ref().map(|source| source.extension)),
                source.as_ref().map_or(0, |source| source.number).to_string(),
                text(data.map(|data| digest(&data))),
                numbers(&sound.played_by),
            ]
            .join("|")
        });
        let sound_lines = sound_lines.collect();
        let event_lines = loaded.events.iter().enumerate().map(|(index, event)| {
            let source = match event.name_source {
                NameSource::Unknown => "None",
                NameSource::List => "Table",
                NameSource::Rule => "Rule",
                NameSource::Guess => "Guess",
                NameSource::Project => "Fev",
            };
            let (counts, layers) = match &event.kind {
                EventKind::Wwise { play, stop, other } => {
                    (format!("{play}|{stop}|{other}|{}|False", event.external), "0|False|".to_owned())
                }
                EventKind::Fmod { layers, is_unread, sound_defs } => (
                    format!("1|0|0|{}|True", event.external),
                    format!("{layers}|{}|{}", flag(*is_unread), sound_defs.join(",")),
                ),
            };
            let alias = text(event.sound_id.and_then(|id| name_of_sound(aliases, id)));
            let (id, name) = (event.id, event.display_name());
            let sound = type_and_id(event.sound_id);
            format!("{index}|{id}|{name}|{source}|{sound}|{alias}|{counts}|{layers}|{}", numbers(&event.sounds))
        });
        let notes = loaded.projects.iter().map(|found| note(found, &texts)).collect::<Vec<_>>().join("; ");
        Opened {
            failed: false,
            format_info: formats.collect::<Vec<_>>().join(", "),
            event_count: loaded.event_count,
            generated_count: loaded.generated_count,
            fev_info: Some(notes).filter(|notes| !notes.is_empty()),
            file_alias: Some(name_of_bank(aliases, &file.name).unwrap_or_default().to_owned()),
            status: status.clone(),
            in_project: sounds.files().is_in_project(&file.path),
            sounds: sound_lines,
            events: event_lines.collect(),
            exported: Vec::new(),
        }
    });
    if world.read(|_, sounds| sounds.files().is_wwise()) {
        exported.push(export(world, id, &loaded, "Wem"));
    }
    Opened { exported, ..opened }
}

fn status(world: &World, id: u32, loaded: &LoadedBank) -> String {
    world.read(|_, sounds| {
        let bank = sounds.find_bank(id).unwrap();
        let of_sounds = (0..loaded.sounds.len()).map(|index| sounds.sound_status(bank, loaded, index));
        let all = std::iter::once(sounds.bank_status(bank)).chain(of_sounds);
        all.map(|status| format!("{status:?}")).collect::<Vec<_>>().join(" ")
    })
}

/// Exports a whole bank, and gives the sounds with the names of their files.
fn export(world: &World, id: u32, loaded: &Arc<LoadedBank>, format: &str) -> Vec<String> {
    let folder = world.folder.join("export");
    let args = json!({ "what": { "kind": "Bank", "bank": id }, "format": format, "folder": folder });
    let report = world.task("sound/export", args);
    assert_eq!((report["failed"].as_u64(), report["firstError"].as_str()), (Some(0), None));

    let extension = format!(".{}", format.to_lowercase());
    let of_bank = PathBuf::from(report["folder"].as_str().unwrap());
    assert_eq!(of_bank.parent().unwrap(), folder);
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for file in fs::read_dir(&of_bank).unwrap() {
        let file = file.unwrap();
        let name = file.file_name().into_string().unwrap();
        files.insert(name.strip_suffix(&extension).unwrap().to_owned(), fs::read(file.path()).unwrap());
    }
    fs::remove_dir_all(&folder).unwrap();

    // Which sound went to which file isn't told, so it is worked out from the names, and checked by what is in them
    let names = world.read(|_, sounds| {
        let bank = sounds.find_bank(id).unwrap();
        let kind = sounds.files().banks[bank].kind;
        let mut used = HashSet::new();
        let mut names = Vec::new();
        for (index, sound) in loaded.sounds.iter().enumerate().filter(|(_, sound)| sound.can_play()) {
            let mut name = backend::file_name(sound, index, kind);
            if !used.insert(name.to_lowercase()) {
                name = format!("{name}_{index}");
            }
            let data = sounds.source(bank, loaded, index).unwrap().data.read().unwrap();
            match format {
                "Wem" => assert_eq!(files[&name], *data),
                _ => assert_eq!(files[&name].len(), 44 + 8 * data.len()),
            }
            names.push((index, name));
        }
        names
    });
    assert_eq!(names.iter().map(|(_, name)| name).collect::<BTreeSet<_>>(), files.keys().collect());
    names.into_iter().map(|(index, name)| format!("{index}|{name}{extension}")).collect()
}

#[track_caller]
fn assert_same(expected: &BTreeMap<String, Opened>, world: &World, when: &str) {
    for (path, expected) in expected {
        let found = open_bank(world, path);
        // C# has no name in two ways
        let expected = Opened { file_alias: Some(expected.file_alias.clone().unwrap_or_default()), ..expected.clone() };
        let found = Opened { file_alias: Some(found.file_alias.clone().unwrap_or_default()), ..found };
        assert_eq!(found, expected, "{path} {when}");
    }
}

/// Reads the banks of a game, looks for sounds, and brings back those of the game, as C# does.
fn compare(name: &str) {
    let case: Case = fixture(name);
    let mut world = World::of(&case);
    let overview = world.call("sound/overview", Value::Null);
    assert_eq!(overview["bankCount"], case.bank_count);
    assert_eq!(overview["streamedCount"], case.streamed_wem_count);
    assert_eq!(overview["canEdit"], matches!(name, "er" | "nr" | "ac6"));
    assert_same(&case.opened, &world, "when it is read");

    match &case.index {
        None => {
            assert!(world.try_task("sound/search", json!("1")).is_err());
            assert!(world.try_task("sound/index", Value::Null).is_err());
        }
        Some(index) => {
            for (text, expected) in index {
                let found = world.task("sound/search", json!(text));
                let line = |found: &Value| {
                    let (label, event, link) = (&found["label"], &found["event"], &found["link"]);
                    let [label, event, link] = [label, event, link].map(|text| text.as_str().unwrap());
                    format!("{label}|{}|{link}/play", type_and_id(parse_sound_id(event)))
                };
                assert_eq!(found.as_array().unwrap().iter().map(line).collect::<Vec<_>>(), *expected, "{text}");
            }
        }
    }

    let Some(edits) = &case.edits else { return };
    let before = world.files();
    for sound in &edits.reverted {
        let (path, media) = sound.split_once('|').unwrap();
        world.revert(path, media.parse().unwrap());
    }
    // Until all banks were searched it names the sounds
    assert_eq!(world.unsaved().len(), edits.reverted.len());
    assert_eq!(world.call("sound/overview", Value::Null)["filesToSave"], Value::Null);
    world.task("sound/find-edited-banks", Value::Null);
    let mut pending = world.unsaved();
    pending.sort();
    assert_eq!(pending, edits.pending);
    let affected = world.read(|_, sounds| {
        let banks = sounds.files().banks.iter().enumerate();
        let edited = banks.filter(|(index, _)| sounds.is_edited(*index));
        edited.map(|(_, bank)| bank.path.as_str().to_owned()).collect::<BTreeSet<_>>()
    });
    assert_eq!(affected, edits.affected.iter().cloned().collect());
    assert_same(&edits.unsaved, &world, "with sounds that aren't saved");

    let report = world.save();
    assert_eq!(report.failed, []);
    assert_eq!(report.warnings.len(), usize::from(!edits.unreadable.is_empty()));
    assert!(edits.unreadable.iter().all(|bank| report.warnings[0].contains(bank)), "{:?}", report.warnings);
    let saved = world.changed(&before);
    assert_eq!(saved.keys().collect::<Vec<_>>(), edits.saved.keys().collect::<Vec<_>>());
    for (file, data) in &saved {
        assert!(*data == from_base64(&edits.saved[file]), "{file} is another");
    }
    assert_eq!(world.unsaved(), [""; 0]);
    assert_same(&edits.after, &world, "after it was saved");
    world.open();
    assert_same(&edits.after, &world, "when it is opened again");
}

#[test]
fn elden_ring() {
    compare("er");
}

#[test]
fn armored_core() {
    compare("ac6");
}

#[test]
fn nightreign() {
    compare("nr");
}

#[test]
fn duskbloods() {
    compare("db_nt");
}

#[test]
fn dark_souls() {
    compare("ds1r");
}

#[test]
fn dark_souls_2() {
    compare("ds2");
}

#[test]
fn scholar_of_the_first_sin() {
    compare("ds2s");
}

#[test]
fn dark_souls_3() {
    compare("ds3");
}

#[test]
fn bloodborne() {
    compare("bb");
}

#[test]
fn sekiro() {
    compare("sdt");
}

/// The banks of the real games' file lists.
#[test]
fn lists_of_banks() {
    for (name, expected) in fixture::<BTreeMap<String, List>>("lists") {
        let game = game(&name);
        let world = World::new(game, &BTreeMap::new());
        let lines: Vec<_> = world.read(|project, sounds| {
            let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
            assert_eq!(sounds.files().streamed_count(), expected.streamed_wem_count, "{name}");
            let line = |bank: &backend::BankFile| {
                let kind = match bank.kind {
                    backend::BankKind::Fsb => "Fsb",
                    backend::BankKind::FsbBinder => "FsbBinder",
                    backend::BankKind::Wwise => "WwiseBank",
                };
                let alias = text(name_of_bank(aliases, &bank.name));
                format!("{}|{}|{}|{}|{kind}|{alias}", bank.path, bank.name, bank.group, bank.language)
            };
            sounds.files().banks.iter().map(line).collect()
        });
        assert_eq!((lines.first(), lines.last()), (expected.first.as_ref(), expected.last.as_ref()), "{name}");
        assert_eq!(lines.len(), expected.count, "{name}");
        let bytes = lines.iter().flat_map(|line| line.bytes().chain(*b"\n"));
        let hash = bytes.fold(0xcbf29ce484222325u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100000001b3));
        assert_eq!(format!("{hash:016x}"), expected.hash, "{name}");
    }
}

// What it does beside that

fn elden_ring_world() -> (World, Case) {
    let case = fixture("er");
    (World::of(&case), case)
}

const MAIN: &str = "/cs_main.bnk";
const BOSS: &str = "/cs_c3250.bnk";

#[test]
fn undo_brings_back_and_a_save_ends_the_history() {
    let (world, _) = elden_ring_world();
    let (sound, streamed) = (world.sound(MAIN, 15243803), world.sound(BOSS, 1003515668));
    let look = || {
        world.read(|project, sounds| {
            let (bank, loaded, index) = sounds.find_sound(sound).unwrap();
            let format = sounds.format_of(bank, &loaded.sounds[index]);
            let status = sounds.sound_status(bank, loaded, index);
            (format.codec, status, sounds.edit_count(), project.documents().is_unsaved(sounds.edits_doc()))
        })
    };
    let step = |undo: bool| {
        let step = |project: &mut Project| if undo { project.undo(HISTORY) } else { project.redo(HISTORY) };
        world.edit(step).is_some()
    };
    until(look, |now| now.1 == VanillaStatus::Modified);
    let pcm = ("PCM".to_owned(), VanillaStatus::Modified, 0, false);
    let vorbis = |count| ("Vorbis".to_owned(), VanillaStatus::Unchanged, count, true);
    assert_eq!(look(), pcm);

    world.revert(MAIN, 15243803);
    assert_eq!(look(), vorbis(1));
    world.revert(BOSS, 1003515668);
    assert_eq!(look(), vorbis(2));
    world.call("sound/discard", json!({ "history": HISTORY, "sound": sound }));
    assert_eq!(look(), ("PCM".to_owned(), VanillaStatus::Modified, 1, true));
    // Nothing is left to discard, so this is no step
    world.call("sound/discard", json!({ "history": HISTORY, "sound": sound }));
    for _ in 0..2 {
        assert!(step(true));
        assert_eq!(look(), vorbis(2));
        assert!(step(true));
        assert_eq!(look(), vorbis(1));
        assert!(step(true));
        assert_eq!(look(), pcm);
        assert!(!step(true));
        assert!(step(false) && step(false) && step(false));
        assert_eq!(look().2, 1);
        assert!(!step(false));
    }

    assert_eq!(world.save().failed, []);
    assert!(!step(true));
    assert_eq!(world.save(), SaveReport::default());
    // The banks were read again. What is in them has the ids that it had
    assert_eq!((world.sound(MAIN, 15243803), world.sound(BOSS, 1003515668)), (sound, streamed));
    assert!(!world.read(|project, sounds| project.documents().is_unsaved(sounds.edits_doc())));
}

/// The size of the streamed file before the save is in the banks. A second try must still know it.
#[test]
fn a_save_that_failed_in_part_is_done_later() {
    let (world, case) = elden_ring_world();
    let edits = case.edits.unwrap();
    let before = world.files();
    for sound in &edits.reverted {
        let (path, media) = sound.split_once('|').unwrap();
        world.revert(path, media.parse().unwrap());
    }
    let in_the_way = world.folder.join("project/sd/cs_smain.bnk");
    fs::create_dir_all(in_the_way.join("folder")).unwrap();

    let report = world.save();
    assert_eq!(report.failed.iter().map(|failed| failed.name.as_str()).collect::<Vec<_>>(), ["/cs_smain.bnk"]);
    assert_eq!(world.call("sound/overview", Value::Null)["editCount"], edits.reverted.len());
    assert_eq!(world.unsaved().len(), edits.pending.len());

    fs::remove_dir_all(&in_the_way).unwrap();
    assert_eq!(world.save().failed, []);
    let saved = world.changed(&before);
    assert_eq!(saved.keys().collect::<Vec<_>>(), edits.saved.keys().collect::<Vec<_>>());
    assert!(saved.iter().all(|(file, data)| *data == from_base64(&edits.saved[file])));
    assert_eq!(world.unsaved(), [""; 0]);
}

/// Another program took the sound out of the project's bank. The edit goes with the save as in C#, or it would stay for good.
#[test]
fn an_edit_that_no_file_needs() {
    let (world, _) = elden_ring_world();
    // The only bank with this sound
    let sound = world.sound(BOSS, 888);
    fs::copy(world.folder.join("game/cs_smain.bnk"), world.folder.join("project/sd/cs_c3250.bnk")).unwrap();
    world.task("sound/revert", json!({ "history": HISTORY, "sound": sound }));
    assert_eq!(world.save(), SaveReport::default());
    let is_unsaved = world.read(|project, sounds| project.documents().is_unsaved(sounds.edits_doc()));
    assert_eq!((world.call("sound/overview", Value::Null)["editCount"].clone(), is_unsaved), (json!(0), false));
}

#[test]
fn an_edit_during_a_save_stays() {
    for _ in 0..5 {
        let (world, _) = elden_ring_world();
        let sound = world.sound(MAIN, 15243803);
        world.revert(MAIN, 15243803);
        world.task("sound/find-edited-banks", Value::Null);
        world.events.lock().unwrap().clear();
        let again = thread::scope(|scope| {
            let saving = scope.spawn(|| world.save());
            let is_saving = || world.read(|project, _| project.is_saving()) || saving.is_finished();
            until(is_saving, |is_saving| *is_saving);
            // Fails when the save was quicker, as the bank has to be read again then
            let again = world.try_task("sound/revert", json!({ "history": HISTORY, "sound": sound }));
            assert_eq!(saving.join().unwrap().failed, []);
            again
        });
        assert_eq!(world.read(|_, sounds| sounds.edit_count()), usize::from(again.is_ok()));
        // Who shows the bank hears that it has to be read again
        let bank = DocId(world.bank(MAIN));
        let events = world.events.lock().unwrap();
        let mut changes = events.iter().filter_map(|event| match event {
            sb_contract::Event::DocChanged(change) => Some(change),
            _ => None,
        });
        assert!(changes.any(|change| change.docs.contains(&bank)));
    }
}

#[test]
fn sounds_that_cannot_be_brought_back() {
    let (world, _) = elden_ring_world();
    let revert = |world: &World, sound: u32| {
        world.try_task("sound/revert", json!({ "history": HISTORY, "sound": sound })).unwrap_err()
    };
    // Only the project has it
    let error = revert(&world, world.sound(MAIN, 902));
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(error.message.contains("902"), "{error}");
    assert_eq!(revert(&world, 1).code, ErrorCode::NotFound);
    // An event isn't a sound
    assert_eq!(revert(&world, world.event(MAIN, "Play_s000806100")).code, ErrorCode::NotFound);

    let other = World::of(&fixture("ds3"));
    let loaded = other.load("/sound/fdp_c1070.fsb");
    assert_eq!(revert(&other, loaded.sound_id(0)).code, ErrorCode::Unsupported);
}

#[test]
fn a_bank_is_read_once_and_again_after_it_failed() {
    let (world, _) = elden_ring_world();
    let id = world.bank(MAIN);
    let loaded: Vec<_> = thread::scope(|scope| {
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(|| load_bank(&world.cx(), id).unwrap())).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    assert!(loaded.iter().all(|bank| Arc::ptr_eq(bank, &loaded[0])));
    let list = world.read(|_, sounds| sounds.list_doc());
    let told = world.events.lock().unwrap().iter().any(|event| match event {
        sb_contract::Event::DocChanged(change) => {
            change.docs == [list, DocId(id)] && change.ids == ChangedIds::These(vec![id])
        }
        _ => false,
    });
    assert!(told);

    let path = "/enus/vc801.bnk";
    let id = world.bank(path);
    world.try_task("sound/load-bank", json!(id)).unwrap_err();
    fs::copy(world.folder.join("game/cs_smain.bnk"), world.folder.join("game/enus/vc801.bnk")).unwrap();
    world.task("sound/load-bank", json!(id));
    assert_eq!(world.load(path).sounds.len(), 1);
}

/// The samples of the sound that the decoder made, from one on.
fn expected(data: &[u8], from: usize, count: usize) -> Vec<i32> {
    (from..from + count).map(|index| i32::from(data[index % data.len()]) * 100).collect()
}

#[test]
fn plays_a_sound() {
    let (world, _) = elden_ring_world();
    let sound = world.sound(MAIN, 901);
    let data = world.read(|_, sounds| {
        let (bank, loaded, index) = sounds.find_sound(sound).unwrap();
        sounds.source(bank, loaded, index).unwrap().data.read().unwrap()
    });
    let length = data.len() * 4;
    let seconds = |samples: usize| samples as f64 / f64::from(RATE);
    // The volume is the last one that the user chose
    assert_eq!(world.player().volume, 0.8);
    assert_eq!(world.call("sound/set-volume", json!(1.0))["volume"], 1.0);
    assert_eq!(world.host.shared.get::<Settings>().sound_editor.SoundEditor_Volume, 1.0);

    let info = world.call("sound/play", json!(sound));
    assert_eq!((info["sound"].as_u64(), info["name"].as_str()), (Some(u64::from(sound)), Some("/cs_main.bnk#901")));
    let info = world.until(|info| info.state == PlayerState::Playing && info.decoded > 0.5);
    assert_eq!((info.duration, info.sound), (seconds(length), Some(sound)));
    until(|| world.speaker.is_open(), |is_open| *is_open);
    assert_eq!(world.speaker.hear(300), expected(&data, 0, 300));
    assert_eq!(world.speaker.hear(300), expected(&data, 300, 300));

    // Silence, and the place stays
    world.call("sound/pause", Value::Null);
    assert_eq!(world.speaker.hear(50), [0; 50]);
    assert_eq!(world.player().state, PlayerState::Paused);
    world.call("sound/pause", Value::Null);
    world.call("sound/set-volume", json!(0.5));
    assert_eq!(world.speaker.hear(2), expected(&data, 600, 2).iter().map(|value| value / 2).collect::<Vec<_>>());
    world.call("sound/set-volume", json!(7));
    assert_eq!(world.player().volume, 1.0);

    world.call("sound/seek", json!(0.1));
    assert_eq!(world.player().position, 0.1);
    assert_eq!(world.speaker.hear(5), expected(&data, 100, 5));
    // A place behind the end is the last sample
    world.call("sound/set-loop", json!(true));
    assert!(world.host.shared.get::<Settings>().sound_editor.SoundEditor_Loop);
    world.call("sound/seek", json!(1e9));
    let around = world.speaker.hear(4);
    assert_eq!(around, [expected(&data, length - 1, 1), expected(&data, 0, 3)].concat());
    assert_eq!(world.player().state, PlayerState::Playing);

    world.call("sound/set-loop", json!(false));
    world.call("sound/seek", json!(seconds(length - 2)));
    assert_eq!(world.speaker.hear(4), [expected(&data, length - 2, 2), vec![0, 0]].concat());
    world.until(|info| info.state == PlayerState::Stopped);
    until(|| world.speaker.is_open(), |is_open| !is_open);

    // It goes on from a place after its end, and is decoded once
    world.call("sound/seek", json!(0.2));
    until(|| world.speaker.is_open(), |is_open| *is_open);
    assert_eq!(world.speaker.hear(3), expected(&data, 200, 3));
    world.call("sound/stop", Value::Null);
    world.call("sound/pause", Value::Null);
    until(|| world.speaker.is_open(), |is_open| *is_open);
    world.until(|info| info.state == PlayerState::Playing && info.position == 0.0);
    assert_eq!(world.decoder.decoded.load(Relaxed), 1);

    // Another version of it is another sound
    world.call("sound/stop", Value::Null);
    until(|| world.speaker.is_open(), |is_open| !is_open);
}

#[test]
fn a_sound_that_plays_is_replaced() {
    let (world, _) = elden_ring_world();
    let sound = world.sound(MAIN, 15243803);
    world.call("sound/play", json!(sound));
    world.until(|info| info.state == PlayerState::Playing);
    world.revert(BOSS, 1003515668);
    assert_eq!(world.player().state, PlayerState::Playing);
    // The same sound in another bank
    world.revert(BOSS, 15243803);
    assert_eq!(world.player().state, PlayerState::Stopped);
    world.call("sound/play", json!(sound));
    // The game's is longer
    let info = world.until(|info| info.state == PlayerState::Playing && info.decoded == info.duration);
    assert_eq!(info.duration, 394.0 * 4.0 / f64::from(RATE));
    SoundEditor.load(&world.cx()).unwrap();
    until(|| world.speaker.is_open(), |is_open| !is_open);
}

/// A device that ends when its thread does, and calls the player until then. Those of the system do so.
#[derive(Default)]
struct Busy {
    opened: Arc<AtomicUsize>,
    closed: Arc<AtomicUsize>,
}

struct BusyStream {
    is_over: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    closed: Arc<AtomicUsize>,
}

impl AudioStream for BusyStream {}

impl Drop for BusyStream {
    fn drop(&mut self) {
        self.is_over.store(true, Relaxed);
        self.thread.take().unwrap().join().unwrap();
        self.closed.fetch_add(1, Relaxed);
    }
}

impl AudioOutput for Busy {
    fn open(&self, format: AudioFormat, mut fill: Fill, _: OnLost) -> Result<Box<dyn AudioStream>> {
        self.opened.fetch_add(1, Relaxed);
        let is_over = Arc::<AtomicBool>::default();
        let over = is_over.clone();
        let thread = thread::spawn(move || {
            let mut buffer = vec![0.0; format.channels];
            while !over.load(Relaxed) {
                fill(&mut buffer, Duration::ZERO);
            }
        });
        Ok(Box::new(BusyStream { is_over, thread: Some(thread), closed: self.closed.clone() }))
    }
}

/// The player must not hold its lock while it closes the device, or both wait for each other for good.
#[test]
fn a_device_that_waits_when_it_is_closed() {
    let (done, is_done) = std::sync::mpsc::channel();
    // Not with `until`: a player that hangs can't be asked or dropped
    thread::spawn(move || {
        let busy = Busy::default();
        let (opened, closed) = (busy.opened.clone(), busy.closed.clone());
        let player = Player::new(Arc::new(Numbers::default()), Arc::new(busy), || {});
        let wait = |count: &AtomicUsize, round: usize| {
            while count.load(Relaxed) < round {
                thread::sleep(Duration::from_millis(1));
            }
        };
        for round in 1..=40 {
            player.play(1, source("busy", 1, b"01"));
            if round % 2 == 0 {
                wait(&opened, round);
                player.stop();
            }
            wait(&closed, round);
        }
        done.send(player.info().state).unwrap();
    });
    let state = is_done.recv_timeout(Duration::from_secs(20)).expect("the player hangs");
    assert_eq!(state, PlayerState::Stopped);
}

#[test]
fn a_number_that_is_stopped_before_it_is_found() {
    for _ in 0..5 {
        let (world, _) = elden_ring_world();
        let task = serde_json::from_value(world.call("sound/play-number", json!({ "number": 325008100 }))).unwrap();
        world.call("sound/stop", Value::Null);
        let result = world.host.shared.tasks().wait(task).unwrap();
        let info: Value = serde_json::from_str(&result.into_json().unwrap()).unwrap();
        // The stop may have come before the task began
        if info["state"] == "Stopped" {
            assert_eq!(world.player().state, PlayerState::Stopped);
            assert_eq!(world.speaker.opened.load(Relaxed), 0);
        }
    }
}

#[test]
fn a_device_that_is_gone() {
    let (world, _) = elden_ring_world();
    let sound = world.sound(MAIN, 901);
    world.call("sound/set-volume", json!(1.0));
    world.call("sound/play", json!(sound));
    world.until(|info| info.state == PlayerState::Playing && info.decoded == info.duration);
    for opened in 1..=3 {
        until(|| world.speaker.is_open(), |is_open| *is_open);
        assert_eq!(world.speaker.opened.load(Relaxed), opened);
        world.speaker.hear(10);
        world.speaker.lose();
    }
    // After that it gives up
    until(|| world.speaker.opened.load(Relaxed), |opened| *opened == 4);
    until(|| world.speaker.is_open(), |is_open| *is_open);
    world.speaker.lose();
    let info = world.until(|info| info.state == PlayerState::Failed);
    assert!(info.error.unwrap().message.contains("unplugged"));

    *world.speaker.is_broken.lock().unwrap() = true;
    world.call("sound/play", json!(sound));
    let info = world.until(|info| info.state == PlayerState::Failed);
    assert_eq!(info.error.unwrap().message, "There is no audio device");
    *world.speaker.is_broken.lock().unwrap() = false;
    world.call("sound/pause", Value::Null);
    let info = world.until(|info| info.state == PlayerState::Playing);
    assert_eq!(info.error, None);

    *world.decoder.broken.lock().unwrap() = Some("#900".to_owned());
    world.call("sound/play", json!(world.sound(MAIN, 900)));
    let info = world.until(|info| info.state == PlayerState::Failed);
    assert_eq!(info.error.unwrap().message, "It is broken");
}

#[test]
fn plays_events_and_numbers() {
    let (world, _) = elden_ring_world();
    let playing = |info: Value| u32::deserialize(&info["sound"]).unwrap();
    let event = world.event(MAIN, "play_S000806101");
    assert_eq!(playing(world.call("sound/play-event", json!(event))), world.sound(MAIN, 900));
    let error = world.try_call("sound/play-event", json!(world.event(BOSS, "Play_nothing_known"))).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    let not_a_sound = world.try_call("sound/play", json!(event)).unwrap_err();
    assert_eq!(not_a_sound.code, ErrorCode::NotFound);

    // As a param has it, and as an animation does with a type of its own. One that fits nothing finds every type
    for args in [json!({ "number": 325008100 }), json!({ "number": 325008100, "soundType": 5 })] {
        assert_eq!(playing(world.task("sound/play-number", args)), world.sound(BOSS, 15243803));
    }
    let find = |args: Value| {
        let found = world.task("sound/find", args);
        found.as_array().unwrap().iter().map(|found| found["event"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    // In the bank for all languages and in the English one
    assert_eq!(find(json!({ "number": 806100, "soundType": 5 })), ["Play_s000806100"; 2]);
    assert_eq!(find(json!({ "number": 4 })), [""; 0]);
    assert_eq!(find(json!({ "number": -1 })), [""; 0]);
    let error = world.try_task("sound/play-number", json!({ "number": 4 })).unwrap_err();
    assert!(error.code == ErrorCode::NotFound && error.message.contains('4'), "{error}");
    assert_eq!(world.player().state, PlayerState::Stopped);
}

#[test]
fn fields_lead_to_sounds() {
    let (world, _) = elden_ring_world();
    let resolve = |link: &Link, id: i64| {
        world.host.read_project(world.id, |project| Ok(reference_helpers::resolve(project, link, id))).unwrap()
    };
    let sound = |letter: Option<&str>| Link::Sound { letter: letter.map(str::to_owned) };
    assert_eq!(resolve(&Link::Effect, 806100), None);
    world.events.lock().unwrap().clear();
    // The index is built in the background, and everything is told when it is there
    let first = resolve(&sound(None), 806100);
    assert!(matches!(first, Some(Resolved::Reading | Resolved::Found(_))), "{first:?}");
    let resolved = until(|| resolve(&sound(None), 806100), |resolved| *resolved != Some(Resolved::Reading));
    let place = |text: &str, bank: &str| Found {
        text: text.to_owned(),
        command: format!("sound/event/{bank}/Play_s000806100"),
        play: Some(format!("sound/event/{bank}/Play_s000806100/play")),
        new_view: None,
    };
    let both = vec![
        place("Play_s000806100  (cs_main)", "|cs_main.bnk"),
        place("Play_s000806100  (cs_main)", "|enus|cs_main.bnk"),
    ];
    assert_eq!(resolved, Some(Resolved::Found(both.clone())));
    let is_told = |events: &Vec<sb_contract::Event>| {
        events.iter().any(|event| matches!(event, sb_contract::Event::DocChanged(change) if change.docs.is_empty()))
    };
    until(|| world.events.lock().unwrap().clone(), is_told);
    // A letter that fits nothing finds every type
    for letter in ["s", "c"] {
        assert_eq!(resolve(&sound(Some(letter)), 806100), Some(Resolved::Found(both.clone())));
    }
    let Some(Resolved::Found(boss)) = resolve(&sound(Some("c")), 325008100) else { panic!() };
    assert_eq!(boss[0].text, "Play_c325008100  (cs_c3250, My Boss)");
    assert_eq!(resolve(&sound(None), 5), Some(Resolved::Found(Vec::new())));

    // Nightreign's example has no list of the events. It is asked for once, and no field asks on and on
    let other = World::of(&fixture("nr"));
    let ask = || {
        let link = sound(None);
        other.host.read_project(other.id, |project| Ok(reference_helpers::resolve(project, &link, 1))).unwrap()
    };
    until(ask, |resolved| *resolved == Some(Resolved::Failed));
    assert_eq!(ask(), Some(Resolved::Failed));
    other.edit(|project| {
        SoundEditor.unload(project);
        Ok(())
    });
    assert_eq!(ask(), None);
}

#[test]
fn a_name_for_a_sound() {
    let (world, _) = elden_ring_world();
    let names = |text: &str| {
        let found = world.task("sound/search", json!(text));
        found.as_array().unwrap().iter().map(|found| found["alias"].clone()).collect::<Vec<_>>()
    };
    let before = names("325008100");
    assert!(!before.is_empty() && before.iter().all(|name| name == "Loud Roar"));
    let file = world.folder.join("project/.smithbox/Assets/Aliases/Sounds.json");
    let report = world.task("sound/set-alias", json!({ "number": "325008100", "name": "Quiet Roar" }));
    assert_eq!(report["failed"], json!([]));
    assert_eq!(names("quiet"), vec!["Quiet Roar"; before.len()]);
    world.task("sound/set-alias", json!({ "number": "325008101", "name": "New" }));
    let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let of = |id: &str| saved.as_array().unwrap().iter().find(|alias| alias["ID"] == id).cloned().unwrap();
    assert_eq!(of("325008100")["Name"], "Quiet Roar");
    assert_eq!((&of("325008101")["Name"], &of("325008101")["Tags"]), (&json!("New"), &json!(["sound"])));
    world.task("sound/set-alias", json!({ "number": "325008100", "name": " " }));
    assert_eq!(names("325008100"), vec![Value::Null; before.len()]);
    let aliases = world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().aliases.clone());
    assert_eq!(aliases.name(AliasType::Sounds, "325008101"), Some("New"));
}

fn names_in(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
    names.collect::<BTreeSet<_>>().into_iter().collect()
}

#[test]
fn exports_what_is_chosen() {
    let (world, _) = elden_ring_world();
    let folder = world.folder.join("out");
    fs::create_dir_all(&folder).unwrap();
    let export = |what: Value, format: &str| {
        let args = json!({ "what": what, "format": format, "folder": folder });
        world.try_task("sound/export", args)
    };
    let [first, loud] = [15243803, 900].map(|media| world.sound(MAIN, media));

    // One sound goes to the folder itself. What isn't saved counts
    world.revert(MAIN, 15243803);
    let report = export(json!({ "kind": "Sound", "sound": first }), "Wem").unwrap();
    assert_eq!(report["folder"], json!(folder));
    let wem = fs::read(folder.join("15243803_c325008100_01.wem")).unwrap();
    assert_eq!(wem.len(), 394);
    fs::remove_file(folder.join("15243803_c325008100_01.wem")).unwrap();

    let report = export(json!({ "kind": "Sounds", "sounds": [first, loud] }), "Wav").unwrap();
    assert_eq!((&report["done"], &report["total"]), (&json!(2), &json!(2)));
    assert_eq!(names_in(&folder.join("cs_main_filtered")), ["15243803_c325008100_01.wav", "900.wav"]);
    export(json!({ "kind": "Event", "event": world.event(MAIN, "Play_s000806100") }), "Wem").unwrap();
    assert_eq!(names_in(&folder.join("Play_s000806100")), ["15243803_c325008100_01.wem"]);
    // It wasn't loaded before
    export(json!({ "kind": "Bank", "bank": world.bank("/enus/cs_main.bnk") }), "Wem").unwrap();
    assert_eq!(names_in(&folder.join("cs_main_enus")).len(), 3);
    assert_eq!(names_in(&folder), ["Play_s000806100", "cs_main_enus", "cs_main_filtered"]);

    // One that fails leaves nothing, and the others are there
    *world.decoder.broken.lock().unwrap() = Some("#900".to_owned());
    fs::remove_dir_all(folder.join("cs_main_filtered")).unwrap();
    let report = export(json!({ "kind": "Sounds", "sounds": [first, loud] }), "Wav").unwrap();
    assert_eq!((&report["done"], &report["failed"]), (&json!(1), &json!(1)));
    assert_eq!(report["firstError"], "900: It is broken");
    assert_eq!(names_in(&folder.join("cs_main_filtered")), ["15243803_c325008100_01.wav"]);

    let other = world.sound(BOSS, 888);
    let refused = [
        export(json!({ "kind": "Sounds", "sounds": [first, other] }), "Wav"),
        export(json!({ "kind": "Sounds", "sounds": [] }), "Wav"),
        world.try_task(
            "sound/export",
            json!({ "what": { "kind": "Sound", "sound": first }, "format": "Wem", "folder": "out" }),
        ),
    ];
    for refused in refused {
        assert_eq!(refused.unwrap_err().code, ErrorCode::Invalid);
    }
}

#[test]
fn asks_for_the_folder_of_an_export() {
    let (world, _) = elden_ring_world();
    let (folder, sound) = (world.folder.join("chosen"), world.sound(MAIN, 900));
    fs::create_dir_all(&folder).unwrap();
    let args = json!({ "what": { "kind": "Sound", "sound": sound }, "format": "Wem" });
    world.platform.answer(PlatformAnswer::Paths { paths: Vec::new() });
    world.platform.answer(PlatformAnswer::Paths { paths: vec![folder.display().to_string()] });
    // The first time the user chose none
    assert_eq!(world.task("sound/export", args.clone()), Value::Null);
    let report = world.task("sound/export", args);
    assert_eq!(report["done"], 1);
    assert_eq!(names_in(&folder), ["900.wem"]);
    let chosen = world.host.shared.get::<Settings>().sound_editor.SoundEditor_Export_Folder.clone();
    assert_eq!(chosen, folder.display().to_string());

    let other = World::of(&fixture("ds3"));
    let args = json!({ "what": { "kind": "Bank", "bank": other.bank("/sound/fdp_c1070.fsb") }, "format": "Wem", "folder": folder });
    assert_eq!(other.try_task("sound/export", args).unwrap_err().code, ErrorCode::Unsupported);
}

/// A decoder whose sound comes in pieces that a test sends. It ends when the test drops the sender.
struct Slow(Mutex<Option<std::sync::mpsc::Receiver<io::Result<Vec<u8>>>>>);

struct Pieces {
    left: Vec<u8>,
    more: std::sync::mpsc::Receiver<io::Result<Vec<u8>>>,
}

impl Read for Pieces {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.left.is_empty() {
            match self.more.recv() {
                Ok(piece) => self.left = piece?,
                Err(_) => return Ok(0),
            }
        }
        let count = buffer.len().min(self.left.len());
        buffer[..count].copy_from_slice(&self.left[..count]);
        self.left.drain(..count);
        Ok(count)
    }
}

impl Decoder for Slow {
    fn check(&self) -> Result<()> {
        Ok(())
    }

    fn info(&self, _: &Source) -> Result<SoundInfo> {
        Err(AppError::unsupported("The test needs none"))
    }

    fn decode(&self, _: &Source) -> Result<Box<dyn Read + Send>> {
        Ok(Box::new(Pieces { left: Vec::new(), more: self.0.lock().unwrap().take().unwrap() }))
    }
}

type Sender = std::sync::mpsc::Sender<io::Result<Vec<u8>>>;

/// A player for one sound that is sent to it.
fn slow_player() -> (Player, Sender, Arc<Speaker>, Arc<AtomicUsize>) {
    let (sender, receiver) = std::sync::mpsc::channel();
    let (speaker, changes) = <(Arc<Speaker>, Arc<AtomicUsize>)>::default();
    let told = changes.clone();
    let decoder = Arc::new(Slow(Mutex::new(Some(receiver))));
    let player = Player::new(decoder, speaker.clone(), move || _ = told.fetch_add(1, Relaxed));
    player.play(5, source("slow", 1, b""));
    (player, sender, speaker, changes)
}

fn source(name: &str, number: u32, data: &'static [u8]) -> Source {
    Source {
        name: name.to_owned(),
        extension: "fsb",
        number,
        key: SourceKey { stamp: 7, part: 0 },
        media: None,
        data: Arc::new(move || Ok(data.into())),
    }
}

/// Stereo with 8000 frames for a second. The left channel counts, the right one is 7.
fn counting(from: i16, count: i16) -> Vec<u8> {
    (from..from + count).flat_map(|at| [at.to_le_bytes(), 7i16.to_le_bytes()].concat()).collect()
}

#[test]
fn plays_while_it_is_decoded() {
    let (player, sender, speaker, changes) = slow_player();
    let is_enough = |info: &PlayerInfo| info.state == PlayerState::Playing;
    // Only its start says how long it is
    let mut file = wav(8000, 2, &counting(0, 1));
    let size = file.len() - 8;
    file[size..size + 4].copy_from_slice(&(20000u32 * 4).to_le_bytes());
    sender.send(Ok(file)).unwrap();
    until(|| speaker.is_open(), |is_open| *is_open);
    let info = until(|| player.info(), |info| info.duration > 0.0);
    assert_eq!((info.state, info.duration), (PlayerState::Loading, 2.5));
    assert_eq!(speaker.hear(3), [0; 6]);

    // 32 KB are read at once
    sender.send(Ok(counting(1, 8191))).unwrap();
    let info = until(|| player.info(), is_enough);
    assert_eq!((info.decoded, changes.load(Relaxed)), (1.024, 1));
    assert_eq!(speaker.hear(3), [0, 7, 1, 7, 2, 7]);
    // Where there is nothing yet it waits
    player.seek(2.0);
    assert_eq!(speaker.hear(2), [8191, 7, 0, 0]);
    assert_eq!(speaker.hear(1), [0, 0]);
    sender.send(Ok(counting(8192, 8192))).unwrap();
    until(|| player.info(), |info| info.decoded == 2.048);
    assert_eq!(speaker.hear(2), [8192, 7, 8193, 7]);

    // What is there stays when the decoder fails, and half a frame at the end is left out
    sender.send(Ok([counting(16384, 2), vec![1, 0]].concat())).unwrap();
    sender.send(Err(io::Error::other("it is damaged"))).unwrap();
    let info = until(|| player.info(), |info| info.duration < 2.5);
    assert_eq!((info.state, info.duration, info.error), (PlayerState::Playing, 16386.0 / 8000.0, None));
    player.seek(16384.0 / 8000.0);
    assert_eq!(speaker.hear(3), [16384, 7, 16385, 7, 0, 0]);
    until(|| player.info(), |info| info.state == PlayerState::Stopped);
}

#[test]
fn a_sound_that_the_decoder_cannot_read() {
    let play = |pieces: Vec<io::Result<Vec<u8>>>| {
        let (player, sender, _, changes) = slow_player();
        pieces.into_iter().for_each(|piece| sender.send(piece).unwrap());
        drop(sender);
        let info = until(|| player.info(), |info| info.state != PlayerState::Loading);
        until(|| changes.load(Relaxed), |changes| *changes > 0);
        (info.state, info.error.map(|error| error.message))
    };
    let failed = |reason: &str| (PlayerState::Failed, Some(format!("vgmstream couldn't decode slow: {reason}")));
    assert_eq!(play(vec![Err(io::Error::other("no such stream"))]), failed("no such stream"));
    assert_eq!(play(vec![Ok(b"failed opening".to_vec())]), failed("there is no sound in it"));
    let mut wide = wav(8000, 2, &[0; 8]);
    wide[34] = 24;
    assert_eq!(play(vec![Ok(wide)]), failed("it has 24 bits for a sample"));
    let start = wav(8000, 2, &[]);
    assert_eq!(play(vec![Ok(start.clone()), Err(io::Error::other("it is damaged"))]), failed("it is damaged"));

    // A sound of no length is over at once
    let (player, sender, speaker, _) = slow_player();
    sender.send(Ok(start)).unwrap();
    drop(sender);
    until(|| player.info(), |info| info.state == PlayerState::Playing);
    assert_eq!(speaker.hear(1), [0, 0]);
    until(|| player.info(), |info| info.state == PlayerState::Stopped);
}

#[test]
fn another_sound_ends_the_one_before() {
    let (speaker, decoder) = <(Arc<Speaker>, Arc<Numbers>)>::default();
    let player = Player::new(decoder.clone(), speaker.clone(), || {});
    let is_playing = |info: &PlayerInfo| info.state == PlayerState::Playing;
    for number in [1, 2, 2, 1] {
        player.play(number, source("two", number, b"0123456789"));
        until(|| player.info(), is_playing);
    }
    until(|| speaker.open.lock().unwrap().len(), |count| *count == 1);
    // The second 2 was still decoded
    assert_eq!(decoder.decoded.load(Relaxed), 3);
    assert_eq!(player.info().sound, Some(1));
    drop(player);
    until(|| speaker.is_open(), |is_open| !is_open);
}

/// A program in place of vgmstream-cli, that writes down what it was asked for.
#[cfg(unix)]
mod vgmstream {
    use std::os::unix::fs::PermissionsExt;

    use ed_sound::backend::Vgmstream;

    use super::*;

    /// Only one at a time: while another test starts a program, that has the file of a new script open for a moment, and
    /// then the script can't be started ("Text file busy").
    static ALONE: Mutex<()> = Mutex::new(());

    struct Fake {
        folder: PathBuf,
        decoder: Vgmstream,
        _alone: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    impl Fake {
        fn new(name: &str, script: &str) -> Self {
            let alone = ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let folder = std::env::temp_dir().join(format!("sound vgmstream-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            let program = folder.join("vgmstream-cli");
            fs::write(&program, format!("#!/bin/sh\nfor a in \"$@\"; do echo \"$a\" >> asked; done\n{script}\n"))
                .unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            Self { folder, decoder: Vgmstream::at(program), _alone: alone }
        }

        /// The arguments since the last time.
        fn asked(&self) -> Vec<String> {
            let file = self.folder.join("asked");
            let asked = fs::read_to_string(&file).unwrap();
            fs::remove_file(file).unwrap();
            asked.lines().map(str::to_owned).collect()
        }
    }

    #[test]
    fn gets_a_file_and_the_number_of_the_sound() {
        let fake = Fake::new("asks", "for file; do :; done; cat \"$file\"");
        let decode = |source: &Source| {
            let mut data = Vec::new();
            fake.decoder.decode(source).unwrap().read_to_end(&mut data).unwrap();
            data
        };
        assert_eq!(decode(&source("/sound/a; rm.fsb #3", 3, b"of 3")), b"of 3");
        let asked = fake.asked();
        assert_eq!(asked[..4], ["-i", "-p", "-s", "3"]);
        assert!(asked[4].ends_with("/0.fsb") && asked.len() == 5, "{asked:?}");
        // The same bank isn't written again, also when another sound of it is decoded
        assert_eq!(decode(&source("/sound/a.fsb #1", 1, b"not asked for")), b"of 3");
        assert_eq!(fake.asked()[2..], ["-s", "1", &asked[4]]);
        let wem = Source { extension: "wem", key: SourceKey { stamp: 8, part: 12 }, ..source("/x.wem", 0, b"wem") };
        assert_eq!(decode(&wem), b"wem");
        let of_wem = fake.asked();
        assert!(of_wem.len() == 3 && of_wem[2].ends_with("/1.wem"), "{of_wem:?}");

        // A few files stay for the next time
        for stamp in 100..108 {
            decode(&Source { key: SourceKey { stamp, part: 0 }, ..source("other", 0, b"") });
        }
        let folder = Path::new(&asked[4]).parent().unwrap().to_owned();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 8);
        drop(fake);
        assert!(!folder.exists());
    }

    /// Eight other files push out the one that is in use, so the same bank is written once more.
    #[test]
    fn a_file_stays_while_it_is_read() {
        let fake = Fake::new("slow", "for file; do :; done; echo; sleep 0.3; cat \"$file\"");
        let decode = |stamp| {
            let source = Source { key: SourceKey { stamp, part: 0 }, ..source("bank", 0, b"the bank") };
            fake.decoder.decode(&source).unwrap()
        };
        let first = decode(1);
        let others: Vec<_> = (2..10).map(decode).collect();
        let mut second = decode(1);
        drop(first);
        let mut text = String::new();
        second.read_to_string(&mut text).unwrap();
        assert_eq!(text, "\nthe bank");
        drop(others);
    }

    #[test]
    fn says_why_it_failed() {
        let fake = Fake::new("fails", "echo >&2; echo 'failed opening it' >&2; exit 1");
        let source = source("/a.fsb #1", 1, b"x");
        let error = fake.decoder.decode(&source).unwrap().read_to_end(&mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "failed opening it");
        let error = fake.decoder.info(&source).unwrap_err();
        assert_eq!(error.message, "vgmstream couldn't read /a.fsb #1: failed opening it");
        assert_eq!(fake.asked()[5..9], ["-m", "-I", "-s", "1"].map(str::to_owned)[..]);

        let nowhere = Vgmstream::at(fake.folder.join("not here"));
        assert!(nowhere.check().unwrap_err().message.contains("not here"));
        assert_eq!(nowhere.decode(&source).err().unwrap().code, ErrorCode::NotFound);
    }

    #[test]
    fn is_ended_when_nobody_listens() {
        let fake = Fake::new("endless", "echo $$ > id; exec cat /dev/zero");
        let mut decoding = fake.decoder.decode(&source("endless", 0, b"x")).unwrap();
        decoding.read_exact(&mut [0; 100]).unwrap();
        let id = fs::read_to_string(fake.folder.join("id")).unwrap();
        let process = Path::new("/proc").join(id.trim());
        assert!(process.exists() || !Path::new("/proc").exists());
        drop(decoding);
        assert!(!process.exists());
    }
}

/// With the real program. Set `VGMSTREAM_CLI` to its path, and run this with `--ignored`.
#[test]
#[ignore = "needs vgmstream-cli"]
fn the_real_vgmstream() {
    let decoder = backend::Vgmstream::at(std::env::var_os("VGMSTREAM_CLI").unwrap().into());
    decoder.check().unwrap();
    // Two sounds with 16 bits for a sample, 48000 frames for a second: 0, 100, 200 and so on, then 0, -100, -200
    let samples = |step: i16| (0..32).flat_map(move |at: i16| (at * step).to_le_bytes()).collect::<Vec<_>>();
    let mut fsb = b"FSB5".to_vec();
    let names = [8u32.to_le_bytes(), 12u32.to_le_bytes()].concat();
    let names = [names, b"one\0two\0".to_vec()].concat();
    for value in [1, 2, 16, names.len() as u32, 128, 2] {
        fsb.extend(u32::to_le_bytes(value));
    }
    fsb.extend([0; 32]);
    for index in 0..2u64 {
        fsb.extend((9 << 1 | (index * 2) << 7 | 32 << 34).to_le_bytes());
    }
    fsb.extend(names);
    fsb.extend([samples(100), samples(-100)].concat());
    let fsb: &'static [u8] = fsb.leak();

    for (number, name, step) in [(1, "one", 100), (2, "two", -100)] {
        let source = source("/sound/test.fsb", number, fsb);
        let info = decoder.info(&source).unwrap();
        assert_eq!((info.sample_rate, info.channels, info.samples), (48000, 1, 32), "{info:?}");
        assert_eq!((info.stream_index, info.stream_total), (number as i32, 2));
        assert_eq!(info.stream_name.as_deref(), Some(name));
        let mut input = decoder.decode(&source).unwrap();
        let header = backend::WavHeader::read(&mut input).unwrap().unwrap();
        assert_eq!((header.sample_rate, header.channels, header.bits, header.data_size), (48000, 1, 16, 64));
        let mut data = Vec::new();
        input.read_to_end(&mut data).unwrap();
        assert_eq!(data, samples(step));
    }
    let damaged = Source { key: SourceKey { stamp: 9, part: 0 }, ..source("/damaged.fsb", 0, b"FSB5 and nothing") };
    let error = decoder.info(&damaged).unwrap_err();
    assert!(error.message.starts_with("vgmstream couldn't read /damaged.fsb: "), "{error}");
    let error = decoder.decode(&damaged).unwrap().read_to_end(&mut Vec::new()).unwrap_err();
    println!("{error}");
}
