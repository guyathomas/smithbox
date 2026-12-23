//! What is in a bank: its sounds, and the events that play them. The loading half of `SoundContainer.cs`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

use sb_containers::BinderFile;
use sb_contract::{AppError, Result, VanillaStatus};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use sb_sound::{
    file_stem, match_event_names, parse_sound_id, FevEvent, FevFile, FsbFile, Sample, SoundId, WemHeader, WwiseBank,
    WwiseHirc,
};
use serde::Serialize;
use ts_rs::TS;

use super::files::{named, upper, BankFile, BankKind, SoundFiles};

/// A bank that was read. It never changes; a save of the bank leads to a new one.
#[derive(Debug)]
pub struct LoadedBank {
    pub(super) ids: Ids,
    pub sounds: Vec<Sound>,
    pub events: Vec<Event>,
    pub formats: Vec<BankFormat>,
    /// Wwise: the events the bank has. Those that couldn't be read aren't in `events`.
    pub event_count: usize,
    /// Wwise: the sounds that aren't recorded, such as silence. They aren't in `sounds`.
    pub generated_count: usize,
    /// FMOD: where the events are from.
    pub projects: Vec<ProjectNote>,
    /// Tells it from every other bank that was read.
    pub(super) stamp: u64,
    /// What the decoder gets: the FMOD banks in it, or the Wwise bank itself.
    data: Vec<Arc<[u8]>>,
    /// How each sound in a bank that the project has a copy of compares with that of the game. Otherwise it is empty.
    statuses: Vec<VanillaStatus>,
}

/// The ids of the project that the sounds and events have, in their order.
#[derive(Debug, Clone, Default)]
pub(super) struct Ids {
    pub sounds: Range<u32>,
    pub events: Range<u32>,
    /// Of the bank that has them.
    pub shape: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum BankFormat {
    Fmod { version: String, codec: String, encrypted: bool },
    Wwise { version: u32 },
}

/// What was found about the events of an FMOD bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectNote {
    /// The bank's own project.
    Own { events: usize, sound_defs: usize, legacy: bool },
    /// It has a project, but nothing in it could be read.
    Empty { reason: Option<String> },
    /// Projects of other banks that play sounds of this one, and how many of their events do.
    Shared(Vec<(String, usize)>),
    /// A bank in one language, which the project of another bank plays.
    Language { project: String, events: usize },
}

/// A sound that is recorded: a sample of an FMOD bank, or a wem that a Wwise bank has or streams.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    /// The name of the sample, `#3` for one without, or for a wem the name the list has for it. It can be empty.
    pub name: String,
    /// The type and number in its name, which params and animations use.
    pub sound_id: Option<SoundId>,
    /// Wwise: 0 for a sample.
    pub media: u32,
    /// Wwise: the file it was made from.
    pub source_file: Option<String>,
    /// Dark Souls II: the bank in the binder.
    pub inner_file: Option<Arc<str>>,
    pub format: SoundFormat,
    pub loop_start: Option<u32>,
    pub loop_end: Option<u32>,
    pub place: Place,
    /// Wwise: how many sound objects of the bank play it.
    pub object_count: usize,
    /// The events that can play it, as indices.
    pub played_by: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundFormat {
    /// Empty when it isn't known.
    pub codec: String,
    pub sample_rate: i32,
    pub channels: i32,
    pub seconds: f64,
    /// The length was worked out from the size.
    pub is_approximate: bool,
}

/// Where the audio of a sound is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// An FMOD bank, by its place in `data`, and the sample in it.
    Sample { bank: usize, index: usize },
    /// A sample without audio.
    EmptySample { index: usize },
    /// The bytes of the bank.
    InBank(Range<usize>),
    /// A file of its own, also when the bank has the start of the sound.
    Streamed(VfsPath),
    /// It should be streamed, but there is no such file.
    Missing,
    /// Data of a Wwise plug-in.
    NotAudio,
}

/// Something that the game starts by name: an event of a Wwise bank or of an FMOD event project.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Wwise: the hash of its name. FMOD: its place in the project.
    pub id: u32,
    /// Empty when it isn't known.
    pub name: String,
    pub name_source: NameSource,
    pub sound_id: Option<SoundId>,
    pub kind: EventKind,
    /// What it plays that isn't in this bank.
    pub external: usize,
    /// The sounds it can play, as indices. It may choose one of them by chance.
    pub sounds: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Wwise {
        play: usize,
        stop: usize,
        other: usize,
    },
    Fmod {
        layers: i32,
        /// Its layers couldn't be read.
        is_unread: bool,
        sound_defs: Vec<Arc<str>>,
    },
}

/// How the name of an event is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub enum NameSource {
    Unknown,
    /// The list of Wwise names.
    List,
    /// It was made from the number of a sound of the bank, and has the event's hash.
    Rule,
    /// Found by trying numbers the bank could have. Another name could have the same hash.
    Guess,
    /// The event project.
    Project,
}

impl Sound {
    /// As lists show it.
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.media.to_string()
        } else {
            self.name.clone()
        }
    }

    pub fn can_play(&self) -> bool {
        matches!(self.place, Place::Sample { .. } | Place::InBank(_) | Place::Streamed(_))
    }

    pub fn is_streamed(&self) -> bool {
        matches!(self.place, Place::Streamed(_) | Place::Missing)
    }

    pub fn stream_path(&self) -> Option<&VfsPath> {
        match &self.place {
            Place::Streamed(path) => Some(path),
            _ => None,
        }
    }
}

impl Event {
    /// As lists show it.
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.id.to_string()
        } else {
            self.name.clone()
        }
    }
}

static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

/// A number that nothing else has.
pub(super) fn new_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Relaxed)
}

impl LoadedBank {
    /// Reads a bank with everything that says something about it: the event projects, the names, the game's copy.
    pub(super) fn read(files: &SoundFiles, bank: &BankFile, check: &dyn Fn() -> Result<()>) -> Result<Self> {
        let data = files.read_existing(&bank.path)?;
        check()?;
        let mut loaded = Self {
            ids: Ids::default(),
            sounds: Vec::new(),
            events: Vec::new(),
            formats: Vec::new(),
            event_count: 0,
            generated_count: 0,
            projects: Vec::new(),
            stamp: new_stamp(),
            data: Vec::new(),
            statuses: Vec::new(),
        };
        match bank.kind {
            BankKind::Fsb => {
                loaded.add_fsb(data.clone(), None)?;
                let own = files.read(&bank.beside(&format!("{}.fev", file_stem(bank.path.file_name())))?)?;
                loaded.add_projects(files, bank, own.as_deref(), check)?;
            }
            BankKind::FsbBinder => {
                let inner = files.read_binder(&data)?;
                for (name, file) in fsbs(&inner) {
                    loaded.add_fsb(file.bytes.as_slice().into(), Some(name.into()))?;
                }
                let own = inner.iter().find(|file| named(file, ".fev").is_some());
                loaded.add_projects(files, bank, own.map(|file| file.bytes.as_slice()), check)?;
            }
            BankKind::Wwise => {
                loaded.add_wwise(files, bank, data.clone())?;
            }
        }
        check()?;
        loaded.compare(files, bank, &data);
        Ok(loaded)
    }

    fn add_fsb(&mut self, data: Arc<[u8]>, inner_file: Option<Arc<str>>) -> Result<()> {
        let fsb = FsbFile::read(&data)?;
        let format = BankFormat::Fmod {
            version: fsb.version.to_owned(),
            codec: fsb.codec.to_string(),
            encrypted: fsb.was_encrypted,
        };
        if !self.formats.contains(&format) {
            self.formats.push(format);
        }
        for (index, sample) in fsb.samples.iter().enumerate() {
            let name = sample_name(sample, index);
            let bank = self.data.len();
            self.sounds.push(Sound {
                sound_id: parse_sound_id(&name),
                name,
                media: 0,
                source_file: None,
                inner_file: inner_file.clone(),
                format: SoundFormat {
                    codec: sample.codec.to_string(),
                    sample_rate: sample.sample_rate,
                    channels: sample.channels,
                    seconds: sample.seconds(),
                    is_approximate: false,
                },
                loop_start: sample.loop_start,
                loop_end: sample.loop_end,
                place: if sample.has_data() { Place::Sample { bank, index } } else { Place::EmptySample { index } },
                object_count: 0,
                played_by: Vec::new(),
            });
        }
        let decrypted = match fsb.bytes {
            Cow::Owned(bytes) => Some(bytes.into()),
            Cow::Borrowed(_) => None,
        };
        self.data.push(decrypted.unwrap_or(data));
        Ok(())
    }

    /// The events of the bank's own project (`own`), then those of projects that play sounds of several banks.
    fn add_projects(
        &mut self,
        files: &SoundFiles,
        bank: &BankFile,
        own: Option<&[u8]>,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        if let Some(own) = own {
            let fev = FevFile::read(own)?;
            self.projects.push(if fev.sound_defs.is_empty() && fev.events.is_empty() {
                ProjectNote::Empty { reason: fev.error.clone() }
            } else {
                ProjectNote::Own { events: fev.events.len(), sound_defs: fev.sound_defs.len(), legacy: fev.legacy }
            });
            self.add_events(&fev, fev.events.iter(), None);
        }

        let mut shared = Vec::new();
        for project in files.event_projects(check)?.of_bank(&bank.name) {
            check()?;
            let fev = project.read()?;
            let count = self.add_events(fev, fev.events_for_bank(&bank.name), Some(&bank.name));
            if count > 0 {
                shared.push((project.name.clone(), count));
            }
        }
        if !shared.is_empty() {
            self.projects.push(ProjectNote::Shared(shared));
        }

        // A bank in one language has no project. That of the bank for all languages plays it, with the same samples
        if let (true, None, Some(base)) = (self.events.is_empty(), own, FevFile::language_base(&bank.name)) {
            let project = format!("{base}.fev");
            if let Some(data) = files.read(&bank.beside(&project)?)? {
                let fev = FevFile::read(&data)?;
                let events = self.add_events(&fev, fev.events_for_bank(base), Some(base));
                self.projects.push(ProjectNote::Language { project, events });
            }
        }

        self.sort_events(|event| upper(&event.display_name()));
        Ok(())
    }

    /// Adds events of a project with the sounds they play, and gives their number. A waveform is the sample at its place if
    /// that has its name, or else the sample with its name. For a project of several banks (`only`), those of other banks
    /// don't count, because the same place in another bank is another sample.
    fn add_events<'a>(
        &mut self,
        fev: &FevFile,
        events: impl Iterator<Item = &'a FevEvent>,
        only: Option<&str>,
    ) -> usize {
        let mut by_index = HashMap::new();
        let mut by_name = HashMap::new();
        for (at, sound) in self.sounds.iter().enumerate() {
            if let Place::Sample { index, .. } | Place::EmptySample { index } = sound.place {
                by_index.entry(index).or_insert(at);
            }
            by_name.entry(to_lower_invariant(file_stem(&sound.name))).or_insert(at);
        }

        let before = self.events.len();
        for event in events {
            let mut external = 0;
            let mut sounds: Vec<usize> = Vec::new();
            let mut sound_defs = Vec::new();
            for def in event.def_indices.iter().filter_map(|def| fev.sound_defs.get(*def)) {
                sound_defs.push(def.name.clone());
                for waveform in &def.waveforms {
                    let is_here = only.is_none_or(|only| {
                        waveform.bank_name.as_ref().is_some_and(|bank| bank.eq_ignore_ascii_case(only))
                    });
                    let name = to_lower_invariant(waveform.file_stem());
                    let has_name = |at: &&usize| to_lower_invariant(file_stem(&self.sounds[**at].name)) == name;
                    let at_index = usize::try_from(waveform.index).ok().and_then(|index| by_index.get(&index));
                    match at_index.filter(has_name).or_else(|| by_name.get(&name)).filter(|_| is_here) {
                        Some(sound) if sounds.contains(sound) => {}
                        Some(sound) => sounds.push(*sound),
                        None => external += 1,
                    }
                }
            }
            for sound in &sounds {
                self.sounds[*sound].played_by.push(self.events.len());
            }
            self.events.push(Event {
                id: event.offset as u32,
                name: event.name.to_string(),
                name_source: NameSource::Project,
                sound_id: parse_sound_id(&event.name),
                kind: EventKind::Fmod {
                    layers: event.layer_count,
                    is_unread: event.def_indices.is_empty(),
                    sound_defs,
                },
                external,
                sounds,
            });
        }
        self.events.len() - before
    }

    fn add_wwise(&mut self, files: &SoundFiles, bank: &BankFile, data: Arc<[u8]>) -> Result<()> {
        let read = WwiseBank::read(&data)?;
        self.formats.push(BankFormat::Wwise { version: read.version });
        self.event_count = read.event_ids.len();
        self.generated_count = read.sounds.iter().filter(|sound| sound.is_generated()).count();

        let mut objects: HashMap<u32, Vec<&sb_sound::Sound>> = HashMap::new();
        for sound in read.sounds.iter().filter(|sound| !sound.is_generated()) {
            objects.entry(sound.source_id).or_default().push(sound);
        }
        let mut in_bank = HashMap::new();
        for media in &read.in_bank_media {
            in_bank.entry(media.id).or_insert(media);
        }

        // Those that objects play, then those that none does
        let mut seen = HashSet::new();
        let played = read.sounds.iter().filter(|sound| !sound.is_generated()).map(|sound| sound.source_id);
        let ids = played.chain(read.in_bank_media.iter().map(|media| media.id)).filter(|id| seen.insert(*id));
        for id in ids.collect::<Vec<_>>() {
            let objects = objects.get(&id).map_or(&[][..], |objects| objects);
            let media = in_bank.get(&id);
            // For a streamed sound the bank may have the start. That is enough for the format and the length
            let is_here = |data: &&[u8]| !data.is_empty();
            let wem = media.and_then(|media| media.data(&data).ok()).filter(is_here);
            let header = wem.and_then(|wem| WemHeader::read(&wem[..wem.len().min(512)]));
            let is_streamed = media.is_none() || objects.iter().any(|object| object.is_streamed());
            let streamed = files.streamed(id, &bank.language).filter(|_| is_streamed);

            let place = match (streamed, media, &header) {
                (Some(path), ..) => Place::Streamed(path.clone()),
                (None, Some(media), Some(_)) => {
                    let start = media.offset as usize;
                    Place::InBank(start..start + media.size as usize)
                }
                (None, Some(_), None) => Place::NotAudio,
                (None, None, _) => Place::Missing,
            };
            let format = match (&header, objects.first()) {
                (Some(header), _) => SoundFormat::of(header),
                (None, _) if place == Place::NotAudio => SoundFormat::default(),
                (None, Some(object)) => SoundFormat {
                    codec: WwiseBank::plugin_name(object.plugin_id).into_owned(),
                    ..SoundFormat::default()
                },
                (None, None) => SoundFormat::default(),
            };
            let name = files.names.media(id).unwrap_or_default();
            self.sounds.push(Sound {
                name: name.to_owned(),
                sound_id: parse_sound_id(name),
                media: id,
                source_file: files.names.media_file(id).map(str::to_owned),
                inner_file: None,
                format,
                loop_start: None,
                loop_end: None,
                place,
                object_count: objects.len(),
                played_by: Vec::new(),
            });
        }
        if let Some(hirc) = read.hirc_body {
            self.add_wwise_events(files, bank, &WwiseHirc::read(&data, hirc, read.version)?);
        }
        self.data.push(data);
        Ok(())
    }

    fn add_wwise_events(&mut self, files: &SoundFiles, bank: &BankFile, hirc: &WwiseHirc) {
        let by_media: HashMap<u32, usize> =
            self.sounds.iter().enumerate().map(|(index, sound)| (sound.media, index)).collect();
        for event in &hirc.events {
            let (mut play, mut stop, mut other, mut external) = (0, 0, 0, 0);
            for action in &event.action_ids {
                match hirc.actions.get(action) {
                    Some(action) if action.is_play() => {
                        play += 1;
                        external += usize::from(!hirc.nodes.contains_key(&action.target_id));
                    }
                    Some(action) if action.is_stop() => stop += 1,
                    _ => other += 1,
                }
            }
            let sounds = hirc.event_media(event).iter().filter_map(|media| by_media.get(media).copied()).collect();
            let name = files.names.event(event.id);
            self.events.push(Event {
                id: event.id,
                name: name.unwrap_or_default().to_owned(),
                name_source: if name.is_some() { NameSource::List } else { NameSource::Unknown },
                sound_id: None,
                kind: EventKind::Wwise { play, stop, other },
                external,
                sounds,
            });
        }

        let is_unnamed = |event: &&mut Event| event.name_source == NameSource::Unknown;
        let unnamed: HashSet<u32> = self.events.iter_mut().filter(is_unnamed).map(|event| event.id).collect();
        if !unnamed.is_empty() {
            let mut seen = HashSet::new();
            let ids = self.sounds.iter().filter_map(|sound| sound.sound_id).filter(|id| seen.insert(*id));
            let found = match_event_names(&unnamed, &ids.collect::<Vec<_>>(), &bank.name);
            for event in self.events.iter_mut().filter(is_unnamed) {
                if let Some(name) = found.names.get(&event.id) {
                    event.name.clone_from(name);
                    let is_guess = found.guessed.contains(&event.id);
                    event.name_source = if is_guess { NameSource::Guess } else { NameSource::Rule };
                }
            }
        }
        for event in &mut self.events {
            event.sound_id = parse_sound_id(&event.name);
        }
        for (index, event) in self.events.iter().enumerate() {
            for sound in &event.sounds {
                self.sounds[*sound].played_by.push(index);
            }
        }
        // Those that play come first, and those without a name last
        self.sort_events(|event| {
            let name = upper(&event.display_name());
            (name.starts_with("STOP_"), event.name_source == NameSource::Unknown, name)
        });
    }

    /// Keeps what `played_by` had right.
    fn sort_events<K: Ord>(&mut self, key: impl Fn(&Event) -> K) {
        let mut order: Vec<usize> = (0..self.events.len()).collect();
        order.sort_by_cached_key(|index| key(&self.events[*index]));
        let mut places = vec![0; order.len()];
        for (place, old) in order.iter().enumerate() {
            places[*old] = place;
        }
        for sound in &mut self.sounds {
            sound.played_by.iter_mut().for_each(|event| *event = places[*event]);
        }
        let mut events: Vec<_> = std::mem::take(&mut self.events).into_iter().map(Some).collect();
        self.events = order.into_iter().filter_map(|old| events[old].take()).collect();
    }

    /// Compares the sounds with those of the game's copy, if the project has one of its own. Without an answer they stay
    /// without a status.
    fn compare(&mut self, files: &SoundFiles, bank: &BankFile, data: &[u8]) {
        if !files.is_in_project(&bank.path) {
            return;
        }
        let compare = || -> Result<Vec<VanillaStatus>> {
            let vanilla = files.read_vanilla(&bank.path)?;
            let of_game =
                vanilla.as_deref().map(|vanilla| audio_of(files, bank.kind, vanilla)).transpose()?.unwrap_or_default();
            let of_project = audio_of(files, bank.kind, data)?;
            let status = |sound: &Sound| {
                let key = AudioKey::of(sound);
                match (of_project.get(&key), of_game.get(&key)) {
                    (_, None) => VanillaStatus::Added,
                    (None, _) => VanillaStatus::None,
                    (Some(audio), Some(original)) if audio == original => VanillaStatus::Unchanged,
                    _ => VanillaStatus::Modified,
                }
            };
            Ok(self.sounds.iter().map(status).collect())
        };
        match compare() {
            Ok(statuses) => self.statuses = statuses,
            Err(error) => tracing::warn!("Couldn't compare {} with the game's copy: {error}", bank.path.as_str()),
        }
    }

    /// How a sound compares with the one in the game's copy of the bank.
    pub(super) fn status(&self, index: usize) -> VanillaStatus {
        self.statuses.get(index).copied().unwrap_or_default()
    }

    /// An FMOD bank in it, or the Wwise bank.
    pub(super) fn data(&self, index: usize) -> &Arc<[u8]> {
        &self.data[index]
    }

    pub fn sound_id(&self, index: usize) -> u32 {
        self.ids.sounds.start + index as u32
    }

    pub fn event_id(&self, index: usize) -> u32 {
        self.ids.events.start + index as u32
    }

    /// The event that a name means: by the name, or by its hash when the event has another or none.
    pub fn find_event(&self, name: &str) -> Option<usize> {
        let by_name = self.events.iter().position(|event| event.name.eq_ignore_ascii_case(name));
        by_name.or_else(|| {
            let hash = WwiseBank::hash(name);
            self.events.iter().position(|event| event.id == hash && matches!(event.kind, EventKind::Wwise { .. }))
        })
    }

    /// The same for banks with the same sounds and events in the same order. Those can keep their ids.
    pub(super) fn shape(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        for sound in &self.sounds {
            (sound.media, &sound.name, &sound.inner_file).hash(&mut hash);
        }
        for event in &self.events {
            (event.id, &event.name).hash(&mut hash);
        }
        (self.sounds.len(), self.events.len()).hash(&mut hash);
        hash.finish()
    }
}

/// Finds the same sound in another copy of a bank: by its id, or for a sample by the names of its bank and its own.
#[derive(PartialEq, Eq, Hash)]
struct AudioKey {
    media: u32,
    inner_file: Option<Arc<str>>,
    name: String,
}

impl AudioKey {
    fn of(sound: &Sound) -> Self {
        match sound.media {
            0 => Self { media: 0, inner_file: sound.inner_file.clone(), name: sound.name.clone() },
            media => Self { media, inner_file: None, name: String::new() },
        }
    }
}

/// What a bank has for each sound: the bytes of a wem, or of a sample all that is written about it. Another recording with
/// the same length and size isn't seen, as in C#.
fn audio_of<'a>(files: &SoundFiles, kind: BankKind, data: &'a [u8]) -> Result<HashMap<AudioKey, Cow<'a, [u8]>>> {
    let mut audio = HashMap::new();
    let mut add_fsb = |data: &[u8], inner_file: Option<Arc<str>>| -> Result<()> {
        for (index, sample) in FsbFile::read(data)?.samples.iter().enumerate() {
            let key = AudioKey { media: 0, inner_file: inner_file.clone(), name: sample_name(sample, index) };
            let facts = format!(
                "{} {} {} {:?} {:?} {:?} {}",
                sample.sample_count,
                sample.sample_rate,
                sample.channels,
                sample.loop_start,
                sample.loop_end,
                sample.data_size,
                sample.codec
            );
            audio.entry(key).or_insert(Cow::Owned(facts.into_bytes()));
        }
        Ok(())
    };
    match kind {
        BankKind::Fsb => add_fsb(data, None)?,
        BankKind::FsbBinder => {
            for (name, file) in fsbs(&files.read_binder(data)?) {
                add_fsb(&file.bytes, Some(name.into()))?;
            }
        }
        BankKind::Wwise => {
            for media in WwiseBank::read(data)?.in_bank_media {
                let key = AudioKey { media: media.id, inner_file: None, name: String::new() };
                audio.entry(key).or_insert(Cow::Borrowed(media.data(data)?));
            }
        }
    }
    Ok(audio)
}

/// The FMOD banks in a binder, with their names.
fn fsbs(files: &[BinderFile]) -> impl Iterator<Item = (&str, &BinderFile)> {
    files.iter().filter_map(|file| Some((named(file, ".fsb")?, file)))
}

fn sample_name(sample: &Sample, index: usize) -> String {
    sample.name.as_deref().map_or_else(|| format!("#{index}"), str::to_owned)
}

impl SoundFormat {
    pub fn of(header: &WemHeader) -> Self {
        Self {
            codec: header.codec().into_owned(),
            sample_rate: header.sample_rate,
            channels: header.channels.into(),
            seconds: header.seconds(),
            is_approximate: !header.seconds_exact(),
        }
    }
}

pub(super) fn gone() -> AppError {
    AppError::not_found("The sound isn't there any more")
}
