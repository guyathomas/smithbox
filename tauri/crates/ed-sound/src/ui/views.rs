//! What each view shows and has selected (`SoundViewHandler.cs`, `SoundEditorView.cs`, and the links of
//! `SoundEditorScreen.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, Event, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::Filter;
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{history, lists, EDITOR};
use crate::backend::{
    load_bank, play_first_sound, play_sound, BankFile, BankKind, BankState, LoadedBank, SoundInfo, Sounds, Source,
    SourceKey,
};

pub(super) fn register(r: &mut Registry) {
    r.edit("sound/view/open", |project, (): ()| SoundViews::open(project));
    r.edit("sound/view/close", |project, args: OfView| SoundViews::close(project, args.view));
    r.edit("sound/view/activate", |project, args: OfView| SoundViews::activate(project, args.view));
    r.edit("sound/view/search", |project, args: SearchInView| {
        SoundViews::change(project, args.view, ViewChange::Filter, |view| {
            view.searches.insert(args.list, args.search);
        })
    });
    r.edit("sound/view/tab", |project, args: ShowTab| {
        SoundViews::change(project, args.view, ViewChange::Selection, |view| view.tab = args.tab)
    });
    r.edit("sound/view/play-only", |project, args: PlayOnly| {
        SoundViews::change(project, args.view, ViewChange::Filter, |view| view.play_only = args.on)
    });
    r.edit("sound/view/fold", fold);
    r.edit("sound/view/go", |project, args: GoTo| go(project, args));
    r.task("sound/view/read", |cx, args: OfView| read(&cx, args.view));
    r.task("sound/view/info", |cx, args: OfView| read_info(&cx, args.view));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfSoundView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchInSoundView")]
pub struct SearchInView {
    pub view: u32,
    pub list: Searched,
    pub search: Search,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ShowSoundTab")]
pub struct ShowTab {
    pub view: u32,
    pub tab: SoundTab,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "PlaySoundEventsOnly")]
pub struct PlayOnly {
    pub view: u32,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FoldSoundBanks")]
pub struct Fold {
    pub view: u32,
    /// The row of a group in `sound/banks`. All of them without one.
    pub row: Option<u32>,
    pub open: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GoToSound")]
pub struct GoTo {
    pub view: u32,
    /// A sound or an event of the bank that the view shows.
    pub id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[ts(rename = "SearchedSounds")]
pub enum Searched {
    Banks,
    Sounds,
    Events,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "SoundSearch")]
pub struct Search {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum SoundTab {
    #[default]
    Sounds,
    Events,
}

/// What a link asked the search to find.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FindSounds {
    pub text: String,
    /// Each has another, so that the same text can be asked for again.
    pub number: u32,
}

/// The views of the editor. There is always one. A closed one leaves its place empty for the next, so that the numbers of the
/// others stay.
#[derive(Debug)]
pub struct SoundViews {
    views: Vec<Option<SoundView>>,
    active: u32,
    find: Option<FindSounds>,
    /// What the decoder said about sounds, or why it said nothing.
    infos: HashMap<(SourceKey, u32), Result<Arc<SoundInfo>, String>>,
}

impl Part for SoundViews {}

impl Default for SoundViews {
    fn default() -> Self {
        Self { views: vec![Some(SoundView::default())], active: 0, find: None, infos: HashMap::new() }
    }
}

#[derive(Debug, Clone)]
pub struct SoundView {
    /// The ids of a bank, a sound and an event. What is gone meanwhile doesn't count.
    bank: Option<u32>,
    sound: Option<u32>,
    event: Option<u32>,
    tab: SoundTab,
    searches: HashMap<Searched, Search>,
    /// Lists only the events that play something.
    pub(super) play_only: bool,
    /// The groups of banks that are closed.
    pub(super) folded: HashSet<String>,
    /// What to select once the bank is read.
    wanted: Option<Wanted>,
}

impl Default for SoundView {
    fn default() -> Self {
        Self {
            bank: None,
            sound: None,
            event: None,
            tab: SoundTab::default(),
            searches: HashMap::new(),
            play_only: true,
            folded: HashSet::new(),
            wanted: None,
        }
    }
}

#[derive(Debug, Clone)]
enum Wanted {
    /// The ID of an event, that of a sound, or the place of a sound in its bank.
    Number(u32),
    Event {
        name: String,
        play: bool,
    },
}

/// The bank that a view shows.
#[derive(Clone, Copy)]
pub(super) struct ShownBank<'a> {
    pub index: usize,
    pub file: &'a BankFile,
    pub loaded: Option<&'a Arc<LoadedBank>>,
}

impl ShownBank<'_> {
    /// Whether there is a list of events beside that of the sounds.
    pub fn has_events(&self) -> bool {
        self.file.kind == BankKind::Wwise || self.loaded.is_some_and(|loaded| !loaded.events.is_empty())
    }
}

impl SoundView {
    pub fn search(&self, what: Searched) -> Search {
        self.searches.get(&what).cloned().unwrap_or_default()
    }

    pub(super) fn filter(&self, what: Searched) -> Filter {
        self.searches.get(&what).map(|search| Filter::parse(&search.text, search.exact)).unwrap_or_default()
    }

    pub(super) fn bank<'a>(&self, sounds: &'a Sounds) -> Option<ShownBank<'a>> {
        let index = sounds.find_bank(self.bank?).ok()?;
        Some(ShownBank { index, file: &sounds.files().banks[index], loaded: sounds.loaded(index) })
    }

    /// The selected sound by its place in the bank.
    pub fn sound(&self, sounds: &Sounds) -> Option<usize> {
        sounds.find_sound(self.sound?).ok().map(|(.., index)| index)
    }

    pub fn event(&self, sounds: &Sounds) -> Option<usize> {
        sounds.find_event(self.event?).ok().map(|(.., index)| index)
    }

    /// The list that is shown. A bank without events has no choice.
    pub fn tab(&self, sounds: &Sounds) -> SoundTab {
        match self.bank(sounds) {
            Some(bank) if bank.has_events() => self.tab,
            _ => SoundTab::Sounds,
        }
    }

    /// The sound that Play plays: the selected one, or the first of the selected event that can be heard.
    pub(super) fn to_play(&self, sounds: &Sounds) -> Option<usize> {
        let loaded = self.bank(sounds)?.loaded?;
        match self.tab(sounds) {
            SoundTab::Sounds => self.sound(sounds).filter(|sound| loaded.sounds[*sound].can_play()),
            SoundTab::Events => sounds.first_sound(loaded, self.event(sounds)?),
        }
    }
}

impl SoundViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&SoundView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub fn open_views(&self) -> impl Iterator<Item = (u32, &SoundView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    pub(super) fn find(&self) -> Option<&FindSounds> {
        self.find.as_ref()
    }

    pub(super) fn info(&self, source: &Source) -> Option<&Result<Arc<SoundInfo>, String>> {
        self.infos.get(&(source.key, source.number))
    }

    /// The new view is the active one.
    fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(SoundView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. Its steps go with it.
    fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused(text(project).get("SOUND_View_Last").to_owned()));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.forget(history(view))?;
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    fn change(project: &mut Project, view: u32, what: ViewChange, change: impl FnOnce(&mut SoundView)) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        change(views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?);
        emit(project, view, what);
        Ok(())
    }

    /// Shows a bank. `sound/view/read` reads it if that wasn't done yet.
    pub(super) fn select_bank(project: &mut Project, view: u32, bank: u32) -> Result<()> {
        project.parts.get::<Sounds>()?.find_bank(bank)?;
        if project.parts.get::<Self>()?.get(view)?.bank == Some(bank) {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            (view.bank, view.sound, view.event, view.wanted) = (Some(bank), None, None, None);
        })
    }

    pub(super) fn select_sound(project: &mut Project, view: u32, sound: u32) -> Result<()> {
        project.parts.get::<Sounds>()?.find_sound(sound)?;
        Self::change(project, view, ViewChange::Selection, |view| view.sound = Some(sound))?;
        play_selected(project, || sound, play_sound);
        Ok(())
    }

    pub(super) fn select_event(project: &mut Project, view: u32, event: u32) -> Result<()> {
        let sounds = project.parts.get::<Sounds>()?;
        let (_, loaded, index) = sounds.find_event(event)?;
        let can_play = sounds.first_sound(loaded, index).is_some();
        Self::change(project, view, ViewChange::Selection, |view| view.event = Some(event))?;
        if can_play {
            play_selected(project, || event, play_first_sound);
        }
        Ok(())
    }

    /// Follows `select/<bank>[/<number>]`, `event/<bank>/<name>[/play]` and `find/<text>`, in the active view. A bank is its name,
    /// or its path with `|` for `/`. The page reads it, because that takes time.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let view = project.parts.get::<Self>()?.active();
        let (name, wanted) = match command {
            ["find", words @ ..] => {
                let views = project.parts.get_mut::<Self>()?;
                let number = views.find.as_ref().map_or(1, |find| find.number.wrapping_add(1));
                views.find = Some(FindSounds { text: words.join("/"), number });
                emit(project, view, ViewChange::Filter);
                return Ok(());
            }
            ["select", bank] | ["event", bank] => (bank, None),
            ["select", bank, number, ..] => (bank, number.trim().parse().ok().map(Wanted::Number)),
            ["event", bank, name, rest @ ..] => {
                (bank, Some(Wanted::Event { name: (*name).to_owned(), play: rest.first() == Some(&"play") }))
            }
            _ => return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/")))),
        };
        let path = name.replace('|', "/");
        let banks = &project.parts.get::<Sounds>()?.files().banks;
        let by_path = banks.iter().find(|bank| bank.path.as_str().eq_ignore_ascii_case(&path));
        let bank = by_path.or_else(|| banks.iter().find(|bank| bank.name.eq_ignore_ascii_case(&path)));
        let bank = bank.map(|bank| bank.id);
        let bank = bank.ok_or_else(|| AppError::not_found(text(project).format("SOUND_Bank_Not_Found", &[&path])))?;
        Self::select_bank(project, view, bank)?;
        Self::change(project, view, ViewChange::Active, |view| view.wanted = wanted)?;
        Self::find_wanted(project, view)
    }

    /// Selects what a link asked for if the bank is read.
    fn find_wanted(project: &mut Project, view: u32) -> Result<()> {
        let sounds = project.parts.get::<Sounds>()?;
        let shown = project.parts.get::<Self>()?.get(view)?;
        let (Some(wanted), Some(bank)) = (shown.wanted.clone(), shown.bank(sounds)) else { return Ok(()) };
        let Some(loaded) = bank.loaded else { return Ok(()) };
        let mut play = false;
        let found = match &wanted {
            Wanted::Number(number) => {
                let event = loaded.events.iter().position(|event| event.id == *number);
                let by_media = || loaded.sounds.iter().position(|sound| sound.media == *number);
                let by_place = || Some(*number as usize).filter(|index| *index < loaded.sounds.len());
                let sound = || by_media().or_else(by_place).map(|index| loaded.sound_id(index));
                event.map(|index| loaded.event_id(index)).or_else(sound)
            }
            Wanted::Event { name, play: is_played } => {
                let Some(event) = loaded.find_event(name) else {
                    let error = text(project).format("SOUND_Log_Event_Not_Found", &[name, &bank.file.name]);
                    Self::change(project, view, ViewChange::Active, |view| view.wanted = None)?;
                    return Err(AppError::not_found(error));
                };
                play = *is_played;
                Some(loaded.event_id(event))
            }
        };
        Self::change(project, view, ViewChange::Active, |view| view.wanted = None)?;
        let Some(id) = found else { return Ok(()) };
        go(project, GoTo { view, id })?;
        if play {
            play_first_sound(project, id)?;
        }
        Ok(())
    }
}

/// With the setting for it, a sound plays as soon as it is selected. The selection stays when that isn't possible.
fn play_selected<R>(project: &mut Project, id: impl FnOnce() -> u32, play: fn(&mut Project, u32) -> Result<R>) {
    if !project.shared.get::<Settings>().sound_editor.SoundEditor_Play_On_Select {
        return;
    }
    if let Err(error) = play(project, id()) {
        tracing::error!("{error}");
    }
}

/// Selects a sound or an event in its own list.
fn go(project: &mut Project, GoTo { view, id }: GoTo) -> Result<()> {
    let is_event = project.parts.get::<Sounds>()?.find_event(id).is_ok();
    let tab = if is_event { SoundTab::Events } else { SoundTab::Sounds };
    SoundViews::change(project, view, ViewChange::Selection, |view| view.tab = tab)?;
    match is_event {
        true => SoundViews::select_event(project, view, id),
        false => SoundViews::select_sound(project, view, id),
    }
}

fn fold(project: &mut Project, args: Fold) -> Result<()> {
    let banks = &project.parts.get::<Sounds>()?.files().banks;
    let groups: Vec<_> = match args.row {
        Some(row) => lists::group_of_row(banks, row).into_iter().map(str::to_owned).collect(),
        None => lists::groups(banks).map(str::to_owned).collect(),
    };
    SoundViews::change(project, args.view, ViewChange::Filter, |view| match args.open {
        true => view.folded.retain(|group| !groups.contains(group)),
        false => view.folded.extend(groups),
    })
}

/// Reads the bank that a view shows, also one that failed before, and follows a link that waited for it.
fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let bank = |project: &Project| Ok(project.parts.get::<SoundViews>()?.get(view)?.bank);
    let Some(shown) = cx.read(bank)? else { return Ok(()) };
    load_bank(cx, shown)?;
    cx.edit(|project| {
        // Another one can be shown meanwhile, which has a call of its own
        if bank(project)? != Some(shown) {
            return Ok(());
        }
        emit(project, view, ViewChange::Active);
        SoundViews::find_wanted(project, view)
    })
}

/// Asks the decoder about the sound that Play plays, once. What it says is in the lists and in `sound/properties`.
fn read_info(cx: &TaskContext, view: u32) -> Result<()> {
    let asked = cx.read(|project| {
        let (sounds, views) = (project.parts.get::<Sounds>()?, project.parts.get::<SoundViews>()?);
        let shown = views.get(view)?;
        let Some((sound, bank)) = shown.to_play(sounds).zip(shown.bank(sounds)) else { return Ok(None) };
        let source = bank.loaded.and_then(|loaded| sounds.source(bank.index, loaded, sound));
        let source = source.filter(|source| views.info(source).is_none());
        Ok(source.map(|source| (sounds.player().decoder().clone(), source)))
    })?;
    let Some((decoder, source)) = asked else { return Ok(()) };
    decoder.check()?;
    let info = decoder.info(&source).map(Arc::new).map_err(|error| error.message);
    cx.check()?;
    cx.edit(|project| {
        let views = project.parts.get_mut::<SoundViews>()?;
        views.infos.insert((source.key, source.number), info);
        let open: Vec<_> = views.open_views().map(|(number, _)| number).collect();
        open.into_iter().for_each(|view| emit(project, view, ViewChange::Selection));
        Ok(())
    })
}

/// Whether the bank of a view is being read or was read, or why it couldn't be.
pub(super) fn state<'a>(sounds: &'a Sounds, bank: &ShownBank) -> &'a BankState {
    sounds.state(bank.index)
}

pub(super) fn text(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}
