use std::collections::{HashSet, VecDeque};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::{AppError, Event, HistoryId, Part, Project, Result};
use sb_edit::Edit;

use super::finds::{Finder, TimeActFinds};
use super::navigate::Waiting;
use super::place::Common;
use super::tracks::Tracks;
use super::{history, info};
use crate::tae_data::{release_source, TimeActBanks, TimeActEntry, EDITOR};

/// The views of the Time Act Editor. There is always one. A closed one leaves its place empty for the next, so that the
/// numbers of the others stay (`TimeActEditorViewHandler.cs`).
///
/// A source is only ever open in one view. Whoever selects it elsewhere gets to that view.
#[derive(Debug, Clone)]
pub struct TimeActViews {
    views: Vec<Option<TimeActView>>,
    active: u32,
    /// Source and request of FocusView when a link or list chose a source that was open elsewhere.
    focus: Option<(u32, u32)>,
    /// Links to sources that aren't read yet. They are followed in this order.
    waiting: VecDeque<Waiting>,
}

impl Part for TimeActViews {}

impl Default for TimeActViews {
    fn default() -> Self {
        Self { views: vec![Some(TimeActView::default())], active: 0, focus: None, waiting: VecDeque::new() }
    }
}

/// What one view has selected (`TimeActSelection.cs`).
#[derive(Debug, Clone, Default)]
pub struct TimeActView {
    pub(crate) combos: crate::viewport::combo::Plans,
    /// Only the latest link may move the selection when its source finishes loading.
    pub(super) pending_link: Option<u32>,
    source: Option<u32>,
    entry: Option<u32>,
    animation: Option<u32>,
    /// In the order they were selected. The first is the one whose values are shown.
    events: Vec<u32>,
    event_filter: String,
    tracks: Tracks,
    property_filter: PropertyFilter,
    changed: Changed,
}

/// What is typed above the properties.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PropertyFilter {
    pub text: String,
    pub exact: bool,
}

/// What the page wasn't told yet.
#[derive(Debug, Clone, Copy, Default)]
struct Changed {
    active: bool,
    selection: bool,
    filter: bool,
}

impl TimeActView {
    /// It may not be read yet.
    pub fn source(&self) -> Option<u32> {
        self.source
    }

    pub fn entry(&self) -> Option<u32> {
        self.entry
    }

    pub fn animation(&self) -> Option<u32> {
        self.animation
    }

    /// The selected events, in the order they were selected. The first is the one whose values are shown.
    pub fn events(&self) -> &[u32] {
        &self.events
    }

    pub fn event_filter(&self) -> &str {
        &self.event_filter
    }

    /// The types of events that the graph shows.
    pub fn tracks(&self) -> &Tracks {
        &self.tracks
    }

    pub fn property_filter(&self) -> &PropertyFilter {
        &self.property_filter
    }

    fn set_source(&mut self, source: Option<u32>) {
        let old = std::mem::take(self);
        *self = Self {
            source,
            event_filter: old.event_filter,
            tracks: old.tracks,
            property_filter: old.property_filter,
            ..Self::default()
        };
        self.changed = Changed { active: true, selection: true, filter: false };
    }

    fn set_entry(&mut self, entry: Option<u32>, animation: Option<u32>) {
        self.entry = entry;
        self.set_animation(animation);
    }

    fn set_animation(&mut self, animation: Option<u32>) {
        self.animation = animation;
        self.set_events(Vec::new());
    }

    fn set_events(&mut self, events: Vec<u32>) {
        // Selecting an entry or animation comes through here too.
        self.pending_link = None;
        self.events = events;
        self.changed.selection = true;
    }

    fn keep_events(&mut self, keep: impl Fn(u32) -> bool) {
        let count = self.events.len();
        self.events.retain(|event| keep(*event));
        self.changed.selection |= self.events.len() != count;
    }
}

/// The first animation, which is selected with its time act.
fn first_animation(entry: &TimeActEntry) -> Option<u32> {
    Some(entry.time_act.as_ref()?.animations.first()?.uid)
}

impl TimeActViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&TimeActView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &TimeActView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    pub(crate) fn focus_request(&self, view: u32) -> Option<u32> {
        let (source, request) = self.focus?;
        (self.active == view && self.get(view).ok()?.source == Some(source)).then_some(request)
    }

    /// The view that a source is open in.
    pub fn view_of(&self, source: u32) -> Option<u32> {
        self.open_views().find(|(_, view)| view.source == Some(source)).map(|(number, _)| number)
    }

    pub(crate) fn view_mut(project: &mut Project, view: u32) -> Result<&mut TimeActView> {
        let views = &mut project.parts.get_mut::<Self>()?.views;
        views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)
    }

    /// Changes a view and tells the page.
    fn update<R>(project: &mut Project, view: u32, change: impl FnOnce(&mut TimeActView) -> R) -> Result<R> {
        let shown = Self::view_mut(project, view)?;
        let result = change(shown);
        // Hidden events can't be acted on unseen
        if shown.tracks.is_filtering() && !shown.events.is_empty() {
            let shown = shown.clone();
            let banks = project.parts.get::<TimeActBanks>()?;
            let type_of = |event| banks.find_event(event).ok().map(|found| found.3.data.event_type);
            let is_shown = |event| type_of(event).is_none_or(|event_type| shown.tracks.is_shown(event_type));
            let hidden: Vec<_> = shown.events.iter().copied().filter(|event| !is_shown(*event)).collect();
            Self::view_mut(project, view)?.keep_events(|event| !hidden.contains(&event));
        }
        let id = project.id;
        let events = Self::view_mut(project, view)?.tell(id, view);
        events.into_iter().for_each(|event| project.emit(event));
        Ok(result)
    }

    /// Changes every view, with a look at the time acts.
    fn update_all(project: &mut Project, change: impl Fn(&TimeActBanks, &mut TimeActView)) -> Result<()> {
        let mut views = project.parts.get::<Self>()?.clone();
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut events = Vec::new();
        for (number, view) in (0..).zip(&mut views.views) {
            let Some(view) = view else { continue };
            change(banks, view);
            events.extend(view.tell(project.id, number));
        }
        project.parts.insert(views);
        events.into_iter().for_each(|event| project.emit(event));
        Ok(())
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        Self::add_view(project, true)
    }

    /// A link may have selected a target before the shell restores the remaining tabs.
    pub(crate) fn restore(project: &mut Project) -> Result<u32> {
        Self::add_view(project, false)
    }

    fn add_view(project: &mut Project, activate: bool) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(TimeActView::default());
        if activate {
            views.active = free as u32;
            views.focus = None;
        }
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// Lets go of its source, so that it can be opened in another view, and of its history. The last one can't be closed.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        // A live value of it is taken back while the view is still there
        project.forget(history(view))?;
        crate::merge::forget(project, view);
        show(project, view, None)?;
        let views = project.parts.get_mut::<Self>()?;
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
            views.focus = None;
        }
        // Another one follows its links then
        let active = views.active;
        let left = views.waiting.iter_mut().filter(|link| link.view == view);
        let has_links = left.map(|link| link.view = active).count() > 0;
        emit(project, view, ViewChange::Closed);
        if has_links {
            emit(project, active, ViewChange::Selection);
        }
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.active != view {
            views.active = view;
            views.focus = None;
            emit(project, view, ViewChange::Active);
        }
        Ok(())
    }

    /// Selects a source, which isn't read by this. Gives the view it is open in now: it can be open in another one, which
    /// becomes the active one then. Lets go of the source that was shown before.
    pub fn select_source(project: &mut Project, view: u32, source: u32) -> Result<u32> {
        let name = project.parts.get::<TimeActBanks>()?.source(source)?.name.clone();
        let views = project.parts.get::<Self>()?;
        if views.get(view)?.source == Some(source) {
            Self::view_mut(project, view)?.pending_link = None;
            return Ok(view);
        }
        if let Some(other) = views.view_of(source) {
            let request = project.new_id();
            Self::view_mut(project, other)?.pending_link = None;
            let views = project.parts.get_mut::<Self>()?;
            views.active = other;
            views.focus = Some((source, request));
            emit(project, other, ViewChange::Active);
            info(project, "TAE_SourceWindow_Open_In_Other_View", &[&name, &other]);
            return Ok(other);
        }
        project.parts.get_mut::<Self>()?.focus = None;
        show(project, view, Some(source))?;
        Ok(view)
    }

    /// Selects a time act of the view's source, with its first animation, or none.
    pub fn select_time_act(project: &mut Project, view: u32, entry: Option<u32>) -> Result<()> {
        let source = project.parts.get::<Self>()?.get(view)?.source;
        let animation = match entry {
            Some(entry) => {
                let (of, entry) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
                check(Some(of.uid) == source)?;
                first_animation(entry)
            }
            None => None,
        };
        Self::update(project, view, |view| view.set_entry(entry, animation))
    }

    /// Selects an animation of the view's source, with its time act, or none.
    pub fn select_animation(project: &mut Project, view: u32, animation: Option<u32>) -> Result<()> {
        let source = project.parts.get::<Self>()?.get(view)?.source;
        let Some(animation) = animation else { return Self::update(project, view, |view| view.set_animation(None)) };
        let (of, entry, _) = project.parts.get::<TimeActBanks>()?.find_animation(animation)?;
        check(Some(of.uid) == source)?;
        let entry = entry.uid;
        Self::update(project, view, |view| view.set_entry(Some(entry), Some(animation)))
    }

    /// Selects events of the animation that the view shows.
    pub fn select_events(project: &mut Project, view: u32, events: &[u32], mode: SelectMode) -> Result<()> {
        let animation = project.parts.get::<Self>()?.get(view)?.animation;
        let banks = project.parts.get::<TimeActBanks>()?;
        for event in events {
            check(Some(banks.find_event(*event)?.2.uid) == animation)?;
        }
        Self::update(project, view, |view| {
            let mut selected = match mode {
                SelectMode::Replace => Vec::new(),
                _ => view.events.clone(),
            };
            for event in events {
                match selected.iter().position(|other| other == event) {
                    Some(at) if mode == SelectMode::Toggle => drop(selected.remove(at)),
                    Some(_) => {}
                    None => selected.push(*event),
                }
            }
            view.set_events(selected);
        })
    }

    pub fn set_event_filter(project: &mut Project, view: u32, text: &str) -> Result<()> {
        Self::update(project, view, |view| {
            view.changed.filter |= view.event_filter != text;
            text.clone_into(&mut view.event_filter);
        })
    }

    /// Changes which types of events the graph of a view shows. Hidden ones leave the selection.
    pub fn change_tracks(project: &mut Project, view: u32, change: impl FnOnce(&mut Tracks)) -> Result<()> {
        Self::update(project, view, |view| {
            change(&mut view.tracks);
            view.changed.filter = true;
        })
    }

    pub fn filter_properties(project: &mut Project, view: u32, filter: PropertyFilter) -> Result<()> {
        Self::update(project, view, |view| {
            view.changed.filter |= view.property_filter != filter;
            view.property_filter = filter;
        })
    }

    /// Follows a link when its source is read, and after those that wait already.
    pub(super) fn wait(project: &mut Project, link: Waiting) -> Result<()> {
        let view = link.view;
        project.parts.get_mut::<Self>()?.waiting.push_back(link);
        Self::update(project, view, |view| view.changed.selection = true)
    }

    pub(super) fn waiting(&self) -> &VecDeque<Waiting> {
        &self.waiting
    }

    /// Takes the next link, if it is to this source.
    pub(super) fn next_waiting(project: &mut Project, source: u32) -> Result<Option<Waiting>> {
        let waiting = &mut project.parts.get_mut::<Self>()?.waiting;
        let Some(link) = waiting.pop_front_if(|link| link.source == source) else { return Ok(None) };
        Self::update(project, link.view, |view| view.changed.selection = true)?;
        Ok(Some(link))
    }

    /// The source of the view is read.
    pub(super) fn is_read(project: &mut Project, view: u32) -> Result<()> {
        Self::update(project, view, |view| view.changed.selection = true)
    }

    /// Drops what isn't there any more from every selection. Every action that takes something out calls it.
    pub(crate) fn prune(project: &mut Project) -> Result<()> {
        Self::update_all(project, |banks, view| {
            let is_shown = |uid| banks.find_entry(uid).ok().map(|(source, _)| source.uid) == view.source;
            let Some(uid) = view.entry.filter(|uid| is_shown(*uid)) else {
                if view.entry.is_some() || !view.events.is_empty() {
                    view.set_entry(None, None);
                }
                return;
            };
            let animation = view.animation.and_then(|animation| banks.find_animation(animation).ok());
            let Some((_, _, animation)) = animation.filter(|(_, entry, _)| entry.uid == uid) else {
                if view.animation.is_some() || !view.events.is_empty() {
                    view.set_animation(None);
                }
                return;
            };
            if !view.events.is_empty() {
                let there: HashSet<_> = animation.events.iter().map(|event| event.uid).collect();
                view.keep_events(|event| there.contains(&event));
            }
        })
    }

    /// Animations of a time act went, from these places, in order. A view that had one selected selects the one that took its
    /// place, or the last, so that one after another can be deleted.
    pub(super) fn animations_went(project: &mut Project, entry: u32, removed: &[(usize, u32)]) -> Result<()> {
        Self::update_all(project, |banks, view| {
            let selected = |animation| removed.iter().position(|(_, removed)| *removed == animation);
            let Some(before) = view.animation.filter(|_| view.entry == Some(entry)).and_then(selected) else { return };
            // Those removed before it moved it up
            let at = removed[before].0 - before;
            let time_act = banks.find_entry(entry).ok().and_then(|(_, entry)| entry.time_act.as_ref());
            let next = time_act.and_then(|time_act| {
                time_act.animations.get(at).or_else(|| time_act.animations.last()).map(|animation| animation.uid)
            });
            view.set_animation(next);
        })
    }

    /// One time act took the place of another.
    pub(super) fn time_act_replaced(project: &mut Project, old: u32, new: u32) -> Result<()> {
        Self::update_all(project, |banks, view| {
            if view.entry == Some(old) {
                let animation = banks.find_entry(new).ok().and_then(|(_, entry)| first_animation(entry));
                view.set_entry(Some(new), animation);
            }
        })
    }

    /// The animations of a time act were read again. The one with the same ID as the selected one is selected.
    pub(super) fn animations_read_again(
        project: &mut Project,
        entry: u32,
        id_of: impl Fn(u32) -> Option<i64>,
    ) -> Result<()> {
        Self::update_all(project, |banks, view| {
            let Some(selected) = view.animation.filter(|_| view.entry == Some(entry)) else { return };
            let time_act = banks.find_entry(entry).ok().and_then(|(_, entry)| entry.time_act.as_ref());
            let id = id_of(selected);
            let same = time_act.and_then(|time_act| {
                time_act
                    .animations
                    .iter()
                    .find(|animation| Some(animation.data.id) == id)
                    .map(|animation| animation.uid)
            });
            view.set_animation(same);
        })
    }

    /// Selects exactly these events if the view still shows their animation. For what isn't gone to.
    pub(super) fn restore_events(project: &mut Project, view: u32, events: Vec<u32>) -> Result<()> {
        // The view can have been closed since
        let _ = Self::update(project, view, |view| view.set_events(events));
        Self::prune(project)
    }

    /// A queued edit still needs a read when its view is closed or its reveal is superseded.
    pub(crate) fn read_request(&self, view: u32) -> Option<u32> {
        self.waiting.iter().rev().find(|link| link.view == view)?.pending
    }

    /// Whether `tae/view/read` has something to do for the view.
    pub(crate) fn is_waiting(&self, view: u32, banks: &TimeActBanks) -> bool {
        let source = self.get(view).ok().and_then(|view| banks.source(view.source?).ok());
        source.is_some_and(|source| source.open().is_none()) || self.read_request(view).is_some()
    }

    /// Frame rate, graph extent or weapon-dependent links changed after
    /// the playback worker accepted a freshly loaded model and clip.
    pub(crate) fn playback_changed(project: &Project, view: u32) {
        emit(project, view, ViewChange::Selection);
    }

    /// Something that every view shows changed.
    pub(crate) fn tell_all(project: &Project) -> Result<()> {
        let views = project.parts.get::<Self>()?;
        views.open_views().for_each(|(number, _)| emit(project, number, ViewChange::Selection));
        Ok(())
    }

    pub(crate) fn announce(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views() {
            emit(project, number, ViewChange::Active);
        }
    }
}

impl TimeActView {
    fn tell(&mut self, project: sb_contract::ProjectId, view: u32) -> Vec<Event> {
        let changed = std::mem::take(&mut self.changed);
        let all = [
            (changed.active, ViewChange::Active),
            (changed.selection, ViewChange::Selection),
            (changed.filter, ViewChange::Filter),
        ];
        let event = |change| Event::ViewChanged(ViewChanged { project, editor: EDITOR.to_owned(), view, change });
        all.into_iter().filter(|(is_changed, _)| *is_changed).map(|(_, change)| event(change)).collect()
    }
}

/// Lets go of what the view showed, and of what was found in it.
fn show(project: &mut Project, view: u32, source: Option<u32>) -> Result<()> {
    TimeActViews::update(project, view, |view| view.set_source(source))?;
    TimeActFinds::clear(project, view, Finder::Local);
    let old = project.parts.get_mut::<TimeActBanks>()?.show(view, source);
    if let Some(old) = old.filter(|old| Some(*old) != source) {
        release_source(project, old)?;
    }
    Ok(())
}

/// Where objects are, as far as they have it in common.
struct Destination {
    source: u32,
    entry: Option<u32>,
    animation: Option<u32>,
    events: Vec<u32>,
}

/// `None` when there is nothing to go to: nothing of it is left, or it is of several sources or time acts. A source among
/// other objects doesn't count, so that an imported file doesn't lead away from the animation that was added with it.
fn destination(banks: &TimeActBanks, objects: &[u32]) -> Option<Destination> {
    let (sources, others): (Vec<_>, Vec<_>) = objects.iter().partition(|uid| banks.source(**uid).is_ok());
    let place = match Common::of(banks, others.iter().copied()) {
        Some(place) => {
            place.entry?;
            place
        }
        None => Common::of(banks, sources)?,
    };
    let is_event = |uid: &u32| banks.find(*uid).is_some_and(|place| place.event.is_some());
    let events = others.into_iter().filter(|_| place.animation.is_some()).filter(is_event).collect();
    Some(Destination { source: place.source?, entry: place.entry, animation: place.animation, events })
}

/// Whether the view shows these objects already, so that going there changes nothing.
pub(super) fn shows(project: &Project, view: u32, objects: &[u32]) -> bool {
    let (Ok(banks), Ok(views)) = (project.parts.get::<TimeActBanks>(), project.parts.get::<TimeActViews>()) else {
        return false;
    };
    let (Some(to), Ok(view)) = (destination(banks, objects), views.get(view)) else { return false };
    view.source == Some(to.source)
        && (to.entry.is_none() || view.entry == to.entry)
        && (to.animation.is_none() || view.animation == to.animation)
        && to.events.iter().all(|event| view.events.contains(event))
}

/// Goes to what an action changed, as far as it is still there, so that the change is in view (`TimeActHistory.GoTo`). The
/// source can be open in another view, which shows it then. What several objects don't have in common isn't gone to.
pub(crate) fn reveal(project: &mut Project, view: u32, objects: &[u32]) {
    if let Err(error) = try_reveal(project, view, objects) {
        tracing::debug!("What was changed isn't shown: {error}");
    }
}

fn try_reveal(project: &mut Project, view: u32, objects: &[u32]) -> Result<()> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let Some(Destination { source, entry, animation, events }) = destination(banks, objects) else { return Ok(()) };
    let view = TimeActViews::select_source(project, view, source)?;
    let shown = project.parts.get::<TimeActViews>()?.get(view)?;
    let Some(entry) = entry else { return Ok(()) };
    if shown.entry != Some(entry) {
        TimeActViews::select_time_act(project, view, Some(entry))?;
    }
    let Some(animation) = animation else { return Ok(()) };
    let shown = project.parts.get::<TimeActViews>()?.get(view)?;
    if shown.animation != Some(animation) {
        TimeActViews::select_animation(project, view, Some(animation))?;
    }
    let shown = project.parts.get::<TimeActViews>()?.get(view)?;
    let selected: HashSet<_> = shown.events.iter().collect();
    if events.iter().all(|event| selected.contains(event)) {
        return Ok(());
    }
    TimeActViews::update(project, view, |view| view.set_events(events))
}

fn check(is_shown: bool) -> Result<()> {
    is_shown.then_some(()).ok_or_else(|| AppError::invalid("The view doesn't show it"))
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let HistoryId { editor, view } = history(view);
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor: editor.to_owned(), view, change }));
}
