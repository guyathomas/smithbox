//! The three lists. Their one argument is the view; what they show and search is in [`SoundView`].

use ed_project::metadata_ui::alias_doc;
use sb_contract::list::{ListContent, ListSelection, VanillaStatus};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::{AliasType, Aliases, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::Value as Json;

use super::views::{text, Searched, SoundView, SoundViews};
use crate::backend::{
    name_of_bank, name_of_sound, BankFile, BankKind, BankState, Event, EventKind, LoadedBank, NameSource, Place, Sound,
    SoundInfo, Sounds,
};

#[derive(Deserialize)]
struct Args {
    view: u32,
}

fn view_of(args: &Json) -> Result<u32> {
    let args: Args = serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
    Ok(args.view)
}

/// What every list needs.
struct Shown<'a> {
    sounds: &'a Sounds,
    views: &'a SoundViews,
    view: &'a SoundView,
    aliases: &'a Aliases,
}

impl<'a> Shown<'a> {
    fn new(project: &'a Project, args: &Json) -> Result<Self> {
        let views = project.parts.get::<SoundViews>()?;
        Ok(Self {
            sounds: project.parts.get()?,
            views,
            view: views.get(view_of(args)?)?,
            aliases: &project.parts.get::<ProjectModel>()?.aliases,
        })
    }

    fn docs(&self, project: &Project) -> Vec<DocId> {
        docs(project, self.sounds)
    }

    /// Only the sounds of some games can be changed, so only theirs have colours.
    fn bank_status(&self, index: usize) -> VanillaStatus {
        match self.sounds.files().can_edit() {
            true => self.sounds.bank_status(index),
            false => VanillaStatus::None,
        }
    }
}

/// The banks, the replaced sounds and the aliases that name them.
pub(super) fn docs(project: &Project, sounds: &Sounds) -> Vec<DocId> {
    let types = [AliasType::Sounds, AliasType::Characters, AliasType::Assets, AliasType::MapNames];
    let aliases = types.into_iter().filter_map(|of| alias_doc(project, of).ok());
    [sounds.list_doc(), sounds.edits_doc()].into_iter().chain(aliases).collect()
}

/// One thing at a time can be selected.
fn one(selection: &ListSelection) -> Option<u32> {
    selection.active.or(selection.ids.last().copied())
}

/// The groups in the order of the list. The banks are sorted by them.
pub(super) fn groups(banks: &[BankFile]) -> impl Iterator<Item = &str> {
    banks.chunk_by(|a, b| a.group == b.group).map(|group| group[0].group.as_str())
}

/// The headings have the last ids that there are, which no object gets.
const FIRST_GROUP: u32 = u32::MAX;

pub(super) fn group_of_row(banks: &[BankFile], row: u32) -> Option<&str> {
    // More would reach into the ids of objects only with millions of them
    groups(banks).nth((FIRST_GROUP - row) as usize)
}

/// `sound/banks` (`SoundContainerList.cs`): the groups as headings with the banks of each. Cells: the name with the language, the
/// alias, the text for the tooltip, a star when a save will write it, why it couldn't be read, the path, and whether it is one of Wwise.
pub(super) struct BankList;

impl BankList {
    fn matches(shown: &Shown, filter: &Filter, index: usize, bank: &BankFile) -> bool {
        let status = || shown.bank_status(index);
        let alias = name_of_bank(shown.aliases, &bank.name).unwrap_or_default();
        filter.is_empty()
            || filter.matches(&Candidate::new(&bank.name).alias(alias).status(&status))
            || !filter.has_status_term() && filter.matches(&Candidate::new(bank.path.as_str()))
    }

    fn row(shown: &Shown, words: &Localization, settings: &Settings, index: usize, bank: &BankFile) -> ListRow {
        let files = shown.sounds.files();
        let vanilla = shown.bank_status(index);
        let mut tip = bank.path.as_str().to_owned();
        if matches!(vanilla, VanillaStatus::Modified | VanillaStatus::Added) {
            let path = files.project_path(&bank.path);
            tip = format!("{tip}\n{}", words.format("SOUND_Banks_Project_TT", &[&path.as_str()]));
        }
        let alias = match settings.sound_editor.SoundEditor_Bank_List_Display_Aliases {
            true => name_of_bank(shown.aliases, &bank.name).unwrap_or_default(),
            false => "",
        };
        let cells = vec![
            match bank.language.is_empty() {
                true => bank.name.clone(),
                false => format!("{} [{}]", bank.name, bank.language),
            },
            alias.to_owned(),
            tip,
            if shown.sounds.is_edited(index) { "*".to_owned() } else { String::new() },
            match shown.sounds.state(index) {
                BankState::Failed(error) => error.message.clone(),
                _ => String::new(),
            },
            bank.path.as_str().to_owned(),
            if bank.kind == BankKind::Wwise { "Wwise".to_owned() } else { String::new() },
        ];
        let selected = shown.view.bank(shown.sounds).is_some_and(|bank| bank.index == index);
        ListRow { vanilla, depth: 1, selected, active: selected, ..ListRow::new(bank.id, cells) }
    }
}

impl ListSource for BankList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let shown = Shown::new(project, args)?;
        let filter = shown.view.filter(Searched::Banks);
        let mut rows = Vec::new();
        let mut index = 0;
        for (heading, group) in (0..).zip(shown.sounds.files().banks.chunk_by(|a, b| a.group == b.group)) {
            let found = (index..).zip(group).filter(|(index, bank)| Self::matches(&shown, &filter, *index, bank));
            let found: Vec<_> = found.map(|(_, bank)| bank.id).collect();
            index += group.len();
            if found.is_empty() {
                continue;
            }
            rows.push(FIRST_GROUP - heading);
            // A search also finds what is in a closed group
            if !filter.is_empty() || !shown.view.folded.contains(&group[0].group) {
                rows.extend(found);
            }
        }
        Ok(ListContent { rows, docs: shown.docs(project) })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let shown = Shown::new(project, args)?;
        let filter = shown.view.filter(Searched::Banks);
        let (words, settings) = (text(project), project.shared.get::<Settings>());
        let files = shown.sounds.files();
        let row = |id: &u32| {
            if let Some((index, bank)) = files.bank(*id) {
                return Self::row(&shown, &words, &settings, index, bank);
            }
            let Some(group) = group_of_row(&files.banks, *id) else { return ListRow::gone(*id) };
            let of_group = files.banks.iter().enumerate().filter(|(_, bank)| bank.group == group);
            let count = of_group.filter(|(index, bank)| Self::matches(&shown, &filter, *index, bank)).count();
            let open = Some(!filter.is_empty() || !shown.view.folded.contains(group));
            ListRow { heading: true, open, ..ListRow::new(*id, vec![format!("{group} ({count})")]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let files = project.parts.get::<Sounds>()?.files();
        match one(&selection).filter(|id| files.bank(*id).is_some()) {
            Some(bank) => SoundViews::select_bank(project, view_of(args)?, bank),
            None => Ok(()),
        }
    }
}

/// `sound/sounds` (`SoundEntryList.cs`): the sounds of the bank. Cells: the place, whether it is playing, the name, why it can't be
/// heard (`(empty)`), the alias, the length, the format, the source, the text about a replacement that isn't saved, the file
/// it was made from, the sound ID, the media ID, the streamed file, and whether the game's own can be brought back.
pub(super) struct SoundList;

/// The ids of the sounds that the search leaves.
pub(super) fn listed_sounds(project: &Project, sounds: &Sounds, view: &SoundView) -> Result<Vec<u32>> {
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let Some((bank, loaded)) = view.bank(sounds).and_then(|bank| Some((bank.index, bank.loaded?))) else {
        return Ok(Vec::new());
    };
    let filter = view.filter(Searched::Sounds);
    let found = |(index, sound): &(usize, &Sound)| {
        if filter.is_empty() {
            return true;
        }
        let status = || match sounds.files().can_edit() {
            true => sounds.sound_status(bank, loaded, *index),
            false => VanillaStatus::None,
        };
        let alias = sound.sound_id.and_then(|id| name_of_sound(aliases, id)).unwrap_or_default();
        let ids = [sound.sound_id.map(|id| id.to_string()), (sound.media != 0).then(|| sound.media.to_string())];
        filter.matches(&Candidate::new(&sound.display_name()).alias(alias).status(&status))
            || !filter.has_status_term() && ids.iter().flatten().any(|id| filter.matches(&Candidate::new(id)))
    };
    Ok(loaded.sounds.iter().enumerate().filter(found).map(|(index, _)| loaded.sound_id(index)).collect())
}

/// What the player has, unless it ended.
fn playing(sounds: &Sounds) -> Option<u32> {
    let player = sounds.player();
    player.is_active().then(|| player.info().sound).flatten()
}

impl SoundList {
    fn row(shown: &Shown, words: &Localization, settings: &Settings, id: u32) -> Option<ListRow> {
        let sounds = shown.sounds;
        let (bank, loaded, index) = sounds.find_sound(id).ok()?;
        let (sound, file) = (&loaded.sounds[index], &sounds.files().banks[bank]);
        let info = info_of(shown, bank, loaded, index);
        let format = sounds.format_of(bank, sound);
        let mark = |edit: &crate::backend::MediaEdit| {
            let key = if edit.is_vanilla { "SOUND_Edit_Mark_Vanilla_TT" } else { "SOUND_Edit_Mark_TT" };
            words.format(key, &[&edit.label])
        };
        let alias = match settings.sound_editor.SoundEditor_Entry_List_Display_Aliases {
            true => sound.sound_id.and_then(|id| name_of_sound(shown.aliases, id)).unwrap_or_default(),
            false => "",
        };
        let (rate, channels) = match info {
            Some(info) => (or(info.sample_rate, format.sample_rate), or(info.channels, format.channels)),
            None => (format.sample_rate, format.channels),
        };
        let codec = codec(words, sound, &format.codec);
        let can_revert = sounds.files().can_edit() && sound.place != Place::NotAudio;
        let cells = vec![
            index.to_string(),
            flag(playing(sounds) == Some(id)),
            sound.display_name(),
            match sound.place {
                Place::NotAudio => words.get("SOUND_Label_Not_Audio").to_owned(),
                _ if !sound.can_play() => words.get("SOUND_Label_Empty").to_owned(),
                _ => String::new(),
            },
            alias.to_owned(),
            match info.filter(|info| info.samples > 0) {
                Some(info) => time(info.seconds),
                None if format.seconds > 0.0 => length(format.seconds, format.is_approximate),
                None => String::new(),
            },
            match rate > 0 {
                true => format!("{codec} {} kHz {channels} ch", (f64::from(rate) / 100.0).round() / 10.0),
                false => codec,
            },
            match file.kind {
                BankKind::Wwise => words.get(source_key(sound)).to_owned(),
                _ => sound.inner_file.as_deref().unwrap_or_default().to_owned(),
            },
            sounds.edit_of(bank, sound).map(|edit| mark(edit)).unwrap_or_default(),
            sound.source_file.clone().unwrap_or_default(),
            sound.sound_id.map(|id| id.to_string()).unwrap_or_default(),
            if sound.media == 0 { String::new() } else { sound.media.to_string() },
            sound.stream_path().map(|path| path.as_str().to_owned()).unwrap_or_default(),
            flag(can_revert && sounds.is_in_project(bank, sound)),
        ];
        let vanilla = match sounds.files().can_edit() {
            true => sounds.sound_status(bank, loaded, index),
            false => VanillaStatus::None,
        };
        let selected = shown.view.sound(sounds) == Some(index);
        Some(ListRow { vanilla, selected, active: selected, ..ListRow::new(id, cells) })
    }
}

fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}

fn or(value: i32, other: i32) -> i32 {
    if value > 0 {
        value
    } else {
        other
    }
}

/// What the decoder said about a sound, if it was asked.
fn info_of<'a>(
    shown: &Shown<'a>,
    bank: usize,
    loaded: &std::sync::Arc<LoadedBank>,
    index: usize,
) -> Option<&'a SoundInfo> {
    let source = shown.sounds.source(bank, loaded, index)?;
    shown.views.info(&source)?.as_deref().ok()
}

pub(super) fn codec(words: &Localization, sound: &Sound, codec: &str) -> String {
    match sound.place {
        Place::NotAudio => words.get("SOUND_Codec_Plugin_Data").to_owned(),
        _ => codec.to_owned(),
    }
}

pub(super) fn source_key(sound: &Sound) -> &'static str {
    if sound.is_streamed() {
        "SOUND_Source_Streamed"
    } else {
        "SOUND_Source_InBank"
    }
}

/// `~1:02.5` when it was worked out from the size.
pub(super) fn length(seconds: f64, is_approximate: bool) -> String {
    format!("{}{}", if is_approximate { "~" } else { "" }, time(seconds))
}

/// `1:02.5` or `1:02:03`, without rounding up. `-` for no time.
pub(super) fn time(seconds: f64) -> String {
    if seconds.is_nan() || seconds <= 0.0 {
        return "-".to_owned();
    }
    let tenths = (seconds * 10.0) as u64;
    let (all, tenth) = (tenths / 10, tenths % 10);
    match all / 3600 {
        0 => format!("{}:{:02}.{tenth}", all / 60, all % 60),
        hours => format!("{hours}:{:02}:{:02}", all / 60 % 60, all % 60),
    }
}

impl ListSource for SoundList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let shown = Shown::new(project, args)?;
        let mut docs = shown.docs(project);
        docs.push(shown.sounds.player_doc());
        Ok(ListContent { rows: listed_sounds(project, shown.sounds, shown.view)?, docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let shown = Shown::new(project, args)?;
        let (words, settings) = (text(project), project.shared.get::<Settings>());
        let row = |id: &u32| Self::row(&shown, &words, &settings, *id).unwrap_or_else(|| ListRow::gone(*id));
        Ok(ids.iter().map(row).collect())
    }

    /// Typing finds the name, not its place.
    fn text(&self, project: &Project, _: &Json, id: u32) -> Result<String> {
        let found = project.parts.get::<Sounds>()?.find_sound(id);
        Ok(found.map(|(_, loaded, index)| loaded.sounds[index].display_name()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        match one(&selection) {
            Some(sound) => SoundViews::select_sound(project, view_of(args)?, sound),
            None => Ok(()),
        }
    }
}

/// `sound/events` (`SoundEventList.cs`): the events of the bank. Cells: the place, whether one of its sounds is playing, the name, how the
/// name is known, the alias, what it does, how many sounds it can play or what is known instead, the text about that, how many
/// of them can be heard, the sound ID, and in the Wwise games its own ID.
pub(super) struct EventList;

/// `Play x2, Stop`
pub(super) fn actions(words: &Localization, event: &Event) -> String {
    let (play, stop, other) = match &event.kind {
        EventKind::Fmod { is_unread: true, .. } => return "?".to_owned(),
        EventKind::Fmod { layers: 1, .. } => return words.get("SOUND_Event_Layer").to_owned(),
        EventKind::Fmod { layers, .. } => return words.format("SOUND_Event_Layers", &[layers]),
        EventKind::Wwise { play, stop, other } => (*play, *stop, *other),
    };
    let times = |count: usize, key: &str| match count {
        0 => None,
        1 => Some(words.get(key).to_owned()),
        _ => Some(format!("{} x{count}", words.get(key))),
    };
    let other = (other > 0).then(|| format!("+{other}"));
    let all = [times(play, "SOUND_Event_Action_Play"), times(stop, "SOUND_Event_Action_Stop"), other];
    all.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Why an event has no sounds here, short and in full.
fn missing(words: &Localization, event: &Event) -> Option<(String, String)> {
    let is_fmod = matches!(event.kind, EventKind::Fmod { .. });
    if matches!(event.kind, EventKind::Fmod { is_unread: true, .. }) {
        return Some(("?".to_owned(), words.get("SOUND_Events_Layers_Unread_TT").to_owned()));
    }
    let key = if is_fmod { "SOUND_Events_External_Fev_TT" } else { "SOUND_Events_External_TT" };
    let full = || words.format(key, &[&event.external]);
    (event.external > 0).then(|| (words.get("SOUND_Events_External").to_owned(), full()))
}

impl EventList {
    fn matches(shown: &Shown, filter: &Filter, event: &Event) -> bool {
        if shown.view.play_only && matches!(event.kind, EventKind::Wwise { play: 0, .. }) {
            return false;
        }
        let alias = event.sound_id.and_then(|id| name_of_sound(shown.aliases, id)).unwrap_or_default();
        filter.is_empty()
            || filter.matches(&Candidate::new(&event.display_name()).alias(alias))
            || event.sound_id.is_some_and(|id| filter.matches(&Candidate::new(&id.to_string())))
            || filter.matches(&Candidate::new(&event.id.to_string()))
    }

    fn row(shown: &Shown, words: &Localization, settings: &Settings, id: u32) -> Option<ListRow> {
        let sounds = shown.sounds;
        let (_, loaded, index) = sounds.find_event(id).ok()?;
        let event = &loaded.events[index];
        let current = playing(sounds);
        let alias = match settings.sound_editor.SoundEditor_Event_List_Display_Aliases {
            true => event.sound_id.and_then(|id| name_of_sound(shown.aliases, id)).unwrap_or_default(),
            false => "",
        };
        let (count, note) = match event.sounds.len() {
            0 => missing(words, event).unwrap_or_default(),
            count => (count.to_string(), String::new()),
        };
        let heard = event.sounds.iter().filter(|sound| loaded.sounds[**sound].can_play()).count();
        let cells = vec![
            index.to_string(),
            flag(current.is_some() && event.sounds.iter().any(|sound| Some(loaded.sound_id(*sound)) == current)),
            event.display_name(),
            match event.name_source {
                NameSource::Guess => "Guess".to_owned(),
                NameSource::Unknown => "Unknown".to_owned(),
                _ => String::new(),
            },
            alias.to_owned(),
            actions(words, event),
            count,
            note,
            heard.to_string(),
            event.sound_id.map(|id| id.to_string()).unwrap_or_default(),
            if matches!(event.kind, EventKind::Wwise { .. }) { event.id.to_string() } else { String::new() },
        ];
        let selected = shown.view.event(sounds) == Some(index);
        Some(ListRow { selected, active: selected, ..ListRow::new(id, cells) })
    }
}

impl ListSource for EventList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let shown = Shown::new(project, args)?;
        let mut docs = shown.docs(project);
        docs.push(shown.sounds.player_doc());
        let loaded = shown.view.bank(shown.sounds).and_then(|bank| bank.loaded);
        let Some(loaded) = loaded else { return Ok(ListContent { rows: Vec::new(), docs }) };
        let filter = shown.view.filter(Searched::Events);
        let events = loaded.events.iter().enumerate().filter(|(_, event)| Self::matches(&shown, &filter, event));
        Ok(ListContent { rows: events.map(|(index, _)| loaded.event_id(index)).collect(), docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let shown = Shown::new(project, args)?;
        let (words, settings) = (text(project), project.shared.get::<Settings>());
        let row = |id: &u32| Self::row(&shown, &words, &settings, *id).unwrap_or_else(|| ListRow::gone(*id));
        Ok(ids.iter().map(row).collect())
    }

    fn text(&self, project: &Project, _: &Json, id: u32) -> Result<String> {
        let found = project.parts.get::<Sounds>()?.find_event(id);
        Ok(found.map(|(_, loaded, index)| loaded.events[index].display_name()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        match one(&selection) {
            Some(event) => SoundViews::select_event(project, view_of(args)?, event),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::time;

    #[test]
    fn times_as_in_csharp() {
        assert_eq!([0.0, -1.0, f64::NAN].map(time), ["-", "-", "-"]);
        assert_eq!([0.04, 1.29, 59.99, 62.5].map(time), ["0:00.0", "0:01.2", "0:59.9", "1:02.5"]);
        assert_eq!([3599.9, 3600.0, 36_061.0].map(time), ["59:59.9", "1:00:00", "10:01:01"]);
    }
}
