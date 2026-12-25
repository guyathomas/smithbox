//! Going through animations and events, in the background (`TimeActQueryRunner.cs`). What is found stays with the project, so
//! that the page can list it and the mass edit can change it.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::list::SelectMode;
use sb_contract::{AppError, Part, Project, Result, TaskContext};
use sb_project::project_model::names::culture_order;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_scripts::tae::TaeFormat;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::mass_edit::{Applied, MassEditPlan};
use super::query::{Question, Reader, SearchQuery, Subject};
use super::views::TimeActViews;
use super::{event_label, words};
use crate::tae_data::{
    open_source, read_copy, release_source, Animation, Event, Reading, SourceKind, SourceRules, TimeActAssets,
    TimeActBanks, TimeActDef, TimeActEntry, TimeActSource,
};

/// How many results a search keeps. A mass edit keeps all.
pub const MOST_RESULTS: usize = 10_000;

/// How often what was found so far is shown.
const FIND_STEP: Duration = Duration::from_millis(100);

/// A tool of a view that finds things. Each has its own results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Finder {
    /// The search in the source of the view.
    Local,
    /// The search in all sources.
    Global,
    MassEdit,
}

/// Where to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FindScope {
    SelectedEvents,
    CurrentAnimation,
    CurrentTimeAct,
    CurrentSource,
    /// Those that aren't open are read for it, which takes a while.
    AllSources,
}

/// The time act that something was found in.
#[derive(Debug)]
pub struct FoundTimeAct {
    pub source: u32,
    pub source_name: String,
    /// Its id. `None` when the source wasn't open: then the ids of the animations and events aren't those of the project.
    pub entry: Option<u32>,
    pub name: String,
    pub category: i32,
    pub rules: SourceRules,
    pub format: TaeFormat,
    pub big_endian: bool,
    /// The IDs of all its animations.
    pub animation_ids: Vec<i64>,
    /// In front of the labels of its matches: `c0000  a000  `, or as much of it as tells the matches apart.
    prefix: String,
}

/// An animation or event that was found, as it was then.
#[derive(Debug, Clone)]
pub struct FoundMatch {
    pub time_act: Arc<FoundTimeAct>,
    pub animation: Arc<Animation>,
    /// The place of the animation in the time act.
    pub place: usize,
    /// Its place in the animation. `None` for the animation itself.
    pub event: Option<usize>,
    /// What to show for it.
    pub label: String,
}

/// What a tool found.
#[derive(Debug, Clone)]
pub struct Find {
    number: u32,
    finder: Finder,
    pub scope: FindScope,
    pub is_running: bool,
    /// There are more than are kept.
    pub is_truncated: bool,
    pub matches: Vec<Arc<FoundMatch>>,
    /// Those that lists know the matches by, in order. No other match ever has the same.
    ids: Vec<u32>,
    /// Whether events were looked for.
    pub is_about_events: bool,
    /// What the view had selected.
    selection: Selection,
    /// What a mass edit will do to the matches.
    pub(super) plan: Option<Arc<MassEditPlan>>,
    /// The id of the plan's first row.
    pub(super) plan_rows: u32,
    /// The plan that is being made, if one is.
    pub(super) planning: u32,
    /// What was done. After it, the matches aren't what is there any more.
    pub(super) applied: Option<Applied>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Selection {
    source: Option<u32>,
    entry: Option<u32>,
    animation: Option<u32>,
    events: Vec<u32>,
}

impl Selection {
    fn of(project: &Project, view: u32) -> Result<Self> {
        let view = project.parts.get::<TimeActViews>()?.get(view)?;
        let (source, entry, animation) = (view.source(), view.entry(), view.animation());
        Ok(Self { source, entry, animation, events: view.events().to_vec() })
    }

    /// As far as it matters to a scope.
    fn within(self, scope: FindScope) -> Self {
        let nothing = Self::default();
        match scope {
            FindScope::SelectedEvents => self,
            FindScope::CurrentAnimation => Self { events: Vec::new(), ..self },
            FindScope::CurrentTimeAct => Self { animation: None, events: Vec::new(), ..self },
            FindScope::CurrentSource => Self { source: self.source, ..nothing },
            FindScope::AllSources => nothing,
        }
    }
}

/// What the tools of each view found. It stays until the next time, or until the view is closed.
#[derive(Debug, Default)]
pub struct TimeActFinds(HashMap<(u32, Finder), Find>);

impl Part for TimeActFinds {}

impl TimeActFinds {
    pub fn get(project: &Project, view: u32, finder: Finder) -> Option<&Find> {
        project.parts.get::<Self>().ok()?.0.get(&(view, finder))
    }

    pub(super) fn get_mut(project: &mut Project, view: u32, finder: Finder) -> Option<&mut Find> {
        project.parts.get_mut::<Self>().ok()?.0.get_mut(&(view, finder))
    }

    /// Forgets what was found. A search that still runs ends.
    pub fn clear(project: &mut Project, view: u32, finder: Finder) {
        if let Ok(finds) = project.parts.get_mut::<Self>() {
            finds.0.remove(&(view, finder));
        }
    }

    pub(super) fn close(project: &mut Project, view: u32) {
        if let Ok(finds) = project.parts.get_mut::<Self>() {
            finds.0.retain(|(of, _), _| *of != view);
        }
    }
}

impl Find {
    /// Tells it from an earlier or later one.
    pub(super) fn number(&self) -> u32 {
        self.number
    }

    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    /// The match with an id. `None` when it was of an earlier find.
    pub fn with_id(&self, id: u32) -> Option<&Arc<FoundMatch>> {
        self.matches.get(self.ids.binary_search(&id).ok()?)
    }

    /// The match that a row is about, of the matches or of what a mass edit will do to them.
    fn of_row(&self, id: u32) -> Option<&Arc<FoundMatch>> {
        let planned = || {
            let line = self.plan.as_ref()?.rows.get(id.checked_sub(self.plan_rows)? as usize)?;
            self.matches.get(line.found)
        };
        self.with_id(id).or_else(planned)
    }

    /// What a mass edit will do to the matches.
    pub fn plan(&self) -> Option<&Arc<MassEditPlan>> {
        self.plan.as_ref()
    }

    /// Whether the view has something else selected since, so that the matches aren't those of the scope any more. What was
    /// searched for stays while the view shows the same source.
    pub fn is_stale(&self, project: &Project, view: u32) -> bool {
        let Ok(now) = Selection::of(project, view) else { return true };
        match self.finder {
            Finder::Local => now.source != self.selection.source,
            Finder::Global | Finder::MassEdit => now.within(self.scope) != self.selection,
        }
    }
}

/// A source to go through.
struct Item {
    uid: u32,
    name: String,
    path: VfsPath,
    rules: SourceRules,
    def: Option<Arc<TimeActDef>>,
    /// `None` when it isn't open.
    entries: Option<Vec<TimeActEntry>>,
}

impl Item {
    fn new(source: &TimeActSource, entries: Option<Vec<TimeActEntry>>, assets: &TimeActAssets) -> Self {
        let (name, path) = (source.name.clone(), source.path.clone());
        Self { uid: source.uid, def: assets.def(&name).cloned(), name, path, rules: source.rules, entries }
    }
}

fn items_of(project: &Project, view: u32, scope: FindScope) -> Result<Vec<Item>> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let assets = project.parts.get::<TimeActAssets>()?;
    let view = project.parts.get::<TimeActViews>()?.get(view)?;
    let nothing = |key| AppError::refused(words(project, key, &[]));
    if scope == FindScope::AllSources {
        let kinds = [SourceKind::Character, SourceKind::Asset, SourceKind::Behavior];
        let sources = kinds.into_iter().flat_map(|kind| {
            let mut sources: Vec<_> = banks.sources(kind).collect();
            sources.sort_by(|a, b| culture_order(&a.name, &b.name));
            sources
        });
        // One with changes is looked at as it is in the editor
        let item = |source: &TimeActSource| Item::new(source, source.open().map(|_| source.entries().to_vec()), assets);
        return Ok(sources.map(item).collect());
    }
    let source = view.source().and_then(|source| banks.source(source).ok()).filter(|source| source.open().is_some());
    let source = source.ok_or_else(|| nothing("TAE_SearchTool_No_Source"))?;
    let entries = if scope == FindScope::CurrentSource {
        source.entries().to_vec()
    } else {
        let entry = view.entry().and_then(|entry| source.entry(entry));
        vec![entry.ok_or_else(|| nothing("TAE_MassEditTool_Scope_No_TimeAct"))?.clone()]
    };
    match scope {
        FindScope::SelectedEvents if view.events().is_empty() => Err(nothing("TAE_MassEditTool_Scope_No_Events")),
        FindScope::CurrentAnimation if view.animation().is_none() => {
            Err(nothing("TAE_MassEditTool_Scope_No_Animation"))
        }
        _ => Ok(vec![Item::new(source, Some(entries), assets)]),
    }
}

/// How a find is made.
pub(super) struct Order {
    pub view: u32,
    pub finder: Finder,
    pub scope: FindScope,
    /// `None`: all are kept.
    pub most: Option<usize>,
}

/// Looks for what the search tool asks for. The matches are in [`TimeActFinds`] as they are found: the task's progress events
/// say when to look again. When the task is cancelled, those found so far stay.
pub fn search(cx: &TaskContext, view: u32, scope: FindScope, query: &SearchQuery) -> Result<()> {
    let finder = if scope == FindScope::AllSources { Finder::Global } else { Finder::Local };
    // Also when there is nothing to look through
    cx.edit(|project| {
        TimeActFinds::clear(project, view, finder);
        Ok(())
    })?;
    if query.is_empty() {
        return Ok(());
    }
    find(cx, &Order { view, finder, scope, most: Some(MOST_RESULTS) }, &query.search())
}

pub(super) fn find(cx: &TaskContext, order: &Order, question: &dyn Question) -> Result<()> {
    let Order { view, finder, scope, most } = *order;
    let (items, mut run) = cx.edit(|project| {
        let items = items_of(project, view, scope)?;
        let selection = Selection::of(project, view)?.within(scope);
        let is_limited = matches!(scope, FindScope::SelectedEvents | FindScope::CurrentAnimation);
        let events = (scope == FindScope::SelectedEvents).then(|| selection.events.iter().copied().collect());
        let run = Run {
            cx,
            key: (view, finder),
            number: project.new_id(),
            question,
            reader: Reader::new(project)?,
            scope,
            animation: selection.animation.filter(|_| is_limited),
            events,
            most: most.unwrap_or(usize::MAX),
            found: Vec::new(),
            count: 0,
            shown: Instant::now(),
            doing: String::new(),
            is_over: false,
        };
        let find = Find {
            number: run.number,
            finder,
            scope,
            is_running: true,
            is_truncated: false,
            matches: Vec::new(),
            ids: Vec::new(),
            is_about_events: question.is_about_events(),
            selection,
            plan: None,
            plan_rows: 0,
            planning: 0,
            applied: None,
        };
        project.parts.get_or_default::<TimeActFinds>().0.insert(run.key, find);
        let model = project.parts.get::<ProjectModel>()?;
        Ok(((items, model.files.clone(), Reading::of(project)?), run))
    })?;
    let (items, files, reading) = items;
    let result = run.go(items, &files, &reading);
    // Also after it was cancelled: what was found stays
    let shown = cx.uncancellable().edit(|project| {
        run.show(project);
        if let Some(find) = run.current(project) {
            find.is_running = false;
        }
        Ok(())
    });
    result.and(shown)
}

struct Run<'a> {
    cx: &'a TaskContext,
    key: (u32, Finder),
    number: u32,
    question: &'a dyn Question,
    reader: Reader,
    scope: FindScope,
    /// The only one to look at.
    animation: Option<u32>,
    /// The only ones to look at.
    events: Option<HashSet<u32>>,
    most: usize,
    /// What isn't shown yet.
    found: Vec<Arc<FoundMatch>>,
    count: usize,
    shown: Instant,
    /// The source, or the time act of it, that is being looked through.
    doing: String,
    /// As many were found as are kept, or a later find took the place of this one.
    is_over: bool,
}

impl Run<'_> {
    fn go(&mut self, items: Vec<Item>, files: &ProjectFiles, reading: &Reading) -> Result<()> {
        let is_global = self.scope == FindScope::AllSources;
        // One source is counted by its time acts
        let count = items.iter().map(|item| item.entries.as_ref().map_or(0, Vec::len)).sum();
        let (mut done, total) = (0, if is_global { items.len() } else { count });
        for mut item in items {
            self.doing.clone_from(&item.name);
            self.cx.message(self.doing.as_str());
            let is_open = item.entries.is_some();
            let entries = match item.entries.take() {
                Some(entries) => entries,
                None => match read_copy(files, &item.path, item.rules, reading, &|| self.cx.check()) {
                    Ok(entries) => entries,
                    Err(error) => {
                        self.cx.check()?;
                        let message = (reading.text)("TAE_Data_Failed_To_Read_Source", &[item.path.as_str()]);
                        tracing::error!("{message}: {error}");
                        Vec::new()
                    }
                },
            };
            for entry in &entries {
                if !is_global {
                    self.doing = format!("{} {}", item.name, entry.file.name);
                    self.cx.message(self.doing.as_str());
                }
                self.time_act(&item, entry, is_open)?;
                if self.is_over {
                    return Ok(());
                }
                if !is_global {
                    done += 1;
                    self.cx.progress(done, total)?;
                }
            }
            if is_global {
                done += 1;
                self.cx.progress(done, total)?;
            }
        }
        Ok(())
    }

    fn time_act(&mut self, item: &Item, entry: &TimeActEntry, is_open: bool) -> Result<()> {
        let Some(time_act) = &entry.time_act else { return Ok(()) };
        let found = OnceCell::new();
        let scope = self.scope;
        let of = || FoundTimeAct {
            source: item.uid,
            source_name: item.name.clone(),
            entry: is_open.then_some(entry.uid),
            name: entry.file.name.clone(),
            category: entry.file.category,
            rules: item.rules,
            format: time_act.data.format,
            big_endian: entry.big_endian(),
            animation_ids: time_act.animations.iter().map(|animation| animation.data.id).collect(),
            prefix: match scope {
                FindScope::AllSources => format!("{}  {}  ", item.name, entry.file.name),
                FindScope::CurrentSource => format!("{}  ", entry.file.name),
                _ => String::new(),
            },
        };
        for (place, animation) in time_act.animations.iter().enumerate() {
            if self.shown.elapsed() >= FIND_STEP {
                self.cx.edit(|project| {
                    self.show(project);
                    Ok(())
                })?;
                // Its event tells the page to look again
                self.cx.message(self.doing.as_str());
            }
            if self.is_over {
                return Ok(());
            }
            if self.animation.is_some_and(|only| animation.uid != only) {
                continue;
            }
            for (event, label) in self.matches_of(item, entry, animation) {
                let time_act: &Arc<FoundTimeAct> = found.get_or_init(|| of().into());
                let label = format!("{}{label}", time_act.prefix);
                let (time_act, animation) = (time_act.clone(), animation.clone());
                self.add(FoundMatch { time_act, animation, place, event, label });
            }
        }
        Ok(())
    }

    /// The matches in one animation, with their labels: the place of an event, or `None` for the animation itself.
    fn matches_of(
        &self,
        item: &Item,
        entry: &TimeActEntry,
        animation: &Arc<Animation>,
    ) -> Vec<(Option<usize>, String)> {
        let def = item.def.as_deref();
        let name = entry.animation_name(item.rules, animation);
        let subject = Subject { source: &item.name, name: &name, animation, def };
        let Some(fit) = self.question.animation(&self.reader, subject) else { return Vec::new() };
        if !self.question.is_about_events() {
            return vec![(None, fit.map_or_else(|| name.clone(), |fit| format!("{name}  ({fit})")))];
        }
        let itself = self.question.animation_too(&self.reader, animation).map(|fit| (None, format!("{name}  {fit}")));
        let events = animation.events.iter().enumerate().filter_map(|(at, event)| {
            let label = event_label(def, event.data.event_type);
            let is_wanted = self.events.as_ref().is_none_or(|only| only.contains(&event.uid));
            if !is_wanted || !self.question.event_type(event, &label) {
                return None;
            }
            let fit = self.question.event(&|| self.reader.event_fields(def, &event.data, entry.big_endian()))?;
            let fit = fit.map(|fit| format!("  {fit}")).unwrap_or_default();
            Some((Some(at), format!("{name}  {label}{fit}")))
        });
        itself.into_iter().chain(events).collect()
    }

    fn add(&mut self, found: FoundMatch) {
        self.is_over |= self.count >= self.most;
        if !self.is_over {
            self.count += 1;
            self.found.push(Arc::new(found));
        }
    }

    /// `None` when a later find took its place, or it was cleared.
    fn current<'a>(&self, project: &'a mut Project) -> Option<&'a mut Find> {
        let finds = project.parts.get_mut::<TimeActFinds>().ok()?;
        finds.0.get_mut(&self.key).filter(|find| find.number == self.number)
    }

    fn show(&mut self, project: &mut Project) {
        self.shown = Instant::now();
        let is_full = self.is_over;
        let found = std::mem::take(&mut self.found);
        let ids = project.ids(found.len() as u32);
        match self.current(project) {
            Some(find) => {
                find.ids.extend(ids);
                find.matches.extend(found);
                find.is_truncated |= is_full;
            }
            None => self.is_over = true,
        }
    }
}

/// Where a match is now.
#[derive(Clone, Copy)]
pub struct Located<'a> {
    pub source: &'a TimeActSource,
    pub entry: &'a TimeActEntry,
    pub animation: &'a Arc<Animation>,
    pub event: Option<&'a Event>,
}

impl FoundMatch {
    /// Finds it among the time acts that its open source has now. One of a source that wasn't open is looked up by its IDs and
    /// place. `None` when it isn't there any more, or the source isn't open.
    pub fn locate<'a>(&self, banks: &'a TimeActBanks) -> Option<Located<'a>> {
        self.locate_event(self.locate_animation(banks)?)
    }

    /// Its animation, whatever became of its event.
    pub(super) fn locate_animation<'a>(&self, banks: &'a TimeActBanks) -> Option<Located<'a>> {
        let (source, entry) = self.time_act.locate(banks)?;
        let time_act = entry.time_act.as_ref()?;
        let same = self.time_act.entry.and_then(|_| time_act.animation(self.animation.uid));
        let id = self.animation.data.id;
        let has_id = |animation: &&Arc<Animation>| animation.data.id == id;
        let animation = same.or_else(|| {
            // Two animations can have the same ID. Then only the place tells them apart
            let mut others = time_act.animations.iter().filter(has_id);
            let only = others.next().filter(|_| others.next().is_none());
            time_act.animations.get(self.place).filter(has_id).or(only)
        })?;
        Some(Located { source, entry, animation, event: None })
    }

    /// Its event in the animation that was located.
    fn locate_event<'a>(&self, located: Located<'a>) -> Option<Located<'a>> {
        let Some(at) = self.event else { return Some(located) };
        let old = self.animation.events.get(at)?;
        let same = self.time_act.entry.and_then(|_| located.animation.event(old.uid));
        let is_like = |event: &&Event| event.data.event_type == old.data.event_type;
        let event = same.or_else(|| located.animation.events.get(at).filter(is_like))?;
        Some(Located { event: Some(event), ..located })
    }

    fn is_of_same_animation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.animation, &other.animation) && Arc::ptr_eq(&self.time_act, &other.time_act)
    }
}

/// Those of one animation are together, so it is looked up once.
pub(super) fn locate_all<'a, 'm>(
    banks: &'a TimeActBanks,
    matches: impl IntoIterator<Item = &'m FoundMatch>,
) -> Vec<Option<Located<'a>>> {
    let mut last: Option<(&FoundMatch, Option<Located>)> = None;
    let locate = |found: &'m FoundMatch| {
        let animation = match last {
            Some((before, located)) if before.is_of_same_animation(found) => located,
            _ => found.locate_animation(banks),
        };
        last = Some((found, animation));
        found.locate_event(animation?)
    };
    matches.into_iter().map(locate).collect()
}

impl FoundTimeAct {
    /// Finds it in its source, if that is open.
    pub(super) fn locate<'a>(&self, banks: &'a TimeActBanks) -> Option<(&'a TimeActSource, &'a TimeActEntry)> {
        let source = banks.source(self.source).ok()?;
        let same = self.entry.and_then(|uid| source.entry(uid));
        let is_named = |entry: &&TimeActEntry| entry.file.category == self.category && entry.file.name == self.name;
        Some((source, same.or_else(|| source.entries().iter().find(is_named))?))
    }

    /// `a000_003000`
    pub fn animation_name(&self, id: i64) -> String {
        self.rules.animation_name(self.rules.full_id(self.category, id))
    }

    pub(super) fn prefix(&self) -> &str {
        &self.prefix
    }
}

/// What was gone to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct Shown {
    /// The source can be open in another view.
    pub view: u32,
    /// The start of the event, for the playback.
    pub time: Option<f32>,
}

/// Goes to the match with an id (`TimeActQueryRunner.Jump`). Opens its source.
pub fn show(cx: &TaskContext, view: u32, finder: Finder, id: u32) -> Result<Shown> {
    let (found, view) = cx.edit(|project| {
        let found = TimeActFinds::get(project, view, finder).and_then(|find| find.of_row(id)).cloned();
        let found = found.ok_or_else(|| stale(project))?;
        let view = TimeActViews::select_source(project, view, found.time_act.source)?;
        Ok((found, view))
    })?;
    let source = found.time_act.source;
    open_source(cx, source)?;
    cx.uncancellable().edit(|project| {
        // Something else can have been selected while it was read
        let is_shown = project.parts.get::<TimeActViews>()?.get(view).is_ok_and(|view| view.source() == Some(source));
        if !is_shown {
            release_source(project, source)?;
            return Err(AppError::cancelled());
        }
        let located = found.locate(project.parts.get::<TimeActBanks>()?).ok_or_else(|| stale(project))?;
        let (entry, animation) = (located.entry.uid, located.animation.uid);
        let event = located.event.map(|event| (event.uid, event.data.start_time));
        let shown = project.parts.get::<TimeActViews>()?.get(view)?;
        if shown.entry() != Some(entry) || shown.animation() != Some(animation) {
            TimeActViews::select_animation(project, view, Some(animation))?;
        }
        if let Some((event, _)) = event {
            TimeActViews::select_events(project, view, &[event], SelectMode::Replace)?;
        }
        Ok(Shown { view, time: event.map(|(_, start)| start) })
    })
}

pub(super) fn stale(project: &Project) -> AppError {
    AppError::not_found(words(project, "TAE_SearchTool_Stale_Result", &[]))
}
