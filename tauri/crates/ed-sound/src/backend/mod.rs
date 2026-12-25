//! The sounds of a project: banks, events, playing, saving and exporting. Package `script-sound-backend`.
//!
//! [`Sounds`] is a part of the project. Listing the banks reads none of them; the first time that somebody needs a bank,
//! [`load_bank`] reads it in a task. A bank that is loaded never changes. Saving a sound of it, or loading the editor
//! again, leads to a new one.
//!
//! Each bank, sound and event has an id of the project. A bank's id is also that of a document, so that what shows the bank
//! can follow it: an event for that document comes when it was read or saved. The list of all banks is a document too.

mod bank;
mod cached;
mod commands;
mod decode;
mod edits;
mod event_projects;
mod export;
mod files;
mod index;
mod links;
mod media_map;
mod names;
mod output;
mod player;

use std::ops::Range;
use std::sync::{Arc, Weak};

use sb_contract::event::{Cause, DocChanged};
use sb_contract::{
    AppError, Availability, ChangedIds, Descriptor, DocId, Editor, Event as HostEvent, Host, Part, Project, ProjectId,
    Registry, Result, SaveReport, SaveScope, TaskContext, UnsavedFile, VanillaStatus,
};
use sb_edit::{wait_for_saves, DocKey, Edit, IdBlocks, UnsavedRule};
use sb_project::project_model::{self, ProjectModel};
use sb_settings::{Localization, Settings};

pub use bank::{BankFormat, Event, EventKind, LoadedBank, NameSource, Place, ProjectNote, Sound, SoundFormat};
pub use decode::{Decoder, SoundInfo, Source, SourceData, SourceKey, Vgmstream, WavHeader};
pub use edits::MediaEdit;
pub use export::{file_name, sanitize, ExportFormat, ExportReport};
pub use files::{BankFile, BankKind, SoundFiles};
pub use index::SoundMatch;
pub use media_map::MediaKey;
pub use names::{name_of_bank, name_of_sound, WwiseNames};
pub use output::{AudioFormat, AudioOutput, AudioStream, Fill, OnLost, Silence};
pub use player::{Player, PlayerInfo, PlayerState};

use bank::gone;
use cached::wait_for;
use edits::Edits;
use links::{IndexReader, SoundResolver};
use sb_core::reference_helpers::Resolver;

pub(crate) use commands::{play_first_sound, play_sound};

use crate::ui::SoundViews;

/// The editor's id, also for the keys of its documents.
const EDITOR: &str = "sound";

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(SoundEditor));
    r.service::<dyn Resolver>(Arc::new(SoundResolver));
    commands::register(r);
}

/// The sounds of an open project.
pub struct Sounds {
    files: Arc<SoundFiles>,
    /// In the order of `files.banks`.
    banks: Vec<Slot>,
    /// The bank and what it is, by the ids of sounds and events.
    objects: IdBlocks<(usize, ObjectKind)>,
    edits: Edits,
    player: Arc<Player>,
    /// Goes up whenever the user starts or stops a sound, so that a request that takes longer sees that it is out of date.
    requests: u64,
    index_reader: IndexReader,
    /// The document that stands for the list of banks.
    list: DocId,
    /// The document that stands for all replaced sounds. The steps of the histories touch it.
    edits_doc: DocId,
    /// The document that stands for the player.
    player_doc: DocId,
}

impl Part for Sounds {}

#[derive(Debug, Clone, Default)]
pub enum BankState {
    #[default]
    NotLoaded,
    Loading,
    Loaded(Arc<LoadedBank>),
    Failed(AppError),
}

#[derive(Default)]
struct Slot {
    state: BankState,
    /// Goes up when the bank is saved. What was read before is out of date then.
    generation: u32,
    /// Kept for the next time that the bank is read.
    ids: Option<bank::Ids>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectKind {
    Sound,
    Event,
}

impl Sounds {
    /// What doesn't change while the editor is loaded. Tasks take a copy of the `Arc` and need no lock then.
    pub fn files(&self) -> &Arc<SoundFiles> {
        &self.files
    }

    pub fn player(&self) -> &Arc<Player> {
        &self.player
    }

    pub fn list_doc(&self) -> DocId {
        self.list
    }

    pub fn edits_doc(&self) -> DocId {
        self.edits_doc
    }

    pub fn player_doc(&self) -> DocId {
        self.player_doc
    }

    /// `bank` is a place in `files().banks`, here and below.
    pub fn state(&self, bank: usize) -> &BankState {
        self.banks.get(bank).map_or(&BankState::NotLoaded, |slot| &slot.state)
    }

    pub fn loaded(&self, bank: usize) -> Option<&Arc<LoadedBank>> {
        match self.state(bank) {
            BankState::Loaded(loaded) => Some(loaded),
            _ => None,
        }
    }

    /// The bank with an id.
    pub fn find_bank(&self, id: u32) -> Result<usize> {
        self.files.bank(id).map(|(index, _)| index).ok_or_else(|| AppError::not_found("There is no such sound bank"))
    }

    /// The bank of a sound and its place there. Fails when the bank isn't loaded any more.
    pub fn find_sound(&self, id: u32) -> Result<(usize, &Arc<LoadedBank>, usize)> {
        self.find(id, ObjectKind::Sound)
    }

    /// The bank of an event and its place there.
    pub fn find_event(&self, id: u32) -> Result<(usize, &Arc<LoadedBank>, usize)> {
        self.find(id, ObjectKind::Event)
    }

    fn find(&self, id: u32, kind: ObjectKind) -> Result<(usize, &Arc<LoadedBank>, usize)> {
        let (bank, found) = *self.objects.get(id).ok_or_else(gone)?;
        let loaded = self.loaded(bank).ok_or_else(gone)?;
        let (ids, count) = match kind {
            ObjectKind::Sound => (&loaded.ids.sounds, loaded.sounds.len()),
            ObjectKind::Event => (&loaded.ids.events, loaded.events.len()),
        };
        let index = id.checked_sub(ids.start).map(|index| index as usize);
        index.filter(|index| found == kind && *index < count).map(|index| (bank, loaded, index)).ok_or_else(gone)
    }

    /// What replaces a sound and isn't saved.
    pub fn edit_of(&self, bank: usize, sound: &Sound) -> Option<&Arc<MediaEdit>> {
        if sound.media == 0 || self.edits.iter().len() == 0 {
            return None;
        }
        let language = self.files.banks.get(bank)?.language.clone();
        self.edits.get(&MediaKey { media: sound.media, language })
    }

    /// How many sounds are replaced and not saved.
    pub fn edit_count(&self) -> usize {
        self.edits.iter().len()
    }

    /// Whether a save will write this bank. Not known before all banks were searched.
    pub fn is_edited(&self, bank: usize) -> bool {
        self.files.media_map.get().is_some_and(|map| self.edits.iter().any(|(key, _)| map.banks(key).contains(&bank)))
    }

    /// The format as it is now, with a replacement that isn't saved.
    pub fn format_of(&self, bank: usize, sound: &Sound) -> SoundFormat {
        let edited = self.edit_of(bank, sound).and_then(|edit| edit.format.clone());
        edited.unwrap_or_else(|| sound.format.clone())
    }

    /// How the project's copy of a bank compares with the game's. `None` until that is known.
    pub fn bank_status(&self, bank: usize) -> VanillaStatus {
        self.files.banks.get(bank).map_or(VanillaStatus::None, |bank| self.files.status(&bank.path))
    }

    /// How a sound compares with the game's, with a replacement that isn't saved.
    pub fn sound_status(&self, bank: usize, loaded: &LoadedBank, index: usize) -> VanillaStatus {
        let Some(sound) = loaded.sounds.get(index) else { return VanillaStatus::None };
        if let Some(edit) = self.edit_of(bank, sound) {
            return if edit.is_vanilla { VanillaStatus::Unchanged } else { VanillaStatus::Modified };
        }
        if let Some(path) = sound.stream_path() {
            return self.files.status(path);
        }
        match self.bank_status(bank) {
            VanillaStatus::Modified => loaded.status(index),
            status => status,
        }
    }

    /// Whether the project has its own copy of the bank or of the sound's file, so that the game's can be brought back.
    pub fn is_in_project(&self, bank: usize, sound: &Sound) -> bool {
        let of_bank = self.files.banks.get(bank).is_some_and(|bank| self.files.is_in_project(&bank.path));
        of_bank || sound.stream_path().is_some_and(|path| self.files.is_in_project(path))
    }

    /// The sound for the decoder. `None` when there is nothing to hear.
    pub fn source(&self, bank: usize, loaded: &Arc<LoadedBank>, index: usize) -> Option<Source> {
        let file = self.files.banks.get(bank)?;
        let sound = loaded.sounds.get(index)?;
        let path = file.path.as_str();
        let key = |part| SourceKey { stamp: loaded.stamp, part };
        let mut source = match &sound.place {
            Place::Sample { bank, index } => {
                let inner = sound.inner_file.as_ref().map(|inner| format!("|{inner}")).unwrap_or_default();
                let (number, data) = (*index as u32 + 1, loaded.data(*bank).clone());
                Source {
                    name: format!("{path}{inner} #{number}"),
                    extension: "fsb",
                    number,
                    key: key(*bank as u32),
                    media: None,
                    data: Arc::new(move || Ok(data.clone())),
                }
            }
            Place::InBank(range) => {
                let (range, data) = (range.clone(), loaded.data(0).clone());
                Source {
                    name: format!("{path}#{}", sound.media),
                    extension: "wem",
                    number: 0,
                    key: key(sound.media),
                    media: None,
                    data: Arc::new(move || Ok(data[range.clone()].into())),
                }
            }
            Place::Streamed(path) => {
                let (files, path) = (self.files.clone(), path.clone());
                Source {
                    name: path.as_str().to_owned(),
                    extension: "wem",
                    number: 0,
                    key: key(sound.media),
                    media: None,
                    data: Arc::new(move || files.read_existing(&path)),
                }
            }
            Place::EmptySample { .. } | Place::Missing | Place::NotAudio => return None,
        };
        if sound.media != 0 {
            source.media = Some(MediaKey { media: sound.media, language: file.language.clone() });
        }
        if let Some(edit) = self.edit_of(bank, sound) {
            source.key = SourceKey { stamp: edit.stamp, part: 0 };
            let wem = edit.wem.clone();
            source.data = Arc::new(move || Ok(wem.clone()));
        }
        Some(source)
    }

    /// The first sound of an event that can be heard. Playing the event plays it.
    pub fn first_sound(&self, loaded: &LoadedBank, event: usize) -> Option<usize> {
        loaded.events.get(event)?.sounds.iter().copied().find(|sound| loaded.sounds[*sound].can_play())
    }

    /// The ids that a sound has in the banks that are loaded.
    fn sounds_of(&self, key: &MediaKey) -> Vec<u32> {
        let banks = self.files.banks.iter().zip(&self.banks).filter(|(bank, _)| bank.language == key.language);
        let loaded = banks.filter_map(|(_, slot)| match &slot.state {
            BankState::Loaded(loaded) => Some(loaded),
            _ => None,
        });
        let sounds =
            loaded.flat_map(|bank| bank.sounds.iter().enumerate().map(move |(index, sound)| (bank, index, sound)));
        sounds.filter(|(.., sound)| sound.media == key.media).map(|(bank, index, _)| bank.sound_id(index)).collect()
    }

    /// It is read again the next time that somebody needs it.
    fn unload_bank(&mut self, bank: usize) {
        if let Some(slot) = self.banks.get_mut(bank) {
            slot.generation += 1;
            slot.state = BankState::NotLoaded;
        }
    }

    /// Puts in a bank that was read. It gets the ids it had before if it still has the same sounds and events.
    fn place(&mut self, bank: usize, mut loaded: LoadedBank, new_ids: Range<u32>) -> Arc<LoadedBank> {
        let slot = &mut self.banks[bank];
        let shape = loaded.shape();
        let ids = match slot.ids.take().filter(|ids| ids.shape == shape) {
            Some(ids) => ids,
            None => {
                self.objects.retain(|(of, _)| *of != bank);
                let middle = new_ids.start + loaded.sounds.len() as u32;
                let (sounds, events) = (new_ids.start..middle, middle..new_ids.end);
                self.objects.insert(sounds.clone(), (bank, ObjectKind::Sound));
                self.objects.insert(events.clone(), (bank, ObjectKind::Event));
                bank::Ids { sounds, events, shape }
            }
        };
        slot.ids = Some(ids.clone());
        loaded.ids = ids;
        let loaded = Arc::new(loaded);
        slot.state = BankState::Loaded(loaded.clone());
        loaded
    }
}

/// The bank with this id, read from its file if that wasn't done yet. Holds no lock while it reads. When another task is
/// reading it, this waits for that. One that failed is tried again.
pub fn load_bank(cx: &TaskContext, id: u32) -> Result<Arc<LoadedBank>> {
    loop {
        let (files, loaded) = cx.read(|project| {
            let sounds = project.parts.get::<Sounds>()?;
            Ok((sounds.files.clone(), sounds.loaded(sounds.find_bank(id)?).cloned()))
        })?;
        if let Some(loaded) = loaded {
            return Ok(loaded);
        }
        let (index, bank) = files.bank(id).ok_or_else(gone)?;
        let check = || cx.check();
        let _reading = wait_for(&bank.reading, &check)?;
        let generation = cx.edit(|project| {
            let sounds = current(project, &files)?;
            let slot = &mut sounds.banks[index];
            if matches!(slot.state, BankState::Loaded(_)) {
                return Ok(None);
            }
            slot.state = BankState::Loading;
            let generation = slot.generation;
            announce_bank(project, bank);
            Ok(Some(generation))
        })?;
        // Somebody else has read it while this waited
        let Some(generation) = generation else { continue };

        let read = LoadedBank::read(&files, bank, &check);
        let finish = |project: &mut Project| finish_loading(project, &files, index, generation, read);
        let done = cx.uncancellable().edit(finish)?;
        if let Some(loaded) = done {
            return Ok(loaded);
        }
    }
}

/// `None` when the bank was saved meanwhile, and has to be read again.
fn finish_loading(
    project: &mut Project,
    files: &Arc<SoundFiles>,
    index: usize,
    generation: u32,
    read: Result<LoadedBank>,
) -> Result<Option<Arc<LoadedBank>>> {
    let bank = &files.banks[index];
    let is_current = current(project, files)?.banks[index].generation == generation;
    let result = match read {
        Ok(loaded) if is_current => {
            let ids = project.ids((loaded.sounds.len() + loaded.events.len()) as u32);
            Ok(Some(current(project, files)?.place(index, loaded, ids)))
        }
        Ok(_) => Ok(None),
        Err(error) => Err(error),
    };
    let sounds = current(project, files)?;
    match &result {
        Err(error) if error.code == sb_contract::ErrorCode::Cancelled => {
            sounds.banks[index].state = BankState::NotLoaded;
        }
        Err(error) => {
            tracing::error!("{} can't be read: {error}", bank.path.as_str());
            sounds.banks[index].state = BankState::Failed(error.clone());
        }
        Ok(_) => {}
    }
    announce_bank(project, bank);
    result
}

/// The sounds, unless the editor was loaded again since `files` was taken from it.
fn current<'a>(project: &'a mut Project, files: &Arc<SoundFiles>) -> Result<&'a mut Sounds> {
    let sounds = project.parts.get_mut::<Sounds>()?;
    if Arc::ptr_eq(&sounds.files, files) {
        Ok(sounds)
    } else {
        Err(AppError::conflict("The sounds were loaded again meanwhile"))
    }
}

fn announce_bank(project: &Project, bank: &BankFile) {
    if let Ok(sounds) = project.parts.get::<Sounds>() {
        announce(project, vec![sounds.list, DocId(bank.id)], ChangedIds::These(vec![bank.id]));
    }
}

/// Says that something changed which is no step in a history.
fn announce(project: &Project, docs: Vec<DocId>, ids: ChangedIds) {
    let (project_id, version) = (project.id, project.next_version());
    let change = DocChanged { project: project_id, cause: Cause::Replace, version, docs, ids };
    project.emit(HostEvent::DocChanged(change));
}

/// Lists the sound banks of the project. A second call replaces everything, also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let (model, settings, text) = cx.read(|project| {
        let shared = &project.shared;
        let model = project.parts.get::<ProjectModel>()?.clone();
        Ok((model, shared.get::<Settings>(), shared.get::<Localization>()))
    })?;
    let game = model.descriptor.project_type;
    let names = match project_model::uses_wwise(game) {
        false => WwiseNames::default(),
        true => WwiseNames::load().unwrap_or_else(|error| {
            let folder = sb_settings::Assets::path("SOUND/Wwise");
            tracing::error!("{} {error}", text.format("SOUND_Names_Log_Load_Failed", &[&folder.display().to_string()]));
            WwiseNames::default()
        }),
    };
    let options = project_model::read_options(project_model::containers_game(game)?, &settings);
    let mut files = SoundFiles::list(&model, names, options);
    tracing::info!("{}", text.format("SOUND_Data_Setup_PASS", &[&files.banks.len(), &files.streamed_count()]));
    if files.recovered > 0 {
        tracing::info!("{}", text.format("SOUND_Data_Setup_Recovered", &[&files.recovered]));
    }

    let shared = cx.shared();
    let decoder = shared.service::<dyn Decoder>().unwrap_or_else(|| Arc::new(Vgmstream::default()));
    let output = shared.service::<dyn AudioOutput>().unwrap_or_else(output::default_output);
    let (host, id) = (Arc::downgrade(cx.host()), cx.project()?);
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict("The project is being saved"));
        }
        close(project)?;
        files.set_ids(project.ids(files.banks.len() as u32).start);
        let list = project.open_doc(DocKey::new(EDITOR, "banks"), UnsavedRule::Differs)?;
        let edits_doc = project.open_doc(DocKey::new(EDITOR, "edits"), UnsavedRule::Differs)?;
        let player_doc = DocId(project.new_id());
        let player = Player::new(decoder, output, {
            let host = host.clone();
            move || announce_player(&host, id, player_doc)
        });
        player.set_volume(settings.sound_editor.SoundEditor_Volume);
        player.set_looping(settings.sound_editor.SoundEditor_Loop);
        project.parts.insert(SoundViews::default());
        project.parts.insert(Sounds {
            banks: files.banks.iter().map(|_| Slot::default()).collect(),
            files: Arc::new(files),
            objects: IdBlocks::default(),
            edits: Edits::default(),
            index_reader: IndexReader::new(host),
            player: Arc::new(player),
            requests: 0,
            list,
            edits_doc,
            player_doc,
        });
        Ok(())
    })
}

/// From the player's thread, which holds no lock.
fn announce_player(host: &Weak<Host>, id: ProjectId, doc: DocId) {
    let Some(host) = host.upgrade() else { return };
    // The project may be closed
    let _ = host.read_project(id, |project| {
        announce(project, vec![doc], ChangedIds::All);
        Ok(())
    });
}

/// Ends playing and drops all that is unsaved.
fn close(project: &mut Project) -> Result<()> {
    let Ok(sounds) = project.parts.get::<Sounds>() else { return Ok(()) };
    let docs = [sounds.list, sounds.edits_doc];
    sounds.player.stop();
    for doc in docs {
        project.close_doc(doc)?;
    }
    project.parts.remove::<Sounds>();
    project.parts.remove::<SoundViews>();
    Ok(())
}

pub struct SoundEditor;

impl Editor for SoundEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = close(project) {
            tracing::error!("The sounds weren't closed: {error}");
        }
    }

    /// The files that a save would write. They don't come from the document's mark, which says nothing about them.
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(sounds) = project.parts.get::<Sounds>() else { return Vec::new() };
        let names = edits::unsaved_files(sounds, &project.shared.get::<Localization>());
        let file = |name| UnsavedFile { editor: EDITOR.to_owned(), name, doc: Some(sounds.edits_doc) };
        names.into_iter().map(file).collect()
    }

    /// Everything, also for one view, because a sound can be in many banks.
    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        edits::save(cx)
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        SoundViews::navigate(project, command)
    }

    // `mark_unsaved` isn't there on purpose: only the list of replaced sounds says what is unsaved, and an edit that breaks
    // off changes that in one step or not at all.
}
