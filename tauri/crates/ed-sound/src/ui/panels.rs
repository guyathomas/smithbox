//! What the page shows beside the rows of its lists.

use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use ts_rs::TS;

use super::lists::listed_sounds;
use super::views::{state, FindSounds, OfView, Search, Searched, SoundTab, SoundViews};
use crate::backend::{name_of_bank, BankKind, BankState, Sounds};

pub(super) fn register(r: &mut Registry) {
    r.query("sound/views", |project, (): ()| {
        let views = project.parts.get::<SoundViews>()?;
        Ok(OpenSoundViews { views: views.open_views().map(|(view, _)| view).collect(), active: views.active() })
    });
    r.query("sound/view", panel);
    // Those that the search in the list of sounds leaves, for an export
    r.query("sound/view/listed", |project, args: OfView| {
        let sounds = project.parts.get::<Sounds>()?;
        let view = project.parts.get::<SoundViews>()?.get(args.view)?;
        listed_sounds(project, sounds, view)
    });
    r.query("sound/files/status-version", |project, (): ()| {
        Ok(project.parts.get::<ProjectModel>()?.files.status_version())
    });
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct OpenSoundViews {
    pub views: Vec<u32>,
    pub active: u32,
}

/// What a view shows. It changes with every `view-changed` of the view, with its `docs` and with the settings.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundPanel {
    pub bank: Option<SoundBankInfo>,
    /// The id of the selected sound.
    pub sound: Option<u32>,
    pub event: Option<u32>,
    pub event_name: Option<String>,
    /// How many of the selected event's sounds can be heard.
    pub event_sounds: usize,
    pub tab: SoundTab,
    /// What Play plays: the selected sound, or the first one of the selected event.
    pub to_play: Option<u32>,
    pub play_only: bool,
    pub searches: SoundSearches,
    /// Whether a group of banks is closed.
    pub is_folded: bool,
    pub bank_count: usize,
    pub is_wwise: bool,
    pub find: Option<FindSounds>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundBankInfo {
    /// Its row in the list of banks.
    pub id: u32,
    pub name: String,
    /// What it is for: a character, an asset or a map.
    pub alias: Option<String>,
    pub path: String,
    /// Whether it is a bank of Wwise, whose sounds are wem files.
    pub is_wwise: bool,
    pub state: BankStateName,
    pub error: Option<AppError>,
    /// Whether there is a list of events.
    pub has_events: bool,
    pub sound_count: usize,
    pub event_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum BankStateName {
    /// `sound/view/read` reads it.
    NotRead,
    Reading,
    Read,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SoundSearches {
    pub banks: Search,
    pub sounds: Search,
    pub events: Search,
}

fn panel(project: &Project, args: OfView) -> Result<SoundPanel> {
    let (sounds, views) = (project.parts.get::<Sounds>()?, project.parts.get::<SoundViews>()?);
    let view = views.get(args.view)?;
    let shown = view.bank(sounds);
    let loaded = shown.and_then(|bank| bank.loaded);
    let bank = shown.map(|bank| {
        let (state, error) = match state(sounds, &bank) {
            BankState::NotLoaded => (BankStateName::NotRead, None),
            BankState::Loading => (BankStateName::Reading, None),
            BankState::Loaded(_) => (BankStateName::Read, None),
            BankState::Failed(error) => (BankStateName::Failed, Some(error.clone())),
        };
        let aliases = project.parts.get::<ProjectModel>().map(|model| &model.aliases);
        SoundBankInfo {
            id: bank.file.id,
            name: bank.file.name.clone(),
            alias: aliases.ok().and_then(|aliases| name_of_bank(aliases, &bank.file.name)).map(str::to_owned),
            path: bank.file.path.as_str().to_owned(),
            is_wwise: bank.file.kind == BankKind::Wwise,
            state,
            error,
            has_events: bank.has_events(),
            sound_count: loaded.map_or(0, |loaded| loaded.sounds.len()),
            event_count: loaded.map_or(0, |loaded| loaded.events.len()),
        }
    });
    let id = |index: Option<usize>| index.zip(loaded).map(|(index, loaded)| loaded.sound_id(index));
    let event = view.event(sounds).zip(loaded);
    let heard = |sound: &&usize| loaded.is_some_and(|loaded| loaded.sounds[**sound].can_play());
    Ok(SoundPanel {
        bank,
        sound: id(view.sound(sounds)),
        event: event.map(|(index, loaded)| loaded.event_id(index)),
        event_name: event.map(|(index, loaded)| loaded.events[index].display_name()),
        event_sounds: event.map_or(0, |(index, loaded)| loaded.events[index].sounds.iter().filter(heard).count()),
        tab: view.tab(sounds),
        to_play: id(view.to_play(sounds)),
        play_only: view.play_only,
        searches: SoundSearches {
            banks: view.search(Searched::Banks),
            sounds: view.search(Searched::Sounds),
            events: view.search(Searched::Events),
        },
        is_folded: !view.folded.is_empty(),
        bank_count: sounds.files().banks.len(),
        is_wwise: sounds.files().is_wwise(),
        find: views.find().cloned(),
        docs: vec![sounds.list_doc(), sounds.edits_doc()],
        version: project.version(),
    })
}
