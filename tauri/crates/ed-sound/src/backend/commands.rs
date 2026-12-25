//! What the page can call. The lists, properties and views are in `script-sound-ui`, which reads [`Sounds`] itself.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_project::metadata_ui::save_alias;
use sb_contract::event::SettingsChanged;
use sb_contract::services::platform::PickOptions;
use sb_contract::services::Platform;
use sb_contract::{
    AppError, ChangedIds, DocId, ErrorCode, Event as HostEvent, HistoryId, Project, Registry, Result, TaskContext,
};
use sb_core::reference_helpers::sound_letter;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::decode::SoundInfo;
use super::export::{self, ExportFormat, ExportReport, Item};
use super::files::{BankKind, SoundFiles};
use super::index::SoundMatch;
use super::player::{Player, PlayerInfo};
use super::{
    announce, current, edits, file_name, load_bank, name_of_bank, name_of_sound, sanitize, LoadedBank, Sounds,
};

pub fn register(r: &mut Registry) {
    r.query("sound/overview", |project, (): ()| overview(project));
    r.task("sound/load-bank", |cx, bank: u32| load_bank(&cx, bank).map(|_| ()));
    r.task("sound/decoder-info", |cx, sound: u32| decoder_info(&cx, sound));

    r.task("sound/index", |cx, (): ()| index(&cx).map(|(_, count)| count));
    r.task("sound/search", |cx, text: String| search(&cx, &text));
    r.task("sound/find", |cx, what: SoundNumber| {
        let (files, _) = index(&cx)?;
        cx.read(|project| Ok(found(project, find(&files, &what))))
    });

    r.task("sound/set-alias", |cx, args: NameSound| {
        save_alias(&cx, AliasType::Sounds, &args.number, &args.name, &["sound"])
    });

    r.query("sound/player", |project, (): ()| Ok(project.parts.get::<Sounds>()?.player.info()));
    r.edit("sound/play", play_sound);
    r.edit("sound/play-event", play_first_sound);
    r.task("sound/play-number", |cx, what: SoundNumber| play_number(&cx, &what));
    r.edit("sound/pause", |project, (): ()| {
        project.parts.get_mut::<Sounds>()?.requests += 1;
        control(project, Player::toggle)
    });
    r.edit("sound/stop", |project, (): ()| {
        project.parts.get_mut::<Sounds>()?.requests += 1;
        control(project, Player::stop)
    });
    r.edit("sound/seek", |project, seconds: f64| control(project, |player| player.seek(seconds)));
    r.edit("sound/set-volume", |project, volume: f32| {
        let info = control(project, |player| player.set_volume(volume))?;
        project.shared.update(|settings: &mut Settings| settings.sound_editor.SoundEditor_Volume = info.volume);
        setting_changed(project, "SoundEditor_Volume");
        Ok(info)
    });
    r.edit("sound/set-loop", |project, is_looping: bool| {
        project.shared.update(|settings: &mut Settings| settings.sound_editor.SoundEditor_Loop = is_looping);
        setting_changed(project, "SoundEditor_Loop");
        control(project, |player| player.set_looping(is_looping))
    });

    r.task("sound/find-edited-banks", |cx, (): ()| edits::find_banks(&cx));
    r.task("sound/revert", |cx, args: EditSound| edits::revert(&cx, args.history, args.sound));
    r.edit("sound/discard", |project, args: EditSound| edits::discard(project, args.history, args.sound));

    r.task("sound/export", |cx, args: ExportSounds| export_sounds(&cx, args));
}

/// What there is to know about the sounds of the project beside its lists.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundOverview {
    /// The document that changes when a bank was read or saved.
    pub list: DocId,
    /// The one that changes with the replaced sounds.
    pub edits: DocId,
    /// The one that changes with the player.
    pub player: DocId,
    pub is_wwise: bool,
    /// Whether sounds can be brought back to those of the game.
    pub can_edit: bool,
    pub bank_count: usize,
    pub streamed_count: usize,
    pub edit_count: usize,
    /// What a save writes. Null until `sound/find-edited-banks` has found the banks of the replaced sounds.
    pub files_to_save: Option<Vec<String>>,
    /// Why nothing can be played or exported as WAV.
    pub decoder_error: Option<AppError>,
}

fn overview(project: &Project) -> Result<SoundOverview> {
    let sounds = project.parts.get::<Sounds>()?;
    let files = &sounds.files;
    let is_known = files.media_map.get().is_some() || sounds.edit_count() == 0;
    Ok(SoundOverview {
        list: sounds.list,
        edits: sounds.edits_doc,
        player: sounds.player_doc,
        is_wwise: files.is_wwise(),
        can_edit: files.can_edit(),
        bank_count: files.banks.len(),
        streamed_count: files.streamed_count(),
        edit_count: sounds.edit_count(),
        files_to_save: is_known.then(|| edits::unsaved_files(sounds, &project.shared.get::<Localization>())),
        decoder_error: sounds.player.decoder().check().err(),
    })
}

fn decoder_info(cx: &TaskContext, sound: u32) -> Result<SoundInfo> {
    let (decoder, source) = cx.read(|project| {
        let sounds = project.parts.get::<Sounds>()?;
        let (bank, loaded, index) = sounds.find_sound(sound)?;
        Ok((sounds.player.decoder().clone(), sounds.source(bank, loaded, index)))
    })?;
    decoder.info(&source.ok_or_else(|| AppError::unsupported("There is nothing to hear in this sound"))?)
}

/// The number of a sound as params and animations have it.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct SoundNumber {
    #[ts(type = "number")]
    pub number: i64,
    /// The type that an animation or cutscene has beside it.
    pub sound_type: Option<i32>,
}

/// An event that plays a sound, for lists and links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FoundSound {
    pub event: String,
    /// The name that the user or the app's list gives the sound.
    pub alias: Option<String>,
    pub bank: u32,
    pub bank_name: String,
    /// What the bank is for: a character, an asset or a map.
    pub bank_alias: Option<String>,
    pub bank_path: String,
    /// `Play_s000806100  (cs_main, Name)`
    pub label: String,
    /// The link that opens it. With `/play` at its end it also plays it.
    pub link: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct NameSound {
    /// The number in the sound's name, as params have it: `806100`.
    pub number: String,
    /// Without one, the sound loses the name it was given.
    pub name: String,
}

const MAX_FOUND: usize = 500;

/// Builds the index if that wasn't done yet, and gives how many events are in it.
pub(super) fn index(cx: &TaskContext) -> Result<(Arc<SoundFiles>, usize)> {
    let (files, text) =
        cx.read(|project| Ok((project.parts.get::<Sounds>()?.files.clone(), project.shared.get::<Localization>())))?;
    if files.index.get().is_none() {
        let built = files.index(&|| cx.check());
        match &built {
            Ok(index) => tracing::info!("{}", text.format("SOUND_Index_Log_Built", &[&index.event_count()])),
            Err(error) if error.code == ErrorCode::Cancelled => {}
            Err(error) => tracing::error!("{}", text.format("SOUND_Index_Log_Failed", &[&error.to_string()])),
        }
        built?;
    }
    let count = files.index(&|| cx.check())?.event_count();
    Ok((files, count))
}

/// The events that play a sound. When none has this type, those of every type.
fn find(files: &SoundFiles, what: &SoundNumber) -> Vec<SoundMatch> {
    let (Some(index), Ok(number)) = (files.index.get(), u64::try_from(what.number)) else { return Vec::new() };
    let letter = what.sound_type.and_then(|sound_type| sound_letter(files.game, sound_type));
    let found = index.find(number, letter);
    if found.is_empty() && letter.is_some() {
        index.find(number, None)
    } else {
        found
    }
}

fn search(cx: &TaskContext, text: &str) -> Result<Vec<FoundSound>> {
    let (files, _) = index(cx)?;
    let aliases = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.aliases.clone()))?;
    let matches = files.index.get().map(|index| index.search(text, &files, &aliases, MAX_FOUND));
    cx.read(|project| Ok(found(project, matches.unwrap_or_default())))
}

pub(super) fn found(project: &Project, matches: Vec<SoundMatch>) -> Vec<FoundSound> {
    let (Ok(sounds), Ok(model)) = (project.parts.get::<Sounds>(), project.parts.get::<ProjectModel>()) else {
        return Vec::new();
    };
    let banks = &sounds.files.banks;
    let all = matches.into_iter().filter_map(|found| {
        let bank = banks.get(found.bank)?;
        let bank_alias = name_of_bank(&model.aliases, &bank.name).map(str::to_owned);
        let alias = found.sound_id.and_then(|id| name_of_sound(&model.aliases, id)).map(str::to_owned);
        let label = match &bank_alias {
            Some(alias) => format!("{}  ({}, {alias})", found.event, bank.name),
            None => format!("{}  ({})", found.event, bank.name),
        };
        Some(FoundSound {
            link: format!("sound/event/{}/{}", bank.path.as_str().replace('/', "|"), found.event),
            event: found.event,
            alias,
            bank: bank.id,
            bank_name: bank.name.clone(),
            bank_alias,
            bank_path: bank.path.as_str().to_owned(),
            label,
        })
    });
    all.collect()
}

fn control(project: &mut Project, run: impl FnOnce(&Player)) -> Result<PlayerInfo> {
    let sounds = project.parts.get::<Sounds>()?;
    run(&sounds.player);
    let info = sounds.player.info();
    announce(project, vec![sounds.player_doc], ChangedIds::All);
    Ok(info)
}

fn setting_changed(project: &Project, key: &str) {
    project.emit(HostEvent::SettingsChanged(SettingsChanged { keys: vec![key.to_owned()] }));
}

pub(crate) fn play_sound(project: &mut Project, sound: u32) -> Result<PlayerInfo> {
    let (bank, loaded, index) = project.parts.get::<Sounds>()?.find_sound(sound)?;
    let loaded = loaded.clone();
    play(project, bank, &loaded, index)
}

/// The first sound of an event that can be heard.
pub(crate) fn play_first_sound(project: &mut Project, event: u32) -> Result<PlayerInfo> {
    let (bank, loaded, index) = project.parts.get::<Sounds>()?.find_event(event)?;
    let loaded = loaded.clone();
    play_event(project, bank, &loaded, index)
}

fn play(project: &mut Project, bank: usize, loaded: &Arc<LoadedBank>, index: usize) -> Result<PlayerInfo> {
    let sounds = project.parts.get_mut::<Sounds>()?;
    sounds.requests += 1;
    sounds.player.decoder().check()?;
    let source = sounds.source(bank, loaded, index);
    let source = source.ok_or_else(|| AppError::unsupported("There is nothing to hear in this sound"))?;
    control(project, |player| player.play(loaded.sound_id(index), source))
}

fn play_event(project: &mut Project, bank: usize, loaded: &Arc<LoadedBank>, event: usize) -> Result<PlayerInfo> {
    match project.parts.get::<Sounds>()?.first_sound(loaded, event) {
        Some(sound) => play(project, bank, loaded, sound),
        None => {
            let name = loaded.events.get(event).map(|event| event.display_name()).unwrap_or_default();
            let text = project.shared.get::<Localization>();
            Err(AppError::not_found(text.format("SOUND_Reference_Inline_No_Audio", &[&name])))
        }
    }
}

/// For the button beside a field with the number of a sound. It plays without a view of the Sound Editor. When the user
/// stops it or plays something else before it is found, it isn't played.
fn play_number(cx: &TaskContext, what: &SoundNumber) -> Result<PlayerInfo> {
    let request = cx.edit(|project| {
        control(project, Player::stop)?;
        let sounds = project.parts.get_mut::<Sounds>()?;
        sounds.requests += 1;
        Ok(sounds.requests)
    })?;
    let (files, _) = index(cx)?;
    let text = cx.read(|project| Ok(project.shared.get::<Localization>()))?;
    let matches = find(&files, what);
    let first = matches.first().filter(|_| what.number > 0);
    let first = first.ok_or_else(|| AppError::not_found(text.format("SOUND_Reference_Missing", &[&what.number])))?;
    let bank = &files.banks[first.bank];
    let loaded = load_bank(cx, bank.id)?;
    let event = loaded
        .find_event(&first.event)
        .ok_or_else(|| AppError::not_found(text.format("SOUND_Log_Event_Not_Found", &[&first.event, &bank.name])))?;
    cx.edit(|project| {
        let sounds = current(project, &files)?;
        if sounds.requests != request {
            return Ok(sounds.player.info());
        }
        play_event(project, first.bank, &loaded, event)
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct EditSound {
    pub history: HistoryId,
    pub sound: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct ExportSounds {
    pub what: Exported,
    pub format: ExportFormat,
    /// Asks the user without one.
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum Exported {
    /// Goes to the folder itself. The others go to a folder in it with their name.
    Sound {
        sound: u32,
    },
    /// Sounds of one bank, such as those that a filter shows.
    Sounds {
        sounds: Vec<u32>,
    },
    Event {
        event: u32,
    },
    /// It is loaded first if it wasn't.
    Bank {
        bank: u32,
    },
}

/// Null when the user chose no folder.
fn export_sounds(cx: &TaskContext, args: ExportSounds) -> Result<Option<ExportReport>> {
    let decoder = cx.read(|project| Ok(project.parts.get::<Sounds>()?.player.decoder().clone()))?;
    if args.format == ExportFormat::Wav {
        decoder.check()?;
    }
    let Some(folder) = folder(cx, args.folder)? else { return Ok(None) };
    if let Exported::Bank { bank } = args.what {
        load_bank(cx, bank)?;
    }

    let (label, has_folder, items) = cx.read(|project| {
        let sounds = project.parts.get::<Sounds>()?;
        // Of one bank, because an export of several could have two sounds with the same name for different reasons
        let (bank, loaded, picked, label) = match &args.what {
            Exported::Sound { sound } => {
                let (bank, loaded, index) = sounds.find_sound(*sound)?;
                (bank, loaded, vec![index], loaded.sounds[index].display_name())
            }
            Exported::Sounds { sounds: ids } => {
                let found: Vec<_> = ids.iter().map(|id| sounds.find_sound(*id)).collect::<Result<_>>()?;
                let (bank, loaded, _) =
                    *found.first().ok_or_else(|| AppError::invalid("There are no sounds to export"))?;
                if found.iter().any(|(other, ..)| *other != bank) {
                    return Err(AppError::invalid("Only sounds of one bank can be exported together"));
                }
                let label = sounds.files.banks[bank].label();
                let label = if found.len() < loaded.sounds.len() { format!("{label}_filtered") } else { label };
                (bank, loaded, found.iter().map(|(.., index)| *index).collect(), label)
            }
            Exported::Event { event } => {
                let (bank, loaded, index) = sounds.find_event(*event)?;
                let event = &loaded.events[index];
                (bank, loaded, event.sounds.clone(), event.display_name())
            }
            Exported::Bank { bank } => {
                let bank = sounds.find_bank(*bank)?;
                let loaded = sounds.loaded(bank).ok_or_else(|| AppError::conflict("The bank was saved meanwhile"))?;
                (bank, loaded, (0..loaded.sounds.len()).collect(), sounds.files.banks[bank].label())
            }
        };
        let kind = sounds.files.banks[bank].kind;
        if args.format == ExportFormat::Wem && kind != BankKind::Wwise {
            return Err(AppError::unsupported("Only the Wwise games have wem files"));
        }
        let items = picked.into_iter().filter_map(|index| {
            let (sound, source) = (&loaded.sounds[index], sounds.source(bank, loaded, index)?);
            Some((index, Item { name: sound.display_name(), file: file_name(sound, index, kind), source }))
        });
        Ok((label, !matches!(args.what, Exported::Sound { .. }), export::plan(items)))
    })?;

    let text = cx.shared().get::<Localization>();
    cx.title(text.format("SOUND_Export_Preparing", &[&label]));
    let folder = if has_folder { folder.join(sanitize(&label)) } else { folder };
    export::export(cx, &*decoder, &label, &folder, args.format, &items).map(Some)
}

/// The folder to export to. The one that the user chooses is where the next choice begins.
fn folder(cx: &TaskContext, given: Option<String>) -> Result<Option<PathBuf>> {
    if let Some(folder) = given {
        let folder = PathBuf::from(folder);
        return match folder.is_absolute() {
            true => Ok(Some(folder)),
            false => Err(AppError::invalid("The folder to export to must be a full path")),
        };
    }
    let platform = cx.shared().service::<dyn Platform>();
    let platform = platform.ok_or_else(|| AppError::unsupported("There is nobody to choose a folder"))?;
    let last = cx.shared().get::<Settings>().sound_editor.SoundEditor_Export_Folder.clone();
    let options = PickOptions {
        title: Some(cx.shared().get::<Localization>().get("SOUND_Export_Dialog_Folder").to_owned()),
        folder: Some(last).filter(|last| Path::new(last).is_dir()),
        ..PickOptions::default()
    };
    let Some(folder) = platform.pick_folder(&options)? else { return Ok(None) };
    cx.shared().update(|settings: &mut Settings| settings.sound_editor.SoundEditor_Export_Folder = folder.clone());
    cx.emit(HostEvent::SettingsChanged(SettingsChanged { keys: vec!["SoundEditor_Export_Folder".to_owned()] }));
    Ok(Some(folder.into()))
}
