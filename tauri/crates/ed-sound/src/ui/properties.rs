//! What is known about the bank and the sound or event that a view has selected (`SoundProperties.cs`).

use std::sync::Arc;

use sb_contract::{Project, Registry, Result};
use sb_project::project_model::{Aliases, ProjectModel};
use sb_settings::Localization;
use sb_sound::{SoundId, WwiseBank};
use serde::Serialize;
use ts_rs::TS;

use super::lists::{actions, codec, length, source_key, time};
use super::views::{text, OfView, ShownBank, SoundTab, SoundViews};
use crate::backend::{
    name_of_bank, name_of_sound, BankFormat, BankKind, Event, EventKind, LoadedBank, NameSource, Place, ProjectNote,
    Sound, SoundInfo, Sounds,
};

pub(super) fn register(r: &mut Registry) {
    r.query("sound/properties", properties);
}

/// A line: what it is, and its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SoundFact {
    pub name: String,
    pub value: String,
}

/// An event that plays a sound, or a sound that an event plays. `sound/view/go` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundLink {
    pub id: u32,
    pub text: String,
    pub can_play: bool,
}

/// The number that a sound has in params and animations, and the name the project gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SoundAlias {
    pub number: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundProperties {
    pub bank: Vec<SoundFact>,
    /// Whether the rest is about an event. Null when nothing is selected.
    pub shown: Option<SoundTab>,
    pub facts: Vec<SoundFact>,
    /// The events that play the sound, or the sounds that the event plays.
    pub links: Vec<SoundLink>,
    /// How many more there are.
    pub more: usize,
    /// Null when the name has no number, so that it can't have an alias.
    pub alias: Option<SoundAlias>,
    /// What the decoder says about the sound. Null until `sound/view/info` has asked it.
    pub decoder: Option<Vec<SoundFact>>,
    pub decoder_error: Option<String>,
}

const MOST_EVENTS: usize = 50;
const MOST_SOUNDS: usize = 100;

struct Facts<'a>(&'a Localization, Vec<SoundFact>);

impl Facts<'_> {
    fn add(&mut self, key: &str, value: impl ToString) {
        self.1.push(SoundFact { name: self.0.get(key).to_owned(), value: value.to_string() });
    }

    fn add_some(&mut self, key: &str, value: Option<impl ToString>) {
        if let Some(value) = value.map(|value| value.to_string()).filter(|value| !value.is_empty()) {
            self.add(key, value);
        }
    }
}

fn properties(project: &Project, args: OfView) -> Result<Option<SoundProperties>> {
    let (sounds, views) = (project.parts.get::<Sounds>()?, project.parts.get::<SoundViews>()?);
    let view = views.get(args.view)?;
    let Some(bank) = view.bank(sounds) else { return Ok(None) };
    let (words, aliases) = (text(project), &project.parts.get::<ProjectModel>()?.aliases);
    let mut result = SoundProperties {
        bank: bank_facts(&words, aliases, &bank),
        shown: None,
        facts: Vec::new(),
        links: Vec::new(),
        more: 0,
        alias: None,
        decoder: None,
        decoder_error: None,
    };
    let Some(loaded) = bank.loaded else { return Ok(Some(result)) };
    if view.tab(sounds) == SoundTab::Events {
        let Some(event) = view.event(sounds).map(|index| &loaded.events[index]) else { return Ok(Some(result)) };
        let seconds = |index: usize| {
            let source = sounds.source(bank.index, loaded, index);
            let info = source.and_then(|source| views.info(&source)?.as_ref().ok());
            let known = info.filter(|info| info.samples > 0).map(|info| info.seconds);
            known.unwrap_or_else(|| sounds.format_of(bank.index, &loaded.sounds[index]).seconds)
        };
        let link = |index: &usize| SoundLink {
            id: loaded.sound_id(*index),
            text: format!("{}  {}", loaded.sounds[*index].display_name(), time(seconds(*index))),
            can_play: loaded.sounds[*index].can_play(),
        };
        result.shown = Some(SoundTab::Events);
        result.facts = event_facts(&words, event);
        result.links = event.sounds.iter().take(MOST_SOUNDS).map(link).collect();
        result.more = event.sounds.len().saturating_sub(MOST_SOUNDS);
        result.alias = alias(aliases, event.sound_id);
        return Ok(Some(result));
    }

    let Some(index) = view.sound(sounds) else { return Ok(Some(result)) };
    let sound = &loaded.sounds[index];
    result.shown = Some(SoundTab::Sounds);
    result.facts = sound_facts(&words, sounds, &bank, sound);
    result.links = sound.played_by.iter().take(MOST_EVENTS).map(|event| event_link(aliases, loaded, *event)).collect();
    result.more = sound.played_by.len().saturating_sub(MOST_EVENTS);
    result.alias = alias(aliases, sound.sound_id);
    match sounds.source(bank.index, loaded, index).and_then(|source| views.info(&source)) {
        Some(Ok(info)) => result.decoder = Some(decoder_facts(&words, info)),
        Some(Err(error)) => result.decoder_error = Some(error.clone()),
        None => {}
    }
    Ok(Some(result))
}

fn event_link(aliases: &Aliases, loaded: &Arc<LoadedBank>, index: usize) -> SoundLink {
    let event = &loaded.events[index];
    let alias = event.sound_id.and_then(|id| name_of_sound(aliases, id)).filter(|alias| !alias.is_empty());
    SoundLink {
        id: loaded.event_id(index),
        text: match alias {
            Some(alias) => format!("{}  ({alias})", event.display_name()),
            None => event.display_name(),
        },
        can_play: event.sounds.iter().any(|sound| loaded.sounds[*sound].can_play()),
    }
}

fn alias(aliases: &Aliases, id: Option<SoundId>) -> Option<SoundAlias> {
    let name = |id| name_of_sound(aliases, id).unwrap_or_default().to_owned();
    id.map(|id| SoundAlias { number: id.to_string(), name: name(id) })
}

fn bank_facts(words: &Localization, aliases: &Aliases, bank: &ShownBank) -> Vec<SoundFact> {
    let file = bank.file;
    let mut facts = Facts(words, Vec::new());
    facts.add("SOUND_Prop_Path", file.path.as_str());
    facts.add_some("SOUND_Prop_File_Alias", name_of_bank(aliases, &file.name));
    facts.add_some("SOUND_Prop_Language", Some(&file.language));
    let Some(loaded) = bank.loaded else { return facts.1 };

    let mut formats = Vec::new();
    for format in loaded.formats.iter().map(|format| format_text(words, format)) {
        if !formats.contains(&format) {
            formats.push(format);
        }
    }
    facts.add("SOUND_Prop_Format", formats.join(", "));
    facts.add("SOUND_Prop_Sounds", loaded.sounds.len());
    if file.kind == BankKind::Wwise {
        facts.add("SOUND_Prop_Bank_Id", WwiseBank::hash(&file.name));
        facts.add("SOUND_Prop_Events", loaded.event_count);
        facts.add("SOUND_Prop_Streamed", loaded.sounds.iter().filter(|sound| sound.is_streamed()).count());
        facts.add_some("SOUND_Prop_Generated", Some(loaded.generated_count).filter(|count| *count > 0));
    } else {
        let notes: Vec<_> = loaded.projects.iter().map(|note| note_text(words, note)).collect();
        facts.add(
            "SOUND_Prop_Fev",
            match notes.is_empty() {
                true => words.get("SOUND_Fev_None").to_owned(),
                false => notes.join("; "),
            },
        );
    }
    facts.1
}

pub fn format_text(words: &Localization, format: &BankFormat) -> String {
    match format {
        BankFormat::Fmod { version, codec, encrypted: true } => {
            format!("{version} {codec} ({})", words.get("SOUND_Label_Encrypted"))
        }
        BankFormat::Fmod { version, codec, encrypted: false } => format!("{version} {codec}"),
        BankFormat::Wwise { version } => format!("Wwise v{version}"),
    }
}

fn note_text(words: &Localization, note: &ProjectNote) -> String {
    match note {
        ProjectNote::Own { events, sound_defs, legacy } => {
            words.format(if *legacy { "SOUND_Fev_Info_Legacy" } else { "SOUND_Fev_Info" }, &[events, sound_defs])
        }
        ProjectNote::Empty { reason } => reason.clone().unwrap_or_else(|| words.get("SOUND_Fev_Empty").to_owned()),
        ProjectNote::Shared(projects) => {
            let projects: Vec<_> = projects.iter().map(|(name, count)| format!("{name} ({count})")).collect();
            words.format("SOUND_Fev_Info_Shared", &[&projects.join(", ")])
        }
        ProjectNote::Language { project, events } => words.format("SOUND_Fev_Info_Language", &[project, events]),
    }
}

/// `806100 (type s)`
fn with_type(words: &Localization, id: Option<SoundId>) -> Option<String> {
    id.map(|id| format!("{id} ({} {})", words.get("SOUND_Prop_Sound_Type"), id.kind))
}

fn sound_facts(words: &Localization, sounds: &Sounds, bank: &ShownBank, sound: &Sound) -> Vec<SoundFact> {
    let format = sounds.format_of(bank.index, sound);
    let mut facts = Facts(words, Vec::new());
    facts.add_some("SOUND_Prop_Name", Some(&sound.name));
    facts.add_some("SOUND_Prop_Sound_Id", with_type(words, sound.sound_id));
    facts.add_some("SOUND_Prop_Media_Id", Some(sound.media).filter(|media| *media != 0));
    facts.add_some("SOUND_Prop_Source_File", sound.source_file.as_ref());
    facts.add_some("SOUND_Prop_Inner_File", sound.inner_file.as_ref());
    facts.add("SOUND_Prop_Codec", codec(words, sound, &format.codec));
    facts.add_some("SOUND_Prop_Rate", (format.sample_rate > 0).then(|| format!("{} Hz", format.sample_rate)));
    facts.add_some("SOUND_Prop_Channels", Some(format.channels).filter(|channels| *channels > 0));
    let seconds = (format.seconds > 0.0).then(|| length(format.seconds, format.is_approximate));
    facts.add_some("SOUND_Prop_Length", seconds);
    let end = sound.loop_end.unwrap_or_default();
    facts.add_some("SOUND_Prop_Loop", sound.loop_start.map(|start| format!("{start} - {end}")));
    if bank.file.kind == BankKind::Wwise {
        facts.add("SOUND_Prop_Source", words.get(source_key(sound)));
        facts.add_some("SOUND_Prop_Stream_Path", sound.stream_path().map(|path| path.as_str()));
        facts.add("SOUND_Prop_Sound_Objects", sound.object_count);
    }
    let note = match sound.place {
        Place::NotAudio => Some("SOUND_Note_Not_Audio"),
        Place::Missing => Some("SOUND_Note_Missing_Stream"),
        Place::EmptySample { .. } => Some("SOUND_Note_Empty"),
        Place::Sample { .. } | Place::InBank(_) | Place::Streamed(_) => None,
    };
    facts.add_some("SOUND_Prop_Note", note.map(|key| words.get(key)));
    facts.1
}

fn event_facts(words: &Localization, event: &Event) -> Vec<SoundFact> {
    let mut facts = Facts(words, Vec::new());
    let is_fmod = matches!(event.kind, EventKind::Fmod { .. });
    facts.add("SOUND_Prop_Name", event.display_name());
    facts.add_some("SOUND_Prop_Event_Id", (!is_fmod).then_some(event.id));
    let source = match event.name_source {
        NameSource::Unknown => "SOUND_Event_Name_Source_None",
        NameSource::List => "SOUND_Event_Name_Source_Table",
        NameSource::Rule => "SOUND_Event_Name_Source_Rule",
        NameSource::Guess => "SOUND_Event_Name_Source_Guess",
        NameSource::Project => "SOUND_Event_Name_Source_Fev",
    };
    facts.add("SOUND_Prop_Name_Source", words.get(source));
    facts.add_some("SOUND_Prop_Sound_Id", with_type(words, event.sound_id));
    facts.add(if is_fmod { "SOUND_Prop_Layers" } else { "SOUND_Prop_Actions" }, actions(words, event));
    if let EventKind::Fmod { is_unread, sound_defs, .. } = &event.kind {
        facts.add_some("SOUND_Prop_Sound_Defs", Some(sound_defs.join("\n")));
        facts.add_some("SOUND_Prop_Note", is_unread.then(|| words.get("SOUND_Events_Layers_Unread_TT")));
    }
    let external = if is_fmod { "SOUND_Events_External_Fev_TT" } else { "SOUND_Events_External_TT" };
    let external = (event.external > 0).then(|| words.format(external, &[&event.external]));
    facts.add_some("SOUND_Prop_Note", external);
    facts.1
}

fn decoder_facts(words: &Localization, info: &SoundInfo) -> Vec<SoundFact> {
    let mut facts = Facts(words, Vec::new());
    facts.add_some("SOUND_Prop_Encoding", info.encoding.as_ref());
    facts.add("SOUND_Prop_Rate", format!("{} Hz", info.sample_rate));
    facts.add("SOUND_Prop_Channels", info.channels);
    facts.add("SOUND_Prop_Length", words.format("SOUND_Decoder_Length", &[&time(info.seconds), &info.samples]));
    let end = info.loop_end.unwrap_or_default();
    facts.add_some("SOUND_Prop_Loop", info.loop_start.map(|start| format!("{start} - {end}")));
    facts.add_some("SOUND_Prop_Stream_Name", info.stream_name.as_ref());
    let subsong = (info.stream_total > 1).then(|| format!("{} / {}", info.stream_index, info.stream_total));
    facts.add_some("SOUND_Prop_Subsong", subsong);
    facts.add_some("SOUND_Prop_Metadata", info.metadata.as_ref());
    facts.1
}
